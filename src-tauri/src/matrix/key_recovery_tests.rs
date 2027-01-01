//! Clé de récupération et vérification de la session (#316) : ce que
//! l'interface reçoit selon ce que le SDK sait de l'appareil et du coffre de
//! secrets, la clé refusée ou acceptée, « Plus tard », et rien qui survive à la
//! déconnexion. Sur le banc d'essai de `session_tests` : faux hôte, et faux
//! serveur Matrix quand il faut un client.

use crate::matrix::session_tests::{FauxServeur, mock_server};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use matrix_sdk::{
    encryption::{VerificationState, recovery::RecoveryState},
    ruma::{
        UserId,
        events::secret_storage::key::{
            SecretStorageEncryptionAlgorithm, SecretStorageKeyEventContent, SecretStorageV1AesHmacSha2Properties,
        },
        serde::Base64,
    },
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, Request, ResponseTemplate,
            matchers::{any, method, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::{
    Me,
    key_refusal::{self, KeyRefusal},
    other_server_tests::Journal,
    session_tests::{Bench, open_for, user_id},
};
use crate::model::SessionState;

/// Le coffre de secrets du faux serveur : l'identifiant de sa clé, sa
/// description (vecteur d'initialisation et code d'authentification) et la
/// clé de récupération qui l'ouvre. Repris des exemples de matrix-sdk
/// (`MatrixMockServer::mock_get_secret_storage_key`) : aucune vraie clé.
const KEY_ID: &str = "abc";
const KEY_IV: &str = "xv5b6/p3ExEw++wTyfSHEg==";
const KEY_MAC: &str = "ujBBbXahnTAMkmPUX2/0+VTfUh63pGyVRuBcDMgmJC8=";
const RECOVERY_KEY: &str = "EsTj 3yST y93F SLpB jJsz eAXc 2XzA ygD3 w69H fGaN TKBj jXEd";
/// Une clé bien formée, mais d'un autre coffre (exemple de matrix-sdk-crypto).
const OTHER_KEY: &str = "EsTc LW2K PGiF wKEA 3As5 g5c4 BXwk qeeJ ZJV8 Q9fu gUMN UE4d";
/// La bonne clé, avec une faute de frappe dans le dernier caractère.
const MISTYPED_KEY: &str = "EsTj 3yST y93F SLpB jJsz eAXc 2XzA ygD3 w69H fGaN TKBj jXEe";

/// Ce que l'interface affiche, en clair.
fn shown(bench: &Bench) -> String {
    match bench.service.session_state() {
        SessionState::NeedsRecovery { error: None, .. } => "clé demandée".into(),
        SessionState::NeedsRecovery { error: Some(_), .. } => "clé refusée".into(),
        SessionState::Ready { verified: true, .. } => "vérifiée".into(),
        SessionState::Ready { verified: false, .. } => "non vérifiée".into(),
        SessionState::LoggedOut { .. } => "déconnectée".into(),
        other => format!("{other:?}"),
    }
}

/// Une session ouverte, sans client ni serveur : seul l'état compte ici, et
/// aucune tâche de fond ne le change pendant l'essai.
fn open_without_client(bench: &Bench) {
    *bench.service.me.lock().unwrap() = Some(Me { user_id: user_id(), display_name: "Agent".into(), avatar: None });
    bench.service.set_state(SessionState::Syncing { user_id: user_id() });
}

/// La clé n'est demandée qu'à un appareil non vérifié, et seulement si le
/// compte a un coffre de secrets : sans coffre, elle n'ouvrirait rien.
#[tokio::test]
async fn etat_selon_l_appareil_et_le_coffre() {
    let cases = [
        ("non vérifié, coffre complet", VerificationState::Unverified, RecoveryState::Enabled, "clé demandée"),
        ("non vérifié, coffre incomplet", VerificationState::Unverified, RecoveryState::Incomplete, "clé demandée"),
        ("non vérifié, sans coffre", VerificationState::Unverified, RecoveryState::Disabled, "non vérifiée"),
        ("non vérifié, coffre pas encore lu", VerificationState::Unverified, RecoveryState::Unknown, "non vérifiée"),
        ("vérifié", VerificationState::Verified, RecoveryState::Enabled, "vérifiée"),
        ("pas encore connu", VerificationState::Unknown, RecoveryState::Enabled, "non vérifiée"),
    ];
    for (case, verification, recovery, expected) in cases {
        let bench = Bench::new();
        open_without_client(&bench);
        bench.service.apply_verification(verification, recovery);
        assert_eq!(shown(&bench), expected, "{case}");
    }
}

/// L'écran qui demande la clé sait si le compte est hors de Tchap (#1726).
#[tokio::test]
async fn hors_tchap_l_ecran_de_la_cle_le_sait() {
    for other_server in [false, true] {
        let bench = Bench::new();
        open_without_client(&bench);
        bench.service.other_server.store(other_server, Ordering::Relaxed);
        bench.service.apply_verification(VerificationState::Unverified, RecoveryState::Enabled);
        let state = serde_json::to_value(bench.service.session_state()).unwrap();
        assert_eq!((&state["kind"], &state["otherServer"]), (&json!("needsRecovery"), &json!(other_server)), "{state}");
    }
}

/// « Plus tard » : la clé n'est plus demandée de la session, qui reste
/// affichée non vérifiée jusqu'à une vérification faite ailleurs.
#[tokio::test]
async fn plus_tard() {
    let bench = Bench::new();
    let service = &bench.service;
    open_without_client(&bench);
    service.apply_verification(VerificationState::Unverified, RecoveryState::Enabled);
    assert_eq!(shown(&bench), "clé demandée");

    service.skip_recovery();
    assert_eq!(shown(&bench), "non vérifiée");
    service.apply_verification(VerificationState::Unverified, RecoveryState::Enabled);
    assert_eq!(shown(&bench), "non vérifiée", "la clé n'est plus demandée");
    service.apply_verification(VerificationState::Verified, RecoveryState::Enabled);
    assert_eq!(shown(&bench), "vérifiée", "vérifiée depuis un autre appareil");
}

/// Pendant une vérification par emojis, l'état ne bouge pas : l'écran de
/// comparaison reste affiché.
#[tokio::test]
async fn pendant_une_verification_par_emojis() {
    let bench = Bench::new();
    open_without_client(&bench);
    bench.service.apply_verification(VerificationState::Unverified, RecoveryState::Enabled);
    bench.service.verification_busy.store(true, Ordering::Relaxed);
    bench.service.apply_verification(VerificationState::Verified, RecoveryState::Enabled);
    assert_eq!(shown(&bench), "clé demandée");
}

/// Après la déconnexion, une mise à jour tardive ne rouvre pas la session. La
/// session suivante repart de zéro : sa clé est redemandée, et elle ne passe
/// pas pour vérifiée parce que la précédente l'était.
#[tokio::test]
async fn rien_ne_survit_a_la_deconnexion() {
    let bench = Bench::new();
    let service = &bench.service;
    open_without_client(&bench);
    // Comme après une clé acceptée, ou des emojis confirmés.
    service.stop_asking_recovery.store(true, Ordering::Relaxed);
    service.verified_here.store(true, Ordering::Relaxed);
    service.apply_verification(VerificationState::Unverified, RecoveryState::Enabled);
    assert_eq!(shown(&bench), "vérifiée");

    service.clone().logout().await.unwrap();
    assert_eq!(shown(&bench), "déconnectée");
    service.apply_verification(VerificationState::Verified, RecoveryState::Enabled);
    service.skip_recovery();
    assert_eq!(shown(&bench), "déconnectée", "mise à jour arrivée après la déconnexion");

    open_without_client(&bench);
    service.apply_verification(VerificationState::Unverified, RecoveryState::Enabled);
    assert_eq!(shown(&bench), "clé demandée", "la clé est redemandée");
    service.apply_verification(VerificationState::Unverified, RecoveryState::Disabled);
    assert_eq!(shown(&bench), "non vérifiée", "rien de la session précédente");
}

/// Description de la clé du coffre : vecteur d'initialisation et code
/// d'authentification, qui permettent de reconnaître la bonne clé.
fn key_description() -> SecretStorageKeyEventContent {
    SecretStorageKeyEventContent::new(
        KEY_ID.into(),
        SecretStorageEncryptionAlgorithm::V1AesHmacSha2(SecretStorageV1AesHmacSha2Properties::new(
            Some(Base64::parse(KEY_IV).unwrap()),
            Some(Base64::parse(KEY_MAC).unwrap()),
        )),
    )
}

/// Le faux serveur, avec un coffre de secrets : sa clé par défaut et la
/// description de celle-ci, mais aucun secret dedans. Une donnée de compte
/// absente reçoit un 404 `M_NOT_FOUND`, comme de Synapse. Pas de sauvegarde
/// des clés non plus.
async fn server_with_secret_storage() -> FauxServeur {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    let me = UserId::parse(user_id()).unwrap();
    server.mock_get_default_secret_storage_key().ok(&me, KEY_ID).mount().await;
    server.mock_get_secret_storage_key().ok(&me, &key_description()).mount().await;
    Mock::given(method("GET"))
        .and(path_regex("/account_data/"))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "Account data not found" })),
        )
        .with_priority(10)
        .mount(server.server())
        .await;
    server.mock_query_keys().ok().mount().await;
    server.mock_room_keys_version().none().mount().await;
    server
}

