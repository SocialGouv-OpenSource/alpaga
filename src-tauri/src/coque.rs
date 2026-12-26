//! La coque d'onglets, côté moteur.
//!
//! La fenêtre du chat peut porter des onglets de plus : les pages
//! d'intégrations. Leur barre est dessinée par la page du chat (`src/coque/`) ;
//! ici, on tient la liste des onglets, on pose la vue web de chacun sous cette
//! barre, on la place, on lui donne ou on lui reprend le focus, et on la
//! détruit.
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
//! - **sa source** : les données d'un service, lues pour elle par le moteur, sans
//!   l'adresse ni le secret (`source.rs`) ;
//! - **un seul canal vers le moteur** : les genres de messages déclarés, venus
//!   de sa propre origine (`regles.rs`) ; aucune commande de l'app ;
//! - **ses données** : son profil à elle, ou rien de gardé ;
//! - **outils de développement** : fermés.
//!
//! En retour, l'intégration doit un titre, une icône, son état vide, et de
//! finir en deux secondes quand on la ferme ([`Behaviour`]).
//!
//! Les onglets : le chat d'abord, jamais déplacé ; un seul exemplaire par
//! intégration. Un onglet épinglé revient au lancement suivant, *vide* : sans
//! page chargée ni vue, c'est la barre qui dessine son état vide. Fermer un
//! onglet met son voisin de gauche devant.
//!
//! Tout est éteint tant qu'aucune intégration n'est allumée dans les réglages
//! (`reglage.rs`). Ce que la coque gère seule se lit dans le journal (lignes
//! « coque : … »).

// Hors du Mac et de Windows, il n'y a pas de vue à poser : la coque compile, n'ouvre rien, et une
// part de son code n'y sert pas.
#![cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]

#[cfg(all(feature = "essai-onglets", windows))]
pub mod automatique;
#[cfg(test)]
pub(crate) mod commandes;
pub mod declaration;
mod ecran;
pub mod epingles;
#[cfg(test)]
mod essais;
pub mod fichiers;
mod lancement;
pub mod menus;
#[cfg(all(feature = "essai-onglets", windows))]
mod poste;
pub mod registre;
pub mod reglage;
pub mod regles;
pub mod reseau;
pub mod source;
mod touches;
mod vue;

use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex, Once,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Listener, Manager};

use declaration::{Integration, MAX_CLOSING, OPEN_ACTION, Permission, REFRESH_GENRE, SHELL_GENRE};
use epingles::Pins;
use registre::Registered;
use reglage::{SettingBox, Settings};
use regles::{FULLSCREEN_OFF, FULLSCREEN_ON, Generated, Message, Rules};
use reseau::Host;

/// Événement envoyé à la page du chat à chaque changement des onglets.
pub const EVENT: &str = "coque";
/// Événement envoyé à la barre quand la page d'un onglet lui rend le focus.
const FOCUS_EVENT: &str = "coque-focus";
/// Événements du chat : un canal à ouvrir (notification cliquée, lien de
/// l'app), et l'état de la session.
const OPEN_ROOM: &str = "open-room";
const SESSION: &str = "session";
/// Combien de fois la session du chat s'est fermée depuis le lancement.
static ENDED: AtomicU64 = AtomicU64::new(0);

/// L'onglet du chat : le premier, jamais déplacé, sans fermeture ni épingle.
pub const CHAT: &str = "chat";

/// Hauteur de la barre d'onglets tant que la page ne l'a pas mesurée.
const DEFAULT_TOP: f64 = 40.0;

/// Temps laissé à une vue pour se créer. Sous Windows, la première démarre un
/// WebView2 à elle, avec un dossier neuf.
const BUILDING: Duration = Duration::from_secs(if cfg!(windows) { 30 } else { 10 });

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
    /// sa vue est détruite. Elle peut finir plus tôt avec [`close`].
    fn closing(&self, app: &AppHandle, why: &str);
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

/// Jusqu'où va une fermeture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    /// Le geste de fermer l'onglet : il s'en va, et son épingle avec lui.
    Tab,
    /// L'intégration est éteinte dans les réglages : l'onglet s'en va, son
    /// épingle reste gardée pour le jour où elle sera rallumée.
    Hide,
    /// La page seulement (fenêtre fermée, session finie) : épinglé, l'onglet
    /// reste, vide.
    Page,
}

struct Open {
    integration: &'static Integration,
    behaviour: Arc<dyn Behaviour>,
    /// Sa page est chargée, dans une vue. Sinon l'onglet est vide.
    loaded: bool,
    /// Le numéro de cette page, jamais repris : rouverte, une page en a un autre.
    page: u64,
    pinned: bool,
    /// La fermeture de sa page est demandée ; vrai si l'onglet s'en va avec elle.
    closing: Option<bool>,
    status: Status,
    /// Son état vide, tel que son intégration l'a donné la dernière fois.
    empty: EmptyState,
    /// Pourquoi sa page ne s'est pas ouverte, la dernière fois.
    failure: Option<String>,
    /// Messages de sa page arrivés au canal, ceux qu'il a refusés, et s'il
    /// reste à le dire.
    received: usize,
    refused: usize,
    counting: bool,
    /// Ce que sa page sait : est-elle devant ? Rien tant qu'elle n'a pas fini de se charger.
    front: Option<bool>,
    /// Ouvert au lancement (`lancement.rs`) : tout l'écran reste à proposer à sa page.
    launching: bool,
}

impl Open {
    fn next_page() -> u64 {
        static LAST: AtomicU64 = AtomicU64::new(0);
        LAST.fetch_add(1, Ordering::Relaxed)
    }

    fn new(integration: &'static Integration, behaviour: Arc<dyn Behaviour>, loaded: bool, pinned: bool) -> Self {
        Self {
            integration,
            behaviour,
            loaded,
            page: Self::next_page(),
            pinned,
            closing: None,
            status: Status::default(),
            empty: EmptyState::default(),
            failure: None,
            received: 0,
            refused: 0,
            counting: false,
            front: None,
            launching: false,
        }
    }

    fn key(&self) -> &'static str {
        self.integration.key
    }

    /// Une page qui se ferme n'est plus devant, même si son onglet l'est encore.
    fn is_front(&self, active: Option<&str>) -> bool {
        active == Some(self.key()) && self.loaded && self.closing.is_none()
    }
}

struct Inner {
    /// Les onglets à côté du chat, dans leur ordre d'arrivée.
    tabs: Vec<Open>,
    /// L'onglet devant ; rien : le chat.
    active: Option<&'static str>,
    /// Bas de la barre d'onglets, en points depuis le haut de la fenêtre.
    top: f64,
    /// Taille du texte du chat, que les pages des onglets prennent : 1 pour 100 %.
    zoom: f64,
    /// L'onglet qui a tout l'écran. Toujours celui qui est devant.
    full: Option<&'static str>,
    /// Les onglets épinglés ont été refaits, une fois par lancement.
    restored: bool,
}

impl Inner {
    /// L'onglet devant, si sa page est une vue.
    fn front_view(&self) -> Option<&'static str> {
        self.active.filter(|key| self.tabs.iter().any(|tab| tab.key() == *key && tab.loaded))
    }
}

pub struct Shell(Mutex<Inner>);

static SHELL: Shell = Shell::new();

// ------------------------------------------------ l'état donné à la barre

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Pas de page chargée : la barre dessine l'état vide.
    Vide,
    Actif,
    /// Fermer entraîne quelque chose.
    Occupe,
}

