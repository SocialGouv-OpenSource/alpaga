//! « Mes fils » (#113) : les fils où l'utilisateur a participé, demandés au
//! serveur salon par salon, lus ou non lus d'après les accusés de lecture,
//! puis rafraîchis après une réponse ; et l'accusé de lecture envoyé quand on
//! lit un canal. Sur le banc d'essai de `session_tests` : faux serveur Matrix,
//! faux hôte, sans réseau.

use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, MockGuard, ResponseTemplate,
            matchers::{method, path, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::session_tests::{Bench, open_for, user_id};

/// Le salon du faux serveur, déjà rejoint par l'utilisateur.
const ROOM: &str = "!fils-essai:localhost";
/// L'autre membre du salon.
const OTHER: &str = "@autre:localhost";
/// Un fil dont la dernière réponse est plus récente que l'accusé de lecture.
const ROOT_UNREAD: &str = "$racine-non-lue";
const REPLY_UNREAD: &str = "$reponse-non-lue";
/// Un fil lu jusqu'à sa dernière réponse, par un accusé propre au fil.
const ROOT_READ: &str = "$racine-lue";
const REPLY_READ: &str = "$reponse-lue";
/// Messages du canal : le premier est lu, le dernier pas encore.
const EARLIER: &str = "$ancien-message";
const LATEST: &str = "$dernier-message";

/// Le salon tel que le serveur l'envoie à la synchronisation : les deux
/// membres, deux messages de l'autre membre, et les accusés de l'utilisateur.
fn sync_response() -> Value {
    let me = user_id();
    let me = me.as_str();
    let state = |kind: &str, key: &str, sender: &str, id: &str, ts: u64, content: Value| json!({ "type": kind, "state_key": key, "sender": sender, "event_id": id, "origin_server_ts": ts, "content": content });
    let message = |id: &str, ts: u64, body: &str| {
        json!({
            "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
            "content": { "msgtype": "m.text", "body": body },
        })
    };
    json!({
        "next_batch": "s1",
        "rooms": { "join": { ROOM: {
            "state": { "events": [
                state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
                state("m.room.member", OTHER, OTHER, "$arrivee-autre", 2, json!({ "membership": "join", "displayname": "Autre Membre" })),
                state("m.room.member", me, me, "$arrivee-moi", 3, json!({ "membership": "join" })),
            ] },
            "timeline": {
                "events": [message(EARLIER, 5, "Bonjour"), message(LATEST, 40, "Où en est-on ?")],
                "limited": false,
                "prev_batch": "p0",
            },
            // Le fil lu jusqu'à sa dernière réponse, et le canal lu jusqu'au
            // premier message.
            "ephemeral": { "events": [{ "type": "m.receipt", "content": {
                REPLY_READ: { "m.read": { me: { "ts": 50, "thread_id": ROOT_READ } } },
                EARLIER: { "m.read": { me: { "ts": 20 } } },
            } }] },
        } } },
    })
}

/// Racine d'un fil telle que la liste du serveur la donne, avec le résumé du
/// fil : nombre de réponses et dernière réponse.
fn thread_root(root: &str, body: &str, count: u32, reply: &str, reply_sender: &str, reply_ts: u64) -> Value {
    json!({
        "type": "m.room.message", "sender": OTHER, "event_id": root, "origin_server_ts": 1, "room_id": ROOM,
        "content": { "msgtype": "m.text", "body": body },
        "unsigned": { "m.relations": { "m.thread": {
            "latest_event": {
                "type": "m.room.message", "sender": reply_sender, "event_id": reply, "origin_server_ts": reply_ts,
                "room_id": ROOM,
                "content": {
                    "msgtype": "m.text", "body": "Réponse",
                    "m.relates_to": { "rel_type": "m.thread", "event_id": root },
                },
            },
            "count": count,
            "current_user_participated": true,
        } } },
    })
}

/// Une session ouverte sur le faux serveur, avec le salon synchronisé.
async fn session_with_room(server: &MatrixMockServer) -> Bench {
    server.mock_versions().ok().mount().await;
    server.mock_room_state_encryption().plain().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());

    // Synchronisation classique, plus simple à simuler que la synchronisation
    // glissante de l'app : même base locale à l'arrivée.
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sync_response()))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
    bench
}

/// Le serveur liste ces fils pour le salon (`GET /rooms/{id}/threads`).
async fn threads_listed(server: &MatrixMockServer, chunk: Value) -> MockGuard {
    Mock::given(method("GET"))
        .and(path_regex(r"^/_matrix/client/v1/rooms/[^/]+/threads$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": chunk })))
        .mount_as_scoped(server.server())
        .await
}

