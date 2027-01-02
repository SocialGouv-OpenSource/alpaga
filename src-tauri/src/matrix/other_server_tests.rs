//! Connexion à un serveur hors Tchap (#1179), contre un faux serveur : ce qui
//! est demandé et dans quel ordre, ce que devient le mot de passe, et chaque
//! refus ; puis la connexion par le navigateur (#1856). Contre un vrai Synapse : `reel_autre_serveur_*` (`reel_tests.rs`).

use std::{
    io::Write,
    path::Path,
    sync::{Arc, LazyLock, Mutex},
};

use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path, path_regex},
    },
};
use serde_json::{Value, json};

use super::{
    SessionState, URL_SCHEME, Url,
    antivirus::Verdict,
    session_tests::{Bench, FauxServeur, mock_server, sso_state},
};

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
    pub(super) fn listen(&self) -> tracing::subscriber::DefaultGuard {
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
    assert_eq!(service.media_scan("$piece".into()).await.unwrap(), Verdict::Unscanned);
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

/// Hors Tchap, pas d'antivirus (#1724) : une pièce jointe ne vient qu'après un
/// clic sur elle, jamais toute seule, et rien n'est demandé à un antivirus. Le
/// clic ne vaut que pour ce message. La vignette d'un aperçu de lien, qui se
/// charge toute seule, ne vient jamais.
#[tokio::test]
async fn piece_jointe_apres_un_clic() {
    let server = ordinary().await;
    server.mock_login().ok().mount().await;
    let file = |id: &str, bytes: &[u8]| {
        Mock::given(method("GET"))
            .and(path_regex(format!(r"/media/(download|thumbnail)/exemple\.test/{id}$")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.to_vec()))
    };
    file("rapport", b"%PDF-1.7").expect(1).named("fichier, une fois").mount(server.server()).await;
    file("photo", b"\x89PNG\r\n\x1a\n").expect(1).named("vignette, une fois").mount(server.server()).await;
    file("vocal", b"OggS").expect(1).named("son, une fois").mount(server.server()).await;
    file("autre", b"autre").expect(0).named("image jamais demandée").mount(server.server()).await;
    file("apercu", b"apercu").expect(0).named("vignette d'aperçu").mount(server.server()).await;
    let bench = Bench::new();
    attempt(&bench, &server.uri()).await.unwrap();
    let service = &bench.service;
    service.antivirus.remember_file("$rapport", "mxc://exemple.test/rapport", "rapport.pdf", false);
    service.antivirus.remember_file("$photo", "mxc://exemple.test/photo", "photo.png", true);
    service.antivirus.remember_file("$autre", "mxc://exemple.test/autre", "autre.png", true);
    service.antivirus.remember_file("$photo|0", "mxc://exemple.test/apercu", "apercu", true);
    service.antivirus.remember_playable("$vocal", "mxc://exemple.test/vocal", "vocal.ogg");

    // Avant le clic : rien, par aucun chemin, et pas une requête.
    for id in ["$rapport", "$photo", "$autre", "$vocal"] {
        assert_eq!(service.media_scan(id.into()).await.unwrap(), Verdict::Unscanned, "{id}");
        assert!(service.media_save(id.into()).await.is_err(), "{id} enregistré sans clic");
    }
    for full in [false, true] {
        assert!(service.message_image("$photo", full).await.is_err(), "image montrée sans clic");
    }
    assert!(service.media_play("$vocal".into()).await.is_err(), "son lu sans clic");
    assert!(service.media_accept("$inconnu".into()).is_err(), "message jamais affiché");
    let received = server.server().received_requests().await.unwrap();
    let media = |path: &str| path.contains("/media/download/") || path.contains("/media/thumbnail/");
    assert!(!received.iter().any(|request| media(request.url.path())), "téléchargé sans clic");

    // Après le clic, ce message, et lui seul.
    for id in ["$rapport", "$photo", "$vocal"] {
        assert_eq!(service.media_accept(id.into()).unwrap(), Verdict::Accepted);
        assert_eq!(service.media_scan(id.into()).await.unwrap(), Verdict::Accepted, "{id}");
    }
    assert_eq!(service.media_save("$rapport".into()).await.unwrap(), "rapport.pdf");
    assert_eq!(service.message_image("$photo", false).await.unwrap(), b"\x89PNG\r\n\x1a\n");
    assert_eq!(service.media_play("$vocal".into()).await.unwrap(), b"OggS");
    assert!(service.message_image("$autre", false).await.is_err(), "le clic vaut pour un autre message");
    // La vignette d'un aperçu : jamais, même si la page la demandait comme un message.
    let _ = service.media_accept("$photo|0".into());
    assert!(service.preview_image("$photo", 0).await.is_err(), "vignette d'aperçu chargée");

    let received = server.server().received_requests().await.unwrap();
    assert!(!received.iter().any(|request| request.url.path().contains("media_proxy")), "antivirus interrogé");
    service.clone().logout().await.unwrap();
    assert!(service.antivirus.nothing_accepted(), "le clic a survécu à la session");
}

/// Relancée, l'app rouvre la session et sait toujours qu'elle est hors Tchap.
/// Une session rangée avant cette marque, elle, est sur Tchap.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_marque_reste_a_la_relance() {
    let server = ordinary().await;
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
    server.mock_login().ok().never().named("connexion").mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    bench.lock_keyring();
    bench.service.clone().restore().await;
    let error = attempt(&bench, &server.uri()).await.unwrap_err();
    assert!(error.contains("l'effacerait"), "{error}");
    let error = bench.service.clone().login_browser(server.uri()).await.unwrap_err().to_string();
    assert!(error.contains("l'effacerait"), "{error}");
    assert_eq!(bench.stored().unwrap().store_id, "base-actuelle");
    assert_eq!(bench.stores(), ["base-actuelle"]);

    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.service.clone().restore().await;
    assert_eq!(attempt(&bench, &server.uri()).await.unwrap_err(), "Une session est déjà ouverte.");
    assert!(!bench.stored().unwrap().other_server);
}