/// Un onglet, tel que la barre l'affiche.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TabState {
    /// Stable ; « chat » pour le chat.
    pub id: &'static str,
    pub integration: &'static str,
    /// Titre de la déclaration, jamais celui de la page.
    pub titre: &'static str,
    pub icone: &'static str,
    pub etat: Phase,
    pub detail: Option<String>,
    /// 0 : rien. Celle du chat, c'est la barre qui la calcule.
    pub pastille: u32,
    pub epingle: bool,
    pub epinglable: bool,
    pub fermable: bool,
    /// Ce que fermer entraîne : « et arrêter ».
    pub fermeture: Option<&'static str>,
    /// La même chose une fois faite : « enregistrement arrêté ».
    pub apres_fermeture: Option<&'static str>,
    pub alerte: Option<String>,
    pub vide: Option<EmptyState>,
    /// Pourquoi sa page ne s'est pas ouverte, à dire dans l'onglet vide.
    pub echec: Option<String>,
}

/// Ce que la barre d'onglets affiche. Sans autre onglet que le chat, la liste
/// est vide : pas de barre.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShellState {
    pub onglets: Vec<TabState>,
    pub actif: &'static str,
    /// L'onglet devant a tout l'écran : la barre est dessous, et se retire du clavier.
    #[serde(rename = "pleinEcran")]
    pub plein_ecran: bool,
}

fn chat_tab() -> TabState {
    TabState {
        id: CHAT,
        integration: CHAT,
        titre: "Chat",
        icone: declaration::Icon::Message.name(),
        etat: Phase::Actif,
        detail: None,
        pastille: 0,
        epingle: false,
        epinglable: false,
        fermable: false,
        fermeture: None,
        apres_fermeture: None,
        alerte: None,
        vide: None,
        echec: None,
    }
}

fn tab_state(tab: &Open) -> TabState {
    let integration = tab.integration;
    let busy = tab.loaded && tab.status.busy;
    let closing = integration.busy_closing.filter(|_| busy);
    // Vide : ce que l'intégration propose à l'instant, sinon la phrase de sa déclaration.
    let empty = (!tab.loaded).then(|| {
        if !tab.empty.phrase.is_empty() {
            return tab.empty.clone();
        }
        let declared = integration.empty;
        EmptyState {
            phrase: declared.phrase.to_owned(),
            actions: declared
                .actions
                .iter()
                .map(|action| ActionState { id: action.id.to_owned(), libelle: action.label.to_owned() })
                .collect(),
        }
    });
    let etat = match (tab.loaded, busy) {
        (false, _) => Phase::Vide,
        (true, true) => Phase::Occupe,
        (true, false) => Phase::Actif,
    };
    TabState {
        id: integration.key,
        integration: integration.key,
        titre: integration.title,
        icone: integration.icon.name(),
        etat,
        detail: tab.status.detail.clone().filter(|_| tab.loaded),
        pastille: 0,
        epingle: tab.pinned,
        epinglable: integration.pinnable,
        fermable: true,
        fermeture: closing.map(|closing| closing.gesture),
        apres_fermeture: closing.map(|closing| closing.done),
        alerte: tab.status.alert.clone().filter(|_| tab.loaded),
        vide: empty,
        echec: tab.failure.clone().filter(|_| !tab.loaded),
    }
}

/// Ce qu'une page finie laisse derrière elle.
struct Finished {
    behaviour: Arc<dyn Behaviour>,
    key: &'static str,
    /// Ce que le canal a vu passer : « N messages reçus, A acceptés, M refusés ».
    told: String,
}

impl Shell {
    const fn new() -> Self {
        Self(Mutex::new(Inner {
            tabs: Vec::new(),
            active: None,
            top: DEFAULT_TOP,
            zoom: 1.0,
            full: None,
            restored: false,
        }))
    }

    fn state(&self) -> ShellState {
        let inner = self.0.lock().unwrap();
        if inner.tabs.is_empty() {
            return ShellState { onglets: Vec::new(), actif: CHAT, plein_ecran: false };
        }
        let mut onglets = vec![chat_tab()];
        onglets.extend(inner.tabs.iter().map(tab_state));
        ShellState { onglets, actif: inner.active.unwrap_or(CHAT), plein_ecran: inner.full.is_some() }
    }

    /// Au lancement : les onglets épinglés reviennent, vides, pour les
    /// intégrations allumées que l'app connaît. Une fois. Aucune page n'est
    /// chargée, aucune vue créée, et le chat reste devant.
    fn restore(&self, pins: &Pins, settings: &Settings, registry: Vec<Registered>) {
        let mut inner = self.0.lock().unwrap();
        if inner.restored {
            return;
        }
        inner.restored = true;
        for key in pins.keys() {
            let known = registry.iter().find(|(integration, _)| integration.key == key && integration.pinnable);
            if let Some((integration, behaviour)) = known
                && settings.enabled(key)
                && !inner.tabs.iter().any(|tab| tab.key() == key)
            {
                inner.tabs.push(Open::new(integration, behaviour.clone(), false, true));
            }
        }
    }

    /// Réserve la page d'un onglet. Un seul exemplaire : refusé si cette
    /// intégration a déjà sa page. Un onglet vide de cette intégration prend
    /// la page à sa place ; sinon un onglet de plus arrive en bout de barre. Rend
    /// le numéro de cette page.
    fn reserve(&self, integration: &'static Integration, behaviour: Arc<dyn Behaviour>) -> Result<u64, OpenError> {
        let mut inner = self.0.lock().unwrap();
        match inner.tabs.iter_mut().find(|tab| tab.key() == integration.key) {
            Some(tab) if tab.loaded => Err(OpenError::AlreadyOpen),
            Some(tab) => {
                tab.loaded = true;
                tab.front = None;
                tab.page = Open::next_page();
                tab.behaviour = behaviour;
                tab.closing = None;
                tab.status = Status::default();
                tab.failure = None;
                tab.received = 0;
                tab.refused = 0;
                Ok(tab.page)
            }
            None => {
                let tab = Open::new(integration, behaviour, true, false);
                let page = tab.page;
                inner.tabs.push(tab);
                Ok(page)
            }
        }
    }

    /// Met un onglet devant, ou le chat. Faux si rien ne change.
    fn bring(&self, id: &str) -> bool {
        let mut inner = self.0.lock().unwrap();
        let target = if id == CHAT { None } else { inner.tabs.iter().map(Open::key).find(|key| *key == id) };
        if (id != CHAT && target.is_none()) || inner.active == target {
            return false;
        }
        inner.active = target;
        // Autre chose est passé devant : l'écran ne se propose plus.
        inner.tabs.iter_mut().filter(|tab| Some(tab.key()) != target).for_each(|tab| tab.launching = false);
        true
    }

    fn note(&self, key: &str, status: Status) {
        let mut inner = self.0.lock().unwrap();
        if let Some(tab) = inner.tabs.iter_mut().find(|tab| tab.key() == key && tab.loaded) {
            tab.status = status;
        }
    }

    /// La page d'un onglet a fini. Épinglé, il reste à sa place, vide ; sinon
    /// il s'en va, et s'il était devant, son voisin de gauche le remplace,
    /// donc le chat en dernier recours.
    fn finish(&self, key: &str) -> Option<Finished> {
        self.finish_if(key, |_| true)
    }

    /// Comme [`Shell::finish`], si l'onglet a toujours cette page.
    fn finish_page(&self, key: &str, page: u64) -> Option<Finished> {
        self.finish_if(key, |current| current == page)
    }

