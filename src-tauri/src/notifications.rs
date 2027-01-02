//! Notifications système : une bannière (avec son) pour ce qui vous concerne,
//! selon les règles de notification du compte Tchap ; pastille des messages en
//! attente ; icône près de l'horloge (Windows) ou dans la barre des menus (Mac)
//! pour rouvrir ou quitter Alpaga, qui reste ouvert fenêtre fermée.

#[cfg(any(all(target_os = "macos", not(sans_tauri)), test))]
use std::collections::HashMap;
#[cfg(target_os = "android")]
use std::sync::atomic::AtomicI32;
use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use matrix_sdk::{
    Room,
    deserialized_responses::RawAnySyncOrStrippedTimelineEvent,
    ruma::{
        UserId,
        events::{
            AnyStrippedStateEvent, AnySyncMessageLikeEvent, AnySyncTimelineEvent, SyncMessageLikeEvent,
            room::{
                encrypted::Relation as EncryptedRelation,
                member::MembershipState,
                message::{MessageType, Relation},
            },
        },
        push::{Action, PredefinedOverrideRuleId, RuleKind},
        serde::Raw,
    },
    sync::Notification,
};
use serde::{Deserialize, Serialize};
#[cfg(not(sans_tauri))]
use tauri::{AppHandle, Emitter, Manager};
#[cfg(all(desktop, not(sans_tauri)))]
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
};
#[cfg(not(sans_tauri))]
use tauri_plugin_notification::NotificationExt;

use crate::heures::{self, NotifyHours};
#[cfg(all(desktop, not(sans_tauri)))]
use crate::icons;
#[cfg(not(sans_tauri))]
use crate::matrix::OpenRoom;
use crate::matrix::{followed, room_mentions, unmarked::unmarked};
use crate::model::{NotifyMode, RoomsUpdate};
use crate::sound;
// Caractères invisibles et contrôles du sens d'écriture : une seule liste (#448).
use crate::texte::{invisible, is_direction_control};

#[cfg(desktop)]
const TRAY: &str = "main";
/// Un message envoyé juste avant le lancement mérite encore sa bannière.
const BEFORE_START_MS: u64 = 60_000;
/// Au-delà (sortie de veille, reconnexion), la pastille suffit.
const MAX_AGE_MS: u64 = 10 * 60_000;
/// iPhone, réveil en arrière-plan : les messages du dernier jour sont signalés.
const CATCH_UP_MAX_MS: u64 = 24 * 60 * 60_000;
/// Les invitations reçues pendant la première synchronisation sont anciennes.
const INVITE_GRACE: Duration = Duration::from_secs(15);
/// Android : une notification n'est retirée que d'après une liste des salons
/// calculée au moins ce temps après son affichage (#491). Une liste plus
/// ancienne peut dater d'avant le message, et dire lu un salon qui ne l'est
/// plus. Le moteur recalcule la liste une fois ce temps passé (`matrix.rs`).
pub const SETTLE: Duration = Duration::from_secs(2);
/// Android ne garde pas plus de notifications affichées par app.
#[cfg(any(target_os = "android", test))]
const MAX_DISPLAYED: usize = 50;

#[cfg(target_os = "macos")]
const SOUND: &str = "NSUserNotificationDefaultSoundName";
/// Linux : aucun son n'est demandé au bureau, qui ne le joue pas toujours ; la
/// page joue celui qui est réglé (#993, `sound.rs`).
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const SOUND: &str = "Default";

/// Réglages des notifications, propres à cet ordinateur.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationPrefs {
    /// Bannières pour les messages privés, les mentions et les mots-clés.
    pub enabled: bool,
    pub sound: bool,
    /// Texte du message dans la bannière ; sinon, seulement son auteur.
    pub preview: bool,
    /// Ce que compte la pastille de l'app (#358). Absent d'un fichier de
    /// réglages d'avant #358 : la pastille reste comme elle était.
    #[serde(default = "BadgeCount::before_358")]
    pub badge: BadgeCount,
    /// Linux (#993) : volume du son des bannières, de 0 à 100.
    #[serde(deserialize_with = "volume_up_to_100")]
    pub volume: u8,
    /// « Me prévenir seulement à ces heures » (#1813) ; rien : jamais réglé.
    #[serde(deserialize_with = "heures::readable", skip_serializing_if = "Option::is_none")]
    pub hours: Option<NotifyHours>,
}

/// Le volume lu dans le fichier des réglages ou reçu de la page : au-delà de
/// 100, 100. Un nombre trop grand ne fait pas perdre les autres réglages.
fn volume_up_to_100<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    u64::deserialize(deserializer).map(|volume| volume.min(100) as u8)
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            sound: true,
            preview: true,
            badge: BadgeCount::All,
            volume: sound::DEFAULT_VOLUME,
            hours: None,
        }
    }
}

impl NotificationPrefs {
    /// Ce que la page reçoit pour jouer le son d'une bannière (#993).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn cue(self, custom: Option<&sound::Chosen>) -> sound::Cue {
        sound::Cue { volume: self.volume, custom: custom.map(|chosen| chosen.mime.clone()) }
    }
}

/// Les réglages tels que la page les montre : avec le son choisi, qui ne
/// change que par ses propres commandes (#993). La page renvoie ces réglages
/// en entier ; le son choisi qu'elle y laisse est ignoré.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefsView {
    #[serde(flatten)]
    pub prefs: NotificationPrefs,
    pub custom_sound: Option<sound::Chosen>,
    /// Alpaga joue lui-même le son des bannières (Linux) : la page montre son
    /// volume et le son choisi. Ailleurs, c'est le son du système.
    pub own_sound: bool,
}

/// Une erreur de fichier, montrée sans son chemin, qui contient le nom de la
/// session : le détail va dans le journal.
fn hidden_path(error: anyhow::Error, shown: &str) -> anyhow::Error {
    tracing::warn!("{shown} {error:#}");
    anyhow::anyhow!("{shown}")
}

/// Un son choisi dont le fichier manque (effacé à la main, réglages restaurés
/// sans lui, écriture interrompue) est oublié, avec une trace : sinon, plus
/// aucune bannière ne sonnerait. Vrai s'il a été oublié.
fn forget_missing_sound(saved: &mut Saved, dir: Option<&std::path::Path>) -> bool {
    if saved.custom_sound.is_none() || dir.is_some_and(sound::present) {
        return false;
    }
    tracing::warn!("son choisi introuvable dans les réglages : retour au son d'Alpaga");
    saved.custom_sound = None;
    true
}

/// Ce que compte la pastille de l'app (#358).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BadgeCount {
    /// Les mentions et les messages privés seulement : la pastille d'avant
    /// #358, sans rien pour les autres non-lus.
    Mentions,
    /// Tous les non-lus, par défaut : le nombre des mentions et des messages
    /// privés, et un point quand il ne reste que d'autres messages non lus.
    All,
}

impl BadgeCount {
    /// Pour un fichier de réglages d'avant #358.
    fn before_358() -> Self {
        Self::Mentions
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    notifications: NotificationPrefs,
    /// Windows : explication donnée la première fois que la fenêtre est fermée.
    close_hint_shown: bool,
    /// iPhone : heure (ms) jusqu'à laquelle les messages ont été vus ou signalés,
    /// pour ne rien signaler deux fois d'un réveil en arrière-plan à l'autre.
    seen_until: u64,
    /// Android : notifications de messages encore affichées, pour les retirer
    /// quand leur salon est lu, même après un redémarrage d'Alpaga (#491).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    displayed: Vec<Displayed>,
    /// « Ne pas déranger » (#645) : ni bannière ni son jusqu'à cette heure.
    #[serde(skip_serializing_if = "Option::is_none")]
    do_not_disturb: Option<DoNotDisturb>,
    /// Ordinateur (#993) : le son choisi pour les bannières, rangé à côté de ces
    /// réglages (`sound.rs`) ; rien : le son d'Alpaga.
    #[serde(skip_serializing_if = "Option::is_none")]
    custom_sound: Option<sound::Chosen>,
}

/// « Ne pas déranger » (#645), propre à l'appareil : les bannières et leurs sons
/// se taisent ; les pastilles et la liste restent à jour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoNotDisturb {
    /// Heure de fin, en millisecondes ; rien : jusqu'à ce qu'on l'arrête.
    pub until: Option<u64>,
}

impl DoNotDisturb {
    /// Encore en cours à `now` (ms).
    fn active_at(&self, now: u64) -> bool {
        self.until.is_none_or(|until| now < until)
    }
}

/// Android : une notification de message affichée. Son numéro chez Android et
/// son salon ; ni texte ni auteur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Displayed {
    room: String,
    id: i32,
}

/// Android : les notifications de messages encore affichées (#491). Le lanceur
/// du téléphone tire sa pastille d'elles : elles sont retirées quand leur salon
/// est lu, sur ce téléphone ou ailleurs.
#[cfg(any(target_os = "android", test))]
#[derive(Default)]
struct Shown {
    /// De la plus ancienne à la plus récente, avec le moment de l'affichage.
    /// `None` : affichée avant ce lancement d'Alpaga.
    list: VecDeque<(Displayed, Option<Instant>)>,
}

#[cfg(any(target_os = "android", test))]
impl Shown {
    /// Celles qu'un lancement précédent a laissées affichées.
    fn restore(saved: &[Displayed]) -> Self {
        Self { list: saved.iter().map(|shown| (shown.clone(), None)).collect() }
    }

    fn add(&mut self, room: &str, id: i32, now: Instant) {
        // Au-delà, Android a déjà retiré les plus anciennes.
        while self.list.len() >= MAX_DISPLAYED {
            self.list.pop_front();
        }
        self.list.push_back((Displayed { room: room.to_owned(), id }, Some(now)));
    }

    /// Les notifications à retirer : celles des salons que cette liste montre
    /// lus (ni non-lu, ni mention, ni invitation en attente). Un salon absent
    /// de la liste garde les siennes : la liste peut être encore incomplète.
    /// `built` : le moment où le calcul de la liste a commencé ; elle ne dit
    /// rien d'une notification affichée moins de [`SETTLE`] avant.
    fn read(&mut self, update: &RoomsUpdate, built: Instant) -> Vec<i32> {
        if self.list.is_empty() {
            return Vec::new();
        }
        let read = read_rooms(update);
        let mut removed = Vec::new();
        self.list.retain(|(shown, posted)| {
            let settled = posted.is_none_or(|posted| built >= posted + SETTLE);
            let gone = settled && read.contains(shown.room.as_str());
            if gone {
                removed.push(shown.id);
            }
            !gone
        });
        removed
    }

    /// Fin de session : toutes.
    fn clear(&mut self) -> Vec<i32> {
        self.list.drain(..).map(|(shown, _)| shown.id).collect()
    }

    fn saved(&self) -> Vec<Displayed> {
        self.list.iter().map(|(shown, _)| shown.clone()).collect()
    }
}

/// Les salons que cette liste montre lus : ni non-lu, ni mention, ni
/// invitation en attente. Leurs notifications peuvent partir (#491, #787).
#[cfg(any(target_os = "android", all(target_os = "macos", not(sans_tauri)), test))]
fn read_rooms(update: &RoomsUpdate) -> HashSet<&str> {
    // Un canal remplacé (#1139) n'a plus de non-lu à montrer : ses bannières partent aussi.
    update
        .channels
        .iter()
        .chain(&update.replaced)
        .filter(|channel| !(channel.invited || channel.unread || channel.mentions > 0))
        .map(|channel| channel.id.as_str())
        .collect()
}

/// Mac : les salons dont des bannières peuvent rester dans le centre de
/// notifications (#787). macOS les range par salon (identifiant de fil) ; elles
/// partent quand le salon est lu, ici ou ailleurs, comme sur Android.
#[cfg(any(all(target_os = "macos", not(sans_tauri)), test))]
#[derive(Default)]
struct Banners {
    /// Salon → moment de sa dernière bannière de ce lancement.
    rooms: HashMap<String, Instant>,
    /// Les bannières laissées par un lancement précédent ont été passées en revue.
    swept: bool,
}

#[cfg(any(all(target_os = "macos", not(sans_tauri)), test))]
impl Banners {
    fn add(&mut self, room: &str, now: Instant) {
        self.rooms.insert(room.to_owned(), now);
    }

    /// Les salons dont les bannières sont à retirer, d'après cette liste. La
    /// première fois, tous les salons lus : un lancement précédent a pu en
    /// laisser. Ensuite, seulement ceux qui en ont reçu depuis. Comme sur
    /// Android, une liste calculée moins de [`SETTLE`] après la dernière
    /// bannière d'un salon ne dit rien de lui.
    fn read(&mut self, update: &RoomsUpdate, built: Instant) -> Vec<String> {
        let first = !std::mem::replace(&mut self.swept, true);
        let mut gone = Vec::new();
        for room in read_rooms(update) {
            match self.rooms.get(room) {
                Some(posted) if built < *posted + SETTLE => {}
                Some(_) => {
                    self.rooms.remove(room);
                    gone.push(room.to_owned());
                }
                None if first => gone.push(room.to_owned()),
                None => {}
            }
        }
        gone.sort();
        gone
    }

    /// Fin de session : toutes partent.
    fn clear(&mut self) {
        self.rooms.clear();
    }
}

/// Android : numéro de la première notification de ce lancement. Il suit
/// l'heure, pour ne pas reprendre celui d'une notification qu'un lancement
/// précédent a laissée affichée, et reste loin de celui du service
/// (`SyncService.NOTIFICATION_ID`).
#[cfg(any(target_os = "android", test))]
fn first_id(now_ms: u64) -> i32 {
    1_000_000 + i32::try_from(now_ms / 1000 % 1_000_000_000).unwrap_or(0)
}

struct Session {
    started: Instant,
    started_ms: u64,
    /// Salons connus au lancement : leurs invitations ne sont pas nouvelles.
    known: HashSet<String>,
}

/// Pastille de l'app : les derniers non-lus de la liste des salons (#358), ce
/// qui a été envoyé au fil principal, et si une session peut encore la
/// changer (#372).
#[derive(Default)]
struct BadgeState {
    unread: Unread,
    shown: Option<Badge>,
    /// Hors session, un compte en retard, parti avant la fin de la session,
    /// ne réaffiche pas la pastille remise à zéro.
    open: bool,
}

impl BadgeState {
    /// La pastille à montrer pour ces non-lus, avec la précédente : aucune si
    /// rien ne change, ou si les non-lus arrivent hors session.
    fn set(&mut self, unread: Unread, counts: BadgeCount) -> Option<(Badge, Option<Badge>)> {
        if !self.open {
            return None;
        }
        self.unread = unread;
        self.show(badge(unread, counts))
    }

    /// Le réglage a changé : la pastille des mêmes non-lus.
    fn refresh(&mut self, counts: BadgeCount) -> Option<(Badge, Option<Badge>)> {
        self.show(badge(self.unread, counts))
    }

    /// Fin de session : plus rien, fermée aux non-lus en retard.
    fn close(&mut self) -> Option<(Badge, Option<Badge>)> {
        self.open = false;
        self.unread = Unread::default();
        self.show(Badge::Nothing)
    }

    fn show(&mut self, badge: Badge) -> Option<(Badge, Option<Badge>)> {
        let previous = self.shown.replace(badge);
        (previous != Some(badge)).then_some((badge, previous))
    }
}

/// Ce que dit un message, pour sa bannière.
enum What {
    Says(String),
    /// « a envoyé une image », ou le texte d'un /me.
    Does(String),
    /// Contenu illisible : message chiffré dont la clé manque encore.
    Hidden,
}

/// Sans Tauri (crate `tui/moteur`), un `Alerts` sans valeur le remplace :
/// pas de bannières ni de pastille, et le moteur garde ses appels.
#[cfg(sans_tauri)]
pub use crate::sans_tauri::Alerts;

/// Là où paraissent les bannières et la pastille : l'app. Les essais ont le
/// leur, sans fenêtre ni système, qui note les bannières demandées (#575).
#[cfg(not(sans_tauri))]
enum Desk {
    App(AppHandle),
    #[cfg(test)]
    Test(std::sync::Arc<TestDesk>),
}

#[cfg(not(sans_tauri))]
impl Desk {
    /// L'app ; toujours là hors des essais.
    fn app(&self) -> Option<&AppHandle> {
        match self {
            Desk::App(app) => Some(app),
            #[cfg(test)]
            Desk::Test(_) => None,
        }
    }
}