/// Un serveur qui a sa page de connexion, et pas de mot de passe.
async fn with_page() -> FauxServeur {
    let server = mock_server().await;
    server.mock_versions().with_simplified_sliding_sync().ok().mount().await;
    announces(&server, json!([{ "type": "m.login.sso" }, { "type": "m.login.token" }])).await;
    server
}

/// Le retour du navigateur, avec un jeton que le journal ne doit pas avoir.
const TOKEN: &str = "jeton-fictif-1856";

fn back(state: &str) -> Url {
    Url::parse(&format!("{URL_SCHEME}://sso?state={state}&loginToken={TOKEN}")).unwrap()
}

/// La page du serveur s'ouvre, son retour ouvre la session, rangée comme celle
/// d'un autre serveur.
#[tokio::test]
async fn connexion_par_le_navigateur() {
    let server = with_page().await;
    server.mock_login().ok().expect(1).named("connexion").mount().await;
    let bench = Bench::new();
    let mut login = tokio::spawn(bench.service.clone().login_browser(server.uri()));

    let page = bench.login_page(&mut login).await;
    assert!(page.as_str().starts_with(&server.uri()), "{page}");
    assert!(matches!(bench.service.session_state(), SessionState::LoggingIn { url: Some(_), .. }));
    bench.service.open_url(back(&sso_state(&page)));
    login.await.unwrap().unwrap();

    let sent = logins(&server).await;
    assert_eq!((&sent[0]["type"], &sent[0]["token"]), (&json!("m.login.token"), &json!(TOKEN)));
    let stored = bench.stored().expect("session rangée");
    assert!(stored.other_server);
    assert_eq!(stored.homeserver.trim_end_matches('/'), server.uri());
    assert_eq!(bench.stores(), [stored.store_id.as_str()]);
    bench.service.clone().logout().await.unwrap();
}

/// Annulée, ou refusée par le serveur au retour : l'écran de connexion revient
/// avec une phrase d'ici, et rien ne reste. Le serveur répète le jeton reçu : il
/// n'arrive ni à l'écran ni au journal.
#[tokio::test]
async fn connexion_par_le_navigateur_sans_suite() {
    for (cancelled, expected) in [(true, "Connexion annulée."), (false, "n'a pas accepté cette connexion")] {
        let server = with_page().await;
        let refused = json!({ "errcode": "M_FORBIDDEN", "error": format!("non : {TOKEN}") });
        answers(&server, ResponseTemplate::new(403).set_body_json(refused)).await;
        let journal = Journal::default();
        let listening = journal.listen();
        let bench = Bench::new();
        let mut login = tokio::spawn(bench.service.clone().login_browser(server.uri()));
        let state = sso_state(&bench.login_page(&mut login).await);
        if cancelled {
            bench.service.cancel_login();
        } else {
            bench.service.open_url(back(&state));
        }
        let error = login.await.unwrap().unwrap_err().to_string();
        drop(listening);
        assert!(error.contains(expected), "{error}");
        assert_eq!(logins(&server).await.len(), usize::from(!cancelled));
        assert!(
            matches!(bench.service.session_state(), SessionState::LoggedOut { error: Some(shown), .. } if shown == error)
        );
        let journal = journal.text();
        assert!(journal.contains("connexion à un autre serveur impossible"), "refus absent du journal");
        assert!(!journal.contains(TOKEN), "le jeton est au journal");
        assert!(bench.stored().is_none() && bench.stores().is_empty(), "il reste quelque chose ({expected})");
        // Un retour tardif ne mène à rien.
        bench.service.open_url(back(&state));
        assert!(bench.service.sso_wait.lock().unwrap().is_none());
    }
}

/// Un serveur qui ne convient pas le dit sans ouvrir de page, et sans quitter
/// l'écran de connexion.
#[tokio::test]
async fn navigateur_jamais_ouvert() {
    let old = mock_server().await;
    old.mock_versions().ok().mount().await;
    announces(&old, json!([{ "type": "m.login.sso" }])).await;
    let without = ordinary().await;
    for (address, expected) in [
        (without.uri(), "ne propose pas la connexion par le navigateur"),
        (old.uri(), "trop ancien"),
        ("http://matrix.exemple.invalid".to_owned(), "HTTPS"),
    ] {
        let bench = Bench::new();
        let error = bench.service.clone().login_browser(address).await.unwrap_err().to_string();
        assert!(error.contains(expected), "{expected} : {error}");
        assert_eq!(bench.pages_opened(), 0, "page ouverte ({expected})");
        assert!(bench.emitted("session").is_empty(), "l'écran de connexion a changé ({expected})");
        assert!(bench.stores().is_empty(), "la base neuve reste ({expected})");
    }
}
