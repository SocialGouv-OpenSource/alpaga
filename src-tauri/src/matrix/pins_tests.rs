//! Messages épinglés d'un canal (#780) : le moteur ne dit pas leur lecture finie
//! avant de les avoir tous lus (#1382), et il n'attend pas le serveur pour les
//! envoyer. Le SDK charge la liste en tâche de fond et rend d'abord la sienne,
//! vide : dits « arrivés » tout de suite, un canal qui a une salle Visio
//! épinglée faisait proposer d'en lancer une autre. Sur le banc d'essai de
//! `messages_tests`, sans réseau.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use matrix_sdk::{
    config::SyncSettings,
    ruma::RoomId,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::{MatrixService, Opening, messages_tests::ROOM, messages_tests::session_with_room, session_tests::Bench};
use crate::matrix::session_tests::{mock_server, user_id};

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

async fn sync(bench: &Bench, server: &MatrixMockServer, body: Value) {
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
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
        None => return nothing_pinned_after(server, Duration::ZERO).await,
    };
    Mock::given(method("GET")).and(path_regex(STATE_PATH)).respond_with(response).mount(server.server()).await;
}

/// « Rien n'a jamais été épinglé », que le serveur dit au bout de `delay`.
async fn nothing_pinned_after(server: &MatrixMockServer, delay: Duration) {
    Mock::given(method("GET"))
        .and(path_regex(STATE_PATH))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "absent" }))
                .set_delay(delay),
        )
        .mount(server.server())
        .await;
}

/// L'état des épinglages est refusé, et à réessayer dans trente secondes : le temps
/// d'un essai qui se terminerait sans témoin. Ce délai tient à la réponse « trop de
/// requêtes » : d'un 503, le SDK ne lit pas l'en-tête `Retry-After` et réessaie une
/// demi-seconde après — sous charge, avant la fin de l'essai.
async fn state_refused(server: &MatrixMockServer) {
    Mock::given(method("GET"))
        .and(path_regex(STATE_PATH))
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({
            "errcode": "M_LIMIT_EXCEEDED", "error": "maintenance", "retry_after_ms": 30_000,
        })))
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

