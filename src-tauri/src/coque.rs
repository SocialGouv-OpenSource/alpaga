//! La coque d'onglets, côté moteur : le contrat.
//!
//! La fenêtre du chat pourra porter des onglets de plus : les pages
//! d'intégrations. Ce module dit ce qu'une intégration déclare, ce que la coque
//! lui accorde, et ce qu'elle doit en retour. Il ne pose aucune vue : rien
//! dans l'app ne l'appelle.
//!
//! La coque ne connaît aucune intégration. Elle reçoit une déclaration
//! ([`declaration::Integration`]) et n'accorde à l'onglet que ce qu'elle dit :
//!
//! - **son origine** : la sienne, tirée de son schéma, servie à sa seule vue ;
//! - **ses fichiers** : le dossier déclaré, et rien hors de lui (`fichiers.rs`) ;
//! - **navigation, nouvelles fenêtres, téléchargements** : refusés ;
//! - **permissions** : celles déclarées, rien d'autre ;
//! - **son réseau** : les serveurs lus par le moteur avant l'ouverture
//!   (`reseau.rs`) ;
//! - **un seul canal vers le moteur** : les genres de messages déclarés, venus
//!   de sa propre origine (`regles.rs`) ; aucune commande de l'app.
//!
//! En retour, l'intégration doit un titre, une icône, son état vide, et de
//! finir en deux secondes quand on la ferme ([`Behaviour`]).
//!
//! Tout est éteint tant qu'aucune intégration n'est allumée dans les réglages
//! (`reglage.rs`), et le registre des intégrations est vide (`registre.rs`).

#[cfg(test)]
mod commandes;
pub mod declaration;
#[cfg(test)]
mod essais;
pub mod fichiers;
pub mod registre;
pub mod reglage;
pub mod regles;
pub mod reseau;

use std::{future::Future, path::PathBuf, pin::Pin, sync::Arc};

use serde::Serialize;
use tauri::AppHandle;

use declaration::Integration;
use regles::{Generated, Message};
use reseau::Host;

/// Ce qu'une intégration calcule sans retenir la coque.
pub type Pending<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Une action de l'état vide d'un onglet.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ActionState {
    pub id: String,
    pub libelle: String,
}

/// Ce que l'onglet montre quand il n'a pas de page chargée.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct EmptyState {
    pub phrase: String,
    pub actions: Vec<ActionState>,
}

/// Ce que répond une action de l'état vide : rien, ou une question à poser
/// avant d'aller plus loin, avec ses réponses.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Followup {
    pub phrase: Option<String>,
    pub actions: Vec<ActionState>,
}

/// Ce qu'une intégration fait de son onglet. La coque l'appelle sans tenir
/// aucun verrou.
pub trait Behaviour: Send + Sync + 'static {
    /// Un message de sa page, d'un genre qu'elle a déclaré. Sur le fil principal.
    fn message(&self, app: &AppHandle, message: Message);
    /// On ferme sa page : elle a le délai de sa déclaration pour finir, puis
    /// sa vue est détruite. Elle peut finir plus tôt.
    fn closing(&self, app: &AppHandle, why: &str);
    /// La coque a coupé son écoute (`why` : pour le journal). Pas appelé quand
    /// c'est l'intégration qui l'arrête.
    fn silenced(&self, _app: &AppHandle, _why: &str) {}
    /// Le secret que cette intégration attend dans les réglages, s'il en faut
    /// un sur ce poste. Jamais sa valeur. Appelé hors du fil principal : le
    /// trousseau peut faire attendre.
    fn secret(&self, _app: &AppHandle) -> Option<Secret> {
        None
    }
    /// Garde le secret saisi, ou l'efface s'il est vide. Hors du fil principal.
    fn keep_secret(&self, _app: &AppHandle, _typed: &str) -> Result<(), String> {
        Err("Cette fonction n’attend aucun secret.".into())
    }
    /// Sa vue est détruite.
    fn closed(&self, app: &AppHandle);
    /// On quitte l'app, sa vue est détruite : un dernier geste, deux secondes
    /// au plus. Sur le fil principal.
    fn exit(&self, app: &AppHandle);
    /// Ce que son onglet vide propose à l'instant. Lu dans l'état local du
    /// moteur : aucune demande au réseau.
    fn empty(&self, app: &AppHandle) -> Pending<EmptyState>;
    /// Une action de son état vide. `dark` : le thème du chat, pour la page
    /// qui s'ouvrirait.
    fn act(&self, app: &AppHandle, action: String, dark: bool) -> Pending<Result<Followup, String>>;
}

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

/// Ce qu'il faut pour ouvrir la page d'un onglet.
pub struct Opening {
    pub integration: &'static Integration,
    /// Adresse de la page, dans l'origine de l'intégration.
    pub url: String,
    /// Script de l'intégration, posé avant ceux de la page.
    pub bridge: &'static str,
    /// Les serveurs que le moteur a lus pour cette ouverture.
    pub hosts: Vec<Host>,
    /// Le dossier servi, sur le disque.
    pub root: Option<PathBuf>,
    pub generated: Vec<Generated>,
    pub behaviour: Arc<dyn Behaviour>,
}

/// Pourquoi la page d'un onglet ne s'est pas ouverte.
#[derive(Debug)]
pub enum OpenError {
    /// Un seul exemplaire : cette intégration a déjà sa page ouverte.
    AlreadyOpen,
    Failed(anyhow::Error),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::AlreadyOpen => f.write_str("cet onglet est déjà ouvert"),
            OpenError::Failed(error) => write!(f, "{error:#}"),
        }
    }
}

/// Ce qu'une intégration annonce d'elle-même, en mots du moteur : jamais un
/// texte de sa page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Occupée : fermer l'onglet entraîne quelque chose (un enregistrement en cours).
    pub busy: bool,
    /// Son état dit en mots : « en cours, micro ouvert ».
    pub detail: Option<String>,
    /// Ce qui ne va pas, à dire une fois : « une piste muette ».
    pub alert: Option<String>,
}
