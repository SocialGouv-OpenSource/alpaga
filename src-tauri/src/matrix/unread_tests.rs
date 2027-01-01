//! Marques des nouveaux messages, côté moteur (#366, pour #358) : le nombre de
//! non-lus de chaque salon dans la liste envoyée à l'interface, hors fils, et
//! la dernière position lue (`m.fully_read`, partagée avec Tchap web) à
//! l'ouverture d'un canal, qui avance quand on le quitte. Sur le banc d'essai
//! de `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
    test_utils::{
        mocks::{MatrixMockServer, RoomRelationsResponseTemplate},
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::session_tests::{Bench, open_for, user_id};

pub(super) const OTHER: &str = "@autre:localhost";
/// Accusé `m.fully_read` : la dernière position lue qui avance.
const FULLY_READ: &str = r"/receipt/m\.fully_read/";

/// Une session ouverte sur le faux serveur, sans salon.
///
/// La synchronisation glissante de l'app y reçoit la réponse sans rien de
/// neuf du banc (`mock_server()`) : refusée, elle ferait vider le cache
/// d'événements au bout de 5 s : les messages des salons disparaissent, la
/// timeline ne les montre plus et les mentions recomptent à zéro (#1125,
/// comme #1298).
pub(super) async fn open_session(server: &MatrixMockServer) -> Bench {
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
pub(super) async fn sync(bench: &Bench, server: &MatrixMockServer, body: Value) {
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
}

pub(super) fn state(kind: &str, key: &str, sender: &str, id: &str, content: Value) -> Value {
    json!({ "type": kind, "state_key": key, "sender": sender, "event_id": id, "origin_server_ts": 1, "content": content })
}

pub(super) fn message(sender: &str, id: &str, ts: u64, body: &str) -> Value {
    json!({
        "type": "m.room.message", "sender": sender, "event_id": id, "origin_server_ts": ts,
        "content": { "msgtype": "m.text", "body": body },
    })
}

/// Une réponse dans le fil de `root`.
pub(super) fn reply(id: &str, ts: u64, root: &str) -> Value {
    json!({
        "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
        "content": {
            "msgtype": "m.text", "body": "Réponse dans le fil",
            "m.relates_to": { "rel_type": "m.thread", "event_id": root, "is_falling_back": true, "m.in_reply_to": { "event_id": root } },
        },
    })
}

/// Votre accusé de lecture public, sur `event`.
pub(super) fn read_up_to(event: &str) -> Value {
    json!({ "type": "m.receipt", "content": { event: { "m.read": { user_id(): { "ts": 1000 } } } } })
}

/// La dernière position lue du compte, sur `event`.
fn fully_read(event: &str) -> Value {
    json!({ "type": "m.fully_read", "content": { "event_id": event } })
}

/// Un canal rejoint par vous et l'autre membre : ses messages, le compteur du
/// serveur, vos accusés et ses données propres.
pub(super) fn room(messages: Vec<Value>, notifications: u64, receipts: Vec<Value>, account_data: Vec<Value>) -> Value {
    let me = user_id();
    json!({
        "state": { "events": [
            state("m.room.create", "", OTHER, "$creation", json!({ "creator": OTHER, "room_version": "10" })),
            state("m.room.member", OTHER, OTHER, "$arrivee-autre", json!({ "membership": "join", "displayname": "Autre Membre" })),
            state("m.room.member", &me, &me, "$arrivee-moi", json!({ "membership": "join" })),
        ] },
        "timeline": { "events": messages, "limited": false, "prev_batch": "p0" },
        "unread_notifications": { "notification_count": notifications, "highlight_count": 0 },
        "ephemeral": { "events": receipts },
        "account_data": { "events": account_data },
    })
}

/// La liste telle que l'interface la reçoit, dès que `ready` la juge à jour.
pub(super) async fn rooms_when(bench: &Bench, what: &str, ready: impl Fn(&Value) -> bool) -> Value {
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

pub(super) fn channel<'a>(rooms: &'a Value, id: &str) -> Option<&'a Value> {
    rooms["channels"].as_array()?.iter().find(|room| room["id"] == id)
}

/// Messages d'une timeline envoyés à l'interface (identifiant, événement), et
/// son repère de lecture.
pub(super) fn timeline_of(bench: &Bench, room: &str, thread: Option<&str>) -> Option<(Vec<(String, String)>, Value)> {
    let updates = bench.emitted("timeline");
    let last =
        updates.iter().rev().find(|update| update["roomId"] == room && update["threadRoot"].as_str() == thread)?;
    let items = last["items"]
        .as_array()?
        .iter()
        .filter_map(|m| Some((m["id"].as_str()?.to_owned(), m["eventId"].as_str()?.to_owned())))
        .collect();
    Some((items, last["readMarker"].clone()))
}

/// Attend une timeline de `count` messages, et la rend.
pub(super) async fn timeline_with(
    bench: &Bench,
    room: &str,
    thread: Option<&str>,
    count: usize,
) -> (Vec<(String, String)>, Value) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some((items, marker)) = timeline_of(bench, room, thread)
            && items.len() >= count
        {
            return (items, marker);
        }
        assert!(Instant::now() < deadline, "timeline de {room} : {:?}", timeline_of(bench, room, thread));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Chemins des accusés `m.fully_read` reçus par le faux serveur.
async fn fully_read_sent(server: &MatrixMockServer) -> Vec<String> {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|request| request.method.as_str() == "POST" && request.url.path().contains("/receipt/m.fully_read/"))
        .map(|request| request.url.path().to_owned())
        .collect()
}