/// Attend que le faux serveur ait reçu `count` fois la question de l'état des épinglages.
async fn questions_reach(server: &MatrixMockServer, what: &str, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while state_requests(server).await < count {
        assert!(Instant::now() < deadline, "{what} : reçu par le faux serveur : {:?}", requests(server).await);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Attend que la réponse du serveur soit rangée pour le salon : tout envoi qui suit est venu.
async fn answer_stored(bench: &Bench, server: &MatrixMockServer, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let stored =
            !matches!(bench.service.pins_answers.lock().unwrap().get(ROOM), None | Some(super::PinsAnswer::Asked));
        if stored {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{what} : rien n'est rangé ; reçu par le faux serveur : {:?}",
            requests(server).await
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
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

/// L'état des épinglages est refusé : le premier envoi part quand même ; puis la
/// synchronisation apporte l'épinglé, qui arrive sans attendre la fin des essais (#1544).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_etat_des_epinglages_refuse_ne_retient_pas_les_epingles() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    state_refused(&server).await;
    pinned_event(&server, Duration::ZERO).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();

    // Avant, ce premier envoi attendait les essais du SDK : un quart d'heure.
    let sent = pins_when(&bench, &server, "premier envoi", |_| true).await;
    assert_eq!(sent[0]["complete"], json!(false), "{sent:#?}");
    assert_eq!(sent[0]["items"], json!([]), "{sent:#?}");

    // La synchronisation apporte l'épinglé : lu, sans attendre le serveur.
    sync(&bench, &server, pinned_sync("s4")).await;
    let sent = pins_when(&bench, &server, "épinglé lu", |last| last["complete"] == json!(true)).await;
    assert_eq!(sent.last().unwrap()["items"][0]["eventId"], json!(PINNED));
    assert_eq!(state_requests(&server).await, 1, "le second essai, demandé dans trente secondes, a eu lieu");
}

/// La question posée au serveur meurt avec le canal (#1382) : refermé avant la réponse, rien
/// n'est rangé, et le canal rouvert redemande. Avant, la tâche survivait au canal refermé : sa
/// note « posée » restait, et le canal rouvert ne redemandait plus jamais.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_question_interrompue_repart_a_la_reouverture() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    nothing_pinned_after(&server, Duration::from_millis(1500)).await;
    let service = bench.service.clone();
    service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    questions_reach(&server, "première question", 1).await;

    // Le canal se referme avant la réponse, puis rouvre : la question repart.
    service.timeline_close(ROOM.into(), None).await;
    service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    questions_reach(&server, "question reposée", 2).await;
    let sent = pins_when(&bench, &server, "lecture finie", |last| last["complete"] == json!(true)).await;
    assert_eq!(sent.last().unwrap()["items"], json!([]), "{sent:#?}");
}

/// Le serveur répond « rien d'épinglé » pendant que la synchronisation apporte un épinglé : le
/// dernier envoi contient l'épinglé (#1382). Une seule tâche envoie : la réponse renvoie la
/// liste qu'elle tient, jamais une plus ancienne que celle du flux. L'épinglé met plus de temps
/// que la réponse à arriver : son envoi vient donc après le sien, et c'est bien le dernier.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rien_epingle_cote_serveur_pendant_que_la_synchronisation_apporte_un_epingle() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    nothing_pinned_after(&server, Duration::from_millis(400)).await;
    pinned_event(&server, Duration::from_millis(600)).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    // La question part avant que l'état n'arrive : sinon, l'état la dispense, et rien n'est à ranger.
    questions_reach(&server, "première question", 1).await;
    sync(&bench, &server, pinned_sync("s5")).await;

    let _ = pins_when(&bench, &server, "épinglé lu", |last| last["complete"] == json!(true)).await;
    // La réponse du serveur est rangée, puis l'épinglé arrive : son envoi est le dernier.
    answer_stored(&bench, &server, "réponse du serveur").await;
    let sent = pins_when(&bench, &server, "épinglé après la réponse", |last| {
        last["items"].as_array().is_some_and(|items| items.iter().any(|item| item["eventId"] == json!(PINNED)))
    })
    .await;
    assert_eq!(sent.last().unwrap()["items"][0]["eventId"], json!(PINNED), "{sent:#?}");
}

/// Canal rouvert alors que ses épinglés sont déjà suivis : leur tâche renvoie la liste (#1382).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_rouvert_recoit_encore_ses_epingles() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    pinned_event(&server, Duration::ZERO).await;
    sync(&bench, &server, pinned_sync("s2")).await;
    let service = bench.service.clone();
    service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    let before = pins_when(&bench, &server, "épinglé lu", |last| last["complete"] == json!(true)).await.len();
    assert!(before > 0);

    service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while bench.emitted("pins").len() <= before {
        assert!(Instant::now() < deadline, "rouvert : rien n'est reparti ({before} envois)");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let sent = bench.emitted("pins");
    assert_eq!(sent.last().unwrap()["items"][0]["eventId"], json!(PINNED), "{sent:#?}");
}

/// L'état du salon qui dit le niveau de pouvoir de l'utilisateur (`level`).
fn power_sync(batch: &str, level: u8) -> Value {
    state_sync(
        batch,
        vec![json!({
            "type": "m.room.power_levels", "state_key": "", "sender": OTHER, "event_id": "$droits",
            "origin_server_ts": 6, "content": { "users": { user_id(): level } },
        })],
    )
}

/// Un droit d'épingler que la synchronisation apporte après l'ouverture du canal : l'envoi qui
/// suit le dit (#1662). `session_with_room` ouvre déjà le canal : l'essai attend que tous les
/// envois de l'ouverture soient partis, celui de la réponse du serveur compris (`complete`).
/// L'envoi suivant ne peut alors venir que du droit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_droit_apporte_apres_l_ouverture_est_dit_par_l_envoi_suivant() {
    let server = mock_server().await;
    nothing_pinned_after(&server, Duration::ZERO).await;
    let bench = session_with_room(&server).await;
    let first = pins_when(&bench, &server, "ouverture", |last| last["complete"] == json!(true)).await;
    assert!(first.iter().all(|sent| sent["canPin"] == json!(false)), "{first:#?}");

    // Le droit arrive.
    sync(&bench, &server, power_sync("s2", 100)).await;
    let sent = pins_when(&bench, &server, "droit arrivé", |last| last["canPin"] == json!(true)).await;
    assert_eq!(sent.last().unwrap()["items"], json!([]), "{sent:#?}");

    // Le droit s'en va.
    let before = sent.len();
    sync(&bench, &server, power_sync("s3", 0)).await;
    let sent = pins_when(&bench, &server, "droit retiré", |last| last["canPin"] == json!(false)).await;
    assert!(sent.len() > before, "{sent:#?}");
}

