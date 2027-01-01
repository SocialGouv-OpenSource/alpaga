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
//!
//! Une invitation refusée juste avant la fermeture de l'app reste de même dans
//! la base (#1169). Le serveur ne donne pas la liste des invitations : au
//! lancement, on lui demande donc où l'on en est pour chacune de celles que la
//! base gardait. Une invitation toujours en attente ne change pas. Limite :
//! d'une invitation refusée puis oubliée par une autre app, Synapse ne dit plus
//! rien, et elle reste. Sans réponse du serveur, on ne retire rien.

use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result};
use matrix_sdk::{
    Client, Room, RoomState,
    ruma::{OwnedRoomId, RoomId, api::client::membership::joined_rooms},
};
use matrix_sdk_ui::room_list_service::State;

use super::{Active, MatrixService, sync_loops::Synchro};

/// Attente de la réponse du serveur, pour un essai.
const PATIENCE: Duration = Duration::from_secs(10);
/// Attente de la session au lancement : elle lit d'abord le profil du compte.
const SESSION_PATIENCE: Duration = Duration::from_secs(60);
/// Ouvrir un canal remplace les abonnements : on les redemande.
const TRIES: usize = 3;

impl MatrixService {
    /// Vérifie les salons rejoints à la première synchronisation, puis à chaque
    /// reprise après une coupure, une veille ou une position oubliée.
    /// `invitations` : celles que la base gardait au lancement, vérifiées une fois.
    pub(super) async fn left_rooms_task(
        self: Arc<Self>,
        client: Client,
        sync: Arc<Synchro>,
        mut invitations: Vec<Room>,
    ) {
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
                if let Err(error) = self.check_invitations(std::mem::take(&mut invitations)).await {
                    tracing::warn!("invitations gardées, d'après le serveur : {error:#}");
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
        self.session_ready().await?;
        self.ask_about(&gone, TRIES, PATIENCE).await?;
        let left = gone.iter().filter(|room| room.state() != RoomState::Joined).count();
        tracing::info!("canaux quittés ailleurs : {left} retirés de la liste sur {}", gone.len());
        Ok(gone.len())
    }

    /// Les invitations que la première synchronisation a laissées en attente :
    /// celles qui n'existent plus sortent de la liste.
    async fn check_invitations(&self, mut invitations: Vec<Room>) -> Result<()> {
        invitations.retain(|room| room.state() == RoomState::Invited);
        if invitations.is_empty() {
            return Ok(());
        }
        self.session_ready().await?;
        self.ask_about(&invitations, TRIES, PATIENCE).await?;
        let gone = invitations.iter().filter(|room| room.state() != RoomState::Invited).count();
        tracing::info!("invitations gardées : {gone} retirées de la liste sur {}", invitations.len());
        Ok(())
    }

    /// Au lancement, la session n'est rangée qu'après le départ des tâches.
    async fn session_ready(&self) -> Result<()> {
        let ready = async {
            while self.active.lock().await.is_none() {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        };
        tokio::time::timeout(SESSION_PATIENCE, ready).await.context("session jamais prête")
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

/// Les salons des canaux et des fils ouverts.
pub(super) fn open_rooms(active: &Active) -> Vec<OwnedRoomId> {
    active.timelines.values().map(|handle| handle.timeline.room().room_id().to_owned()).collect()
}

/// Les salons que la base croit rejoints et que le serveur ne donne plus.
fn missing(believed: Vec<Room>, joined: &[OwnedRoomId]) -> Vec<Room> {
    believed.into_iter().filter(|room| !joined.iter().any(|id| id == room.room_id())).collect()
}

#[cfg(test)]
mod tests {
    use crate::matrix::session_tests::{FauxServeur, mock_server, sans_reponse_commune};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };

    use matrix_sdk::{
        RoomState,
        test_utils::wiremock::{
            Mock, Request, ResponseTemplate,
            matchers::{method, path},
        },
    };
    use serde_json::{Value, json};

    use super::super::{
        messages_tests::{ROOM, session_with_room},
        rooms_tests::{channel, rooms_when, sync},
        session_tests::{Bench, user_id},
    };

    const SLIDING_SYNC: &str = "/_matrix/client/unstable/org.matrix.simplified_msc3575/sync";

    /// Un faux serveur, et si l'app a été relancée.
    struct Fake {
        server: FauxServeur,
        relaunched: Arc<AtomicBool>,
    }

    /// Un serveur qui donne `joined` comme salons rejoints. Il ne parle du canal
    /// d'essai que si on s'y abonne, comme Synapse après une longue absence, et
    /// dit alors que l'on n'y est plus. Seulement après la relance : la première
    /// session ouvre le canal, donc s'y abonne, et doit le garder rejoint.
    async fn server(joined: Value) -> Fake {
        let server = mock_server().await;
        // Ce serveur répond lui-même à la synchronisation glissante, avec un état.
        sans_reponse_commune(&server).await;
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
        // Après le refus, l'app demande encore ce canal. On cherche parmi toutes les
        // demandes : wiremock reprend ses serveurs d'un essai à l'autre, et l'app d'un
        // essai fini peut encore appeler celui-ci, pour un autre canal.
        let requests = async || server.server.server().received_requests().await.unwrap();
        let before = requests().await.len();
        let followed = |request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
            request.url.path() == SLIDING_SYNC && body["room_subscriptions"].get(ROOM).is_some()
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while !requests().await.iter().skip(before).any(followed) {
            assert!(Instant::now() < deadline, "le canal ouvert n'est plus suivi");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Un fil resté ouvert à côté d'un autre canal (#1841) : son salon reste suivi de près, sans
    /// quoi des réponses arrivées ensemble pourraient manquer. Fermé, il ne l'est plus.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_fil_ouvert_a_cote_d_un_autre_canal_reste_suivi() {
        const ELSEWHERE: &str = "!ailleurs:localhost";
        let server = server(json!([ROOM, ELSEWHERE])).await;
        let bench = session_with_room(&server.server).await;
        let joined = json!({ "next_batch": "s9", "rooms": { "join": { ELSEWHERE: {} } } });
        sync(&bench, &server.server, joined).await;
        let root = || Some("$racine:localhost".to_owned());
        let open = async |room: &str, root| bench.service.clone().timeline_open(room.into(), root).await.unwrap();
        // Les salons suivis, d'après la dernière demande de l'app.
        let followed = async |expected: &[&str]| {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let requests = server.server.server().received_requests().await.unwrap();
                let last = requests.iter().rev().find(|request| {
                    request.url.path() == SLIDING_SYNC && request.headers.contains_key("authorization")
                });
                let body: Value = last.map(|r| serde_json::from_slice(&r.body).unwrap()).unwrap_or_default();
                let mut rooms: Vec<&str> =
                    body["room_subscriptions"].as_object().into_iter().flatten().map(|(id, _)| &**id).collect();
                rooms.sort_unstable();
                if rooms == expected {
                    break;
                }
                assert!(Instant::now() < deadline, "salons suivis : {rooms:?} au lieu de {expected:?}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        open(ROOM, None).await;
        open(ROOM, root()).await;
        followed(&[ROOM]).await;
        // On passe à l'autre canal : l'interface ferme le premier, pas son fil.
        bench.service.timeline_close(ROOM.into(), None).await;
        open(ELSEWHERE, None).await;
        let mut both = [ROOM, ELSEWHERE];
        both.sort_unstable();
        followed(&both).await;
        bench.service.timeline_close(ROOM.into(), root()).await;
        followed(&[ELSEWHERE]).await;
        // Dans l'autre sens : un fil qui finit de s'ouvrir après un changement de canal ne
        // retire pas le sien au canal affiché.
        open(ROOM, root()).await;
        followed(&both).await;
    }

    /// Refusée juste avant la fermeture (#1169) : la base garde l'invitation, et
    /// la synchronisation n'en reparle pas. L'autre invitation attend toujours :
    /// le serveur n'en dit rien de neuf, et elle reste.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn une_invitation_refusee_sort_de_la_liste_a_la_relance() {
        const REFUSED: &str = "!refusee:localhost";
        const PENDING: &str = "!attente:localhost";
        let server = mock_server().await;
        // Ce serveur répond lui-même à la synchronisation glissante, avec un état.
        sans_reponse_commune(&server).await;
        Mock::given(method("POST"))
            .and(path(SLIDING_SYNC))
            .respond_with(|request: &Request| {
                let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                let me = user_id();
                let rooms = if body["room_subscriptions"].get(REFUSED).is_some() {
                    json!({ REFUSED: { "membership": "leave", "required_state": [{
                        "type": "m.room.member", "state_key": me, "sender": me, "event_id": "$refus",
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
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "joined_rooms": [ROOM] })))
            .mount(server.server())
            .await;
        let mut bench = session_with_room(&server).await;
        let invited = json!({ "invite_state": { "events": [{
            "type": "m.room.member", "state_key": user_id(), "sender": "@autre:localhost",
            "content": { "membership": "invite" },
        }] } });
        let invitations = json!({ REFUSED: invited, PENDING: invited });
        sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "invite": invitations } })).await;
        rooms_when(&bench, "les deux invitations", |rooms| {
            [REFUSED, PENDING].iter().all(|id| channel(rooms, id).is_some())
        })
        .await;

        bench.close_app().await;
        bench.reopen_app();
        bench.service.clone().restore().await;
        let client = bench.service.client().await.unwrap();
        let state = |id: &str| client.get_room(id.try_into().unwrap()).unwrap().state();
        let deadline = Instant::now() + Duration::from_secs(30);
        while state(REFUSED) == RoomState::Invited {
            assert!(Instant::now() < deadline, "l'invitation refusée est restée");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        rooms_when(&bench, "l'invitation en attente seule", |rooms| {
            channel(rooms, REFUSED).is_none() && channel(rooms, PENDING).is_some()
        })
        .await;
        assert_eq!(state(PENDING), RoomState::Invited);
        let requests = server.server().received_requests().await.unwrap();
        assert!(!requests.iter().any(|request| request.url.path().ends_with("/leave")), "rien n'est refusé d'ici");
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
