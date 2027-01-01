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
            matchers::{method, path, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::*;
use crate::{
    matrix::{
        rooms_tests::{joined, state},
        session_tests::{Bench, FauxServeur, mock_server, user_id as own_id},
    },
    storage::StoredSession,
};

const ROOM: &str = "!salon:localhost";
const PEER: &str = "@autre:localhost";

#[test]
fn seul_l_appareil_est_signale_pas_la_personne_ni_cette_session() {
    let said = |level: &VerificationLevel, key: &str| {
        let info = EncryptionInfo {
            sender: UserId::parse(PEER).unwrap(),
            sender_device: None,
            forwarder: None,
            algorithm_info: AlgorithmInfo::MegolmV1AesSha2 {
                curve25519_key: key.into(),
                sender_claimed_keys: Default::default(),
                session_id: None,
            },
            verification_state: VerificationState::Unverified(level.clone()),
        };
        // Sans la clé de cet appareil, tout autre est signalé de même.
        let without = of(&info, None);
        assert_eq!(of(&EncryptionInfo { verification_state: VerificationState::Verified, ..info.clone() }, None), None);
        (without, of(&info, Some("ICI")))
    };
    for (level, expected, written_here) in [
        (VerificationLevel::UnsignedDevice, Some("unsignedDevice"), None),
        (VerificationLevel::None(DeviceLinkProblem::MissingDevice), Some("unknownDevice"), None),
        // Notre clé sous le nom d'un autre : ce n'est pas un message à nous.
        (VerificationLevel::MismatchedSender, Some("mismatchedSender"), Some("mismatchedSender")),
        (VerificationLevel::None(DeviceLinkProblem::InsecureSource), None, None),
        (VerificationLevel::UnverifiedIdentity, None, None),
        (VerificationLevel::VerificationViolation, None, None),
    ] {
        assert_eq!(said(&level, "AILLEURS"), (expected, expected), "{level:?}");
        assert_eq!(said(&level, "ICI"), (expected, written_here), "{level:?}, chiffré ici");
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

/// Ce client écrit ; rend l'événement chiffré que le serveur a reçu.
async fn send(server: &MatrixMockServer, from: &Client, id: &str, text: &str) -> Value {
    let (sent, mock) = server.mock_room_send().ok_with_capture(EventId::parse(id).unwrap(), from.user_id().unwrap());
    let _send = mock.mock_once().mount_as_scoped().await;
    let room = from.get_room(room_id!("!salon:localhost")).unwrap();
    room.send(RoomMessageEventContent::text_plain(text)).await.expect("message envoyé");
    let event: Value = serde_json::from_str(sent.await.unwrap().json().get()).unwrap();
    assert_eq!(event["type"], "m.room.encrypted");
    event
}

/// Alpaga reçoit ce message.
async fn receive(server: &MatrixMockServer, alpaga: &Client, event: Value) {
    let mut body = json!({ "next_batch": event["event_id"], "rooms": { "join": { ROOM: joined(vec![], vec![]) } } });
    body["rooms"]["join"][ROOM]["timeline"]["events"] = json!([event]);
    give(server, alpaga, body).await;
}

/// Le pair écrit, et Alpaga reçoit la clé (`with_key`, la première fois) puis le message.
async fn write(server: &MatrixMockServer, peer: &Client, alpaga: &Client, id: &str, text: &str, with_key: bool) {
    let event = if with_key {
        let key = server.mock_capture_put_to_device_then_sync_back(peer.user_id().unwrap(), alpaga).await;
        let event = send(server, peer, id, text).await;
        key.await;
        event
    } else {
        send(server, peer, id, text).await
    };
    receive(server, alpaga, event).await;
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

/// Un faux serveur, et Alpaga sur une session que son agent n'a pas vérifiée.
async fn start() -> (FauxServeur, Bench, Client) {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    server.mock_crypto_endpoints_preset().await;
    server.mock_room_state_encryption().encrypted().mount().await;
    server.mock_get_members().ok(Vec::new()).mount().await;
    let bench = alpaga(&server).await;
    let alpaga = bench.service.client().await.unwrap();
    // La première synchronisation publie les clés de l'appareil.
    give(&server, &alpaga, json!({ "next_batch": "s0" })).await;
    (server, bench, alpaga)
}

/// L'auteur, et son appareil.
async fn author(server: &MatrixMockServer) -> Client {
    let user = UserId::parse(PEER).unwrap();
    let peer = server.client_builder_for_crypto_end_to_end(&user, "AJOUTE".into()).build().await;
    give(server, &peer, json!({ "next_batch": "s0" })).await;
    give(server, &peer, room()).await;
    peer
}

async fn open(server: &MatrixMockServer, bench: &Bench, alpaga: &Client) {
    give(server, alpaga, room()).await;
    bench.service.clone().timeline_open(ROOM.to_owned(), None).await.expect("salon ouvert");
}

/// Les appareils de l'auteur ont changé : ce client relit leurs clés.
async fn devices_changed(server: &MatrixMockServer, client: &Client, batch: &str) {
    give(server, client, json!({ "next_batch": batch, "device_lists": { "changed": [PEER], "left": [] } })).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_signe_suit_l_appareil_de_l_auteur() {
    let (server, bench, alpaga) = start().await;
    let peer = author(&server).await;
    open(&server, &bench, &alpaga).await;

    write(&server, &peer, &alpaga, "$un", "Avant la signature", true).await;
    warned(&bench, "Avant la signature", Some("unsignedDevice")).await;

    // Le propriétaire vérifie son appareil : Alpaga l'apprend par la synchronisation.
    peer.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    devices_changed(&server, &peer, "s1").await;
    devices_changed(&server, &alpaga, "signe").await;
    warned(&bench, "Avant la signature", None).await;

    write(&server, &peer, &alpaga, "$deux", "Après la signature", false).await;
    warned(&bench, "Après la signature", None).await;
}

/// L'agent a remis la vérification de sa session à plus tard : ses propres messages n'ont pas de signe.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ses_propres_messages_n_ont_pas_de_signe() {
    let (server, bench, alpaga) = start().await;
    let _peer = author(&server).await;
    open(&server, &bench, &alpaga).await;
    // La clé du message part aux appareils du salon.
    Mock::given(method("PUT"))
        .and(path_regex(r"/sendToDevice/m\.room\.encrypted/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;
    let event = send(&server, &alpaga, "$moi", "Écrit d'ici").await;
    receive(&server, &alpaga, event).await;
    warned(&bench, "Écrit d'ici", None).await;
    // C'est bien la règle qui le tait : le SDK, lui, dit cet appareil non signé.
    let room = alpaga.get_room(room_id!("!salon:localhost")).unwrap();
    let event = room.load_or_fetch_event(&EventId::parse("$moi").unwrap(), None).await.unwrap();
    let info = event.encryption_info().expect("message chiffré").clone();
    assert_eq!(of(&info, None), Some("unsignedDevice"));
}

/// Un appareil déjà signé, mais qu'Alpaga ne connaît pas encore : le signe part quand ses clés arrivent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_appareil_inconnu_dont_les_cles_arrivent_ensuite() {
    let (server, bench, alpaga) = start().await;
    // Alpaga lit les appareils de l'auteur avant que celui-ci ait publié le sien.
    open(&server, &bench, &alpaga).await;
    let peer = author(&server).await;
    peer.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    devices_changed(&server, &peer, "s1").await;

    write(&server, &peer, &alpaga, "$un", "D'un appareil inconnu", true).await;
    // Le SDK de l'auteur joint les clés de son appareil à celle du message : Alpaga le sait donc non
    // signé. « Inconnu » ne sert qu'aux messages d'une application qui ne les joint pas.
    warned(&bench, "D'un appareil inconnu", Some("unsignedDevice")).await;
    devices_changed(&server, &alpaga, "connu").await;
    warned(&bench, "D'un appareil inconnu", None).await;
}