/// Une bannière demandée au système, vue par un essai.
#[cfg(all(test, not(sans_tauri)))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TestBanner {
    pub title: String,
    pub body: String,
    pub room_id: Option<String>,
    pub thread_root: Option<String>,
    pub sound: bool,
}

/// Le bureau des essais.
#[cfg(all(test, not(sans_tauri)))]
#[derive(Default)]
pub(crate) struct TestDesk {
    pub banners: Mutex<Vec<TestBanner>>,
    /// La fenêtre d'Alpaga est au premier plan.
    pub in_front: AtomicBool,
}

/// Le fil ouvert à droite : son canal et le message qui l'a lancé.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenThread {
    pub room_id: String,
    pub root_id: String,
}

#[cfg(not(sans_tauri))]
pub struct Alerts {
    desk: Desk,
    path: Option<PathBuf>,
    saved: Mutex<Saved>,
    session: Mutex<Option<Session>>,
    /// Canal affiché : pas de bannière pour lui tant que la fenêtre a le focus.
    active_room: Mutex<Option<String>>,
    /// Le fil ouvert à droite, qui peut être d'un autre canal que celui affiché (#1841).
    active_thread: Mutex<Option<OpenThread>>,
    /// Derniers événements signalés : le SDK peut revoir un même événement.
    seen: Mutex<VecDeque<String>>,
    /// Non-lus d'après la dernière liste des salons, pastille montrée et
    /// session ouverte, sous un seul verrou (#358, #372).
    badge: Mutex<BadgeState>,
    /// iPhone : réveil en arrière-plan en cours (`refresh.rs`).
    catching_up: AtomicBool,
    /// Bureau : rattrapage d'une sortie de veille en cours (#700).
    wake: Mutex<Option<WakeCatchUp>>,
    /// Android : notifications de messages encore affichées (#491).
    #[cfg(target_os = "android")]
    shown: Mutex<Shown>,
    /// Mac : salons dont des bannières restent peut-être affichées (#787).
    #[cfg(target_os = "macos")]
    banners: Mutex<Banners>,
    /// Android : numéro de la prochaine notification.
    #[cfg(target_os = "android")]
    next_id: AtomicI32,
}

#[cfg(not(sans_tauri))]
impl Alerts {
    pub fn new(app: AppHandle) -> Self {
        let path = app.path().app_config_dir().ok().map(|dir| dir.join("preferences.json"));
        Self::on(Desk::App(app), path)
    }

    /// Sur le bureau d'un essai, avec les réglages de départ, non enregistrés.
    #[cfg(test)]
    pub(crate) fn for_test(desk: std::sync::Arc<TestDesk>) -> Self {
        Self::on(Desk::Test(desk), None)
    }

    fn on(desk: Desk, path: Option<PathBuf>) -> Self {
        let mut saved: Saved = path
            .as_ref()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let forgotten = forget_missing_sound(&mut saved, path.as_deref().and_then(std::path::Path::parent));
        let alerts = Self {
            desk,
            path,
            #[cfg(target_os = "android")]
            shown: Mutex::new(Shown::restore(&saved.displayed)),
            #[cfg(target_os = "android")]
            next_id: AtomicI32::new(first_id(now_ms())),
            #[cfg(target_os = "macos")]
            banners: Mutex::new(Banners::default()),
            saved: Mutex::new(saved),
            session: Mutex::new(None),
            active_room: Mutex::new(None),
            active_thread: Mutex::new(None),
            seen: Mutex::new(VecDeque::new()),
            badge: Mutex::new(BadgeState::default()),
            catching_up: AtomicBool::new(false),
            wake: Mutex::new(None),
        };
        if forgotten {
            alerts.save();
        }
        alerts
    }

    pub fn prefs(&self) -> NotificationPrefs {
        self.saved.lock().unwrap().notifications
    }

    /// « Ne pas déranger » en cours (#645), ou rien. Une fin passée l'efface.
    pub fn do_not_disturb(&self) -> Option<DoNotDisturb> {
        let mut saved = self.saved.lock().unwrap();
        let current = saved.do_not_disturb.filter(|quiet| quiet.active_at(now_ms()));
        if current.is_none() && saved.do_not_disturb.is_some() {
            saved.do_not_disturb = None;
            drop(saved);
            self.save();
        }
        current
    }

    /// Active « Ne pas déranger », ou l'arrête (`None`). Rend ce qui est en cours.
    pub fn set_do_not_disturb(&self, quiet: Option<DoNotDisturb>) -> Option<DoNotDisturb> {
        self.saved.lock().unwrap().do_not_disturb = quiet;
        self.save();
        self.do_not_disturb()
    }

    /// Ni bannière ni son en ce moment : « Ne pas déranger », ou hors des heures
    /// choisies (#1813).
    pub fn quiet(&self) -> bool {
        self.do_not_disturb().is_some() || self.outside_hours(now_ms())
    }

    /// L'instant `at` (ms) est hors des heures choisies (#1813). Notifications
    /// coupées, ces heures ne disent plus rien : un rappel demandé part à la sienne.
    fn outside_hours(&self, at: u64) -> bool {
        let prefs = self.prefs();
        prefs.enabled && prefs.hours.is_some_and(|hours| hours.silent_at(at))
    }

    /// Rappel d'un message (#661) : la bannière que l'agent a demandée, même
    /// quand celles des messages sont coupées, avec le son s'il est réglé. Faux
    /// pendant « Ne pas déranger » ou hors des heures choisies (#1813) : le
    /// rappel attend la reprise.
    pub fn remind(&self, title: &str, body: &str, room_id: &str) -> bool {
        if self.quiet() {
            return false;
        }
        self.show(title, body, Some(room_id), self.prefs().sound);
        true
    }

    /// Les réglages pour la page, avec le son choisi (#993).
    pub fn prefs_view(&self) -> PrefsView {
        let dir = self.settings_dir().ok();
        let mut saved = self.saved.lock().unwrap();
        let forgotten = forget_missing_sound(&mut saved, dir);
        let view = PrefsView {
            prefs: saved.notifications,
            custom_sound: saved.custom_sound.clone(),
            own_sound: cfg!(target_os = "linux"),
        };
        drop(saved);
        if forgotten {
            self.save();
        }
        view
    }

    /// Le dossier des réglages, où le son choisi est rangé (#993).
    fn settings_dir(&self) -> anyhow::Result<&std::path::Path> {
        use anyhow::Context;
        self.path.as_deref().and_then(std::path::Path::parent).context("dossier des réglages de l'app inconnu")
    }

    /// Les octets du son choisi, que la page joue (#993). Le fichier et son
    /// nom changent sous le verrou des réglages : un choix en cours ne laisse
    /// pas lire le fichier de l'un sous le type de l'autre.
    pub fn custom_sound(&self) -> anyhow::Result<Vec<u8>> {
        let dir = self.settings_dir()?;
        let mut saved = self.saved.lock().unwrap();
        if saved.custom_sound.is_none() {
            anyhow::bail!("Aucun son choisi\u{a0}: les notifications jouent le son d’Alpaga.");
        }
        if forget_missing_sound(&mut saved, Some(dir)) {
            drop(saved);
            self.save();
            anyhow::bail!("Le son choisi n’est plus là\u{a0}: les notifications joueront le son d’Alpaga.");
        }
        sound::read(dir).map_err(|e| hidden_path(e, "Le son choisi ne se lit pas."))
    }

    /// Retient le son choisi par la personne, à la place du précédent (#993).
    pub fn set_custom_sound(&self, name: &str, mime: &str, bytes: &[u8]) -> anyhow::Result<PrefsView> {
        let chosen = sound::check(name, mime, bytes)?;
        let dir = self.settings_dir()?;
        {
            let mut saved = self.saved.lock().unwrap();
            sound::write(dir, bytes).map_err(|e| hidden_path(e, "Le son n’a pas pu être enregistré."))?;
            saved.custom_sound = Some(chosen);
        }
        self.try_save().map_err(|e| hidden_path(e, "Les réglages n’ont pas pu être enregistrés."))?;
        Ok(self.prefs_view())
    }

    /// Revient au son d'Alpaga (#993).
    pub fn reset_custom_sound(&self) -> anyhow::Result<PrefsView> {
        let dir = self.settings_dir()?;
        {
            let mut saved = self.saved.lock().unwrap();
            sound::remove(dir).map_err(|e| hidden_path(e, "Le son choisi n’a pas pu être retiré."))?;
            saved.custom_sound = None;
        }
        self.try_save().map_err(|e| hidden_path(e, "Les réglages n’ont pas pu être enregistrés."))?;
        Ok(self.prefs_view())
    }

    pub fn set_prefs(&self, prefs: NotificationPrefs) {
        self.saved.lock().unwrap().notifications = prefs;
        self.save();
        // La pastille suit aussitôt ce qu'elle doit compter, sous le même
        // verrou que les comptes de la liste.
        let mut badge = self.badge.lock().unwrap();
        let change = badge.refresh(prefs.badge);
        self.send_badge(change);
    }

    fn save(&self) {
        if let Err(e) = self.try_save() {
            tracing::warn!("préférences non enregistrées : {e:#}");
        }
    }

    /// Écrit les réglages. Le verrou est tenu jusqu'à la fin de l'écriture :
    /// de deux écritures rapprochées, la dernière reste sur le disque.
    fn try_save(&self) -> anyhow::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let saved = self.saved.lock().unwrap();
        let json = serde_json::to_vec_pretty(&*saved)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn set_active_room(&self, room_id: Option<String>) {
        *self.active_room.lock().unwrap() = room_id;
    }

    pub fn set_active_thread(&self, thread: Option<OpenThread>) {
        *self.active_thread.lock().unwrap() = thread;
    }