    fn finish_if(&self, key: &str, wanted: impl Fn(u64) -> bool) -> Option<Finished> {
        let mut inner = self.0.lock().unwrap();
        let index = inner.tabs.iter().position(|tab| tab.key() == key && tab.loaded && wanted(tab.page))?;
        let tab = &mut inner.tabs[index];
        let finished =
            Finished { behaviour: tab.behaviour.clone(), key: tab.key(), told: counts(tab.received, tab.refused) };
        if tab.pinned && tab.closing != Some(true) {
            tab.loaded = false;
            tab.launching = false;
            tab.closing = None;
            tab.status = Status::default();
        } else {
            Self::drop_tab(&mut inner, index);
        }
        Some(finished)
    }

    /// Retire un onglet vide. Rien si sa page est chargée : elle doit finir d'abord.
    fn remove(&self, key: &str) -> bool {
        let mut inner = self.0.lock().unwrap();
        let Some(index) = inner.tabs.iter().position(|tab| tab.key() == key && !tab.loaded) else { return false };
        Self::drop_tab(&mut inner, index);
        true
    }

    /// La page ne s'est pas ouverte. L'onglet redevient vide, avec la raison et de
    /// quoi réessayer, s'il a sa place sans page ; sinon il s'en va.
    fn fail(&self, key: &str, why: String) {
        let mut inner = self.0.lock().unwrap();
        let Some(index) = inner.tabs.iter().position(|tab| tab.key() == key && tab.loaded) else { return };
        let tab = &mut inner.tabs[index];
        if tab.pinned || tab.integration.opens_alone {
            tab.loaded = false;
            tab.closing = None;
            tab.status = Status::default();
            tab.failure = Some(why);
        } else {
            Self::drop_tab(&mut inner, index);
        }
    }

    fn drop_tab(inner: &mut Inner, index: usize) {
        let key = inner.tabs.remove(index).key();
        if inner.active == Some(key) {
            inner.active = index.checked_sub(1).map(|left| inner.tabs[left].key());
        }
    }

    /// Épingle ou désépingle. Vrai si cela change quelque chose.
    fn pin(&self, key: &str, pinned: bool) -> bool {
        let mut inner = self.0.lock().unwrap();
        match inner.tabs.iter_mut().find(|tab| tab.key() == key && tab.integration.pinnable) {
            Some(tab) if tab.pinned != pinned => {
                tab.pinned = pinned;
                true
            }
            _ => false,
        }
    }

    /// L'intégration vient d'être allumée, ou s'ouvre par le menu : son onglet
    /// arrive, vide. S'il n'est pas épinglé, il lui faut de quoi s'ouvrir seul.
    fn add_empty(&self, integration: &'static Integration, behaviour: Arc<dyn Behaviour>, pinned: bool) -> bool {
        let mut inner = self.0.lock().unwrap();
        let allowed = if pinned { integration.pinnable } else { integration.opens_alone };
        if !allowed || inner.tabs.iter().any(|tab| tab.key() == integration.key) {
            return false;
        }
        inner.tabs.push(Open::new(integration, behaviour, false, pinned));
        true
    }

    /// Cet onglet s'ouvre au lancement, ou ne s'y ouvre plus.
    fn launching(&self, key: &str, on: bool) {
        let mut inner = self.0.lock().unwrap();
        inner.tabs.iter_mut().filter(|tab| tab.key() == key).for_each(|tab| tab.launching = on);
    }

    fn is_launching(&self, key: &str) -> bool {
        self.0.lock().unwrap().tabs.iter().any(|tab| tab.key() == key && tab.launching)
    }

    /// Faut-il proposer tout l'écran à cette page ? Une seule fois, celle du lancement, quand
    /// elle a fini de se charger et qu'elle est devant.
    fn take_offer(&self, key: &str) -> bool {
        let mut inner = self.0.lock().unwrap();
        let active = inner.active;
        let ready = |tab: &&mut Open| tab.key() == key && tab.front.is_some() && tab.is_front(active);
        inner.tabs.iter_mut().find(ready).is_some_and(|tab| std::mem::take(&mut tab.launching))
    }

    /// Un autre onglet que le chat est devant.
    fn covered(&self) -> bool {
        self.0.lock().unwrap().active.is_some()
    }

    /// Cet onglet est devant, page chargée ou non.
    fn is_front(&self, key: &str) -> bool {
        self.0.lock().unwrap().active == Some(key)
    }

    /// L'onglet devant, si sa page est une vue.
    fn front_view(&self) -> Option<&'static str> {
        self.0.lock().unwrap().front_view()
    }

    /// Ce que cette page, qui vient de se charger, doit savoir : est-elle devant ?
    fn front_anew(&self, key: &str) -> Option<bool> {
        let mut inner = self.0.lock().unwrap();
        let active = inner.active;
        let tab = inner.tabs.iter_mut().find(|tab| tab.key() == key && tab.loaded)?;
        tab.front = Some(tab.is_front(active));
        tab.front
    }

    /// Les pages pour qui cela vient de changer, une fois par changement. Une page qui n'a
    /// pas fini de se charger n'y est pas : [`Self::front_anew`] le lui dira.
    fn front_changes(&self) -> Vec<(&'static str, bool)> {
        let mut inner = self.0.lock().unwrap();
        let active = inner.active;
        let changed = inner.tabs.iter_mut().filter(|tab| tab.loaded).filter_map(|tab| {
            let now = tab.is_front(active);
            let told = tab.front.as_mut()?;
            (std::mem::replace(told, now) != now).then_some((tab.key(), now))
        });
        changed.collect()
    }

    fn loaded(&self) -> Vec<&'static str> {
        self.0.lock().unwrap().tabs.iter().filter(|tab| tab.loaded).map(Open::key).collect()
    }

    fn is_loaded(&self, key: &str) -> bool {
        self.0.lock().unwrap().tabs.iter().any(|tab| tab.key() == key && tab.loaded)
    }

    /// Sa page est là, et le reste : ni onglet vide, ni page qui se ferme.
    fn has_page(&self, key: &str) -> bool {
        self.0.lock().unwrap().tabs.iter().any(|tab| tab.key() == key && tab.loaded && tab.closing.is_none())
    }

    /// L'onglet de ce rang dans la barre : 1 pour le chat.
    fn at(&self, rank: usize) -> Option<&'static str> {
        let inner = self.0.lock().unwrap();
        if inner.tabs.is_empty() {
            return None;
        }
        if rank == 1 { Some(CHAT) } else { inner.tabs.get(rank.checked_sub(2)?).map(Open::key) }
    }

    /// L'onglet suivant, ou le précédent : la barre tourne.
    fn step(&self, forward: bool) -> Option<&'static str> {
        let inner = self.0.lock().unwrap();
        if inner.tabs.is_empty() {
            return None;
        }
        let count = inner.tabs.len() + 1;
        let now = inner.active.and_then(|key| inner.tabs.iter().position(|tab| tab.key() == key)).map_or(0, |i| i + 1);
        let next = if forward { (now + 1) % count } else { (now + count - 1) % count };
        Some(if next == 0 { CHAT } else { inner.tabs[next - 1].key() })
    }

    /// La page de cet onglet peut-elle rendre le focus à la barre ? Seulement
    /// celle qui est devant : c'est elle qui l'a. Une page ne prend jamais le
    /// focus par ce chemin, et ne choisit pas où il va.
    fn gives_back(&self, key: &str) -> bool {
        self.front_view() == Some(key) && self.full().is_none()
    }

    /// Retient la taille du texte du chat, et rend les pages à mettre à la même.
    /// Une valeur absurde ne change rien.
    fn zoomed(&self, zoom: f64) -> Vec<&'static str> {
        if !(zoom.is_finite() && zoom > 0.0) {
            return Vec::new();
        }
        self.0.lock().unwrap().zoom = zoom;
        self.loaded()
    }

    fn full(&self) -> Option<&'static str> {
        self.0.lock().unwrap().full
    }

    /// Donne tout l'écran à cet onglet. Seulement si sa déclaration y a droit,
    /// et s'il est devant avec sa page chargée. Vrai si cela change quelque chose.
    fn enter_full(&self, key: &str) -> bool {
        // Lu sous le verrou qui donne l'écran : l'onglet devant ne change pas entre les deux.
        let mut inner = self.0.lock().unwrap();
        let front = inner.front_view() == Some(key);
        let Some(tab) = inner.tabs.iter().find(|tab| tab.key() == key) else { return false };
        if !front || !tab.integration.fullscreen || tab.closing.is_some() || inner.full.is_some() {
            return false;
        }
        inner.full = Some(tab.key());
        true
    }

    /// Sort du plein écran : `only_if_gone`, seulement si son onglet n'est plus
    /// devant avec sa page, ou se ferme. Rend l'onglet qui l'avait.
    fn leave_full(&self, only_if_gone: bool) -> Option<&'static str> {
        let mut inner = self.0.lock().unwrap();
        let front = inner.front_view();
        let key = inner.full?;
        let closing = inner.tabs.iter().any(|tab| tab.key() == key && tab.closing.is_some());
        if only_if_gone && front == Some(key) && !closing {
            return None;
        }
        inner.full = None;
        Some(key)
    }
}

