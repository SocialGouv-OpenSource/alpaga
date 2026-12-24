//! La source d'une intégration : les données d'un service, lues par le moteur.
//!
//! Le travail est partagé en deux, et la coque ne connaît aucun service :
//!
//! - **l'intégration** nomme le secret, donne l'adresse à demander d'après la
//!   configuration du poste, lit la réponse, et dit ce que la page montre
//!   ([`Query`], [`Source`]) ;
//! - **la coque** garde le secret, fait la demande, borne la réponse, et garde
//!   les dernières données lues.
//!
//! Ce qui tient dans tous les cas :
//!
//! - la page ne reçoit que ce que l'intégration en montre : ni adresse, ni
//!   secret, ni réponse du serveur. Elle ne peut dire qu'un mot, « relis »
//!   ([`super::declaration::REFRESH_GENRE`]) ;
//! - l'intégration ne voit pas le secret. Une adresse qui n'est pas au serveur de
//!   sa configuration est refusée avant tout envoi ;
//! - le secret est gardé au trousseau avec le serveur pour lequel il a été saisi,
//!   et n'est envoyé qu'à lui. Effacé, il emporte les données gardées. Se déconnecter
//!   du chat efface les deux ; une session perdue les laisse ;
//! - rien ne part sans page ouverte. La fermer abandonne la lecture en cours ;
//! - une lecture à la fois, un `GET`, en https, sans suivre de renvoi, et un délai
//!   entre deux.
//!
//! **Pas encore dans tous les cas** : l'effacement peut être manqué à la déconnexion, et la clé
//! servir au compte suivant après une session perdue (#1248). Voir aussi #1249.
//!
//! La demande sort par le même chemin que celles du chat : le proxy réglé dans le
//! système, et ses certificats.
//!
//! **Une limite, sous Windows** : un proxy réglé par protocole (« https=hôte:port »)
//! fait échouer la lecture, et un script de configuration automatique est ignoré. La
//! cause est dans la bibliothèque réseau, que le chat utilise aussi. Un proxy unique
//! (« hôte:port ») marche.

// Aucune intégration ne déclare encore de source : ce chemin ne sert qu'aux essais.
#![allow(dead_code)]

#[cfg(test)]
pub(crate) mod essais;

use std::{
    collections::BTreeMap,
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    sync::{Mutex, Once},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use matrix_sdk::reqwest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Listener, Manager};
use url::Url;

use super::{
    declaration::{Integration, Source},
    registre::{self, Registered},
    reglage::{self, Settings},
};
use crate::{identite::IDENTIFIER, matrix::MatrixService};

/// Temps laissé à une demande, réponse comprise.
const DELAY: Duration = Duration::from_secs(10);
/// Temps entre deux demandes. Relire plus tôt redonne ce qui vient d'être lu.
const GAP: Duration = Duration::from_secs(5);
/// Taille la plus grande d'une réponse, une fois décompressée.
const MAX_ANSWER: usize = 4 * 1024 * 1024;
/// Le fichier des données gardées : la réponse triée, avec sa date et son adresse.
const MAX_KEPT: u64 = 8 * 1024 * 1024;

/// L'événement qui donne à la page ce qui vient d'être lu, ou pourquoi rien ne l'a été.
const EVENT: &str = "alpaga-source";

// ------------------------------------------------- ce que donne l'intégration

/// Une demande, telle que la configuration du poste la décrit. Lecture seule :
/// la coque ne sait faire qu'un `GET`.
pub trait Query: Send + Sync {
    /// Le serveur de la configuration. Le secret est à lui.
    fn server(&self) -> &str;
    /// L'adresse à demander, sur ce serveur.
    fn address(&self) -> String;
    /// Lit la réponse : vérifiée et bornée, il n'en reste que ce qui sert.
    fn read(&self, body: &[u8]) -> Result<Rows, Refusal>;
    /// Ce que veut dire ce refus du serveur, si l'intégration le sait mieux que la coque.
    fn refused(&self, _status: u16, _body: &[u8]) -> Option<Refusal> {
        None
    }
}

/// Ce que la configuration du poste décrit : une demande, ou rien.
pub type Configured = Result<Option<Box<dyn Query>>, String>;

/// Ce que l'intégration a lu, sous la forme qu'elle veut retrouver.
pub struct Rows {
    /// Pour le journal.
    pub count: usize,
    pub data: Value,
}

