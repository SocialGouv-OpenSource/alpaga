//! Essais de `trust.rs` (#1730) : un vrai message chiffré, d'un autre client du SDK à
//! Alpaga, par le faux serveur ; l'appareil de son auteur n'est signé qu'ensuite.

use std::time::{Duration, Instant};

use matrix_sdk::{
    Client,
    deserialized_responses::AlgorithmInfo,
    ruma::{EventId, UserId, events::room::message::RoomMessageEventContent, room_id},
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path},
        },
    },
};
use serde_json::{Value, json};

use super::*;
use crate::{
    matrix::{
        rooms_tests::{joined, state},
        session_tests::{Bench, mock_server, user_id as own_id},
    },
    storage::StoredSession,
};

const ROOM: &str = "!salon:localhost";
const PEER: &str = "@autre:localhost";

#[test]
fn seul_l_appareil_est_signale_pas_la_personne() {
    let said = |state| {
        of(&EncryptionInfo {
            sender: UserId::parse(PEER).unwrap(),
            sender_device: None,
            forwarder: None,
            algorithm_info: AlgorithmInfo::OlmV1Curve25519AesSha2 { curve25519_public_key_base64: "CLE".into() },
            verification_state: state,
        })
    };
    assert_eq!(said(VerificationState::Verified), None);
    for (level, expected) in [
        (VerificationLevel::UnsignedDevice, Some("unsignedDevice")),
        (VerificationLevel::None(DeviceLinkProblem::MissingDevice), Some("unknownDevice")),
        (VerificationLevel::MismatchedSender, Some("mismatchedSender")),
        (VerificationLevel::None(DeviceLinkProblem::InsecureSource), None),
        (VerificationLevel::UnverifiedIdentity, None),
        (VerificationLevel::VerificationViolation, None),
    ] {
        assert_eq!(said(VerificationState::Unverified(level.clone())), expected, "{level:?}");
    }
}

/// La session d'Alpaga, sur un appareil dont le faux serveur garde les clés.
async fn alpaga(server: &MatrixMockServer) -> Bench {
    let me = UserId::parse(own_id()).unwrap();
    let device = server.client_builder_for_crypto_end_to_end(&me, "ALPAGA".into()).build().await;
    let bench = Bench::new();
    bench.set_stored(StoredSession {
        homeserver: server.uri(),
        session: device.matrix_auth().session().unwrap(),
        passphrase: crate::storage::random_hex(32).unwrap(),
        store_id: "base".into(),
        other_server: false,
    });
    bench.add_store("base");
    bench.service.clone().restore().await;
    bench
}

/// Ce que la synchronisation de ce client reçoit.
async fn give(server: &MatrixMockServer, client: &Client, body: Value) {
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(Default::default()).await.unwrap();
}

/// Un salon chiffré où les deux sont membres.
fn room() -> Value {
    let me = own_id();
    let member = |user: &str, id: &str| state("m.room.member", user, user, id, 2, json!({ "membership": "join" }));
    let events = vec![
        state("m.room.create", "", PEER, "$creation", 1, json!({ "creator": PEER, "room_version": "10" })),
        member(PEER, "$autre"),
        member(&me, "$moi"),
        state("m.room.encryption", "", PEER, "$chiffrement", 3, json!({ "algorithm": "m.megolm.v1.aes-sha2" })),
    ];
    json!({ "next_batch": "salon", "rooms": { "join": { ROOM: joined(events, vec![]) } } })
}

/// Le pair écrit, et Alpaga reçoit la clé (`with_key`, la première fois) puis le message.
async fn write(server: &MatrixMockServer, peer: &Client, alpaga: &Client, id: &str, text: &str, with_key: bool) {
    let (sent, mock) = server.mock_room_send().ok_with_capture(EventId::parse(id).unwrap(), peer.user_id().unwrap());
    let _send = mock.mock_once().mount_as_scoped().await;
    let content = RoomMessageEventContent::text_plain(text);
    let room = peer.get_room(room_id!("!salon:localhost")).unwrap();
    if with_key {
        let key = server.mock_capture_put_to_device_then_sync_back(peer.user_id().unwrap(), alpaga).await;
        room.send(content).await.expect("message du pair");
        key.await;
    } else {
        room.send(content).await.expect("message du pair");
    }
    let event: Value = serde_json::from_str(sent.await.unwrap().json().get()).unwrap();
    assert_eq!(event["type"], "m.room.encrypted");
    let mut body = json!({ "next_batch": id, "rooms": { "join": { ROOM: joined(vec![], vec![]) } } });
    body["rooms"]["join"][ROOM]["timeline"]["events"] = json!([event]);
    give(server, alpaga, body).await;
}

/// L'avertissement du message affiché, dès qu'il est celui-là.
async fn warned(bench: &Bench, text: &str, expected: Option<&str>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let last = bench.emitted("timeline").pop().unwrap_or_default();
        let shown = last["items"].as_array().and_then(|items| items.iter().find(|m| m["body"] == text).cloned());
        if shown.as_ref().is_some_and(|message| message["deviceWarning"].as_str() == expected) {
            return;
        }
        assert!(Instant::now() < deadline, "« {text} », attendu {expected:?} : {shown:#?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_signe_suit_l_appareil_de_l_auteur() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    server.mock_crypto_endpoints_preset().await;
    server.mock_room_state_encryption().encrypted().mount().await;
    server.mock_get_members().ok(Vec::new()).mount().await;
    let bench = alpaga(&server).await;
    let alpaga = bench.service.client().await.unwrap();
    let user = UserId::parse(PEER).unwrap();
    let peer = server.client_builder_for_crypto_end_to_end(&user, "AJOUTE".into()).build().await;
    // La première synchronisation de chacun publie les clés de son appareil.
    give(&server, &alpaga, json!({ "next_batch": "s0" })).await;
    give(&server, &peer, json!({ "next_batch": "s0" })).await;
    give(&server, &alpaga, room()).await;
    give(&server, &peer, room()).await;
    bench.service.clone().timeline_open(ROOM.to_owned(), None).await.expect("salon ouvert");

    write(&server, &peer, &alpaga, "$un", "Avant la signature", true).await;
    warned(&bench, "Avant la signature", Some("unsignedDevice")).await;

    // Le propriétaire vérifie son appareil : Alpaga l'apprend par la synchronisation.
    peer.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    give(&server, &peer, json!({ "next_batch": "s1", "device_lists": { "changed": [PEER], "left": [] } })).await;
    give(&server, &alpaga, json!({ "next_batch": "signe", "device_lists": { "changed": [PEER], "left": [] } })).await;
    warned(&bench, "Avant la signature", None).await;

    write(&server, &peer, &alpaga, "$deux", "Après la signature", false).await;
    warned(&bench, "Après la signature", None).await;
}