/// La session rangée, ouverte contre ce serveur comme au lancement de l'app.
///
/// La synchronisation glissante de l'app y reçoit la réponse sans rien de
/// neuf du banc (`mock_server()`) : refusée, elle ferait vider le cache
/// d'événements au bout de 5 s (#1425).
async fn open_session(server: &MatrixMockServer) -> Bench {
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    bench
}

/// Clé refusée : celle d'un autre coffre, une faute de frappe, ou rien. Le message est
/// dans la réponse, et rien n'est tenu pour vérifié.
///
/// Il ne se lit pas dans l'état du moment (#1025) : ici la clé est tapée dès
/// l'ouverture, avant que la tâche de fond ait fini de calculer l'état de l'appareil,
/// et elle le réécrit plusieurs fois au démarrage. L'état porte aussi le message quand
/// l'écran de la clé est affiché : `cle_tapee_pendant_une_panne` (`panne_tests`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cle_refusee() {
    let server = server_with_secret_storage().await;
    let bench = open_session(&server).await;
    let service = &bench.service;
    for key in [OTHER_KEY, MISTYPED_KEY, ""] {
        let refused = service.recover(key.into()).await.expect_err("clé acceptée").to_string();
        assert_eq!(refused, KeyRefusal::Wrong.message(), "clé {key}");
        assert!(!service.stop_asking_recovery.load(Ordering::Relaxed), "la clé n'est plus demandée");
        assert!(!service.verified_here.load(Ordering::Relaxed), "tenue pour vérifiée");
    }
}

