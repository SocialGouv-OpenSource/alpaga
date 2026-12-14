//! Marques des nouveaux messages, côté moteur (#366, pour #358) : le nombre de
//! non-lus de chaque salon dans la liste envoyée à l'interface, et la dernière
//! position lue (`m.fully_read`, partagée avec Tchap web) à l'ouverture d'un
//! canal, qui avance quand on le quitte. Sur le banc d'essai de
//! `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::session_tests::{Bench, open_for, user_id};

/// Un canal avec des non-lus, et un autre, tout lu.
const UNREAD: &str = "!non-lus:localhost";
const READ: &str = "!lu:localhost";
const OTHER: &str = "@autre:localhost";

/// Une session ouverte sur le faux serveur, sans salon.
async fn open_session(server: &MatrixMockServer) -> Bench {
    server.mock_versions().ok().mount().await;
    // Salons non chiffrés : la timeline le vérifie auprès du serveur.
    server.mock_room_state_encryption().plain().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    bench
}

/// Une synchronisation classique : la base locale est la même à l'arrivée.
async fn sync(bench: &Bench, server: &MatrixMockServer, body: Value) {
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
}

fn state(kind: &str, key: &str, sender: &str, id: &str, content: Value) -> Value {
    json!({ "type": kind, "state_key": key, "sender": sender, "event_id": id, "origin_server_ts": 1, "content": content })
}

fn message(id: &str, ts: u64, body: &str) -> Value {
    json!({
        "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
        "content": { "msgtype": "m.text", "body": body },
    })
}

/// Un canal rejoint par vous et l'autre membre, avec ses messages, ses
/// compteurs du serveur et ses données propres.
fn room(messages: Vec<Value>, notifications: u64, highlights: u64, account_data: Vec<Value>) -> Value {
    let me = user_id();
    json!({
        "state": { "events": [
            state("m.room.create", "", OTHER, "$creation", json!({ "creator": OTHER, "room_version": "10" })),
            state("m.room.member", OTHER, OTHER, "$arrivee-autre", json!({ "membership": "join", "displayname": "Autre Membre" })),
            state("m.room.member", &me, &me, "$arrivee-moi", json!({ "membership": "join" })),
        ] },
        "timeline": { "events": messages, "limited": false, "prev_batch": "p0" },
        "unread_notifications": { "notification_count": notifications, "highlight_count": highlights },
        "account_data": { "events": account_data },
    })
}

/// La liste telle que l'interface la reçoit, dès que `ready` la juge à jour.
async fn rooms_when(bench: &Bench, what: &str, ready: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let rooms = serde_json::to_value(bench.service.rooms_snapshot()).unwrap();
        if ready(&rooms) {
            return rooms;
        }
        assert!(Instant::now() < deadline, "{what} : {rooms:#}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn channel<'a>(rooms: &'a Value, id: &str) -> Option<&'a Value> {
    rooms["channels"].as_array()?.iter().find(|room| room["id"] == id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nombre_de_non_lus_dans_la_liste_des_salons() {
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                UNREAD: room(vec![message("$a", 2, "Un"), message("$b", 3, "Deux")], 3, 1, vec![]),
                READ: room(vec![], 0, 0, vec![]),
            } },
        }),
    )
    .await;
    let rooms = rooms_when(&bench, "les deux canaux", |rooms| {
        channel(rooms, UNREAD).is_some() && channel(rooms, READ).is_some()
    })
    .await;

    // Le compteur du serveur, quand le SDK n'a pas vu tous les messages.
    let unread = channel(&rooms, UNREAD).unwrap();
    assert_eq!((&unread["unread"], &unread["unreadCount"], &unread["mentions"]), (&json!(true), &json!(3), &json!(1)));
    let read = channel(&rooms, READ).unwrap();
    assert_eq!((&read["unread"], &read["unreadCount"], &read["mentions"]), (&json!(false), &json!(0), &json!(0)));
}

/// Messages du canal envoyés à l'interface, et son repère de lecture.
fn timeline_of(bench: &Bench, room: &str) -> Option<(Vec<(String, String)>, Value)> {
    let updates = bench.emitted("timeline");
    let last = updates.iter().rev().find(|update| update["roomId"] == room && update["threadRoot"].is_null())?;
    let items = last["items"]
        .as_array()?
        .iter()
        .filter_map(|m| Some((m["id"].as_str()?.to_owned(), m["eventId"].as_str()?.to_owned())))
        .collect();
    Some((items, last["readMarker"].clone()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repere_de_lecture_a_l_ouverture_puis_avance_en_quittant() {
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    // Lu jusqu'au premier message, sur Tchap web : les deux suivants sont nouveaux.
    let fully_read = json!({ "type": "m.fully_read", "content": { "event_id": "$premier" } });
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                UNREAD: room(
                    vec![message("$premier", 2, "Lu"), message("$deuxieme", 3, "Nouveau"), message("$troisieme", 4, "Nouveau aussi")],
                    2,
                    0,
                    vec![fully_read],
                ),
            } },
        }),
    )
    .await;
    Mock::given(method("POST"))
        .and(path_regex(r"/receipt/m\.fully_read/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;

    bench.service.clone().timeline_open(UNREAD.to_owned(), None).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let (items, marker) = loop {
        if let Some((items, marker)) = timeline_of(&bench, UNREAD)
            && items.len() == 3
            && !marker.is_null()
        {
            break (items, marker);
        }
        assert!(Instant::now() < deadline, "timeline : {:?}", timeline_of(&bench, UNREAD));
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    // Le repère va avant le premier message arrivé depuis la dernière lecture.
    let second = items.iter().find(|(_, event)| event == "$deuxieme").map(|(id, _)| id.clone());
    assert_eq!(marker.as_str(), second.as_deref());

    // En quittant le canal, la dernière position lue avance jusqu'au dernier message.
    bench.service.timeline_close(UNREAD.to_owned(), None).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let sent: Vec<String> = server
            .server()
            .received_requests()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|request| {
                request.method.as_str() == "POST" && request.url.path().contains("/receipt/m.fully_read/")
            })
            .map(|request| request.url.path().to_owned())
            .collect();
        if let Some(sent) = sent.first() {
            assert!(sent.ends_with("troisieme"), "position envoyée : {sent}");
            return;
        }
        assert!(Instant::now() < deadline, "la dernière position lue n'a pas avancé");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