/// Un échec propre à l'intégration.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    /// Pour le journal : un mot du code, sans rien de ce qui a été lu.
    pub word: &'static str,
    /// Pour la personne : la raison, et ce qu'elle peut faire. Jamais le texte du serveur.
    pub said: String,
}

/// Où en est la source, pour dire ce que la page montre. Par défaut : pas de
/// source sur ce poste.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// Le poste a une configuration.
    pub configured: bool,
    pub kept: Option<Kept>,
    /// Pourquoi la dernière lecture n'a rien donné.
    pub failed: Option<String>,
}

/// Des données lues, telles que le poste les garde.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// D'où elles viennent : une autre configuration ne les montre pas.
    adresse: String,
    /// Quand, en millisecondes depuis 1970.
    pub quand: u64,
    pub donnees: Value,
}

// ---------------------------------------------------------------- les échecs

/// Pourquoi rien n'a été lu. Dit à la personne ; au journal, son seul nom.
#[derive(Clone, Debug, PartialEq)]
enum Failure {
    /// Plus de configuration, ou page fermée entre-temps : rien à dire à personne.
    Nothing,
    Config(String),
    NoKey,
    OtherServer,
    NoVault,
    Insecure,
    Address,
    KeyRefused,
    Unreachable,
    TooSlow,
    Cut,
    Redirected,
    TooBig,
    Server(u16),
    Own(Refusal),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Nothing => "rien n’a été demandé",
            Self::Config(why) => return write!(f, "la configuration de ce poste est refusée ({why})"),
            Self::NoKey => "aucune clé n’est enregistrée. Ajoutez-la dans les réglages d’Alpaga",
            Self::OtherServer => {
                "la clé enregistrée est celle d’un autre serveur, elle n’a pas été envoyée. Saisissez-la de nouveau dans les réglages d’Alpaga"
            }
            Self::NoVault => "le trousseau de ce poste n’a pas répondu. Déverrouillez-le, puis réessayez",
            Self::Insecure => {
                "l’adresse du serveur n’est pas valide, rien n’a été envoyé. Dans la configuration de ce poste, écrivez-la en https, sans compte ni paramètre"
            }
            Self::Address => "l’adresse à lire n’est pas celle du serveur configuré, rien n’a été envoyé",
            Self::KeyRefused => "la clé est refusée. Remplacez-la dans les réglages d’Alpaga",
            Self::Unreachable => "le serveur est injoignable. Vérifiez votre connexion, puis réessayez",
            Self::TooSlow => "le serveur n’a pas répondu à temps. Réessayez dans un moment",
            Self::Cut => "la réponse s’est arrêtée avant la fin. Réessayez",
            Self::Redirected => {
                "le serveur renvoie vers une autre adresse, qui n’a pas été suivie. Vérifiez l’adresse dans la configuration de ce poste"
            }
            Self::TooBig => "la réponse est trop grande, elle n’a pas été lue",
            Self::Server(status) => {
                return write!(f, "le serveur a répondu par une erreur ({status}). Réessayez dans un moment");
            }
            Self::Own(refusal) => &refusal.said,
        })
    }
}

impl Failure {
    /// Pour le journal : le nom, sans le détail.
    fn word(&self) -> String {
        match self {
            Self::Own(refusal) => refusal.word.to_owned(),
            other => format!("{other:?}").split('(').next().unwrap_or_default().to_owned(),
        }
    }
}

/// La ligne du journal : une durée, un nombre de lignes ou le nom d'un échec.
fn told(key: &str, result: &Result<(Kept, usize), Failure>, took: Duration) -> String {
    let took = took.as_millis();
    match result {
        Ok((_, count)) => format!("source de «\u{a0}{key}\u{a0}»\u{a0}: {count} lignes lues en {took} ms"),
        Err(why) => format!("source de «\u{a0}{key}\u{a0}»\u{a0}: rien de lu en {took} ms ({})", why.word()),
    }
}

// --------------------------------------------------------------- les adresses

/// Une adresse de serveur : https, sans compte, ni blanc que `Url` retirerait.
/// Les essais seuls joignent ce poste en http.
fn secure(address: &str) -> Option<Url> {
    if address.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let url = Url::parse(address).ok()?;
    let local = cfg!(test) && url.scheme() == "http" && url.host_str() == Some("127.0.0.1");
    let bare = url.username().is_empty() && url.password().is_none() && url.fragment().is_none();
    ((url.scheme() == "https" || local) && bare && url.host_str().is_some()).then_some(url)
}