async fn accept_fully_read(server: &MatrixMockServer) {
    Mock::given(method("POST"))
        .and(path_regex(FULLY_READ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_lus_de_la_conversation_principale_hors_fils() {
    const MUTED: &str = "!sourdine:localhost";
    const READ: &str = "!lu:localhost";
    const THREAD_ONLY: &str = "!fil-seul:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                // En sourdine : le serveur ne compte rien, le SDK compte les deux messages.
                MUTED: room(vec![message(OTHER, "$s1", 2, "Un"), message(OTHER, "$s2", 3, "Deux")], 0, vec![], vec![]),
                // Tout lu.
                READ: room(
                    vec![message(OTHER, "$l1", 2, "Un"), message(OTHER, "$l2", 3, "Deux")],
                    0,
                    vec![read_up_to("$l2")],
                    vec![],
                ),
                // La conversation principale est lue ; seule une réponse de fil ne l'est
                // pas, et le serveur la compte : le nombre n'en tient pas compte.
                THREAD_ONLY: room(
                    vec![message(OTHER, "$racine", 2, "Racine"), reply("$reponse", 3, "$racine")],
                    1,
                    vec![read_up_to("$racine")],
                    vec![],
                ),
            } },
        }),
    )
    .await;
    let rooms = rooms_when(&bench, "les trois canaux", |rooms| {
        [MUTED, READ, THREAD_ONLY].iter().all(|id| channel(rooms, id).is_some())
            && channel(rooms, MUTED).is_some_and(|room| room["unreadCount"] == json!(2))
    })
    .await;

    let muted = channel(&rooms, MUTED).unwrap();
    assert_eq!((&muted["unread"], &muted["unreadCount"]), (&json!(true), &json!(2)));
    let read = channel(&rooms, READ).unwrap();
    assert_eq!((&read["unread"], &read["unreadCount"]), (&json!(false), &json!(0)));
    assert_eq!(channel(&rooms, THREAD_ONLY).unwrap()["unreadCount"], json!(0));
}

