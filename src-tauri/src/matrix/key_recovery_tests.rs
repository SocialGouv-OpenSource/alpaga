//! Clé de récupération et vérification de la session (#316) : ce que
//! l'interface reçoit selon ce que le SDK sait de l'appareil et du coffre de
//! secrets, la clé refusée ou acceptée, « Plus tard », et rien qui survive à la
//! déconnexion. Sur le banc d'essai de `session_tests` : faux hôte, et faux
//! serveur Matrix quand il faut un client.

use crate::matrix::session_tests::{FauxServeur, mock_server};
use std::{sync::atomic::Ordering, time::Duration};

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
            Mock, ResponseTemplate,
            matchers::{method, path_regex},
        },
    },
};
use serde_json::json;

use super::{
    Me,
    session_tests::{Bench, open_for, quiet_sliding_sync, user_id},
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
/// La synchronisation glissante de l'app y reçoit une réponse sans rien de
/// neuf (`quiet_sliding_sync`). Refusée, elle ferait vider le cache
/// d'événements au bout de 5 s (#1425).
async fn open_session(server: &MatrixMockServer) -> Bench {
    quiet_sliding_sync(server).await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    bench
}

/// Clé refusée : celle d'un autre coffre, une faute de frappe, ou rien.
/// L'interface la redemande avec un message, et rien n'est tenu pour vérifié.
///
/// Le message se lit dans ce que `recover` envoie à l'interface, pas dans l'état
/// du moment (#1025). Ici la clé est tapée dès l'ouverture, avant que la tâche
/// de fond ait fini de calculer l'état de l'appareil : elle le réécrit plusieurs
/// fois au démarrage, et peut le faire entre le refus et sa lecture. Dans l'app,
/// la clé n'est demandée qu'après ce calcul. Preuve de la course :
/// [`le_refus_reste_quand_la_tache_de_fond_reecrit_l_etat`].
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cle_refusee() {
    let server = server_with_secret_storage().await;
    let bench = open_session(&server).await;
    let service = &bench.service;
    for (already, key) in [OTHER_KEY, MISTYPED_KEY, ""].into_iter().enumerate() {
        assert!(service.recover(key.into()).await.is_err(), "clé acceptée : {key}");
        let refused = refused_errors(&bench);
        assert_eq!(refused.len(), already + 1, "un refus par clé, après la clé {key} : {refused:?}");
        assert!(refused[already].contains("incorrecte"), "{refused:?}");
        assert!(!service.stop_asking_recovery.load(Ordering::Relaxed), "la clé n'est plus demandée");
        assert!(!service.verified_here.load(Ordering::Relaxed), "tenue pour vérifiée");
    }
}

/// Les messages de refus que le moteur a envoyés à l'interface, dans l'ordre.
fn refused_errors(bench: &Bench) -> Vec<String> {
    bench
        .emitted("session")
        .iter()
        .filter(|state| state["kind"] == "needsRecovery")
        .filter_map(|state| Some(state["error"].as_str()?.to_owned()))
        .collect()
}

/// Preuve de la cause de #1025. Après un refus, l'état vivant porte « clé
/// refusée » ; mais la tâche de fond qui calcule l'état de l'appareil le réécrit
/// (ici `apply_verification`, comme au démarrage) et efface l'erreur de l'état
/// du moment. Elle reste dans ce que le moteur a émis : c'est là que
/// `cle_refusee` la lit. L'ordre fautif est forcé, sans délai ni hasard.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_refus_reste_quand_la_tache_de_fond_reecrit_l_etat() {
    let server = server_with_secret_storage().await;
    let bench = open_session(&server).await;
    let service = &bench.service;

    assert!(service.recover(OTHER_KEY.into()).await.is_err(), "clé acceptée");

    // La tâche de fond réécrit l'état après le refus : vérifié, coffre complet
    // donne « prêt », qui n'a pas d'erreur. C'est l'ordre qui faisait rougir
    // l'ancienne lecture de l'état du moment.
    service.apply_verification(VerificationState::Verified, RecoveryState::Enabled);
    assert!(
        !matches!(service.session_state(), SessionState::NeedsRecovery { error: Some(_), .. }),
        "l'état du moment garde encore l'erreur : {:?}",
        service.session_state()
    );

    // Mais le refus a bien été émis : la lecture de #1025 le retrouve.
    let refused = refused_errors(&bench);
    assert_eq!(refused.len(), 1, "un seul refus émis : {refused:?}");
    assert!(refused[0].contains("incorrecte"), "{refused:?}");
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