/// Le serveur d'une configuration : son origine, à quoi le secret est lié, et son
/// nom, à montrer dans les réglages.
fn server(query: &dyn Query) -> Result<(String, String), Failure> {
    let url = secure(query.server()).filter(|url| url.query().is_none()).ok_or(Failure::Insecure)?;
    let name = url.host_str().unwrap_or_default();
    let name = url.port().map_or_else(|| name.to_owned(), |port| format!("{name}:{port}"));
    Ok((url.origin().ascii_serialization(), name))
}

/// L'adresse à demander, si elle est bien à ce serveur.
fn address(query: &dyn Query) -> Result<(String, Url), Failure> {
    let (origin, _) = server(query)?;
    let url = secure(&query.address()).ok_or(Failure::Address)?;
    if url.origin().ascii_serialization() == origin { Ok((origin, url)) } else { Err(Failure::Address) }
}

// ------------------------------------------------------------------ le secret

/// Un secret, tel que les réglages le montrent : à quoi il sert, et s'il est là.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Secret {
    pub libelle: &'static str,
    /// Le serveur qui le recevra, et lui seul.
    pub pour: String,
    pub etat: SecretState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum SecretState {
    #[serde(rename = "absent")]
    Absent,
    #[serde(rename = "garde")]
    Kept,
    /// Gardé pour un autre serveur : il ne sera pas envoyé à celui-ci.
    #[serde(rename = "autre")]
    Other,
    #[serde(rename = "illisible")]
    Unreadable,
}

/// Là où les secrets sont gardés, un par intégration. Les essais ont le leur, en mémoire.
trait Vault: Send + Sync {
    /// `None` s'il n'y a rien.
    fn read(&self, key: &str) -> Result<Option<String>, ()>;
    fn write(&self, key: &str, content: &str) -> Result<(), ()>;
    fn erase(&self, key: &str) -> Result<(), ()>;
}

/// Le trousseau du système, sous un nom à part de celui de la session.
struct Keychain;

/// Le nom de ses entrées. Une version d'essai a les siennes (`identite.rs`).
fn vault_name(identifier: &str) -> String {
    format!("{identifier}.source")
}

impl Keychain {
    fn entry(key: &str) -> Result<keyring::Entry, ()> {
        // Un essai qui arriverait ici écrirait dans le vrai trousseau.
        if cfg!(test) { Err(()) } else { keyring::Entry::new(&vault_name(IDENTIFIER), key).map_err(drop) }
    }
}

impl Vault for Keychain {
    fn read(&self, key: &str) -> Result<Option<String>, ()> {
        match Self::entry(key)?.get_password() {
            Ok(content) => Ok(Some(content)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(()),
        }
    }
    fn write(&self, key: &str, content: &str) -> Result<(), ()> {
        let entry = Self::entry(key)?;
        // Mac : un élément existant garderait l'autorisation de l'app qui l'a créé (`storage.rs`).
        #[cfg(target_os = "macos")]
        self.erase(key)?;
        entry.set_password(content).map_err(drop)
    }
    /// Sur Mac, `keyring` lirait la clé avant de l'effacer, ce qui peut ouvrir une fenêtre du
    /// trousseau, et ne dirait pas l'échec du système.
    #[cfg(target_os = "macos")]
    fn erase(&self, key: &str) -> Result<(), ()> {
        // D'abord l'entrée : un essai s'arrête là.
        Self::entry(key)?;
        crate::storage::delete_from_keychain(&vault_name(IDENTIFIER), key).map_err(drop)
    }
    #[cfg(not(target_os = "macos"))]
    fn erase(&self, key: &str) -> Result<(), ()> {
        match Self::entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(()),
        }
    }
}

/// Ce que le trousseau garde : le secret et son serveur, ensemble. Pas de `Debug`.
#[derive(Serialize, Deserialize)]
struct Stored {
    origine: String,
    cle: String,
}

/// Le secret de ce serveur, et d'aucun autre.
fn secret_for(vault: &dyn Vault, key: &str, origin: &str) -> Result<String, Failure> {
    let content = vault.read(key).map_err(|()| Failure::NoVault)?.ok_or(Failure::NoKey)?;
    let stored: Stored = serde_json::from_str(&content).map_err(|_| Failure::NoKey)?;
    if stored.origine == origin { Ok(stored.cle) } else { Err(Failure::OtherServer) }
}

