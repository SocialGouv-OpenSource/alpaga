//! Essais de `abonnement.rs`, avec la synchronisation glissante de l'app et un faux serveur
//! qui tronque les réponses comme Synapse.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use matrix_sdk::{
    Room,
    ruma::{RoomId, UserId, events::room::member::MembershipState},
    test_utils::wiremock::{
        Mock, Request, ResponseTemplate,
        matchers::{method, path},
    },
};
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::matrix::{
    messages_tests::{ROOM, session_with_room},
    rooms_tests::sync,
    session_tests::{Bench, FauxServeur, mock_server, sans_reponse_commune, user_id},
};

const SLIDING_SYNC: &str = "/_matrix/client/unstable/org.matrix.simplified_msc3575/sync";
/// Un second canal, pour regarder ailleurs pendant l'appel.
const ELSEWHERE: &str = "!ailleurs:localhost";
const NEWCOMER: &str = "@nouveau:localhost";

/// Un faux serveur, et ce qui s'y passe.
struct Fake {
    server: FauxServeur,
    /// Un arrivant est entré dans le canal, et un autre membre a écrit juste après.
    arrived: Arc<AtomicBool>,
    /// La prochaine demande trouve sa position oubliée.
    forgets: Arc<AtomicBool>,
}

fn event(kind: &str, id: &str, sender: &str, content: Value) -> Value {
    json!({ "type": kind, "event_id": id, "sender": sender, "origin_server_ts": 9, "content": content })
}

/// Le canal tel que ce serveur le donne après l'arrivée : comme Synapse, une réponse qui
/// tient dans la chronologie demandée porte toutes les adhésions qui ont changé ; une
/// réponse tronquée, celles des seuls auteurs qu'elle montre.
fn after_arrival(limit: u64) -> Value {
    let mut join = event("m.room.member", "$entre", NEWCOMER, json!({ "membership": "join" }));
    join["state_key"] = json!(NEWCOMER);
    let message = event("m.room.message", "$ensuite", "@autre:localhost", json!({ "msgtype": "m.text", "body": "!" }));
    if limit >= 2 {
        json!({ "required_state": [join.clone()], "timeline": [join, message], "limited": false })
    } else {
        json!({ "required_state": [], "timeline": [message], "limited": true })
    }
}

async fn fake() -> (Fake, Bench) {
    let server = mock_server().await;
    // Ce serveur répond lui-même à la synchronisation glissante.
    sans_reponse_commune(&server).await;
    let (arrived, forgets) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (now, forgotten) = (arrived.clone(), forgets.clone());
    Mock::given(method("POST"))
        .and(path(SLIDING_SYNC))
        .respond_with(move |request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
            if body["conn_id"] == "room-list" && forgotten.swap(false, Ordering::SeqCst) {
                let error = json!({ "errcode": "M_UNKNOWN_POS", "error": "" });
                return ResponseTemplate::new(400).set_body_json(error);
            }
            let limit = body["room_subscriptions"][ROOM]["timeline_limit"].as_u64().unwrap_or(1);
            let rooms = if body["conn_id"] == "room-list" && now.load(Ordering::SeqCst) {
                json!({ ROOM: after_arrival(limit) })
            } else {
                json!({})
            };
            ResponseTemplate::new(200)
                .set_body_json(json!({ "pos": "1", "lists": {}, "rooms": rooms, "extensions": {} }))
                .set_delay(Duration::from_millis(100))
        })
        .mount(server.server())
        .await;
    let bench = session_with_room(&server).await;
    let fake = Fake { server, arrived, forgets };
    // La préparation a ouvert le canal : chaque essai part d'un canal que l'on ne regarde pas.
    bench.service.timeline_close(ROOM.into(), None).await;
    follows(&fake, &[]).await;
    (fake, bench)
}

/// Les abonnements de chaque demande de la liste des salons, dans l'ordre.
async fn asked(fake: &Fake) -> Vec<Vec<String>> {
    let requests = fake.server.server().received_requests().await.unwrap_or_default();
    requests
        .iter()
        .filter(|request| request.url.path() == SLIDING_SYNC)
        .filter_map(|request| serde_json::from_slice::<Value>(&request.body).ok())
        .filter(|body| body["conn_id"] == "room-list")
        .map(|body| body["room_subscriptions"].as_object().into_iter().flatten().map(|(id, _)| id.clone()).collect())
        .collect()
}

