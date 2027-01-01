//! Essais de `appareils.rs` : quelles clés d'appel arrivent à la page, à quels
//! appareils partent les siennes, et de quel appareil on rejoint.

use std::{collections::BTreeMap, time::Duration};

use matrix_sdk::{
    Client,
    encryption::LocalTrust,
    ruma::{events::ToDeviceEventType, room_id, serde::Raw, to_device::DeviceIdOrAllDevices},
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{path, path_regex},
        },
    },
};

use super::*;
use crate::matrix::{
    appel::{
        UNVERIFIED,
        essais::{self as banc, DEVICE, OTHER, ROOM},
    },
    rooms_tests::{open_session, state, sync},
    session_tests::{Bench, FauxServeur, mock_server, user_id as own_id},
};

const KIND: &str = "io.element.call.encryption_keys";
const SIGNED: VerificationState = VerificationState::Unverified(VerificationLevel::UnverifiedIdentity);

/// Le contenu d'une clé d'appel, comme la page l'écrit.
fn content(device: &str, room: &str) -> Value {
    serde_json::json!({
        "room_id": room,
        "member": { "claimed_device_id": device },
        "media_key": { "index": 0, "key": "Y2xl" },
    })
}

/// Ce que le SDK dit d'un message chiffré venu de cet appareil.
fn from(user: &str, device: &str, state: VerificationState) -> EncryptionInfo {
    EncryptionInfo {
        sender: UserId::parse(user).unwrap(),
        sender_device: Some(device.into()),
        forwarder: None,
        algorithm_info: AlgorithmInfo::OlmV1Curve25519AesSha2 { curve25519_public_key_base64: "CLE".into() },
        verification_state: state,
    }
}

/// Le message tel que le pilote le donne à la page.
fn given(sender: &str, content: &Value) -> Value {
    serde_json::json!({ "type": KIND, "sender": sender, "content": content, "encrypted": true })
}

/// Le même tel que le moteur le reçoit de son côté.
fn heard(sender: &str, content: &Value, encryption: Option<EncryptionInfo>) -> ToDeviceMessage {
    let raw = serde_json::json!({ "type": KIND, "sender": sender, "content": content });
    ToDeviceMessage { raw: Raw::from_json_string(raw.to_string()).unwrap(), encryption_info: encryption }
}

/// Le salon de l'appel, sur une session dont aucun appareil n'est à lire.
async fn call_room() -> (FauxServeur, Bench, Room) {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, banc::room(vec![])).await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    (server, bench, room)
}

/// Le verdict sur une clé que le moteur a reçue ainsi.
async fn judge(room: &Room, sender: &str, content: Value, encryption: Option<EncryptionInfo>) -> Result<(), Discarded> {
    let heard = futures_util::stream::iter([heard(sender, &content, encryption)]);
    Inbox::hearing(room.clone(), Box::pin(heard)).admit(&given(sender, &content)).await
}