/// Un onglet recouvre le chat : il n'est plus « à l'écran ». Vaut pour tout
/// onglet, vide ou non, quelle que soit son intégration.
static COVERED: AtomicBool = AtomicBool::new(false);

pub fn chat_covered() -> bool {
    COVERED.load(Ordering::Relaxed)
}

fn emit(app: &AppHandle) {
    let state = SHELL.state();
    menus::sync(app, !state.onglets.is_empty(), state.actif != CHAT);
    let _ = app.emit(EVENT, state);
}

/// Refait les onglets épinglés, au premier besoin.
fn restore(app: &AppHandle) {
    SHELL.restore(&epingles::current(app), &reglage::current(app), registre::all());
}

// ------------------------------------------------------------------ calculs

/// Place de la vue d'un onglet dans la fenêtre, en points, origine en haut à
/// gauche : `(x, y, largeur, hauteur)`. Sous la barre d'onglets quand l'onglet
/// est devant. Sinon à côté de la fenêtre, à la même taille : la page reste
/// une page visible pour WebKit, qui ne la met pas en veille.
pub fn frame(window: (f64, f64), top: f64, shown: bool) -> (f64, f64, f64, f64) {
    let (width, height) = (window.0.max(0.0), window.1.max(0.0));
    let top = top.clamp(0.0, height);
    let x = if shown { 0.0 } else { width + 64.0 };
    (x, top, width, height - top)
}

/// Bas de la barre d'onglets en points. La page du chat le mesure dans ses
/// propres unités, qui suivent la taille du texte (⌘+) : on le rapporte à la
/// hauteur réelle de la fenêtre.
pub fn top_in_points(top: f64, page_height: f64, window_height: f64) -> Option<f64> {
    let valid = top.is_finite() && page_height.is_finite() && top >= 0.0 && page_height > 0.0 && top <= page_height;
    valid.then_some(top * window_height / page_height)
}

/// « N messages reçus, A acceptés, M refusés ».
fn counts(received: usize, refused: usize) -> String {
    format!("{received} messages reçus, {} acceptés, {refused} refusés", received - refused)
}

// -------------------------------------------------------------- les onglets

/// Le micro et la caméra ne vont qu'aux systèmes où la vue web demande d'abord
/// son accord à l'app : ailleurs, une intégration qui les déclare n'ouvre pas
/// d'onglet.
fn suits(integration: &Integration, asks_before_capture: bool) -> Result<(), String> {
    let captures = integration.allows(Permission::Microphone) || integration.allows(Permission::Camera);
    if captures && !asks_before_capture {
        return Err("le micro et la caméra demandent macOS 12 ou une version plus récente".into());
    }
    Ok(())
}

/// Pose la vue d'un onglet dans la fenêtre du chat, sous la barre, et le met
/// devant. Attend que la vue existe. Refuse une intégration éteinte, une
/// ouverture qui sort de sa déclaration, et un second exemplaire.
pub fn open(app: &AppHandle, opening: Opening) -> Result<(), OpenError> {
    let Opening { integration, url, bridge, hosts, root, generated, behaviour } = opening;
    let failed = |message: String| OpenError::Failed(anyhow::Error::msg(message));
    reglage::current(app).require(integration.key).map_err(failed)?;
    suits(integration, vue::asks_before_capture()).map_err(failed)?;
    let rules = Arc::new(Rules::new(integration, hosts, root, generated).map_err(failed)?);
    if !rules.navigation(&url) {
        return Err(failed("adresse de la page hors de l'origine de l'intégration".into()));
    }
    restore(app);
    let page = SHELL.reserve(integration, behaviour.clone())?;

    let key = integration.key;
    let spec = vue::Spec {
        url,
        // La part de la coque, puis celle de l'intégration.
        script: format!("{}\n{bridge}", include_str!("coque/page.js")),
        rules,
        accepted: Box::new(move |app, message| {
            received(key, true);
            if message.genre == SHELL_GENRE {
                match message.contenu.as_str() {
                    FULLSCREEN_ON => enter_fullscreen(app, key),
                    FULLSCREEN_OFF if SHELL.full() == Some(key) => leave_fullscreen(app, false, "demande de la page"),
                    FULLSCREEN_OFF => {}
                    end => give_back(app, key, end),
                }
            } else if message.genre == REFRESH_GENRE {
                source::refresh(app, key);
            } else {
                behaviour.message(app, message);
            }
        }),
        refused: Box::new(move || received(key, false)),
        gone: Box::new(move |app, why| {
            tracing::warn!("coque : onglet «\u{a0}{key}\u{a0}»\u{a0}: {why}");
            close_page(app, key, page);
        }),
        top: SHELL.0.lock().unwrap().top,
    };
    let (done, built) = std::sync::mpsc::channel();
    let handle = app.clone();
    let posted = app.run_on_main_thread(move || {
        let _ = done.send(vue::build(&handle, spec));
    });
    let result = match posted {
        Ok(()) => match built.recv_timeout(BUILDING) {
            Ok(result) => result,
            Err(_) => Err(anyhow::anyhow!("la vue de l'onglet ne s'est pas ouverte")),
        },
        Err(error) => Err(error.into()),
    };
    if let Err(error) = result {
        SHELL.fail(key, format!("L’onglet ne s’est pas ouvert\u{a0}: {error:#}"));
        let _ = app.run_on_main_thread(move || vue::destroy(key));
        emit(app);
        return Err(OpenError::Failed(error));
    }
    listen(app);
    SHELL.bring(key);
    apply(app, "onglet ouvert");
    Ok(())
}

/// Ce que le chat reçoit pendant qu'un onglet le recouvre, et qui change les
/// onglets. La coque écoute les événements du chat, sans une ligne chez lui :
///
/// - une notification cliquée, ou un lien de l'app vers un salon, ouvre son
///   canal : le chat revient devant d'abord ;
/// - la session se ferme (déconnexion, session perdue) : les pages se ferment,
///   leurs intégrations finissent. Pas de page, ni de micro, sans session.
fn listen(app: &AppHandle) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let handle = app.clone();
        app.listen_any(OPEN_ROOM, move |_| {
            if SHELL.covered() {
                tracing::info!("coque : un canal s'ouvre, le chat revient devant");
                show_chat(&handle);
            }
        });
        let handle = app.clone();
        app.listen_any(SESSION, move |event| {
            if session_ended(event.payload()) {
                ENDED.fetch_add(1, Ordering::SeqCst);
                for key in SHELL.loaded() {
                    request_close(&handle, key, Close::Page, "session fermée");
                }
            }
        });
    });
}