/// Les droits du canal ouvert changent : l'interface en est prévenue, du salon, et les relit
/// (#1681).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_droit_change_dans_le_canal_ouvert_previent_l_interface() {
    let server = mock_server().await;
    nothing_pinned_after(&server, Duration::ZERO).await;
    let bench = session_with_room(&server).await;
    pins_when(&bench, &server, "ouverture", |last| last["complete"] == json!(true)).await;

    sync(&bench, &server, power_sync("s2", 100)).await;
    let told = bench
        .until_emitted(|| {
            bench
                .emitted("room-rights")
                .last()
                .filter(|last| *last == &json!(ROOM))
                .cloned()
                .ok_or_else(|| "le canal ouvert n'a pas prévenu l'interface".to_string())
        })
        .await;
    assert_eq!(told, json!(ROOM));
}

/// Les droits de ce salon ont changé : l'interface en est-elle prévenue ? `rights_changed` est
/// attendue : quand elle rend la main, tout est dit, et une absence se constate sans délai.
async fn told_of(bench: &Bench, room: &str) -> bool {
    let told = || bench.emitted("room-rights").iter().filter(|told| *told == &json!(room)).count();
    let before = told();
    bench.service.clone().rights_changed(RoomId::parse(room).unwrap()).await;
    told() > before
}

/// Seul un salon ouvert, ou en train de s'ouvrir, prévient l'interface (#1681). Un salon fermé ne
/// la réveille pas : à la première synchronisation, chaque salon passe par là.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn seul_un_salon_ouvert_ou_qui_s_ouvre_previent_l_interface() {
    let server = mock_server().await;
    nothing_pinned_after(&server, Duration::ZERO).await;
    let bench = session_with_room(&server).await;
    assert!(told_of(&bench, ROOM).await, "canal ouvert");
    assert!(!told_of(&bench, "!salon-ferme:localhost").await, "salon fermé");
    // Le début de l'identifiant du canal ouvert est celui d'un autre salon.
    let shorter = ROOM.strip_suffix("host").unwrap();
    assert!(!told_of(&bench, shorter).await, "identifiant qui commence celui du canal ouvert");

    bench.service.clone().timeline_close(ROOM.into(), None).await;
    assert!(!told_of(&bench, ROOM).await, "canal refermé");

    // Une ouverture en cours, du canal, de l'un de ses fils ou autour d'un message : l'interface le
    // montre déjà. Refusée, elle laisse sa clé.
    for key in
        [MatrixService::key(ROOM, None), MatrixService::key(ROOM, Some("$fil")), MatrixService::focusing_key(ROOM)]
    {
        let opening = Arc::new(Opening::new(false));
        let weak = Arc::downgrade(&opening);
        bench.service.active.lock().await.as_mut().unwrap().openings.insert(key.clone(), weak);
        assert!(told_of(&bench, ROOM).await, "ouverture en cours : {key}");
        assert!(!told_of(&bench, shorter).await, "ouverture d'un autre salon : {key}");
        drop(opening);
        assert!(!told_of(&bench, ROOM).await, "ouverture refusée : {key}");
    }
}