/// Nombre de demandes de la liste des fils reçues par le faux serveur.
async fn thread_requests(server: &MatrixMockServer) -> usize {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|request| request.method.as_str() == "GET" && request.url.path().ends_with("/threads"))
        .count()
}

/// « Mes fils » tels que l'interface les reçoit, une fois la passe sur les
/// salons finie.
async fn participated(bench: &Bench) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let update = serde_json::to_value(bench.service.clone().participated_threads().await.unwrap()).unwrap();
        if update["loading"] == json!(false) {
            return update;
        }
        assert!(Instant::now() < deadline, "passe sur les salons trop longue : {update:#}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Un fil de « Mes fils », par sa racine.
fn thread<'a>(update: &'a Value, root: &str) -> &'a Value {
    update["items"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["root"]["eventId"] == root))
        .unwrap_or_else(|| panic!("fil {root} absent : {update:#}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mes_fils_lus_non_lus_puis_rafraichis() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    let listed = threads_listed(
        &server,
        json!([
            thread_root(ROOT_UNREAD, "Question ouverte ?", 2, REPLY_UNREAD, OTHER, 30),
            thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35),
        ]),
    )
    .await;

    // Les deux fils, la réponse la plus récente d'abord.
    let update = participated(&bench).await;
    assert_eq!(update["items"].as_array().map(Vec::len), Some(2), "{update:#}");
    assert_eq!(update["items"][0]["root"]["eventId"], ROOT_READ);
    let unread = thread(&update, ROOT_UNREAD);
    assert_eq!(unread["roomId"], ROOM);
    assert_eq!(unread["root"]["body"], "Question ouverte ?");
    assert_eq!(unread["root"]["senderName"], "Autre Membre");
    assert_eq!(unread["root"]["thread"], json!({ "count": 2, "latestTs": 30, "latestSender": "Autre Membre" }));
    // Réponse plus récente que l'accusé du canal : à lire. L'autre fil est lu
    // jusqu'à sa dernière réponse.
    assert_eq!(unread["unread"], json!(true));
    assert_eq!(thread(&update, ROOT_READ)["unread"], json!(false));

    // Rouvrir la vue ne redemande rien au serveur : une passe par minute au plus.
    assert_eq!(thread_requests(&server).await, 1);
    participated(&bench).await;
    assert_eq!(thread_requests(&server).await, 1);

    // L'utilisateur répond dans le premier fil : le salon est redemandé, et le
    // fil remonte en tête, avec une réponse de plus, sans rien à lire.
    drop(listed);
    let _listed = threads_listed(
        &server,
        json!([
            thread_root(ROOT_UNREAD, "Question ouverte ?", 3, "$ma-reponse", &user_id(), 60),
            thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35),
        ]),
    )
    .await;
    bench.service.clone().refresh_participated(ROOM.to_owned()).await.unwrap();
    assert_eq!(thread_requests(&server).await, 2);
    let update = participated(&bench).await;
    assert_eq!(update["items"][0]["root"]["eventId"], ROOT_UNREAD, "{update:#}");
    assert_eq!(update["items"][0]["root"]["thread"]["count"], 3);
    assert_eq!(update["items"][0]["unread"], json!(false));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accuse_de_lecture_du_canal() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    Mock::given(method("POST"))
        .and(path_regex(r"/receipt/m\.read/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;

    // Le canal affiché jusqu'à son dernier message, puis lu.
    let timeline = bench.service.timeline(ROOM, None).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let shown: Vec<String> =
            timeline.items().await.iter().filter_map(|item| Some(item.as_event()?.event_id()?.to_string())).collect();
        if shown.last().map(String::as_str) == Some(LATEST) {
            break;
        }
        assert!(Instant::now() < deadline, "messages affichés : {shown:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    bench.service.clone().mark_read(ROOM.to_owned(), None).await.unwrap();

    // Un seul accusé, pour le dernier message.
    let receipts: Vec<String> = server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|request| request.method.as_str() == "POST" && request.url.path().contains("/receipt/m.read/"))
        .map(|request| request.url.path().to_owned())
        .collect();
    assert_eq!(receipts.len(), 1, "{receipts:?}");
    let event = receipts[0].rsplit('/').next().unwrap_or_default();
    assert!(event == LATEST || event == LATEST.replacen('$', "%24", 1), "{receipts:?}");
}
