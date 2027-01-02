//! La connexion à un serveur Matrix hors Tchap, par identifiant et mot de passe
//! (#1179) ou par la page du serveur, dans le navigateur (#1856). Seulement au
//! bureau, et si le poste le demande (`autre_serveur.rs`).
//!
//! Le mot de passe passe de la commande à la requête de connexion, et nulle
//! part ailleurs : ni état de session, ni journal, ni erreur, ni disque. Les
//! erreurs rendues sont donc des phrases d'ici ([`Refusal`]), jamais le texte
//! du serveur, qui pourrait répéter ce qu'il a reçu. Le SDK, lui, écrit ce
//! texte au journal : il se tait pendant l'envoi du mot de passe.
//!
//! L'adresse doit être en HTTPS, sauf celle de cet ordinateur. La règle vaut
//! pour l'adresse saisie, pour celle que donne le serveur (`.well-known`), et
//! pour chaque redirection (`http::other_client`).
//!
//! Ce serveur n'a rien de ce qui est propre à Tchap : ni serveur d'identité, ni
//! règles pour les externes, ni antivirus. Le moteur ne le leur demande pas
//! (`MatrixService::other_server`).

#![cfg_attr(sans_tauri, allow(dead_code))]

use std::{fmt, time::Duration};

use matrix_sdk::{
    HttpError,
    config::RequestConfig,
    reqwest,
    ruma::api::{
        client::session::get_login_types::v3::{LoginType, Request as LoginTypes},
        error::{Error as ApiError, ErrorKind},
    },
};
use tracing::instrument::WithSubscriber;
use url::{Host, Url};

use super::{
    Arc, Client, MatrixService, Notify, Ordering, PathBuf, Result, UrlOrQuery, anyhow, device_name, http, storage,
};

/// De l'adresse saisie à la réponse du serveur au mot de passe.
const PATIENCE: Duration = Duration::from_secs(60);
/// Lecture de l'adresse annoncée par le serveur.
const DISCOVERY: Duration = Duration::from_secs(10);

/// Pourquoi la connexion n'a pas eu lieu, dans les mots d'Alpaga.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    Address,
    Insecure,
    Unreachable,
    TooSlow,
    /// 403 sans erreur Matrix : l'hébergeur, avant le serveur.
    Host,
    NotMatrix,
    TooOld,
    NoPassword,
    /// Pas de page de connexion à ouvrir dans le navigateur.
    NoPage,
    Credentials,
    /// Le serveur n'a pas voulu du retour de sa propre page.
    Return,
    Deactivated,
    TooMany,
    /// Le code HTTP d'un autre refus.
    Other(u16),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Address => "Cette adresse n'est pas celle d'un serveur. Exemple\u{a0}: https://matrix.exemple.fr",
            Self::Insecure => {
                "Ce serveur n'est pas en HTTPS\u{a0}: votre connexion passerait en clair. Alpaga ne s'y connecte pas."
            }
            Self::Unreachable => "Serveur injoignable. Vérifiez son adresse et votre connexion.",
            Self::TooSlow => "Le serveur met trop de temps à répondre. Réessayez plus tard.",
            Self::Host => {
                "L'hébergeur de ce serveur refuse Alpaga (erreur 403). C'est à la personne qui gère le serveur de l'autoriser."
            }
            Self::NotMatrix => "Aucun serveur Matrix ne répond à cette adresse.",
            Self::TooOld => {
                "Ce serveur Matrix est trop ancien pour Alpaga\u{a0}: il n'a pas la synchronisation simplifiée."
            }
            Self::NoPassword => "Ce serveur ne propose pas la connexion par mot de passe.",
            Self::NoPage => "Ce serveur ne propose pas la connexion par le navigateur.",
            Self::Return => "Le serveur n'a pas accepté cette connexion. Recommencez.",
            Self::Credentials => "Identifiant ou mot de passe refusé par le serveur.",
            Self::Deactivated => "Ce compte est désactivé sur le serveur.",
            Self::TooMany => "Trop d'essais. Attendez quelques minutes avant de réessayer.",
            Self::Other(status) => return write!(f, "Le serveur a refusé la connexion (erreur {status})."),
        })
    }
}

