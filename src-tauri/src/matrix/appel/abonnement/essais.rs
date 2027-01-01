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
        matchers::{method, path, path_regex},
    },
};
use serde_json::{Value, json};
use tokio::time::Instant;

use super::SessionOver;
use crate::matrix::{
    SessionState,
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
    /// Le serveur refuse le jeton : session fermée ailleurs, ou compte désactivé.
    revoked: Arc<AtomicBool>,
    /// Le serveur ne répond plus qu'en panne.
    down: Arc<AtomicBool>,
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
    let (revoked, down) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (refused, failing) = (revoked.clone(), down.clone());
    Mock::given(method("POST"))
        .and(path(SLIDING_SYNC))
        .respond_with(move |request: &Request| {
            if refused.load(Ordering::SeqCst) {
                let error = json!({ "errcode": "M_UNKNOWN_TOKEN", "error": "" });
                return ResponseTemplate::new(401).set_body_json(error);
            }
            if failing.load(Ordering::SeqCst) {
                return ResponseTemplate::new(503);
            }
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
    let fake = Fake { server, arrived, forgets, revoked, down };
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
    bench.service.call_follow("w", &room(&bench, ROOM).await, || true).await;
    bench.service.timeline_close(ROOM.into(), None).await;
    follows(&fake, &[ROOM]).await;
    bench.service.call_unfollow("w").await;
    follows(&fake, &[]).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ouvrir_un_autre_canal_garde_le_salon_de_l_appel() {
    let (fake, bench) = fake().await;
    elsewhere(&fake, &bench).await;
    bench.service.call_follow("w", &room(&bench, ROOM).await, || true).await;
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
    bench.service.call_follow("avant", &call, || true).await;
    bench.service.call_follow("w", &call, || true).await;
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
    bench.service.call_follow("w", &call, || true).await;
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
    bench.service.call_follow("w", &room(&bench, ROOM).await, || true).await;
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

/// Les membres, que le serveur met ce temps à donner.
async fn slow_members(fake: &Fake, delay: Duration) {
    Mock::given(path_regex("/members$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": [] })).set_delay(delay))
        .with_priority(1)
        .mount(fake.server.server())
        .await;
}

/// Entre dans l'appel à part, et n'en revient qu'une fois les membres demandés.
async fn entering(fake: &Fake, bench: &Bench, held: &Arc<AtomicBool>) -> tokio::task::JoinHandle<Option<SessionOver>> {
    let asked = async || {
        let requests = fake.server.server().received_requests().await.unwrap_or_default();
        requests.iter().filter(|request| request.url.path().ends_with("/members")).count()
    };
    let (before, room) = (asked().await, room(bench, ROOM).await);
    let (service, held) = (bench.service.clone(), held.clone());
    let entry = tokio::spawn(async move { service.call_follow("w", &room, move || held.load(Ordering::SeqCst)).await });
    let deadline = Instant::now() + Duration::from_secs(10);
    while asked().await == before {
        assert!(Instant::now() < deadline, "membres pas demandés");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    entry
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn raccrocher_pendant_l_ouverture_n_ouvre_rien_et_ne_garde_rien() {
    let (fake, bench) = fake().await;
    slow_members(&fake, Duration::from_secs(1)).await;
    let held = Arc::new(AtomicBool::new(true));
    let entry = entering(&fake, &bench, &held).await;
    // Raccrocher : l'appel est retiré, puis son abonnement.
    held.store(false, Ordering::SeqCst);
    bench.service.call_unfollow("w").await;
    assert!(entry.await.unwrap().is_none());
    follows(&fake, &[]).await;
}

/// Raccroché avant même que l'abonnement soit posé : il ne reste pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn un_appel_deja_retire_ne_garde_pas_l_abonnement() {
    let (fake, bench) = fake().await;
    let room = room(&bench, ROOM).await;
    assert!(bench.service.call_follow("w", &room, || false).await.is_none());
    follows(&fake, &[]).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn une_fin_de_session_pendant_l_ouverture_n_ouvre_rien() {
    let (fake, bench) = fake().await;
    slow_members(&fake, Duration::from_secs(1)).await;
    let held = Arc::new(AtomicBool::new(true));
    let entry = entering(&fake, &bench, &held).await;
    bench.service.clone().logout().await.unwrap();
    assert!(entry.await.unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn un_serveur_lent_a_donner_les_membres_ne_retient_pas_l_entree() {
    let (fake, bench) = fake().await;
    slow_members(&fake, Duration::from_secs(60)).await;
    let held = Arc::new(AtomicBool::new(true));
    let entry = entering(&fake, &bench, &held).await;
    let entered = tokio::time::timeout(Duration::from_secs(9), entry).await;
    assert!(entered.expect("l'entrée attend encore les membres").unwrap().is_some());
    follows(&fake, &[ROOM]).await;
}

/// Entre dans l'appel, et rend ce qui dit la fin de la session.
async fn followed(bench: &Bench) -> SessionOver {
    let room = room(bench, ROOM).await;
    bench.service.call_follow("w", &room, || true).await.unwrap()
}

async fn told(over: SessionOver) {
    let told = tokio::time::timeout(Duration::from_secs(15), over).await;
    assert!(told.expect("l'appel n'apprend pas la fin de la session").is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn la_deconnexion_dit_la_fin_de_session_a_l_appel() {
    let (_fake, bench) = fake().await;
    let over = followed(&bench).await;
    bench.service.clone().logout().await.unwrap();
    told(over).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn un_jeton_refuse_par_le_serveur_dit_la_fin_de_session_a_l_appel() {
    let (fake, bench) = fake().await;
    let over = followed(&bench).await;
    fake.revoked.store(true, Ordering::SeqCst);
    told(over).await;
    // L'appel l'apprend avant que la fin de session soit achevée.
    let deadline = Instant::now() + Duration::from_secs(15);
    while !matches!(bench.service.session_state(), SessionState::LoggedOut { .. }) {
        assert!(Instant::now() < deadline, "pas revenu à la connexion");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn une_panne_du_serveur_ne_met_pas_fin_a_l_appel() {
    let (fake, bench) = fake().await;
    let mut over = followed(&bench).await;
    fake.down.store(true, Ordering::SeqCst);
    assert!(tokio::time::timeout(Duration::from_secs(3), &mut over).await.is_err());
    fake.down.store(false, Ordering::SeqCst);
    assert!(tokio::time::timeout(Duration::from_secs(1), &mut over).await.is_err());
}
