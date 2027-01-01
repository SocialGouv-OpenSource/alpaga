//! Vérification par emojis : à qui part la demande (#1138). Le SDK choisit parmi
//! les appareils qu'il connaît déjà : sans liste à jour, un appareil ajouté depuis
//! ne reçoit rien, et l'agent attend une réponse qui ne peut pas venir. Le parcours
//! entier, avec un vrai deuxième appareil, est dans `reel_tests.rs`.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::matrix::session_tests::{FauxServeur, mock_server};
use matrix_sdk::{
    Client,
    reqwest::{self, StatusCode},
    ruma::{UserId, owned_device_id},
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, Request, ResponseTemplate,
            matchers::{header, method, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::session_tests::{Bench, PATIENCE, user_id};

/// L'autre appareil du compte.
const OTHER: &str = "ANCIEN";

/// Un faux serveur qui tient les clés de chiffrement des appareils, et l'autre
/// appareil du compte. Il a les clés de signature du compte, et s'est signé
/// avec, seulement si `signed`.
async fn server_with_other_device(signed: bool) -> (FauxServeur, Client) {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    // L'appareil d'Alpaga, que le faux serveur ne connaît pas : ses clés sont
    // acceptées sans être gardées. Elles ne comptent pas ici.
    Mock::given(method("POST"))
        .and(path_regex("/keys/upload"))
        .and(header("authorization", "Bearer 1234"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "one_time_key_counts": {} })))
        .with_priority(1)
        .mount(server.server())
        .await;
    server.mock_crypto_endpoints_preset().await;
    server.mock_room_keys_version().none().mount().await;
    Mock::given(method("PUT"))
        .and(path_regex("/sendToDevice/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;

    let me = UserId::parse(user_id()).unwrap();
    let other = server.client_builder_for_crypto_end_to_end(&me, &owned_device_id!("ANCIEN")).build().await;
    server.mock_sync().ok_and_run(&other, |_| {}).await;
    if signed {
        other.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    }
    (server, other)
}

/// Ce que le serveur répond sur les appareils du compte.
async fn device_list(server: &MatrixMockServer) -> Value {
    let response = reqwest::Client::new()
        .post(format!("{}/_matrix/client/v3/keys/query", server.uri()))
        .body(json!({ "device_keys": { user_id(): [] } }).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    serde_json::from_str(&response.text().await.unwrap()).unwrap()
}

/// Répond `body` à toute question sur les appareils, à la place du faux serveur,
/// tant que `active` est vrai. (Pas de `mount_as_scoped` : wiremock 0.6.5 retire
/// la mauvaise réponse quand elles ont des priorités différentes.)
fn answer_devices(body: &Value, active: Arc<AtomicBool>) -> Mock {
    Mock::given(method("POST"))
        .and(path_regex("/keys/query"))
        .and(move |_: &Request| active.load(Ordering::Relaxed))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .with_priority(1)
}

/// La session d'Alpaga, ouverte contre ce serveur.
async fn open_session(server: &MatrixMockServer) -> Bench {
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    bench
}

/// Les appareils à qui une demande de vérification est partie, envoi par envoi.
async fn recipients(server: &MatrixMockServer) -> Vec<Vec<String>> {
    server
        .server()
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.url.path().contains("/sendToDevice/m.key.verification.request/"))
        .map(|request| {
            let body: Value = request.body_json().unwrap();
            body["messages"][user_id()].as_object().map(|devices| devices.keys().cloned().collect()).unwrap_or_default()
        })
        .collect()
}

/// Un téléphone vient d'être ajouté au compte, et vérifié par l'autre appareil.
/// Alpaga n'a encore que la liste d'avant : la demande parvient quand même au
/// téléphone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demande_a_un_appareil_ajoute_depuis() {
    let (server, other) = server_with_other_device(true).await;
    let me = UserId::parse(user_id()).unwrap();
    let late = device_list(&server).await;
    let _phone = server.set_up_new_device_for_encryption(&other, &owned_device_id!("TELEPHONE"), vec![]).await;
    let phone = other.encryption().get_device(&me, "TELEPHONE".into()).await.unwrap().expect("téléphone connu");
    phone.verify().await.expect("téléphone vérifié par l'autre appareil");

    let stale = Arc::new(AtomicBool::new(true));
    answer_devices(&late, stale.clone()).mount(server.server()).await;
    let bench = open_session(&server).await;
    let encryption = bench.service.client().await.unwrap().encryption();
    assert!(encryption.request_user_identity(&me).await.unwrap().is_some(), "l'identité du compte est connue");
    assert!(encryption.get_device(&me, OTHER.into()).await.unwrap().is_some(), "l'autre appareil est connu");
    assert!(encryption.get_device(&me, "TELEPHONE".into()).await.unwrap().is_none(), "la liste n'est pas en retard");
    stale.store(false, Ordering::Relaxed);

    bench.service.clone().verification_start().await.expect("demande envoyée");
    let mut sent = recipients(&server).await;
    sent.iter_mut().for_each(|devices| devices.sort());
    assert_eq!(sent, [[OTHER, "TELEPHONE"]], "la demande n'est pas partie aux deux appareils");
}

/// Aucun appareil ne peut recevoir la demande : le seul autre n'est pas vérifié.
/// Alpaga le dit, avec l'autre moyen de vérifier, et n'envoie rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn aucun_appareil_verifie() {
    let (server, _other) = server_with_other_device(true).await;
    let mut unsigned = device_list(&server).await;
    // Sans la signature du compte : ne reste que celle de l'appareil lui-même.
    let signatures = unsigned["device_keys"][user_id()][OTHER]["signatures"][user_id()].as_object_mut().unwrap();
    signatures.retain(|key, _| key == &format!("ed25519:{OTHER}"));
    assert_eq!(signatures.len(), 1);
    answer_devices(&unsigned, Arc::new(AtomicBool::new(true))).mount(server.server()).await;

    let bench = open_session(&server).await;
    let error = bench.service.clone().verification_start().await.expect_err("demande envoyée à personne");
    let message = format!("{error:#}");
    assert!(message.contains("Aucun autre appareil vérifié") && message.contains("clé de récupération"), "{message}");
    assert!(recipients(&server).await.is_empty(), "une demande est partie");
    // L'interface le reçoit aussi comme une étape : la TUI n'a que ce chemin.
    assert_eq!(bench.emitted("verification"), [json!({ "stage": "cancelled", "reason": message })]);
}