/// L'état de session envoyé au chat dit-il qu'il n'y a plus de session ?
/// Connexion en cours et déverrouillage ne ferment rien : la session est là.
fn session_ended(payload: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(payload).is_ok_and(|state| state["kind"] == "loggedOut")
}

/// La page de l'onglet devant rend le focus à la barre : il revient à la vue
/// du chat, et la barre le pose sur son dernier bouton (`debut`, Maj+Tab) ou
/// sur son premier (`fin`, Tab). La page ne dit que par quel bout elle sort.
fn give_back(app: &AppHandle, key: &'static str, end: &str) {
    if !SHELL.gives_back(key) {
        return;
    }
    focus_chat(app);
    let _ = app.emit(FOCUS_EVENT, end);
}

/// La page de l'onglet devant demande tout l'écran. La coque ne vérifie pas que la personne
/// l'a voulu : voir `Integration::fullscreen`.
fn enter_fullscreen(app: &AppHandle, key: &'static str) {
    if !SHELL.enter_full(key) {
        return;
    }
    tracing::info!("coque : plein écran pour l'onglet «\u{a0}{key}\u{a0}»");
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        ecran::enter(&handle);
        layout(&handle, "plein écran");
        vue::focus(key);
    });
    tell_fullscreen(app, key, true);
    emit(app);
}

/// Rend la fenêtre et la barre telles qu'elles étaient. Tout ce qui met autre
/// chose devant, ou ferme l'onglet, passe d'abord par ici (`only_if_gone`) :
/// jamais de plein écran sans la page qui sait en sortir.
fn leave_fullscreen(app: &AppHandle, only_if_gone: bool, why: &str) {
    let Some(key) = SHELL.leave_full(only_if_gone) else { return };
    tracing::info!("coque : fin du plein écran de l'onglet «\u{a0}{key}\u{a0}» ({why})");
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        ecran::leave(&handle);
        layout(&handle, "fin du plein écran");
        if SHELL.front_view() == Some(key) {
            vue::focus(key);
        }
    });
    tell_fullscreen(app, key, false);
    emit(app);
}

/// La page vient de se charger, ou de se recharger : elle ne sait plus ni si elle a
/// tout l'écran, ni la taille du texte, ni si elle est devant. On les lui redit, sinon
/// Échap ne la sortirait plus du plein écran. Sur le fil principal.
pub fn page_ready(app: &AppHandle, key: &'static str) {
    tell_fullscreen(app, key, SHELL.full() == Some(key));
    if let Some(front) = SHELL.front_anew(key) {
        run(key, &front_told(front));
    }
    // WebView2 peut aussi changer la taille d'une page en la chargeant.
    zoom_page(key, chat_zoom());
    offer_fullscreen(key);
}

/// Propose tout l'écran à la page ouverte au lancement (`lancement.rs`). À elle de le
/// demander, comme sur un geste : elle seule sait qu'elle marche, et que sa touche pour en
/// sortir répond. Sur le fil principal.
fn offer_fullscreen(key: &'static str) {
    if SHELL.take_offer(key) {
        tracing::info!("coque : plein écran proposé à l'onglet «\u{a0}{key}\u{a0}», ouvert au lancement");
        run(key, "window.dispatchEvent(new CustomEvent('alpaga-au-lancement'))");
    }
}

/// Taille du texte du chat : celle qu'une page d'onglet prend en s'ouvrant.
pub fn chat_zoom() -> f64 {
    SHELL.0.lock().unwrap().zoom
}

/// Le chat a changé de taille du texte (`zoom`, 1 pour 100 %) : la page de chaque
/// onglet prend la même. Il n'y a qu'une valeur, celle du chat. Sur le fil principal.
///
/// La barre grandit avec le chat, et sa page redit alors où elle finit
/// ([`coque_placer`]) : les vues se replacent sous elle.
pub fn zoomed(zoom: f64) {
    for key in SHELL.zoomed(zoom) {
        if zoom_page(key, zoom) {
            tracing::info!("coque : page de l'onglet «\u{a0}{key}\u{a0}» à {:.0} %, comme le chat", zoom * 100.0);
        }
    }
}

/// Règle la taille du texte d'une page, puis la lui dit : WebKit ne lui donne aucun autre
/// moyen de la connaître. Faux si la vue ne l'a pas prise : la page n'en sait alors rien.
fn zoom_page(key: &'static str, zoom: f64) -> bool {
    let set = vue::zoom(key, zoom);
    if set {
        run(key, &zoom_told(zoom));
    }
    set
}

/// Ce qui dit à une page la taille de son texte, 1 pour 100 %.
fn zoom_told(zoom: f64) -> String {
    format!("window.dispatchEvent(new CustomEvent('alpaga-taille-du-texte', {{ detail: {zoom} }}))")
}

/// Dit aux pages que cela concerne qu'elles passent devant, ou n'y sont plus. Sur le fil
/// principal : dans l'ordre des changements.
fn tell_front() {
    for (key, front) in SHELL.front_changes() {
        run(key, &front_told(front));
    }
}

/// Ce qui dit à une page si son onglet est devant. Hors champ, elle reste visible pour
/// WebKit ([`frame`]) : rien d'autre ne le lui dit.
fn front_told(front: bool) -> String {
    format!("window.dispatchEvent(new CustomEvent('alpaga-devant', {{ detail: {front} }}))")
}

/// Dit à la page si elle a tout l'écran (`page.js`).
fn tell_fullscreen(app: &AppHandle, key: &'static str, on: bool) {
    eval(app, key, format!("window.dispatchEvent(new CustomEvent('alpaga-plein-ecran', {{ detail: {on} }}))"));
}

/// Ce qu'une intégration annonce d'elle-même. L'onglet le dit en texte. Aucune n'annonce encore rien.
#[allow(dead_code)]
pub fn status(app: &AppHandle, key: &str, status: Status) {
    let before = SHELL.state();
    SHELL.note(key, status);
    if SHELL.state() != before {
        emit(app);
    }
}

/// Exécute un script dans la page de l'onglet de cette intégration. Faux si
/// elle n'est plus là.
pub fn eval(app: &AppHandle, key: &'static str, script: String) -> bool {
    if !SHELL.is_loaded(key) {
        return false;
    }
    app.run_on_main_thread(move || run(key, &script)).is_ok()
}

/// Le seul passage vers la page d'un onglet. Sur le fil principal.
fn run(key: &str, script: &str) {
    vue::eval(key, &once_loaded(script));
}

/// Ce script, joué quand la page a fini de charger : tout de suite, ou à son `load`.
/// WebKit annonce une page finie avant que son module écoute, et ce qu'on lui dirait
/// alors se perdrait. Tous les scripts attendent de même, donc dans l'ordre. Une page
/// remplacée avant son `load` emporte les siens : aucun n'est joué deux fois.
fn once_loaded(script: &str) -> String {
    format!(
        "(() => {{ const run = () => {{ {script} }}; \
         if (document.readyState === 'complete') run(); \
         else window.addEventListener('load', run, {{ once: true }}); }})()"
    )
}