/// Tapée plus tard, dans l'app déjà ouverte, une clé refusée ne ferme pas l'app : l'écran
/// de la clé ne prend pas sa place, et ce qui est tapé reste dans la fenêtre (#1610).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cle_refusee_dans_l_app_ouverte() {
    let server = server_with_secret_storage().await;
    let bench = open_session(&server).await;
    bench.service.skip_recovery();
    let refused = bench.service.recover(OTHER_KEY.into()).await.expect_err("clé acceptée").to_string();
    assert_eq!(refused, KeyRefusal::Wrong.message());
    assert_eq!(shown(&bench), "non vérifiée");
    let errors: Vec<_> = bench.emitted("session").into_iter().filter(|state| state["error"].is_string()).collect();
    assert!(errors.is_empty(), "l'écran de la clé a pris la place de l'app : {errors:?}");
}

/// Ce que le serveur répond sur le coffre, et ce qu'on dit de la clé (#1610). Seule une
/// clé qui n'ouvre pas le coffre est dite incorrecte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pourquoi_la_cle_n_a_pas_suffi() {
    use KeyRefusal::{Other, Unreachable, Wrong};
    const ALGORITHM: &str = "m.secret_storage.v1.aes-hmac-sha2";
    let checked = json!({ "algorithm": ALGORITHM, "iv": KEY_IV, "mac": KEY_MAC });
    let unchecked = json!({ "algorithm": ALGORITHM });
    let found = |body: &Value| ResponseTemplate::new(200).set_body_json(body);
    let error = |status| ResponseTemplate::new(status).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "" }));
    // Un secret chiffré par une autre clé, sous le nom de celle-ci.
    let foreign = json!({ "encrypted": { KEY_ID: { "iv": KEY_IV, "ciphertext": "AAAA", "mac": KEY_MAC } } });
    let cases = [
        ("clé d'un autre coffre", OTHER_KEY, found(&checked), None, Wrong),
        ("faute de frappe", MISTYPED_KEY, found(&checked), None, Wrong),
        ("clé trop courte", "1111 1111", found(&checked), None, Wrong),
        ("caractère impossible", "EsTj 0OIl", found(&checked), None, Wrong),
        ("coffre sans contrôle de la clé", OTHER_KEY, found(&unchecked), Some(&foreign), Wrong),
        ("secret illisible, clé reconnue", RECOVERY_KEY, found(&checked), Some(&foreign), Other),
        (
            "contrôle de la clé abîmé",
            RECOVERY_KEY,
            found(&json!({ "algorithm": ALGORITHM, "iv": "AAAA", "mac": KEY_MAC })),
            None,
            Other,
        ),
        (
            "contrôle trop court",
            RECOVERY_KEY,
            found(&json!({ "algorithm": ALGORITHM, "iv": KEY_IV, "mac": "AAAA" })),
            None,
            Other,
        ),
        ("coffre d'une autre sorte", RECOVERY_KEY, found(&json!({ "algorithm": "org.exemple.autre" })), None, Other),
        ("coffre absent", RECOVERY_KEY, not_found(), None, Other),
        ("refus du serveur", RECOVERY_KEY, error(403), None, Other),
        ("serveur en panne", RECOVERY_KEY, error(503), None, Unreachable),
        ("trop de demandes", RECOVERY_KEY, error(429), None, Unreachable),
        ("serveur muet", RECOVERY_KEY, found(&checked).set_delay(Duration::from_secs(60)), None, Unreachable),
    ];
    for (case, key, description, secret, expected) in cases {
        let server = mock_server().await;
        for (path, response) in [
            ("/account_data/m.secret_storage.default_key$", found(&json!({ "key": KEY_ID }))),
            ("/account_data/m.secret_storage.key.abc$", description),
            ("/account_data/", secret.map_or_else(not_found, found)),
        ] {
            Mock::given(method("GET")).and(path_regex(path)).respond_with(response).mount(server.server()).await;
        }
        let client = server.client_builder().build().await;
        // Les deux derniers cas attendent toute la limite ; les autres répondent bien avant.
        let limit = Duration::from_secs(if expected == Unreachable { 2 } else { 60 });
        let started = Instant::now();
        assert_eq!(key_refusal::recover(&client, key, limit).await, Err(expected), "{case}");
        assert!(started.elapsed() < Duration::from_secs(30), "{case} : {:?}", started.elapsed());
    }
}

