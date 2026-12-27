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
//!   et n'est envoyé qu'à lui. Effacé, il emporte les données gardées ;
//! - le trousseau dit aussi à qui il est ([`Stored`]). Le fichier de trace le dit sans l'ouvrir ;
//!   changé à la main, il peut empêcher le secret de servir, pas le donner à un autre ;
//! - il est au compte du chat qui l'a saisi. Se déconnecter efface les deux ; une session
//!   perdue les laisse à ce compte, et un autre qui se connecte les efface. Tant que le
//!   compte n'est pas reconnu, rien ne se lit et rien ne se montre ([`Trace`]) ;
//! - un poste peut demander à garder lui-même le secret, sans compte ([`Query::without_account`],
//!   faux par défaut). Il ne sert alors que s'il est sûr qu'aucun compte n'est ouvert, et
//!   s'efface dès qu'un compte s'ouvre. Celui d'un compte ne devient jamais celui du poste ;
//! - un effacement refusé est réessayé tant que l'app tourne, et reprend au lancement suivant s'il
//!   a été interrompu. D'ici là rien ne sert, et les réglages le disent. Le trousseau qui refuse
//!   n'est rappelé que dix minutes après, ou par le bouton ; la marque, elle, ne l'attend pas ;
//! - une erreur de disque ne fait rien effacer : rien ne sert, et on relira plus tard ;
//! - rien ne part sans page ouverte. La fermer abandonne la lecture en cours ;
//! - une lecture à la fois, un `GET`, en https, sans suivre de renvoi, et un délai
//!   entre deux.
//!
//! **Des limites** :
//!
//! - une intégration retirée du registre laisse sa clé au trousseau et ses fichiers sur le
//!   poste, car l'app ne sait plus les nommer. La version qui la retire doit les effacer ;
//! - réservée et plus nommée dans le fichier du poste, elle n'a plus de case, donc plus de
//!   bouton pour supprimer sa clé. Se déconnecter efface celle d'un compte. Celle du poste reste,
//!   jusqu'à ce qu'un compte s'ouvre ;
//! - la marque d'une déconnexion s'écrit une fois que le serveur du chat a répondu. Une app
//!   quittée pendant cette attente n'a rien marqué ;
//! - si ni la marque ne s'écrit ni le trousseau ne répond, seule l'app qui tourne sait qu'il faut
//!   effacer. Quittée avant que l'un des deux réussisse, elle l'oublie : le même compte retrouve sa clé,
//!   et celle du poste peut servir de nouveau ;
//! - depuis l'écran de connexion, « Ouvrir … », dans le menu, ouvre encore l'onglet : le moteur
//!   ne distingue pas cet écran de la démo, où il doit s'ouvrir. Il n'y montre pas de données,
//!   sauf si ce poste garde le secret sans compte ;
//! - les données gardées sont en clair, et seul le fichier de trace dit à qui elles sont. Qui
//!   peut écrire dans ce dossier peut déjà les y lire ;
//! - ce que dit le trousseau garde d'un fichier changé, pas d'un programme lancé dans la même
//!   session de l'ordinateur : sous Windows, il peut lire le trousseau lui-même ;
//! - gardé par le poste, le secret n'est plus effacé par une déconnexion. Ce qui le protège : la
//!   session de l'ordinateur, le bouton qui l'efface, et les droits du compte du service ;
//! - une connexion annulée ou refusée laisse un doute sur le compte. Le secret du poste ne sert
//!   plus jusqu'au lancement suivant.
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
    collections::{BTreeMap, BTreeSet},
    io::{Read as _, Write as _},
    ops::ControlFlow,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, Once},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use matrix_sdk::reqwest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Listener, Manager};
use url::Url;

use super::{
    declaration::{Integration, Source},
    registre::{self, Registered},
    reglage::{self, Settings},
};
use crate::{identite::IDENTIFIER, matrix::MatrixService, model::SessionState, storage::random_hex};

/// Temps laissé à une demande, réponse comprise.
const DELAY: Duration = Duration::from_secs(10);
/// Temps entre deux demandes. Relire plus tôt redonne ce qui vient d'être lu.
const GAP: Duration = Duration::from_secs(5);
/// Temps que les réglages laissent à une lecture de la clé déjà en cours, avant de se montrer sans elle.
const PATIENCE: Duration = Duration::from_secs(2);
/// Attentes avant de relire une trace illisible, ou de réessayer un effacement : un antivirus peut
/// tenir le fichier un moment.
const RETRIES: &[Duration] = &[
    Duration::from_millis(200),
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(30),
];
/// Ensuite, ou dès que le trousseau a refusé, temps entre deux essais d'un effacement. Long : sur
/// un trousseau verrouillé, chaque essai peut faire revenir la demande du système. La marque, elle,
/// n'attend pas ce délai ([`Reader::wait_long`]).
const LATER: Duration = Duration::from_secs(600);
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
    /// Lit la réponse : vérifiée et bornée, il n'en reste que ce qui sert. Le serveur peut
    /// tout répondre : une réponse inattendue rend un refus, jamais une panique, qui
    /// fermerait tout Alpaga. Donc ni `unwrap`, ni accès par rang, ni calcul qui déborde.
    /// Cela vaut aussi pour [`Self::refused`].
    fn read(&self, body: &[u8]) -> Result<Rows, Refusal>;
    /// Ce que veut dire ce refus du serveur, si l'intégration le sait mieux que la coque.
    fn refused(&self, _status: u16, _body: &[u8]) -> Option<Refusal> {
        None
    }
    /// Ce poste garde-t-il lui-même le secret quand aucun compte du chat n'est ouvert ?
    fn without_account(&self) -> bool {
        false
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
    /// La page ne doit plus relire d'elle-même : chaque lecture ferait revenir une demande du système.
    pub held: bool,
}