impl std::error::Error for Refusal {}

/// Une adresse où un mot de passe peut partir : HTTPS, ou cet ordinateur.
pub(super) fn secure(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => match url.host() {
            Some(Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        },
        _ => false,
    }
}

/// Une adresse de serveur utilisable, ou pourquoi elle ne l'est pas. Un
/// identifiant écrit dans l'adresse est refusé : elle est gardée et affichée.
fn usable(url: Url) -> Result<Url, Refusal> {
    if !matches!(url.scheme(), "https" | "http")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Refusal::Address);
    }
    if secure(&url) { Ok(url) } else { Err(Refusal::Insecure) }
}

/// L'adresse saisie. Sans schéma, c'est du HTTPS.
fn address(typed: &str) -> Result<Url, Refusal> {
    let typed = typed.trim();
    let full = if typed.contains("://") { typed.to_owned() } else { format!("https://{typed}") };
    usable(Url::parse(&full).map_err(|_| Refusal::Address)?)
}

/// L'adresse du serveur Matrix d'un domaine, s'il l'annonce ; sinon, celle qui
/// a été saisie : la suite dira si un serveur Matrix y répond.
async fn discover(http: &reqwest::Client, typed: Url) -> Result<Url, Refusal> {
    let announced = async {
        let response = http.get(typed.join("/.well-known/matrix/client").ok()?).timeout(DISCOVERY).send().await.ok()?;
        let text = response.error_for_status().ok()?.text().await.ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        Some(value.get("m.homeserver")?.get("base_url")?.as_str()?.to_owned())
    };
    match announced.await {
        Some(url) => usable(Url::parse(&url).map_err(|_| Refusal::Address)?),
        None => Ok(typed),
    }
}

/// Ce que dit une réponse d'erreur du serveur, ou de ce qui est devant lui.
fn refusal(error: &HttpError) -> Refusal {
    match error {
        HttpError::Reqwest(_) => Refusal::Unreachable,
        error => error.as_client_api_error().map_or(Refusal::NotMatrix, api_refusal),
    }
}

fn api_refusal(error: &ApiError) -> Refusal {
    match (error.error_kind(), error.status_code.as_u16()) {
        (Some(ErrorKind::Forbidden), _) => Refusal::Credentials,
        (Some(ErrorKind::UserDeactivated), _) => Refusal::Deactivated,
        (Some(ErrorKind::LimitExceeded(_)), _) | (None, 429) => Refusal::TooMany,
        (Some(_), status) => Refusal::Other(status),
        (None, 403) => Refusal::Host,
        (None, 500..) => Refusal::Unreachable,
        (None, _) => Refusal::NotMatrix,
    }
}

/// Rien au journal, pour ce qui tourne avec cet abonné, et seulement pendant ce
/// temps (#1227). `Dispatch::none()` ne suffit pas : il n'est pas inscrit auprès
/// de `tracing`, qui garde alors muette, jusqu'à la relance de l'app, chaque
/// ligne rencontrée ici pour la première fois. Un abonné inscrit, même sourd,
/// lui fait reposer la question à chaque fois.
fn silence() -> tracing::Dispatch {
    tracing::Dispatch::new(tracing::subscriber::NoSubscriber::new())
}

/// Ce qu'un serveur doit avoir avant qu'on s'y connecte : la façon de se
/// connecter choisie (sinon, `missing`), et la synchronisation d'Alpaga.
async fn suits(client: &Client, wanted: fn(&LoginType) -> bool, missing: Refusal) -> Result<(), Refusal> {
    let types = client.send(LoginTypes::new()).with_request_config(RequestConfig::short_retry()).await;
    // Un refus d'ici n'a encore vu ni mot de passe, ni retour du navigateur.
    let types = types.map_err(|e| match refusal(&e) {
        Refusal::Credentials => Refusal::Other(403),
        other => other,
    })?;
    if !types.flows.iter().any(wanted) {
        return Err(missing);
    }
    if client.available_sliding_sync_versions().await.is_empty() {
        return Err(Refusal::TooOld);
    }
    Ok(())
}