/// Le compte n'a jamais eu de clés de signature : l'explication reste la sienne.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn compte_sans_cles_de_signature() {
    let (server, _other) = server_with_other_device(false).await;
    let bench = open_session(&server).await;
    let error = bench.service.clone().verification_start().await.expect_err("demande envoyée sans identité");
    assert!(format!("{error:#}").contains("pas encore de clés de chiffrement"), "{error:#}");
    assert!(recipients(&server).await.is_empty(), "une demande est partie");
}

/// Une réponse qui tarde : le temps d'annuler, ou de cliquer une seconde fois.
const SLOW: Duration = Duration::from_secs(1);

/// Le serveur tarde à répondre à `path`.
async fn slow_down(server: &MatrixMockServer, path: &str, body: &Value) {
    Mock::given(path_regex(path))
        .respond_with(ResponseTemplate::new(200).set_body_json(body).set_delay(SLOW))
        .with_priority(1)
        .mount(server.server())
        .await;
}

/// Les messages de vérification partis vers les autres appareils, dans l'ordre :
/// `request`, `cancel`…
async fn sent(server: &MatrixMockServer) -> Vec<String> {
    let requests = server.server().received_requests().await.unwrap();
    let kind = |path: &str| Some(path.split_once("/sendToDevice/m.key.verification.")?.1.split('/').next()?.to_owned());
    requests.iter().filter_map(|request| kind(request.url.path())).collect()
}