/// Ce que la page dit d'une lecture qui n'a rien donné.
#[derive(Clone, Debug, PartialEq)]
struct Missed {
    said: String,
    held: bool,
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
    /// Le trousseau garde une clé qui n'est pas à nous, ou qui ne dit pas à qui elle est.
    NotOurs,
    /// À effacer, et pas encore parti en entier : peut-être seulement les données ou la trace.
    NotErased,
    OtherServer,
    NoSession,
    /// La clé est au poste, et on ne sait pas si un compte est ouvert.
    Unsure,
    /// La clé est au poste, dont la configuration ne le demande plus.
    NotAlone,
    NoDisk,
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
            Self::NotOurs => {
                "une clé est encore gardée sur ce poste, mais elle ne peut pas servir. Supprimez-la dans les réglages d’Alpaga, puis saisissez la vôtre"
            }
            Self::NotErased => {
                "ce que ce poste gardait n’est pas encore effacé en entier. Supprimez-le dans les réglages d’Alpaga, puis saisissez votre clé"
            }
            Self::OtherServer => {
                "la clé enregistrée est celle d’un autre serveur, elle n’a pas été envoyée. Saisissez-la de nouveau dans les réglages d’Alpaga"
            }
            Self::NoSession => "votre session n’est pas encore ouverte. Connectez-vous, puis réessayez",
            // Surtout pas « connectez-vous » : cela effacerait la clé.
            Self::Unsure => {
                "la clé gardée par ce poste ne sert que si aucun compte n’est ouvert, et Alpaga n’en est pas sûr. Relancez Alpaga sans vous connecter"
            }
            Self::NotAlone => "la configuration de ce poste ne permet plus de garder une clé sans compte",
            Self::NoDisk => "Alpaga n’a pas pu lire son dossier sur ce poste. Réessayez dans un moment",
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
    /// Saisi maintenant, il serait gardé par le poste, sans compte : à dire avant la saisie.
    #[serde(rename = "sansCompte")]
    pub sans_compte: bool,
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
    /// Il ne sert pas ou plus, mais il est encore là : on ne peut que l'effacer.
    #[serde(rename = "reste")]
    Left,
    /// À effacer, et pas encore parti en entier, la clé, les données ou la trace : le trousseau ou
    /// le disque a pu refuser. On réessaie.
    #[serde(rename = "a-effacer")]
    Doomed,
}

/// Là où les secrets sont gardés, un par intégration. Les essais ont le leur, en mémoire.
trait Vault: Send + Sync {
    /// `None` s'il n'y a rien.
    fn read(&self, key: &str) -> Result<Option<String>, ()>;
    fn write(&self, key: &str, content: &str) -> Result<(), Unwritten>;
    fn erase(&self, key: &str) -> Result<(), ()>;
}

/// Un secret qui n'a pas pu être gardé : que devient celui d'avant ?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unwritten {
    Intact,
    /// Déjà effacé, pour laisser la place au nouveau.
    Gone,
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
    fn write(&self, key: &str, content: &str) -> Result<(), Unwritten> {
        let entry = Self::entry(key).map_err(|()| Unwritten::Intact)?;
        // Mac : un élément existant garderait l'autorisation de l'app qui l'a créé (`storage.rs`).
        #[cfg(target_os = "macos")]
        self.erase(key).map_err(|()| Unwritten::Intact)?;
        let before = if cfg!(target_os = "macos") { Unwritten::Gone } else { Unwritten::Intact };
        entry.set_password(content).map_err(|_| before)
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

/// Ce que le trousseau garde : le secret, son serveur, et à qui il est, ensemble. Pas de `Debug`.
#[derive(Serialize, Deserialize)]
struct Stored {
    origine: String,
    cle: String,
    /// Vient toujours de la session, jamais du fichier de trace : le changer ne donne pas le
    /// secret à un autre.
    signe: Signed,
}

// ------------------------------------------------------------------ la trace

/// Ce qui dit, sans ouvrir le trousseau, qu'un secret y est, et à qui il est. Écrite avant
/// lui, retirée après lui : jamais de secret sans trace. Elle ne porte ni le secret, ni une
/// adresse, ni l'identifiant du compte. Le trousseau le dit aussi, à côté du secret ([`Stored`]) :
/// la trace peut l'empêcher de servir, pas le donner à un autre.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Signed {
    Account(Trace),
    /// Au poste, sans compte. Une version qui ne connaît pas ce champ lit une trace abîmée, et
    /// efface tout.
    Machine {
        poste: Always,
    },
}

/// Le compte du chat à qui est un secret.
#[derive(Serialize, Deserialize)]
struct Trace {
    /// Tiré pour cette trace : une même personne n'a pas la même empreinte sur deux postes. Il
    /// n'empêche pas, sur ce poste, de vérifier un identifiant qu'on devine.
    sel: String,
    compte: String,
}

/// `true`, et rien d'autre.
#[derive(Clone, Serialize, Deserialize)]
#[serde(try_from = "bool", into = "bool")]
struct Always;

impl TryFrom<bool> for Always {
    type Error = &'static str;
    fn try_from(value: bool) -> Result<Self, Self::Error> {
        value.then_some(Self).ok_or("faux")
    }
}

impl From<Always> for bool {
    fn from(_: Always) -> Self {
        true
    }
}

impl Trace {
    fn of(account: &str) -> Option<Self> {
        let sel = random_hex(16).ok()?;
        let compte = Self::mark(&sel, account);
        Some(Self { sel, compte })
    }

    fn mark(salt: &str, account: &str) -> String {
        format!("{:x}", Sha256::digest(format!("{salt}:{account}")))
    }

    fn is(&self, account: &str) -> bool {
        self.sel.len() == 32 && self.compte == Self::mark(&self.sel, account)
    }
}

/// Où en est la session du chat, pour savoir à qui est un secret.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Chat {
    /// Ce compte est ouvert.
    Open(String),
    /// Aucun compte, et c'est sûr.
    Nobody,
    /// Au lancement, pendant une connexion par le navigateur, session perdue ou illisible : on ne
    /// sait pas. Une connexion par mot de passe ne se voit qu'une fois le compte ouvert.
    Unsure,
}

/// À qui est ce que ce poste garde pour une intégration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    /// Rien n'est gardé.
    Nobody,
    /// Au compte ouvert, ou à ce poste sans compte : le seul cas où le secret sert et où les
    /// données se montrent.
    Us,
    /// À un compte, et aucun n'est ouvert : rien ne sert, et rien ne s'efface.
    Unknown,
    /// Au poste, sans pouvoir servir : de même.
    Asleep,
    /// À un autre compte, au poste alors qu'un compte est ouvert, à effacer depuis une
    /// déconnexion, ou trace lue et abîmée.
    Stale,
    /// Le disque n'a pas répondu, un antivirus par exemple tient le fichier : rien ne sert, et
    /// rien ne s'efface.
    Unreadable,
}

impl Owner {
    /// Ce qui a été montré avant ne doit plus l'être.
    fn hides(self) -> bool {
        matches!(self, Self::Stale | Self::Unreadable)
    }
}

/// Ce qu'a donné la marque de la clé du poste, quand un compte s'ouvre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marking {
    /// Marquée, ou rien à marquer.
    Done,
    /// La trace est là, et ne se lit pas : à qui est la clé, on ne sait pas.
    Unreadable,
}