async fn password_login(client: &Client, user: &str, password: &str) -> Result<(), Refusal> {
    suits(client, |flow| matches!(flow, LoginType::Password(_)), Refusal::NoPassword).await?;
    let login = client.matrix_auth().login_username(user, password).initial_device_display_name(&device_name());
    // Sans journal : le SDK y met chaque réponse d'erreur, telle que le serveur
    // l'a écrite. Le refus y sera, dans nos mots (`login_password`).
    match login.send().with_subscriber(silence()).await {
        Ok(_) => Ok(()),
        Err(matrix_sdk::Error::Http(error)) => Err(refusal(&error)),
        Err(_) => Err(Refusal::NotMatrix),
    }
}

/// Échange le retour de la page de connexion contre une session. Sans journal,
/// comme pour le mot de passe : le serveur pourrait répéter le jeton reçu.
async fn browser_login(client: &Client, callback: Url) -> Result<(), Refusal> {
    let login = client.matrix_auth().login_with_sso_callback(UrlOrQuery::Url(callback));
    let login = login.map_err(|_| Refusal::Return)?.initial_device_display_name(&device_name());
    match login.send().with_subscriber(silence()).await {
        Ok(_) => Ok(()),
        Err(matrix_sdk::Error::Http(error)) => Err(match refusal(&error) {
            Refusal::Credentials => Refusal::Return,
            other => other,
        }),
        Err(_) => Err(Refusal::NotMatrix),
    }
}

impl MatrixService {
    /// Refuse de se connecter ailleurs quand une session serait perdue.
    async fn free_for_another(&self) -> Result<()> {
        if self.active.lock().await.is_some() {
            return Err(anyhow!("Une session est déjà ouverte."));
        }
        // La session rangée que le trousseau n'a pas rendue : en ranger une
        // autre l'effacerait.
        if self.session_kept.load(Ordering::Relaxed) {
            return Err(anyhow!(
                "Une session est encore rangée sur cet ordinateur, mais le trousseau ne l'a pas rendue. Se connecter ailleurs l'effacerait. Relancez Alpaga pour la retrouver."
            ));
        }
        Ok(())
    }

    /// Une connexion qui n'aboutit pas : la raison au journal, sa base effacée.
    /// La raison est une phrase d'ici, ou l'échec de la base locale : jamais le
    /// texte du serveur.
    async fn abandon(dir: PathBuf, reason: &anyhow::Error) {
        tracing::warn!("connexion à un autre serveur impossible : {reason:#}");
        if let Err(error) = Self::erase_store(dir).await {
            tracing::warn!("base de la connexion abandonnée pas effacée : {error}");
        }
    }

    /// Connexion à un serveur hors Tchap par sa page, dans le navigateur
    /// (#1856). Tant que la page n'est pas prête, l'écran de connexion reste
    /// affiché et montre l'erreur rendue. Ensuite, c'est l'écran d'attente, et
    /// l'erreur passe par l'état de la session, comme pour Tchap.
    pub async fn login_browser(self: Arc<Self>, typed: String) -> Result<()> {
        self.free_for_another().await?;
        let http = http::other_client()?;
        let store_id = storage::random_hex(8)?;
        let passphrase = storage::random_hex(32)?;
        let dir = self.stores_root()?.join(&store_id);
        let ready = async {
            let homeserver = discover(&http, address(&typed)?).await?;
            let client = Self::build_client_with(http, homeserver.as_str(), &dir, &passphrase).await?;
            suits(&client, |flow| matches!(flow, LoginType::Sso(_)), Refusal::NoPage).await?;
            anyhow::Ok((client, String::from(homeserver)))
        };
        let ready = tokio::time::timeout(PATIENCE, ready).await.unwrap_or_else(|_| Err(Refusal::TooSlow.into()));
        let (client, homeserver) = match ready {
            Ok(ready) => ready,
            Err(e) => {
                Self::abandon(dir, &e).await;
                return Err(e);
            }
        };
        let cancel = Arc::new(Notify::new());
        *self.login_cancel.lock().unwrap() = Some(cancel.clone());
        let opened = async {
            let callback = self.sso_page(&client, &homeserver, &cancel).await?;
            let login = tokio::time::timeout(PATIENCE, browser_login(&client, callback)).await;
            anyhow::Ok(login.unwrap_or(Err(Refusal::TooSlow))?)
        };
        let opened = opened.await;
        *self.login_cancel.lock().unwrap() = None;
        *self.sso_wait.lock().unwrap() = None;
        let result = match opened {
            Ok(()) => self.clone().keep_and_start(client, homeserver, store_id, passphrase, true).await,
            Err(e) => {
                drop(client);
                Self::abandon(dir, &e).await;
                Err(e)
            }
        };
        if let Err(e) = &result {
            self.logged_out(Some(format!("{e:#}")));
        }
        result
    }

