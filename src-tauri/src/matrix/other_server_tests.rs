//! Connexion à un serveur hors Tchap (#1179), contre un faux serveur : ce qui
//! est demandé et dans quel ordre, ce que devient le mot de passe, et chaque
//! refus. Contre un vrai Synapse : `reel_autre_serveur_*` (`reel_tests.rs`).

use std::{
    io::Write,
    path::Path,
    sync::{Arc, LazyLock, Mutex},
};

use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path},
    },
};
use serde_json::{Value, json};

use super::session_tests::{Bench, FauxServeur, mock_server, quiet_sliding_sync};

const USER: &str = "camille";
const PASSWORD: &str = "mot-de-passe-fictif-1179";
const LOGIN: &str = "/_matrix/client/v3/login";

/// Tout ce que l'app et le SDK écrivent au journal, au niveau le plus bavard.
#[derive(Clone, Default)]
pub(super) struct Journal(Arc<Mutex<Vec<u8>>>);

impl Write for Journal {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Journal {
    /// À garder tant que l'essai écoute. Il n'entend que son propre fil, où
    /// toute la connexion a lieu : ces essais n'en ont qu'un.
    ///
    /// Un second abonné, inscrit pour de bon, l'accompagne (#1227) : avec un seul,
    /// `tracing` tait pour tous une ligne qu'un autre essai, sur un autre fil,
    /// rencontre le premier.
    fn listen(&self) -> tracing::subscriber::DefaultGuard {
        static SECOND: LazyLock<tracing::Dispatch> =
            LazyLock::new(|| tracing::Dispatch::new(tracing::subscriber::NoSubscriber::new()));
        LazyLock::force(&SECOND);
        self.listen_alone()
    }

    /// Le seul abonné, comme celui de l'app.
    pub(super) fn listen_alone(&self) -> tracing::subscriber::DefaultGuard {
        let journal = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || journal.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    pub(super) fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

/// Un serveur qui annonce ces façons de se connecter.
async fn announces(server: &MatrixMockServer, flows: Value) {
    Mock::given(method("GET"))
        .and(path(LOGIN))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "flows": flows })))
        .mount(server.server())
        .await;
}

async fn ordinary() -> FauxServeur {
    let server = mock_server().await;
    server.mock_versions().with_simplified_sliding_sync().ok().mount().await;
    announces(&server, json!([{ "type": "m.login.password" }])).await;
    server
}

/// Ce que le serveur répond au mot de passe.
async fn answers(server: &MatrixMockServer, response: ResponseTemplate) {
    Mock::given(method("POST")).and(path(LOGIN)).respond_with(response).mount(server.server()).await;
}

async fn attempt(bench: &Bench, address: &str) -> Result<(), String> {
    let login = bench.service.clone().login_password(address.to_owned(), USER.to_owned(), PASSWORD.to_owned());
    // Ce que la page reçoit d'un échec (`fail`, dans `lib.rs`).
    login.await.map_err(|e| format!("{e:#}"))
}

/// Les demandes de connexion reçues : leur corps.
async fn logins(server: &MatrixMockServer) -> Vec<Value> {
    let received = server.server().received_requests().await.unwrap();
    let logins = received.iter().filter(|request| request.method.as_str() == "POST" && request.url.path() == LOGIN);
    logins.map(|request| serde_json::from_slice(&request.body).unwrap()).collect()
}

/// Aucun fichier sous `dir` ne contient le mot de passe.
fn nowhere_in(dir: &Path) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            nowhere_in(&path);
        } else if let Ok(bytes) = std::fs::read(&path) {
            let found = bytes.windows(PASSWORD.len()).any(|part| part == PASSWORD.as_bytes());
            assert!(!found, "le mot de passe est dans {}", path.display());
        }
    }
}