    /// Début d'une synchronisation : ce qui la précède n'est pas signalé.
    pub fn session_started(&self, known: HashSet<String>) {
        *self.session.lock().unwrap() = Some(Session { started: Instant::now(), started_ms: now_ms(), known });
        self.badge.lock().unwrap().open = true;
        // Téléphone : les bannières demandent l'accord de la personne, une fois.
        // L'appel attend sa réponse : posé à part, il ne retarde pas la
        // synchronisation, qui démarre juste après.
        #[cfg(mobile)]
        if let Some(app) = self.desk.app().cloned() {
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(e) = app.notification().request_permission() {
                    tracing::warn!("autorisation des notifications non demandée : {e}");
                }
            });
        }
        // Mac : de même, macOS ne pose la question qu'une fois.
        #[cfg(target_os = "macos")]
        mac::request_permission();
    }

    /// iPhone, réveil en arrière-plan : les messages arrivés depuis le passage
    /// en arrière-plan sont signalés, même vieux de quelques heures.
    #[cfg(target_os = "ios")]
    pub fn set_catching_up(&self, on: bool) {
        self.catching_up.store(on, Ordering::Relaxed);
    }

    /// Passage en arrière-plan, ou fin d'un réveil : ce qui précède est vu ou
    /// signalé.
    #[cfg(target_os = "ios")]
    pub fn mark_seen(&self) {
        self.saved.lock().unwrap().seen_until = now_ms();
        self.save();
    }

    #[cfg(target_os = "ios")]
    pub fn caught_up(&self) {
        self.set_catching_up(false);
        self.mark_seen();
    }

    /// Bureau, sortie de veille (#700) : les mentions et les messages directs
    /// arrivés depuis `from` (ms) ont leur bannière, quel que soit leur âge.
    #[cfg_attr(not(desktop), allow(dead_code))]
    pub fn catch_up_since(&self, from: u64) {
        *self.wake.lock().unwrap() = Some(WakeCatchUp::new(from));
    }

    /// Fin du rattrapage de la veille : une bannière dit combien de messages
    /// n'ont pas eu la leur.
    #[cfg_attr(not(desktop), allow(dead_code))]
    pub fn caught_up_after_wake(&self) {
        let Some(wake) = self.wake.lock().unwrap().take() else { return };
        if let Some(body) = wake.summary() {
            self.show("Alpaga", &body, None, false);
        }
    }

    pub fn session_ended(&self) {
        *self.session.lock().unwrap() = None;
        *self.active_room.lock().unwrap() = None;
        *self.active_thread.lock().unwrap() = None;
        self.seen.lock().unwrap().clear();
        // Verrou tenu jusqu'à l'envoi, comme dans `set_badge` : la remise à
        // zéro part la dernière, et un compte encore en route n'y change plus
        // rien (#372).
        let mut badge = self.badge.lock().unwrap();
        let change = badge.close();
        self.send_badge(change);
        drop(badge);
        // Mac : les bannières de la session quittent le centre de notifications (#787).
        #[cfg(target_os = "macos")]
        {
            self.banners.lock().unwrap().clear();
            mac::remove_all();
        }
        // Android : les notifications de la session ne restent pas affichées,
        // et la pastille du lanceur part avec elles (#491).
        #[cfg(target_os = "android")]
        {
            let mut shown = self.shown.lock().unwrap();
            let all = shown.clear();
            self.forget(&shown, &all);
        }
    }

    /// Android : la liste des salons vient d'être calculée. Les notifications
    /// encore affichées des salons qu'elle montre lus sont retirées (#491) :
    /// le lanceur du téléphone tire sa pastille d'elles. `built` : le moment où
    /// le calcul a commencé.
    #[cfg_attr(not(any(target_os = "android", target_os = "macos")), allow(unused_variables))]
    pub fn rooms_listed(&self, update: &RoomsUpdate, built: Instant) {
        #[cfg(target_os = "android")]
        {
            let mut shown = self.shown.lock().unwrap();
            let read = shown.read(update, built);
            self.forget(&shown, &read);
        }
        // Mac : de même pour les bannières du centre de notifications (#787).
        #[cfg(target_os = "macos")]
        {
            let read = self.banners.lock().unwrap().read(update, built);
            mac::remove(read);
        }
    }

    /// Android : cette notification est affichée pour ce salon.
    #[cfg(target_os = "android")]
    fn displayed(&self, room_id: Option<&str>, id: i32) {
        let Some(room_id) = room_id else { return };
        let mut shown = self.shown.lock().unwrap();
        shown.add(room_id, id, Instant::now());
        self.saved.lock().unwrap().displayed = shown.saved();
        drop(shown);
        self.save();
    }

    /// Android : retire ces notifications de l'écran, et de ce qui est gardé.
    #[cfg(target_os = "android")]
    fn forget(&self, shown: &Shown, ids: &[i32]) {
        if ids.is_empty() {
            return;
        }
        self.saved.lock().unwrap().displayed = shown.saved();
        self.save();
        if let Err(e) = android::cancel(ids) {
            tracing::warn!("notifications lues non retirées : {e}");
        }
    }

    /// Un clic sur une bannière ramène Alpaga et ouvre le canal concerné.
    pub fn listen_clicks(&self) {
        let Some(app) = self.desk.app().cloned() else { return };
        #[cfg(target_os = "macos")]
        mac::listen_clicks(&app);
        let _ = app.clone().notification().on_action(move |action| {
            if action.action_id() != "tap" {
                return;
            }
            crate::show_main(&app);
            let Some(banner) = action.notification() else { return };
            let extra = |name: &str| banner.extra().get(name).and_then(|value| value.as_str());
            if let Some(open) = extra("roomId").and_then(|room_id| OpenRoom::new(room_id, extra("threadRoot"))) {
                let _ = app.emit("open-room", open);
            }
        });
    }

    /// Notification calculée par le SDK selon les règles du compte (mentions,
    /// mots-clés, salons en sourdine…) : bannière ou simple pastille. Vrai si
    /// une bannière a été demandée au système.
    pub async fn on_notification(&self, notification: Notification, room: Room) -> bool {
        // « Ne pas déranger » (#645) et hors des heures choisies (#1813) : ni
        // bannière ni son ; la pastille suit la liste.
        if !self.prefs().enabled || self.quiet() {
            return false;
        }
        let room_id = room.room_id().to_string();
        let highlight = notification.actions.iter().any(Action::is_highlight);
        let targets = room.direct_targets().len();
        let mut reply = None;
        let (title, body) = match &notification.event {
            RawAnySyncOrStrippedTimelineEvent::Sync(raw) => {
                let Ok(event) = raw.deserialize() else { return false };
                if event.sender() == room.own_user_id() || !self.fresh(event.origin_server_ts().0.into()) {
                    return false;
                }
                // Arrivé hors des heures choisies, pendant une veille : il ne
                // prévient pas non plus au réveil (#1813).
                if self.outside_hours(event.origin_server_ts().0.into()) {
                    return false;
                }
                let Some(what) = describe(&event) else { return false };
                if !wants_banner(&notification.actions, &room, raw).await {
                    return false;
                }
                // Un fil que l'on ne suit plus se tait, sauf pour une mention (#1773).
                let thread = thread_root(&event);
                if !highlight
                    && let Some(root) = &thread
                    && followed::silenced(&room.client(), root).await
                {
                    return false;
                }
                if self.on_screen(&room_id, thread.as_deref()) || !self.first_time(event.event_id().as_str()) {
                    return false;
                }
                // Réveil en arrière-plan : rien pour un canal déjà lu ailleurs.
                let read = room.unread_notification_counts().notification_count == 0;
                if self.catching_up.load(Ordering::Relaxed) && read {
                    return false;
                }
                // Sortie de veille (#700) : les mentions et les messages directs
                // encore non lus, quelques-uns seulement.
                if let Some(wake) = self.wake.lock().unwrap().as_mut()
                    && !wake.admit(read, highlight || targets > 0)
                {
                    return false;
                }
                // Un message : sa bannière porte « Répondre » (#967).
                reply = Some(BannerReply { thread_root: thread });
                let sender = member_name(&room, event.sender()).await;
                compose(what, &sender, &room_name(&room).await, targets == 1, highlight, self.prefs().preview)
            }
            RawAnySyncOrStrippedTimelineEvent::Stripped(raw) => {
                let Ok(AnyStrippedStateEvent::RoomMember(member)) = raw.deserialize() else { return false };
                if member.content.membership != MembershipState::Invite
                    || member.state_key.as_str() != room.own_user_id().as_str()
                    || !self.new_invite(&room_id)
                    || !self.first_time(&format!("invite {room_id}"))
                {
                    return false;
                }
                let inviter = member_name(&room, &member.sender).await;
                let direct = member.content.is_direct == Some(true);
                // Message direct : la bannière porte le nom de la personne, pas celui du salon.
                let name = if direct { String::new() } else { room_name(&room).await };
                compose_invite(&inviter, &name, direct, room.is_space())
            }
        };
        tracing::debug!(%room_id, highlight, direct = targets > 0, "bannière");
        self.banner(&title, &body, Some(&room_id), self.prefs().sound, reply.as_ref());
        true
    }

    fn fresh(&self, ts: u64) -> bool {
        let started = self.session.lock().unwrap().as_ref().map(|s| s.started_ms);
        let seen_until = self.saved.lock().unwrap().seen_until;
        let wake_from = self.wake.lock().unwrap().as_ref().map(|wake| wake.from);
        if wake_from.is_some_and(|from| ts >= from && ts > seen_until) {
            return true;
        }
        is_fresh(ts, now_ms(), started, seen_until, self.catching_up.load(Ordering::Relaxed))
    }

    fn new_invite(&self, room_id: &str) -> bool {
        self.session
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|s| s.started.elapsed() >= INVITE_GRACE && !s.known.contains(room_id))
    }

    /// Le canal est sous les yeux de la personne, ou le fil où arrive ce message.
    fn on_screen(&self, room_id: &str, thread: Option<&str>) -> bool {
        let channel = self.active_room.lock().unwrap().as_deref() == Some(room_id);
        let open = self.active_thread.lock().unwrap();
        if !channel && !open.as_ref().is_some_and(|open| open.room_id == room_id && thread == Some(&*open.root_id)) {
            return false;
        }
        drop(open);
        #[cfg(test)]
        if let Desk::Test(desk) = &self.desk {
            return desk.in_front.load(Ordering::Relaxed);
        }
        // Sous un onglet de la coque, le chat n'est pas sous les yeux.
        #[cfg(not(sans_tauri))]
        if crate::coque::chat_covered() {
            return false;
        }
        self.desk.app().and_then(|app| app.get_webview_window("main")).is_some_and(|window| {
            window.is_visible().unwrap_or(false)
                && window.is_focused().unwrap_or(false)
                && !window.is_minimized().unwrap_or(false)
        })
    }

    fn first_time(&self, key: &str) -> bool {
        let mut seen = self.seen.lock().unwrap();
        if seen.iter().any(|known| known == key) {
            return false;
        }
        if seen.len() == 256 {
            seen.pop_front();
        }
        seen.push_back(key.to_owned());
        true
    }

    /// Une bannière qui n'attend pas de réponse : essai, rappel, invitation, résumé.
    fn show(&self, title: &str, body: &str, room_id: Option<&str>, sound: bool) {
        self.banner(title, body, room_id, sound, None);
    }

    /// `reply` : la bannière d'un message. Un clic ouvre son canal, et son fil s'il
    /// est dans un fil (#1646). Sur Mac (#967) et sous Windows (#1826), on peut y
    /// répondre sans ouvrir Alpaga.
    fn banner(&self, title: &str, body: &str, room_id: Option<&str>, sound: bool, reply: Option<&BannerReply>) {
        let thread_root = reply.and_then(|reply| reply.thread_root.as_deref());
        #[cfg(test)]
        if let Desk::Test(desk) = &self.desk {
            let room_id = room_id.map(str::to_owned);
            let thread_root = thread_root.map(str::to_owned);
            let banner = TestBanner { title: title.into(), body: body.into(), room_id, thread_root, sound };
            desk.banners.lock().unwrap().push(banner);
            return;
        }
        let Some(app) = self.desk.app() else { return };
        // Windows : une bannière qui porte le lien de son salon (#683, `toast.rs`), pour
        // qu'un clic ouvre la conversation, même depuis le centre de notifications ; sans
        // salon (l'essai), un lien qui ramène Alpaga. L'app installée seulement : son
        // identifiant n'est déclaré que par l'installateur.
        #[cfg(windows)]
        if !tauri::is_dev() {
            let link =
                room_id.map_or_else(crate::matrix::app_link, |room_id| crate::matrix::room_link(room_id, thread_root));
            let answer = reply.zip(room_id).map(|(reply, room_id)| {
                let (app, room_id, root) = (app.clone(), room_id.to_owned(), reply.thread_root.clone());
                move |typed: &str| send_reply(&app, room_id.clone(), root.clone(), typed)
            });
            match crate::toast::show(&app.config().identifier, title, body, &link, sound, answer) {
                Ok(()) => {
                    self.flash();
                    return;
                }
                Err(e) => tracing::warn!("bannière à lien impossible, bannière simple : {e}"),
            }
        }
        #[cfg(target_os = "macos")]
        if mac::available() {
            mac::show(title, body, room_id, sound, reply);
            if let Some(room_id) = room_id {
                self.banners.lock().unwrap().add(room_id, Instant::now());
            }
            return;
        }
        let mut builder = app.notification().builder().title(title).body(body);
        // Android : la petite icône d'Alpaga (#389), dans res/drawable-*. Le greffon
        // ne se règle pas dans la configuration de Tauri ; sans elle, c'est le « i »
        // d'Android. Son numéro est choisi ici, pour la retirer quand son salon
        // est lu (#491).
        #[cfg(target_os = "android")]
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        #[cfg(target_os = "android")]
        {
            builder = builder.icon("ic_stat_alpaga").id(id);
        }
        if let Some(room_id) = room_id {
            builder = builder.extra("roomId", room_id);
            if let Some(root) = thread_root {
                builder = builder.extra("threadRoot", root);
            }
        }
        #[cfg(not(target_os = "linux"))]
        if sound {
            builder = builder.sound(SOUND);
        }
        // Linux (#993) : le bureau ne joue pas toujours le son qu'une bannière demande
        // (Cinnamon l'ignore) ; la page joue celui qui est réglé. Une bannière que le
        // bureau ferme aussitôt a été supprimée par lui (Cinnamon, notifications
        // coupées) : elle reste muette, comme le serait son propre son.
        #[cfg(target_os = "linux")]
        let closed = sound.then(|| std::sync::Arc::new(AtomicBool::new(false)));
        #[cfg(target_os = "linux")]
        if let Some(closed) = &closed {
            let closed = closed.clone();
            builder = builder.on_close(move || closed.store(true, Ordering::Relaxed));
        }
        match builder.show() {
            Ok(()) => {
                #[cfg(target_os = "android")]
                self.displayed(room_id, id);
                #[cfg(target_os = "linux")]
                match closed {
                    Some(closed) => self.play_sound_unless_dropped(closed),
                    None => tracing::info!("{}", SoundOutcome::Unwanted.log_line()),
                }
            }
            Err(e) => {
                // Android : sans activité, après un retrait des apps récentes
                // (#205), le module ne peut rien afficher ; Kotlin prend le relais.
                #[cfg(target_os = "android")]
                if android::show(id, title, body).is_ok() {
                    self.displayed(room_id, id);
                    return;
                }
                tracing::warn!("notification impossible : {e}");
            }
        }
        #[cfg(windows)]
        self.flash();
    }

    /// Linux (#993) : demande à la page de jouer le son réglé, sauf si le bureau
    /// a supprimé la bannière : fermée dans les [`sound::DROPPED_WITHIN`] qui
    /// suivent, ou bannières coupées par un réglage du bureau (GNOME, Cinnamon). La page le
    /// joue même fenêtre fermée : elle reste chargée tant qu'Alpaga est ouvert.
    #[cfg(target_os = "linux")]
    fn play_sound_unless_dropped(&self, closed: std::sync::Arc<AtomicBool>) {
        let Some(app) = self.desk.app().cloned() else { return };
        let cue = self.sound_cue();
        tauri::async_runtime::spawn_blocking(move || {
            std::thread::sleep(sound::DROPPED_WITHIN);
            let outcome = SoundOutcome::decide(closed.load(Ordering::Relaxed), sound::desktop_silences_banners);
            if outcome == SoundOutcome::Requested
                && let Err(e) = app.emit("notification-sound", cue)
            {
                tracing::warn!("son de la bannière non demandé à la page : {e}");
                return;
            }
            tracing::info!("{}", outcome.log_line());
        });
    }

    /// Le son à jouer. Un son choisi dont le fichier a disparu est oublié, avec
    /// une trace : la page joue alors celui d'Alpaga, et les réglages le disent.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn sound_cue(&self) -> sound::Cue {
        let dir = self.settings_dir().ok();
        let mut saved = self.saved.lock().unwrap();
        let forgotten = forget_missing_sound(&mut saved, dir);
        let cue = saved.notifications.cue(saved.custom_sound.as_ref());
        drop(saved);
        if forgotten {
            self.save();
        }
        cue
    }

    /// Windows : le bouton de la barre des tâches clignote jusqu'au retour.
    #[cfg(windows)]
    fn flash(&self) {
        if let Some(window) = self.desk.app().and_then(|app| app.get_webview_window("main"))
            && !window.is_focused().unwrap_or(true)
        {
            let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
        }
    }

    pub fn test(&self) {
        // Avec les réglages, son compris ; un clic ramène Alpaga (#683).
        self.show(
            "Alpaga",
            "Les notifications fonctionnent sur cet ordinateur. Un clic ici ramène Alpaga.",
            None,
            self.prefs().sound,
        );
    }

    /// La fenêtre a été fermée : Alpaga reste ouvert pour prévenir. Sous
    /// Windows, où ce n'est pas l'usage partout, on l'explique une fois.
    pub fn closed_to_background(&self) {
        #[cfg(windows)]
        {
            let first = !std::mem::replace(&mut self.saved.lock().unwrap().close_hint_shown, true);
            if first {
                self.save();
                self.show(
                    "Alpaga reste ouvert",
                    "Il continue de vous prévenir des nouveaux messages. Pour le quitter\u{a0}: clic droit sur son \
                     icône près de l'horloge, puis «\u{a0}Quitter Alpaga\u{a0}».",
                    None,
                    false,
                );
            }
        }
    }

    /// Pastille, d'après les non-lus de la liste des salons : le nombre choisi
    /// dans les réglages, ou un point pour les autres non-lus (#358). Elle
    /// passe par le fil principal, sans l'attendre (#253) : l'icône de la barre
    /// des menus (Mac), près de l'horloge (Windows) ou dans la zone de
    /// notification (Linux) y attend sinon sa réponse, et l'appelant restait
    /// bloqué tant que le fil principal était occupé.
    pub fn set_badge(&self, unread: Unread) {
        // Verrou tenu jusqu'à l'envoi : les pastilles partent vers le fil
        // principal dans l'ordre où elles sont décidées (#372). Le réglage se lit
        // sous ce verrou : lu avant, celui d'avant « mentions seules » — choisi
        // pendant ce temps — refaisait apparaître le point (#1550). Aucun chemin
        // ne tient les réglages en attendant la pastille : l'ordre est libre.
        let mut badge = self.badge.lock().unwrap();
        let change = badge.set(unread, self.prefs().badge);
        self.send_badge(change);
    }

    /// Envoie une pastille au fil principal, sans l'attendre. iPhone : le
    /// nombre sur l'icône de l'app, posé par iOS (#491). Android n'a pas de
    /// nombre à poser : son lanceur tire sa pastille des notifications
    /// affichées.
    #[cfg_attr(target_os = "android", allow(unused_variables))]
    fn send_badge(&self, change: Option<(Badge, Option<Badge>)>) {
        #[cfg(desktop)]
        {
            if let (Some((badge, previous)), Some(app)) = (change, self.desk.app().cloned()) {
                let _ = app.clone().run_on_main_thread(move || show_badge(&app, badge, previous));
            }
        }
        #[cfg(target_os = "ios")]
        if let Some((badge, _)) = change {
            ios::set_badge(badge.number());
        }
    }
}

/// Pastille, sur le fil principal : sur l'icône de l'app, et dans la barre des
/// menus (Mac), près de l'horloge (Windows) ou dans la zone de notification
/// (Linux). `previous` : ce qu'elle montrait, pour ne changer d'icône qu'au besoin.
#[cfg(all(desktop, not(sans_tauri)))]
fn show_badge(app: &AppHandle, badge: Badge, previous: Option<Badge>) {
    #[cfg(target_os = "macos")]
    {
        // Dock : le nombre, ou « • » comme Slack.
        if let Some(window) = app.get_webview_window("main") {
            let _ = match badge {
                Badge::Count(count) => window.set_badge_count(Some(i64::from(count))),
                Badge::Dot => window.set_badge_label(Some("•".to_owned())),
                Badge::Nothing => window.set_badge_count(None),
            };
        }
        // Barre des menus : le nombre à côté de l'alpaga, ou l'alpaga à point.
        if let Some(tray) = app.tray_by_id(TRAY) {
            let title = match badge {
                Badge::Count(count) => Some(count.to_string()),
                Badge::Dot | Badge::Nothing => None,
            };
            let _ = tray.set_title(crate::identite::menu_bar_title(crate::identite::TRIAL, title));
            if previous.is_none_or(|previous| (previous == Badge::Dot) != (badge == Badge::Dot)) {
                let icon = if badge == Badge::Dot { icons::menu_bar_dot() } else { icons::menu_bar() };
                let _ = tray.set_icon_templated(Some(icon));
            }
        }
    }
    #[cfg(windows)]
    {
        // Bouton de la barre des tâches : le nombre, ou un point.
        if let Some(window) = app.get_webview_window("main") {
            let overlay = match badge {
                Badge::Count(count) => Some(icons::count_badge(count)),
                Badge::Dot => Some(icons::dot_badge()),
                Badge::Nothing => None,
            };
            let _ = window.set_overlay_icon(overlay);
        }
        if let Some(tray) = app.tray_by_id(TRAY) {
            let tooltip = match badge {
                Badge::Count(1) => "Alpaga : 1 message pour vous".to_owned(),
                Badge::Count(n) => format!("Alpaga : {n} messages pour vous"),
                Badge::Dot => "Alpaga : messages non lus".to_owned(),
                Badge::Nothing => "Alpaga".to_owned(),
            };
            let _ = tray.set_tooltip(Some(tooltip));
            show_tray_dot(app, &tray, badge, previous);
        }
    }
    // Linux : le nombre sur l'icône du lanceur, là où le bureau le permet
    // (API Unity : Ubuntu, KDE), qui ne sait pas montrer un point ; et un point
    // sur l'icône de la barre, dont l'info-bulle ne s'affiche pas.
    #[cfg(target_os = "linux")]
    {
        if let Some(window) = app.get_webview_window("main") {
            let count = match badge {
                Badge::Count(count) => Some(i64::from(count)),
                Badge::Dot | Badge::Nothing => None,
            };
            let _ = window.set_badge_count(count);
        }
        if let Some(tray) = app.tray_by_id(TRAY) {
            show_tray_dot(app, &tray, badge, previous);
        }
    }
}