    /// Connexion par identifiant et mot de passe à un serveur hors Tchap.
    /// L'écran de connexion reste affiché pendant ce temps, et montre l'erreur
    /// rendue : l'état de la session ne change qu'une fois la session ouverte.
    pub async fn login_password(self: Arc<Self>, typed: String, user: String, password: String) -> Result<()> {
        self.free_for_another().await?;
        let user = user.trim();
        if user.is_empty() || password.is_empty() {
            return Err(anyhow!("Saisissez votre identifiant et votre mot de passe."));
        }
        let http = http::other_client()?;
        let store_id = storage::random_hex(8)?;
        let passphrase = storage::random_hex(32)?;
        let dir = self.stores_root()?.join(&store_id);
        let opened = async {
            let homeserver = discover(&http, address(&typed)?).await?;
            let client = Self::build_client_with(http, homeserver.as_str(), &dir, &passphrase).await?;
            password_login(&client, user, &password).await?;
            anyhow::Ok((client, homeserver))
        };
        let opened = tokio::time::timeout(PATIENCE, opened).await.unwrap_or_else(|_| Err(Refusal::TooSlow.into()));
        drop(password);
        let (client, homeserver) = match opened {
            Ok(opened) => opened,
            Err(e) => {
                Self::abandon(dir, &e).await;
                return Err(e);
            }
        };
        self.keep_and_start(client, homeserver.into(), store_id, passphrase, true).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une ligne rencontrée pour la première fois pendant le silence n'y est pas
    /// écrite, et l'est ensuite (#1227).
    #[tokio::test]
    async fn silence_le_temps_de_l_envoi() {
        let journal = crate::matrix::other_server_tests::Journal::default();
        let listening = journal.listen_alone();
        let line = |when: &str| tracing::warn!("ligne du SDK, {when}");
        async { line("pendant") }.with_subscriber(silence()).await;
        line("après");
        drop(listening);
        let journal = journal.text();
        assert!(!journal.contains("pendant"), "{journal}");
        assert!(journal.contains("après"), "la ligne reste muette après le silence");
    }

    #[test]
    fn adresses_saisies() {
        for (typed, expected) in [
            ("matrix.exemple.test", "https://matrix.exemple.test/"),
            ("  https://matrix.exemple.test:8448 ", "https://matrix.exemple.test:8448/"),
            ("http://localhost:8008", "http://localhost:8008/"),
            ("http://127.0.0.1:8008", "http://127.0.0.1:8008/"),
            ("http://[::1]:8008", "http://[::1]:8008/"),
        ] {
            assert_eq!(address(typed).map(String::from), Ok(expected.to_owned()), "{typed}");
        }
        for typed in ["http://matrix.exemple.test", "http://192.168.1.10:8008", "http://localhost.exemple.test"] {
            assert_eq!(address(typed), Err(Refusal::Insecure), "{typed}");
        }
        for typed in ["", "ftp://exemple.test", "https://moi:secret@exemple.test", "https://exemple.test/?a=b"] {
            assert_eq!(address(typed), Err(Refusal::Address), "{typed}");
        }
    }
}
