//! Messages épinglés d'un canal (#780) : le moteur ne dit pas leur lecture finie
//! avant de les avoir tous lus (#1382), et il n'attend pas le serveur pour les
//! envoyer. Le SDK charge la liste en tâche de fond et rend d'abord la sienne,
//! vide : dits « arrivés » tout de suite, un canal qui a une salle Visio
//! épinglée faisait proposer d'en lancer une autre. Sur le banc d'essai de
//! `messages_tests`, sans réseau.

use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
    ruma::{RoomId, UserId, events::StateEventType},
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::{
    messages_tests::ROOM,
    messages_tests::session_with_room,
    session_tests::{Bench, user_id},
};
use crate::matrix::session_tests::mock_server;

/// L'autre membre du salon.
const OTHER: &str = "@autre:localhost";
/// Un message du salon que l'appareil n'a pas : le serveur seul le connaît.
const PINNED: &str = "$epingle";
const STATE_PATH: &str = r"^/_matrix/client/v3/rooms/[^/]+/state/m\.room\.pinned_events/$";

fn text(body: &str) -> Value {
    json!({ "type": "m.room.message", "content": { "msgtype": "m.text", "body": body } })
}

/// Une synchronisation qui n'apporte, à ce salon, que ces événements d'état.
fn state_sync(batch: &str, events: Vec<Value>) -> Value {
    json!({
        "next_batch": batch,
        "rooms": { "join": { ROOM: { "state": { "events": events }, "timeline": { "events": [] } } } },
    })
}

/// L'état du salon qui épingle `PINNED`, tel qu'une synchronisation l'apporte.
fn pinned_sync(batch: &str) -> Value {
    state_sync(
        batch,
        vec![json!({
            "type": "m.room.pinned_events", "state_key": "", "sender": OTHER, "event_id": "$epinglage",
            "origin_server_ts": 6, "content": { "pinned": [PINNED] },
        })],
    )
}

/// L'état du salon qui donne à l'utilisateur le droit d'épingler.
fn power_sync(batch: &str) -> Value {
    state_sync(
        batch,
        vec![json!({
            "type": "m.room.power_levels", "state_key": "", "sender": OTHER, "event_id": "$droits",
            "origin_server_ts": 6, "content": { "users": { user_id(): 100 } },
        })],
    )
}

async fn sync(bench: &Bench, server: &MatrixMockServer, body: Value) {
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
}

/// Attend que le salon ait reçu le droit d'épingler donné à l'utilisateur : l'état qu'apporte
/// une synchronisation s'applique un peu après sa réponse.
async fn pin_right_known(bench: &Bench) {
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(&RoomId::parse(ROOM).unwrap()).expect("salon du banc");
    let me = UserId::parse(user_id()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !room
        .power_levels()
        .await
        .is_ok_and(|levels| levels.user_can_send_state(&me, StateEventType::RoomPinnedEvents))
    {
        assert!(Instant::now() < deadline, "le salon n'a pas reçu le droit d'épingler");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Le message épinglé, que le serveur rend après `delay`.
async fn pinned_event(server: &MatrixMockServer, delay: Duration) {
    let mut event = text("Réunion Visio du canal : https://visio.numerique.gouv.fr/abc-defg-hij");
    event["event_id"] = json!(PINNED);
    event["room_id"] = json!(ROOM);
    event["sender"] = json!(OTHER);
    event["origin_server_ts"] = json!(6);
    Mock::given(method("GET"))
        .and(path_regex(format!(r"/rooms/[^/]+/event/(%24|\$){}$", &PINNED[1..])))
        .respond_with(ResponseTemplate::new(200).set_body_json(event).set_delay(delay))
        .mount(server.server())
        .await;
}

/// Ce que l'état du salon dit d'épinglé, à qui le demande (`None` : rien ne l'a jamais été).
async fn server_state(server: &MatrixMockServer, pinned: Option<Vec<&str>>) {
    let response = match pinned {
        Some(pinned) => ResponseTemplate::new(200).set_body_json(json!({ "pinned": pinned })),
        None => ResponseTemplate::new(404).set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "absent" })),
    };
    Mock::given(method("GET")).and(path_regex(STATE_PATH)).respond_with(response).mount(server.server()).await;
}

/// L'état des épinglages est refusé, et à réessayer dans trente secondes : le temps
/// d'un essai qui se terminerait sans témoin.
async fn state_refused(server: &MatrixMockServer) {
    Mock::given(method("GET"))
        .and(path_regex(STATE_PATH))
        .respond_with(
            ResponseTemplate::new(503)
                .insert_header("Retry-After", "30")
                .set_body_json(json!({ "errcode": "M_UNKNOWN", "error": "maintenance" })),
        )
        .mount(server.server())
        .await;
}

async fn state_requests(server: &MatrixMockServer) -> usize {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|request| {
            request.method.as_str() == "GET" && request.url.path().ends_with("/state/m.room.pinned_events/")
        })
        .count()
}