/// Témoin des essais qui suivent : une clé en règle passe. Celle d'un compte vérifié est
/// jouée avec ses vrais appareils (`une_identite_changee_ne_recoit_pas_la_cle`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_d_un_appareil_signe_passe() {
    let (_server, _bench, room) = call_room().await;
    let encryption = from(OTHER, "AUTRE", SIGNED);
    assert_eq!(judge(&room, OTHER, content("AUTRE", ROOM), Some(encryption)).await, Ok(()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_recue_sans_chiffrement_est_ecartee() {
    let (_server, _bench, room) = call_room().await;
    assert_eq!(judge(&room, OTHER, content("AUTRE", ROOM), None).await, Err(Discarded::Clear));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_qui_n_annonce_pas_son_appareil_est_ecartee() {
    let (_server, _bench, room) = call_room().await;
    let encryption = from(OTHER, "AUTRE", SIGNED);
    let elsewhere = judge(&room, OTHER, content("AILLEURS", ROOM), Some(encryption.clone())).await;
    assert_eq!(elsewhere, Err(Discarded::Device));
    let silent = serde_json::json!({ "room_id": ROOM, "member": {} });
    assert_eq!(judge(&room, OTHER, silent, Some(encryption.clone())).await, Err(Discarded::Device));
    let unknown = EncryptionInfo { sender_device: None, ..encryption };
    assert_eq!(judge(&room, OTHER, content("AUTRE", ROOM), Some(unknown)).await, Err(Discarded::Device));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_de_notre_appareil_est_ecartee() {
    let (_server, _bench, room) = call_room().await;
    let me = own_id();
    let ours = from(&me, DEVICE, SIGNED);
    assert_eq!(judge(&room, &me, content(DEVICE, ROOM), Some(ours)).await, Err(Discarded::Own));
    // Un autre compte dont l'appareil porte le même nom n'est pas nous.
    let theirs = from(OTHER, DEVICE, SIGNED);
    assert_eq!(judge(&room, OTHER, content(DEVICE, ROOM), Some(theirs)).await, Ok(()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_d_un_appareil_non_signe_est_ecartee() {
    let (_server, _bench, room) = call_room().await;
    // Les deux premiers niveaux font relire l'appareil, que ce serveur ne montre pas.
    for (level, expected) in [
        (VerificationLevel::UnsignedDevice, Discarded::Unread),
        (VerificationLevel::None(DeviceLinkProblem::MissingDevice), Discarded::Unread),
        (VerificationLevel::None(DeviceLinkProblem::InsecureSource), Discarded::Unsigned),
        (VerificationLevel::MismatchedSender, Discarded::Unsigned),
    ] {
        let encryption = from(OTHER, "AUTRE", VerificationState::Unverified(level));
        let verdict = judge(&room, OTHER, content("AUTRE", ROOM), Some(encryption)).await;
        assert_eq!(verdict, Err(expected));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_d_une_identite_changee_est_ecartee() {
    let (_server, _bench, room) = call_room().await;
    let encryption = from(OTHER, "AUTRE", VerificationState::Unverified(VerificationLevel::VerificationViolation));
    assert_eq!(judge(&room, OTHER, content("AUTRE", ROOM), Some(encryption)).await, Err(Discarded::Changed));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_pour_un_autre_salon_est_ecartee() {
    let (_server, _bench, room) = call_room().await;
    let encryption = from(OTHER, "AUTRE", SIGNED);
    let elsewhere = judge(&room, OTHER, content("AUTRE", "!ailleurs:localhost"), Some(encryption.clone())).await;
    assert_eq!(elsewhere, Err(Discarded::Room));
    let silent = serde_json::json!({ "member": { "claimed_device_id": "AUTRE" } });
    assert_eq!(judge(&room, OTHER, silent, Some(encryption)).await, Err(Discarded::Room));
}

/// Sans le message de son côté, le moteur ne juge pas : la clé n'est pas donnée, et
/// l'attente est bornée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_le_message_cote_moteur_la_cle_est_ecartee() {
    let (_server, _bench, room) = call_room().await;
    let other = content("AUTRE", ROOM);
    let mut later = other.clone();
    later["media_key"]["index"] = serde_json::json!(1);
    // Il a bien reçu une clé, mais pas celle-là.
    let stream = futures_util::stream::iter([heard(OTHER, &other, Some(from(OTHER, "AUTRE", SIGNED)))])
        .chain(futures_util::stream::pending());
    let since = std::time::Instant::now();
    let verdict = Inbox::hearing(room, Box::pin(stream)).admit(&given(OTHER, &later)).await;
    assert_eq!(verdict, Err(Discarded::Unheard));
    assert!(since.elapsed() < ARRIVAL + Duration::from_secs(1), "{:?}", since.elapsed());
}

/// Le salon de l'appel avec ces membres en plus, pour les essais de la relecture d'une clé.
/// Sans chiffrement annoncé, à la différence d'un vrai salon d'appel : sinon le SDK peut lire
/// de lui-même les appareils des membres, et l'essai passerait sans notre relecture.
fn room_with(users: &[&str]) -> Value {
    let joins = users.iter().map(|user| {
        let content = serde_json::json!({ "membership": "join" });
        state("m.room.member", user, user, &format!("$entre-{user}"), 5, content)
    });
    let mut room = banc::plain_room(joins.collect());
    // Le SDK ignore une réponse au même jeton que la précédente.
    room["next_batch"] = serde_json::json!("s2");
    room
}

/// La clé de ce rang, envoyée par cet appareil.
fn ranked(device: &str, rank: u64) -> Value {
    let mut content = content(device, ROOM);
    content["media_key"]["index"] = serde_json::json!(rank);
    content
}

/// Le moteur a reçu ces clés de son côté, chacune chiffrée par un appareil signé.
fn inbox_with(room: &Room, keys: &[(&str, Value)]) -> Inbox {
    let messages: Vec<_> = keys
        .iter()
        .map(|(user, content)| {
            let device = content["member"]["claimed_device_id"].as_str().unwrap();
            heard(user, content, Some(from(user, device, SIGNED)))
        })
        .collect();
    Inbox::hearing(room.clone(), Box::pin(futures_util::stream::iter(messages)))
}

/// Ce que le pilote donne : la clé de ce compte.
async fn receive(inbox: &mut Inbox, (user, content): &(&str, Value)) -> Vec<(u64, Result<(), Discarded>)> {
    verdicts(inbox.receive(String::new(), given(user, content)).await)
}

fn verdicts(judged: Vec<Judged>) -> Vec<(u64, Result<(), Discarded>)> {
    let rank = |judged: &Judged| judged.data["content"]["media_key"]["index"].as_u64().unwrap();
    judged.iter().map(|judged| (rank(judged), judged.verdict)).collect()
}

/// Les clés mises de côté qui sortent une fois que le salon a bougé ou le délai passé.
async fn later(inbox: &mut Inbox) -> Vec<(u64, Result<(), Discarded>)> {
    tokio::time::timeout(Duration::from_secs(5), inbox.stirred()).await.expect("rien ne réveille");
    verdicts(inbox.release(None).await)
}

const NEWCOMER: &str = "@nouveau:localhost";

/// La clé d'un arrivant dont l'adhésion n'est pas encore dans la base : gardée de côté,
/// elle passe quand la synchronisation l'apporte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_arrivee_avant_l_adhesion_passe_quand_elle_arrive() {
    let (server, bench, room) = call_room().await;
    let key = (NEWCOMER, ranked("NEUF", 0));
    let mut inbox = inbox_with(&room, std::slice::from_ref(&key));
    assert_eq!(receive(&mut inbox, &key).await, []);
    sync(&bench, &server, room_with(&[NEWCOMER])).await;
    assert_eq!(later(&mut inbox).await, [(0, Ok(()))]);
}

/// Un compte qui n'entre jamais n'a rien, ne coûte aucune demande au serveur et ne fait
/// attendre personne ; sa clé est écartée au bout du délai.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_compte_qui_n_entre_jamais_n_a_rien_et_ne_coute_rien() {
    let (server, _bench, room) = call_room().await;
    // Ce qui le concernerait : son adhésion ou ses appareils. L'app, elle, synchronise à côté.
    let requests = async || {
        let requests = server.server().received_requests().await.unwrap();
        let about = |request: &&matrix_sdk::test_utils::wiremock::Request| {
            let path = request.url.path();
            path.contains("member") || String::from_utf8_lossy(&request.body).contains("@dehors")
        };
        requests.iter().filter(about).count()
    };
    let keys = [("@dehors:localhost", ranked("DEHORS", 0)), (OTHER, ranked("AUTRE", 1))];
    let mut inbox = inbox_with(&room, &keys);
    inbox.aside_for = Duration::from_millis(500);
    let (before, since) = (requests().await, std::time::Instant::now());
    assert_eq!(receive(&mut inbox, &keys[0]).await, []);
    assert_eq!(receive(&mut inbox, &keys[1]).await, [(1, Ok(()))]);
    assert!(since.elapsed() < Duration::from_millis(500), "{:?}", since.elapsed());
    assert_eq!(later(&mut inbox).await, [(0, Err(Discarded::Stranger))]);
    assert!(inbox.aside.is_empty());
    assert_eq!(requests().await, before);
}

/// Peu de clés gardées, par compte et en tout : les plus anciennes partent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_cles_gardees_de_cote_sont_bornees() {
    let (server, bench, room) = call_room().await;
    let keys: Vec<_> = (0..6).map(|rank| (NEWCOMER, ranked("NEUF", rank))).collect();
    let mut inbox = inbox_with(&room, &keys);
    let mut chased = Vec::new();
    for key in &keys {
        chased.extend(receive(&mut inbox, key).await);
    }
    assert_eq!(chased, [(0, Err(Discarded::Stranger)), (1, Err(Discarded::Stranger))]);
    assert_eq!(inbox.aside.len(), ASIDE_PER_ACCOUNT);
    sync(&bench, &server, room_with(&[NEWCOMER])).await;
    let expected: Vec<_> = (2..6).map(|rank| (rank, Ok(()))).collect();
    assert_eq!(later(&mut inbox).await, expected);

    let strangers: Vec<String> = (0..40).map(|rank| format!("@dehors{rank}:localhost")).collect();
    let keys: Vec<_> = strangers.iter().map(|user| (user.as_str(), ranked("DEHORS", 0))).collect();
    let mut inbox = inbox_with(&room, &keys);
    let mut chased = 0;
    for key in &keys {
        chased += receive(&mut inbox, key).await.len();
    }
    assert_eq!((inbox.aside.len(), chased), (ASIDE, keys.len() - ASIDE));
}

/// Une clé plus récente du même compte ne double pas celle qui attendait : la page
/// garderait l'ancienne.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_mise_de_cote_sort_avant_une_plus_recente() {
    let (server, bench, room) = call_room().await;
    let keys = [(NEWCOMER, ranked("NEUF", 0)), (NEWCOMER, ranked("NEUF", 1))];
    let mut inbox = inbox_with(&room, &keys);
    assert_eq!(receive(&mut inbox, &keys[0]).await, []);
    sync(&bench, &server, room_with(&[NEWCOMER])).await;
    assert_eq!(receive(&mut inbox, &keys[1]).await, [(0, Ok(())), (1, Ok(()))]);
}

/// Un appareil d'un autre compte, connu du faux serveur seul : ses
/// clés ne sont pas lues d'avance ici.
async fn peer(server: &MatrixMockServer, user: &str, device: &str, signed: bool) -> Client {
    let user = UserId::parse(user).unwrap();
    let client = server.client_builder_for_crypto_end_to_end(&user, device.into()).build().await;
    // La première synchronisation publie les clés de l'appareil.
    server.mock_sync().ok_and_run(&client, |_| {}).await;
    if signed {
        sign(server, &client).await;
    }
    client
}

/// Le pair signe son appareil : le faux serveur le montre ainsi à la lecture suivante.
async fn sign(server: &MatrixMockServer, peer: &Client) {
    peer.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    let user = peer.user_id().unwrap().to_owned();
    server
        .mock_sync()
        .ok_and_run(peer, |builder| {
            builder.add_change_device(&user);
        })
        .await;
}

/// Combien de fois des appareils ont été lus sur le serveur.
async fn key_queries(server: &MatrixMockServer) -> usize {
    let requests = server.server().received_requests().await.unwrap();
    requests.iter().filter(|request| request.url.path().ends_with("/keys/query")).count()
}

/// Le pair chiffre ce contenu pour l'appareil d'Alpaga, qui le reçoit.
async fn send_key(server: &MatrixMockServer, alpaga: &Client, peer: &Client, content: &Value) {
    let me = UserId::parse(own_id()).unwrap();
    peer.encryption().request_user_identity(&me).await.expect("le pair lit nos appareils");
    let to = BTreeMap::from([(me, vec![DeviceIdOrAllDevices::DeviceId(DEVICE.into())])]);
    let back = server.mock_capture_put_to_device_then_sync_back(peer.user_id().unwrap(), alpaga).await;
    let content = Raw::from_json_string(content.to_string()).unwrap();
    let failed = peer.send_encrypted_to_device(&ToDeviceEventType::from(KIND), to, content).await;
    assert!(failed.expect("envoi du pair").is_empty());
    back.await;
}

/// Le nouvel arrivant : ni son appareil ni sa signature ne sont lus ici quand sa clé
/// arrive. Le moteur les relit, et la laisse passer ; sans signature, il l'écarte. De
/// bout en bout : un vrai message chiffré, le pilote du SDK et l'écoute du moteur.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_d_un_nouvel_arrivant_ne_passe_que_d_un_appareil_signe() {
    for signed in [true, false] {
        let server = mock_server().await;
        let bench = banc::signed_session(&server).await;
        let alpaga = bench.service.client().await.unwrap();
        let mut page = banc::page_on(&server, bench).await;
        sync(page.bench(), &server, room_with(&["@nouveau:localhost"])).await;
        let room = alpaga.get_room(room_id!("!salon:localhost")).unwrap();
        let mut inbox = Inbox::new(room);
        let wanted = [format!("org.matrix.msc3819.receive.to_device:{KIND}")];
        page.reply("capabilities", serde_json::json!({ "capabilities": wanted })).await;
        page.reply("notify_capabilities", serde_json::json!({})).await;

        let newcomer = peer(&server, "@nouveau:localhost", "NEUF", signed).await;
        send_key(&server, &alpaga, &newcomer, &content("NEUF", ROOM)).await;
        let message = loop {
            let message = page.next().await;
            if message["api"] == "toWidget" && message["action"] == "send_to_device" {
                break message;
            }
        };

        let expected = if signed { Ok(()) } else { Err(Discarded::Unsigned) };
        assert_eq!(inbox.admit(&message["data"]).await, expected, "signé\u{a0}: {signed}");
    }
}

/// Une vérification faite sur cet appareil seul ne vaut pas la signature du propriétaire : un
/// appareil signé par son propriétaire, la même règle partout, à l'envoi comme à la réception.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_appareil_verifie_ici_sans_signature_est_refuse_dans_les_deux_sens() {
    let server = mock_server().await;
    let bench = banc::signed_session(&server).await;
    let alpaga = bench.service.client().await.unwrap();
    let mut page = banc::page_on(&server, bench).await;
    sync(page.bench(), &server, room_with(&["@nu:localhost"])).await;
    let room = alpaga.get_room(room_id!("!salon:localhost")).unwrap();
    let mut inbox = Inbox::new(room.clone());
    let wanted = [format!("org.matrix.msc3819.receive.to_device:{KIND}")];
    page.reply("capabilities", serde_json::json!({ "capabilities": wanted })).await;
    page.reply("notify_capabilities", serde_json::json!({})).await;

    let bare = peer(&server, "@nu:localhost", "NU", false).await;
    let user = bare.user_id().unwrap();
    alpaga.encryption().request_user_identity(user).await.expect("lecture de ses appareils");
    let device = alpaga.encryption().get_device(user, "NU".into()).await.unwrap().expect("appareil lu");
    device.set_local_trust(LocalTrust::Verified).await.expect("vérification locale");
    let mut messages = serde_json::json!({ "@nu:localhost": { "NU": {} } });
    let sent = Devices::new(room).recipients(&mut messages).await;

    send_key(&server, &alpaga, &bare, &content("NU", ROOM)).await;
    let message = loop {
        let message = page.next().await;
        if message["api"] == "toWidget" && message["action"] == "send_to_device" {
            break message;
        }
    };
    let received = inbox.admit(&message["data"]).await;
    assert_eq!((sent, received), (false, Err(Discarded::Unsigned)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_ne_va_qu_aux_appareils_signes_par_leur_proprietaire() {
    let server = mock_server().await;
    let bench = banc::signed_session(&server).await;
    sync(&bench, &server, room_with(&["@signe:localhost", "@nu:localhost", "@inconnu:localhost"])).await;
    let _signed = peer(&server, "@signe:localhost", "SIGNE", true).await;
    let _bare = peer(&server, "@nu:localhost", "NU", false).await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();

    let mut messages = serde_json::json!({
        "@signe:localhost": { "SIGNE": { "a": 1 }, "SUPPRIME": { "a": 4 } },
        "@nu:localhost": { "NU": { "a": 2 } },
        "@inconnu:localhost": { "X": { "a": 3 } },
    });
    let mut devices = Devices::new(room.clone());
    assert!(devices.recipients(&mut messages).await);
    assert_eq!(messages, serde_json::json!({ "@signe:localhost": { "SIGNE": { "a": 1 } } }));
    // À réessayer : l'appareil pas relu, et non celui qu'on a relu sans signature, ni celui
    // que le serveur ne montre plus alors qu'il a répondu pour son compte.
    assert_eq!(devices.unread(), BTreeMap::from([("@inconnu:localhost".to_owned(), vec!["X".to_owned()])]));

    let mut nobody = serde_json::json!({ "@nu:localhost": { "NU": {} } });
    assert!(!Devices::new(room).recipients(&mut nobody).await);
    assert_eq!(nobody, serde_json::json!({}));
}

/// Ce que le serveur répond quand on lui demande l'adhésion d'un compte au salon.
async fn membership(server: &MatrixMockServer, answer: ResponseTemplate) {
    Mock::given(path_regex("/state/m\\.room\\.member/"))
        .respond_with(answer)
        .with_priority(1)
        .mount(server.server())
        .await;
}

fn said(membership: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({ "membership": membership }))
}

/// Le serveur dit qu'il n'a rien de ce compte dans le salon.
fn never() -> ResponseTemplate {
    ResponseTemplate::new(404).set_body_json(serde_json::json!({ "errcode": "M_NOT_FOUND", "error": "rien" }))
}

/// Une clé ne part qu'à un membre du salon, même vers un appareil signé, et même après un envoi
/// réussi. La page n'insiste pas pour les autres.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_ne_part_qu_a_un_membre_du_salon() {
    let server = mock_server().await;
    let bench = banc::signed_session(&server).await;
    sync(&bench, &server, room_with(&["@parti:localhost"])).await;
    let _gone = peer(&server, "@parti:localhost", "PARTI", true).await;
    let _outside = peer(&server, "@dehors:localhost", "DEHORS", true).await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    let mut devices = Devices::new(room);
    let mut before = serde_json::json!({ "@parti:localhost": { "PARTI": {} } });
    assert!(devices.recipients(&mut before).await);

    let content = serde_json::json!({ "membership": "leave" });
    let left = state("m.room.member", "@parti:localhost", "@parti:localhost", "$part", 6, content);
    let mut after = banc::plain_room(vec![left]);
    after["next_batch"] = serde_json::json!("s3");
    sync(&bench, &server, after).await;
    membership(&server, never()).await;

    let mut messages =
        serde_json::json!({ "@parti:localhost": { "PARTI": {} }, "@dehors:localhost": { "DEHORS": {} } });
    assert!(!devices.recipients(&mut messages).await);
    assert_eq!(messages, serde_json::json!({}));
    assert_eq!(devices.unread(), BTreeMap::new());
}

/// Un membre que la base locale ne connaît pas encore, ou qu'elle croit parti : le serveur
/// est interrogé, et la clé part.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_membre_que_la_base_ne_connait_pas_encore_recoit_la_cle() {
    let server = mock_server().await;
    let bench = banc::signed_session(&server).await;
    let content = serde_json::json!({ "membership": "leave" });
    let back = state("m.room.member", "@revenu:localhost", "@revenu:localhost", "$part", 6, content);
    sync(&bench, &server, banc::plain_room(vec![back])).await;
    let _new = peer(&server, "@nouveau:localhost", "NEUF", true).await;
    let _back = peer(&server, "@revenu:localhost", "REVENU", true).await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    membership(&server, said("join")).await;

    let asked = serde_json::json!({ "@nouveau:localhost": { "NEUF": {} }, "@revenu:localhost": { "REVENU": {} } });
    let mut messages = asked.clone();
    assert!(Devices::new(room).recipients(&mut messages).await);
    assert_eq!(messages, asked);
}

/// Sans réponse du serveur sur l'adhésion, rien ne part, et la page réessaie.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_adhesion_illisible_se_reessaie() {
    for answer in [ResponseTemplate::new(403), said("join").set_delay(READ * 3)] {
        let server = mock_server().await;
        let bench = banc::signed_session(&server).await;
        sync(&bench, &server, banc::room(vec![])).await;
        let _new = peer(&server, "@nouveau:localhost", "NEUF", true).await;
        let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
        membership(&server, answer).await;

        let mut messages = serde_json::json!({ "@nouveau:localhost": { "NEUF": {} } });
        let mut devices = Devices::new(room);
        let since = std::time::Instant::now();
        assert!(!devices.recipients(&mut messages).await);
        assert!(since.elapsed() < READ * 2, "{:?}", since.elapsed());
        assert_eq!(messages, serde_json::json!({}));
        assert_eq!(devices.unread(), BTreeMap::from([("@nouveau:localhost".to_owned(), vec!["NEUF".to_owned()])]));
    }
}

/// Un compte resté sans réponse n'est pas redemandé : la file n'attend qu'une fois.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_destinataire_sans_reponse_n_est_demande_qu_une_fois() {
    let server = mock_server().await;
    let bench = banc::signed_session(&server).await;
    sync(&bench, &server, room_with(&["@inconnu:localhost"])).await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    Mock::given(path_regex("/keys/query$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})).set_delay(READ * 3))
        .with_priority(1)
        .mount(server.server())
        .await;
    let mut messages = serde_json::json!({ "@inconnu:localhost": { "X": {} } });
    let mut devices = Devices::new(room);
    assert!(!devices.recipients(&mut messages).await);
    let requests = server.server().received_requests().await.unwrap();
    let asked = requests.iter().filter(|request| String::from_utf8_lossy(&request.body).contains("@inconnu:localhost"));
    assert_eq!(asked.count(), 1);
    assert_eq!(devices.unread(), BTreeMap::from([("@inconnu:localhost".to_owned(), vec!["X".to_owned()])]));
}

/// Une relecture ratée ne vaut pas « déjà relu » : la clé suivante du même appareil la
/// retente, et passe. Ratée : coupée à la limite, que l'appareil soit inconnu ici ou connu
/// sans sa signature, vérifié ici ou non, ou répondue sans l'appareil.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_relecture_ratee_se_retente_a_la_cle_suivante() {
    let unsigned = VerificationState::Unverified(VerificationLevel::UnsignedDevice);
    for (state, known, delay) in [
        (unsigned.clone(), false, READ * 3),
        (unsigned.clone(), true, READ * 3),
        (unsigned, false, Duration::ZERO),
        (VerificationState::Verified, true, READ * 3),
    ] {
        let case = format!("{state:?}, connu\u{a0}: {known}, réponse après {delay:?}");
        let server = mock_server().await;
        let bench = banc::signed_session(&server).await;
        sync(&bench, &server, room_with(&["@signe:localhost"])).await;
        let alpaga = bench.service.client().await.unwrap();
        let signed = peer(&server, "@signe:localhost", "SIGNE", !known).await;
        let user = signed.user_id().unwrap().to_owned();
        if known {
            alpaga.encryption().request_user_identity(&user).await.expect("première lecture");
            sign(&server, &signed).await;
        }
        let room = alpaga.get_room(room_id!("!salon:localhost")).unwrap();
        let used = signed.encryption().curve25519_key().await.unwrap().to_base64();
        let mut encryption = from("@signe:localhost", "SIGNE", state);
        encryption.algorithm_info = AlgorithmInfo::OlmV1Curve25519AesSha2 { curve25519_public_key_base64: used };
        let content = content("SIGNE", ROOM);
        let heard = [0, 1].map(|_| heard("@signe:localhost", &content, Some(encryption.clone())));
        let mut inbox = Inbox::hearing(room, Box::pin(futures_util::stream::iter(heard)));
        // La première relecture, et elle seule, ne donne rien.
        Mock::given(path_regex("/keys/query$"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})).set_delay(delay))
            .up_to_n_times(1)
            .with_priority(1)
            .mount(server.server())
            .await;

        let data = given("@signe:localhost", &content);
        let since = std::time::Instant::now();
        assert_eq!(inbox.admit(&data).await, Err(Discarded::Unread), "{case}");
        assert!(since.elapsed() < Duration::from_secs(4), "{case}\u{a0}: {:?}", since.elapsed());
        assert_eq!(inbox.admit(&data).await, Ok(()), "{case}");
    }
}