// ---------------------------------------------------------------- la demande

/// Un seul `GET`, borné en temps et en taille. Rend l'état de la réponse et son corps.
async fn ask(url: Url, key: &str, delay: Duration) -> Result<(u16, Vec<u8>), Failure> {
    // L'erreur de reqwest porte l'adresse : elle n'est ni rendue ni écrite.
    let failed = |error: reqwest::Error| match error {
        error if error.is_timeout() => Failure::TooSlow,
        error if error.is_body() || error.is_decode() => Failure::Cut,
        _ => Failure::Unreachable,
    };
    let client = reqwest::Client::builder()
        .user_agent("Alpaga")
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .https_only(!cfg!(test))
        .timeout(delay)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(failed)?;
    let mut answer = client.get(url).bearer_auth(key).send().await.map_err(failed)?;
    let mut body = Vec::new();
    while let Some(piece) = answer.chunk().await.map_err(failed)? {
        if body.len() + piece.len() > MAX_ANSWER {
            return Err(Failure::TooBig);
        }
        body.extend_from_slice(&piece);
    }
    Ok((answer.status().as_u16(), body))
}

// ------------------------------------------------------- une lecture à la fois

/// Où en est chaque intégration.
#[derive(Default)]
struct Reads(Mutex<BTreeMap<&'static str, Progress>>);

static READS: Reads = Reads(Mutex::new(BTreeMap::new()));

#[derive(Default)]
struct Progress {
    /// La lecture en cours, et son numéro. Un numéro qui n'est plus là n'écrit rien.
    running: Option<(u64, tauri::async_runtime::JoinHandle<()>)>,
    last: u64,
    /// Quand la dernière demande est partie, et ce qu'elle a donné.
    asked: Option<Instant>,
    given: Option<Result<(), String>>,
}

impl Progress {
    fn is(&self, id: u64) -> bool {
        self.running.as_ref().is_some_and(|(running, _)| *running == id)
    }

    fn stop(&mut self) {
        if let Some((_, task)) = self.running.take() {
            task.abort();
        }
    }
}

/// De quoi lire la source d'une intégration. Les essais ont leur trousseau, leurs
/// dossiers et leurs délais.
#[derive(Clone)]
struct Reader {
    key: &'static str,
    source: Source,
    /// Les dossiers de l'app : sa configuration, et ce qu'elle garde sur ce poste.
    config: PathBuf,
    data: PathBuf,
    vault: &'static dyn Vault,
    reads: &'static Reads,
    delay: Duration,
    gap: Duration,
}

impl Reader {
    fn query(&self) -> Result<Option<Box<dyn Query>>, Failure> {
        (self.source.query)(&self.config).map_err(Failure::Config)
    }

    // ------------------------------------------------- les données gardées

    fn file(&self) -> PathBuf {
        self.data.join(format!("source-{}.json", self.key))
    }

    /// Les dernières données lues à cette adresse. Un fichier abîmé ou d'ailleurs
    /// ne compte pas.
    fn kept(&self, query: &dyn Query) -> Option<Kept> {
        let (_, url) = address(query).ok()?;
        let mut bytes = Vec::new();
        std::fs::File::open(self.file()).ok()?.take(MAX_KEPT).read_to_end(&mut bytes).ok()?;
        serde_json::from_slice(&bytes).ok().filter(|kept: &Kept| kept.adresse == url.as_str())
    }

    /// Par un fichier voisin : une coupure n'abîme pas les données d'avant. Sur
    /// Mac, seule la personne du poste le lit ; sous Windows, son dossier est à elle.
    fn save(&self, kept: &Kept) -> std::io::Result<()> {
        let next = self.file().with_extension("nouveau");
        std::fs::create_dir_all(&self.data)?;
        remove(&next)?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&next)?.write_all(&serde_json::to_vec(kept)?)?;
        std::fs::rename(next, self.file())
    }

    /// Ce que la page montre, sans rien demander au réseau.
    fn state(&self, failed: Option<String>) -> State {
        match self.query() {
            Ok(None) => State::default(),
            Ok(Some(query)) => State { configured: true, kept: self.kept(query.as_ref()), failed },
            Err(why) => State { configured: true, kept: None, failed: Some(why.to_string()) },
        }
    }

    fn shown(&self, state: &State) -> Value {
        (self.source.shown)(&self.config, state)
    }

    // -------------------------------------------------------- la lecture

    /// Relit la source, et donne à la page ce qu'elle doit montrer. `open` : sa page
    /// est-elle ouverte ? Une lecture en cours suffit ; trop tôt après la
    /// précédente, la page reçoit ce que celle-ci a donné.
    fn refresh(&self, open: impl Fn() -> bool, deliver: impl FnOnce(Value) + Send + 'static) {
        let mut reads = self.reads.0.lock().unwrap();
        // Sous ce verrou : une fermeture passe avant, ou arrête la lecture après.
        if !open() {
            return;
        }
        let progress = reads.entry(self.key).or_default();
        if progress.running.is_some() {
            return;
        }
        let wait = progress.asked.map(|asked| self.gap.saturating_sub(asked.elapsed())).filter(|wait| !wait.is_zero());
        if let (Some(_), Some(given)) = (wait, &progress.given) {
            let failed = given.clone().err();
            drop(reads);
            return deliver(self.shown(&self.state(failed)));
        }
        progress.last += 1;
        let (id, reader) = (progress.last, self.clone());
        let task = tauri::async_runtime::spawn(async move {
            // La précédente a été abandonnée sans rien donner : on attend son délai.
            if let Some(wait) = wait {
                tokio::time::sleep(wait).await;
            }
            let started = Instant::now();
            let result = reader.read(id).await;
            if let Some(state) = reader.settle(id, result, started.elapsed()) {
                deliver(reader.shown(&state));
            }
        });
        progress.running = Some((id, task));
    }

    async fn read(&self, id: u64) -> Result<(Kept, usize), Failure> {
        let query = self.query()?.ok_or(Failure::Nothing)?;
        let (origin, url) = address(query.as_ref())?;
        // Le trousseau peut attendre une réponse de la personne : pas sur ce fil.
        let (vault, key) = (self.vault, self.key);
        let secret = tauri::async_runtime::spawn_blocking(move || secret_for(vault, key, &origin));
        let secret = secret.await.map_err(|_| Failure::NoVault)??;
        self.leaving(id)?;
        let (status, body) = ask(url.clone(), &secret, self.delay).await?;
        drop(secret);
        let rows = match status {
            200 => query.read(&body).map_err(Failure::Own)?,
            300..=399 => return Err(Failure::Redirected),
            401 => return Err(Failure::KeyRefused),
            other => {
                let common = if other == 403 { Failure::KeyRefused } else { Failure::Server(other) };
                return Err(query.refused(other, &body).map_or(common, Failure::Own));
            }
        };
        let quand = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64);
        Ok((Kept { adresse: url.into(), quand, donnees: rows.data }, rows.count))
    }

    /// La demande part, sauf si sa page s'est fermée pendant que le trousseau répondait.
    fn leaving(&self, id: u64) -> Result<(), Failure> {
        let mut reads = self.reads.0.lock().unwrap();
        let progress = reads.get_mut(self.key).filter(|progress| progress.is(id)).ok_or(Failure::Nothing)?;
        progress.asked = Some(Instant::now());
        progress.given = None;
        Ok(())
    }

    /// Garde ce qui a été lu, ou retient l'échec. Rien si la lecture a été
    /// abandonnée entre-temps : ses données ne reviennent pas après un effacement.
    fn settle(&self, id: u64, result: Result<(Kept, usize), Failure>, took: Duration) -> Option<State> {
        let mut reads = self.reads.0.lock().unwrap();
        let progress = reads.get_mut(self.key).filter(|progress| progress.is(id))?;
        progress.running = None;
        match &result {
            Ok(_) => tracing::info!("coque : {}", told(self.key, &result, took)),
            Err(Failure::Nothing) => {}
            Err(_) => tracing::warn!("coque : {}", told(self.key, &result, took)),
        }
        match result {
            Ok((kept, _)) => {
                // Non gardées, elles seront redemandées au lieu d'être redonnées.
                let saved = self.save(&kept);
                if saved.is_err() {
                    tracing::warn!("coque : source de «\u{a0}{}\u{a0}»\u{a0}: données lues, non gardées", self.key);
                }
                progress.given = saved.is_ok().then_some(Ok(()));
                Some(State { configured: true, kept: Some(kept), failed: None })
            }
            Err(why) => {
                let why = (why != Failure::Nothing).then(|| why.to_string());
                progress.given = why.clone().map(Err);
                Some(self.state(why))
            }
        }
    }

    // --------------------------------------------------------- le secret

    /// Ce que les réglages en montrent, si ce poste a une configuration. Bloquant : le trousseau.
    fn secret(&self) -> Option<Secret> {
        let (origin, pour) = server(self.query().ok()??.as_ref()).ok()?;
        let etat = match secret_for(self.vault, self.key, &origin) {
            Ok(_) => SecretState::Kept,
            Err(Failure::OtherServer) => SecretState::Other,
            Err(Failure::NoVault) => SecretState::Unreadable,
            Err(_) => SecretState::Absent,
        };
        Some(Secret { libelle: self.source.secret, pour, etat })
    }

    /// Garde le secret saisi, pour le serveur de la configuration. `shown` : celui que la
    /// personne avait sous les yeux ; si ce n'est plus le même, rien n'est gardé. Vide, il
    /// est effacé, et les données gardées avec lui. Bloquant.
    fn keep(&self, typed: &str, shown: Option<&str>) -> Result<(), String> {
        let unanswered = |()| "Le trousseau de ce poste n’a pas répondu.".to_owned();
        let typed = typed.trim();
        if typed.is_empty() {
            return self.erase();
        }
        if typed.len() > 256 || !typed.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err("Cette clé n’a pas la forme attendue\u{a0}: des lettres et des chiffres, sans espace.".into());
        }
        let query = self.query().ok().flatten().ok_or("Ce poste n’attend pas de clé.")?;
        let (origine, pour) = server(query.as_ref()).map_err(|why| why.to_string())?;
        if shown != Some(pour.as_str()) {
            return Err(format!(
                "Le serveur a changé dans la configuration de ce poste\u{a0}: c’est maintenant {pour}. La clé n’a pas été gardée. Vérifiez ce serveur, puis enregistrez-la de nouveau."
            ));
        }
        let stored = Stored { origine, cle: typed.to_owned() };
        let content = serde_json::to_string(&stored).map_err(|_| unanswered(()))?;
        self.vault.write(self.key, &content).map_err(unanswered)?;
        self.forget(false).map_err(|_| unanswered(()))
    }

    /// Efface le secret et les données gardées, même sans configuration sur ce poste.
    /// La lecture en cours n'écrira rien ensuite. Bloquant.
    fn erase(&self) -> Result<(), String> {
        // D'abord la clé : plus rien ne peut être lu, donc gardé, après l'effacement.
        let erased = self.vault.erase(self.key);
        let forgotten = self.forget(true);
        match (erased, forgotten) {
            (Ok(()), Ok(())) => Ok(()),
            (Ok(()), Err(_)) => Err("La clé est effacée, mais pas les dernières données lues.".into()),
            (Err(()), Ok(())) => {
                Err("Les données lues sont effacées, mais pas la clé\u{a0}: le trousseau de ce poste n’a pas répondu."
                    .into())
            }
            (Err(()), Err(_)) => Err("Ni la clé ni les dernières données lues n’ont pu être effacées.".into()),
        }
    }

    /// Oublie la lecture en cours et la précédente : la suivante part tout de suite.
    fn forget(&self, data: bool) -> std::io::Result<()> {
        let mut reads = self.reads.0.lock().unwrap();
        if let Some(progress) = reads.get_mut(self.key) {
            progress.stop();
            (progress.asked, progress.given) = (None, None);
        }
        if data {
            remove(&self.file().with_extension("nouveau"))?;
            remove(&self.file())?;
        }
        Ok(())
    }
}