/// L'attente dépassée abandonne l'appel du SDK en route, à la lecture du coffre ou après.
/// Le serveur revenu, la même clé passe (#1610).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_passe_apres_une_attente_abandonnee() {
    for stalled in ["/account_data/m.secret_storage.key.abc", "/keys/query"] {
        let server = server_with_secret_storage().await;
        let silent = Arc::new(AtomicBool::new(true));
        let stalls = silent.clone();
        Mock::given(any())
            .and(move |request: &Request| stalls.load(Ordering::Relaxed) && request.url.path().ends_with(stalled))
            .respond_with(ResponseTemplate::new(503))
            .with_priority(1)
            .mount(server.server())
            .await;
        let client = server.client_builder().build().await;
        let refused = key_refusal::recover(&client, RECOVERY_KEY, Duration::from_secs(2)).await;
        assert_eq!(refused, Err(KeyRefusal::Unreachable), "{stalled}");
        silent.store(false, Ordering::Relaxed);
        assert_eq!(key_refusal::recover(&client, RECOVERY_KEY, key_refusal::LIMIT).await, Ok(()), "{stalled}");
    }
}

fn not_found() -> ResponseTemplate {
    ResponseTemplate::new(404).set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "Account data not found" }))
}

/// Rien de la clé n'arrive au journal, même au niveau le plus bavard : le SDK cite le
/// caractère qui ne va pas dans une clé mal formée (#1610). Le journal n'écoute que le fil
/// de l'essai : c'est celui où `recover` est attendu.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_n_arrive_jamais_au_journal() {
    let server = server_with_secret_storage().await;
    let bench = open_session(&server).await;
    let journal = Journal::default();
    let _listening = journal.listen();
    let malformed = format!("{RECOVERY_KEY}0");
    for key in [malformed.as_str(), MISTYPED_KEY, OTHER_KEY, RECOVERY_KEY] {
        let _ = bench.service.recover(key.into()).await;
    }
    let text = journal.text();
    assert_eq!(text.matches("par la clé de récupération : clé incorrecte").count(), 3, "l'essai n'écoute pas");
    for part in RECOVERY_KEY.split(' ').chain(OTHER_KEY.split(' ')).chain(["jXEe"]) {
        assert!(!text.contains(part), "un morceau de la clé est au journal");
    }
    for clue in ["invalid character", "parity byte", "InvalidCharacter", "Parity("] {
        assert!(!text.contains(clue), "« {clue} » : le texte de l'erreur est au journal");
    }
}