/// Plusieurs clés en attente de comptes pas encore lus : une seule attente, pas une par clé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_relectures_des_cles_en_attente_ne_s_ajoutent_pas() {
    let server = mock_server().await;
    let bench = banc::signed_session(&server).await;
    let users = ["@un:localhost", "@deux:localhost", "@trois:localhost"];
    sync(&bench, &server, room_with(&users)).await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    Mock::given(path_regex("/keys/query$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})).set_delay(READ * 3))
        .with_priority(1)
        .mount(server.server())
        .await;
    let content = content("NEUF", ROOM);
    let data = users.map(|user| given(user, &content));
    let heard = users.map(|user| {
        let unread = VerificationState::Unverified(VerificationLevel::UnsignedDevice);
        heard(user, &content, Some(from(user, "NEUF", unread)))
    });
    let mut inbox = Inbox::hearing(room, Box::pin(futures_util::stream::iter(heard)));

    let since = std::time::Instant::now();
    inbox.read_ahead(data.iter()).await;
    for key in &data {
        assert_eq!(inbox.admit(key).await, Err(Discarded::Unread));
    }
    assert!(since.elapsed() < READ * 2, "{:?}", since.elapsed());
}

/// La relecture ne suffit pas : la clé du message doit être celle de l'appareil relu.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_appareil_relu_doit_avoir_la_cle_du_message() {
    let server = mock_server().await;
    let bench = banc::signed_session(&server).await;
    sync(&bench, &server, room_with(&["@signe:localhost"])).await;
    let signed = peer(&server, "@signe:localhost", "SIGNE", true).await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    let real = signed.encryption().curve25519_key().await.unwrap().to_base64();
    let unread = VerificationState::Unverified(VerificationLevel::UnsignedDevice);

    for state in [unread, VerificationState::Verified] {
        for (key, expected) in [("CLE".to_owned(), Err(Discarded::Unsigned)), (real.clone(), Ok(()))] {
            let mut encryption = from("@signe:localhost", "SIGNE", state.clone());
            encryption.algorithm_info = AlgorithmInfo::OlmV1Curve25519AesSha2 { curve25519_public_key_base64: key };
            let verdict = judge(&room, "@signe:localhost", content("SIGNE", ROOM), Some(encryption)).await;
            assert_eq!(verdict, expected, "{state:?}");
        }
    }
}