impl Reads {
    fn abandon(&self, key: &str) {
        if let Some(progress) = self.0.lock().unwrap().get_mut(key) {
            progress.stop();
        }
    }
}

/// Efface un fichier, s'il est là.
fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

// ------------------------------------------------------- la session du chat

/// La session du chat, vue par ses événements. Se déconnecter efface les secrets et les
/// données gardées ; perdre sa session, non : la personne va se reconnecter.
#[derive(Default)]
struct Session {
    /// Ouverte depuis ce lancement.
    open: bool,
}

impl Session {
    /// Cet événement est-il une déconnexion voulue ? Le moteur dit la même chose au
    /// lancement d'un poste sans session : elle ne compte que si elle était ouverte.
    fn left(&mut self, payload: &str) -> bool {
        let Ok(state) = serde_json::from_str::<Value>(payload) else { return false };
        match state["kind"].as_str() {
            Some("syncing" | "needsRecovery" | "ready") => self.open = true,
            Some("loggedOut") => {
                let wanted = state["error"].is_null() && state["kept"] == false && state["notice"].is_null();
                return std::mem::take(&mut self.open) && wanted;
            }
            _ => {}
        }
        false
    }
}

/// Ce poste nomme-t-il une intégration qui a une source, allumée ou non ? Sinon rien
/// n'a pu y être gardé : ni écoute, ni trousseau.
fn may_keep(settings: &Settings, registry: &[Registered]) -> bool {
    registry.iter().any(|(integration, _)| integration.source.is_some() && settings.names(integration.key))
}