/// La bonne clé, collée avec des espaces autour, ouvre un coffre qui n'a pas la
/// clé de signature des appareils : coffre incomplet, ou secrets chiffrés avec
/// une autre clé. matrix-sdk ne signe alors pas l'appareil. La clé n'est plus
/// demandée, puisqu'elle était juste, mais la session ne doit pas passer pour
/// vérifiée (#325).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bonne_cle_sans_cle_de_signature() {
    let server = server_with_secret_storage().await;
    let bench = open_session(&server).await;
    let service = &bench.service;
    service.recover(format!("  {RECOVERY_KEY}\n")).await.expect("la bonne clé ouvre le coffre");

    let client = service.client().await.unwrap();
    let status = client.encryption().cross_signing_status().await;
    assert!(!status.is_some_and(|status| status.has_self_signing), "le coffre n'avait pas la clé de signature");
    assert!(service.stop_asking_recovery.load(Ordering::Relaxed), "la clé juste est encore demandée");
    assert_eq!(shown(&bench), "non vérifiée", "session affichée vérifiée sans être signée (#325)");
    assert!(!service.verified_here.load(Ordering::Relaxed), "tenue pour vérifiée ici");
}

/// La session prend fin pendant que le serveur répond à la clé (jeton refusé,
/// par exemple). La réponse, arrivée après la déconnexion, ne rouvre pas la
/// session, et rien n'en passe à la suivante : sa clé sera demandée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cle_arrivee_apres_la_deconnexion() {
    let server = server_with_secret_storage().await;
    // La description de la clé, lue par `recover`, n'arrive qu'après la
    // déconnexion. Si la déconnexion durait plus longtemps, l'essai passerait
    // sans rien prouver, mais n'échouerait pas à tort.
    let key_path = format!("/account_data/m.secret_storage.key.{KEY_ID}");
    Mock::given(method("GET"))
        .and(path_regex(format!("{key_path}$")))
        .respond_with(ResponseTemplate::new(200).set_body_json(key_description()).set_delay(Duration::from_secs(2)))
        .with_priority(1)
        .mount(server.server())
        .await;
    let bench = open_session(&server).await;
    let service = bench.service.clone();
    let recovering = tokio::spawn({
        let service = service.clone();
        async move { service.recover(RECOVERY_KEY.into()).await }
    });
    tokio::time::timeout(Duration::from_secs(10), async {
        while !server
            .server()
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .any(|r| r.url.path().ends_with(&key_path))
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("la clé n'a jamais été envoyée");

    service.clone().logout().await.unwrap();
    assert_eq!(shown(&bench), "déconnectée");
    let _ = recovering.await.unwrap();
    assert_eq!(shown(&bench), "déconnectée", "session rouverte par la réponse");
    assert!(!service.stop_asking_recovery.load(Ordering::Relaxed), "la session suivante ne demandera pas la clé");
    assert!(!service.verified_here.load(Ordering::Relaxed), "la session suivante passera pour vérifiée");
}