/// Vérifié sur ce poste, la signature pas encore lue : le moteur la relit avant de refuser.
/// Signé depuis par son propriétaire, la clé passe ; toujours sans signature, elle est
/// écartée. Une seule lecture : la clé suivante ne redemande rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_appareil_verifie_ici_est_relu_avant_d_etre_refuse() {
    for (signs, expected) in [(true, Ok(())), (false, Err(Discarded::Unsigned))] {
        let server = mock_server().await;
        let bench = banc::signed_session(&server).await;
        sync(&bench, &server, room_with(&["@pair:localhost"])).await;
        let alpaga = bench.service.client().await.unwrap();
        let other = peer(&server, "@pair:localhost", "PAIR", false).await;
        let user = other.user_id().unwrap();
        alpaga.encryption().request_user_identity(user).await.expect("première lecture");
        let device = alpaga.encryption().get_device(user, "PAIR".into()).await.unwrap().expect("appareil lu");
        device.set_local_trust(LocalTrust::Verified).await.expect("vérification locale");
        if signs {
            sign(&server, &other).await;
        }
        let room = alpaga.get_room(room_id!("!salon:localhost")).unwrap();
        let used = other.encryption().curve25519_key().await.unwrap().to_base64();
        let mut encryption = from("@pair:localhost", "PAIR", VerificationState::Verified);
        encryption.algorithm_info = AlgorithmInfo::OlmV1Curve25519AesSha2 { curve25519_public_key_base64: used };
        let content = content("PAIR", ROOM);
        let heard = [0, 1].map(|_| heard("@pair:localhost", &content, Some(encryption.clone())));
        let mut inbox = Inbox::hearing(room, Box::pin(futures_util::stream::iter(heard)));

        let data = given("@pair:localhost", &content);
        let before = key_queries(&server).await;
        let verdicts = [inbox.admit(&data).await, inbox.admit(&data).await];
        assert_eq!((verdicts, key_queries(&server).await - before), ([expected, expected], 1), "signé\u{a0}: {signs}");
    }
}