/// Écoute la session du chat, une fois par lancement, si ce poste a pu garder un secret.
pub fn watch(app: &AppHandle) {
    static ONCE: Once = Once::new();
    static SEEN: Mutex<Session> = Mutex::new(Session { open: false });
    if !may_keep(&reglage::current(app), &registre::all()) {
        return;
    }
    ONCE.call_once(|| {
        let handle = app.clone();
        app.listen_any(super::SESSION, move |event| {
            if SEEN.lock().unwrap().left(event.payload()) {
                let app = handle.clone();
                tauri::async_runtime::spawn_blocking(move || erase_all(&app));
            }
        });
        // Elle a pu s'ouvrir avant que la page appelle.
        let mut seen = SEEN.lock().unwrap();
        let state = app.try_state::<std::sync::Arc<MatrixService>>().map(|service| service.session_state());
        seen.left(&state.and_then(|state| serde_json::to_string(&state).ok()).unwrap_or_default());
    });
}

/// Toutes les intégrations, même éteintes ou sans configuration. Bloquant.
fn erase_all(app: &AppHandle) {
    for reader in registre::all().into_iter().filter_map(|(integration, _)| reader(app, integration)) {
        match reader.erase() {
            Ok(()) => tracing::info!("coque : déconnexion, source de «\u{a0}{}\u{a0}» effacée", reader.key),
            Err(why) => tracing::warn!("coque : déconnexion, source de «\u{a0}{}\u{a0}» : {why}", reader.key),
        }
    }
}

