//! Alpaga lancé pendant une panne du serveur (#1544). Le serveur répond, mais par
//! une erreur 503 : le SDK relance alors ses requêtes pendant un quart d'heure, là
//! où il abandonne tout de suite sans réseau. Une session vérifiée s'ouvre quand
//! même, avec ce que garde la base locale. Une session qui ne l'est pas attend : sa
//! clé de récupération est demandée avant que l'app ne s'ouvre.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use matrix_sdk::{
    Client,
    authentication::matrix::MatrixSession,
    encryption::VerificationState,
    ruma::{OwnedUserId, UserId},
    test_utils::wiremock::{
        Mock, Request, ResponseTemplate,
        matchers::{any, method, path_regex},
    },
};
use serde_json::{Value, json};

use super::{
    first_sync,
    session_tests::{Bench, FauxServeur, PATIENCE, mock_server, user_id},
    unread_tests::{channel, message, room, rooms_when, state, sync, timeline_with},
};
use crate::storage::StoredSession;

const CANAL: &str = "!canal:localhost";
/// Le critère du ticket : l'app s'ouvre en moins de cinq secondes.
const LIMITE: Duration = Duration::from_secs(5);

/// Un serveur qui tient les clés du compte et répond 503 à tout tant que sa panne
/// est vraie.
struct Serveur {
    faux: FauxServeur,
    panne: Arc<AtomicBool>,
}

impl Serveur {
    async fn new() -> Self {
        let faux = mock_server().await;
        faux.mock_versions().ok().mount().await;
        faux.mock_crypto_endpoints_preset().await;
        faux.mock_room_keys_version().none().mount().await;
        Self { faux, panne: Arc::new(AtomicBool::new(false)) }
    }

    /// Un appareil du compte. Le faux serveur ne range les clés que d'un jeton qu'il
    /// a donné lui-même.
    async fn appareil(&self, id: &str) -> Client {
        self.faux.client_builder_for_crypto_end_to_end(&compte(), id.into()).build().await
    }

    /// La panne commence. À monter après les réponses propres à l'essai : wiremock
    /// décale les réponses qu'on retire quand leurs priorités diffèrent.
    async fn tombe(&self) {
        self.panne.store(true, Ordering::Relaxed);
        let panne = self.panne.clone();
        Mock::given(any())
            .and(move |_: &Request| panne.load(Ordering::Relaxed))
            .respond_with(ResponseTemplate::new(503).set_body_string("Service Unavailable"))
            .with_priority(1)
            .mount(self.faux.server())
            .await;
    }

    fn revient(&self) {
        self.panne.store(false, Ordering::Relaxed);
    }
}

fn compte() -> OwnedUserId {
    UserId::parse(user_id()).unwrap()
}

/// Une session d'Alpaga rangée dans le trousseau, et ouverte sur ce serveur.
async fn ouvrir_session(serveur: &Serveur) -> Bench {
    let session: MatrixSession = serveur.appareil("ALPAGA").await.matrix_auth().session().unwrap();
    let bench = Bench::new();
    bench.set_stored(StoredSession {
        homeserver: serveur.faux.uri(),
        session,
        passphrase: "phrase-d-essai".into(),
        store_id: "base".into(),
        other_server: false,
    });
    bench.add_store("base");
    bench.service.clone().restore().await;
    bench
}

/// Les états de session envoyés à l'interface, dans l'ordre.
fn etats(bench: &Bench) -> Vec<String> {
    bench.emitted("session").iter().map(|etat| etat["kind"].as_str().unwrap().to_owned()).collect()
}

/// Attend un état de session, parmi ceux envoyés après les `deja` premiers.
async fn attendre_etat(bench: &Bench, deja: usize, attendu: &str) {
    bench
        .until_emitted(|| {
            let recus = etats(bench).split_off(deja);
            recus.iter().any(|etat| etat == attendu).then_some(()).ok_or(format!("{attendu} attendu : {recus:?}"))
        })
        .await;
}