/// Attend la première tentative : elle lit alors les appareils, ce que le serveur fait
/// durer. (Compter les `/keys/query` ne suffirait pas : le SDK en envoie de lui-même.)
async fn until_started(bench: &Bench) {
    tokio::time::timeout(PATIENCE, async {
        while bench.service.verifying.lock().unwrap().attempt == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("la vérification n'a pas commencé");
}

/// Attend que la demande soit arrivée au serveur, sans attendre qu'il y réponde.
async fn until_sent(server: &MatrixMockServer) {
    tokio::time::timeout(PATIENCE, async {
        while sent(server).await.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("la demande n'est jamais partie");
}

/// Les étapes montrées à l'agent.
fn stages(bench: &Bench) -> Vec<String> {
    bench.emitted("verification").iter().map(|update| update["stage"].as_str().unwrap().to_owned()).collect()
}

/// « Annuler » pendant la lecture des appareils (#1144) : aucune demande ne part,
/// et l'écran d'attente ne revient pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn annuler_avant_l_envoi() {
    let (server, _other) = server_with_other_device(true).await;
    let devices = device_list(&server).await;
    let bench = open_session(&server).await;
    slow_down(&server, "/keys/query", &devices).await;

    let starting = tokio::spawn(bench.service.clone().verification_start());
    until_started(&bench).await;
    bench.service.verification_cancel().await;
    starting.await.unwrap().expect("une annulation n'est pas une erreur");

    assert!(sent(&server).await.is_empty(), "la demande est partie quand même : {:?}", sent(&server).await);
    assert!(stages(&bench).is_empty(), "l'écran d'attente revient : {:?}", stages(&bench));
}

/// « Annuler » pendant que la demande part : elle est annulée sur l'autre appareil,
/// et l'écran d'attente ne revient pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn annuler_pendant_l_envoi() {
    let (server, _other) = server_with_other_device(true).await;
    let bench = open_session(&server).await;
    slow_down(&server, "/sendToDevice/m.key.verification.request/", &json!({})).await;

    let starting = tokio::spawn(bench.service.clone().verification_start());
    until_sent(&server).await;
    bench.service.verification_cancel().await;
    starting.await.unwrap().expect("une annulation n'est pas une erreur");

    assert_eq!(sent(&server).await, ["request", "cancel"], "l'autre appareil attend encore");
    assert!(stages(&bench).is_empty(), "l'écran d'attente revient : {:?}", stages(&bench));
}

/// Double clic sur « Renvoyer la demande » : une seule demande reste, avec un seul
/// suivi.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn double_envoi() {
    let (server, _other) = server_with_other_device(true).await;
    let devices = device_list(&server).await;
    let bench = open_session(&server).await;
    slow_down(&server, "/keys/query", &devices).await;

    let first = tokio::spawn(bench.service.clone().verification_start());
    until_started(&bench).await;
    let second = tokio::spawn(bench.service.clone().verification_start());
    first.await.unwrap().expect("premier clic");
    second.await.unwrap().expect("second clic");

    assert_eq!(sent(&server).await, ["request"], "deux demandes sont parties");
    assert_eq!(stages(&bench), ["requested"], "deux suivis sont lancés");
    // La demande gardée est bien suivie : « Annuler » l'annule sur l'autre appareil.
    bench.service.verification_cancel().await;
    assert_eq!(sent(&server).await, ["request", "cancel"]);
}

// ------------------------------------------- demande partie d'un autre appareil (#1725)

/// Ce que contient une demande envoyée par `device`.
fn request_from(device: &str) -> Value {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    json!({ "from_device": device, "methods": ["m.sas.v1"], "timestamp": now, "transaction_id": FLOW })
}

const FLOW: &str = "demande";

/// Alpaga reçoit un message de vérification, dans une réponse de synchronisation.
async fn receive(server: &MatrixMockServer, bench: &Bench, sender: &str, kind: &str, content: Value) {
    let event = json!({ "type": format!("m.key.verification.{kind}"), "sender": sender, "content": content });
    let client = bench.service.client().await.unwrap();
    server
        .mock_sync()
        .ok_and_run(&client, |builder| {
            builder.add_to_device_event(event);
        })
        .await;
}

/// Une session qui connaît déjà les appareils de `user`.
async fn session_knowing(server: &MatrixMockServer, user: &str, device: &str) -> Bench {
    let bench = open_session(server).await;
    let user = UserId::parse(user).unwrap();
    let encryption = bench.service.client().await.unwrap().encryption();
    encryption.request_user_identity(&user).await.unwrap();
    assert!(encryption.get_device(&user, device.into()).await.unwrap().is_some(), "{device} n'est pas connu");
    bench
}

async fn until(what: &str, reached: impl AsyncFn() -> bool) {
    tokio::time::timeout(PATIENCE, async {
        while !reached().await {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("jamais vu : {what}"));
}

/// Elle se montre, sous le nom de l'appareil ; acceptée, la comparaison commence.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demande_recue_et_acceptee() {
    let (server, _other) = server_with_other_device(true).await;
    let bench = session_knowing(&server, &user_id(), OTHER).await;
    receive(&server, &bench, &user_id(), "request", request_from(OTHER)).await;
    until("la demande", async || !stages(&bench).is_empty()).await;
    assert_eq!(bench.emitted("verification"), [json!({ "stage": "received", "device": OTHER })]);
    assert!(sent(&server).await.is_empty(), "une réponse est partie avant celle de l'agent");

    bench.service.verification_accept().expect("demande acceptée");
    until("la comparaison", async || sent(&server).await.len() >= 2).await;
    assert_eq!(sent(&server).await[..2], ["ready", "start"]);
    assert_eq!(stages(&bench)[..2], ["received", "accepted"]);
}

/// Acceptée sur un autre appareil : elle se retire, et ne peut plus être acceptée ici.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demande_recue_puis_retiree() {
    let (server, _other) = server_with_other_device(true).await;
    let bench = session_knowing(&server, &user_id(), OTHER).await;
    receive(&server, &bench, &user_id(), "request", request_from(OTHER)).await;
    until("la demande", async || !stages(&bench).is_empty()).await;

    let cancel = json!({ "transaction_id": FLOW, "code": "m.accepted", "reason": "acceptée ailleurs" });
    receive(&server, &bench, &user_id(), "cancel", cancel).await;
    until("la fin", async || stages(&bench).len() >= 2).await;
    assert_eq!(stages(&bench), ["received", "cancelled"]);
    bench.service.verification_accept().expect_err("demande retirée");
    assert!(sent(&server).await.is_empty(), "une réponse est partie : {:?}", sent(&server).await);
}

/// « Refuser » le dit à l'autre appareil.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demande_recue_et_refusee() {
    let (server, _other) = server_with_other_device(true).await;
    let bench = session_knowing(&server, &user_id(), OTHER).await;
    receive(&server, &bench, &user_id(), "request", request_from(OTHER)).await;
    until("la demande", async || !stages(&bench).is_empty()).await;
    bench.service.verification_cancel().await;
    assert_eq!(sent(&server).await, ["cancel"]);
    assert_eq!(stages(&bench), ["received"], "un refus n'a rien à dire de plus");
}