// ----------------------------------------------------------------- dans l'app

fn reader(app: &AppHandle, integration: &'static Integration) -> Option<Reader> {
    Some(Reader {
        key: integration.key,
        source: integration.source?,
        config: app.path().app_config_dir().ok()?,
        data: app.path().app_local_data_dir().ok()?,
        vault: &Keychain,
        reads: &READS,
        delay: DELAY,
        gap: GAP,
    })
}

fn known(app: &AppHandle, key: &str) -> Option<Reader> {
    let (integration, _) = registre::all().into_iter().find(|(integration, _)| integration.key == key)?;
    reader(app, integration)
}

/// Où en est la source à l'ouverture de la page : les dernières données lues, sans
/// attendre. La page demande ensuite à les relire.
pub fn opening(app: &AppHandle, integration: &'static Integration) -> State {
    reader(app, integration).map(|reader| reader.state(None)).unwrap_or_default()
}

/// Relit la source de cette intégration, si sa page est ouverte.
pub fn refresh(app: &AppHandle, key: &str) {
    let Some(reader) = known(app, key) else { return };
    let (app, key) = (app.clone(), reader.key);
    reader.refresh(
        || super::SHELL.has_page(key),
        move |detail| {
            super::eval(&app, key, format!("window.dispatchEvent(new CustomEvent('{EVENT}', {{ detail: {detail} }}))"));
        },
    );
}

/// La page se ferme : la lecture en cours est abandonnée.
pub fn abandon(key: &str) {
    READS.abandon(key);
}

/// Le secret que cette intégration attend sur ce poste. Bloquant.
pub fn secret(app: &AppHandle, key: &str) -> Option<Secret> {
    known(app, key)?.secret()
}

/// Garde le secret saisi, ou l'efface s'il est vide. `shown` : le serveur affiché à la
/// saisie. Une page ouverte est relue aussitôt. Bloquant.
pub fn keep(app: &AppHandle, key: &str, typed: &str, shown: Option<&str>) -> Result<(), String> {
    let kept = known(app, key).ok_or("Cette fonction n’attend aucune clé.")?.keep(typed, shown);
    tracing::info!("coque : clé de «\u{a0}{key}\u{a0}» {}", if kept.is_ok() { "changée" } else { "non changée" });
    refresh(app, key);
    kept
}