/// Ferme un onglet. Sa page, si elle est chargée, a le délai de sa déclaration
/// pour finir, deux secondes au plus, puis sa vue est détruite.
pub fn request_close(app: &AppHandle, key: &str, how: Close, why: &str) {
    if how == Close::Tab && SHELL.pin(key, false) {
        epingles::set(app, key, false);
    }
    // Un onglet vide n'a rien à finir.
    if how != Close::Page && SHELL.remove(key) {
        tracing::info!("coque : onglet «\u{a0}{key}\u{a0}» fermé ({why})");
        apply(app, "onglet fermé");
        return;
    }
    let (behaviour, key, page, delay) = {
        let mut inner = SHELL.0.lock().unwrap();
        let Some(tab) = inner.tabs.iter_mut().find(|tab| tab.key() == key && tab.loaded) else { return };
        let leaves = how != Close::Page;
        if let Some(already) = tab.closing {
            // Déjà en train de finir : on retient seulement si l'onglet s'en va.
            tab.closing = Some(already || leaves);
            return;
        }
        tab.closing = Some(leaves);
        (tab.behaviour.clone(), tab.key(), tab.page, tab.integration.closing.min(MAX_CLOSING))
    };
    tracing::info!("coque : fermeture de l'onglet «\u{a0}{key}\u{a0}» demandée ({why})");
    source::abandon(key);
    leave_fullscreen(app, true, why);
    let _ = app.run_on_main_thread(tell_front);
    emit(app);
    behaviour.closing(app, why);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(delay).await;
        close_page(&app, key, page);
    });
}

/// La page de l'onglet de cette intégration a fini : sa vue est détruite. La
/// destruction attend le prochain tour de la boucle : on peut être ici dans un
/// appel venu de la vue elle-même. Épinglé, l'onglet reste, vide.
pub fn close(app: &AppHandle, key: &str) {
    finished(app, SHELL.finish(key));
}

/// Comme [`close`], pour cette page et elle seule. Un délai ou un rappel de la
/// vue peut arriver après sa fin : l'onglet, rouvert entre-temps, en a une autre.
fn close_page(app: &AppHandle, key: &str, page: u64) {
    finished(app, SHELL.finish_page(key, page));
}

fn finished(app: &AppHandle, finished: Option<Finished>) {
    let Some(Finished { behaviour, key, told }) = finished else { return };
    source::abandon(key);
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = handle.run_on_main_thread(move || {
            vue::destroy(key);
            tracing::info!("coque : vue de l'onglet «\u{a0}{key}\u{a0}» détruite ({told})");
        });
    });
    apply(app, "page fermée");
    behaviour.closed(app);
}

/// Un message de la page arrivé au canal, accepté ou refusé. La coque les
/// compte, et dit ses refus une fois par rafale, les trois nombres sur une
/// ligne.
fn received(key: &'static str, accepted: bool) {
    {
        let mut inner = SHELL.0.lock().unwrap();
        let Some(tab) = inner.tabs.iter_mut().find(|tab| tab.key() == key) else { return };
        tab.received += 1;
        if accepted {
            return;
        }
        tab.refused += 1;
        if tab.counting {
            return;
        }
        tab.counting = true;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut inner = SHELL.0.lock().unwrap();
        if let Some(tab) = inner.tabs.iter_mut().find(|tab| tab.key() == key) {
            tab.counting = false;
            tracing::warn!(
                "coque : canal de l'onglet «\u{a0}{key}\u{a0}»\u{a0}: {}",
                counts(tab.received, tab.refused)
            );
        }
    });
}

/// Met un onglet devant, par son identifiant ; « chat » pour le chat.
pub fn activate(app: &AppHandle, id: &str) {
    if SHELL.bring(id) {
        apply(app, "onglet activé");
    }
}

pub fn show_chat(app: &AppHandle) {
    activate(app, CHAT);
}

/// Début de l'identifiant des entrées de menu qui ouvrent une intégration sans
/// contexte : « tab-open- » suivi de sa clé.
pub(crate) const OPEN_MENU: &str = "tab-open-";

/// « Ouvrir … », dans le menu : met son onglet devant, ou l'ouvre, comme
/// l'action de son état vide.
fn open_alone(app: &AppHandle, key: &str, dark: bool) {
    let known = registre::all().into_iter().find(|(integration, _)| integration.key == key && integration.opens_alone);
    let Some((integration, behaviour)) = known else { return };
    if reglage::current(app).require(key).is_err() {
        return;
    }
    restore(app);
    if SHELL.is_loaded(key) {
        activate(app, key);
        return;
    }
    if SHELL.add_empty(integration, behaviour.clone(), false) {
        emit(app);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move { act_or_show(&app, integration.key, behaviour, dark).await });
}

/// Ouvre la page d'un onglet vide. Sinon il passe devant, avec de quoi réessayer. Vrai si elle
/// s'est ouverte.
async fn act_or_show(app: &AppHandle, key: &'static str, behaviour: Arc<dyn Behaviour>, dark: bool) -> bool {
    let done = act(app, key, behaviour, OPEN_ACTION.to_owned(), dark).await;
    if let Err(error) = &done {
        tracing::warn!("coque : onglet «\u{a0}{key}\u{a0}» non ouvert : {error}");
        activate(app, key);
    }
    done.is_ok()
}

/// L'action d'une intégration, qui peut ouvrir sa page. Si la session du chat se ferme
/// entre-temps, la page n'arrive pas derrière l'écran de connexion : elle se referme.
async fn act(
    app: &AppHandle,
    key: &'static str,
    behaviour: Arc<dyn Behaviour>,
    action: String,
    dark: bool,
) -> Result<Followup, String> {
    listen(app);
    let before = ENDED.load(Ordering::SeqCst);
    let done = behaviour.act(app, action, dark).await;
    if ENDED.load(Ordering::SeqCst) != before {
        request_close(app, key, Close::Page, "session fermée pendant l'ouverture");
    }
    done
}

/// Un choix du menu de l'app, ou sous Windows la touche qui le vaut
/// (`touches.rs`), actif même quand le focus est dans la page d'un onglet :
/// onglet suivant ou précédent, aller à l'onglet n, fermer l'onglet.
pub fn menu(app: &AppHandle, id: &str) {
    if gate(app).is_err() {
        return;
    }
    let target = match id {
        "tab-next" => SHELL.step(true),
        "tab-previous" => SHELL.step(false),
        "tab-close" => {
            let front = SHELL.0.lock().unwrap().active;
            if let Some(key) = front {
                request_close(app, key, Close::Tab, "menu");
            }
            None
        }
        other if other.starts_with(OPEN_MENU) => {
            open_alone(app, &other[OPEN_MENU.len()..], false);
            None
        }
        other => other.strip_prefix("tab-").and_then(|rank| rank.parse().ok()).and_then(|rank| SHELL.at(rank)),
    };
    if let Some(id) = target {
        activate(app, id);
    }
}

/// Place les vues et donne le focus selon l'onglet devant, puis prévient la barre.
fn apply(app: &AppHandle, why: &'static str) {
    COVERED.store(SHELL.covered(), Ordering::Relaxed);
    leave_fullscreen(app, true, why);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        layout(&handle, why);
        let front = SHELL.front_view();
        tell_front();
        // Hors champ, la page d'un onglet sort aussi de l'arbre d'accessibilité.
        for key in SHELL.loaded() {
            match vue::set_accessible(key, front == Some(key)) {
                Some(hidden) => tracing::info!(
                    "coque : page de l'onglet «\u{a0}{key}\u{a0}» {} l'accessibilité",
                    if hidden { "retirée de" } else { "remise dans" }
                ),
                None => tracing::warn!("coque : accessibilité de la page de l'onglet «\u{a0}{key}\u{a0}» non réglée"),
            }
        }
        match front {
            Some(key) => {
                let given = vue::focus(key);
                tracing::info!("coque : focus {} à la page de l'onglet", if given { "donné" } else { "non donné" });
            }
            // Le chat, ou l'état vide d'un onglet, que la barre dessine dans la page du chat.
            None => focus_chat(&handle),
        }
    });
    emit(app);
}