/// Celle d'un autre compte est ignorée : le SDK la garde, l'agent ne voit rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demande_d_un_autre_compte() {
    const STRANGER: &str = "@autre:localhost";
    let (server, _other) = server_with_other_device(true).await;
    let stranger = UserId::parse(STRANGER).unwrap();
    let theirs = server.client_builder_for_crypto_end_to_end(&stranger, &owned_device_id!("AUTRE")).build().await;
    server.mock_sync().ok_and_run(&theirs, |_| {}).await;

    let bench = session_knowing(&server, STRANGER, "AUTRE").await;
    receive(&server, &bench, STRANGER, "request", request_from("AUTRE")).await;
    let encryption = bench.service.client().await.unwrap().encryption();
    assert!(encryption.get_verification_request(&stranger, FLOW).await.is_some(), "la demande n'est pas arrivée");

    // La nôtre, arrivée après, est la seule montrée.
    encryption.request_user_identity(&UserId::parse(user_id()).unwrap()).await.unwrap();
    receive(&server, &bench, &user_id(), "request", request_from(OTHER)).await;
    until("notre demande", async || !stages(&bench).is_empty()).await;
    assert_eq!(bench.emitted("verification"), [json!({ "stage": "received", "device": OTHER })]);
}

/// Une vérification commence ici, sa demande pas encore partie : celle qui arrive ne la
/// remplace pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demande_recue_pendant_une_autre() {
    let (server, _other) = server_with_other_device(true).await;
    let bench = session_knowing(&server, &user_id(), OTHER).await;
    let ours = bench.service.end_verification(true).await;
    receive(&server, &bench, &user_id(), "request", request_from(OTHER)).await;
    until("le refus", async || !sent(&server).await.is_empty()).await;
    assert_eq!(sent(&server).await, ["cancel"]);
    assert!(stages(&bench).is_empty(), "elle s'affiche : {:?}", stages(&bench));
    assert_eq!(bench.service.verifying.lock().unwrap().attempt, ours);
}

/// Ni cet appareil ni l'autre ne sont vérifiés : comparer des emojis n'y changerait rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demande_d_un_appareil_non_verifie() {
    let (server, _other) = server_with_other_device(false).await;
    let bench = session_knowing(&server, &user_id(), OTHER).await;
    receive(&server, &bench, &user_id(), "request", request_from(OTHER)).await;
    until("la demande écartée", async || {
        let verifying = bench.service.verifying.lock().unwrap();
        verifying.attempt == 1 && !verifying.taken
    })
    .await;
    assert!(stages(&bench).is_empty(), "elle s'affiche : {:?}", stages(&bench));
}