/// Windows et Linux : un point sur l'icône près de l'horloge, pour tout non-lu.
/// Changée seulement quand il apparaît ou disparaît.
#[cfg(all(desktop, not(target_os = "macos"), not(sans_tauri)))]
fn show_tray_dot(app: &AppHandle, tray: &tauri::tray::TrayIcon, badge: Badge, previous: Option<Badge>) {
    if previous.is_none_or(|previous| (previous == Badge::Nothing) != (badge == Badge::Nothing)) {
        let base = tray_icon(app);
        let icon = if badge == Badge::Nothing { base } else { icons::with_dot(&base) };
        let _ = tray.set_icon(Some(icon));
    }
}

/// Icône près de l'horloge (Windows), dans la barre des menus (Mac) ou dans
/// la zone de notification du bureau (Linux).
#[cfg(all(desktop, not(sans_tauri)))]
pub fn tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Ouvrir Alpaga", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quitter Alpaga", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &separator, &quit])?;
    let builder = TrayIconBuilder::with_id(TRAY).tooltip("Alpaga").menu(&menu).on_menu_event(|app, event| match event
        .id()
        .as_ref()
    {
        "open" => crate::show_main(app),
        "quit" => app.exit(0),
        _ => {}
    });
    #[cfg(target_os = "macos")]
    let builder = {
        let builder = builder.icon_templated(icons::menu_bar());
        match crate::identite::menu_bar_title(crate::identite::TRIAL, None) {
            Some(title) => builder.title(title),
            None => builder,
        }
    };
    #[cfg(not(target_os = "macos"))]
    let builder = {
        use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
        let builder = builder.icon(tray_icon(app));
        // Clic gauche : ouvre la fenêtre, ou la range si elle est à l'écran ;
        // clic droit : le menu. Sous Linux, les clics n'arrivent qu'avec
        // `linux-ksni` (Cargo.toml) : avec libappindicator, tout clic ouvre le menu.
        builder.show_menu_on_left_click(false).on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                crate::toggle_main(tray.app_handle());
            }
        })
    };
    builder.build(app)?;
    Ok(())
}

/// Icône près de l'horloge : 16 px sur un écran à 100 %, 32 px sur un écran
/// agrandi, que Windows réduit au besoin.
#[cfg(all(desktop, not(target_os = "macos"), not(sans_tauri)))]
fn tray_icon(app: &AppHandle) -> tauri::image::Image<'static> {
    let scale = app.get_webview_window("main").and_then(|window| window.scale_factor().ok());
    icons::tray(scale.is_some_and(|scale| scale > 1.0))
}

/// Non-lus d'après la liste des salons, pour la pastille de l'app (#358).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unread {
    /// Les mentions, plus les messages des conversations privées en attente
    /// ([`badge_count`]).
    pub mentions: u32,
    /// Messages non lus de tous les salons, hors fils : la somme des
    /// `unread_count` (#366).
    pub messages: u32,
}

/// Les non-lus de la liste des salons.
pub fn unread(update: &RoomsUpdate) -> Unread {
    let messages: u64 = update.channels.iter().map(|channel| channel.unread_count).sum();
    Unread { mentions: badge_count(update), messages: u32::try_from(messages).unwrap_or(u32::MAX) }
}

/// Ce que montre la pastille de l'app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Nothing,
    Count(u32),
    /// Des non-lus, mais rien à compter (#358).
    Dot,
}

impl Badge {
    /// iPhone : l'icône de l'app ne montre qu'un nombre, pas de point (#491).
    #[cfg(any(target_os = "ios", test))]
    fn number(self) -> u32 {
        match self {
            Badge::Count(count) => count,
            Badge::Dot | Badge::Nothing => 0,
        }
    }
}

/// La pastille : le nombre des mentions et des messages privés ; sans eux,
/// un point s'il reste d'autres messages non lus et que le réglage compte
/// tous les non-lus. L'iPhone n'en garde que le nombre ([`Badge::number`]).
pub fn badge(unread: Unread, counts: BadgeCount) -> Badge {
    match (unread.mentions, counts) {
        (0, BadgeCount::All) if unread.messages > 0 => Badge::Dot,
        (0, _) => Badge::Nothing,
        (count, _) => Badge::Count(count),
    }
}

/// Nombre de la pastille : les mentions, plus les messages non lus des
/// conversations privées, où chaque message compte comme une mention (#491).
/// C'est la somme de ce qui est rouge dans la liste des salons. Un canal
/// réglé sur « tous les messages » reste un canal : il compte pour ses
/// mentions. Une conversation réglée sur les mentions compte comme un canal.
/// Un canal coupé ne compte pas (le moteur n'y voit ni non-lu ni mention).
/// Une réponse de fil non lue ne compte pas : les fils ont leur propre vue,
/// et ouvrir la conversation la marque comme lue (#502). Une conversation seulement marquée non lue ne compte pas : la liste lui
/// donne un point, sans nombre.
///
/// La liste des salons montre le même nombre, salon par salon
/// (`mentionCount`, dans `src/lib/unread.ts`) : les deux règles vont ensemble.
pub fn badge_count(update: &RoomsUpdate) -> u32 {
    let total: u64 = update
        .channels
        .iter()
        .map(|channel| {
            let every_message = match channel.notify {
                Some(NotifyMode::Mentions | NotifyMode::Mute) => false,
                Some(NotifyMode::All) | None => channel.kind == "dm" || channel.kind == "group",
            };
            if every_message && (channel.unread || channel.mentions > 0) {
                channel.mentions.max(channel.unread_count)
            } else {
                channel.mentions
            }
        })
        .sum();
    u32::try_from(total).unwrap_or(u32::MAX)
}

/// Bannière pour ce message ? Seulement si la règle de notification qui l'a
/// déclenché le prévoit : mention, son, message direct, ou règle posée par la
/// personne (mot-clé, canal réglé sur « tous les messages »). Un message
/// ordinaire de canal ne fait que la pastille. Ses essais sont dans
/// `matrix/alerts_tests.rs` (#114).
pub(crate) async fn wants_banner(actions: &[Action], room: &Room, event: &Raw<AnySyncTimelineEvent>) -> bool {
    actions.iter().any(|action| action.is_highlight() || action.sound().is_some())
        || !room.direct_targets().is_empty()
        || chosen_by_user(room, event).await
}

/// La règle qui a déclenché la notification a-t-elle été posée par la
/// personne (mot-clé, canal réglé sur « tous les messages ») plutôt que par
/// les réglages par défaut de Tchap ?
///
/// Un @room ignoré dans ce canal (#500) est pris par une règle d'Alpaga, que
/// la personne n'a pas posée pour être prévenue : le message vaut alors ce
/// qu'il vaudrait sans @room.
async fn chosen_by_user(room: &Room, event: &Raw<AnySyncTimelineEvent>) -> bool {
    let Ok(Some(context)) = room.push_condition_room_ctx().await else { return false };
    let Ok(mut rules) = room.client().account().push_rules().await else { return false };
    let Some(rule) = rules.get_match(event, &context).await else { return false };
    if !room_mentions::is_quiet_rule(rule.rule_id()) {
        return !rule.is_server_default();
    }
    let quiet = rule.rule_id().to_owned();
    for id in [quiet.as_str(), PredefinedOverrideRuleId::IsRoomMention.as_str()] {
        let _ = rules.set_enabled(RuleKind::Override, id, false);
    }
    rules.get_match(event, &context).await.is_some_and(|rule| {
        rule.triggers_notification()
            && (!rule.is_server_default()
                || rule.actions().iter().any(|action| action.is_highlight() || action.sound().is_some()))
    })
}

/// Cet événement peut-il avoir sa bannière ? Jamais un événement du canal
/// (arrivée, départ, nom, sujet, droits…), même si une règle du compte le
/// fait notifier (#500). Pour `matrix/channel_events_tests.rs`.
/// Où mène la bannière d'un message : un clic l'ouvre, et le champ « Répondre »
/// y répond (#967).
#[cfg_attr(sans_tauri, allow(dead_code))]
#[derive(Clone, Debug, Default, PartialEq)]
struct BannerReply {
    /// Le fil du message signalé : la réponse y part. Sans fil, elle part
    /// dans le canal.
    thread_root: Option<String>,
}