/// Les verrous d'une source. Celui de la trace ne se tient que le temps de quelques
/// appels de fichiers : la déconnexion l'attend.
#[derive(Default)]
struct Locks {
    /// Enregistrer et effacer un secret, l'un après l'autre. Le trousseau peut le retenir.
    vault: Mutex<()>,
    trace: Mutex<()>,
    /// Écrire et effacer les données lues. Elles peuvent être longues à écrire : le fil du
    /// chat ne prend jamais ce verrou. Se prend avant celui des lectures.
    data: Mutex<()>,
    /// Les sources à effacer dont la marque n'a pas pu s'écrire : elle vaut ici autant que sur le
    /// disque, tant que l'app tourne.
    unwritten: Mutex<BTreeSet<&'static str>>,
    /// Celles dont l'effacement est réessayé en ce moment, et par quelle reprise : une autre s'arrête
    /// à son réveil. Se prend avant le précédent.
    retried: Mutex<BTreeMap<&'static str, Arc<()>>>,
    /// Celles dont le trousseau a refusé le dernier effacement, et quand.
    refused: Mutex<BTreeMap<&'static str, Instant>>,
    /// La lecture de chaque clé que le trousseau n'a pas encore rendue.
    openings: Mutex<BTreeMap<&'static str, Arc<Opening>>>,
}

/// Une lecture du trousseau en cours. Verrouillé, il demande à la personne de l'ouvrir : une autre
/// lecture ferait une demande de plus. Elle attend donc la réponse de celle-ci.
#[derive(Default)]
struct Opening {
    answer: Mutex<Option<Result<Option<String>, ()>>>,
    given: Condvar,
}

impl Opening {
    /// Sa réponse. La première compte : une clé enregistrée pendant l'attente passe avant ce que
    /// l'ancienne demande rendra.
    fn give(&self, content: Result<Option<String>, ()>) {
        self.answer.lock().unwrap().get_or_insert(content);
        self.given.notify_all();
    }

    /// Rien, si `patience` s'épuise avant.
    fn wait(&self, patience: Option<Duration>) -> Option<Result<Option<String>, ()>> {
        let answer = self.answer.lock().unwrap();
        let answer = match patience {
            Some(patience) => self.given.wait_timeout_while(answer, patience, |one| one.is_none()).unwrap().0,
            None => self.given.wait_while(answer, |one| one.is_none()).unwrap(),
        };
        answer.clone()
    }
}

static LOCKS: Locks = Locks {
    vault: Mutex::new(()),
    trace: Mutex::new(()),
    data: Mutex::new(()),
    unwritten: Mutex::new(BTreeSet::new()),
    retried: Mutex::new(BTreeMap::new()),
    refused: Mutex::new(BTreeMap::new()),
    openings: Mutex::new(BTreeMap::new()),
};

/// Écrit un fichier par son voisin : une coupure n'abîme pas celui d'avant.
fn put(path: &Path, content: &impl Serialize) -> std::io::Result<()> {
    std::fs::rename(beside(path, content)?, path)
}

/// Écrit le voisin de ce fichier, qui prendra sa place. Sur Mac, seule la personne du poste
/// le lit ; sous Windows, son dossier est à elle. Ce qui ne se relirait pas ne s'écrit pas.
fn beside(path: &Path, content: &impl Serialize) -> std::io::Result<PathBuf> {
    let bytes = serde_json::to_vec(content)?;
    if bytes.len() as u64 > MAX_KEPT {
        return Err(std::io::ErrorKind::FileTooLarge.into());
    }
    let next = path.with_extension("nouveau");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    remove(&next)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&next)?.write_all(&bytes)?;
    Ok(next)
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
    given: Option<Result<(), Missed>>,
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
    /// La session du chat, au moment où on le demande.
    account: Arc<dyn Fn() -> Chat + Send + Sync>,
    locks: &'static Locks,
    reads: &'static Reads,
    delay: Duration,
    gap: Duration,
    retries: &'static [Duration],
    later: Duration,
    /// Un trousseau qui n'a pas répondu refera sa demande à chaque lecture : c'est le cas sur Mac.
    asks_again: bool,
}

impl Reader {
    fn query(&self) -> Result<Option<Box<dyn Query>>, Failure> {
        (self.source.query)(&self.config).map_err(Failure::Config)
    }

    // -------------------------------------------------------- la trace

    fn trace(&self) -> PathBuf {
        self.data.join(format!("trace-{}.json", self.key))
    }

    /// Le nom que prend la trace quand tout est à effacer.
    fn doomed(&self) -> PathBuf {
        self.trace().with_extension("effacer")
    }

    fn owner(&self) -> Owner {
        self.owner_in(&(self.account)())
    }