/// Une session vérifiée s'ouvre sans attendre le serveur, avec ses salons et leurs
/// messages. L'interface sait que la synchronisation est en panne, puis qu'elle
/// repart, sans relancer l'app.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_verifiee_lancee_pendant_une_panne() {
    let serveur = Serveur::new().await;
    let mut bench = ouvrir_session(&serveur).await;
    let me = user_id();
    let mut canal = room(vec![message(&me, "$bonjour", 2, "Bonjour")], 0, vec![], vec![]);
    // La synchronisation de l'app demande toujours cet état : sans lui, l'ouverture
    // du canal irait le chercher sur le serveur.
    let chiffrement = json!({ "algorithm": "m.megolm.v1.aes-sha2" });
    let etat_du_canal = canal["state"]["events"].as_array_mut().unwrap();
    etat_du_canal.push(state("m.room.encryption", "", &me, "$chiffrement", chiffrement));
    sync(&bench, &serveur.faux, json!({ "next_batch": "s1", "rooms": { "join": { CANAL: canal } } })).await;
    let client = bench.service.client().await.unwrap();
    client.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    serveur
        .faux
        .mock_sync()
        .ok_and_run(&client, |builder| {
            builder.add_change_device(&compte());
        })
        .await;
    assert_eq!(client.encryption().verification_state().get(), VerificationState::Verified);
    drop(client);
    bench.close_app().await;

    serveur.tombe().await;
    let deja = etats(&bench).len();
    let pannes_deja = bench.emitted("sync-status").len();
    bench.reopen_app();
    let debut = Instant::now();
    tauri::async_runtime::spawn(bench.service.clone().restore());
    attendre_etat(&bench, deja, "ready").await;
    let ouverte = debut.elapsed();
    assert!(ouverte < LIMITE, "ouverte en {ouverte:?}");
    let session = bench.emitted("session").pop().unwrap();
    assert_eq!(session["verified"], json!(true), "{session}");
    rooms_when(&bench, "canal de la base locale", |rooms| channel(rooms, CANAL).is_some()).await;

    let synchronisation = |attendu: bool| {
        let recus = bench.emitted("sync-status").split_off(pannes_deja);
        (recus.last() == Some(&json!(attendu))).then_some(()).ok_or(format!("dernier {attendu} attendu : {recus:?}"))
    };
    bench.until_emitted(|| synchronisation(false)).await;
    tokio::time::timeout(PATIENCE, bench.service.clone().timeline_open(CANAL.into(), None))
        .await
        .expect("le canal attend le serveur")
        .unwrap();
    let (messages, _) = timeline_with(&bench, CANAL, None, 1).await;
    assert_eq!(messages[0].1, "$bonjour");

    serveur.revient();
    bench.until_emitted(|| synchronisation(true)).await;
    let sync = bench.service.active.lock().await.as_ref().unwrap().sync.clone();
    let repond = tokio::time::timeout(PATIENCE, first_sync(&sync)).await;
    assert_eq!(repond, Ok(true), "le serveur est revenu, la synchronisation non");
    assert!(!etats(&bench)[deja..].contains(&"needsRecovery".to_owned()), "{:?}", etats(&bench));
}

/// Une session pas encore vérifiée ne s'ouvre pas pendant la panne : elle attend de
/// savoir s'il faut demander la clé, et la demande au retour du serveur. L'app ne
/// s'est montrée à aucun moment avant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_non_verifiee_lancee_pendant_une_panne() {
    let serveur = Serveur::new().await;
    let autre = serveur.appareil("ANCIEN").await;
    serveur.faux.mock_sync().ok_and_run(&autre, |_| {}).await;
    autre.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    coffre(&serveur).await;

    // Première ouverture, serveur en marche : la base locale apprend que l'appareil
    // n'est pas vérifié, et la clé est demandée. Fermée sans y répondre.
    let mut bench = ouvrir_session(&serveur).await;
    attendre_etat(&bench, 0, "needsRecovery").await;
    bench.close_app().await;

    serveur.tombe().await;
    let deja = etats(&bench).len();
    bench.reopen_app();
    tauri::async_runtime::spawn(bench.service.clone().restore());
    attendre_etat(&bench, deja, "syncing").await;
    tokio::time::sleep(LIMITE).await;
    assert_eq!(etats(&bench)[deja..], ["loading", "syncing"], "l'app s'est ouverte sans demander la clé");

    serveur.revient();
    attendre_etat(&bench, deja, "needsRecovery").await;
    assert_eq!(etats(&bench)[deja..], ["loading", "syncing", "needsRecovery"]);
}

/// Un coffre de secrets, dont seule la clé par défaut compte ici.
async fn coffre(serveur: &Serveur) {
    let reponse = |chemin: &str, statut: u16, corps: Value| {
        Mock::given(method("GET"))
            .and(path_regex(chemin))
            .respond_with(ResponseTemplate::new(statut).set_body_json(corps))
    };
    let cle = json!({ "algorithm": "m.secret_storage.v1.aes-hmac-sha2" });
    let absente = json!({ "errcode": "M_NOT_FOUND", "error": "Account data not found" });
    reponse("/account_data/m.secret_storage.default_key$", 200, json!({ "key": "abc" }))
        .mount(serveur.faux.server())
        .await;
    reponse("/account_data/m.secret_storage.key.abc$", 200, cle).mount(serveur.faux.server()).await;
    reponse("/account_data/", 404, absente).mount(serveur.faux.server()).await;
}