/// La connexion réussit : le mot de passe n'est que dans la requête. La session
/// est rangée comme les autres, avec sa marque, et rien de Tchap n'est demandé.
#[tokio::test]
async fn connexion_par_mot_de_passe() {
    let server = ordinary().await;
    quiet_sliding_sync(&server).await;
    server.mock_login().ok().expect(1).named("connexion").mount().await;
    let journal = Journal::default();
    let listening = journal.listen();
    let bench = Bench::new();

    attempt(&bench, &server.uri()).await.unwrap();

    let sent = logins(&server).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["type"], "m.login.password");
    assert_eq!(sent[0]["identifier"]["user"], USER);
    assert_eq!(sent[0]["password"], PASSWORD);

    let stored = bench.stored().expect("session rangée");
    assert!(stored.other_server);
    assert_eq!(stored.homeserver.trim_end_matches('/'), server.uri());
    assert_eq!(bench.stores(), [stored.store_id.as_str()]);
    assert!(!serde_json::to_string(&stored).unwrap().contains(PASSWORD));
    nowhere_in(&bench.stores_dir());
    assert!(!format!("{:?}", bench.emitted("session")).contains(PASSWORD));
    assert!(!format!("{:?}", bench.service.session_state()).contains(PASSWORD));

    // Ce qui n'existe que sur Tchap se refuse ou se tait, sans une requête.
    let service = &bench.service;
    assert_eq!(service.person_email("@leo.martin-exemple.test:exemple.test".into()).await.unwrap(), None);
    let error = service.search_people("leo.martin@exemple.test".into()).await.unwrap_err().to_string();
    assert!(error.contains("n'est pas Tchap"), "{error}");
    let found = service.search_people("@leo:externe.exemple.test".into()).await.unwrap();
    assert!(!found[0].external, "le nom d'un serveur hors Tchap ne dit pas qui est externe");
    bench.service.antivirus.remember_file("$piece", "mxc://exemple.test/piece", "piece.pdf", false);
    let error = service.media_scan("$piece".into()).await.unwrap_err().to_string();
    assert!(error.contains("antivirus"), "{error}");
    let received = server.server().received_requests().await.unwrap();
    for request in &received {
        let path = request.url.path();
        for tchap in ["identity", "openid", "access_rules", "media_proxy", "media/download"] {
            assert!(!path.contains(tchap), "demandé hors Tchap : {path}");
        }
    }

    bench.service.clone().logout().await.unwrap();
    drop(listening);
    let journal = journal.text();
    assert!(journal.contains("Got response"), "le journal n'est pas écouté");
    assert!(!journal.contains(PASSWORD), "le mot de passe est au journal");
}

/// Relancée, l'app rouvre la session et sait toujours qu'elle est hors Tchap.
/// Une session rangée avant cette marque, elle, est sur Tchap.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_marque_reste_a_la_relance() {
    let server = ordinary().await;
    quiet_sliding_sync(&server).await;
    server.mock_login().ok().mount().await;
    let mut bench = Bench::new();
    attempt(&bench, &server.uri()).await.unwrap();
    let mut before = serde_json::to_value(bench.stored().unwrap()).unwrap();
    bench.close_app().await;
    bench.reopen_app();
    assert!(!bench.service.on_other_server());
    bench.service.clone().restore().await;
    assert!(bench.service.on_other_server());

    before.as_object_mut().unwrap().remove("other_server");
    let before: crate::storage::StoredSession = serde_json::from_value(before).unwrap();
    assert!(!before.other_server);
}

/// Chaque refus du serveur, ou de ce qui est devant lui, a sa phrase. Le
/// serveur répète ici le mot de passe : il n'arrive ni à l'écran ni au journal.
#[tokio::test]
async fn refus_du_mot_de_passe() {
    let matrix = |status: u16, code: &str| {
        ResponseTemplate::new(status).set_body_json(json!({ "errcode": code, "error": format!("non : {PASSWORD}") }))
    };
    let page = format!("<html>{PASSWORD}</html>");
    for (response, expected) in [
        (matrix(403, "M_FORBIDDEN"), "Identifiant ou mot de passe refusé"),
        (matrix(403, "M_USER_DEACTIVATED"), "désactivé"),
        (matrix(400, "M_UNKNOWN"), "erreur 400"),
        (ResponseTemplate::new(403).set_body_string(&page), "L'hébergeur de ce serveur refuse Alpaga (erreur 403)"),
        (ResponseTemplate::new(404).set_body_string(&page), "Aucun serveur Matrix"),
        (ResponseTemplate::new(200).set_body_string(&page), "Aucun serveur Matrix"),
    ] {
        let server = ordinary().await;
        answers(&server, response).await;
        let journal = Journal::default();
        let listening = journal.listen();
        let bench = Bench::new();
        let error = attempt(&bench, &server.uri()).await.unwrap_err();
        drop(listening);
        assert!(error.contains(expected), "{expected} : {error}");
        assert!(!error.contains(PASSWORD), "{error}");
        let journal = journal.text();
        assert!(journal.contains("connexion à un autre serveur impossible"), "refus absent du journal ({expected})");
        assert!(!journal.contains(PASSWORD), "le mot de passe est au journal ({expected})");
        assert!(bench.stored().is_none(), "session rangée malgré le refus");
        assert!(bench.stores().is_empty(), "la base neuve reste");
        assert!(bench.emitted("session").is_empty(), "l'écran de connexion a changé");
    }
}