/// Une clé ne vient que d'un membre du salon, même d'un appareil déjà connu.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_ne_vient_que_d_un_membre_du_salon() {
    let (_server, _bench, room) = call_room().await;
    for state in [SIGNED, VerificationState::Verified] {
        let encryption = from("@dehors:localhost", "DEHORS", state);
        let verdict = judge(&room, "@dehors:localhost", content("DEHORS", ROOM), Some(encryption)).await;
        assert_eq!(verdict, Err(Discarded::Stranger));
    }
}

/// Pour un compte hors du salon, rien n'est relu.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_expediteur_hors_du_salon_n_est_pas_relu() {
    let server = mock_server().await;
    let bench = banc::signed_session(&server).await;
    sync(&bench, &server, banc::room(vec![])).await;
    let outside = peer(&server, "@dehors:localhost", "DEHORS", true).await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    let used = outside.encryption().curve25519_key().await.unwrap().to_base64();
    let mut encryption =
        from("@dehors:localhost", "DEHORS", VerificationState::Unverified(VerificationLevel::UnsignedDevice));
    encryption.algorithm_info = AlgorithmInfo::OlmV1Curve25519AesSha2 { curve25519_public_key_base64: used };
    let before = key_queries(&server).await;
    let verdict = judge(&room, "@dehors:localhost", content("DEHORS", ROOM), Some(encryption)).await;
    assert_eq!(verdict, Err(Discarded::Stranger));
    assert_eq!(key_queries(&server).await, before);
}