/// Le fil d'un message, d'après sa relation. Un message resté chiffré la
/// porte en clair.
fn thread_root(event: &AnySyncTimelineEvent) -> Option<String> {
    let AnySyncTimelineEvent::MessageLike(event) = event else { return None };
    match event {
        AnySyncMessageLikeEvent::RoomMessage(SyncMessageLikeEvent::Original(message)) => {
            match &message.content.relates_to {
                Some(Relation::Thread(thread)) => Some(thread.event_id.to_string()),
                _ => None,
            }
        }
        AnySyncMessageLikeEvent::RoomEncrypted(SyncMessageLikeEvent::Original(encrypted)) => {
            match &encrypted.content.relates_to {
                Some(EncryptedRelation::Thread(thread)) => Some(thread.event_id.to_string()),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Linux (#993, #1293) : ce que devient le son d'une bannière montrée. Chaque
/// issue a sa ligne dans le journal, sans salon, personne ni texte de message :
/// un son manquant dit où il s'est perdu.
#[cfg(any(all(target_os = "linux", not(sans_tauri)), test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SoundOutcome {
    /// « Jouer un son » est décoché.
    Unwanted,
    /// Le bureau a fermé la bannière dans les [`sound::DROPPED_WITHIN`] : il l'a supprimée.
    DroppedByDesktop,
    /// Un réglage du bureau coupe les bannières.
    DesktopSilenced,
    /// La page joue le son.
    Requested,
}

#[cfg(any(all(target_os = "linux", not(sans_tauri)), test))]
impl SoundOutcome {
    /// L'issue d'une bannière qui demande le son. `desktop_silent` lit le réglage
    /// du bureau ; il n'est appelé que pour une bannière restée ouverte.
    fn decide(closed_early: bool, desktop_silent: impl FnOnce() -> bool) -> Self {
        if closed_early {
            Self::DroppedByDesktop
        } else if desktop_silent() {
            Self::DesktopSilenced
        } else {
            Self::Requested
        }
    }

    fn log_line(self) -> &'static str {
        match self {
            Self::Unwanted => "bannière montrée sans son\u{a0}: «\u{a0}Jouer un son\u{a0}» est décoché",
            Self::DroppedByDesktop => "son de la bannière retenu\u{a0}: le bureau l'a fermée en moins de 300\u{a0}ms",
            Self::DesktopSilenced => "son de la bannière retenu\u{a0}: un réglage du bureau coupe les bannières",
            Self::Requested => "son de la bannière demandé à la page",
        }
    }
}

/// L'identifiant d'une bannière : unique, suivi du fil de son message s'il en
/// a un. « Répondre » le relit, même après une relance d'Alpaga : la bannière
/// reste dans le centre de notifications, pas la mémoire du processus.
#[cfg(any(all(target_os = "macos", not(sans_tauri)), test))]
fn banner_id(process: u32, number: u64, reply: Option<&BannerReply>) -> String {
    match reply.and_then(|reply| reply.thread_root.as_deref()) {
        Some(root) => format!("alpaga-{process}-{number} {root}"),
        None => format!("alpaga-{process}-{number}"),
    }
}

/// Le fil gardé dans l'identifiant d'une bannière par `banner_id`.
#[cfg(any(all(target_os = "macos", not(sans_tauri)), test))]
fn banner_thread(id: &str) -> Option<&str> {
    id.split_once(' ').map(|(_, root)| root).filter(|root| root.starts_with('$'))
}

/// Le texte tapé dans le champ « Répondre », sans blancs autour ; rien s'il
/// est vide.
#[cfg(any(all(any(target_os = "macos", windows), not(sans_tauri)), test))]
fn reply_text(typed: &str) -> Option<String> {
    let text = typed.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// « Répondre » sur la bannière d'un message (#967) : le texte part dans le
/// canal, ou dans le fil du message, comme s'il était tapé dans Alpaga. Une
/// fois dans la file d'envoi, il suit son sort habituel (hors ligne, il part
/// au retour du réseau). S'il n'y entre pas (session fermée, canal quitté),
/// une bannière le dit et rend le texte : un clic ouvre le canal.
#[cfg(all(any(target_os = "macos", windows), not(sans_tauri)))]
fn send_reply(app: &AppHandle, room_id: String, thread_root: Option<String>, typed: &str) {
    let Some(text) = reply_text(typed) else { return };
    let service = app.state::<std::sync::Arc<crate::matrix::MatrixService>>().inner().clone();
    let alerts = app.state::<std::sync::Arc<Alerts>>().inner().clone();
    tauri::async_runtime::spawn(async move {
        let sent = service.send_message(room_id.clone(), thread_root, text.clone(), None, Vec::new(), None).await;
        if let Err(e) = sent {
            tracing::warn!("réponse depuis la bannière non envoyée : {e:#}");
            alerts.show("Réponse non envoyée", &text, Some(&room_id), false);
        }
    });
}

#[cfg(test)]
pub(crate) fn can_announce(event: &AnySyncTimelineEvent) -> bool {
    describe(event).is_some()
}

fn describe(event: &AnySyncTimelineEvent) -> Option<What> {
    let AnySyncTimelineEvent::MessageLike(event) = event else { return None };
    let what = match event {
        AnySyncMessageLikeEvent::RoomMessage(SyncMessageLikeEvent::Original(message)) => {
            // Modification d'un message déjà signalé.
            if matches!(message.content.relates_to, Some(Relation::Replacement(_))) {
                return None;
            }
            match &message.content.msgtype {
                MessageType::Image(_) => What::Does("a envoyé une image".to_owned()),
                MessageType::Video(_) => What::Does("a envoyé une vidéo".to_owned()),
                MessageType::Audio(_) => What::Does("a envoyé un message audio".to_owned()),
                MessageType::File(_) => What::Does("a envoyé un fichier".to_owned()),
                MessageType::Location(_) => What::Does("a partagé une position".to_owned()),
                emote @ MessageType::Emote(_) => What::Does(clean(&unmarked(emote))),
                other => What::Says(clean(&unmarked(other))),
            }
        }
        AnySyncMessageLikeEvent::Sticker(_) => What::Does("a envoyé un autocollant".to_owned()),
        AnySyncMessageLikeEvent::RoomEncrypted(_) => What::Hidden,
        _ => return None,
    };
    Some(match what {
        What::Says(text) | What::Does(text) if text.is_empty() => What::Hidden,
        what => what,
    })
}

/// Texte sur une ligne, coupé s'il est long. Un message fait seulement de
/// caractères de contrôle du sens d'écriture devient vide : la bannière n'en
/// montre alors rien.
fn clean(text: &str) -> String {
    let text = without_direction_controls(text).split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > 200 { format!("{}…", text.chars().take(199).collect::<String>()) } else { text }
}

/// Le texte sans ses caractères de contrôle du sens d'écriture. Une
/// notification du système ne sait pas isoler un morceau de son texte : venus
/// d'un nom, d'un salon ou d'un message, ces caractères y mettraient le reste
/// dans le désordre. Les lettres arabes et hébraïques, elles, restent.
pub(crate) fn without_direction_controls(text: &str) -> String {
    text.chars().filter(|&c| !is_direction_control(c)).collect()
}

/// Titre et texte de la bannière d'un message.
fn compose(what: What, sender: &str, room: &str, one_to_one: bool, highlight: bool, preview: bool) -> (String, String) {
    let title = if one_to_one { sender } else { room };
    let body = match what {
        What::Says(text) if preview && one_to_one => text,
        What::Says(text) if preview => format!("{sender}\u{a0}: {text}"),
        What::Does(action) if preview => format!("{sender} {action}"),
        _ if one_to_one => "Nouveau message".to_owned(),
        _ if highlight => format!("{sender} vous mentionne"),
        _ => format!("Nouveau message de {sender}"),
    };
    (without_direction_controls(title), without_direction_controls(&body))
}

/// Titre et texte de la bannière d'une invitation : à une conversation
/// privée (le titre est alors la personne), ou à un canal ou une équipe.
fn compose_invite(inviter: &str, room: &str, direct: bool, space: bool) -> (String, String) {
    let (title, body) = if direct {
        (inviter, "Vous invite à une conversation privée".to_owned())
    } else {
        let place = if space { "cette équipe" } else { "ce canal" };
        (room, format!("{inviter} vous invite à rejoindre {place}"))
    };
    (without_direction_controls(title), without_direction_controls(&body))
}

/// Un nom qu'on peut lire : il lui reste un caractère visible (#342, #381).
/// Fait seulement de caractères invisibles, un nom laisserait une rangée, un
/// en-tête ou une bannière sans dire qui écrit, ni où, et un autre compte
/// pourrait s'en servir pour se cacher.
pub(crate) fn readable(name: &str) -> bool {
    name.chars().any(|c| !invisible(c))
}

/// Libellés neutres d'un lieu sans nom lisible (#381).
pub(crate) const UNNAMED_CHANNEL: &str = "Canal sans nom";
pub(crate) const UNNAMED_DIRECT: &str = "Conversation sans nom";
pub(crate) const UNNAMED_TEAM: &str = "Équipe sans nom";

/// Le nom, s'il a un caractère visible ; sinon le libellé neutre donné.
pub(crate) fn named(name: String, unnamed: &str) -> String {
    if readable(&name) { name } else { unnamed.to_owned() }
}

/// Le nom d'un salon, s'il a un caractère visible. Sinon : pour un message
/// direct à deux (`direct`, les personnes visées), le nom de l'autre personne,
/// tiré de son identifiant (#436) ; pour une conversation de groupe, une équipe
/// ou un canal, un libellé neutre (#381). La liste des salons, l'en-tête et les
/// bannières disent ainsi la même chose.
pub(crate) fn room_label(name: String, space: bool, direct: &[String]) -> String {
    if readable(&name) {
        return name;
    }
    match direct {
        [peer] => crate::matrix::person_name(None, peer),
        [] if space => UNNAMED_TEAM.to_owned(),
        [] => UNNAMED_CHANNEL.to_owned(),
        _ => UNNAMED_DIRECT.to_owned(),
    }
}

/// Nom de l'auteur dans la bannière : son nom dans le salon, sinon celui tiré
/// de son identifiant ([`crate::matrix::person_name`]).
pub(crate) async fn member_name(room: &Room, user_id: &UserId) -> String {
    let member = room.get_member_no_sync(user_id).await.ok().flatten();
    crate::matrix::person_name(member.as_ref().and_then(|member| member.display_name()), user_id.as_str())
}

/// Nom du salon dans la bannière, comme dans la liste des salons.
async fn room_name(room: &Room) -> String {
    let name = room.display_name().await.map(|name| name.to_string()).unwrap_or_else(|_| "Alpaga".to_owned());
    let direct: Vec<String> = room.direct_targets().iter().map(|target| target.as_str().to_owned()).collect();
    room_label(name, room.is_space(), &direct)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// Au réveil, au plus autant de bannières, une par message ; les suivants
/// sont comptés dans une seule (#700).
const WAKE_BANNERS: usize = 3;

/// Bureau : rattrapage d'une sortie de veille (#700).
#[derive(Debug)]
struct WakeCatchUp {
    /// Heure (ms) depuis laquelle les messages sont signalés.
    from: u64,
    /// Bannières montrées, et messages qui n'ont pas eu la leur.
    shown: usize,
    held: usize,
}

impl WakeCatchUp {
    fn new(from: u64) -> Self {
        Self { from, shown: 0, held: 0 }
    }

    /// Ce message a-t-il sa bannière ? Seuls comptent les mentions et les
    /// messages directs encore non lus.
    fn admit(&mut self, read: bool, important: bool) -> bool {
        if read || !important {
            return false;
        }
        if self.shown < WAKE_BANNERS {
            self.shown += 1;
            true
        } else {
            self.held += 1;
            false
        }
    }

    /// Texte de la bannière des messages restés sans la leur.
    fn summary(&self) -> Option<String> {
        match self.held {
            0 => None,
            1 => Some("Un autre message reçu pendant la veille vous attend.".into()),
            n => Some(format!("{n} autres messages reçus pendant la veille vous attendent.")),
        }
    }
}

/// Message à signaler : postérieur à ce qui a été vu, et récent.
fn is_fresh(ts: u64, now: u64, started: Option<u64>, seen_until: u64, catching_up: bool) -> bool {
    if ts <= seen_until {
        return false;
    }
    if catching_up {
        return ts + CATCH_UP_MAX_MS >= now;
    }
    started.is_some_and(|started| ts + BEFORE_START_MS >= started && ts + MAX_AGE_MS >= now)
}

#[cfg(test)]
mod tests {
    /// Linux (#1293) : une bannière fermée tôt par le bureau retient le son,
    /// sans lire le réglage du bureau ; restée ouverte, le réglage décide.
    #[test]
    fn le_son_d_une_banniere_suit_le_bureau() {
        let unread = || panic!("réglage du bureau lu pour une bannière déjà fermée");
        assert_eq!(SoundOutcome::decide(true, unread), SoundOutcome::DroppedByDesktop);
        assert_eq!(SoundOutcome::decide(false, || true), SoundOutcome::DesktopSilenced);
        assert_eq!(SoundOutcome::decide(false, || false), SoundOutcome::Requested);
    }

    /// Linux (#1293) : chaque issue du son a sa ligne du journal, distincte des
    /// autres, et le délai qu'elle cite est celui qu'attend le moteur.
    #[test]
    fn chaque_issue_du_son_a_sa_ligne_du_journal() {
        use SoundOutcome::*;
        assert_eq!(Unwanted.log_line(), "bannière montrée sans son\u{a0}: «\u{a0}Jouer un son\u{a0}» est décoché");
        assert_eq!(
            DroppedByDesktop.log_line(),
            "son de la bannière retenu\u{a0}: le bureau l'a fermée en moins de 300\u{a0}ms"
        );
        assert_eq!(
            DesktopSilenced.log_line(),
            "son de la bannière retenu\u{a0}: un réglage du bureau coupe les bannières"
        );
        assert_eq!(Requested.log_line(), "son de la bannière demandé à la page");
        assert_eq!(sound::DROPPED_WITHIN.as_millis(), 300, "la ligne du journal cite le délai");
    }

    /// « Répondre » sur une bannière (#967) : la réponse part dans le fil du
    /// message signalé, s'il en a un, même quand il est resté chiffré.
    #[test]
    fn la_reponse_a_une_banniere_part_dans_le_fil_du_message() {
        let event = |kind: &str, content: serde_json::Value| -> AnySyncTimelineEvent {
            serde_json::from_value(serde_json::json!({
                "type": kind, "sender": "@autre:exemple.org", "event_id": "$message", "origin_server_ts": 1,
                "content": content,
            }))
            .unwrap()
        };
        let in_thread = serde_json::json!({ "rel_type": "m.thread", "event_id": "$racine" });
        let text = |relation: Option<&serde_json::Value>| {
            let mut content = serde_json::json!({ "msgtype": "m.text", "body": "Bonjour" });
            if let Some(relation) = relation {
                content["m.relates_to"] = relation.clone();
            }
            event("m.room.message", content)
        };
        assert_eq!(thread_root(&text(None)), None);
        assert_eq!(thread_root(&text(Some(&in_thread))).as_deref(), Some("$racine"));
        // Une réponse citée dans le canal n'est pas un fil.
        let quoted = serde_json::json!({ "m.in_reply_to": { "event_id": "$question" } });
        assert_eq!(thread_root(&text(Some(&quoted))), None);
        let encrypted = event(
            "m.room.encrypted",
            serde_json::json!({
                "algorithm": "m.megolm.v1.aes-sha2", "ciphertext": "AwgAEnACgAkLmt6qF84IK++J7UDH2Za1YVchHyprqTqsg",
                "device_id": "APPAREIL", "sender_key": "IlRMeOPX2e0MurIyfWEucYBRVOEEUMrOHqn/8mLqMjA",
                "session_id": "session", "m.relates_to": in_thread,
            }),
        );
        assert_eq!(thread_root(&encrypted).as_deref(), Some("$racine"));
    }

    /// Une vraie réponse dans un fil (`is_falling_back` faux) perd sa citation
    /// de repli dans la bannière, identifiant de l'auteur cité compris ; un
    /// message de fil, qui porte un `m.in_reply_to` de repli, garde ses lignes
    /// citées tapées.
    #[test]
    fn la_banniere_d_une_reponse_de_fil_n_a_pas_sa_citation_de_repli() {
        let said = |body: &str, falling_back: bool| {
            let event: AnySyncTimelineEvent = serde_json::from_value(serde_json::json!({
                "type": "m.room.message", "sender": "@paul:exemple.org", "event_id": "$r", "origin_server_ts": 1,
                "content": {
                    "msgtype": "m.text", "body": body,
                    "m.relates_to": {
                        "rel_type": "m.thread", "event_id": "$racine", "is_falling_back": falling_back,
                        "m.in_reply_to": { "event_id": "$q" },
                    },
                },
            }))
            .unwrap();
            match describe(&event) {
                Some(What::Says(text)) => text,
                other => panic!("bannière inattendue : {}", other.is_some()),
            }
        };
        assert_eq!(said("> <@julie:exemple.org> On se voit ?\n\nOui, à 14 h", false), "Oui, à 14 h");
        assert_eq!(said("> <3 merci\n\nÀ tous", true), "<3 merci À tous");
        // Une réponse montrée dans le fil (Element Android) porte sa citation sous le repli de fil.
        assert_eq!(said("> <@julie:exemple.org> Le badge marche ?\n\nOui, à 14 h", true), "Oui, à 14 h");
    }

    /// Le fil voyage dans l'identifiant de la bannière : elle reste dans le
    /// centre de notifications après une relance d'Alpaga.
    #[test]
    fn l_identifiant_d_une_banniere_garde_le_fil_de_son_message() {
        let in_thread = BannerReply { thread_root: Some("$racine:exemple.org".to_owned()) };
        let id = banner_id(42, 7, Some(&in_thread));
        assert_eq!(id, "alpaga-42-7 $racine:exemple.org");
        assert_eq!(banner_thread(&id), Some("$racine:exemple.org"));
        // Dans le canal, ou sans réponse possible : l'identifiant d'avant.
        for reply in [Some(&BannerReply::default()), None] {
            let id = banner_id(42, 8, reply);
            assert_eq!(id, "alpaga-42-8");
            assert_eq!(banner_thread(&id), None);
        }
        // Un identifiant d'une autre forme ne désigne aucun fil.
        assert_eq!(banner_thread("alpaga-42-9 pas un message"), None);
    }

    #[test]
    fn une_reponse_vide_ne_part_pas() {
        assert_eq!(reply_text("  D'accord, à demain \n").as_deref(), Some("D'accord, à demain"));
        assert_eq!(reply_text(" \n\t"), None);
        assert_eq!(reply_text(""), None);
    }

    #[test]
    fn sortie_de_veille_quelques_bannieres_puis_une_seule() {
        let mut wake = WakeCatchUp::new(0);
        // Lu ailleurs, ou ni mention ni message direct : rien, et pas compté.
        assert!(!wake.admit(true, true));
        assert!(!wake.admit(false, false));
        assert_eq!(wake.summary(), None);
        assert!((0..WAKE_BANNERS).all(|_| wake.admit(false, true)));
        assert!(!wake.admit(false, true));
        assert_eq!(wake.summary().as_deref(), Some("Un autre message reçu pendant la veille vous attend."));
        assert!(!wake.admit(false, true));
        assert_eq!(wake.summary().as_deref(), Some("2 autres messages reçus pendant la veille vous attendent."));
    }

    use super::*;

    /// « Ne pas déranger » (#645) : jusqu'à son heure de fin, ou sans fin.
    #[test]
    fn ne_pas_deranger_jusqu_a_son_heure() {
        let until = DoNotDisturb { until: Some(1_000) };
        assert!(until.active_at(999));
        assert!(!until.active_at(1_000));
        assert!(DoNotDisturb { until: None }.active_at(u64::MAX));
        // Le réglage se relit tel qu'il a été écrit, et un fichier d'avant #645 n'en a pas.
        let saved = Saved { do_not_disturb: Some(until), ..Saved::default() };
        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(json["doNotDisturb"], serde_json::json!({ "until": 1_000 }));
        let back: Saved = serde_json::from_value(json).unwrap();
        assert_eq!(back.do_not_disturb, Some(until));
        let before: Saved = serde_json::from_value(serde_json::json!({ "closeHintShown": true })).unwrap();
        assert_eq!(before.do_not_disturb, None);
    }

    /// Les heures choisies (#1813) : absentes d'un fichier d'avant, gardées avec
    /// les autres réglages, et oubliées seules si elles ne se lisent pas.
    #[test]
    fn les_heures_choisies_dans_le_fichier_des_reglages() {
        let read = |hours: serde_json::Value| -> NotificationPrefs {
            serde_json::from_value(serde_json::json!({ "sound": false, "volume": 40, "hours": hours })).unwrap()
        };
        let written = serde_json::json!({ "enabled": true, "days": [1, 2], "from": "09:00", "to": "18:00" });
        let prefs = read(written.clone());
        assert_eq!(serde_json::to_value(prefs).unwrap()["hours"], written);
        for hours in [serde_json::Value::Null, serde_json::json!("9 h"), serde_json::json!({ "enabled": true })] {
            let prefs = read(hours);
            assert_eq!((prefs.hours, prefs.sound, prefs.volume), (None, false, 40));
        }
        let before: NotificationPrefs = serde_json::from_value(serde_json::json!({ "sound": false })).unwrap();
        assert_eq!(before.hours, None);
        assert!(serde_json::to_value(before).unwrap().get("hours").is_none());
    }
    use crate::model::Channel;

    /// Un canal de la liste, avec ce qui compte pour la pastille.
    fn channel(kind: &'static str, unread: bool, mentions: u64, notify: Option<NotifyMode>) -> Channel {
        Channel {
            id: format!("!{kind}-{unread}-{mentions}:localhost"),
            team_ids: Vec::new(),
            name: kind.to_owned(),
            avatar: None,
            kind,
            own_server_only: false,
            peer: None,
            external: None,
            encrypted: true,
            topic: String::new(),
            member_count: 2,
            unread,
            unread_count: u64::from(unread),
            mentions,
            unread_threads: Vec::new(),
            unread_thread_ts: Default::default(),
            favourite: false,
            low_priority: false,
            notify,
            ignore_room_mention: false,
            call_participants: 0,
            invited: false,
            order: 0,
            section: None,
            hidden: false,
            aliases: Vec::new(),
            replaced_by: None,
        }
    }

    fn badge(channels: Vec<Channel>) -> u32 {
        badge_count(&RoomsUpdate { channels, ..RoomsUpdate::default() })
    }

    /// Un salon de la liste, lu ou non, sous cet identifiant.
    fn room(id: &str, unread: bool, mentions: u64) -> Channel {
        Channel { id: id.to_owned(), ..channel("team", unread, mentions, None) }
    }

    fn listed(channels: Vec<Channel>) -> RoomsUpdate {
        RoomsUpdate { channels, ..RoomsUpdate::default() }
    }

    fn ids(shown: &Shown) -> Vec<i32> {
        shown.saved().into_iter().map(|shown| shown.id).collect()
    }

    /// Android (#491) : les notifications d'un salon lu sont retirées, celles
    /// d'un salon qui a encore du non-lu restent.
    #[test]
    fn notifications_retirees_quand_le_salon_est_lu() {
        let posted = Instant::now();
        let later = posted + SETTLE;
        let mut shown = Shown::default();
        shown.add("!lu:localhost", 1, posted);
        shown.add("!non-lu:localhost", 2, posted);
        shown.add("!lu:localhost", 3, posted);
        shown.add("!mention:localhost", 4, posted);
        shown.add("!invitation:localhost", 5, posted);
        shown.add("!absent:localhost", 6, posted);
        let update = listed(vec![
            room("!lu:localhost", false, 0),
            room("!non-lu:localhost", true, 0),
            // Une mention sans non-lu : un canal en sourdine, par exemple.
            room("!mention:localhost", false, 1),
            Channel { invited: true, ..room("!invitation:localhost", false, 0) },
            room("!autre:localhost", false, 0),
        ]);
        assert_eq!(shown.read(&update, later), [1, 3]);
        // Le salon absent de la liste garde la sienne : la liste peut être incomplète.
        assert_eq!(ids(&shown), [2, 4, 5, 6]);
        // Rien de plus la fois suivante.
        assert_eq!(shown.read(&update, later), [] as [i32; 0]);

        // Lu à son tour, invitation acceptée, mention lue : tout part.
        let update = listed(vec![
            room("!non-lu:localhost", false, 0),
            room("!mention:localhost", false, 0),
            room("!invitation:localhost", false, 0),
        ]);
        assert_eq!(shown.read(&update, later), [2, 4, 5]);
        assert_eq!(ids(&shown), [6]);
    }

    /// Mac (#787) : la première liste retire les bannières de tous les salons
    /// lus, laissées peut-être par un lancement précédent ; ensuite, seulement
    /// celles des salons qui en ont reçu, une fois lus.
    #[test]
    fn bannieres_du_mac_retirees_quand_le_salon_est_lu() {
        let posted = Instant::now();
        let later = posted + SETTLE;
        let mut banners = Banners::default();
        banners.add("!non-lu:localhost", posted);
        let update = listed(vec![
            room("!ancien:localhost", false, 0),
            room("!non-lu:localhost", true, 0),
            room("!mention:localhost", false, 1),
        ]);
        assert_eq!(banners.read(&update, later), ["!ancien:localhost"]);
        // Ensuite, un salon lu sans bannière de ce lancement ne demande rien.
        assert!(banners.read(&update, later).is_empty());

        // La bannière arrive, puis le salon est lu ailleurs.
        let update = listed(vec![room("!non-lu:localhost", false, 0), room("!ancien:localhost", false, 0)]);
        assert_eq!(banners.read(&update, later), ["!non-lu:localhost"]);
        assert!(banners.read(&update, later).is_empty());
    }

    /// Mac : une liste calculée juste après la bannière ne la retire pas.
    #[test]
    fn banniere_du_mac_gardee_par_une_liste_trop_ancienne() {
        let posted = Instant::now();
        let mut banners = Banners::default();
        banners.add("!salon:localhost", posted);
        let read = listed(vec![room("!salon:localhost", false, 0)]);
        assert!(banners.read(&read, posted + SETTLE - Duration::from_millis(1)).is_empty());
        assert_eq!(banners.read(&read, posted + SETTLE), ["!salon:localhost"]);
        banners.add("!salon:localhost", posted);
        banners.clear();
        assert!(banners.read(&read, posted + SETTLE).is_empty());
    }

    /// Une liste calculée avant le message, ou juste après, dit encore le salon
    /// lu : elle ne retire pas la notification qui vient d'être affichée.
    #[test]
    fn notification_gardee_par_une_liste_trop_ancienne() {
        let posted = Instant::now();
        let mut shown = Shown::default();
        shown.add("!salon:localhost", 1, posted);
        let read = listed(vec![room("!salon:localhost", false, 0)]);
        assert_eq!(shown.read(&read, posted - Duration::from_secs(1)), [] as [i32; 0]);
        assert_eq!(shown.read(&read, posted + SETTLE - Duration::from_millis(1)), [] as [i32; 0]);
        assert_eq!(ids(&shown), [1]);
        // La liste recalculée ensuite (`matrix.rs`) : le salon est non lu, puis lu ailleurs.
        let unread = listed(vec![room("!salon:localhost", true, 0)]);
        assert_eq!(shown.read(&unread, posted + SETTLE), [] as [i32; 0]);
        assert_eq!(shown.read(&read, posted + SETTLE), [1]);
        assert!(ids(&shown).is_empty());
    }

    /// Alpaga redémarré : les notifications qu'il avait laissées affichées sont
    /// retrouvées, et retirées dès la première liste si leur salon a été lu.
    #[test]
    fn notifications_d_avant_le_redemarrage() {
        let posted = Instant::now();
        let mut before = Shown::default();
        before.add("!lu:localhost", 7, posted);
        before.add("!non-lu:localhost", 8, posted);
        let saved = Saved { displayed: before.saved(), ..Saved::default() };
        let json = serde_json::to_string(&saved).unwrap();
        assert!(json.contains(r#""displayed":[{"room":"!lu:localhost","id":7},{"room":"!non-lu:localhost","id":8}]"#));

        let saved: Saved = serde_json::from_str(&json).unwrap();
        let mut shown = Shown::restore(&saved.displayed);
        let update = listed(vec![room("!lu:localhost", false, 0), room("!non-lu:localhost", true, 0)]);
        // Sans attendre : aucun message n'est en route pour elles.
        assert_eq!(shown.read(&update, posted), [7]);
        assert_eq!(ids(&shown), [8]);

        // Rien d'affiché : rien dans le fichier, et un fichier d'avant #491 se lit.
        assert!(!serde_json::to_string(&Saved::default()).unwrap().contains("displayed"));
        let old: Saved = serde_json::from_str(r#"{"seenUntil":12}"#).unwrap();
        assert!(old.displayed.is_empty());
    }

    /// Fin de session : toutes les notifications partent. Au-delà de ce
    /// qu'Android garde affiché, les plus anciennes sont oubliées.
    #[test]
    fn notifications_fin_de_session_et_plafond() {
        let posted = Instant::now();
        let mut shown = Shown::default();
        for id in 0..i32::try_from(MAX_DISPLAYED).unwrap() + 2 {
            shown.add("!salon:localhost", id, posted);
        }
        assert_eq!(ids(&shown).len(), MAX_DISPLAYED);
        assert_eq!(ids(&shown)[0], 2);
        assert_eq!(shown.clear().len(), MAX_DISPLAYED);
        assert!(ids(&shown).is_empty());
        assert!(shown.clear().is_empty());
    }

    /// Les numéros suivent l'heure, restent positifs et loin de celui du
    /// service d'arrière-plan (205 000).
    #[test]
    fn numeros_des_notifications() {
        assert_eq!(first_id(0), 1_000_000);
        assert_eq!(first_id(1_797_700_000_999), 1_000_000 + 797_700_000);
        assert!(first_id(1_797_700_001_000) > first_id(1_797_700_000_999));
        assert!(first_id(u64::MAX) > 1_000_000);
        assert!(first_id(u64::MAX).checked_add(1_000_000).is_some());
    }

    #[test]
    fn pastille_selon_le_reglage_de_chaque_canal() {
        // Par défaut : une conversation privée compte pour ses messages non lus (un ici),
        // un canal pour ses mentions.
        assert_eq!(badge(vec![channel("dm", true, 0, None), channel("team", true, 0, None)]), 1);
        assert_eq!(badge(vec![channel("group", true, 0, None), channel("team", true, 2, None)]), 3);
        // Tous les messages : un canal reste un canal, il compte pour ses
        // mentions (le rouge est pour les mentions) ; une conversation privée
        // reste une conversation privée.
        assert_eq!(badge(vec![channel("team", true, 0, Some(NotifyMode::All))]), 0);
        assert_eq!(badge(vec![channel("forum", true, 3, Some(NotifyMode::All))]), 3);
        assert_eq!(badge(vec![channel("dm", true, 0, Some(NotifyMode::All))]), 1);
        // Mentions et mots-clés : la conversation compte comme un canal.
        assert_eq!(badge(vec![channel("dm", true, 0, Some(NotifyMode::Mentions))]), 0);
        assert_eq!(badge(vec![channel("dm", true, 1, Some(NotifyMode::Mentions))]), 1);
        // Coupé : le moteur n'y voit ni non-lu ni mention.
        assert_eq!(badge(vec![channel("dm", false, 0, Some(NotifyMode::Mute))]), 0);
    }

    /// Dans une conversation privée, chaque message compte comme une mention
    /// (#491) : la pastille compte ses messages non lus, pas un par
    /// conversation.
    #[test]
    fn pastille_des_messages_des_conversations_privees() {
        let with = |kind, unread_count, mentions, notify| Channel {
            unread_count,
            ..channel(kind, unread_count > 0, mentions, notify)
        };
        assert_eq!(badge(vec![with("dm", 3, 0, None), with("group", 2, 0, None)]), 5);
        // Jamais moins que ses mentions.
        assert_eq!(badge(vec![with("dm", 1, 2, None)]), 2);
        // Un canal : ses mentions seulement, quel que soit le nombre de ses non-lus.
        assert_eq!(badge(vec![with("team", 7, 0, None), with("forum", 7, 1, None)]), 1);
        // « Tous les messages » ne fait pas d'un canal une conversation privée.
        assert_eq!(
            badge(vec![with("team", 4, 0, Some(NotifyMode::All)), with("forum", 4, 1, Some(NotifyMode::All))]),
            1
        );
        assert_eq!(badge(vec![with("group", 4, 0, Some(NotifyMode::All))]), 4);
        // « Mentions et mots-clés » : la conversation compte comme un canal.
        assert_eq!(badge(vec![with("dm", 4, 0, Some(NotifyMode::Mentions))]), 0);
    }

    /// Conversation privée non lue sans message compté. Marquée non lue à la
    /// main : la liste montre un point, sans nombre, et l'icône ne compte
    /// rien. Une réponse de fil seule ne compte pas non plus (#502).
    #[test]
    fn pastille_d_une_conversation_non_lue_sans_message_compte() {
        let marked = Channel { unread_count: 0, ..channel("dm", true, 0, None) };
        assert_eq!(badge(vec![marked.clone()]), 0);
        let thread = Channel { unread_threads: vec!["$fil".to_owned()], ..marked.clone() };
        assert_eq!(badge(vec![thread.clone()]), 0);
        // Avec des messages comptés, leur nombre.
        assert_eq!(badge(vec![Channel { unread_count: 3, ..thread.clone() }]), 3);
        // Dans un canal, un fil non lu ne fait pas une mention.
        assert_eq!(badge(vec![Channel { kind: "team", ..thread }]), 0);
        // Marquée non lue, à côté d'une mention ailleurs : la mention seule.
        assert_eq!(badge(vec![marked, channel("team", true, 2, None)]), 2);
    }

    /// iPhone (#491) : l'icône de l'app ne montre qu'un nombre. Le point des
    /// autres non-lus n'y est pas : l'icône reste sans pastille.
    #[test]
    fn iphone_le_nombre_sans_le_point() {
        assert_eq!(Badge::Count(3).number(), 3);
        assert_eq!(Badge::Dot.number(), 0);
        assert_eq!(Badge::Nothing.number(), 0);
    }

    /// Le message envoyé à iOS pour poser ce nombre existe, avec les types
    /// que le code lui passe : UserNotifications est le même sur Mac.
    #[cfg(target_os = "macos")]
    #[test]
    fn iphone_le_message_de_la_pastille_existe() {
        let class = ios::center_class().expect("classe UNUserNotificationCenter");
        class
            .verify_sel::<(isize, Option<&ios::Done>), ()>(objc2::sel!(setBadgeCount:withCompletionHandler:))
            .expect("setBadgeCount:withCompletionHandler:");
    }

    /// La pastille (#358) : le nombre des mentions et des messages privés ;
    /// sans eux, un point pour les autres messages non lus, si le réglage
    /// compte tous les non-lus.
    #[test]
    fn badge_number_or_dot() {
        let unread = |mentions, messages| Unread { mentions, messages };
        for counts in [BadgeCount::All, BadgeCount::Mentions] {
            assert_eq!(super::badge(unread(0, 0), counts), Badge::Nothing);
            // Une mention ou un message privé : leur nombre, dans les deux cas.
            assert_eq!(super::badge(unread(2, 9), counts), Badge::Count(2));
        }
        // Des messages ordinaires seulement : un point, ou rien comme avant #358.
        assert_eq!(super::badge(unread(0, 7), BadgeCount::All), Badge::Dot);
        assert_eq!(super::badge(unread(0, 7), BadgeCount::Mentions), Badge::Nothing);
    }

    /// Par défaut, la pastille compte tous les non-lus (le point). Un fichier
    /// de réglages d'avant #358 garde la pastille d'avant : les mentions et les
    /// messages privés seulement.
    #[test]
    fn badge_setting_defaults() {
        assert_eq!(NotificationPrefs::default().badge, BadgeCount::All);
        let old: NotificationPrefs = serde_json::from_str(r#"{"enabled":true,"sound":false,"preview":true}"#).unwrap();
        assert_eq!(old.badge, BadgeCount::Mentions);
        assert!(!old.sound);
        let saved: Saved =
            serde_json::from_str(r#"{"notifications":{"enabled":true,"sound":true,"preview":false}}"#).unwrap();
        assert_eq!(saved.notifications.badge, BadgeCount::Mentions);
        let fresh: Saved = serde_json::from_str("{}").unwrap();
        assert_eq!(fresh.notifications.badge, BadgeCount::All);
        for (json, counts) in
            [(r#"{"badge":"all"}"#, BadgeCount::All), (r#"{"badge":"mentions"}"#, BadgeCount::Mentions)]
        {
            assert_eq!(serde_json::from_str::<NotificationPrefs>(json).unwrap().badge, counts);
        }
        assert_eq!(serde_json::to_value(NotificationPrefs::default()).unwrap()["badge"], "all");
    }

    /// Le son des bannières (#993) : un fichier de réglages d'avant lui prend le
    /// volume par défaut et le son d'Alpaga ; un volume au-delà de 100, écrit à
    /// la main ou reçu de la page, vaut 100, sans faire perdre les autres réglages.
    #[test]
    fn sound_settings_defaults_and_bounds() {
        let old: Saved =
            serde_json::from_str(r#"{"notifications":{"enabled":true,"sound":true,"preview":true,"badge":"all"}}"#)
                .unwrap();
        assert_eq!(old.notifications.volume, sound::DEFAULT_VOLUME);
        assert_eq!(old.custom_sound, None);
        let written = serde_json::to_value(&old).unwrap();
        assert_eq!(written["notifications"]["volume"], sound::DEFAULT_VOLUME);
        assert!(written.get("customSound").is_none(), "{written}");
        for (asked, kept) in [(0, 0), (35, 35), (100, 100), (101, 100), (255, 100), (300, 100), (u64::MAX, 100)] {
            let json =
                format!(r#"{{"notifications":{{"sound":false,"volume":{asked}}},"doNotDisturb":{{"until":null}}}}"#);
            let saved: Saved = serde_json::from_str(&json).unwrap_or_else(|e| panic!("volume {asked} : {e}"));
            assert_eq!(saved.notifications.volume, kept, "volume {asked}");
            assert!(!saved.notifications.sound, "les autres réglages restent (volume {asked})");
            assert!(saved.do_not_disturb.is_some(), "« Ne pas déranger » reste (volume {asked})");
            let prefs: NotificationPrefs = serde_json::from_str(&format!(r#"{{"volume":{asked}}}"#)).unwrap();
            assert_eq!(prefs.cue(None).volume, kept, "son joué au volume {asked}");
        }
    }

    /// Ce que la page reçoit et renvoie (#993) : le son choisi est montré avec
    /// les réglages, joué avec son type, et ignoré quand la page renvoie les
    /// réglages ; il ne change que par ses propres commandes. Le moteur dit à la
    /// page s'il joue lui-même le son (Linux).
    #[test]
    fn custom_sound_is_shown_played_and_never_set_by_prefs() {
        let chosen = sound::Chosen { name: "Cloche.ogg".to_owned(), mime: "audio/ogg".to_owned() };
        let prefs = NotificationPrefs { volume: 40, ..NotificationPrefs::default() };
        let view =
            serde_json::to_value(PrefsView { prefs, custom_sound: Some(chosen.clone()), own_sound: true }).unwrap();
        assert_eq!(view["volume"], 40);
        assert_eq!(view["ownSound"], true);
        assert_eq!(view["customSound"], serde_json::json!({ "name": "Cloche.ogg", "type": "audio/ogg" }));
        assert_eq!(
            serde_json::to_value(PrefsView { prefs, custom_sound: None, own_sound: false }).unwrap()["customSound"],
            serde_json::Value::Null
        );
        assert_eq!(prefs.cue(Some(&chosen)), sound::Cue { volume: 40, custom: Some("audio/ogg".to_owned()) });
        assert_eq!(prefs.cue(None), sound::Cue { volume: 40, custom: None });
        // La page renvoie les réglages avec le son choisi : il n'y entre pas.
        let back: NotificationPrefs = serde_json::from_value(view).unwrap();
        assert_eq!(back, prefs);
    }

    /// Une erreur de fichier se montre sans son chemin, qui contient le nom de
    /// la session ; le détail reste dans le journal (#993).
    #[test]
    fn file_errors_are_shown_without_their_path() {
        let error = anyhow::anyhow!("No such file").context("écriture de /home/camille/.config/alpaga/son");
        let shown = hidden_path(error, "Le son n’a pas pu être enregistré.");
        assert_eq!(format!("{shown:#}"), "Le son n’a pas pu être enregistré.");
    }

    /// Un son choisi dont le fichier manque, ou n'est qu'un lien, est oublié :
    /// la page joue alors le son d'Alpaga au lieu de rester muette (#993).
    #[test]
    fn missing_custom_sound_is_forgotten() {
        let dir = std::env::temp_dir().join(format!("alpaga-oubli-{}", crate::storage::random_hex(8).unwrap()));
        assert!(!dir.exists());
        let chosen = || Some(sound::Chosen { name: "a.ogg".to_owned(), mime: "audio/ogg".to_owned() });
        let mut saved = Saved { custom_sound: chosen(), ..Saved::default() };
        assert!(forget_missing_sound(&mut saved, Some(&dir)), "fichier absent");
        assert_eq!(saved.custom_sound, None);
        assert!(!forget_missing_sound(&mut saved, Some(&dir)), "rien à oublier");
        sound::write(&dir, b"son").unwrap();
        let mut saved = Saved { custom_sound: chosen(), ..Saved::default() };
        assert!(!forget_missing_sound(&mut saved, Some(&dir)), "fichier présent");
        assert_eq!(saved.custom_sound, chosen());
        assert!(forget_missing_sound(&mut saved, None), "pas de dossier des réglages");
        #[cfg(unix)]
        {
            sound::remove(&dir).unwrap();
            std::fs::write(dir.join("ailleurs"), b"x").unwrap();
            std::os::unix::fs::symlink(dir.join("ailleurs"), sound::path(&dir)).unwrap();
            let mut saved = Saved { custom_sound: chosen(), ..Saved::default() };
            assert!(forget_missing_sound(&mut saved, Some(&dir)), "un lien n'est pas le son choisi");
        }
    }

    /// La pastille ne change que pendant une session : un compte parti avant
    /// la déconnexion, et arrivé après, ne réaffiche pas la pastille remise à
    /// zéro (#372).
    #[test]
    fn badge_after_session_end() {
        let unread = |mentions, messages| Unread { mentions, messages };
        let mut badge = BadgeState::default();
        assert_eq!(badge.set(unread(2, 0), BadgeCount::All), None, "avant la session");
        badge.open = true;
        assert_eq!(badge.set(unread(3, 0), BadgeCount::All), Some((Badge::Count(3), None)));
        assert_eq!(badge.set(unread(3, 5), BadgeCount::All), None, "rien de changé");
        assert_eq!(badge.close(), Some((Badge::Nothing, Some(Badge::Count(3)))));
        // Les non-lus en retard : sans effet, et le réglage n'y change rien.
        assert_eq!(badge.set(unread(3, 0), BadgeCount::All), None);
        assert_eq!(badge.refresh(BadgeCount::Mentions), None);
        assert_eq!(badge.shown, Some(Badge::Nothing));
        // Session suivante : le point, puis rien selon le réglage, puis le point du retour.
        badge.open = true;
        assert_eq!(badge.set(unread(0, 4), BadgeCount::All), Some((Badge::Dot, Some(Badge::Nothing))));
        assert_eq!(badge.refresh(BadgeCount::Mentions), Some((Badge::Nothing, Some(Badge::Dot))));
        assert_eq!(
            badge.refresh(BadgeCount::All),
            Some((Badge::Dot, Some(Badge::Nothing))),
            "retour à tous les non-lus"
        );
        assert_eq!(badge.close(), Some((Badge::Nothing, Some(Badge::Dot))));
    }

    /// Le réglage de la pastille se lit sous son verrou (#1550) : lu avant, celui
    /// d'avant « mentions seules » — choisi pendant ce temps — refaisait apparaître
    /// le point. Les verrous tiennent lieu de rendez-vous entre les deux fils, sans
    /// attente chronométrée : l'essai retient les réglages, les non-lus attendent,
    /// et le réglage change avant d'être rendu. Lu hors du verrou, l'essai tombe :
    /// les non-lus attendraient les réglages sans avoir pris le leur.
    #[test]
    fn badge_reads_the_setting_under_its_lock() {
        let desk = std::sync::Arc::new(TestDesk::default());
        let alerts = std::sync::Arc::new(Alerts::for_test(desk));
        alerts.badge.lock().unwrap().open = true;
        assert_eq!(alerts.prefs().badge, BadgeCount::All, "réglage de départ");
        // Les réglages sont retenus : qui veut les lire attend.
        let mut saved = alerts.saved.lock().unwrap();
        let unread = Unread { mentions: 0, messages: 1 };
        let reader = std::thread::spawn({
            let alerts = alerts.clone();
            move || alerts.set_badge(unread)
        });

        // Les non-lus prennent leur verrou avant de lire le réglage, et le gardent.
        let deadline = Instant::now() + Duration::from_secs(10);
        while alerts.badge.try_lock().is_ok() {
            assert!(Instant::now() < deadline, "la pastille attend les réglages sans tenir son verrou");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Le réglage change pendant l'attente : mentions seules.
        saved.notifications.badge = BadgeCount::Mentions;
        drop(saved);
        reader.join().unwrap();

        // Les mêmes non-lus, un message ordinaire : rien, puisque le réglage le dit.
        assert_eq!(alerts.badge.lock().unwrap().shown, Some(Badge::Nothing));
        assert_eq!(alerts.prefs().badge, BadgeCount::Mentions);
    }

    #[test]
    fn fresh_messages() {
        let now = 100 * 60 * 60_000;
        let started = now - 60_000;
        // Au premier plan : juste avant le lancement, ou des dix dernières minutes.
        assert!(is_fresh(now - 5_000, now, Some(started), 0, false));
        assert!(!is_fresh(started - BEFORE_START_MS - 1, now, Some(started), 0, false));
        assert!(!is_fresh(now - 5_000, now, None, 0, false));
        // Réveil en arrière-plan : tout ce qui suit le passage en arrière-plan,
        // jusqu'à un jour.
        let seen = now - 3 * 60 * 60_000;
        assert!(is_fresh(seen + 1, now, Some(now), seen, true));
        assert!(!is_fresh(seen, now, Some(now), seen, true));
        assert!(!is_fresh(now - CATCH_UP_MAX_MS - 1, now, Some(now), 0, true));
        // Déjà signalé par un réveil : pas de seconde bannière au premier plan.
        assert!(!is_fresh(now - 5_000, now, Some(started), now - 1_000, false));
    }

    /// Un événement reçu, avec ce contenu.
    fn received(kind: &str, content: serde_json::Value) -> AnySyncTimelineEvent {
        serde_json::from_value(serde_json::json!({
            "type": kind, "sender": "@autre:exemple.org", "event_id": "$message", "origin_server_ts": 1,
            "content": content,
        }))
        .unwrap()
    }

    /// Texte de la bannière d'un message dans un canal, avec ou sans son
    /// contenu selon le réglage.
    fn banner(event: &AnySyncTimelineEvent, preview: bool) -> String {
        compose(describe(event).unwrap(), "Julie", "DNU", false, false, preview).1
    }

    #[test]
    fn banner_text_is_one_short_line() {
        assert_eq!(clean("  plusieurs\n lignes  "), "plusieurs lignes");
        assert_eq!(clean(&"a".repeat(300)).chars().count(), 200);
    }

    /// La bannière montre le texte sans les marques de mise en forme (#1145),
    /// ni la citation que les anciens clients recopient en tête.
    #[test]
    fn banner_text_without_markdown() {
        let text = |body: &str| received("m.room.message", serde_json::json!({ "msgtype": "m.text", "body": body }));
        assert_eq!(
            banner(&text("**Réunion** : [le plan](https://exemple.gouv.fr), `salle_b`"), true),
            "Julie\u{a0}: Réunion : le plan, salle_b"
        );
        let reply = |body: &str| {
            received(
                "m.room.message",
                serde_json::json!({
                    "msgtype": "m.text", "body": body,
                    "m.relates_to": { "m.in_reply_to": { "event_id": "$cite" } },
                }),
            )
        };
        assert_eq!(
            banner(&reply("> <@julie:exemple.gouv.fr> On se voit ?\n\nOui, à 14 h"), true),
            "Julie\u{a0}: Oui, à 14 h"
        );
        assert_eq!(
            banner(&reply("> * <@julie:exemple.gouv.fr> applaudit\n\nMoi aussi"), true),
            "Julie\u{a0}: Moi aussi"
        );
        assert_eq!(
            banner(&reply("> une vraie citation\n\nma réponse"), true),
            "Julie\u{a0}: une vraie citation ma réponse"
        );
        // La citation de repli se reconnaît à sa première ligne, qui cite l'auteur par son
        // identifiant, quelle que soit la relation ; d'autres lignes citées ont été tapées.
        assert_eq!(
            banner(&text("> <@julie:exemple.gouv.fr> On se voit ?\n\nOui, à 14 h"), true),
            "Julie\u{a0}: Oui, à 14 h"
        );
        assert_eq!(banner(&text("> <3 merci\n\nÀ tous"), true), "Julie\u{a0}: <3 merci À tous");
        let emote = serde_json::json!({ "msgtype": "m.emote", "body": "part en *réunion*" });
        assert_eq!(banner(&received("m.room.message", emote), true), "Julie part en réunion");
        // Un passage masqué par son auteur le reste.
        let spoiler = serde_json::json!({
            "msgtype": "m.text", "body": "Le code : 1234", "format": "org.matrix.custom.html",
            "formatted_body": "Le code : <span data-mx-spoiler>1234</span>",
        });
        assert_eq!(banner(&received("m.room.message", spoiler), true), "Julie\u{a0}: Le code : Texte masqué");
    }

    /// Le réglage qui masque le contenu : rien du message, mis en forme ou non
    /// (#1145).
    #[test]
    fn banner_with_hidden_content_shows_nothing_of_the_message() {
        for kind in ["m.text", "m.emote", "m.notice"] {
            let content = serde_json::json!({
                "msgtype": kind, "body": "**secret**", "format": "org.matrix.custom.html",
                "formatted_body": "<strong>secret</strong>",
            });
            assert_eq!(banner(&received("m.room.message", content), false), "Nouveau message de Julie", "{kind}");
        }
    }

    /// Un message pas encore déchiffré : la bannière dit qu'il y en a un, sans
    /// rien de plus, même quand le contenu est montré (#1145).
    #[test]
    fn banner_of_an_undecrypted_message_shows_nothing_of_it() {
        let encrypted = received(
            "m.room.encrypted",
            serde_json::json!({
                "algorithm": "m.megolm.v1.aes-sha2", "ciphertext": "AwgAEnACgAkLmt6qF84IK++J7UDH2Za1YVchHyprqTqsg",
                "device_id": "APPAREIL", "sender_key": "IlRMeOPX2e0MurIyfWEucYBRVOEEUMrOHqn/8mLqMjA",
                "session_id": "session", "body": "**secret**",
            }),
        );
        for preview in [true, false] {
            assert_eq!(banner(&encrypted, preview), "Nouveau message de Julie");
        }
    }

    #[test]
    fn banner_texts() {
        let says = || What::Says("On se voit ?".to_owned());
        assert_eq!(compose(says(), "Julie", "DNU", true, false, true), ("Julie".into(), "On se voit ?".into()));
        assert_eq!(
            compose(says(), "Julie", "DNU", false, true, true),
            ("DNU".into(), "Julie\u{a0}: On se voit ?".into())
        );
        assert_eq!(compose(says(), "Julie", "DNU", false, true, false), ("DNU".into(), "Julie vous mentionne".into()));
        assert_eq!(compose(says(), "Julie", "DNU", true, false, false), ("Julie".into(), "Nouveau message".into()));
        assert_eq!(
            compose(What::Does("a envoyé une image".into()), "Julie", "DNU", false, false, true),
            ("DNU".into(), "Julie a envoyé une image".into())
        );
        assert_eq!(
            compose(What::Hidden, "Julie", "DNU", false, false, true),
            ("DNU".into(), "Nouveau message de Julie".into())
        );
    }

    /// Un nom, un salon ou un message qui contient un caractère de contrôle du
    /// sens d'écriture n'en garde aucun dans la bannière (#334). Les lettres
    /// arabes et hébraïques restent, comme notre espace insécable.
    #[test]
    fn banner_texts_without_direction_controls() {
        let controls: String = ['\u{061C}', '\u{200E}', '\u{200F}']
            .into_iter()
            .chain('\u{202A}'..='\u{202E}')
            .chain('\u{2066}'..='\u{2069}')
            .collect();
        assert_eq!(controls.chars().count(), 12);
        assert!(controls.chars().all(is_direction_control));
        assert_eq!(without_direction_controls(&format!("a{controls}b")), "ab");
        // Voisins des contrôles, sans effet sur le sens d'écriture : gardés.
        assert!(!['\u{200B}', '\u{200D}', '\u{2060}', '\u{FEFF}', '\u{a0}'].into_iter().any(is_direction_control));

        // Forçage de droite à gauche (U+202E) dans le nom de l'auteur, isolat
        // (U+2067, U+2069) dans le salon, marque et plongement dans le texte.
        let text = clean("rendez-vous \u{200F}à 14\u{202B}h\u{202C}");
        assert_eq!(text, "rendez-vous à 14h");
        assert_eq!(
            compose(What::Says(text.clone()), "Julie\u{202E}eilA", "\u{2067}DNU\u{2069}", false, false, true),
            ("DNU".into(), "JulieeilA\u{a0}: rendez-vous à 14h".into())
        );
        assert_eq!(compose(What::Says(text), "Julie\u{202E}", "DNU", true, false, true).0, "Julie");
        assert_eq!(compose(What::Hidden, "\u{2066}Julie\u{2069}", "DNU", false, true, true).1, "Julie vous mentionne");
        // Arabe et hébreu : intacts.
        assert_eq!(
            compose(What::Says("שלום".into()), "سلمى\u{200F}", "צוות\u{061C}", false, false, true),
            ("צוות".into(), "سلمى\u{a0}: שלום".into())
        );
        // Un message fait seulement de contrôles : rien à montrer.
        assert_eq!(clean(&controls), "");

        // Invitations : au canal, à l'équipe, à une conversation privée.
        assert_eq!(
            compose_invite("Karim\u{202E}", "canal\u{2068}-projet\u{2069}", false, false),
            ("canal-projet".into(), "Karim vous invite à rejoindre ce canal".into())
        );
        assert_eq!(compose_invite("Karim", "\u{202D}Équipe", false, true).0, "Équipe");
        assert_eq!(
            compose_invite("\u{200E}Karim\u{202E}", "", true, false),
            ("Karim".into(), "Vous invite à une conversation privée".into())
        );
    }

    /// Un nom fait seulement de caractères de contrôle du sens d'écriture ne
    /// cache ni qui écrit ni où (#334) : la personne prend le nom tiré de son
    /// identifiant, le salon un libellé neutre. Les quatre cas de la relecture,
    /// puis les voisins.
    #[test]
    fn banner_says_who_and_where() {
        let id = "@julie.martin-exemple.fr:serveur.exemple";
        let person = |name: &str| crate::matrix::person_name(Some(name), id);
        let says = || What::Says("bonjour".into());
        // Message direct, auteur « U+202E U+2066 ».
        assert_eq!(
            compose(says(), &person("\u{202E}\u{2066}"), "DNU", true, false, true),
            ("Julie Martin".into(), "bonjour".into())
        );
        // Message de canal, canal « U+2066 U+2069 ».
        assert_eq!(
            compose(says(), "Julie", &room_label("\u{2066}\u{2069}".into(), false, &[]), false, false, true),
            ("Canal sans nom".into(), "Julie\u{a0}: bonjour".into())
        );
        // Mention, auteur « U+200F ».
        assert_eq!(
            compose(What::Hidden, &person("\u{200F}"), "DNU", false, true, true),
            ("DNU".into(), "Julie Martin vous mentionne".into())
        );
        // Invitation, auteur « U+202E », canal « U+2068 U+2069 ».
        assert_eq!(
            compose_invite(&person("\u{202E}"), &room_label("\u{2068}\u{2069}".into(), false, &[]), false, false),
            ("Canal sans nom".into(), "Julie Martin vous invite à rejoindre ce canal".into())
        );

        // Invitation à une conversation privée, équipe sans nom lisible, nom
        // fait d'espaces.
        assert_eq!(compose_invite(&person("\u{202E}"), "", true, false).0, "Julie Martin");
        assert_eq!(room_label(" \u{200E}\u{a0}".into(), true, &[]), "Équipe sans nom");
        assert_eq!(person(" \u{a0} "), "Julie Martin");
        // Un nom lisible reste, ses contrôles retirés ensuite par la bannière.
        assert_eq!(person("\u{2067}سلمى\u{2069}"), "\u{2067}سلمى\u{2069}");
        assert_eq!(room_label("DNU".into(), false, &[]), "DNU");
        // Sans nom : celui de l'identifiant. S'il n'a lui-même rien de
        // lisible, l'identifiant entier, dont le serveur reste visible.
        assert_eq!(crate::matrix::person_name(None, id), "Julie Martin");
        let hidden = "@\u{202E}:serveur.exemple";
        assert_eq!(crate::matrix::person_name(Some("\u{2066}"), hidden), hidden);
        assert_eq!(
            compose(says(), &crate::matrix::person_name(None, hidden), "DNU", true, false, true).0,
            "@:serveur.exemple"
        );
    }

    /// Une famille de caractères invisibles par essai (#381) : fait seulement
    /// d'eux, un nom est tenu pour absent ; avec une lettre, il reste.
    #[test]
    fn noms_sans_caractere_visible_par_famille() {
        let familles = [
            ("espaces", " \u{a0}\u{2003}\u{3000}\t"),
            ("contrôles du sens d'écriture", "\u{202E}\u{2066}\u{200F}\u{061C}"),
            ("largeur nulle et joints", "\u{200B}\u{200C}\u{200D}\u{2060}\u{FEFF}"),
            ("autres Default_Ignorable", "\u{00AD}\u{034F}\u{180E}\u{FE0F}\u{E0041}\u{1D173}"),
            ("blancs dessinés", "\u{3164}\u{115F}\u{1160}\u{FFA0}\u{2800}"),
            ("contrôles C0 et C1 (#468)", "\u{1}\u{1B}\u{7F}\u{90}\u{9F}"),
        ];
        for (famille, nom) in familles {
            assert!(!readable(nom), "{famille} : {nom:?} tenu pour lisible");
            assert_eq!(named(nom.to_owned(), UNNAMED_CHANNEL), "Canal sans nom", "{famille}");
            assert!(readable(&format!("{nom}a{nom}")), "{famille} : une lettre ne suffit plus");
        }
        // Un emoji avec son sélecteur de variante reste lisible.
        assert!(readable("❤\u{FE0F}"));
        assert_eq!(named("\u{200B}".to_owned(), UNNAMED_DIRECT), "Conversation sans nom");
        assert_eq!(room_label("\u{3164}".into(), true, &[]), "Équipe sans nom");
        // Une personne : le nom tiré de son identifiant.
        assert_eq!(
            crate::matrix::person_name(Some("\u{2800}\u{200B}"), "@julie.martin-dnu.fr:serveur"),
            "Julie Martin"
        );
    }

    /// Un salon sans nom lisible (#436) : pour un message direct à deux, le nom
    /// de l'autre personne ; pour un groupe, un canal ou une équipe, un libellé
    /// neutre. Un nom lisible reste tel quel.
    #[test]
    fn salon_sans_nom_selon_les_personnes_visees() {
        let julie = "@julie.martin-dnu.fr:serveur".to_owned();
        let karim = "@karim.benali-dnu.fr:serveur".to_owned();
        assert_eq!(room_label("\u{202E}\u{200B}".into(), false, std::slice::from_ref(&julie)), "Julie Martin");
        assert_eq!(room_label("\u{200B}".into(), false, &[julie.clone(), karim]), "Conversation sans nom");
        assert_eq!(room_label("\u{2800}".into(), false, &[]), "Canal sans nom");
        assert_eq!(room_label("\u{3164}".into(), true, &[]), "Équipe sans nom");
        assert_eq!(room_label("Julie M.".into(), false, &[julie]), "Julie M.");
    }
}

/// Mac : bannières par UNUserNotificationCenter. Le greffon de Tauri passe par
/// NSUserNotificationCenter, abandonné par Apple : macOS n'affiche plus ses
/// bannières. Hors du paquet `.app` (`tauri dev`), le greffon reste utilisé.
/// Android : notifications postées et retirées par `SyncService`, en Kotlin.
#[cfg(target_os = "android")]
mod android {
    use jni::{
        JavaVM, jni_sig, jni_str,
        objects::{JClassLoader, JObject, JValue},
    };

    enum Call<'a> {
        Show { id: i32, title: &'a str, body: &'a str },
        Cancel(&'a [i32]),
    }

    /// Affiche une notification de message sous ce numéro
    /// (`SyncService.showMessage`).
    pub fn show(id: i32, title: &str, body: &str) -> jni::errors::Result<()> {
        call(Call::Show { id, title, body })
    }

    /// Retire des notifications de messages encore affichées, d'après leurs
    /// numéros (`SyncService.cancelMessage`) : celles du module de Tauri
    /// comme celles de `show`. Sans effet pour une notification déjà partie.
    pub fn cancel(ids: &[i32]) -> jni::errors::Result<()> {
        call(Call::Cancel(ids))
    }

    fn call(what: Call<'_>) -> jni::errors::Result<()> {
        let ctx = ndk_context::android_context();
        // SAFETY : tao remplit ndk-context une fois pour toutes avec le
        // contexte de l'application, qui vit autant que le processus, même
        // sans activité (voir aussi `storage.rs`).
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
        vm.attach_current_thread(|env| {
            let context = unsafe { JObject::from_raw(env, ctx.context().cast()) };
            // Classe de l'app : depuis un fil lancé par Rust, seul le chargeur
            // de classes de l'app la trouve.
            let loader =
                env.call_method(&context, jni_str!("getClassLoader"), jni_sig!(() -> JClassLoader), &[])?.l()?;
            let loader = env.cast_local::<JClassLoader>(loader)?;
            let name = env.new_string("fr.gouv.social.alpaga.SyncService")?;
            let class = loader.load_class(env, name)?;
            match what {
                Call::Show { id, title, body } => {
                    let title = env.new_string(title)?;
                    let body = env.new_string(body)?;
                    env.call_static_method(
                        &class,
                        jni_str!("showMessage"),
                        jni_sig!((android.content.Context, int, java.lang.String, java.lang.String) -> void),
                        &[JValue::from(&context), JValue::Int(id), JValue::from(&title), JValue::from(&body)],
                    )?;
                }
                Call::Cancel(ids) => {
                    for &id in ids {
                        env.call_static_method(
                            &class,
                            jni_str!("cancelMessage"),
                            jni_sig!((android.content.Context, int) -> void),
                            &[JValue::from(&context), JValue::Int(id)],
                        )?;
                    }
                }
            }
            Ok(())
        })
    }
}

/// iPhone : le nombre sur l'icône de l'app (#491), posé par
/// UNUserNotificationCenter (iOS 16, la version minimale de l'app). iOS ne
/// le montre que si la personne a accepté les notifications : l'accord
/// demandé à l'ouverture de la session couvre la pastille. Il reste affiché
/// quand l'app passe en arrière-plan ou se ferme, jusqu'au prochain compte.
///
/// Compilé aussi pour les essais sur Mac, où UserNotifications est le même :
/// le code de l'iPhone ne se compile sinon que sur la branche principale
/// (`checks.yml`).
#[cfg(any(target_os = "ios", all(test, target_os = "macos")))]
mod ios {
    use block2::DynBlock;
    use objc2::{
        msg_send,
        rc::autoreleasepool,
        runtime::{AnyClass, AnyObject},
    };

    /// Bloc de fin de `setBadgeCount:withCompletionHandler:`, qui reçoit une
    /// NSError. On n'en passe pas : un refus (notifications non autorisées)
    /// laisse seulement l'icône sans nombre.
    pub(super) type Done = DynBlock<dyn Fn(*mut AnyObject)>;

    pub(super) fn center_class() -> Option<&'static AnyClass> {
        AnyClass::get(c"UNUserNotificationCenter")
    }

    /// Pose le nombre ; 0 l'enlève. Depuis n'importe quel fil.
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    pub fn set_badge(count: u32) {
        let Some(class) = center_class() else {
            return;
        };
        let count = isize::try_from(count).unwrap_or(isize::MAX);
        let done: Option<&Done> = None;
        autoreleasepool(|_| {
            // SAFETY : `currentNotificationCenter` rend le centre de l'app, qui
            // vit autant qu'elle ; `setBadgeCount:withCompletionHandler:`
            // (iOS 16) prend un NSInteger et un bloc facultatif.
            unsafe {
                let center: *mut AnyObject = msg_send![class, currentNotificationCenter];
                if !center.is_null() {
                    let _: () = msg_send![center, setBadgeCount: count, withCompletionHandler: done];
                }
            }
        });
    }
}

#[cfg(all(target_os = "macos", not(sans_tauri)))]
mod mac {
    use std::{
        collections::HashSet,
        ptr::NonNull,
        sync::{
            OnceLock,
            atomic::{AtomicU64, Ordering},
        },
    };

    use block2::{DynBlock, RcBlock};
    use objc2::{
        AllocAnyThread, DefinedClass, define_class, msg_send,
        rc::Retained,
        runtime::{Bool, ProtocolObject},
    };
    use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSSet, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationAction,
        UNNotificationActionOptions, UNNotificationCategory, UNNotificationCategoryOptions,
        UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions, UNNotificationRequest,
        UNNotificationResponse, UNNotificationSound, UNTextInputNotificationAction, UNTextInputNotificationResponse,
        UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };
    use tauri::{AppHandle, Emitter};

    use super::{BannerReply, OpenRoom, banner_id, banner_thread, send_reply};

    /// La catégorie des bannières de message : elles portent « Répondre » (#967).
    const MESSAGE_CATEGORY: &str = "fr.gouv.social.alpaga.message";
    /// L'action « Répondre », avec son champ de texte.
    const REPLY_ACTION: &str = "fr.gouv.social.alpaga.repondre";

    /// Alpaga tourne depuis son paquet `.app`. Sans paquet,
    /// UNUserNotificationCenter arrête le processus.
    pub fn available() -> bool {
        static AVAILABLE: OnceLock<bool> = OnceLock::new();
        *AVAILABLE.get_or_init(|| {
            let bundle = NSBundle::mainBundle();
            bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
        })
    }

    /// Bannières, sons et pastille : macOS pose la question une seule fois.
    pub fn request_permission() {
        if !available() {
            return;
        }
        let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound | UNAuthorizationOptions::Badge;
        let done = RcBlock::new(|granted: Bool, error: *mut NSError| {
            // SAFETY: macOS passe une erreur valide pendant l'appel, ou un pointeur nul.
            if let Some(error) = unsafe { error.as_ref() } {
                tracing::warn!("notifications refusées par macOS : {}", error.localizedDescription());
            } else if !granted.as_bool() {
                tracing::info!("notifications désactivées dans les Réglages Système");
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(options, &done);
    }

    pub fn show(title: &str, body: &str, room_id: Option<&str>, sound: bool, reply: Option<&BannerReply>) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        if let Some(room_id) = room_id {
            // Les bannières d'un canal se regroupent, et le clic retrouve le canal.
            content.setThreadIdentifier(&NSString::from_str(room_id));
        }
        if sound {
            content.setSound(Some(&UNNotificationSound::defaultSound()));
        }
        // « Répondre » : seulement pour un message, dans un canal connu.
        let reply = reply.filter(|_| room_id.is_some());
        if reply.is_some() {
            content.setCategoryIdentifier(&NSString::from_str(MESSAGE_CATEGORY));
        }
        let id = banner_id(std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed), reply);
        let request =
            UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&id), &content, None);
        let done = RcBlock::new(|error: *mut NSError| {
            // SAFETY: comme plus haut.
            if let Some(error) = unsafe { error.as_ref() } {
                tracing::warn!("notification impossible : {}", error.localizedDescription());
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, Some(&*done));
    }

    /// Retire du centre de notifications les bannières de ces salons (#787).
    pub fn remove(rooms: Vec<String>) {
        if rooms.is_empty() || !available() {
            return;
        }
        let rooms: HashSet<String> = rooms.into_iter().collect();
        let done = RcBlock::new(move |delivered: NonNull<NSArray<UNNotification>>| {
            // SAFETY: macOS passe un tableau valide pendant l'appel.
            let delivered = unsafe { delivered.as_ref() };
            let ids: Vec<Retained<NSString>> = delivered
                .iter()
                .filter(|banner| rooms.contains(&banner.request().content().threadIdentifier().to_string()))
                .map(|banner| banner.request().identifier())
                .collect();
            if !ids.is_empty() {
                UNUserNotificationCenter::currentNotificationCenter()
                    .removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&ids));
            }
        });
        UNUserNotificationCenter::currentNotificationCenter().getDeliveredNotificationsWithCompletionHandler(&done);
    }

    /// Fin de session : toutes les bannières d'Alpaga partent.
    pub fn remove_all() {
        if available() {
            UNUserNotificationCenter::currentNotificationCenter().removeAllDeliveredNotifications();
        }
    }

    pub fn listen_clicks(app: &AppHandle) {
        if !available() {
            return;
        }
        // « Répondre » (#967) : un champ de texte sous la bannière d'un message.
        // Sans l'option « au premier plan », Alpaga reste où il est.
        let reply =
            UNTextInputNotificationAction::actionWithIdentifier_title_options_textInputButtonTitle_textInputPlaceholder(
                &NSString::from_str(REPLY_ACTION),
                &NSString::from_str("Répondre"),
                UNNotificationActionOptions::empty(),
                &NSString::from_str("Envoyer"),
                &NSString::from_str("Votre réponse"),
            );
        let actions: Retained<NSArray<UNNotificationAction>> =
            NSArray::from_retained_slice(&[Retained::into_super(reply)]);
        let category = UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
            &NSString::from_str(MESSAGE_CATEGORY),
            &actions,
            &NSArray::new(),
            UNNotificationCategoryOptions::empty(),
        );
        UNUserNotificationCenter::currentNotificationCenter()
            .setNotificationCategories(&NSSet::from_retained_slice(&[category]));
        let delegate = Delegate::alloc().set_ivars(Ivars { app: app.clone() });
        // SAFETY: init de NSObject, sur un objet tout juste alloué.
        let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
        UNUserNotificationCenter::currentNotificationCenter().setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // macOS ne garde du délégué qu'une référence faible : il vit autant qu'Alpaga.
        std::mem::forget(delegate);
    }

    pub struct Ivars {
        app: AppHandle,
    }

    define_class!(
        // SAFETY: NSObject n'impose rien à ses sous-classes, et Delegate
        // n'implémente pas Drop.
        #[unsafe(super(NSObject))]
        #[name = "AlpagaNotificationDelegate"]
        #[ivars = Ivars]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl UNUserNotificationCenterDelegate for Delegate {
            // Alpaga au premier plan : la bannière s'affiche quand même. Le
            // canal sous les yeux de la personne est écarté avant.
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                _notification: &UNNotification,
                handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                handler.call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    | UNNotificationPresentationOptions::Sound,));
            }

            // Un clic sur une bannière ramène Alpaga et ouvre le canal concerné.
            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                handler: &DynBlock<dyn Fn()>,
            ) {
                // SAFETY: constante de UserNotifications, valide tout le long du processus.
                let default_action = unsafe { UNNotificationDefaultActionIdentifier };
                let app = &self.ivars().app;
                let request = response.notification().request();
                let room_id = request.content().threadIdentifier().to_string();
                if response.actionIdentifier().isEqualToString(default_action) {
                    crate::show_main(app);
                    let id = request.identifier().to_string();
                    if let Some(open) = OpenRoom::new(&room_id, banner_thread(&id)) {
                        let _ = app.emit("open-room", open);
                    }
                } else if response.actionIdentifier().to_string() == REPLY_ACTION
                    && !room_id.is_empty()
                    && let Some(typed) = response.downcast_ref::<UNTextInputNotificationResponse>()
                {
                    // « Répondre » (#967) : le texte part sans ouvrir Alpaga.
                    let id = request.identifier().to_string();
                    send_reply(app, room_id, banner_thread(&id).map(str::to_owned), &typed.userText().to_string());
                }
                handler.call(());
            }
        }
    );
}
