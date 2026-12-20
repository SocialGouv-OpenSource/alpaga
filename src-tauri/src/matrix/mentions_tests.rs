//! Mentions récentes (#629) : un message qui mentionne l'utilisateur, jugé
//! « highlight » par le SDK avec les règles du compte, rejoint le journal de
//! l'appareil ; un autre message n'y entre pas. Sur le banc d'essai de
//! `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::time::{Duration, Instant};

use matrix_sdk::test_utils::mocks::MatrixMockServer;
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
    let server = MatrixMockServer::new().await;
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