/// Attend deux demandes de plus, et que la dernière porte exactement ces abonnements.
async fn follows(fake: &Fake, rooms: &[&str]) {
    let mut wanted: Vec<String> = rooms.iter().map(|room| (*room).to_owned()).collect();
    wanted.sort();
    let after = asked(fake).await.len() + 2;
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let requests = asked(fake).await;
        if requests.len() >= after && requests.last() == Some(&wanted) {
            return;
        }
        assert!(Instant::now() < deadline, "abonnements\u{a0}: {:?}, attendu {wanted:?}", requests.last());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn room(bench: &Bench, id: &str) -> Room {
    let client = bench.service.client().await.unwrap();
    client.get_room(&RoomId::parse(id).unwrap()).unwrap()
}

/// Fait connaître le second canal à la base.
async fn elsewhere(fake: &Fake, bench: &Bench) {
    let mut own = event("m.room.member", "$chez-moi", &user_id(), json!({ "membership": "join" }));
    own["state_key"] = json!(user_id().to_string());
    let rooms = json!({ "join": { ELSEWHERE: { "state": { "events": [own] } } } });
    sync(bench, &fake.server, json!({ "next_batch": "s-ailleurs", "rooms": rooms })).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quitter_le_canal_pendant_l_appel_le_garde_abonne() {
    let (fake, bench) = fake().await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    bench.service.call_follow("w", &room(&bench, ROOM).await).await;
    bench.service.timeline_close(ROOM.into(), None).await;
    follows(&fake, &[ROOM]).await;
    bench.service.call_unfollow("w").await;
    follows(&fake, &[]).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ouvrir_un_autre_canal_garde_le_salon_de_l_appel() {
    let (fake, bench) = fake().await;
    elsewhere(&fake, &bench).await;
    bench.service.call_follow("w", &room(&bench, ROOM).await).await;
    follows(&fake, &[ROOM]).await;
    bench.service.clone().timeline_open(ELSEWHERE.into(), None).await.unwrap();
    follows(&fake, &[ROOM, ELSEWHERE]).await;
    bench.service.timeline_close(ELSEWHERE.into(), None).await;
    follows(&fake, &[ROOM]).await;
}

/// Le canal à l'écran garde son abonnement quand on raccroche ; la fin d'un appel
/// précédent ne retire pas celui du suivant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn raccrocher_laisse_ce_que_l_ecran_demande() {
    let (fake, bench) = fake().await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    let call = room(&bench, ROOM).await;
    bench.service.call_follow("avant", &call).await;
    bench.service.call_follow("w", &call).await;
    bench.service.call_unfollow("avant").await;
    bench.service.timeline_close(ROOM.into(), None).await;
    follows(&fake, &[ROOM]).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    bench.service.call_unfollow("w").await;
    follows(&fake, &[ROOM]).await;
    bench.service.timeline_close(ROOM.into(), None).await;
    follows(&fake, &[]).await;
}

/// Entré pendant l'appel, puis un autre a écrit : l'arrivant est appris même quand le
/// canal de l'appel n'est pas à l'écran.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_arrivant_est_appris_quand_le_canal_de_l_appel_n_est_pas_a_l_ecran() {
    let (fake, bench) = fake().await;
    let call = room(&bench, ROOM).await;
    bench.service.call_follow("w", &call).await;
    fake.arrived.store(true, Ordering::SeqCst);
    let newcomer = UserId::parse(NEWCOMER).unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !call
        .get_member_no_sync(&newcomer)
        .await
        .unwrap()
        .is_some_and(|member| *member.membership() == MembershipState::Join)
    {
        assert!(Instant::now() < deadline, "l'arrivant n'est pas connu");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Une position oubliée par le serveur vide les abonnements du SDK : celui de l'appel est
/// redemandé à la reprise.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_position_oubliee_ne_perd_pas_l_abonnement_de_l_appel() {
    let (fake, bench) = fake().await;
    bench.service.call_follow("w", &room(&bench, ROOM).await).await;
    follows(&fake, &[ROOM]).await;
    fake.forgets.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(15);
    while fake.forgets.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "la position n'a pas été oubliée");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    follows(&fake, &[ROOM]).await;
}
