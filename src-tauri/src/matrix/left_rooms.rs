//! Les canaux quittés ailleurs pendant qu'Alpaga ne suivait plus (#1095).
//!
//! Le serveur garde où en est la synchronisation de chaque appareil, puis
//! l'oublie après une longue absence. L'app repart alors d'une synchronisation
//! neuve, qui ne parle que des salons où l'on est : rien ne dit qu'un canal a
//! été quitté entre-temps. La base locale le croit toujours rejoint, et il
//! reste dans la liste jusqu'à ce qu'on l'ouvre.
//!
//! À chaque reprise de la synchronisation, on compare donc les salons que la
//! base croit rejoints à ceux du serveur. Pour chaque salon en trop, un
//! abonnement, comme à l'ouverture d'un canal, fait dire au serveur où l'on en
//! est : la base se corrige d'elle-même. Rien n'est quitté ni caché ici : une
//! liste incomplète ne peut pas faire perdre un canal.

use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result};
use matrix_sdk::{
    Client, Room, RoomState,
    ruma::{OwnedRoomId, RoomId, api::client::membership::joined_rooms},
};
use matrix_sdk_ui::{room_list_service::State, sync_service::SyncService};

use super::{Active, MatrixService};

/// Attente de la réponse du serveur, pour un essai.
const PATIENCE: Duration = Duration::from_secs(10);
/// Attente de la session au lancement : elle lit d'abord le profil du compte.
const SESSION_PATIENCE: Duration = Duration::from_secs(60);
/// Ouvrir un canal remplace les abonnements : on les redemande.
const TRIES: usize = 3;

impl MatrixService {
    /// Vérifie les salons rejoints à la première synchronisation, puis à chaque
    /// reprise après une coupure, une veille ou une position oubliée.
    pub(super) async fn left_rooms_task(self: Arc<Self>, client: Client, sync: Arc<SyncService>) {
        let mut states = sync.room_list_service().state();
        let mut state = states.get();
        let mut checked = false;
        loop {
            if !matches!(state, State::Running) {
                checked = false;
            } else if !checked {
                checked = true;
                if let Err(error) = self.check_left_rooms(&client).await {
                    tracing::warn!("salons rejoints, d'après le serveur : {error:#}");
                }
            }
            match states.next().await {
                Some(next) => state = next,
                None => break,
            }
        }
    }