fn focus_chat(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    // Au téléphone, Tauri ne donne pas le focus à une vue ; la coque n'y ouvre pas d'onglet.
    #[cfg(desktop)]
    let given = AsRef::<tauri::Webview>::as_ref(&window).set_focus().is_ok();
    #[cfg(mobile)]
    let given = window.is_focused().unwrap_or(false);
    tracing::info!("coque : focus {} au chat", if given { "rendu" } else { "non rendu" });
}

/// Replace les vues des onglets : au changement d'onglet, de taille de
/// fenêtre, ou de hauteur de la barre. Sur le fil principal.
pub fn layout(app: &AppHandle, why: &str) {
    let loaded = SHELL.loaded();
    if loaded.is_empty() {
        return;
    }
    let front = SHELL.front_view();
    // En plein écran, la page passe par-dessus la barre.
    let top = if SHELL.full().is_some() { 0.0 } else { SHELL.0.lock().unwrap().top };
    let Some(window) = app.get_webview_window("main") else { return };
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else { return };
    let size = size.to_logical::<f64>(scale);
    for key in loaded {
        let (x, y, width, height) = frame((size.width, size.height), top, front == Some(key));
        let placed = vue::place(key, x, y, width, height);
        tracing::info!(
            "coque : vue de l'onglet «\u{a0}{key}\u{a0}» {} à x={x:.0} y={y:.0}, {width:.0}×{height:.0} points, fenêtre {:.0}×{:.0} ({why})",
            if placed { "posée" } else { "non posée" },
            size.width,
            size.height,
        );
    }
}

/// Fenêtre du chat : la fermer ferme les pages des onglets (« fenêtre fermée,
/// micro fermé ») ; la redimensionner replace leurs vues.
pub fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if window.label() != "main" {
        return;
    }
    match event {
        tauri::WindowEvent::CloseRequested { .. } => {
            for key in SHELL.loaded() {
                request_close(window.app_handle(), key, Close::Page, "fenêtre fermée");
            }
        }
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. } => {
            layout(window.app_handle(), "fenêtre redimensionnée");
        }
        // Sous Windows, le focus revient toujours au chat quand la fenêtre le
        // reprend. S'il était dans la page de l'onglet, on l'y remet, après lui.
        tauri::WindowEvent::Focused(true) => {
            if let Some(key) = SHELL.front_view().filter(|key| vue::had_focus(key)) {
                let app = window.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let _ = app.run_on_main_thread(move || {
                        vue::focus(key);
                    });
                });
            }
        }
        _ => {}
    }
}

/// On quitte l'app : les vues des onglets sont détruites tout de suite, puis
/// chaque intégration a son dernier geste. Sur le fil principal.
pub fn on_exit(app: &AppHandle) {
    if SHELL.leave_full(false).is_some() {
        ecran::leave(app);
        // À la sortie, les greffons passent avant nous : la fenêtre vient d'être
        // retenue à la taille de l'écran. Elle a repris la sienne : on la retient.
        #[cfg(desktop)]
        crate::window_state::save(app);
    }
    vue::destroy_all();
    let leaving: Vec<(&'static str, Arc<dyn Behaviour>)> = {
        let mut inner = SHELL.0.lock().unwrap();
        inner.active = None;
        let mut leaving = Vec::new();
        for tab in inner.tabs.iter_mut().filter(|tab| tab.loaded) {
            tab.loaded = false;
            leaving.push((tab.key(), tab.behaviour.clone()));
        }
        leaving
    };
    for (key, behaviour) in leaving {
        tracing::info!("coque : on quitte avec la page de l'onglet «\u{a0}{key}\u{a0}» ouverte");
        source::abandon(key);
        behaviour.exit(app);
    }
}

/// Une intégration vient d'être éteinte : son onglet s'en va, sa page finit.
/// Son épingle reste gardée.
fn switched_off(app: &AppHandle, key: &str) {
    request_close(app, key, Close::Hide, "réglage éteint");
    emit(app);
}

/// Une intégration vient d'être allumée : son onglet épinglé revient, vide. Une
/// intégration qui s'ouvre seule a son onglet dans tous les cas : sans lui, rien
/// ne dirait où elle est. Le chat reste devant.
fn switched_on(app: &AppHandle, key: &str) {
    restore(app);
    let known = registre::all().into_iter().find(|(integration, _)| integration.key == key);
    if let Some((integration, behaviour)) = known
        && SHELL.add_empty(integration, behaviour, epingles::current(app).contains(key))
    {
        tracing::info!("coque : onglet «\u{a0}{key}\u{a0}» arrivé, vide");
    }
    emit(app);
}

/// Relit auprès de chaque intégration ce que son onglet vide propose.
async fn refresh(app: &AppHandle) {
    let empties: Vec<(&'static str, Arc<dyn Behaviour>)> = {
        let inner = SHELL.0.lock().unwrap();
        inner.tabs.iter().filter(|tab| !tab.loaded).map(|tab| (tab.key(), tab.behaviour.clone())).collect()
    };
    for (key, behaviour) in empties {
        let empty = behaviour.empty(app).await;
        let mut inner = SHELL.0.lock().unwrap();
        if let Some(tab) = inner.tabs.iter_mut().find(|tab| tab.key() == key && !tab.loaded) {
            tab.empty = empty;
        }
    }
}

/// Une vue d'onglet peut-elle exister sur cette plateforme ?
pub const AVAILABLE: bool = vue::AVAILABLE;

// ------------------------------------------------------------- commandes
//
// Toutes refusent tant qu'aucune intégration du registre n'est allumée, sauf
// `coque_reglages`, qui rend alors les cases qui existent.

fn gate(app: &AppHandle) -> Result<(), String> {
    reglage::current(app).require_any(&registre::all())
}

/// Les cases des réglages, une par intégration que ce poste peut voir. Aucune
/// là où un onglet ne peut pas exister. `secrets` : dire aussi quel secret chacune
/// attend. Au lancement, la page ne le demande pas : le trousseau n'est pas dérangé.
#[tauri::command]
pub async fn coque_reglages(app: AppHandle, secrets: Option<bool>) -> Vec<SettingBox> {
    // La page appelle au lancement, puis après chaque réglage : la session du chat est
    // suivie dès qu'une intégration de ce poste a pu garder un secret.
    source::watch(&app);
    lancement::follow(&app);
    let without = boxes(&app);
    if secrets != Some(true) {
        return without;
    }
    let mut boxes = without.clone();
    // Le trousseau peut attendre une réponse de la personne : pas sur un fil du chat.
    let read = tauri::async_runtime::spawn_blocking(move || {
        // Éteinte, elle n'a rien à lui demander : on dit seulement s'il en reste quelque chose.
        for one in &mut boxes {
            one.secret = source::secret(&app, one.cle, one.actif);
        }
        boxes
    });
    read.await.unwrap_or(without)
}

fn boxes(app: &AppHandle) -> Vec<SettingBox> {
    if !AVAILABLE {
        return Vec::new();
    }
    reglage::current(app).boxes(registre::all().iter().map(|(integration, _)| *integration))
}