/// Une réponse dans un fil, seule nouveauté d'un canal (#1740) : le canal reste
/// lu, sans nombre ni mention (#502), et le moteur donne l'heure de la réponse,
/// d'où l'interface tire sa marque. Une deuxième réponse dans ce fil déjà non lu
/// avance cette heure. Un message ordinaire, lui, rend son canal non lu.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_reponse_de_fil_seule_donne_son_heure_et_laisse_le_canal_lu() {
    const THREAD_ONLY: &str = "!fil-seul:localhost";
    const PLAIN: &str = "!message:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                THREAD_ONLY: room(
                    vec![message(OTHER, "$racine", 2, "Racine"), reply("$reponse", 3, "$racine")],
                    1,
                    vec![read_up_to("$racine")],
                    vec![],
                ),
                PLAIN: room(
                    vec![message(OTHER, "$m1", 2, "Lu"), message(OTHER, "$m2", 3, "Nouveau")],
                    1,
                    vec![read_up_to("$m1")],
                    vec![],
                ),
            } },
        }),
    )
    .await;
    let rooms = rooms_when(&bench, "le fil non lu et le message non lu", |rooms| {
        channel(rooms, THREAD_ONLY).is_some_and(|room| room["unreadThreads"] == json!(["$racine"]))
            && channel(rooms, PLAIN).is_some_and(|room| room["unreadCount"] == json!(1))
    })
    .await;

    let signals = |id: &str| {
        let room = channel(&rooms, id).unwrap();
        (room["unread"].clone(), room["unreadCount"].clone(), room["mentions"].clone())
    };
    assert_eq!(signals(THREAD_ONLY), (json!(false), json!(0), json!(0)));
    assert_eq!(signals(PLAIN), (json!(true), json!(1), json!(0)));
    assert_eq!(channel(&rooms, THREAD_ONLY).unwrap()["unreadThreadTs"], json!({ "$racine": 3 }));
    assert_eq!(channel(&rooms, PLAIN).unwrap()["unreadThreadTs"], json!({}));

    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s2",
            "rooms": { "join": {
                THREAD_ONLY: room(vec![reply("$reponse-2", 7, "$racine")], 2, vec![], vec![]),
            } },
        }),
    )
    .await;
    let rooms = rooms_when(&bench, "l'heure de la deuxième réponse", |rooms| {
        channel(rooms, THREAD_ONLY).is_some_and(|room| room["unreadThreadTs"] == json!({ "$racine": 7 }))
    })
    .await;
    assert_eq!(channel(&rooms, THREAD_ONLY).unwrap()["unread"], json!(false));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repere_de_lecture_a_l_ouverture_puis_avance_en_quittant() {
    const ROOM: &str = "!repere:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    // Lu jusqu'au premier message, sur Tchap web. Votre message qui suit ne compte
    // pas : le repère va au suivant de l'autre membre.
    let me = user_id();
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                ROOM: room(
                    vec![
                        message(OTHER, "$premier", 2, "Lu"),
                        message(&me, "$mien", 3, "Ma réponse"),
                        message(OTHER, "$deuxieme", 4, "Nouveau"),
                        message(OTHER, "$troisieme", 5, "Nouveau aussi"),
                    ],
                    2,
                    vec![],
                    vec![fully_read("$premier")],
                ),
            } },
        }),
    )
    .await;
    accept_fully_read(&server).await;

    bench.service.clone().timeline_open(ROOM.to_owned(), None).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let (items, marker) = loop {
        if let Some((items, marker)) = timeline_of(&bench, ROOM, None)
            && items.len() == 4
            && !marker.is_null()
        {
            break (items, marker);
        }
        assert!(Instant::now() < deadline, "timeline : {:?}", timeline_of(&bench, ROOM, None));
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    // Le repère va avant le premier message arrivé d'un autre depuis la dernière lecture.
    let second = items.iter().find(|(_, event)| event == "$deuxieme").map(|(id, _)| id.clone());
    assert_eq!(marker.as_str(), second.as_deref());

    // En quittant le canal, la dernière position lue avance jusqu'au dernier message.
    bench.service.timeline_close(ROOM.to_owned(), None).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(sent) = fully_read_sent(&server).await.first() {
            assert!(sent.ends_with("troisieme"), "position envoyée : {sent}");
            return;
        }
        assert!(Instant::now() < deadline, "la dernière position lue n'a pas avancé");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pas_de_repere_si_tout_est_lu_ou_si_la_position_n_est_pas_chargee() {
    const ALL_READ: &str = "!tout-lu:localhost";
    const NOT_LOADED: &str = "!position-ancienne:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let messages = |prefix: &str| (1..=3).map(|n| message(OTHER, &format!("${prefix}{n}"), n + 1, "Message")).collect();
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                ALL_READ: room(messages("t"), 0, vec![], vec![fully_read("$t3")]),
                // Une position plus ancienne que les messages chargés.
                NOT_LOADED: room(messages("a"), 3, vec![], vec![fully_read("$plus-ancien")]),
            } },
        }),
    )
    .await;

    for room in [ALL_READ, NOT_LOADED] {
        bench.service.clone().timeline_open(room.to_owned(), None).await.unwrap();
        timeline_with(&bench, room, None, 3).await;
        // Le temps que le SDK place un repère, s'il devait le faire.
        tokio::time::sleep(Duration::from_millis(300)).await;
        let (_, marker) = timeline_of(&bench, room, None).unwrap();
        assert!(marker.is_null(), "{room} : repère inattendu {marker}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_fil_n_a_pas_de_repere_et_le_fermer_n_avance_rien() {
    const ROOM: &str = "!fil:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                ROOM: room(
                    vec![message(OTHER, "$racine", 2, "Racine"), reply("$reponse", 3, "$racine")],
                    1,
                    vec![],
                    vec![fully_read("$racine")],
                ),
            } },
        }),
    )
    .await;
    accept_fully_read(&server).await;
    server.mock_room_relations().ok(RoomRelationsResponseTemplate::default()).mount().await;

    bench.service.clone().timeline_open(ROOM.to_owned(), Some("$racine".to_owned())).await.unwrap();
    let (_, marker) = timeline_with(&bench, ROOM, Some("$racine"), 1).await;
    assert!(marker.is_null(), "repère dans un fil : {marker}");

    bench.service.timeline_close(ROOM.to_owned(), Some("$racine".to_owned())).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(fully_read_sent(&server).await, Vec::<String>::new(), "fermer un fil a avancé la position lue");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn en_arriere_plan_la_position_lue_du_canal_ouvert_avance_pas_celle_de_ses_fils() {
    const ROOM: &str = "!ouvert:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                ROOM: room(
                    vec![
                        message(OTHER, "$racine", 2, "Racine"),
                        message(OTHER, "$deuxieme", 3, "Nouveau"),
                        reply("$reponse", 4, "$racine"),
                    ],
                    2,
                    vec![],
                    vec![fully_read("$racine")],
                ),
            } },
        }),
    )
    .await;
    accept_fully_read(&server).await;
    server.mock_room_relations().ok(RoomRelationsResponseTemplate::default()).mount().await;

    // Le canal et un de ses fils sont ouverts ; l'app passe en arrière-plan (#390).
    bench.service.clone().timeline_open(ROOM.to_owned(), None).await.unwrap();
    timeline_with(&bench, ROOM, None, 2).await;
    bench.service.clone().timeline_open(ROOM.to_owned(), Some("$racine".to_owned())).await.unwrap();
    bench.service.advance_read_markers().await;

    // Une seule position lue envoyée : celle du canal, jusqu'à son dernier message.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let sent = fully_read_sent(&server).await;
        if !sent.is_empty() {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let sent = fully_read_sent(&server).await;
            assert_eq!(sent.len(), 1, "positions envoyées : {sent:?}");
            assert!(sent[0].ends_with("deuxieme"), "position envoyée : {}", sent[0]);
            return;
        }
        assert!(Instant::now() < deadline, "la dernière position lue n'a pas avancé");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
