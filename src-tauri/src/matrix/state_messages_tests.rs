//! Messages d'état (#359) : dans « X a rejoint le canal », le nom vient d'un
//! autre compte. Il arrive à l'interface isolé du texte d'Alpaga (U+2068 à
//! U+2069), sans ses propres caractères de contrôle du sens d'écriture. Sur le
//! banc d'essai de `session_tests` : faux serveur Matrix, sans réseau.

use crate::matrix::session_tests::mock_server;
use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
    test_utils::wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path},
    },
};
use serde_json::{Value, json};

use super::session_tests::{Bench, open_for, quiet_sliding_sync, user_id};

const ROOM: &str = "!salon-etat:localhost";

/// Le salon, puis trois arrivées : un nom piégé (un isolat fermé, puis un
/// forçage de droite à gauche), un nom arabe, et un nom fait seulement de
/// contrôles.
fn sync_response() -> Value {
    let me = user_id();
    let member = |user: &str, id: &str, ts: u64, name: &str| {
        json!({
            "type": "m.room.member", "state_key": user, "sender": user, "event_id": id, "origin_server_ts": ts,
            "content": { "membership": "join", "displayname": name },
        })
    };
    json!({
        "next_batch": "s1",
        "rooms": { "join": { ROOM: {
            "state": { "events": [
                { "type": "m.room.create", "state_key": "", "sender": me, "event_id": "$creation", "origin_server_ts": 1,
                  "content": { "creator": me, "room_version": "10" } },
                member(&me, "$moi", 2, "Moi"),
            ] },
            "timeline": {
                "events": [
                    member("@julie:localhost", "$julie", 3, "Julie\u{2069}\u{202E}eilA"),
                    member("@salma:localhost", "$salma", 4, "سلمى"),
                    member("@vide:localhost", "$vide", 5, "\u{202E}\u{2066}"),
                ],
                "limited": false,
                "prev_batch": "p0",
            },
        } } },
    })
}

/// Textes des messages d'état envoyés à l'interface pour le salon.
fn state_texts(bench: &Bench) -> Vec<String> {
    let updates = bench.emitted("timeline");
    let Some(last) = updates.iter().rev().find(|update| update["roomId"] == ROOM) else { return Vec::new() };
    last["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["kind"] == "membership")
        .filter_map(|item| item["body"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nom_isole_dans_les_messages_d_etat() {
    let server = mock_server().await;
    // La synchronisation glissante de l'app reçoit une réponse sans rien de
    // neuf : refusée, elle ferait vider le cache d'événements au bout de 5 s,
    // et la timeline ne montrerait plus rien (#1425).
    quiet_sliding_sync(&server).await;
    server.mock_versions().ok().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());

    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sync_response()))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
    bench.service.clone().timeline_open(ROOM.to_owned(), None).await.unwrap();

    let expected = [
        "\u{2068}JulieeilA\u{2069} a rejoint le canal",
        "\u{2068}سلمى\u{2069} a rejoint le canal",
        // Sans nom lisible : celui tiré de l'identifiant.
        "\u{2068}vide\u{2069} a rejoint le canal",
    ];
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let texts = state_texts(&bench);
        if texts.len() >= expected.len() {
            assert_eq!(texts, expected);
            return;
        }
        assert!(Instant::now() < deadline, "messages d'état envoyés : {texts:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