/// Règle une intégration : l'allume ou l'éteint, ou garde le secret saisi (vide :
/// l'efface). `pour` : le serveur affiché à la saisie. Le secret ne fait que passer :
/// rien ne le rend, rien ne le note.
#[tauri::command]
pub async fn coque_regler(
    app: AppHandle,
    cle: String,
    actif: Option<bool>,
    secret: Option<String>,
    pour: Option<String>,
) -> Result<(), String> {
    if !boxes(&app).iter().any(|one| one.cle == cle) {
        return Err("Cette fonction n’existe pas sur ce poste.".into());
    }
    let lost = "Alpaga n’a pas pu enregistrer ce réglage.";
    if let Some(secret) = secret {
        // Éteinte, elle ne reçoit pas de secret, mais le sien s'efface.
        if !secret.trim().is_empty() {
            reglage::current(&app).require(&cle)?;
        }
        let (app, cle) = (app.clone(), cle.clone());
        let kept = tauri::async_runtime::spawn_blocking(move || source::keep(&app, &cle, &secret, pour.as_deref()));
        kept.await.map_err(|_| lost)??;
    }
    let Some(actif) = actif else { return Ok(()) };
    // Allumer ou éteindre touche aux vues : sur le fil principal.
    let (done, wait) = tokio::sync::oneshot::channel();
    app.clone().run_on_main_thread(move || drop(done.send(switch(&app, &cle, actif)))).map_err(|_| lost)?;
    wait.await.map_err(|_| lost)?
}

/// Allume ou éteint une intégration. Éteinte, son onglet se ferme.
fn switch(app: &AppHandle, key: &str, on: bool) -> Result<(), String> {
    reglage::set(app, key, on)?;
    if on {
        switched_on(app, key);
    } else {
        switched_off(app, key);
    }
    Ok(())
}

/// Le bouton « Ouvrir » des réglages : comme l'entrée du menu, qui n'existe pas
/// partout. `sombre` : le thème du chat.
#[tauri::command]
pub fn coque_ouvrir(app: AppHandle, cle: String, sombre: bool) -> Result<(), String> {
    gate(&app)?;
    reglage::current(&app).require(&cle)?;
    open_alone(&app, &cle, sombre);
    Ok(())
}

/// L'état des onglets. Au premier appel du lancement, les onglets épinglés
/// reviennent, vides ; à chaque appel, leur état vide est relu.
#[tauri::command]
pub async fn coque_etat(app: AppHandle) -> Result<ShellState, String> {
    gate(&app)?;
    let before = SHELL.state();
    restore(&app);
    refresh(&app).await;
    // Des onglets épinglés sont revenus, ou leur état vide a changé : la barre et
    // le menu le suivent.
    let state = SHELL.state();
    if state != before {
        emit(&app);
    }
    Ok(state)
}

/// La barre d'onglets donne son bas (`haut`) et la hauteur de sa page, dans les
/// unités de la page.
#[tauri::command]
pub fn coque_placer(app: AppHandle, haut: f64, page: f64) -> Result<(), String> {
    gate(&app)?;
    let Some(window) = app.get_webview_window("main") else { return Ok(()) };
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else { return Ok(()) };
    let Some(top) = top_in_points(haut, page, size.to_logical::<f64>(scale).height) else { return Ok(()) };
    {
        let mut inner = SHELL.0.lock().unwrap();
        if (inner.top - top).abs() < 0.5 {
            return Ok(());
        }
        inner.top = top;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || layout(&handle, "barre mesurée"));
    Ok(())
}

#[tauri::command]
pub fn coque_activer(app: AppHandle, onglet: String) -> Result<(), String> {
    gate(&app)?;
    activate(&app, &onglet);
    Ok(())
}

/// La touche Tab, depuis la barre : le focus entre dans la page de l'onglet devant.
#[tauri::command]
pub fn coque_entrer(app: AppHandle) -> Result<(), String> {
    gate(&app)?;
    let Some(key) = SHELL.front_view() else { return Ok(()) };
    let _ = app.run_on_main_thread(move || {
        let given = vue::focus(key);
        tracing::info!(
            "coque : focus {} à la page de l'onglet (touche Tab)",
            if given { "donné" } else { "non donné" }
        );
    });
    Ok(())
}

/// Le bouton de fermeture d'un onglet : son intégration finit, puis il s'en
/// va, et son épingle avec lui.
#[tauri::command]
pub fn coque_fermer(app: AppHandle, onglet: String) -> Result<(), String> {
    gate(&app)?;
    request_close(&app, &onglet, Close::Tab, "onglet fermé");
    Ok(())
}

/// Épingle ou désépingle un onglet : épinglé, il revient au lancement suivant, vide.
#[tauri::command]
pub fn coque_epingler(app: AppHandle, onglet: String, epingle: bool) -> Result<(), String> {
    gate(&app)?;
    if SHELL.pin(&onglet, epingle) {
        epingles::set(&app, &onglet, epingle);
        emit(&app);
    }
    Ok(())
}

/// Une action de l'état vide d'un onglet. `sombre` : le thème du chat.
#[tauri::command]
pub async fn coque_agir(app: AppHandle, onglet: String, action: String, sombre: bool) -> Result<Followup, String> {
    gate(&app)?;
    let empty = {
        let inner = SHELL.0.lock().unwrap();
        inner.tabs.iter().find(|tab| tab.key() == onglet && !tab.loaded).map(|tab| (tab.key(), tab.behaviour.clone()))
    };
    let Some((key, behaviour)) = empty else { return Err("Cet onglet n’attend pas d’action.".into()) };
    act(&app, key, behaviour, action, sombre).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sous la barre quand l'onglet est devant ; hors de la fenêtre, à la même
    /// taille, quand un autre l'est.
    #[test]
    fn la_vue_est_sous_la_barre_ou_hors_de_la_fenetre() {
        assert_eq!(frame((1280.0, 800.0), 40.0, true), (0.0, 40.0, 1280.0, 760.0));
        let (x, y, width, height) = frame((1280.0, 800.0), 40.0, false);
        assert!(x >= 1280.0);
        assert_eq!((y, width, height), (40.0, 1280.0, 760.0));
        // Fenêtre plus basse que la barre, ou mesures absurdes : jamais de taille négative.
        assert_eq!(frame((960.0, 30.0), 40.0, true), (0.0, 30.0, 960.0, 0.0));
        assert_eq!(frame((-1.0, -1.0), -5.0, true), (0.0, 0.0, 0.0, 0.0));
    }

    /// Seule la fin de la session ferme les pages.
    #[test]
    fn seule_la_fin_de_la_session_ferme_les_pages() {
        assert!(session_ended(r#"{"kind":"loggedOut","error":null,"kept":false}"#));
        for payload in [
            r#"{"kind":"loading"}"#,
            r#"{"kind":"loggingIn","homeserver":"exemple.fr","url":null}"#,
            r#"{"kind":"syncing","userId":"x"}"#,
            r#"{"kind":"needsRecovery","userId":"x","error":null}"#,
            r#"{"kind":"ready","userId":"x"}"#,
            r#""loggedOut""#,
            "pas du json",
            "",
        ] {
            assert!(!session_ended(payload), "{payload}");
        }
        // La forme que le moteur envoie vraiment.
        let sent =
            serde_json::to_string(&crate::model::SessionState::LoggedOut { error: None, kept: false, notice: None });
        assert!(session_ended(&sent.unwrap()));
    }

    /// Texte agrandi à 200 % : la barre mesure 40 unités de page sur 400, dans
    /// une fenêtre de 800 points, donc 80 points.
    #[test]
    fn la_barre_se_mesure_dans_les_unites_de_la_page() {
        assert_eq!(top_in_points(40.0, 800.0, 800.0), Some(40.0));
        assert_eq!(top_in_points(40.0, 400.0, 800.0), Some(80.0));
        for (top, page) in [(-1.0, 800.0), (40.0, 0.0), (900.0, 800.0), (f64::NAN, 800.0), (40.0, f64::INFINITY)] {
            assert_eq!(top_in_points(top, page, 800.0), None);
        }
    }
}