/// Un compte vérifié qui change d'identité ne reçoit plus les clés, même d'un appareil
/// signé par sa nouvelle identité.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_identite_changee_ne_recoit_pas_la_cle() {
    let server = mock_server().await;
    // La synchronisation de l'app ne répond pas ici : dans un salon chiffré, elle relit les
    // membres en fond, et le faux serveur rend à chaque lecture les clés de signature de tous
    // les comptes. Une lecture partie avant le changement d'identité rapporterait l'ancienne.
    Mock::given(path("/_matrix/client/unstable/org.matrix.simplified_msc3575/sync"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(3600)))
        .with_priority(1)
        .mount(server.server())
        .await;
    let bench = banc::signed_session(&server).await;
    sync(&bench, &server, room_with(&["@signe:localhost"])).await;
    let other = peer(&server, "@signe:localhost", "SIGNE", true).await;
    let alpaga = bench.service.client().await.unwrap();
    let room = alpaga.get_room(room_id!("!salon:localhost")).unwrap();
    let user = other.user_id().unwrap();
    let read = async || alpaga.encryption().request_user_identity(user).await.unwrap().unwrap();
    read().await.verify().await.expect("vérification du compte");
    assert!(read().await.is_verified());
    let asked = serde_json::json!({ "@signe:localhost": { "SIGNE": {} } });

    let mut before = asked.clone();
    assert!(Devices::new(room.clone()).recipients(&mut before).await);
    let mut checked = from("@signe:localhost", "SIGNE", VerificationState::Verified);
    let used = other.encryption().curve25519_key().await.unwrap().to_base64();
    checked.algorithm_info = AlgorithmInfo::OlmV1Curve25519AesSha2 { curve25519_public_key_base64: used };
    assert_eq!(judge(&room, "@signe:localhost", content("SIGNE", ROOM), Some(checked)).await, Ok(()));

    other.encryption().reset_cross_signing().await.expect("nouvelle identité");
    assert!(read().await.has_verification_violation());
    let mut after = asked;
    assert!(!Devices::new(room).recipients(&mut after).await);
}

/// « * », tous les appareils d'un compte, est refusé, sans rien lire.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tous_les_appareils_d_un_compte_est_refuse() {
    let (server, _bench, room) = call_room().await;
    let mut messages = serde_json::json!({ "@jamais:localhost": { "*": {} } });
    assert!(!Devices::new(room).recipients(&mut messages).await);
    assert_eq!(messages, serde_json::json!({}));
    let asked = server.server().received_requests().await.unwrap();
    assert!(asked.iter().all(|request| !String::from_utf8_lossy(&request.body).contains("@jamais:localhost")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_appareil_non_signe_ne_rejoint_pas() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let refused = bench.service.call_own_device().await.unwrap_err();
    assert_eq!(refused.to_string(), UNVERIFIED);
    drop(bench);

    let server = mock_server().await;
    let bench = banc::signed_session(&server).await;
    bench.service.call_own_device().await.expect("un appareil signé rejoint");
}