/// Les envois `pins`, dès que le dernier satisfait `ready`. En cas d'échec, ce que le moteur a
/// envoyé, et ce que le faux serveur a reçu.
async fn pins_when(bench: &Bench, server: &MatrixMockServer, what: &str, ready: impl Fn(&Value) -> bool) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let sent = bench.emitted("pins");
        if let Some(last) = sent.last()
            && ready(last)
        {
            return sent;
        }
        assert!(
            Instant::now() < deadline,
            "{what} : {sent:#?}\nreçu par le faux serveur : {:?}",
            requests(server).await
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Ce que le faux serveur a reçu : méthode et chemin, dans l'ordre, sans les répétitions.
async fn requests(server: &MatrixMockServer) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for request in server.server().received_requests().await.unwrap_or_default() {
        let line = format!("{} {}", request.method, request.url.path());
        if seen.last() != Some(&line) {
            seen.push(line);
        }
    }
    seen
}

/// Un épinglé lent à lire : le premier envoi dit la lecture inachevée, avec
/// rien dedans ; l'épinglé arrivé, il la dit finie. La réponse lente est posée
/// avant l'état qui épingle : le SDK peut la demander dès que cet état arrive.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_epingle_lent_a_lire_est_dit_pas_lu_puis_arrive() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    pinned_event(&server, Duration::from_millis(3000)).await;
    sync(&bench, &server, pinned_sync("s2")).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();

    // Avant #1382, ce premier envoi disait la lecture finie, avec zéro épinglé.
    let sent = pins_when(&bench, &server, "épinglé lu", |last| last["complete"] == json!(true)).await;
    assert_eq!(sent[0]["complete"], json!(false), "{sent:#?}");
    assert_eq!(sent[0]["items"], json!([]), "{sent:#?}");
    let last = sent.last().unwrap();
    assert_eq!(last["items"].as_array().map(Vec::len), Some(1), "{sent:#?}");
    assert_eq!(last["items"][0]["eventId"], json!(PINNED));
    assert_eq!(last["roomId"], json!(ROOM));
}

/// L'état du salon n'a pas encore dit ce qui est épinglé : le serveur, oui. Un
/// épinglé qu'il connaît est attendu, pas déclaré absent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_epingle_que_le_serveur_connait_deja_est_attendu() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    server_state(&server, Some(vec![PINNED])).await;
    pinned_event(&server, Duration::ZERO).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();

    let first = pins_when(&bench, &server, "premier envoi", |_| true).await;
    assert!(first.iter().all(|sent| sent["complete"] == json!(false) && sent["items"] == json!([])), "{first:#?}");

    // L'état arrive par la synchronisation : l'épinglé est lu, et dit arrivé.
    sync(&bench, &server, pinned_sync("s3")).await;
    let sent = pins_when(&bench, &server, "épinglé lu", |last| last["complete"] == json!(true)).await;
    assert_eq!(sent.last().unwrap()["items"][0]["eventId"], json!(PINNED));
}

/// Rien n'a jamais été épinglé : le premier envoi part sans attendre, lecture
/// inachevée ; le serveur le dit, et la lecture est finie sans attendre le délai
/// de la fenêtre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_salon_sans_rien_epingle_est_dit_lu_des_la_reponse() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    server_state(&server, None).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();

    let sent = pins_when(&bench, &server, "lecture finie", |last| last["complete"] == json!(true)).await;
    assert!(sent.iter().all(|sent| sent["items"] == json!([])), "{sent:#?}");
    // Avant, le premier envoi attendait le serveur, et disait la lecture finie.
    assert_eq!(sent[0]["complete"], json!(false), "{sent:#?}");
    assert!(state_requests(&server).await >= 1, "l'état du salon ne suffit pas : le serveur a tranché");
}

/// L'état des épinglages est refusé : le premier envoi part quand même, avec le
/// droit d'épingler ; puis la synchronisation apporte l'épinglé, qui arrive sans
/// attendre la fin des essais (#1544).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_etat_des_epinglages_refuse_ne_retient_pas_les_epingles() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    state_refused(&server).await;
    pinned_event(&server, Duration::ZERO).await;
    sync(&bench, &server, power_sync("s2")).await;
    pin_right_known(&bench).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();

    // Avant, ce premier envoi attendait les essais du SDK : un quart d'heure.
    let sent = pins_when(&bench, &server, "premier envoi", |_| true).await;
    assert_eq!(sent[0]["complete"], json!(false), "{sent:#?}");
    assert_eq!(sent[0]["items"], json!([]), "{sent:#?}");
    assert_eq!(sent[0]["canPin"], json!(true), "{sent:#?}");

    // La synchronisation apporte l'épinglé : lu, sans attendre le serveur.
    sync(&bench, &server, pinned_sync("s4")).await;
    let sent = pins_when(&bench, &server, "épinglé lu", |last| last["complete"] == json!(true)).await;
    assert_eq!(sent.last().unwrap()["items"][0]["eventId"], json!(PINNED));
    assert_eq!(state_requests(&server).await, 1, "le second essai, demandé dans trente secondes, a eu lieu");
}