    /// Rend le nombre de salons en trop, pour lesquels on s'est abonné.
    async fn check_left_rooms(&self, client: &Client) -> Result<usize> {
        // Relevés avant la demande : un salon rejoint pendant celle-ci n'est pas « en trop ».
        let believed = client.joined_rooms();
        let config = client.request_config().retry_limit(3);
        let joined = client
            .send(joined_rooms::v3::Request::new())
            .with_request_config(config)
            .await
            .context("liste")?
            .joined_rooms;
        let gone = missing(believed, &joined);
        if gone.is_empty() {
            return Ok(0);
        }
        // Au lancement, la session n'est rangée qu'après le départ des tâches.
        let ready = async {
            while self.active.lock().await.is_none() {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        };
        tokio::time::timeout(SESSION_PATIENCE, ready).await.context("session jamais prête")?;
        self.ask_about(&gone, TRIES, PATIENCE).await?;
        let left = gone.iter().filter(|room| room.state() != RoomState::Joined).count();
        tracing::info!("canaux quittés ailleurs : {left} retirés de la liste sur {}", gone.len());
        Ok(gone.len())
    }

    /// Fait dire au serveur où l'on en est dans ces salons, en s'y abonnant un
    /// moment : la base se corrige si l'on n'y est plus. `patience` : l'attente
    /// de la réponse, pour un essai.
    pub(super) async fn ask_about(&self, rooms: &[Room], tries: usize, patience: Duration) -> Result<()> {
        let ids: Vec<&RoomId> = rooms.iter().map(|room| room.room_id()).collect();
        let before: Vec<RoomState> = rooms.iter().map(|room| room.state()).collect();
        let sync = self.active.lock().await.as_ref().context("session fermée")?.sync.clone();
        for _ in 0..tries {
            {
                // Sous le verrou de l'ouverture des canaux, dont l'abonnement est gardé.
                let active = self.active.lock().await;
                let active = active.as_ref().context("session fermée")?;
                let open = open_rooms(active);
                let wanted: Vec<&RoomId> = ids.iter().copied().chain(open.iter().map(|id| &**id)).collect();
                sync.room_list_service().set_room_subscriptions(&wanted).await;
            }
            let all_left = async {
                while rooms.iter().zip(&before).any(|(room, before)| room.state() == *before) {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            };
            if tokio::time::timeout(patience, all_left).await.is_ok() {
                break;
            }
        }
        // Un canal ouvert, peut-être pendant l'attente, garde son abonnement. Sous le
        // même verrou : sinon, une ouverture pourrait s'abonner juste avant ce retrait.
        let active = self.active.lock().await;
        let open = active.as_ref().map(open_rooms).unwrap_or_default();
        let closed: Vec<&RoomId> = ids.into_iter().filter(|id| !open.iter().any(|open| open == id)).collect();
        sync.room_list_service().remove_room_subscriptions(&closed);
        Ok(())
    }
}

/// Les salons des canaux ouverts.
fn open_rooms(active: &Active) -> Vec<OwnedRoomId> {
    active.timelines.values().map(|handle| handle.timeline.room().room_id().to_owned()).collect()
}

/// Les salons que la base croit rejoints et que le serveur ne donne plus.
fn missing(believed: Vec<Room>, joined: &[OwnedRoomId]) -> Vec<Room> {
    believed.into_iter().filter(|room| !joined.iter().any(|id| id == room.room_id())).collect()
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };

    use matrix_sdk::{
        RoomState,
        test_utils::{
            mocks::MatrixMockServer,
            wiremock::{
                Mock, Request, ResponseTemplate,
                matchers::{method, path},
            },
        },
    };
    use serde_json::{Value, json};

    use super::super::{
        messages_tests::{ROOM, session_with_room},
        rooms_tests::channel,
        session_tests::{Bench, user_id},
    };

    const SLIDING_SYNC: &str = "/_matrix/client/unstable/org.matrix.simplified_msc3575/sync";

    /// Un faux serveur, et si l'app a été relancée.
    struct Fake {
        server: MatrixMockServer,
        relaunched: Arc<AtomicBool>,
    }

    /// Un serveur qui donne `joined` comme salons rejoints. Il ne parle du canal
    /// d'essai que si on s'y abonne, comme Synapse après une longue absence, et
    /// dit alors que l'on n'y est plus. Seulement après la relance : la première
    /// session ouvre le canal, donc s'y abonne, et doit le garder rejoint.
    async fn server(joined: Value) -> Fake {
        let server = MatrixMockServer::new().await;
        let relaunched = Arc::new(AtomicBool::new(false));
        let left = relaunched.clone();
        Mock::given(method("POST"))
            .and(path(SLIDING_SYNC))
            .respond_with(move |request: &Request| {
                let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                let me = user_id();
                let rooms = if left.load(Ordering::SeqCst) && body["room_subscriptions"].get(ROOM).is_some() {
                    json!({ ROOM: { "membership": "leave", "required_state": [{
                        "type": "m.room.member", "state_key": me, "sender": me, "event_id": "$depart",
                        "origin_server_ts": 9, "content": { "membership": "leave" },
                    }] } })
                } else {
                    json!({})
                };
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "pos": "1", "lists": {}, "rooms": rooms, "extensions": {} }))
                    .set_delay(Duration::from_millis(100))
            })
            .mount(server.server())
            .await;
        Mock::given(method("GET"))
            .and(path("/_matrix/client/v3/joined_rooms"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "joined_rooms": joined })))
            .mount(server.server())
            .await;
        Fake { server, relaunched }
    }

    fn listed(bench: &Bench) -> bool {
        channel(&serde_json::to_value(bench.service.rooms_snapshot()).unwrap(), ROOM).is_some()
    }

    /// L'app relancée sur une base qui croit le canal rejoint, et le nombre de
    /// fois où la première session avait demandé les salons rejoints.
    async fn relaunched(fake: &Fake) -> (Bench, usize) {
        let mut bench = session_with_room(&fake.server).await;
        bench.close_app().await;
        fake.relaunched.store(true, Ordering::SeqCst);
        let before = asked(fake, "/joined_rooms").await;
        bench.reopen_app();
        bench.service.clone().restore().await;
        (bench, before)
    }

    /// Le nombre de demandes reçues dont l'adresse contient `part`.
    async fn asked(fake: &Fake, part: &str) -> usize {
        let requests = fake.server.server().received_requests().await.unwrap_or_default();
        requests.iter().filter(|request| request.url.path().contains(part)).count()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_canal_quitte_ailleurs_sort_de_la_liste_a_la_relance() {
        let server = server(json!([])).await;
        let (bench, _) = relaunched(&server).await;
        let client = bench.service.client().await.unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while client.get_room(ROOM.try_into().unwrap()).unwrap().state() == RoomState::Joined || listed(&bench) {
            assert!(Instant::now() < deadline, "le canal quitté est resté dans la liste");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(asked(&server, "/leave").await, 0, "rien n'est quitté d'ici");
    }

    /// Le quitter alors que l'on n'y est plus : le serveur refuse, et l'app lui
    /// redemande où l'on en est au lieu de montrer une erreur.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn quitter_un_canal_ou_l_on_n_est_plus() {
        let server = server(json!([ROOM])).await;
        let (bench, _) = relaunched(&server).await;
        Mock::given(method("POST"))
            .and(path(format!("/_matrix/client/v3/rooms/{ROOM}/leave")))
            .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "" })))
            .expect(1)
            .mount(server.server.server())
            .await;
        let client = bench.service.client().await.unwrap();
        assert_eq!(client.get_room(ROOM.try_into().unwrap()).unwrap().state(), RoomState::Joined);
        bench.service.leave(ROOM.to_owned()).await.unwrap();
        assert_eq!(client.get_room(ROOM.try_into().unwrap()).unwrap().state(), RoomState::Left);
    }

    /// Le serveur refuse le départ du canal ouvert, et l'on y est toujours :
    /// l'erreur se voit, et le canal reste suivi.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_depart_refuse_laisse_le_canal_ouvert_suivi() {
        let server = server(json!([ROOM])).await;
        let bench = session_with_room(&server.server).await;
        bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
        Mock::given(method("POST"))
            .and(path(format!("/_matrix/client/v3/rooms/{ROOM}/leave")))
            .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "" })))
            .mount(server.server.server())
            .await;
        bench.service.leave(ROOM.to_owned()).await.unwrap_err();
        // Les demandes de la liste des salons ; le chiffrement a les siennes, sans abonnement.
        let rooms_asked = async || -> Vec<Value> {
            let requests = server.server.server().received_requests().await.unwrap();
            let syncs = requests.iter().filter(|request| request.url.path() == SLIDING_SYNC);
            let bodies = syncs.map(|request| serde_json::from_slice::<Value>(&request.body).unwrap());
            bodies.filter(|body| body["conn_id"] == "room-list").collect()
        };
        let before = rooms_asked().await.len();
        let deadline = Instant::now() + Duration::from_secs(20);
        while rooms_asked().await.len() < before + 3 {
            assert!(Instant::now() < deadline, "la synchronisation s'est arrêtée");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let body = rooms_asked().await.pop().unwrap();
        assert!(body["room_subscriptions"].get(ROOM).is_some(), "le canal ouvert n'est plus suivi : {body}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_canal_toujours_rejoint_reste_dans_la_liste() {
        let server = server(json!([ROOM])).await;
        let (bench, before) = relaunched(&server).await;
        let deadline = Instant::now() + Duration::from_secs(30);
        while asked(&server, "/joined_rooms").await <= before || !listed(&bench) {
            assert!(Instant::now() < deadline, "salons rejoints jamais demandés, ou canal absent de la liste");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // La même vérification, refaite ici : aucun salon en trop, donc aucun abonnement.
        let client = bench.service.client().await.unwrap();
        assert_eq!(bench.service.check_left_rooms(&client).await.unwrap(), 0, "abonné sans raison");
        assert_eq!(client.get_room(ROOM.try_into().unwrap()).unwrap().state(), RoomState::Joined);
        assert!(listed(&bench), "le canal toujours rejoint a disparu");
    }
}
