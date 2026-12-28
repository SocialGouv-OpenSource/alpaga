//! Mentions récentes (#629) : un message qui mentionne l'utilisateur, jugé
//! « highlight » par le SDK avec les règles du compte, rejoint le journal de
//! l'appareil ; un autre message n'y entre pas. Sur le banc d'essai de
//! `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use std::time::{Duration, Instant};

use matrix_sdk::test_utils::wiremock::{
    Mock, ResponseTemplate,
    matchers::{method, path},
};
use serde_json::{Value, json};

use super::{
    rooms_tests::{joined, open_session, state, sync},
    session_tests::user_id,
};

const ROOM: &str = "!mentions:localhost";
const OTHER: &str = "@autre:localhost";

fn message(id: &str, ts: u64, body: &str, mentions: Value) -> Value {
    json!({
        "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
        "content": { "msgtype": "m.text", "body": body, "m.mentions": mentions },
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_mention_rejoint_le_journal() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let mut room = joined(
        vec![
            state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
            state(
                "m.room.member",
                OTHER,
                OTHER,
                "$arrivee-autre",
                2,
                json!({ "membership": "join", "displayname": "Autre Membre" }),
            ),
            state("m.room.member", &me, &me, "$arrivee-moi", 3, json!({ "membership": "join" })),
        ],
        Vec::new(),
    );
    room["timeline"]["events"] = json!([
        message("$pour-moi", 10, "Tu peux relire ?", json!({ "user_ids": [me] })),
        message("$pour-tous", 11, "Réunion à 10 h", json!({})),
    ]);
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: room } } })).await;

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let list = bench.service.clone().mentions_list().await.unwrap();
        let keys: Vec<&str> = list.iter().map(|m| m.key.as_str()).collect();
        if keys == ["$pour-moi"] {
            assert_eq!(list[0].room_id, ROOM);
            assert_eq!(list[0].sender_name, "Autre Membre");
            assert_eq!(list[0].body, "Tu peux relire ?");
            return;
        }
        assert!(Instant::now() < deadline, "journal : {keys:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Le salon, connu par la synchronisation, sans message.
fn room_state() -> Value {
    let me = user_id();
    joined(
        vec![
            state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
            state(
                "m.room.member",
                OTHER,
                OTHER,
                "$arrivee-autre",
                2,
                json!({ "membership": "join", "displayname": "Autre Membre" }),
            ),
            state("m.room.member", &me, &me, "$arrivee-moi", 3, json!({ "membership": "join" })),
        ],
        Vec::new(),
    )
}

/// L'historique d'avant le journal : les notifications du serveur, jugées avec
/// les règles du compte, une fois par session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn l_historique_vient_des_notifications_du_serveur_une_fois() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: room_state() } } })).await;
    let me = user_id();
    let notified =
        |event: Value| json!({ "actions": ["notify"], "event": event, "read": true, "room_id": ROOM, "ts": 5 });
    Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/notifications"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "notifications": [
            notified(message("$ancienne", 4, "Tu as vu le compte rendu ?", json!({ "user_ids": [me] }))),
            notified(message("$banale", 5, "Bonne journée", json!({}))),
        ] })))
        .mount(server.server())
        .await;

    bench.service.backfill_once().await.unwrap();
    let keys: Vec<String> = bench.service.clone().mentions_list().await.unwrap().into_iter().map(|m| m.key).collect();
    assert_eq!(keys, ["$ancienne"], "seul le message qui mentionne l'utilisateur");

    // Une seconde fois : rien n'est redemandé au serveur.
    bench.service.backfill_once().await.unwrap();
    let asked = server.server().received_requests().await.unwrap_or_default();
    let count = asked.iter().filter(|request| request.url.path() == "/_matrix/client/v3/notifications").count();
    assert_eq!(count, 1, "l'historique n'est repris qu'une fois");
}

/// Une mention dans un fil : un message de fil, qui porte un `m.in_reply_to`
/// de repli (`is_falling_back`), garde ses lignes citées tapées ; une vraie
/// réponse dans un fil perd sa citation de repli.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_mention_dans_un_fil_ne_perd_que_la_citation_d_une_reponse() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let in_thread = |id: &str, ts: u64, body: &str, falling_back: bool| {
        let mut event = message(id, ts, body, json!({ "user_ids": [me] }));
        event["content"]["m.relates_to"] = json!({
            "rel_type": "m.thread", "event_id": "$racine", "is_falling_back": falling_back,
            "m.in_reply_to": { "event_id": "$question" },
        });
        event
    };
    let mut room = room_state();
    room["timeline"]["events"] = json!([
        in_thread("$fil", 10, "> <3 merci\n\nTu peux relire ?", true),
        in_thread("$reponse", 11, "> <@julie:localhost> On relit ?\n\nOui, à 14 h", false),
        // Une réponse montrée dans le fil (Element Android) : citation de repli sous le repli de fil.
        in_thread("$android", 12, "> <@julie:localhost> Le badge marche ?\n\nOui", true),
    ]);
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: room } } })).await;

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let list = bench.service.clone().mentions_list().await.unwrap();
        let mut bodies: Vec<(&str, &str)> = list.iter().map(|m| (m.key.as_str(), m.body.as_str())).collect();
        bodies.sort_unstable();
        if bodies.len() == 3 {
            assert_eq!(
                bodies,
                [("$android", "Oui"), ("$fil", "> <3 merci\n\nTu peux relire ?"), ("$reponse", "Oui, à 14 h")]
            );
            return;
        }
        assert!(Instant::now() < deadline, "journal : {bodies:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