    /// À qui est la trace, pour cette session.
    fn owner_in(&self, chat: &Chat) -> Owner {
        if self.is_unwritten() {
            return Owner::Stale;
        }
        match self.doomed().try_exists() {
            Ok(false) => {}
            Ok(true) => return Owner::Stale,
            Err(_) => return Owner::Unreadable,
        }
        let bytes = match std::fs::read(self.trace()) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Owner::Nobody,
            Err(_) => return Owner::Unreadable,
        };
        serde_json::from_slice(&bytes).map_or(Owner::Stale, |signed| self.whose(chat, &signed))
    }

    /// À qui est ce qui porte cette signature, pour cette session. La même règle pour la trace et
    /// pour l'entrée du trousseau.
    fn whose(&self, chat: &Chat, signed: &Signed) -> Owner {
        match (chat, signed) {
            (Chat::Open(account), Signed::Account(trace)) if trace.is(account) => Owner::Us,
            (Chat::Open(_), _) => Owner::Stale,
            (Chat::Nobody, Signed::Machine { .. }) if self.without_account() => Owner::Us,
            (_, Signed::Account(_)) => Owner::Unknown,
            (_, Signed::Machine { .. }) => Owner::Asleep,
        }
    }

    /// La configuration de ce poste, lisible, demande à garder le secret sans compte.
    fn without_account(&self) -> bool {
        self.query().is_ok_and(|query| query.is_some_and(|query| query.without_account()))
    }

    /// Pourquoi la clé du poste ne sert pas.
    fn asleep(&self) -> Failure {
        if self.without_account() { Failure::Unsure } else { Failure::NotAlone }
    }

    fn ours(&self) -> Result<(), Failure> {
        match self.owner() {
            Owner::Us => Ok(()),
            Owner::Unknown => Err(Failure::NoSession),
            Owner::Asleep => Err(self.asleep()),
            Owner::Unreadable => Err(Failure::NoDisk),
            Owner::Nobody => Err(Failure::NoKey),
            Owner::Stale => Err(Failure::NotErased),
        }
    }

    /// Le secret de ce serveur, et d'aucun autre, si l'entrée du trousseau le dit à nous.
    /// Bloquant ; `patience` : combien de temps attendre une lecture déjà en cours.
    fn secret_for(&self, origin: &str, patience: Option<Duration>) -> Result<String, Failure> {
        let content = self.entry(patience).map_err(|()| Failure::NoVault)?.ok_or(Failure::NoKey)?;
        let stored: Stored = serde_json::from_str(&content).map_err(|_| Failure::NotOurs)?;
        if self.whose(&(self.account)(), &stored.signe) != Owner::Us {
            // La session a pu changer pendant que le trousseau répondait : c'est alors la raison.
            return Err(self.ours().err().filter(|why| *why != Failure::NoKey).unwrap_or(Failure::NotOurs));
        }
        if stored.origine == origin { Ok(stored.cle) } else { Err(Failure::OtherServer) }
    }

    /// L'entrée du trousseau, par une seule lecture à la fois : pendant qu'elle attend, les autres
    /// prennent sa réponse. Bloquant.
    fn entry(&self, patience: Option<Duration>) -> Result<Option<String>, ()> {
        let mut openings = self.locks.openings.lock().unwrap();
        let running = openings.get(self.key).cloned();
        let first = running.is_none();
        let opening = running.unwrap_or_else(|| openings.entry(self.key).or_default().clone());
        drop(openings);
        if first {
            let content = self.vault.read(self.key);
            let mut openings = self.locks.openings.lock().unwrap();
            // Une clé enregistrée entre-temps l'en a retirée : une autre lecture a pu prendre sa place.
            if openings.get(self.key).is_some_and(|one| Arc::ptr_eq(one, &opening)) {
                openings.remove(self.key);
            }
            drop(openings);
            opening.give(content);
        }
        opening.wait(patience).unwrap_or(Err(()))
    }

    /// Le trousseau vient d'accepter ce contenu, donc il répond : ceux qui attendaient une lecture
    /// partie avant l'ont tout de suite, et la suivante n'attend plus celle-là. À chacun de vérifier
    /// ensuite que la clé est à lui.
    fn entry_is(&self, content: Option<String>) {
        let opening = self.locks.openings.lock().unwrap().remove(self.key);
        if let Some(opening) = opening {
            opening.give(Ok(content));
        }
    }

    fn erase_entry(&self) -> Result<(), ()> {
        self.vault.erase(self.key)?;
        self.entry_is(None);
        Ok(())
    }

    /// Dès maintenant, le secret ne sert plus et les données ne se montrent plus, même si
    /// l'effacement tarde ou si l'app est quittée. N'attend pas le trousseau. Sans trace, la
    /// marque s'écrit quand même : le dossier de l'app a pu être vidé, et le trousseau non.
    fn doom(&self) -> std::io::Result<()> {
        let _short = self.locks.trace.lock().unwrap();
        self.mark()
    }

    /// Sous le verrou de la trace. Refusée par le disque, la marque est retenue ici jusqu'à ce qu'elle
    /// s'écrive.
    fn mark(&self) -> std::io::Result<()> {
        let marked = match std::fs::rename(self.trace(), self.doomed()) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => put(&self.doomed(), &Value::Null),
            done => done,
        };
        let mut unwritten = self.locks.unwritten.lock().unwrap();
        if marked.is_err() {
            unwritten.insert(self.key);
        } else {
            unwritten.remove(self.key);
        }
        marked
    }

    /// La marque que le disque a refusée ne vaut encore qu'ici.
    fn is_unwritten(&self) -> bool {
        self.locks.unwritten.lock().unwrap().contains(self.key)
    }

    /// Écrit la marque que le disque a refusée, sans le trousseau. Rien si tout est effacé depuis :
    /// une clé a pu être saisie. Bloquant.
    fn mark_again(&self) {
        let _short = self.locks.trace.lock().unwrap();
        if self.is_unwritten() && self.mark().is_ok() {
            tracing::info!("coque : source de «\u{a0}{}\u{a0}»\u{a0}: effacement marqué", self.key);
        }
    }

    /// Un compte est ouvert et le secret était au poste : marqué ici même, il ne revient pas si
    /// l'app est quittée avant l'effacement et relancée sans compte.
    fn doom_machine(&self) -> Marking {
        self.doom_machine_if(|chat| matches!(chat, Chat::Open(_)))
    }

    fn doom_machine_if(&self, opened: impl Fn(Chat) -> bool) -> Marking {
        let _short = self.locks.trace.lock().unwrap();
        if !opened((self.account)()) {
            return Marking::Done;
        }
        let bytes = match std::fs::read(self.trace()) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Marking::Done,
            Err(_) => return Marking::Unreadable,
        };
        let machine = matches!(serde_json::from_slice(&bytes), Ok(Signed::Machine { .. }));
        if machine && self.mark().is_err() {
            self.unmarked();
        }
        Marking::Done
    }

    fn unmarked(&self) {
        tracing::warn!("coque : source de «\u{a0}{}\u{a0}»\u{a0}: effacement non marqué", self.key);
    }

    /// Relit une trace qui ne se lisait pas quand un compte s'est ouvert, jusqu'à savoir. Jamais
    /// marquée à l'aveugle : ce peut être celle de ce compte. Bloquant.
    fn insist(&self, marking: Marking) {
        if marking != Marking::Unreadable {
            return;
        }
        tracing::warn!("coque : source de «\u{a0}{}\u{a0}»\u{a0}: trace illisible, relue dans un moment", self.key);
        for wait in self.retries {
            std::thread::sleep(*wait);
            // La session a pu se perdre depuis : le compte s'est ouvert quand même. Quittée
            // exprès, elle a déjà tout marqué.
            if self.doom_machine_if(|chat| chat != Chat::Nobody) != Marking::Unreadable {
                return;
            }
        }
        tracing::warn!("coque : source de «\u{a0}{}\u{a0}»\u{a0}: trace toujours illisible, rien d'effacé", self.key);
    }

    /// Trace le secret qui va être gardé, au nom du compte ouvert ou du poste. `typed` : la session
    /// où il a été saisi. Elle est relue sous le verrou, une fois : un changement vient avant, et
    /// rien n'est gardé, ou après, et il voit la trace. Rend la signature à garder avec le secret :
    /// celle de cette session, même quand la trace est déjà là.
    fn sign(&self, typed: &Chat) -> Result<Signed, String> {
        let _short = self.locks.trace.lock().unwrap();
        let chat = (self.account)();
        if chat != *typed {
            return Err(Self::CHANGED.into());
        }
        let traced = match self.owner_in(&chat) {
            Owner::Us => true,
            Owner::Nobody => false,
            Owner::Unknown | Owner::Stale => return Err(Self::NOT_OPEN.into()),
            Owner::Asleep => return Err(self.not_alone()),
            Owner::Unreadable => return Err(Self::NOT_READ.into()),
        };
        let signed = self.signature(&chat)?;
        if !traced {
            put(&self.trace(), &signed).map_err(|_| Self::NOT_KEPT)?;
        }
        Ok(signed)
    }

    /// Au nom de qui un secret saisi dans cette session se garde, ou pourquoi il ne se garde pas.
    fn signature(&self, chat: &Chat) -> Result<Signed, String> {
        match chat {
            Chat::Open(account) => Ok(Signed::Account(Trace::of(account).ok_or(Self::NOT_KEPT)?)),
            Chat::Nobody if self.without_account() => Ok(Signed::Machine { poste: Always }),
            Chat::Unsure if self.without_account() => Err(self.not_alone()),
            _ => Err(Self::NOT_OPEN.into()),
        }
    }

    fn not_alone(&self) -> String {
        format!("La clé n’a pas été gardée\u{a0}: {}.", self.asleep())
    }

    const NOT_ERASED: &str = "Ce qui était gardé avant n’a pas pu être effacé en entier\u{a0}: la nouvelle clé n’a pas été gardée. Réessayez dans un moment.";
    const CHANGED: &str = "Votre session a changé pendant l’enregistrement\u{a0}: la clé n’a pas été gardée.";
    const NOT_OPEN: &str = "Votre session n’est pas ouverte\u{a0}: la clé n’a pas été gardée.";
    const NOT_READ: &str =
        "Alpaga n’a pas pu lire son dossier sur ce poste\u{a0}: la clé n’a pas été gardée. Réessayez dans un moment.";
    const NOT_KEPT: &str = "Ce poste n’a pas pu écrire dans le dossier d’Alpaga\u{a0}: la clé n’a pas été gardée.";

    // ------------------------------------------------- les données gardées

    fn file(&self) -> PathBuf {
        self.data.join(format!("source-{}.json", self.key))
    }

    /// Les dernières données lues à cette adresse, pour ce compte. Un fichier abîmé ou
    /// d'ailleurs ne compte pas.
    fn kept(&self, query: &dyn Query) -> Option<Kept> {
        self.ours().ok()?;
        let (_, url) = address(query).ok()?;
        let mut bytes = Vec::new();
        std::fs::File::open(self.file()).ok()?.take(MAX_KEPT).read_to_end(&mut bytes).ok()?;
        serde_json::from_slice(&bytes).ok().filter(|kept: &Kept| kept.adresse == url.as_str())
    }

    /// Ce que la page montre, sans rien demander au réseau.
    fn state(&self, missed: Option<Missed>) -> State {
        let (failed, held) = missed.map_or((None, false), |missed| (Some(missed.said), missed.held));
        match self.query() {
            Ok(None) => State::default(),
            Ok(Some(query)) => State { configured: true, kept: self.kept(query.as_ref()), failed, held },
            Err(why) => State { configured: true, failed: Some(why.to_string()), ..State::default() },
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
        let again = wait.and(progress.given.clone());
        progress.last += 1;
        let (id, reader) = (progress.last, self.clone());
        // Même pour redonner : relire les données gardées ne se fait pas sur le fil du chat.
        let task = tauri::async_runtime::spawn(async move {
            if let Some(given) = again {
                let shown = reader.shown(&reader.state(given.err()));
                if reader.reads.finish(reader.key, id) {
                    reader.reads.give(reader.key, id, || deliver(shown));
                }
                return;
            }
            // La précédente a été abandonnée sans rien donner : on attend son délai.
            if let Some(wait) = wait {
                tokio::time::sleep(wait).await;
            }
            let started = Instant::now();
            let result = reader.read(id).await;
            if let Some(state) = reader.settle(id, result, started.elapsed()) {
                let shown = reader.shown(&state);
                reader.reads.give(reader.key, id, || deliver(shown));
            }
        });
        progress.running = Some((id, task));
    }

    async fn read(&self, id: u64) -> Result<(Kept, usize), Failure> {
        let query = self.query()?.ok_or(Failure::Nothing)?;
        let (origin, url) = address(query.as_ref())?;
        self.ours()?;
        // Le trousseau peut attendre une réponse de la personne : pas sur ce fil.
        let reader = self.clone();
        let secret = tauri::async_runtime::spawn_blocking(move || reader.secret_for(&origin, None));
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
        self.ours()?;
        progress.asked = Some(Instant::now());
        progress.given = None;
        Ok(())
    }

    /// Garde ce qui a été lu, ou retient l'échec. Rien si la lecture a été
    /// abandonnée entre-temps : ses données ne reviennent pas après un effacement.
    fn settle(&self, id: u64, result: Result<(Kept, usize), Failure>, took: Duration) -> Option<State> {
        // Écrites à côté, avant de prendre le verrou que le fil du chat peut attendre.
        let _data = self.locks.data.lock().unwrap();
        let next = match &result {
            Ok((kept, _)) => beside(&self.file(), kept),
            Err(_) => Err(std::io::ErrorKind::NotFound.into()),
        };
        let mut reads = self.reads.0.lock().unwrap();
        let Some(progress) = reads.get_mut(self.key).filter(|progress| progress.is(id)) else {
            drop(reads);
            let _ = remove(&self.file().with_extension("nouveau"));
            return None;
        };
        progress.running = None;
        // Déconnecté entre-temps : rien ne s'écrit ni ne se montre.
        let result = result.and_then(|read| self.ours().map(|()| read));
        match &result {
            Ok(_) => tracing::info!("coque : {}", told(self.key, &result, took)),
            Err(Failure::Nothing) => {}
            Err(_) => tracing::warn!("coque : {}", told(self.key, &result, took)),
        }
        match result {
            Ok((kept, _)) => {
                // Non gardées, elles seront redemandées au lieu d'être redonnées.
                let saved = next.and_then(|next| std::fs::rename(next, self.file()));
                if saved.is_err() {
                    tracing::warn!("coque : source de «\u{a0}{}\u{a0}»\u{a0}: données lues, non gardées", self.key);
                }
                progress.given = saved.is_ok().then_some(Ok(()));
                Some(State { configured: true, kept: Some(kept), ..State::default() })
            }
            Err(why) => {
                let why = (why != Failure::Nothing).then(|| self.missed(&why));
                progress.given = why.clone().map(Err);
                drop(reads);
                let _ = remove(&self.file().with_extension("nouveau"));
                Some(self.state(why))
            }
        }
    }

    /// Ce que la page dit de cet échec. Si relire refait la demande du système, elle ne relit plus
    /// d'elle-même : la phrase dit alors quoi faire.
    fn missed(&self, why: &Failure) -> Missed {
        if self.asks_again && *why == Failure::NoVault {
            let said =
                "le trousseau de ce poste n’a pas répondu. Déverrouillez-le, puis choisissez «\u{a0}Actualiser\u{a0}»";
            return Missed { said: said.into(), held: true };
        }
        Missed { said: why.to_string(), held: false }
    }

    // --------------------------------------------------------- le secret

    /// Ce que les réglages en montrent. `on` : l'intégration est allumée. Éteinte, ou sans
    /// configuration sur ce poste, elle n'attend pas de secret ; il ne se montre que s'il en
    /// reste un. Bloquant : le trousseau, ouvert seulement si le secret peut servir. Si une page attend
    /// déjà sa réponse, les réglages se montrent sans elle.
    fn secret(&self, on: bool) -> Option<Secret> {
        let place = self.query().ok().flatten().and_then(|query| server(query.as_ref()).ok()).filter(|_| on);
        let sans_compte = place.is_some() && (self.account)() == Chat::Nobody && self.without_account();
        let (pour, etat) = match (self.owner(), place) {
            (Owner::Nobody, None) => return None,
            (Owner::Nobody, Some((_, pour))) => (pour, SecretState::Absent),
            (Owner::Unreadable, Some((_, pour))) => (pour, SecretState::Unreadable),
            (Owner::Us, Some((origin, pour))) => match self.secret_for(&origin, Some(PATIENCE)) {
                Ok(_) => (pour, SecretState::Kept),
                Err(Failure::OtherServer) => (pour, SecretState::Other),
                Err(Failure::NoVault | Failure::NoDisk) => (pour, SecretState::Unreadable),
                Err(Failure::NoKey) => (pour, SecretState::Absent),
                // Une clé est là, et n'est pas à nous.
                Err(_) => (String::new(), SecretState::Left),
            },
            (Owner::Stale, _) => (String::new(), SecretState::Doomed),
            _ => (String::new(), SecretState::Left),
        };
        // Sans serveur à nommer, il n'y a rien à saisir.
        let sans_compte = sans_compte && !pour.is_empty();
        Some(Secret { libelle: self.source.secret, pour, etat, sans_compte })
    }

    /// Garde le secret saisi, pour le serveur de la configuration. `shown` : celui que la
    /// personne avait sous les yeux ; si ce n'est plus le même, rien n'est gardé. Vide, il
    /// est effacé, et les données gardées avec lui. Bloquant.
    fn keep(&self, typed: &str, shown: Option<&str>) -> Result<(), String> {
        // Avant d'attendre un verrou ou le trousseau : la clé est à qui l'a saisie.
        let session = (self.account)();
        let typed = typed.trim();
        let _one_at_a_time = self.locks.vault.lock().unwrap();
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
        // Ce qui était à un autre compte part d'abord, données comprises.
        let owner = self.owner();
        if owner == Owner::Stale {
            self.erase().map_err(|_| Self::NOT_ERASED)?;
        }
        // Sans trace, le trousseau peut garder la clé d'un autre : le dossier de l'app a pu être
        // vidé, et lui non. Signer d'abord la donnerait à qui signe, si l'app s'arrêtait là.
        if owner == Owner::Nobody {
            self.signature(&session)?;
            if self.erase_entry().is_err() || self.forget(true).is_err() {
                return Err(self.unwritten(false, Unwritten::Intact));
            }
        }
        let stored = Stored { origine, cle: typed.to_owned(), signe: self.sign(&session)? };
        let content = serde_json::to_string(&stored).map_err(|_| Self::NOT_KEPT)?;
        match self.vault.write(self.key, &content) {
            Ok(()) => {
                self.entry_is(Some(content));
                let _ = self.forget(false);
                Ok(())
            }
            Err(before) => {
                if before == Unwritten::Gone {
                    self.entry_is(None);
                }
                Err(self.unwritten(owner == Owner::Us, before))
            }
        }
    }

    /// Le trousseau a refusé. S'il ne garde plus rien, plus rien ne doit annoncer une clé. `had` :
    /// il en gardait une, à ce compte. Rend ce qu'il faut dire.
    fn unwritten(&self, had: bool, before: Unwritten) -> String {
        if had && before == Unwritten::Intact {
            return "Le trousseau de ce poste a refusé la nouvelle clé. Celle d’avant est toujours là.".into();
        }
        if self.forget(true).and_then(|()| remove(&self.trace())).is_err() {
            tracing::warn!("coque : source de «\u{a0}{}\u{a0}»\u{a0}: trace d'une clé non gardée", self.key);
        }
        if had {
            return "Le trousseau de ce poste a refusé la nouvelle clé, et celle d’avant est déjà effacée. Saisissez-la de nouveau.".into();
        }
        "Le trousseau de ce poste a refusé la clé\u{a0}: elle n’a pas été gardée. Déverrouillez-le, puis réessayez."
            .into()
    }

    /// Efface ce qui n'est plus à garder, et dit ce qu'il en a été. Si le trousseau a refusé le
    /// dernier effacement, `again` dit d'après quand s'il faut le rappeler : regardé sous son verrou,
    /// car il a pu refuser pendant qu'on l'attendait. Bloquant.
    fn clean(&self, again: impl FnOnce(Instant) -> bool) -> Option<Result<(), String>> {
        let _one_at_a_time = self.locks.vault.lock().unwrap();
        self.refused().is_none_or(again).then(|| self.clean_now()).flatten()
    }

    /// Sous le verrou du trousseau : un secret saisi entre-temps n'est pas à effacer.
    fn clean_now(&self) -> Option<Result<(), String>> {
        let done = (self.owner() == Owner::Stale).then(|| self.erase());
        match &done {
            None => {}
            Some(Ok(())) => tracing::info!("coque : source de «\u{a0}{}\u{a0}» effacée", self.key),
            Some(Err(why)) => tracing::warn!("coque : source de «\u{a0}{}\u{a0}»\u{a0}: {why}", self.key),
        }
        done
    }

    /// Réessaie un effacement qui a raté, jusqu'à ce qu'il n'y ait plus rien à effacer. Une trace
    /// qui ne se lit pas se relit de même. Vrai une fois fini ; faux, tout de suite, s'il n'y a rien
    /// à faire ou si c'est déjà en cours. Entre deux essais, aucun fil n'attend.
    ///
    /// Une reprise qui dort alors qu'il n'y a plus rien à faire laisse sa place : le prochain échec a
    /// la sienne, avec ses essais rapprochés. À son réveil, elle rend faux, sans rien toucher.
    ///
    /// Les essais rapprochés sont pour le disque. Le trousseau, lui, a pu demander à la personne,
    /// qui a refusé : il ne redemande qu'après le long délai.
    async fn clean_later(self) -> bool {
        let turn = Arc::new(());
        {
            let mut retried = self.locks.retried.lock().unwrap();
            if !self.owner().hides() {
                retried.remove(self.key);
                return false;
            }
            if retried.contains_key(self.key) {
                return false;
            }
            retried.insert(self.key, turn.clone());
        }
        let mut soon = self.retries.iter().copied();
        loop {
            let since = Instant::now();
            match if self.refused().is_some() { None } else { soon.next() } {
                Some(short) => tokio::time::sleep(short).await,
                None => self.wait_long().await,
            }
            let (reader, turn) = (self.clone(), turn.clone());
            // Le trousseau peut attendre une réponse de la personne : pas sur ce fil.
            let step = tauri::async_runtime::spawn_blocking(move || reader.cleaned(since, &turn)).await;
            if let ControlFlow::Break(done) = step.unwrap_or(ControlFlow::Break(true)) {
                return done;
            }
        }
    }

    /// Attend le long délai. La marque refusée par le disque, elle, se réessaie seule pendant ce temps,
    /// aux délais courts, puis au dernier d'entre eux : le trousseau n'y est pour rien, et sans elle
    /// l'app quittée puis relancée se servirait encore du secret.
    async fn wait_long(&self) {
        let end = tokio::time::Instant::now() + self.later;
        let (mut soon, mut pace) = (self.retries.iter().copied(), None);
        loop {
            pace = soon.next().or(pace);
            let Some(wait) = pace.filter(|wait| tokio::time::Instant::now() + *wait < end) else { break };
            tokio::time::sleep(wait).await;
            // Regardé à chaque tour : elle peut être refusée pendant cette attente.
            if self.is_unwritten() {
                let reader = self.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || reader.mark_again()).await;
            }
        }
        tokio::time::sleep_until(end).await;
    }

    /// Quand le trousseau a refusé le dernier effacement, s'il l'a refusé.
    fn refused(&self) -> Option<Instant> {
        self.locks.refused.lock().unwrap().get(self.key).copied()
    }

    /// Un essai de plus, sauf si le trousseau a refusé depuis `since` : par le bouton des réglages,
    /// même pendant qu'on attendait son verrou. S'arrête, avec vrai, s'il ne reste rien à effacer, et
    /// avec faux si la reprise `turn` a laissé sa place. Bloquant.
    fn cleaned(&self, since: Instant, turn: &Arc<()>) -> ControlFlow<bool> {
        let ours = |retried: &BTreeMap<_, _>| retried.get(self.key).is_some_and(|one| Arc::ptr_eq(one, turn));
        if !ours(&self.locks.retried.lock().unwrap()) {
            return ControlFlow::Break(false);
        }
        let tried = self.clean(|refused| refused < since).is_some();
        // Regardé sous le verrou : un effacement raté depuis relance les essais, ou les trouve ici.
        let mut retried = self.locks.retried.lock().unwrap();
        if !ours(&retried) {
            // Remplacée pendant son essai : la page a pu changer, elle se relit.
            return ControlFlow::Break(tried);
        }
        if self.owner().hides() {
            return ControlFlow::Continue(());
        }
        retried.remove(self.key);
        ControlFlow::Break(true)
    }

    /// Efface le secret et les données gardées, même sans configuration sur ce poste.
    /// La lecture en cours n'écrira rien ensuite. La trace part en dernier : tant que tout
    /// n'est pas effacé, elle le fera reprendre. Bloquant, sous le verrou du trousseau.
    fn erase(&self) -> Result<(), String> {
        if self.doom().is_err() {
            self.unmarked();
        }
        // D'abord la clé : plus rien ne peut être lu, donc gardé, après l'effacement.
        let erased = self.erase_entry();
        {
            let mut refused = self.locks.refused.lock().unwrap();
            if erased.is_err() {
                refused.insert(self.key, Instant::now())
            } else {
                refused.remove(self.key)
            };
        }
        match (erased, self.forget(true)) {
            (Ok(()), Ok(())) => {
                // Sous le verrou de la trace : une marque réessayée au même moment vient avant, et part
                // ici, ou après, et ne s'écrit plus.
                let _short = self.locks.trace.lock().unwrap();
                remove(&self.trace()).and_then(|()| remove(&self.doomed())).map_err(|_| {
                    "La clé et les données lues sont effacées, mais pas le fichier qui les signale. Réessayez dans un moment."
                })?;
                self.locks.unwritten.lock().unwrap().remove(self.key);
                Ok(())
            }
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
        if let Some(progress) = self.reads.0.lock().unwrap().get_mut(self.key) {
            progress.stop();
            // Une lecture finie qui n'a pas encore donné ses données ne les donnera plus.
            progress.last += 1;
            (progress.asked, progress.given) = (None, None);
        }
        if data {
            // Une lecture en train d'écrire finit d'abord : arrêtée, elle ne laisse rien.
            let _data = self.locks.data.lock().unwrap();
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

    /// Cette lecture a fini. Faux si elle a été abandonnée : elle n'a plus rien à donner.
    fn finish(&self, key: &str, id: u64) -> bool {
        let mut reads = self.0.lock().unwrap();
        reads.get_mut(key).filter(|progress| progress.is(id)).and_then(|progress| progress.running.take()).is_some()
    }

    /// Donne à la page ce qu'une lecture finie a rendu, si rien n'a été effacé ni redemandé
    /// depuis. Sous le verrou : ce qui vient d'un effacement arrive toujours après.
    fn give(&self, key: &str, id: u64, deliver: impl FnOnce()) {
        let reads = self.0.lock().unwrap();
        if reads.get(key).is_some_and(|progress| progress.last == id) {
            deliver();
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
    /// Ouverte en ce moment.
    open: bool,
    /// Ouverte depuis ce lancement, et pas quittée exprès depuis. Le serveur peut la refuser
    /// juste avant que la personne se déconnecte : ce geste compte encore.
    opened: bool,
}

impl Session {
    /// Ce que cet événement change. Le moteur dit la même chose d'une déconnexion voulue et
    /// du lancement d'un poste sans session : elle ne compte que s'il y en a eu une.
    fn turn(&mut self, payload: &str) -> Option<Turn> {
        let state = serde_json::from_str::<Value>(payload).ok()?;
        match state["kind"].as_str()? {
            "syncing" | "needsRecovery" | "ready" => {
                self.opened = true;
                (!std::mem::replace(&mut self.open, true)).then_some(Turn::Opened)
            }
            "loggedOut" => {
                let wanted = state["error"].is_null() && state["kept"] == false && state["notice"].is_null();
                self.open = false;
                (wanted && std::mem::take(&mut self.opened)).then_some(Turn::Left)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// Une session s'ouvre : peut-être celle d'un autre compte.
    Opened,
    /// Déconnexion voulue.
    Left,
}

/// Ce poste nomme-t-il une intégration qui a une source, allumée ou non, ou porte-t-il
/// encore sa trace ? Sinon rien n'y est gardé : ni écoute, ni trousseau.
fn may_keep(settings: &Settings, registry: &[Registered], traced: impl Fn(&'static Integration) -> bool) -> bool {
    registry.iter().any(|(integration, _)| {
        integration.source.is_some() && (settings.names(integration.key) || traced(integration))
    })
}

/// Écoute la session du chat, une fois par lancement, si ce poste a pu garder un secret.
/// Reprend d'abord un effacement interrompu.
pub fn watch(app: &AppHandle) {
    static ONCE: Once = Once::new();
    let traced = |integration| reader(app, integration).is_some_and(|reader| reader.owner() != Owner::Nobody);
    if !may_keep(&reglage::current(app), &registre::all(), traced) {
        return;
    }
    ONCE.call_once(|| {
        let (handle, chat) = (app.clone(), app.clone());
        follow(
            |hear| {
                app.listen_any(super::SESSION, move |event| hear(event.payload()));
            },
            move || chat.try_state::<Arc<MatrixService>>().map(|service| service.session_state()),
            move |turn| clean_all(&handle, turn),
        );
    });
}

/// Suit la session du chat : `listen` l'écoute, `now` dit où elle en est, `act` agit.
fn follow(
    listen: impl FnOnce(Box<dyn Fn(&str) + Send + Sync>),
    now: impl Fn() -> Option<SessionState> + Send + Sync + 'static,
    act: impl Fn(Turn) + Clone + Send + Sync + 'static,
) {
    let session = Arc::new(Mutex::new(Session::default()));
    let now = Arc::new(now);
    let (heard, react, state) = (session.clone(), act.clone(), now.clone());
    listen(Box::new(move |payload| {
        let mut session = heard.lock().unwrap();
        let mut turn = session.turn(payload);
        // Une déconnexion arrivée en retard : une session est déjà rouverte. C'est elle qui
        // compte : le même compte garde tout, un autre fait effacer.
        if turn == Some(Turn::Left) && state().and_then(opened_by).is_some() {
            *session = Session { open: true, opened: true };
            turn = Some(Turn::Opened);
        }
        drop(session);
        if let Some(turn) = turn {
            react(turn);
        }
    }));
    // Elle a pu s'ouvrir avant que la page appelle.
    if let Some(state) = now().and_then(|state| serde_json::to_string(&state).ok()) {
        session.lock().unwrap().turn(&state);
    }
    // Dans tous les cas : ce qui était marqué n'attend pas une session.
    act(Turn::Opened);
}

/// Efface ce qui n'est plus à garder, pour toutes les intégrations, même éteintes ou sans
/// configuration.
fn clean_all(app: &AppHandle, turn: Turn) {
    let readers = registre::all().into_iter().filter_map(|(integration, _)| reader(app, integration));
    let readers: Vec<_> = readers.collect();
    let clear = clearing(readers.clone(), turn);
    // Ce qui ne sert plus ne se montre plus : une page ouverte n'attend pas le trousseau.
    for (integration, _) in registre::all() {
        if turn == Turn::Opened && known(app, integration.key).is_some_and(|one| one.owner().hides()) {
            refresh(app, integration.key);
        }
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        clear();
        for reader in readers {
            clean_later(&app, reader);
        }
        // Une page ouverte avant la session n'a rien pu lire : elle se relit maintenant.
        if turn == Turn::Opened {
            for (integration, _) in registre::all() {
                refresh(&app, integration.key);
            }
        }
    });
}

/// Réessaie en fond ce qui n'a pas pu s'effacer, puis relit la page, si elle est ouverte.
fn clean_later(app: &AppHandle, reader: Reader) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let key = reader.key;
        if reader.clean_later().await {
            refresh(&app, key);
        }
    });
}

/// À la déconnexion, tout est à effacer, et ce qui était au poste l'est dès qu'un compte
/// s'ouvre. La marque s'écrit ici même : l'app peut être quittée avant la fin. Une lecture en
/// cours s'arrête : la page, relue ensuite, ne l'attend pas. Rend l'effacement, à faire hors du
/// fil du chat : il attend le trousseau. Si le trousseau vient de refuser, il n'est pas rappelé pour
/// une session qui change : la reprise en cours le fera, après le long délai.
fn clearing(readers: Vec<Reader>, turn: Turn) -> impl FnOnce() + Send + 'static {
    let marked = readers.into_iter().map(|reader| {
        let marking = match turn {
            Turn::Left => {
                if reader.doom().is_err() {
                    reader.unmarked();
                }
                Marking::Done
            }
            Turn::Opened => reader.doom_machine(),
        };
        if turn == Turn::Opened && reader.owner().hides() {
            let _ = reader.forget(false);
        }
        (marking, reader)
    });
    let marked: Vec<_> = marked.collect();
    move || {
        for (marking, reader) in marked {
            reader.insist(marking);
            reader.clean(|refused| refused.elapsed() >= reader.later);
        }
    }
}

/// La session du chat, telle que le moteur la dit. Sans lui, on ne sait rien.
fn account(app: &AppHandle) -> Chat {
    app.try_state::<Arc<MatrixService>>().map_or(Chat::Unsure, |service| Chat::of(service.session_state()))
}

impl Chat {
    fn of(state: SessionState) -> Self {
        match state {
            SessionState::LoggedOut { error: None, kept: false, notice: None } => Self::Nobody,
            state => opened_by(state).map_or(Self::Unsure, Self::Open),
        }
    }
}

fn opened_by(state: SessionState) -> Option<String> {
    match state {
        SessionState::Syncing { user_id }
        | SessionState::NeedsRecovery { user_id, .. }
        | SessionState::Ready { user_id, .. } => Some(user_id),
        _ => None,
    }
}

// ----------------------------------------------------------------- dans l'app

fn reader(app: &AppHandle, integration: &'static Integration) -> Option<Reader> {
    let handle = app.clone();
    Some(Reader {
        key: integration.key,
        source: integration.source?,
        config: app.path().app_config_dir().ok()?,
        data: app.path().app_local_data_dir().ok()?,
        vault: &Keychain,
        account: Arc::new(move || account(&handle)),
        locks: &LOCKS,
        reads: &READS,
        delay: DELAY,
        gap: GAP,
        retries: RETRIES,
        later: LATER,
        asks_again: cfg!(target_os = "macos"),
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
    let (app, key, file) = (app.clone(), reader.key, reader.source.file);
    reader.refresh(
        || super::SHELL.has_page(key),
        move |detail| {
            // D'abord le fichier : une page qui se recharge à cet instant le relit déjà refait.
            super::SHELL.rewrite(key, file, detail.to_string().into_bytes());
            super::eval(&app, key, format!("window.dispatchEvent(new CustomEvent('{EVENT}', {{ detail: {detail} }}))"));
        },
    );
}

/// La page se ferme : la lecture en cours est abandonnée.
pub fn abandon(key: &str) {
    READS.abandon(key);
}

/// Le secret que cette intégration attend sur ce poste, ou celui qu'elle y a laissé.
/// `on` : elle est allumée. Bloquant.
pub fn secret(app: &AppHandle, key: &str, on: bool) -> Option<Secret> {
    let reader = known(app, key)?;
    let secret = reader.secret(on);
    // Les réglages disent qu'on réessaie : c'est vrai aussi d'une trace abîmée depuis le lancement.
    clean_later(app, reader);
    secret
}

/// Garde le secret saisi, ou l'efface s'il est vide. `shown` : le serveur affiché à la
/// saisie. Une page ouverte est relue aussitôt. Bloquant.
pub fn keep(app: &AppHandle, key: &str, typed: &str, shown: Option<&str>) -> Result<(), String> {
    let reader = known(app, key).ok_or("Cette fonction n’attend aucune clé.")?;
    let kept = reader.keep(typed, shown);
    clean_later(app, reader);
    tracing::info!("coque : clé de «\u{a0}{key}\u{a0}» {}", if kept.is_ok() { "changée" } else { "non changée" });
    refresh(app, key);
    kept
}