/// Rien ne va au serveur quand il n'est pas sûr, ou qu'il ne convient pas : le
/// mot de passe n'est pas envoyé.
#[tokio::test]
async fn mot_de_passe_jamais_envoye() {
    let refused = async |server: &MatrixMockServer, expected: &str| {
        let bench = Bench::new();
        let error = attempt(&bench, &server.uri()).await.unwrap_err();
        assert!(error.contains(expected), "{expected} : {error}");
        assert!(logins(server).await.is_empty(), "mot de passe envoyé ({expected})");
        assert!(bench.stores().is_empty(), "la base neuve reste ({expected})");
    };

    // Un serveur sans connexion par mot de passe, comme ceux de Tchap.
    let server = mock_server().await;
    server.mock_versions().with_simplified_sliding_sync().ok().mount().await;
    announces(&server, json!([{ "type": "m.login.sso" }, { "type": "m.login.token" }])).await;
    refused(&server, "ne propose pas la connexion par mot de passe").await;

    // Un serveur sans la synchronisation dont Alpaga a besoin.
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    announces(&server, json!([{ "type": "m.login.password" }])).await;
    refused(&server, "trop ancien").await;

    // L'hébergeur refuse Alpaga dès la première demande.
    let server = mock_server().await;
    let page = ResponseTemplate::new(403).set_body_string("<html>Forbidden</html>");
    Mock::given(method("GET")).respond_with(page).mount(server.server()).await;
    refused(&server, "L'hébergeur de ce serveur refuse Alpaga").await;

    // Le serveur annonce une adresse sans HTTPS.
    let server = ordinary().await;
    let announced = json!({ "m.homeserver": { "base_url": "http://matrix.exemple.invalid" } });
    Mock::given(method("GET"))
        .and(path("/.well-known/matrix/client"))
        .respond_with(ResponseTemplate::new(200).set_body_json(announced))
        .mount(server.server())
        .await;
    refused(&server, "HTTPS").await;

    // Ou il y renvoie.
    let server = mock_server().await;
    server.mock_versions().with_simplified_sliding_sync().ok().mount().await;
    let elsewhere = ResponseTemplate::new(307).insert_header("location", "http://matrix.exemple.invalid/login");
    Mock::given(method("GET")).and(path(LOGIN)).respond_with(elsewhere).mount(server.server()).await;
    refused(&server, "injoignable").await;

    // Une adresse saisie sans HTTPS n'est même pas interrogée.
    let error = attempt(&Bench::new(), "http://matrix.exemple.invalid").await.unwrap_err();
    assert!(error.contains("HTTPS"), "{error}");
}

/// Un seul compte, et rien d'effacé sans le dire : ni la session ouverte, ni
/// celle que le trousseau n'a pas rendue.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_session_deja_la_n_est_pas_remplacee() {
    let server = ordinary().await;
    // La synchronisation glissante de l'app reçoit une réponse sans rien de
    // neuf : refusée, elle ferait vider le cache d'événements au bout de 5 s
    // (#1425), sans rapport avec ce que l'essai regarde.
    quiet_sliding_sync(&server).await;
    server.mock_login().ok().never().named("connexion").mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    bench.lock_keyring();
    bench.service.clone().restore().await;
    let error = attempt(&bench, &server.uri()).await.unwrap_err();
    assert!(error.contains("l'effacerait"), "{error}");
    assert_eq!(bench.stored().unwrap().store_id, "base-actuelle");
    assert_eq!(bench.stores(), ["base-actuelle"]);

    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.service.clone().restore().await;
    assert_eq!(attempt(&bench, &server.uri()).await.unwrap_err(), "Une session est déjà ouverte.");
    assert!(!bench.stored().unwrap().other_server);
}
