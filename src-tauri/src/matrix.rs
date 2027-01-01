//! Moteur Matrix : connexion (SSO du serveur d'authentification Tchap),
//! synchronisation (sliding sync), salons regroupés par espace, timelines et
//! fils de discussion. Tout passe par matrix-rust-sdk, le moteur de l'appli
//! mobile Tchap.

use std::{
    collections::{
        BTreeMap, HashMap, HashSet,
        hash_map::{DefaultHasher, Entry},
    },
    future::Future,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        Arc, Mutex as StdMutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};
use futures_util::{
    Stream, StreamExt,
    future::OptionFuture,
    pin_mut,
    stream::{BoxStream, SelectAll},
};
use matrix_sdk::{
    Client, Room, RoomMemberships, RoomState, SessionChange, ThreadingSupport,
    deserialized_responses::TimelineEvent,
    encryption::{
        BackupDownloadStrategy, EncryptionSettings, VerificationState,
        backups::BackupState,
        recovery::RecoveryState,
        verification::{
            CancelInfo, SasState, SasVerification, Verification, VerificationRequest, VerificationRequestState,
        },
    },
    event_cache::EventCacheError,
    media::{MediaFormat, MediaRequestParameters, MediaThumbnailSettings},
    notification_settings::{NotificationSettings, RoomNotificationMode},
    room::{
        ListThreadsOptions,
        reply::{EnforceThread, Reply},
    },
    ruma::{
        DeviceId, EventEncryptionAlgorithm, EventId, Int, OwnedDeviceId, OwnedEventId, OwnedMxcUri, OwnedRoomId,
        OwnedServerName, OwnedTransactionId, OwnedUserId, RoomId, RoomOrAliasId, RoomVersionId, ServerName, UInt,
        UserId,
        api::client::{
            account::request_openid_token,
            context::get_context,
            discovery::get_capabilities,
            media::{create_content, get_content_thumbnail::v3::Method},
            membership::Invite3pidInit,
            receipt::create_receipt::v3::ReceiptType,
            room::{
                create_room::{self, v3::RoomPreset},
                get_room_event,
            },
            state::get_state_event_for_key,
        },
        events::{
            AnyGlobalAccountDataEvent, AnyRoomAccountDataEvent, InitialStateEvent, StateEventType,
            key::verification::{VerificationMethod, cancel::CancelCode, request::ToDeviceKeyVerificationRequestEvent},
            poll::{
                start::PollKind,
                unstable_end::UnstablePollEndEventContent,
                unstable_response::UnstablePollResponseEventContent,
                unstable_start::{
                    NewUnstablePollStartEventContent, UnstablePollAnswer, UnstablePollAnswers,
                    UnstablePollStartContentBlock, UnstablePollStartEventContent,
                },
            },
            room::{
                MediaSource,
                encryption::RoomEncryptionEventContent,
                history_visibility::{HistoryVisibility, RoomHistoryVisibilityEventContent},
                join_rules::{AllowRule, JoinRule, RoomJoinRulesEventContent},
                member::MembershipState,
                message::{
                    AddMentions, EmoteMessageEventContent, FormattedBody, MessageFormat, MessageType,
                    ReplyWithinThread, RoomMessageEventContent,
                },
                pinned_events::RoomPinnedEventsEventContent,
                power_levels::{RoomPowerLevels, SyncRoomPowerLevelsEvent, UserPowerLevel},
            },
            space::{child::SpaceChildEventContent, parent::SpaceParentEventContent},
            tag::{TagInfo, TagName},
        },
        room::{JoinRuleSummary, RoomType},
        serde::{
            Raw,
            base64::{Base64, UrlSafe},
        },
        thirdparty::Medium,
    },
    serde_helpers::extract_thread_root,
    utils::UrlOrQuery,
};
use matrix_sdk_ui::{
    eyeball_im::{Vector, VectorDiff},
    room_list_service::{RoomListItem, State as RoomListState, filters::new_filter_non_left},
    spaces::{SpaceService, room_list::SpaceRoomListPaginationState},
    sync_service::{State as SyncState, SyncService},
    timeline::{
        Error as TimelineError, EventSendState, EventTimelineItem, InReplyToDetails, MembershipChange,
        Message as TimelineMessage, MsgLikeKind, PollState, Profile, ReactionInfo, RoomExt, Timeline, TimelineDetails,
        TimelineEventFocusThreadMode, TimelineEventItemId, TimelineFocus, TimelineItem, TimelineItemContent,
        TimelineReadReceiptTracking, VirtualTimelineItem,
    },
};
use sha2::{Digest, Sha256};
#[cfg(not(sans_tauri))]
use tauri::AppHandle;
use tokio::sync::{Mutex as AsyncMutex, Notify, broadcast, oneshot, watch};
use url::Url;

use sync_loops::Synchro;

use crate::{
    model::*,
    notifications::{self, Alerts},
    sections::{self, Layout},
    storage::{self, StoredSession},
};

mod access_rules;
pub(crate) use access_rules::AccessRule;
#[cfg(test)]
mod alerts_tests;
pub(crate) mod antivirus;
// Rejoindre un appel de groupe (#1161), sur le bureau. Rien ne s'en sert encore.
#[cfg(all(desktop, not(sans_tauri)))]
#[allow(dead_code)]
pub(crate) mod appel;
#[cfg(test)]
mod calls_tests;
#[cfg(test)]
mod channel_events_tests;
pub(crate) mod compose;
mod dates;
pub(crate) mod digest;
pub(crate) mod drafts;
#[cfg(test)]
mod drafts_tests;
pub(crate) mod edits;
#[cfg(test)]
mod expired_calls_tests;
#[cfg(test)]
mod files_tests;
pub(crate) mod followed;
#[cfg(test)]
mod followed_tests;
#[cfg(test)]
mod formatting_tests;
#[cfg(test)]
mod group_tests;
mod hidden;
#[cfg(test)]
mod hidden_tests;
pub(crate) mod history;
mod host;
mod http;
mod ignored;
#[cfg(test)]
mod key_recovery_tests;
mod key_refusal;
mod keywords;
mod known_people;
#[cfg(test)]
mod known_people_tests;
mod leaving;
mod left_rooms;
pub(crate) mod linked;
mod memory;
#[cfg(test)]
mod messages_tests;
#[cfg(test)]
mod notify_tests;
pub(crate) mod opengraph;
mod other_server;
#[cfg(test)]
mod other_server_tests;
mod outage;
#[cfg(test)]
mod ouverture_tests;
#[cfg(test)]
mod panne_tests;
mod photos;
#[cfg(test)]
mod pins_tests;
#[cfg(test)]
mod polls_tests;
pub(crate) mod previews;
pub(crate) mod pushers;
#[cfg(test)]
mod reactions_tests;
mod receipts;
#[cfg(test)]
mod receipts_tests;
mod report;
mod room_rows;
// Contre un vrai Synapse (#489) : `#[ignore]`, lancés par bout-en-bout.yml.
pub(crate) mod mentions;
#[cfg(test)]
mod mentions_tests;
#[cfg(test)]
mod reel_tests;
pub(crate) mod reminders;
#[cfg(test)]
mod reminders_tests;
mod replaced;
#[cfg(test)]
mod room_mention_tests;
pub(crate) mod room_mentions;
#[cfg(test)]
mod rooms_tests;
pub(crate) mod saved;
pub(crate) mod search;
#[cfg(all(test, desktop, not(sans_tauri)))]
mod search_tests;
mod sending;
mod session_tasks;
#[cfg(test)]
pub(crate) mod session_tests;
mod sso;
pub(crate) mod startup;
#[cfg(test)]
mod state_messages_tests;
mod sync_loops;
pub(crate) mod threads;
#[cfg(test)]
mod threads_tests;
mod trust;
mod turns;
#[cfg(test)]
mod turns_tests;
pub(crate) mod unmarked;
#[cfg(test)]
mod unread_tests;
#[cfg(test)]
mod unreadable_events_tests;
pub(crate) mod uploads;
#[cfg(test)]
mod verification_tests;
mod videos;
#[cfg(desktop)]
mod wake;

use session_tasks::SessionTasks;

pub use host::Host;
#[cfg(windows)]
pub(crate) use sso::app_link;
/// Le lien d'un salon, pour la bannière de Windows (#683, `toast.rs`).
#[cfg(any(windows, test))]
pub(crate) use sso::room_link;

/// Schéma d'URL de l'application. À la fin de la connexion, le navigateur
/// renvoie vers `fr.gouv.social.alpaga://sso?…`, comme l'appli Tchap de
/// bureau le fait avec son propre schéma. Le pare-feu de Tchap refuse les
/// retours vers une adresse locale (`http://127.0.0.1`). Une version d'essai a
/// le sien (`identite.rs`).
pub const URL_SCHEME: &str = crate::identite::IDENTIFIER;

/// Nombre maximal de salons suivis dans la liste (largement au-dessus d'un
/// usage normal).
const ROOM_LIMIT: usize = 5000;

/// Événement d'état Tchap qui dit si les externes sont autorisés.
const ACCESS_RULES_EVENT: &str = "im.vector.room.access_rules";

/// Au-delà de ce nombre de membres, la liste complète n'est pas chargée à
/// l'ouverture d'un canal (elle peut peser des dizaines de mégaoctets) : seuls
/// les noms des auteurs affichés sont demandés.
const MEMBERS_FETCH_LIMIT: u64 = 2000;

/// Côté des vignettes d'avatar demandées au serveur, en pixels : assez pour
/// 48 points sur un écran Retina, et une seule taille pour profiter du cache.
const AVATAR_SIZE: u32 = 96;

/// Lecteurs envoyés à l'interface pour un message (le reste est compté).
const READERS_SHOWN: usize = 12;

/// Personnes envoyées à l'interface pour une réaction (le reste est compté) :
/// assez pour la liste de l'appui long, sans alourdir la timeline quand une
/// annonce reçoit des centaines de réactions.
const REACTION_SENDERS_SHOWN: usize = 50;

/// Fils dont on demande le nombre de réponses au serveur à l'ouverture d'un
/// canal (les plus actifs d'abord).
const THREADS_FETCHED: u32 = 50;
/// Fichier témoin d'une base locale qu'aucune session ne rouvrira : sa session n'a pas
/// pu être rangée dans le trousseau (#547), ou elle n'a pas pu s'effacer (#1612).
const UNSAVED_MARK: &str = "session-non-rangee";
/// Pages de 50 messages chargées au plus à l'ouverture d'un fil : 2000
/// réponses, bien au-delà des fils de Tchap.
const THREAD_PAGES: usize = 40;
/// Messages cités cherchés en même temps (#1093).
const QUOTES_AT_ONCE: usize = 4;
/// Au-delà, un message cité est dit introuvable : le SDK réessaie sans limite
/// un serveur en panne.
const QUOTE_PATIENCE: Duration = Duration::from_secs(30);
/// « Aller au message » (#1611) : au-delà, le serveur est dit sans réponse, à la première
/// demande ([`MatrixService::reachable`]) puis à celle du SDK. Avec la recherche d'une date
/// (`dates.rs`), le tout tient en moins d'une demi-minute.
const PROBE_PATIENCE: Duration = Duration::from_secs(8);
const FOCUS_PATIENCE: Duration = Duration::from_secs(12);
/// Nouveaux essais d'une page de fil refusée, sur tout le chargement (#549).
const THREAD_PAGE_RETRIES: usize = 3;

/// Serveur d'identité de Tchap, celui du client web officiel (`config.json`) :
/// il relie une adresse e-mail à un compte et envoie les invitations par e-mail.
const IDENTITY_SERVER: &str = "matrix.agent.tchap.gouv.fr";

/// Donnée de compte de la « liste rouge » de Tchap (`{"hide_profile": true}`) :
/// le serveur retire alors le compte de l'annuaire.
const HIDE_PROFILE_EVENT: &str = "im.vector.hide_profile";

/// Après un rangement, attente du retour de la synchronisation (au plus
/// 50 fois 100 ms) : la barre latérale montre alors le résultat.
const SETTLE_STEPS: u32 = 50;
const SETTLE_PAUSE: Duration = Duration::from_millis(100);

struct TimelineHandle {
    timeline: Arc<Timeline>,
    task: tauri::async_runtime::JoinHandle<()>,
    /// Canal ouvert : qui y écrit (#605), suivi avec lui.
    typing: Option<tauri::async_runtime::JoinHandle<()>>,
    /// Épinglés d'un canal (#1382) : le canal rouvert, ou ses droits changés (#1662), leur tâche
    /// renvoie sa liste ; elle est seule à l'envoyer.
    refresh: Option<Arc<Notify>>,
}

impl TimelineHandle {
    fn abort(&self) {
        self.task.abort();
        if let Some(typing) = &self.typing {
            typing.abort();
        }
    }
}

/// Au-delà, la réponse à un message que l'appareil n'a pas gardé est refusée (#1631) : le SDK
/// insiste un quart d'heure, et les messages suivants attendent leur tour.
const REPLY_PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 15 });

/// Canal ouvert sur un message (#614), avec la timeline centrée qui le montre :
/// une timeline remplacée entre-temps n'en hérite pas.
struct Focused {
    /// Adresse de la timeline centrée : elle sert à la reconnaître, jamais à la lire.
    timeline: usize,
    focus: Focus,
}

/// Attente de l'état de vérification, au plus : ensuite, l'app s'ouvre sans lui.
const VERIFICATION_KNOWN: Duration = Duration::from_secs(10);

/// Nom et avatar du compte sans réponse du serveur : première attente avant de les
/// redemander, puis la plus longue (#1548).
const PROFILE_RETRY: Duration = Duration::from_secs(5);
const PROFILE_LAST_RETRY: Duration = Duration::from_secs(300);

/// Déconnexion (#1608, #1609) : le temps laissé à ce qui dépend du serveur. Au-delà,
/// la session s'efface de l'appareil sans lui.
const CANCEL_LIMIT: Duration = Duration::from_secs(2);
const STOP_LIMIT: Duration = Duration::from_secs(5);
const LOGOUT_LIMIT: Duration = Duration::from_secs(5);

/// Après une déconnexion que le serveur n'a pas confirmée.
const LOGOUT_UNCONFIRMED: &str = "Votre session est fermée sur cet appareil. Le serveur n’a pas répondu\u{a0}: elle peut rester dans la liste de vos appareils connectés, d’où vous pourrez la retirer.";

/// Messages chargés autour du message visé (#614), de chaque côté.
const FOCUS_CONTEXT: u16 = 20;

/// Voisins demandés pour s'ouvrir autour de l'un d'eux (#1575) : moins que
/// `FOCUS_CONTEXT`, pour que le message visé reste parmi les messages chargés.
const NEIGHBOURS: u16 = 10;

/// Ouverture en cours d'un canal ou d'un fil (#1549) : le SDK attend parfois le serveur
/// pour construire sa timeline. De même quand un canal s'ouvre autour d'un message
/// (#1555). Passe à vrai si on le ferme entre-temps.
type Opening = watch::Sender<bool>;

struct Active {
    client: Client,
    sync: Arc<Synchro>,
    spaces: Arc<SpaceService>,
    /// Règles de notification du compte, partagées avec la liste des salons :
    /// un réglage changé ici s'y voit sans attendre la synchronisation.
    notification_settings: NotificationSettings,
    tasks: Vec<tauri::async_runtime::JoinHandle<()>>,
    timelines: HashMap<String, TimelineHandle>,
    /// Canaux et fils en train de s'ouvrir (#1549).
    openings: HashMap<String, Weak<Opening>>,
    /// Fichiers des canaux (#671) : un Timeline à part, fils compris, que le
    /// panneau « Fichiers » fait remonter. Gardé pour la séance.
    files: HashMap<String, Arc<Timeline>>,
    store_dir: PathBuf,
    /// Phrase de passe de la base, pour la clé des messages enregistrés (voir `saved`).
    passphrase: String,
    /// Synthèse (#1021) : l'exécution en cours et la tâche du rythme.
    #[cfg(all(desktop, not(sans_tauri)))]
    digest: digest::Slot,
}

impl Active {
    /// Arrête les canaux et les fils ouverts, et ceux en train de s'ouvrir.
    fn stop_timelines(&self) {
        for handle in self.timelines.values() {
            handle.abort();
        }
        for opening in self.openings.values().filter_map(Weak::upgrade) {
            opening.send_replace(true);
        }
    }

    /// Cette ouverture est-elle toujours attendue ? Non si le canal ou le fil s'est fermé
    /// entre-temps, si la session a été remplacée, ou si une autre a pris sa place.
    fn end_opening(&mut self, key: &str, opening: &Arc<Opening>) -> bool {
        let expected = self.openings.get(key).is_some_and(|current| current.as_ptr() == Arc::as_ptr(opening));
        if expected {
            self.openings.remove(key);
        }
        expected
    }
}

/// Connexion qui attend le retour du navigateur.
struct SsoWait {
    /// Valeur aléatoire que le serveur recopie dans le lien de retour. Un lien
    /// qui ne la porte pas ne vient pas de cette connexion : il est ignoré.
    state: String,
    callback: oneshot::Sender<Url>,
}

/// Étapes successives d'une comparaison d'emojis.
type SasChanges = Pin<Box<dyn Stream<Item = SasState> + Send>>;

/// Vérification en cours depuis un autre appareil.
#[derive(Default)]
struct Verifying {
    /// Numéro de la tentative en cours : chaque nouvel envoi et chaque abandon le
    /// changent. Une tentative qui n'a plus le sien s'arrête, sans toucher à la
    /// suivante (#1144).
    attempt: u64,
    /// Une vérification est en cours, dès avant l'envoi de sa demande : une demande
    /// reçue ne la remplace pas (#1725).
    taken: bool,
    request: Option<VerificationRequest>,
    /// Demande reçue, pas encore acceptée ici.
    accept: Option<oneshot::Sender<()>>,
    sas: Option<SasVerification>,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
}

impl Verifying {
    /// Oublie la tentative en cours ; son numéro reste, pour reconnaître la suivante.
    fn clear(&mut self) {
        *self = Self { attempt: self.attempt, ..Self::default() };
    }

    /// Une demande déjà annulée ne compte plus, même si son suivi ne l'a pas encore vu :
    /// un appareil qui renvoie la sienne annule d'abord la précédente.
    fn busy(&self) -> bool {
        self.taken && !self.request.as_ref().is_some_and(|request| request.is_cancelled())
    }
}

#[derive(Clone, PartialEq)]
struct Me {
    user_id: String,
    display_name: String,
    avatar: Option<String>,
}

pub struct MatrixService {
    /// L'app autour du service : Tauri, ou un faux dans les tests (voir [`Host`]).
    app: Box<dyn Host>,
    state: StdMutex<SessionState>,
    active: AsyncMutex<Option<Active>>,
    /// Tâches lancées au fil de la session, arrêtées avec elle (#1612).
    session_tasks: StdMutex<SessionTasks>,
    me: StdMutex<Option<Me>>,
    login_cancel: StdMutex<Option<Arc<Notify>>>,
    sso_wait: StdMutex<Option<SsoWait>>,
    rooms: StdMutex<RoomsUpdate>,
    /// Non-lus pour la pastille, déposés par la liste des salons sans attendre :
    /// `badge_task` les applique (#253, #358).
    badge: watch::Sender<notifications::Unread>,
    /// Demande de recalcul de la liste des salons sans changement de la liste
    /// elle-même (sections modifiées dans les réglages du compte).
    /// Recalcul de la liste des salons : de tous, ou de quelques-uns (#702).
    rooms_refresh: Arc<room_rows::RoomsRefresh>,
    /// Un changement des règles de notification d'un canal à la fois : le
    /// niveau et « ignorer @room » se lisent l'un l'autre (#500).
    rule_changes: AsyncMutex<()>,
    /// Une modification des sections à la fois : chacune relit les réglages
    /// que la précédente a écrits.
    section_writes: AsyncMutex<()>,
    /// Un choix « suivre ce fil » à la fois (#1773) : chacun part de la liste du serveur.
    follow_writes: AsyncMutex<()>,
    /// Fils (racine → salon) où l'utilisateur vient d'écrire : à suivre de nouveau
    /// s'il ne les suivait plus (#1773).
    written_threads: StdMutex<HashMap<String, String>>,
    /// Clé des messages enregistrés de la session, ouverte au premier usage ;
    /// son verrou fait passer les opérations sur la liste une à une.
    saved_cipher: AsyncMutex<Option<saved::Cipher>>,
    /// Synthèse (#1021) : la poignée de la dernière exécution lancée, hors de
    /// la session, pour que la sortie de l'app arrête iterion sans l'attendre.
    #[cfg(all(desktop, not(sans_tauri)))]
    digest_handle: StdMutex<Option<crate::iterion::workflow::Handle>>,
    /// Synthèse : « Désactiver et effacer » et la déconnexion le signalent
    /// aux listes des modèles en cours, qui tiennent la clé du service
    /// (`digest/run.rs`).
    #[cfg(all(desktop, not(sans_tauri)))]
    digest_erasures: tokio::sync::watch::Sender<u64>,
    /// Essais : le faux service qui rend la liste des modèles à la
    /// confirmation d'une clé, à la place de l'adresse confirmée.
    #[cfg(all(test, desktop, not(sans_tauri)))]
    digest_stand_in: StdMutex<Option<String>>,
    /// L'ordre des messages envoyés dans chaque canal (#1631).
    turns: turns::Turns,
    access_rules: StdMutex<HashMap<String, AccessRule>>,
    /// Ce que la synthèse a annoncé de ses canaux, pour l'annoncer de nouveau
    /// quand la liste des salons le change (`digest.rs`).
    digest_rooms: StdMutex<digest::RoomsSeen>,
    /// Salons dont la règle d'accès a été demandée pendant la session (#734) :
    /// `None` tant que les règles gardées ne sont pas chargées.
    access_asked: StdMutex<Option<HashSet<String>>>,
    /// Personnes ignorées (#783) : la dernière liste lue sur le serveur ou
    /// envoyée, gardée un court moment pour l'affichage (`matrix/ignored.rs`).
    ignored_cache: StdMutex<Option<(Vec<String>, Instant)>>,
    /// Un changement de cette liste à la fois : lire, modifier, envoyer.
    ignored_changes: AsyncMutex<()>,
    stop_asking_recovery: AtomicBool,
    /// Le compte a une sauvegarde des clés sur le serveur, que cet appareil ne
    /// sait pas ouvrir (#551) : vérifié ou non, il ne déchiffre pas l'ancien
    /// historique. La page propose alors la clé de récupération.
    keys_missing: AtomicBool,
    /// Une session est rangée dans le trousseau, qui n'a pas pu être lu au
    /// lancement : elle n'est ni ouverte ni effacée (voir `logged_out`).
    session_kept: AtomicBool,
    /// La session ouverte est sur un serveur hors Tchap (#1179) : ni serveur
    /// d'identité, ni règles pour les externes, ni antivirus.
    other_server: AtomicBool,
    /// Session vérifiée ici (clé ou emojis) : elle reste affichée comme
    /// vérifiée le temps que le serveur diffuse les signatures.
    verified_here: AtomicBool,
    verifying: StdMutex<Verifying>,
    /// Pendant une vérification par emojis, l'état de session ne bouge pas.
    verification_busy: AtomicBool,
    /// Jeton du serveur d'identité de Tchap (recherche et invitation par e-mail).
    identity: AsyncMutex<Option<String>>,
    /// Bannières, pastille et icône de la barre des menus (aucune dans les tests).
    alerts: Option<Arc<Alerts>>,
    /// Noms connus (identifiant → nom) : le SDK ne garde pas les fiches de
    /// membres jointes à l'historique, il ne connaît donc pas tous les auteurs
    /// ni tous les lecteurs.
    names: StdMutex<HashMap<String, String>>,
    /// Avatars connus (identifiant → adresse `mxc://`), même origine que les noms.
    avatars: StdMutex<HashMap<String, String>>,
    /// Profils déjà demandés au serveur.
    names_asked: StdMutex<HashSet<String>>,
    /// Nombre de réponses des fils d'après le serveur (racine → nombre). Le SDK
    /// ne compte que les réponses qu'il a vues passer.
    thread_counts: StdMutex<HashMap<String, u32>>,
    /// Racines dont le nombre de réponses a été demandé une à une.
    thread_roots_asked: StdMutex<HashSet<String>>,
    /// Réponses dont le message cité est en cours de recherche (#602), par
    /// timeline (son adresse). Retirées dès la réponse : une timeline
    /// reconstruite a perdu ses citations, il faut les redemander (#1093).
    replies_asked: StdMutex<HashSet<(usize, OwnedEventId)>>,
    /// Réponses dont la recherche a échoué alors que le SDK la dit toujours en
    /// cours : « Message introuvable » (#1093).
    replies_lost: StdMutex<HashSet<OwnedEventId>>,
    /// Ce que le serveur a dit d'épinglé dans les salons dont l'état ne le dit pas (#1382).
    pins_answers: StdMutex<HashMap<String, PinsAnswer>>,
    /// Empreinte des fils vus par le SDK dans chaque canal : quand elle change
    /// (nouvelle réponse), on redemande les nombres au serveur.
    thread_marks: StdMutex<HashMap<String, u64>>,
    /// Canaux dont la mise à jour des fils est déjà programmée.
    threads_due: StdMutex<HashSet<String>>,
    /// Envois des timelines à la page, un à la fois, du calcul à l'envoi : un
    /// envoi calculé avant une mise à jour (nombre de réponses d'un fil, noms)
    /// ne part jamais après celui qui en tient compte.
    emitting: StdMutex<()>,
    /// Fils relevés dans les événements de chaque salon (racines) : le SDK
    /// compte leurs non-lus à part, sans savoir les lister.
    known_threads: StdMutex<HashMap<String, HashSet<OwnedEventId>>>,
    /// Canaux ouverts sur un message (#614), par clé de timeline.
    focused: StdMutex<HashMap<String, Focused>>,
    /// Événements demandés au serveur pour ranger ce qui les vise, dans un fil
    /// ou dans la conversation principale (voir `receipts`).
    fetched_targets: receipts::Fetched,
    /// Fils où l'utilisateur a participé, dans tous les salons (« Mes fils »).
    participated: threads::Participated,
    /// « Tous les fils » des équipes ouvertes dans cette vue (#1644).
    team_threads: threads::Participated,
    /// Pièces jointes des messages affichés et verdicts de l'antivirus.
    antivirus: antivirus::Antivirus,
    /// Essais seulement (#1604) : l'étape de la fermeture en cours et depuis
    /// quand. `teardown` et `close_for_relaunch` la notent ; le fil guetteur
    /// du banc la lit si la fermeture ne finit pas, pour nommer l'étape bloquée.
    #[cfg(test)]
    fermeture_etape: Arc<StdMutex<(&'static str, Instant)>>,
    /// Essais seulement (#1604) : force la fermeture à ne jamais finir, pour
    /// éprouver le guetteur lui-même.
    #[cfg(test)]
    bloquer_fermeture: AtomicBool,
}

impl MatrixService {
    #[cfg(not(sans_tauri))]
    pub fn new(app: AppHandle, alerts: Arc<Alerts>) -> Self {
        Self::with_host(Box::new(app), Some(alerts))
    }

    /// Le service avec un autre hôte que Tauri : un faux dans les tests, la
    /// TUI dans le terminal.
    pub fn with_host(app: Box<dyn Host>, alerts: Option<Arc<Alerts>>) -> Self {
        Self {
            app,
            alerts,
            state: StdMutex::new(SessionState::Loading),
            active: AsyncMutex::new(None),
            session_tasks: StdMutex::new(SessionTasks::new()),
            me: StdMutex::new(None),
            login_cancel: StdMutex::new(None),
            sso_wait: StdMutex::new(None),
            rooms: StdMutex::new(RoomsUpdate::default()),
            badge: watch::Sender::new(notifications::Unread::default()),
            rooms_refresh: Arc::new(room_rows::RoomsRefresh::default()),
            rule_changes: AsyncMutex::new(()),
            section_writes: AsyncMutex::new(()),
            follow_writes: AsyncMutex::new(()),
            written_threads: StdMutex::default(),
            saved_cipher: AsyncMutex::new(None),
            #[cfg(all(desktop, not(sans_tauri)))]
            digest_handle: StdMutex::new(None),
            #[cfg(all(desktop, not(sans_tauri)))]
            digest_erasures: tokio::sync::watch::Sender::new(0),
            #[cfg(all(test, desktop, not(sans_tauri)))]
            digest_stand_in: StdMutex::new(None),
            turns: turns::Turns::default(),
            access_rules: StdMutex::new(HashMap::new()),
            digest_rooms: StdMutex::new(digest::RoomsSeen::default()),
            access_asked: StdMutex::new(None),
            ignored_cache: StdMutex::new(None),
            ignored_changes: AsyncMutex::new(()),
            stop_asking_recovery: AtomicBool::new(false),
            keys_missing: AtomicBool::new(false),
            session_kept: AtomicBool::new(false),
            other_server: AtomicBool::new(false),
            verified_here: AtomicBool::new(false),
            verifying: StdMutex::new(Verifying::default()),
            verification_busy: AtomicBool::new(false),
            identity: AsyncMutex::new(None),
            names: StdMutex::new(HashMap::new()),
            avatars: StdMutex::new(HashMap::new()),
            names_asked: StdMutex::new(HashSet::new()),
            thread_counts: StdMutex::new(HashMap::new()),
            thread_roots_asked: StdMutex::new(HashSet::new()),
            replies_asked: StdMutex::new(HashSet::new()),
            replies_lost: StdMutex::new(HashSet::new()),
            pins_answers: StdMutex::new(HashMap::new()),
            thread_marks: StdMutex::new(HashMap::new()),
            threads_due: StdMutex::new(HashSet::new()),
            emitting: StdMutex::new(()),
            known_threads: StdMutex::new(HashMap::new()),
            focused: StdMutex::new(HashMap::new()),
            fetched_targets: StdMutex::new(HashMap::new()),
            participated: threads::Participated::default(),
            team_threads: threads::Participated::default(),
            antivirus: antivirus::Antivirus::default(),
            #[cfg(test)]
            fermeture_etape: Arc::new(StdMutex::new(("inactif", Instant::now()))),
            #[cfg(test)]
            bloquer_fermeture: AtomicBool::new(false),
        }
    }

    /// Note l'étape de la fermeture pour le guetteur des essais (#1604). Hors
    /// essais, c'est un néant : le champ n'existe pas.
    #[cfg(test)]
    fn note_fermeture(&self, etape: &'static str) {
        *self.fermeture_etape.lock().unwrap() = (etape, Instant::now());
    }
    #[cfg(not(test))]
    #[inline]
    fn note_fermeture(&self, _etape: &'static str) {}

    /// Essais seulement (#1604) : la prochaine fermeture ne finira jamais, pour
    /// éprouver le guetteur du banc.
    #[cfg(test)]
    pub(super) fn bloquer_la_fermeture(&self) {
        self.bloquer_fermeture.store(true, Ordering::Relaxed);
    }

    // ---------------------------------------------------------------- session

    fn set_state(&self, state: SessionState) {
        *self.state.lock().unwrap() = state.clone();
        let _ = self.app.emit("session", state);
    }

    pub fn session_state(&self) -> SessionState {
        self.state.lock().unwrap().clone()
    }

    pub fn rooms_snapshot(&self) -> RoomsUpdate {
        self.rooms.lock().unwrap().clone()
    }

    fn stores_root(&self) -> Result<PathBuf> {
        let local = self.app.data_dir()?.join("stores");
        // iPhone : dans le groupe d'apps, que l'extension de notification lit
        // aussi. Une base que `share_stores` n'a pas pu déplacer sert d'où elle est.
        #[cfg(target_os = "ios")]
        if !local.exists()
            && let Some(group) = crate::app_group::container()
        {
            return Ok(group.join("stores"));
        }
        Ok(local)
    }

    /// iPhone : la base d'une version précédente passe dans le groupe d'apps.
    /// Un seul renommage, sur le même disque : elle ne peut pas arriver à
    /// moitié. S'il échoue, elle reste où elle était et sert de là.
    #[cfg(target_os = "ios")]
    fn share_stores(&self) {
        let Some(shared) = crate::app_group::container().map(|group| group.join("stores")) else {
            tracing::warn!("groupe d'apps inaccessible : la base locale reste dans le dossier de l'app");
            return;
        };
        let Ok(local) = self.app.data_dir().map(|dir| dir.join("stores")) else { return };
        // `remove_dir` n'efface qu'un dossier vide : rien ne se perd.
        let _ = std::fs::remove_dir(&local);
        if !local.exists() {
            return;
        }
        let _ = std::fs::remove_dir(&shared);
        if shared.exists() {
            tracing::warn!("base locale aux deux places : celle du dossier de l'app reste utilisée");
            return;
        }
        match std::fs::rename(&local, &shared) {
            Ok(()) => tracing::info!("base locale déplacée dans le groupe d'apps"),
            Err(e) => tracing::warn!("base locale restée dans le dossier de l'app : {e}"),
        }
    }

    async fn build_client(homeserver: &str, dir: &Path, passphrase: &str) -> Result<Client> {
        // Celui de matrix-sdk, plus des pings HTTP/2 (#253, `http.rs`).
        Self::build_client_with(http::client()?, homeserver, dir, passphrase).await
    }

    async fn build_client_with(
        http: matrix_sdk::reqwest::Client,
        homeserver: &str,
        dir: &Path,
        passphrase: &str,
    ) -> Result<Client> {
        let created = dir.to_owned();
        tauri::async_runtime::spawn_blocking(move || std::fs::create_dir_all(created))
            .await?
            .context("création de la base locale")?;
        // iPhone : le dossier de toutes les bases reste hors des sauvegardes. Une
        // base d'avant cette version l'est à la reprise suivante de la session.
        #[cfg(target_os = "ios")]
        if let Some(stores) = dir.parent()
            && let Err(e) = crate::backup::exclude(stores)
        {
            tracing::warn!("base locale incluse dans les sauvegardes : {e:#}");
        }
        // Verrou entre processus : ce client tient la base sous le nom « main »
        // (valeur par défaut du SDK) ; l'extension de notification prend le sien.
        let builder = Client::builder();
        // Bureau : l'index chiffré de tout l'historique (#672), et la remontée
        // automatique de l'historique qui le remplit. Pas de remontée dans les
        // essais : les faux serveurs ne répondent qu'à ce que chaque essai attend.
        // Ni quand l'index reste en mémoire, comme sous Windows (#736).
        #[cfg(desktop)]
        let builder = builder
            .search_index_store(search::index_store(dir, passphrase))
            .with_enable_automatic_back_pagination(backfills(dir) && search::index_on_disk());
        builder
            .homeserver_url(homeserver)
            .http_client(http)
            .media_fetcher(Arc::new(http::MediaDownloads))
            .sqlite_store(dir, Some(passphrase))
            .with_encryption_settings(EncryptionSettings {
                auto_enable_cross_signing: false,
                backup_download_strategy: BackupDownloadStrategy::AfterDecryptionFailure,
                auto_enable_backups: false,
            })
            .with_threading_support(ThreadingSupport::Enabled { with_subscriptions: false })
            .build()
            .await
            .context("création du client Matrix")
    }

    /// Au démarrage, après plusieurs ouvertures mal finies (#1186) : l'écran de
    /// secours, sans rien lire. `restore` attend le choix de l'agent.
    #[cfg(not(sans_tauri))]
    pub fn wait_for_choice(&self) {
        self.set_state(SessionState::Rescue);
    }

    /// Au démarrage : reprend la session enregistrée, s'il y en a une.
    pub async fn restore(self: Arc<Self>) {
        self.set_state(SessionState::Loading);
        #[cfg(target_os = "ios")]
        self.share_stores();
        let stored = match self.app.load_session() {
            Ok(Some(stored)) => stored,
            Ok(None) => {
                self.cleanup_stores(None);
                self.logged_out(None);
                return;
            }
            // Pas de trousseau du tout (#540) : rien à reprendre, on se reconnecte.
            // Les bases des sessions jamais rangées partent (#547) ; les autres
            // restent : un trousseau qui démarre en retard rendra la sienne à
            // la session.
            Err(e) if storage::missing_keyring(&e) => {
                tracing::warn!("pas de trousseau : {e:#}");
                self.cleanup_unsaved_stores();
                // Une information avec un conseil, pas une erreur (#589).
                let kept = self.session_kept.load(Ordering::Relaxed);
                self.set_state(SessionState::LoggedOut { error: None, kept, notice: Some(storage::NO_KEYRING.into()) });
                return;
            }
            Err(e) => {
                tracing::warn!("trousseau illisible : {e:#}");
                // La session et sa base restent : elles reprendront quand l'accès sera accordé.
                // Seules partent les bases marquées, qui ne resserviront pas.
                self.cleanup_unsaved_stores();
                self.session_kept.store(true, Ordering::Relaxed);
                self.logged_out(Some(format!("Impossible de lire le trousseau\u{a0}: {e}")));
                return;
            }
        };
        startup::step("trousseau lu", "");
        self.cleanup_stores(Some(&stored.store_id));
        if let Err(e) = self.clone().resume(stored).await {
            tracing::warn!("reprise de session impossible : {e:#}");
            self.app.clear_session();
            self.session_kept.store(false, Ordering::Relaxed);
            self.logged_out(Some("Votre session a expiré. Reconnectez-vous.".into()));
        }
    }

    /// Trousseau absent (#547) ou illisible : supprime les seules bases marquées,
    /// qu'aucune session ne rouvrira.
    fn cleanup_unsaved_stores(&self) {
        let Ok(root) = self.stores_root() else { return };
        let Ok(entries) = std::fs::read_dir(&root) else { return };
        for entry in entries.flatten() {
            if entry.path().join(UNSAVED_MARK).exists() {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    /// Supprime les bases locales orphelines (anciennes sessions).
    fn cleanup_stores(&self, keep: Option<&str>) {
        let Ok(root) = self.stores_root() else { return };
        let Ok(entries) = std::fs::read_dir(&root) else { return };
        for entry in entries.flatten() {
            if keep != Some(entry.file_name().to_string_lossy().as_ref()) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    async fn resume(self: Arc<Self>, stored: StoredSession) -> Result<()> {
        let dir = self.stores_root()?.join(&stored.store_id);
        let http = if stored.other_server { http::other_client()? } else { http::client()? };
        let client = Self::build_client_with(http, &stored.homeserver, &dir, &stored.passphrase)
            .await
            .inspect_err(|_| crate::rapports::record(crate::rapports::Kind::LocalStore))?;
        startup::step("base locale ouverte", &startup::stores_label(&dir));
        client.restore_session(stored.session.clone()).await.context("restauration de la session")?;
        startup::step("session rouverte", "");
        self.other_server.store(stored.other_server, Ordering::Relaxed);
        self.start(client, dir, stored.passphrase).await
    }

    /// Connexion : ouvre la page de connexion du serveur dans le navigateur,
    /// puis récupère la session quand le navigateur rouvre l'application par
    /// son lien (voir [`URL_SCHEME`]).
    pub async fn login(self: Arc<Self>, homeserver: String) -> Result<()> {
        if self.active.lock().await.is_some() {
            return Err(anyhow!("Une session est déjà ouverte."));
        }
        self.set_state(SessionState::LoggingIn { homeserver: homeserver.clone(), url: None });
        let cancel = Arc::new(Notify::new());
        *self.login_cancel.lock().unwrap() = Some(cancel.clone());
        let result = self.clone().login_inner(homeserver, cancel).await;
        *self.login_cancel.lock().unwrap() = None;
        if let Err(e) = &result {
            tracing::warn!("connexion échouée : {e:#}");
            self.logged_out(Some(format!("{e:#}")));
        }
        result
    }

    async fn login_inner(self: Arc<Self>, homeserver: String, cancel: Arc<Notify>) -> Result<()> {
        let store_id = storage::random_hex(8)?;
        let passphrase = storage::random_hex(32)?;
        let dir = self.stores_root()?.join(&store_id);
        let client = Self::build_client(&homeserver, &dir, &passphrase).await?;
        let outcome = self.sso_login(&client, &homeserver, &cancel).await;
        *self.sso_wait.lock().unwrap() = None;
        if let Err(e) = outcome {
            drop(client);
            if let Err(error) = Self::erase_store(dir).await {
                tracing::warn!("base de la connexion abandonnée pas effacée : {error}");
            }
            return Err(e);
        }
        self.keep_and_start(client, homeserver, store_id, passphrase, false).await
    }

    /// Efface la base d'un compte, qui peut être lourde, hors des fils du moteur
    /// (#1336). Un fichier encore ouvert l'en empêche sous Windows : la base est alors
    /// marquée, et le lancement suivant réessaie, même sans lire le trousseau (#1612).
    /// Rend l'erreur, pour le journal.
    async fn erase_store(dir: PathBuf) -> std::io::Result<()> {
        let erased = tauri::async_runtime::spawn_blocking(move || {
            std::fs::remove_dir_all(&dir).or_else(|error| {
                if !dir.exists() {
                    return Ok(());
                }
                // Après l'échec : l'effacement commencé aurait pu emporter la marque.
                let _ = std::fs::write(dir.join(UNSAVED_MARK), b"");
                Err(error)
            })
        });
        erased.await.unwrap_or_else(|error| Err(std::io::Error::other(error)))
    }

    /// Une fois connecté : range la session dans le trousseau, et l'ouvre.
    async fn keep_and_start(
        self: Arc<Self>,
        client: Client,
        homeserver: String,
        store_id: String,
        passphrase: String,
        other_server: bool,
    ) -> Result<()> {
        let dir = self.stores_root()?.join(&store_id);
        let session = client.matrix_auth().session().context("session absente après la connexion")?;
        let stored = StoredSession { homeserver, session, passphrase: passphrase.clone(), store_id, other_server };
        match self.app.save_session(&stored) {
            Ok(()) => {}
            // Sans trousseau (#540), la session ne dure que le temps du lancement.
            Err(e) if storage::missing_keyring(&e) => {
                tracing::warn!("pas de trousseau, session gardée jusqu'à la fermeture : {e:#}");
                // Sa base ne resservira pas : marquée, elle partira au lancement suivant (#547).
                let mark = dir.join(UNSAVED_MARK);
                if let Err(e) = tauri::async_runtime::spawn_blocking(move || std::fs::write(mark, b"")).await? {
                    tracing::warn!("base locale non marquée : {e}");
                }
            }
            Err(e) => return Err(e.context("enregistrement de la session dans le trousseau")),
        }
        self.session_kept.store(false, Ordering::Relaxed);
        self.other_server.store(other_server, Ordering::Relaxed);
        self.start(client, dir, passphrase).await
    }

    /// La session ouverte est sur un serveur Matrix hors Tchap (#1179).
    fn on_other_server(&self) -> bool {
        self.other_server.load(Ordering::Relaxed)
    }

    /// Refuse ce qui passe par le serveur d'identité ou les règles de Tchap.
    fn require_tchap(&self) -> Result<()> {
        if self.on_other_server() {
            return Err(anyhow!(
                "Ce serveur n'est pas Tchap\u{a0}: cherchez une personne par son nom ou son identifiant, pas par son adresse e-mail."
            ));
        }
        Ok(())
    }

    /// Un compte du serveur des externes de Tchap. Ailleurs, le nom du serveur
    /// ne dit rien de tel.
    fn is_external(&self, user_id: &UserId) -> bool {
        !self.on_other_server() && is_external_server(user_id.server_name().as_str())
    }

    async fn sso_login(&self, client: &Client, homeserver: &str, cancel: &Notify) -> Result<()> {
        let state = storage::random_hex(16)?;
        let redirect = self.app.sso_redirect(&state)?;
        let url =
            client.matrix_auth().get_sso_login_url(&redirect, None).await.context("adresse de la page de connexion")?;
        let (callback, received) = oneshot::channel();
        *self.sso_wait.lock().unwrap() = Some(SsoWait { state, callback });
        self.set_state(SessionState::LoggingIn { homeserver: homeserver.to_owned(), url: Some(url.clone()) });
        // Sans navigateur, la connexion attend quand même : l'écran d'attente
        // donne le lien à copier, et le retour arrive par le même lien (#501).
        if let Err(e) = self.app.open_browser(&url) {
            tracing::warn!("navigateur non ouvert, le lien de connexion reste à copier : {e:#}");
        }
        let callback = tokio::select! {
            res = received => res.map_err(|_| anyhow!("Connexion interrompue."))?,
            _ = cancel.notified() => return Err(anyhow!("Connexion annulée.")),
        };
        client
            .matrix_auth()
            .login_with_sso_callback(UrlOrQuery::Url(callback))
            .context("lien de retour de connexion invalide")?
            .initial_device_display_name(&device_name())
            .await
            .context("connexion refusée par le serveur")?;
        Ok(())
    }

    /// Lien `fr.gouv.social.alpaga://…` ouvert par le système : c'est le
    /// retour du navigateur à la fin de la connexion. Le contrôle, et ses
    /// essais, sont dans `sso.rs` (#56).
    pub fn open_url(&self, url: Url) {
        // Clic sur une bannière sous Windows (#683, `toast.rs`) : son salon s'ouvre.
        if let Some(room_id) = sso::room_of_link(&url) {
            if RoomId::parse(&room_id).is_ok() {
                let _ = self.app.emit("open-room", room_id);
            }
            return;
        }
        // La bannière d'essai (#683) : la fenêtre est déjà montrée par le greffon.
        if sso::is_app_link(&url) {
            return;
        }
        let mut wait = self.sso_wait.lock().unwrap();
        let link = sso::check(&url, wait.as_ref().map(|w| w.state.as_str()));
        match link {
            sso::Link::OtherScheme => {}
            sso::Link::OtherHost => {
                tracing::warn!("lien ignoré : {}://{}", URL_SCHEME, url.host_str().unwrap_or_default());
            }
            sso::Link::NoMatch => {
                tracing::warn!("lien de connexion ignoré : aucune connexion en attente ne lui correspond");
            }
            sso::Link::Callback => {
                if let Some(w) = wait.take() {
                    let _ = w.callback.send(url);
                }
            }
        }
    }

    pub fn cancel_login(&self) {
        if let Some(cancel) = self.login_cancel.lock().unwrap().as_ref() {
            cancel.notify_one();
        }
    }

    async fn start(self: Arc<Self>, client: Client, store_dir: PathBuf, passphrase: String) -> Result<()> {
        let session_tasks = SessionTasks::new();
        *self.session_tasks.lock().unwrap() = session_tasks.clone();
        // Pour le gestionnaire des droits, plus bas : celui des données du compte emporte `session_tasks`.
        let tasks_for_rights = session_tasks.clone();
        let tasks_for_verification = session_tasks.clone();
        // Jeton refusé : abonnement avant la première requête de la session. Le
        // SDK ne garde pas les refus d'avant l'abonnement (#149).
        let session_changes = client.subscribe_to_session_changes();
        let user_id = client.user_id().context("identifiant utilisateur inconnu")?.to_string();
        self.set_state(SessionState::Syncing { user_id: user_id.clone() });
        let sync = Arc::new(Synchro::new(client.clone()).await?);
        let spaces = Arc::new(SpaceService::new(client.clone()).await);
        // Bannières : le SDK évalue chaque événement reçu avec les règles de
        // notification du compte (mentions, mots-clés, salons en sourdine).
        if let Some(alerts) = self.alerts.clone() {
            alerts.session_started(client.rooms().iter().map(|room| room.room_id().to_string()).collect());
            let refresh = self.rooms_refresh.clone();
            let tasks = session_tasks.clone();
            client
                .register_notification_handler(move |notification, room, _| {
                    let alerts = alerts.clone();
                    let refresh = refresh.clone();
                    let tasks = tasks.clone();
                    async move {
                        // Hors du traitement de la synchronisation, qui attend les gestionnaires.
                        tasks.spawn(async move {
                            let shown = alerts.on_notification(notification, room).await;
                            // Android et Mac : la notification sera retirée quand son salon sera
                            // lu (#491, #787). La liste est recalculée une fois les compteurs du salon
                            // à jour : s'il est déjà lu ailleurs, rien d'autre ne la recalculerait.
                            if shown && cfg!(any(target_os = "android", target_os = "macos")) {
                                tokio::time::sleep(notifications::SETTLE).await;
                                refresh.notify_one();
                            }
                        });
                    }
                })
                .await;
        }
        // Mentions récentes (#629) : chaque message que le SDK juge « highlight »
        // (mention, mot-clé, @room), déchiffré, rejoint le journal de l'appareil.
        let journal = Arc::downgrade(&self);
        let tasks = session_tasks.clone();
        client
            .register_notification_handler(move |notification, room, _| {
                let journal = journal.clone();
                let tasks = tasks.clone();
                async move {
                    if let Some(service) = journal.upgrade() {
                        tasks.spawn(service.record_mention(notification, room));
                    }
                }
            })
            .await;
        // Sections de la barre latérale : Tchap web les change dans les réglages
        // du compte et dans les étiquettes des salons. Messages enregistrés : un
        // autre appareil en ajoute ou en retire dans les données du compte (#26).
        let refresh = self.rooms_refresh.clone();
        let service = Arc::downgrade(&self);
        client.add_event_handler(move |event: Raw<AnyGlobalAccountDataEvent>| {
            let refresh = refresh.clone();
            let service = service.clone();
            let tasks = session_tasks.clone();
            async move {
                match event.get_field::<String>("type").ok().flatten().as_deref() {
                    Some(sections::SETTINGS_EVENT) => refresh.notify_one(),
                    Some(saved::SAVED_EVENT) => {
                        // Hors du traitement de la synchronisation, qui attend les gestionnaires.
                        if let Some(service) = service.upgrade() {
                            tasks.spawn(service.saved_changed());
                        }
                    }
                    Some(followed::FOLLOWS_EVENT) => {
                        if let Some(service) = service.upgrade() {
                            tasks.spawn(service.follows_changed());
                        }
                    }
                    _ => {}
                }
            }
        });
        let refresh = self.rooms_refresh.clone();
        client.add_event_handler(move |event: Raw<AnyRoomAccountDataEvent>, room: Room| {
            let refresh = refresh.clone();
            async move {
                match event.get_field::<String>("type").ok().flatten().as_deref() {
                    Some("m.tag") => refresh.notify_one(),
                    // Masquée ou remise depuis un autre appareil (#1825).
                    Some(hidden::HIDDEN_EVENT) => refresh.room(room.room_id().as_str()),
                    _ => {}
                }
            }
        });
        // Les droits d'un salon changent (première lecture tardive, promotion, retrait) : les
        // épinglés du canal ouvert repartent, eux qui disent le droit d'épingler (#1662), et
        // l'interface relit les droits du canal (#1681). Sans cela, ces droits resteraient ceux
        // de l'ouverture.
        let service = Arc::downgrade(&self);
        let tasks = tasks_for_rights;
        client.add_event_handler(move |_: Raw<SyncRoomPowerLevelsEvent>, room: Room| {
            let service = service.clone();
            let tasks = tasks.clone();
            let room_id = room.room_id().to_owned();
            async move {
                // Hors du traitement de la synchronisation, qui attend les gestionnaires.
                if let Some(service) = service.upgrade() {
                    tasks.spawn(service.rights_changed(room_id));
                }
            }
        });
        // Un autre appareil du compte demande une vérification (#1725). La TUI n'a pas
        // d'écran pour y répondre : elle n'écoute pas.
        if cfg!(not(sans_tauri)) {
            let service = Arc::downgrade(&self);
            let tasks = tasks_for_verification;
            client.add_event_handler(move |event: ToDeviceKeyVerificationRequestEvent, client: Client| {
                let service = service.clone();
                let tasks = tasks.clone();
                async move {
                    if let Some(service) = service.upgrade() {
                        let flow_id = event.content.transaction_id;
                        tasks.spawn(service.verification_received(client, event.sender, flow_id));
                    }
                }
            });
        }
        // Relevées avant la synchronisation : celles que la base gardait (#1169).
        let invitations = client.invited_rooms();
        sync.start().await;
        // Ce que l'appareil connaît du compte : `profile_task` demande le reste au serveur,
        // que l'ouverture n'attend pas (#1548).
        let display_name = person_name(stored_name(&client).await.as_deref(), &user_id);
        let avatar = client.account().get_cached_avatar_url().await.ok().flatten().map(|url| url.to_string());
        *self.me.lock().unwrap() = Some(Me { user_id, display_name, avatar });
        // Réglages des notifications par canal : Tchap web et Element les
        // changent aussi, dans les règles de notification du compte.
        let notification_settings = client.notification_settings().await;
        let mut rules_changes = notification_settings.subscribe_to_changes();
        let refresh = self.rooms_refresh.clone();
        // Abonnée avant la liste des salons : aucun compte de la pastille ne se perd.
        let badge_counts = self.badge.subscribe();
        #[cfg_attr(not(all(desktop, not(test))), allow(unused_mut))]
        let mut tasks = vec![
            tauri::async_runtime::spawn(self.clone().badge_task(badge_counts)),
            tauri::async_runtime::spawn(self.clone().rooms_task(
                client.clone(),
                sync.clone(),
                spaces.clone(),
                notification_settings.clone(),
            )),
            tauri::async_runtime::spawn(async move {
                while let Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) = rules_changes.recv().await {
                    refresh.notify_one();
                }
            }),
            tauri::async_runtime::spawn(self.clone().threads_task(client.clone())),
            tauri::async_runtime::spawn(self.clone().digest_rooms_task(client.clone())),
            tauri::async_runtime::spawn(self.clone().recovery_task(client.clone(), sync.clone())),
            tauri::async_runtime::spawn(self.clone().startup_task(sync.clone(), store_dir.clone())),
            tauri::async_runtime::spawn(self.clone().left_rooms_task(client.clone(), sync.clone(), invitations)),
        ];
        // Bureau : sortie de veille et changement de réseau (#700). Pas dans les
        // essais, où l'horloge et le réseau sont ceux de la machine.
        #[cfg(all(desktop, not(test)))]
        tasks.push(tauri::async_runtime::spawn(self.clone().wake_task(sync.clone())));
        // Synthèse (#1021) : les restes d'un lancement interrompu sont effacés,
        // et le rythme part si elle est activée. Sa tâche est à part : elle
        // n'existe que le temps où la synthèse est activée.
        #[cfg(all(desktop, not(sans_tauri)))]
        let digest = self.digest_opened(&client, &store_dir).await;
        // La surveillance du jeton part une fois la session rangée, verrou tenu :
        // un refus déjà reçu lance aussitôt `teardown`, qui doit trouver la
        // session à fermer. Sinon elle continuerait en arrière-plan.
        let mut active = self.active.lock().await;
        let active = active.insert(Active {
            client,
            sync,
            spaces,
            notification_settings,
            tasks,
            timelines: HashMap::new(),
            openings: HashMap::new(),
            files: HashMap::new(),
            store_dir,
            passphrase,
            #[cfg(all(desktop, not(sans_tauri)))]
            digest,
        });
        active.tasks.push(tauri::async_runtime::spawn(self.clone().session_watch_task(session_changes)));
        // De même pour la vérification : elle ouvre l'app, parfois aussitôt (#1544),
        // et l'interface demande alors un canal à la session.
        active.tasks.push(tauri::async_runtime::spawn(self.clone().verification_task(active.client.clone())));
        let profile = self.clone().profile_task(active.client.clone(), active.sync.clone());
        active.tasks.push(tauri::async_runtime::spawn(profile));
        // Mentions récentes (#629) : l'historique notifié par le serveur, une fois.
        active.tasks.push(tauri::async_runtime::spawn(self.clone().backfill_mentions()));
        // Rappels (#661) : la bannière à l'heure dite.
        active.tasks.push(tauri::async_runtime::spawn(self.clone().reminders_task()));
        // Recherche (#672) : la remontée de l'historique pour l'index, au bureau.
        #[cfg(all(desktop, not(test)))]
        active.tasks.push(tauri::async_runtime::spawn(search::backfill(
            self.clone(),
            active.client.clone(),
            active.sync.clone(),
        )));
        Ok(())
    }

    /// Retour au premier plan (téléphone) : relance la synchronisation que le
    /// système a pu couper pendant que l'app était en arrière-plan.
    #[cfg_attr(desktop, allow(dead_code))]
    pub async fn resume_sync(&self) {
        let sync = self.active.lock().await.as_ref().map(|active| active.sync.clone());
        if let Some(sync) = sync {
            sync.start().await;
        }
    }

    /// iPhone, réveil en arrière-plan (`refresh.rs`) : la synchronisation
    /// reprend quelques secondes, le temps de recevoir et de signaler les
    /// nouveaux messages. iOS accorde une trentaine de secondes.
    #[cfg(target_os = "ios")]
    pub async fn catch_up(&self) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        if let Some(alerts) = &self.alerts {
            alerts.set_catching_up(true);
        }
        // App lancée par le réveil : la session se restaure d'abord.
        let sync = loop {
            if let Some(active) = self.active.lock().await.as_ref() {
                break Some(active.sync.clone());
            }
            if tokio::time::Instant::now() >= deadline {
                break None;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        if let Some(sync) = sync {
            sync.start().await;
            tokio::time::sleep_until(deadline).await;
        }
        if let Some(alerts) = &self.alerts {
            alerts.caught_up();
        }
    }

    /// Suit l'état de vérification de la session : sans vérification, les
    /// autres appareils n'envoient plus les clés des nouveaux messages.
    async fn verification_task(self: Arc<Self>, client: Client) {
        let encryption = client.encryption();
        let backups = encryption.backups();
        // Le SDK lit d'abord l'appareil dans la base locale, puis interroge le
        // serveur. En panne (503), celui-ci le ferait attendre un quart d'heure
        // (#1544) : une session vérifiée s'ouvre sans lui. Les autres attendent
        // sa réponse, qui dit s'il faut demander la clé de récupération.
        let initialized = encryption.wait_for_e2ee_initialization_tasks();
        pin_mut!(initialized);
        let mut initializing = true;
        let mut verification = encryption.verification_state();
        while initializing && verification.get() != VerificationState::Verified {
            tokio::select! {
                () = &mut initialized => initializing = false,
                Some(_) = verification.next() => {}
            }
        }
        // Nouvel abonnement : ce que l'initialisation a changé est déjà lu, et
        // n'abrège pas l'attente ci-dessous.
        let mut verification = encryption.verification_state();
        let recovery_states = encryption.recovery().state_stream();
        let backup_states = backups.state_stream();
        pin_mut!(recovery_states, backup_states);
        // Encore inconnu à la première connexion : l'app se montrerait un instant avant
        // l'écran de la clé (#1547). Le SDK signale un état même quand il n'a pas changé,
        // et un compte sans clés de signature reste inconnu : la réponse du serveur sur les
        // clés du compte tranche dans les deux cas. Sans elle, l'app s'ouvre au bout de la
        // limite, et la clé est demandée dès que l'état est connu.
        if verification.get() == VerificationState::Unknown {
            let known = async {
                if let Some(me) = client.user_id()
                    && encryption.request_user_identity(me).await.is_ok()
                {
                    return;
                }
                while verification.get() == VerificationState::Unknown && verification.next().await.is_some() {}
            };
            let _ = tokio::time::timeout(VERIFICATION_KNOWN, known).await;
        }
        // Le serveur a-t-il une sauvegarde des clés ? La réponse peut tarder autant :
        // elle ne retient ni l'ouverture, ni les changements qui suivent.
        let on_server = backup_on_server(&client);
        pin_mut!(on_server);
        let mut asking = false;
        // Faux quand seule cette réponse vient d'arriver : pas de nouvelle question.
        let mut changed = true;
        loop {
            if changed {
                asking = !backups.are_enabled().await;
                if asking {
                    on_server.set(backup_on_server(&client));
                } else {
                    self.set_keys_missing(false);
                }
                self.apply_verification(verification.get(), encryption.recovery().state());
            }
            changed = true;
            tokio::select! {
                next = verification.next() => if next.is_none() { break },
                next = recovery_states.next() => if next.is_none() { break },
                next = backup_states.next() => if next.is_none() { break },
                () = &mut initialized, if initializing => initializing = false,
                missing = &mut on_server, if asking => {
                    asking = false;
                    changed = false;
                    if self.set_keys_missing(missing) {
                        self.apply_verification(verification.get(), encryption.recovery().state());
                    }
                }
            }
        }
    }

    /// Sauvegarde des clés présente sur le serveur, mais pas ouverte ici
    /// (#551) : session reprise d'une version qui ne la demandait pas, ou
    /// vérifiée par un appareil qui n'a pas envoyé sa clé. Dit si cela change.
    fn set_keys_missing(&self, missing: bool) -> bool {
        let changed = self.keys_missing.swap(missing, Ordering::Relaxed) != missing;
        if changed {
            tracing::info!("sauvegarde des clés {}", if missing { "absente de cet appareil" } else { "ouverte" });
        }
        changed
    }

    fn apply_verification(&self, verification: VerificationState, recovery: RecoveryState) {
        if self.verification_busy.load(Ordering::Relaxed) {
            return;
        }
        // Verrou tenu jusqu'au bout : un nom reçu entre-temps (`show_me`) n'est pas
        // recouvert par celui d'avant (#1548).
        let session = self.me.lock().unwrap();
        let Some(me) = session.clone() else { return };
        let current = self.session_state();
        if !matches!(
            current,
            SessionState::Syncing { .. } | SessionState::Ready { .. } | SessionState::NeedsRecovery { .. }
        ) {
            return;
        }
        let needs_key = verification == VerificationState::Unverified
            && !self.stop_asking_recovery.load(Ordering::Relaxed)
            && matches!(recovery, RecoveryState::Enabled | RecoveryState::Incomplete);
        if needs_key {
            if !matches!(current, SessionState::NeedsRecovery { .. }) {
                self.set_state(SessionState::NeedsRecovery {
                    user_id: me.user_id,
                    error: None,
                    other_server: self.on_other_server(),
                });
            }
        } else {
            self.set_state(SessionState::Ready {
                user_id: me.user_id,
                display_name: me.display_name,
                avatar: me.avatar,
                keys_missing: self.keys_missing.load(Ordering::Relaxed),
                other_server: self.on_other_server(),
                verified: verification == VerificationState::Verified || self.verified_here.load(Ordering::Relaxed),
            });
        }
    }

    /// Jeton refusé par le serveur (session fermée depuis un autre appareil,
    /// appareil perdu par exemple, ou expirée) : fin de session comme une
    /// déconnexion, sans appeler le serveur. La base et la session sont effacées.
    async fn session_watch_task(self: Arc<Self>, mut changes: broadcast::Receiver<SessionChange>) {
        loop {
            match changes.recv().await {
                Ok(SessionChange::UnknownToken { .. }) => break,
                Ok(_) => {}
                // Le canal du SDK ne garde qu'un message : plusieurs requêtes
                // refusées d'un coup en font perdre. Le suivant est le dernier reçu.
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
        tracing::warn!("jeton refusé par le serveur : fin de session");
        let error = "Votre session a été fermée (expirée ou déconnectée depuis un autre appareil). Reconnectez-vous.";
        // À part : `teardown` arrête les tâches de la session, celle-ci comprise.
        tauri::async_runtime::spawn(self.teardown(Some(error.into()), false));
    }

    /// L'erreur rendue est la phrase à afficher (#1610).
    pub async fn recover(&self, key: String) -> Result<()> {
        let client = self.client().await?;
        let result = key_refusal::recover(&client, key.trim(), key_refusal::LIMIT).await;
        // Vérifiée seulement si le coffre avait la clé de signature des
        // appareils : le SDK s'en sert alors pour signer celui-ci. Sans elle
        // (coffre incomplet, ou secrets chiffrés avec une autre clé), la clé
        // ouvre le coffre sans rien signer (#325).
        let signed = result.is_ok()
            && client.encryption().cross_signing_status().await.is_some_and(|status| status.has_self_signing);
        // La session a pu prendre fin pendant l'appel au serveur (jeton
        // refusé) : la réponse ne la rouvre pas, et rien n'en passe à la
        // suivante. Verrou tenu jusqu'au bout : `teardown` retire la session
        // avant de remettre les drapeaux à zéro.
        let session = self.me.lock().unwrap();
        let me = session.clone().context("session fermée pendant la vérification")?;
        match result {
            Ok(()) => {
                // Clé acceptée : on ne la redemande plus pendant cette session,
                // même si l'état de vérification met un instant à se mettre à jour.
                self.stop_asking_recovery.store(true, Ordering::Relaxed);
                self.verified_here.store(signed, Ordering::Relaxed);
                // La clé ouvre aussi la sauvegarde des clés (#551).
                self.keys_missing.store(false, Ordering::Relaxed);
                self.set_state(SessionState::Ready {
                    user_id: me.user_id,
                    display_name: me.display_name,
                    avatar: me.avatar,
                    keys_missing: self.keys_missing.load(Ordering::Relaxed),
                    other_server: self.on_other_server(),
                    verified: signed,
                });
                Ok(())
            }
            Err(refusal) => {
                tracing::warn!("session non vérifiée par la clé de récupération : {}", refusal.log());
                // Clé tapée dans l'app déjà ouverte : elle le reste, et l'erreur rendue
                // se lit dans la fenêtre de la clé.
                if !matches!(self.session_state(), SessionState::Ready { .. }) {
                    self.set_state(SessionState::NeedsRecovery {
                        user_id: me.user_id,
                        error: Some(refusal.message().into()),
                        other_server: self.on_other_server(),
                    });
                }
                Err(anyhow!(refusal.message()))
            }
        }
    }

    pub fn skip_recovery(&self) {
        // Arrivé après la fin de la session : rien, le choix ne passe pas à la
        // suivante. Verrou tenu, comme dans `recover`.
        let session = self.me.lock().unwrap();
        let Some(me) = session.clone() else { return };
        self.stop_asking_recovery.store(true, Ordering::Relaxed);
        self.set_state(SessionState::Ready {
            user_id: me.user_id,
            display_name: me.display_name,
            avatar: me.avatar,
            keys_missing: self.keys_missing.load(Ordering::Relaxed),
            other_server: self.on_other_server(),
            verified: false,
        });
    }

    // ----------------------------------------------------------- vérification

    fn emit_verification(&self, update: VerificationUpdate) {
        let _ = self.app.emit("verification", update);
    }

    /// Bandeau dans l'interface : un refus du serveur arrivé tard, par exemple.
    fn notice(&self, message: &str) {
        let _ = self.app.emit("notice", message);
    }

    /// Demande à un autre appareil déjà connecté (Tchap sur le téléphone, par
    /// exemple) de confirmer cette session, par comparaison d'emojis.
    pub async fn verification_start(self: Arc<Self>) -> Result<()> {
        let attempt = self.end_verification(true).await;
        let request = match self.clone().send_verification_request(attempt).await {
            Ok(Some(request)) => request,
            Ok(None) => return Ok(()),
            // Dit aussi par l'événement : la TUI ne lit que lui.
            Err(e) if self.verification_failed(attempt, format!("{e:#}")) => return Err(e),
            Err(_) => return Ok(()),
        };
        // Sous le verrou : un abandon passe avant, et rien ne démarre, ou après, et il
        // trouve le suivi à arrêter.
        let mut verifying = self.verifying.lock().unwrap();
        if verifying.attempt == attempt {
            self.verification_busy.store(true, Ordering::Relaxed);
            self.emit_verification(VerificationUpdate::Requested);
            verifying.task = Some(tauri::async_runtime::spawn(self.clone().verification_flow(attempt, request, false)));
        }
        Ok(())
    }

    /// Une demande partie d'un autre appareil (#1725). Seules comptent celles de notre
    /// compte, et une seule vérification à la fois : celle en cours reste.
    async fn verification_received(self: Arc<Self>, client: Client, sender: OwnedUserId, flow_id: OwnedTransactionId) {
        if client.user_id() != Some(&*sender) {
            return;
        }
        let Some(request) = client.encryption().get_verification_request(&sender, &flow_id).await else { return };
        let VerificationRequestState::Requested { other_device_data, .. } = request.state() else { return };
        let taken = {
            let mut verifying = self.verifying.lock().unwrap();
            let busy = verifying.busy();
            if !busy {
                let attempt = verifying.attempt + 1;
                let (accept, accepted) = oneshot::channel();
                let device = other_device_data.device_id().to_owned();
                let name = other_device_data.display_name().unwrap_or(device.as_str()).to_owned();
                let flow = self.clone().received_flow(attempt, client, request.clone(), device, name, accepted);
                // La précédente, annulée, retenait peut-être encore l'état de la session.
                self.verification_busy.store(false, Ordering::Relaxed);
                *verifying = Verifying {
                    attempt,
                    taken: true,
                    request: Some(request.clone()),
                    accept: Some(accept),
                    sas: None,
                    task: Some(tauri::async_runtime::spawn(flow)),
                };
            }
            busy
        };
        if taken {
            // Le SDK annule les deux quand il en a deux du même compte : celle-ci s'arrête
            // avant que la nôtre ne parte.
            tracing::info!("demande de vérification reçue pendant une autre : refusée");
            let _ = request.cancel().await;
        }
    }

    /// Montre une demande reçue et attend la réponse. Annulée, expirée ou acceptée sur un
    /// autre appareil entre-temps, elle s'arrête ; acceptée ici, la comparaison suit.
    async fn received_flow(
        self: Arc<Self>,
        attempt: u64,
        client: Client,
        request: VerificationRequest,
        device: OwnedDeviceId,
        name: String,
        mut accepted: oneshot::Receiver<()>,
    ) {
        if !one_side_verified(&client, &device).await {
            tracing::info!("demande de vérification ignorée : aucun des deux appareils n'est vérifié");
            let mut verifying = self.verifying.lock().unwrap();
            if verifying.attempt == attempt {
                verifying.clear();
            }
            return;
        }
        let mut changes = Box::pin(request.changes());
        let mut state = request.state();
        if !matches!(state, VerificationRequestState::Cancelled(_)) {
            self.emit_step(attempt, VerificationUpdate::Received { device: name });
        }
        loop {
            if let VerificationRequestState::Cancelled(info) = &state {
                return self.stop_flow(attempt, cancel_reason(info));
            }
            tokio::select! {
                answer = &mut accepted => match answer {
                    Ok(()) => break,
                    // Refusée, ou la session se ferme.
                    Err(_) => return,
                },
                next = changes.next() => match next {
                    Some(next) => state = next,
                    None => return,
                },
            }
        }
        if let Err(e) = request.accept_with_methods(vec![VerificationMethod::SasV1]).await {
            let _ = request.cancel().await;
            return self.stop_flow(attempt, format!("La demande n'a pas pu être acceptée ({e})."));
        }
        self.verification_flow(attempt, request, true).await;
    }

    /// « Accepter » une demande reçue. « Refuser » est un abandon (`verification_cancel`).
    pub fn verification_accept(&self) -> Result<()> {
        let mut verifying = self.verifying.lock().unwrap();
        let accept = verifying.accept.take().context("Cette demande de vérification n'est plus valable.")?;
        self.verification_busy.store(true, Ordering::Relaxed);
        let _ = accept.send(());
        Ok(())
    }

    /// Envoie la demande à nos autres appareils : ceux que notre identité a
    /// signés (les sessions non vérifiées ne la reçoivent pas).
    ///
    /// Le SDK choisit les destinataires dans la liste des appareils qu'il a déjà.
    /// Juste après la connexion, elle peut dater : un appareil ajouté depuis ne
    /// recevrait rien (#1138). On la redemande donc au serveur avant chaque envoi.
    /// Et quand aucun appareil n'est signé, le SDK écrit à tous les autres, qui ne
    /// peuvent pas vérifier cette session : on le dit plutôt que de faire attendre.
    ///
    /// Reste un cas que l'envoi ne voit pas : un appareil qui ne connaît pas encore
    /// cette session écarte la demande. L'écran propose alors de la renvoyer.
    ///
    /// `None` : la tentative a été abandonnée entre-temps (#1144). Avant l'envoi, rien
    /// ne part ; pendant, la demande est annulée sur les autres appareils.
    async fn send_verification_request(self: Arc<Self>, attempt: u64) -> Result<Option<VerificationRequest>> {
        let client = self.client().await?;
        let user_id = client.user_id().context("non connecté")?.to_owned();
        let encryption = client.encryption();
        let identity = encryption
            .request_user_identity(&user_id)
            .await
            .context("lecture des appareils de votre compte")?
            .context("Votre compte n'a pas encore de clés de chiffrement\u{a0}: utilisez la clé de récupération.")?;
        let devices = encryption.get_user_devices(&user_id).await?;
        let mut recipients = 0;
        for device in devices.devices().filter(|device| Some(device.device_id()) != client.device_id()) {
            // Le critère du SDK pour ses destinataires.
            let signed = device.is_cross_signed_by_owner();
            recipients += usize::from(signed);
            tracing::debug!(
                device = %device.device_id(),
                name = device.display_name().unwrap_or("?"),
                signed,
                "appareil du compte"
            );
        }
        tracing::info!("demande de vérification : {recipients} appareil(s) peuvent la recevoir");
        if recipients == 0 {
            anyhow::bail!(
                "Aucun autre appareil vérifié n'est connecté à votre compte\u{a0}: utilisez la clé de récupération."
            );
        }
        if self.verifying.lock().unwrap().attempt != attempt {
            return Ok(None);
        }
        let request = identity
            .request_verification_with_methods(vec![VerificationMethod::SasV1])
            .await
            .context("envoi de la demande de vérification")?;
        let kept = {
            let mut verifying = self.verifying.lock().unwrap();
            let current = verifying.attempt == attempt;
            if current {
                verifying.request = Some(request.clone());
            }
            current
        };
        if !kept {
            let _ = request.cancel().await;
            return Ok(None);
        }
        Ok(Some(request))
    }

    /// Suit la demande, puis la comparaison d'emojis. Les deux appareils
    /// peuvent lancer la comparaison en même temps : le protocole n'en garde
    /// qu'une (celle de l'appareil à l'identifiant le plus petit) et la demande
    /// passe alors à celle-là, qu'il faut accepter si c'est celle de l'autre.
    ///
    /// `received` : la demande vient de l'autre appareil (#1725), rien n'est à renvoyer.
    async fn verification_flow(self: Arc<Self>, attempt: u64, mut request: VerificationRequest, received: bool) {
        enum Next {
            Request(Option<VerificationRequestState>),
            Sas(Option<SasState>),
        }
        let mut request_changes = Box::pin(request.changes());
        let mut request_state = Some(request.state());
        let mut sent_at = Instant::now();
        let mut resent = received;
        let mut sas: Option<SasVerification> = None;
        let mut sas_changes: Option<SasChanges> = None;
        let mut sas_state: Option<SasState> = None;
        let mut started = false;
        loop {
            match request_state.take() {
                Some(VerificationRequestState::Ready { .. }) if !started => {
                    started = true;
                    self.emit_step(attempt, VerificationUpdate::Accepted);
                    match request.start_sas().await {
                        Ok(Some(ours)) => match self.follow_sas(attempt, &ours).await {
                            Ok((changes, state)) => {
                                (sas, sas_changes, sas_state) = (Some(ours), Some(changes), Some(state))
                            }
                            Err(e) => {
                                return self.stop_flow(attempt, format!("La comparaison n'a pas pu démarrer ({e:#})."));
                            }
                        },
                        Ok(None) => {}
                        Err(e) => {
                            return self.stop_flow(attempt, format!("La comparaison n'a pas pu démarrer ({e})."));
                        }
                    }
                }
                Some(VerificationRequestState::Transitioned { verification, .. }) => match verification {
                    // Comparaison retenue : la nôtre, ou celle de l'autre appareil si
                    // les deux l'ont lancée en même temps. On la suit dans tous les
                    // cas (le SDK dit « lancée par nous » pour les deux, car c'est
                    // nous qui avons envoyé la demande).
                    Verification::SasV1(kept) => match self.follow_sas(attempt, &kept).await {
                        Ok((changes, state)) => {
                            (sas, sas_changes, sas_state) = (Some(kept), Some(changes), Some(state))
                        }
                        Err(e) => {
                            return self.stop_flow(attempt, format!("La comparaison n'a pas pu démarrer ({e:#})."));
                        }
                    },
                    _ => {
                        let _ = request.cancel().await;
                        return self.stop_flow(
                            attempt,
                            "L'autre appareil propose un QR code\u{a0}: choisissez plutôt la comparaison d'emojis."
                                .into(),
                        );
                    }
                },
                Some(VerificationRequestState::Done) => return self.verification_succeeded(attempt).await,
                Some(VerificationRequestState::Cancelled(info)) => {
                    // Un appareil qui garde une demande précédente restée sans suite
                    // (l'app fermée pendant l'attente) annule l'ancienne et la
                    // nouvelle dès qu'il reçoit celle-ci, sans que personne ait rien
                    // refusé. L'ancienne étant alors annulée partout, on renvoie la
                    // demande, une fois.
                    let automatic = matches!(info.cancel_code(), CancelCode::User)
                        && !info.cancelled_by_us()
                        && sent_at.elapsed() < Duration::from_secs(5);
                    if !started && !resent && automatic {
                        resent = true;
                        tracing::info!("demande annulée aussitôt par un autre appareil : nouvel envoi");
                        // Dans sa propre tâche : un abandon arrête ce suivi, mais pas un
                        // envoi commencé, qui s'annule alors de lui-même (#1144).
                        let resend = tauri::async_runtime::spawn(self.clone().send_verification_request(attempt));
                        match resend.await.map_err(anyhow::Error::from).flatten() {
                            Ok(None) => return,
                            Ok(Some(fresh)) => {
                                request = fresh;
                                request_changes = Box::pin(request.changes());
                                request_state = Some(request.state());
                                sent_at = Instant::now();
                                continue;
                            }
                            Err(e) => return self.stop_flow(attempt, format!("{e:#}")),
                        }
                    }
                    return self.stop_flow(attempt, cancel_reason(&info));
                }
                _ => {}
            }
            match sas_state.take() {
                Some(SasState::KeysExchanged { emojis: Some(sas_emojis), .. }) => {
                    let emojis = sas_emojis
                        .indices
                        .iter()
                        .zip(sas_emojis.emojis.iter())
                        .map(|(index, emoji)| SasEmoji {
                            index: *index,
                            symbol: emoji.symbol.to_owned(),
                            description: emoji.description.to_owned(),
                        })
                        .collect();
                    self.emit_step(attempt, VerificationUpdate::Emojis { emojis });
                }
                Some(SasState::KeysExchanged { emojis: None, .. }) => {
                    if let Some(current) = &sas {
                        let _ = current.cancel().await;
                    }
                    return self.stop_flow(attempt, "L'autre appareil ne propose pas la comparaison d'emojis.".into());
                }
                Some(SasState::Confirmed) => self.emit_step(attempt, VerificationUpdate::Confirmed),
                Some(SasState::Done { .. }) => return self.verification_succeeded(attempt).await,
                Some(SasState::Cancelled(info)) => return self.stop_flow(attempt, cancel_reason(&info)),
                _ => {}
            }
            let next = tokio::select! {
                next = request_changes.next() => Next::Request(next),
                next = async {
                    match sas_changes.as_mut() {
                        Some(changes) => changes.next().await,
                        None => std::future::pending().await,
                    }
                } => Next::Sas(next),
            };
            match next {
                Next::Request(Some(state)) => request_state = Some(state),
                Next::Request(None) => return,
                Next::Sas(Some(state)) => sas_state = Some(state),
                Next::Sas(None) => sas_changes = None,
            }
        }
    }

    /// Suit une comparaison d'emojis et l'accepte si elle attend notre accord,
    /// c'est-à-dire si l'autre appareil l'a lancée (sans effet sinon).
    async fn follow_sas(&self, attempt: u64, sas: &SasVerification) -> Result<(SasChanges, SasState)> {
        {
            let mut verifying = self.verifying.lock().unwrap();
            if verifying.attempt == attempt {
                verifying.sas = Some(sas.clone());
            }
        }
        let changes: SasChanges = Box::pin(sas.changes());
        sas.accept().await?;
        Ok((changes, sas.state()))
    }

    async fn verification_succeeded(&self, attempt: u64) {
        self.stop_asking_recovery.store(true, Ordering::Relaxed);
        self.verified_here.store(true, Ordering::Relaxed);
        self.emit_step(attempt, VerificationUpdate::Done);
        // L'autre appareil envoie aussitôt la clé de la sauvegarde des messages.
        // On l'attend un peu avant d'ouvrir les canaux : l'historique se
        // déchiffre alors dès l'ouverture.
        if let Ok(client) = self.client().await
            && matches!(client.encryption().recovery().state(), RecoveryState::Enabled | RecoveryState::Incomplete)
        {
            let backups = client.encryption().backups();
            let states = backups.state_stream();
            pin_mut!(states);
            let _ = tokio::time::timeout(Duration::from_secs(20), async {
                while !matches!(backups.state(), BackupState::Enabled) {
                    if states.next().await.is_none() {
                        break;
                    }
                }
            })
            .await;
        }
        {
            let mut verifying = self.verifying.lock().unwrap();
            if verifying.attempt != attempt {
                return;
            }
            verifying.clear();
            self.verification_busy.store(false, Ordering::Relaxed);
        }
        if let Some(me) = self.me.lock().unwrap().clone() {
            self.set_state(SessionState::Ready {
                user_id: me.user_id,
                display_name: me.display_name,
                avatar: me.avatar,
                keys_missing: self.keys_missing.load(Ordering::Relaxed),
                other_server: self.on_other_server(),
                verified: true,
            });
        }
    }

    /// Fin sur un échec, montré à l'agent. Rend `false`, sans rien faire, si la
    /// tentative n'est plus celle en cours : elle a été abandonnée.
    fn verification_failed(&self, attempt: u64, reason: String) -> bool {
        let mut verifying = self.verifying.lock().unwrap();
        if verifying.attempt != attempt {
            return false;
        }
        tracing::warn!("vérification interrompue : {reason}");
        verifying.clear();
        self.verification_busy.store(false, Ordering::Relaxed);
        self.emit_verification(VerificationUpdate::Cancelled { reason });
        true
    }

    /// Le même, pour un suivi qui s'arrête là.
    fn stop_flow(&self, attempt: u64, reason: String) {
        self.verification_failed(attempt, reason);
    }

    /// Une étape du suivi, montrée tant que sa tentative est celle en cours.
    fn emit_step(&self, attempt: u64, update: VerificationUpdate) {
        let verifying = self.verifying.lock().unwrap();
        if verifying.attempt == attempt {
            self.emit_verification(update);
        }
    }

    /// « Ils correspondent ».
    pub async fn verification_confirm(&self) -> Result<()> {
        let sas = self.verifying.lock().unwrap().sas.clone().context("aucune comparaison en cours")?;
        sas.confirm().await.context("confirmation de la vérification")?;
        Ok(())
    }

    /// « Ils ne correspondent pas » : la vérification est annulée par sécurité.
    pub async fn verification_mismatch(&self) -> Result<()> {
        let sas = self.verifying.lock().unwrap().sas.clone().context("aucune comparaison en cours")?;
        sas.mismatch().await.context("refus de la vérification")?;
        Ok(())
    }

    /// Abandon par l'utilisateur.
    pub async fn verification_cancel(&self) {
        self.end_verification(false).await;
    }

    /// Met fin à la tentative en cours, et rend le numéro de la suivante. Un envoi
    /// pas encore fini le voit et s'arrête de lui-même (#1144). `taken` : la suivante
    /// commence tout de suite.
    async fn end_verification(&self, taken: bool) -> u64 {
        let (ended, next) = {
            let mut verifying = self.verifying.lock().unwrap();
            let next = verifying.attempt + 1;
            // Avec le numéro : l'état « en cours » est celui de la même tentative.
            self.verification_busy.store(false, Ordering::Relaxed);
            (std::mem::replace(&mut *verifying, Verifying { attempt: next, taken, ..Verifying::default() }), next)
        };
        if let Some(task) = ended.task {
            task.abort();
        }
        if let Some(sas) = ended.sas {
            let _ = sas.cancel().await;
        } else if let Some(request) = ended.request {
            let _ = request.cancel().await;
        }
        next
    }

    pub async fn logout(self: Arc<Self>) -> Result<()> {
        self.teardown(None, true).await;
        Ok(())
    }

    /// Lance une tâche qui s'arrête avec la session (#1612).
    fn spawn_in_session(&self, task: impl Future<Output = ()> + Send + 'static) {
        self.session_tasks.lock().unwrap().spawn(task);
    }

    async fn end_session_tasks(&self) {
        let tasks = self.session_tasks.lock().unwrap().clone();
        tasks.end().await;
    }

    async fn teardown(self: Arc<Self>, error: Option<String>, server_logout: bool) {
        // Avant toute attente : l'app quittée au milieu ne se rouvre pas connectée (#1608).
        self.app.clear_session();
        self.session_kept.store(false, Ordering::Relaxed);
        let mut notice = None;
        let mut erased = Ok(());
        let _ = tokio::time::timeout(CANCEL_LIMIT, self.verification_cancel()).await;
        self.note_fermeture("verrou active");
        // Verrou tenu jusqu'à l'écran de connexion : une connexion attend la fin de
        // l'effacement. Aucune attente ne suit celle de la base.
        let mut session = self.active.lock().await;
        let active = session.take();
        // Second clic, ou jeton refusé entre-temps : ce que la première a dit reste affiché.
        if active.is_none() && matches!(self.session_state(), SessionState::LoggedOut { .. }) {
            self.note_fermeture("fini");
            return;
        }
        if let Some(active) = active {
            self.note_fermeture("arrêt des tâches");
            for task in &active.tasks {
                task.abort();
            }
            active.stop_timelines();
            self.note_fermeture("fin des tâches de session");
            self.end_session_tasks().await;
            // Une demande reçue pendant l'arrêt (#1725) : son suivi tiendrait la base.
            let _ = tokio::time::timeout(CANCEL_LIMIT, self.verification_cancel()).await;
            // Synthèse : les listes des modèles en cours tiennent la clé ; elles
            // s'arrêtent avant l'effacement de la base qui la range.
            #[cfg(all(desktop, not(sans_tauri)))]
            self.digest_erasures.send_modify(|erasures| *erasures += 1);
            // Synthèse (#1021) : iterion s'arrête et son dossier de travail
            // s'efface avant la base du compte, qui le contient.
            #[cfg(all(desktop, not(sans_tauri)))]
            let mut active = active;
            #[cfg(all(desktop, not(sans_tauri)))]
            self.note_fermeture("digest.halt");
            #[cfg(all(desktop, not(sans_tauri)))]
            active.digest.halt(digest::HALT_PATIENCE).await;
            self.note_fermeture("sync.stop");
            // À part : passé la limite, l'ordre d'arrêt est encore redonné.
            let stop = tauri::async_runtime::spawn(sending::stop_sync(active.sync.clone()));
            if tokio::time::timeout(STOP_LIMIT, stop).await.is_err() {
                tracing::warn!("synchronisation pas arrêtée après {STOP_LIMIT:?} : la session s'efface quand même");
            }
            self.note_fermeture("déconnexion serveur");
            if server_logout && !server_told(&active.client).await {
                notice = Some(LOGOUT_UNCONFIRMED.to_owned());
            }
            let dir = active.store_dir.clone();
            drop(active);
            self.note_fermeture("effacement");
            erased = Self::erase_store(dir).await;
        }
        self.note_fermeture("fini");
        self.forget(|service| &service.saved_cipher);
        if let Some(alerts) = &self.alerts {
            alerts.session_ended();
        }
        *self.me.lock().unwrap() = None;
        *self.rooms.lock().unwrap() = RoomsUpdate::default();
        self.access_rules.lock().unwrap().clear();
        *self.digest_rooms.lock().unwrap() = digest::RoomsSeen::default();
        *self.access_asked.lock().unwrap() = None;
        *self.ignored_cache.lock().unwrap() = None;
        self.names.lock().unwrap().clear();
        self.avatars.lock().unwrap().clear();
        self.names_asked.lock().unwrap().clear();
        self.thread_counts.lock().unwrap().clear();
        self.thread_roots_asked.lock().unwrap().clear();
        self.replies_asked.lock().unwrap().clear();
        self.replies_lost.lock().unwrap().clear();
        self.pins_answers.lock().unwrap().clear();
        self.thread_marks.lock().unwrap().clear();
        self.threads_due.lock().unwrap().clear();
        self.known_threads.lock().unwrap().clear();
        self.focused.lock().unwrap().clear();
        self.fetched_targets.lock().unwrap().clear();
        self.participated.clear();
        self.written_threads.lock().unwrap().clear();
        self.team_threads.clear();
        self.antivirus.clear();
        self.forget(|service| &service.identity);
        self.stop_asking_recovery.store(false, Ordering::Relaxed);
        self.keys_missing.store(false, Ordering::Relaxed);
        self.verified_here.store(false, Ordering::Relaxed);
        // Le journal du bureau part avec la session (#345) : il note des
        // identifiants de salons, parfois de personnes.
        #[cfg(desktop)]
        {
            crate::logs::clear();
            let cause = if server_logout { "déconnexion" } else { "session fermée par le serveur" };
            tracing::info!("fin de session ({cause}) : journal effacé");
        }
        // Après l'effacement du journal, qui l'emporterait.
        if let Err(error) = erased {
            tracing::warn!("base locale pas effacée, le lancement suivant réessaie : {error}");
        }
        self.set_state(SessionState::LoggedOut { error, kept: false, notice });
    }

    /// Oublie une valeur de la session. Une requête au serveur peut tenir son verrou :
    /// la déconnexion ne l'attend pas, et la valeur s'efface dès qu'il se libère, avant
    /// que la session suivante ne la lise.
    fn forget<T: Send + 'static>(self: &Arc<Self>, slot: fn(&Self) -> &AsyncMutex<Option<T>>) {
        if let Ok(mut value) = slot(self).try_lock() {
            *value = None;
            return;
        }
        let this = self.clone();
        tauri::async_runtime::spawn(async move { *slot(&this).lock().await = None });
    }

    /// Écran de connexion. Le trousseau est vide ou vient d'être effacé, sauf
    /// s'il n'a pas pu être lu au lancement : la session rangée l'est toujours
    /// (`kept`), et l'interface garde ce qu'elle a pour elle.
    fn logged_out(&self, error: Option<String>) {
        let kept = self.session_kept.load(Ordering::Relaxed);
        self.set_state(SessionState::LoggedOut { error, kept, notice: None });
    }

    async fn client(&self) -> Result<Client> {
        Ok(self.active.lock().await.as_ref().context("non connecté")?.client.clone())
    }

    // ------------------------------------------------------------------ compte

    /// Réglages du compte, avec ce que le serveur permet d'y changer. Au passage,
    /// le nom et l'avatar du menu suivent un changement fait ailleurs.
    pub async fn account(&self) -> Result<Account> {
        let client = self.client().await?;
        let user_id = client.user_id().context("non connecté")?.to_owned();
        let name = client.account().get_display_name().await.ok().flatten();
        if let Ok(avatar) = client.account().get_avatar_url().await {
            self.show_me(name, avatar.map(|url| url.to_string()));
        }
        // Sans réponse du serveur, rien n'est proposé qu'il pourrait refuser.
        let capabilities = client.homeserver_capabilities();
        let can_set_name = capabilities.can_change_displayname().await.unwrap_or(false);
        let can_set_avatar = capabilities.can_change_avatar().await.unwrap_or(false);
        // Ni liste rouge ni page de compte hors Tchap (#1179).
        if self.on_other_server() {
            return Ok(Account {
                permalink: permalink_for(&user_id),
                can_set_name,
                can_set_avatar,
                red_list: None,
                account_url: None,
                account_actions: Vec::new(),
            });
        }
        let red_list = match client.account().fetch_account_data(HIDE_PROFILE_EVENT.into()).await {
            Ok(raw) => Some(raw.is_some_and(|raw| hides_profile(raw.json().get()))),
            Err(e) => {
                tracing::warn!("liste rouge illisible : {e}");
                None
            }
        };
        let (account_url, account_actions) = match client.oauth().cached_server_metadata().await {
            Ok(metadata) => (
                metadata.account_management_uri.map(|url| url.to_string()),
                metadata.account_management_actions_supported.iter().map(|a| a.as_str().to_owned()).collect(),
            ),
            Err(e) => {
                tracing::warn!("page de compte introuvable : {e}");
                (None, Vec::new())
            }
        };
        Ok(Account {
            permalink: permalink_for(&user_id),
            can_set_name,
            can_set_avatar,
            red_list,
            account_url,
            account_actions,
        })
    }

    /// Nouvelle photo de profil, déjà recadrée et réduite par l'interface.
    pub async fn set_avatar(&self, data: Vec<u8>, mime: String) -> Result<String> {
        if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
            return Err(anyhow!("Format d'image non pris en charge."));
        }
        let client = self.client().await?;
        if let Ok(max) = client.load_or_fetch_max_upload_size().await
            && data.len() as u64 > u64::from(max)
        {
            return Err(anyhow!("Image trop lourde\u{a0}: {} Mo au plus.", u64::from(max) / 1_048_576));
        }
        let mut request = create_content::v3::Request::new(data);
        request.content_type = Some(mime);
        let uploaded = client.send(request).await.context("Tchap a refusé l'image")?;
        client
            .account()
            .set_avatar_url(Some(&uploaded.content_uri))
            .await
            .context("Tchap a refusé la nouvelle photo")?;
        let avatar = uploaded.content_uri.to_string();
        self.show_me(None, Some(avatar.clone()));
        Ok(avatar)
    }

    pub async fn remove_avatar(&self) -> Result<()> {
        let client = self.client().await?;
        client.account().set_avatar_url(None).await.context("Tchap a refusé le retrait de la photo")?;
        self.show_me(None, None);
        Ok(())
    }

    /// Liste rouge de Tchap : le compte n'apparaît plus dans l'annuaire.
    pub async fn set_red_list(&self, hidden: bool) -> Result<()> {
        let client = self.client().await?;
        let content = Raw::new(&serde_json::json!({ "hide_profile": hidden }))?.cast_unchecked();
        client
            .account()
            .set_account_data_raw(HIDE_PROFILE_EVENT.into(), content)
            .await
            .context("Tchap a refusé le changement")?;
        Ok(())
    }

    /// Nom et avatar du compte, demandés au serveur une fois l'app ouverte (#1548). Sans
    /// réponse, ils sont redemandés quand la synchronisation repart, ou après un délai.
    async fn profile_task(self: Arc<Self>, client: Client, sync: Arc<Synchro>) {
        let account = client.account();
        let mut states = sync.state();
        let mut delay = PROFILE_RETRY;
        loop {
            let before = self.me.lock().unwrap().clone();
            let (name, avatar) = tokio::join!(account.get_display_name(), account.get_avatar_url());
            if let (Some(name), Some(avatar)) = (profile_answer(name), profile_answer(avatar)) {
                let Some(me) = self.me.lock().unwrap().clone() else { return };
                // Changés ici pendant la demande : la réponse date peut-être d'avant.
                if before.as_ref() != Some(&me) {
                    continue;
                }
                let name = person_name(name.as_deref(), &me.user_id);
                return self.show_me(Some(name), avatar.map(|url| url.to_string()));
            }
            let retry = tokio::time::sleep(delay);
            pin_mut!(retry);
            loop {
                tokio::select! {
                    () = &mut retry => {
                        delay = (delay * 2).min(PROFILE_LAST_RETRY);
                        break;
                    }
                    Some(state) = states.next() => if matches!(state, SyncState::Running) { break },
                }
            }
        }
    }

    /// Nom (s'il est donné) et avatar du menu du compte, s'ils ont changé.
    fn show_me(&self, display_name: Option<String>, avatar: Option<String>) {
        // Verrou tenu jusqu'au bout, comme dans `apply_verification`.
        let mut session = self.me.lock().unwrap();
        let Some(me) = session.as_mut() else { return };
        let display_name = display_name.unwrap_or_else(|| me.display_name.clone());
        if me.display_name == display_name && me.avatar == avatar {
            return;
        }
        me.display_name = display_name;
        me.avatar = avatar;
        let me = me.clone();
        let verified = match &*self.state.lock().unwrap() {
            SessionState::Ready { verified, .. } => *verified,
            _ => return,
        };
        self.set_state(SessionState::Ready {
            user_id: me.user_id,
            display_name: me.display_name,
            avatar: me.avatar,
            keys_missing: self.keys_missing.load(Ordering::Relaxed),
            other_server: self.on_other_server(),
            verified,
        });
    }

    // ----------------------------------------------------------------- salons

    async fn rooms_task(
        self: Arc<Self>,
        client: Client,
        sync: Arc<Synchro>,
        spaces: Arc<SpaceService>,
        notification_settings: NotificationSettings,
    ) {
        let service = sync.room_list_service();
        let all = match service.all_rooms().await {
            Ok(list) => list,
            Err(e) => {
                tracing::error!("liste des salons indisponible : {e:#}");
                crate::rapports::record(crate::rapports::Kind::RoomList);
                return;
            }
        };
        let (stream, controller) = all.entries_with_dynamic_adapters(ROOM_LIMIT);
        controller.set_filter(Box::new(new_filter_non_left()));
        pin_mut!(stream);
        let mut rooms: Vector<RoomListItem> = Vector::new();
        let refresh = self.rooms_refresh.clone();
        // Les demandes de recalcul n'attendent que la première liste.
        let mut listed = false;
        // Durée des recalculs, dans le journal (#703).
        let mut first_build = true;
        let mut rebuilds = startup::Rebuilds::default();
        // Les lignes du dernier calcul : seules celles des salons qui changent sont refaites (#702).
        let mut rows = room_rows::RowCache::default();
        loop {
            tokio::select! {
                more = stream.next() => match more {
                    Some(diffs) => {
                        for diff in diffs {
                            diff.apply(&mut rooms);
                        }
                        if !listed && !self.on_other_server() {
                            self.spawn_in_session(self.clone().fetch_access_rules(client.clone()));
                        }
                        listed = true;
                    }
                    None => break,
                },
                _ = refresh.notified(), if listed => {}
            }
            // Regroupe les mises à jour rapprochées avant de recalculer.
            let pause = tokio::time::sleep(Duration::from_millis(250));
            pin_mut!(pause);
            loop {
                tokio::select! {
                    _ = &mut pause => break,
                    more = stream.next() => match more {
                        Some(diffs) => for diff in diffs { diff.apply(&mut rooms); },
                        None => break,
                    },
                    _ = refresh.notified() => {}
                }
            }
            let built = Instant::now();
            let dirty = refresh.take();
            let update =
                self.build_rooms_update(&client, &spaces, &notification_settings, &rooms, &mut rows, &dirty).await;
            let took = built.elapsed();
            // Un salon arrivé dans la liste : sa règle d'accès, s'il n'en a pas (#734). La
            // première liste comprise : la lecture des règles gardées, lancée au premier
            // changement, a pu passer avant qu'il soit rejoint. Rien tant qu'elle n'est pas finie.
            self.spawn_in_session(self.clone().fetch_new_access_rules(client.clone()));
            if first_build {
                first_build = false;
                startup::step(
                    "liste des salons",
                    &format!("{} salons, calculée en {} ms", rooms.len(), took.as_millis()),
                );
            } else if let Some(report) = rebuilds.add(took, rooms.len(), Instant::now()) {
                tracing::info!("{report}");
            }
            // La pastille peut attendre le fil principal : la liste ne l'attend pas (#253).
            self.badge.send_replace(notifications::unread(&update));
            // Android : les notifications des salons lus quittent l'écran (#491).
            if let Some(alerts) = &self.alerts {
                alerts.rooms_listed(&update, built);
            }
            *self.rooms.lock().unwrap() = update.clone();
            let _ = self.app.emit("rooms", update);
            // Les canaux de la synthèse suivent la liste (#1033).
            if self.digest_room_facts(&client, &rows).is_some() {
                self.spawn_in_session(self.clone().digest_rooms_listed(client.clone()));
            }
        }
        drop(controller);
    }

    /// Essais (#703) : la liste des salons calculée une fois, et sa durée,
    /// d'après les salons de la base locale.
    #[cfg(test)]
    async fn time_rooms_build(
        &self,
        rows: &mut room_rows::RowCache,
        dirty: &room_rows::Dirty,
    ) -> (RoomsUpdate, Duration) {
        let (client, spaces, settings) = {
            let active = self.active.lock().await;
            let active = active.as_ref().expect("session ouverte");
            (active.client.clone(), active.spaces.clone(), active.notification_settings.clone())
        };
        let rooms: Vector<RoomListItem> = client.rooms().into_iter().map(RoomListItem::from).collect();
        let start = Instant::now();
        let update = self.build_rooms_update(&client, &spaces, &settings, &rooms, rows, dirty).await;
        (update, start.elapsed())
    }

    /// Essais (#703) : fermeture de l'app, sans déconnexion. La session et sa
    /// base restent pour le moteur suivant.
    #[cfg(test)]
    pub(super) async fn close_for_relaunch(&self) {
        self.note_fermeture("verrou active");
        #[cfg(test)]
        if self.bloquer_fermeture.load(Ordering::Relaxed) {
            // Éprouve le guetteur (#1604) : la fermeture ne finit jamais.
            self.note_fermeture("blocage d'essai");
            std::future::pending::<()>().await;
        }
        if let Some(mut active) = self.active.lock().await.take() {
            self.note_fermeture("arrêt des tâches");
            for task in &active.tasks {
                task.abort();
            }
            active.stop_timelines();
            // Une tâche en plein travail ne s'arrête qu'à sa prochaine attente. Sans sa fin,
            // l'app fermée envoie encore un état, que l'essai prend pour celui de l'app
            // rouverte (#1861).
            self.note_fermeture("fin des tâches");
            for task in std::mem::take(&mut active.tasks) {
                let _ = task.await;
            }
            self.note_fermeture("fin des tâches de session");
            self.end_session_tasks().await;
            #[cfg(all(desktop, not(sans_tauri)))]
            self.note_fermeture("digest.halt");
            #[cfg(all(desktop, not(sans_tauri)))]
            active.digest.halt(digest::HALT_PATIENCE).await;
            self.note_fermeture("sync.stop");
            sending::stop_sync(active.sync.clone()).await;
        }
        self.note_fermeture("fini");
    }

    /// Essais (#703) : nombre de tâches de fond de la session.
    #[cfg(test)]
    pub(super) async fn session_tasks(&self) -> usize {
        self.active.lock().await.as_ref().map_or(0, |active| active.tasks.len())
    }

    /// Mesures de la session (#703) : la première réponse du serveur, puis la
    /// mémoire, le nombre de salons et la taille des bases toutes les 30 min.
    async fn startup_task(self: Arc<Self>, sync: Arc<Synchro>, store_dir: PathBuf) {
        if first_sync(&sync).await {
            startup::step("première synchronisation", "");
        }
        loop {
            tokio::time::sleep(startup::REPORT_EVERY).await;
            let rooms = self.rooms.lock().unwrap().channels.len();
            let stores = startup::stores_label(&store_dir);
            tracing::info!("session : {}, {rooms} salons dans la liste, {stores}", memory::app_label());
        }
    }

    /// Pastille de l'app, hors de la liste des salons (#253). Sur le bureau,
    /// elle passe par le fil principal, qui peut tarder : la liste dépose son
    /// compte sans attendre, et cette tâche applique le dernier, hors des fils
    /// du moteur. Si elle reste bloquée, seule la pastille prend du retard.
    async fn badge_task(self: Arc<Self>, mut counts: watch::Receiver<notifications::Unread>) {
        while counts.changed().await.is_ok() {
            let unread = *counts.borrow_and_update();
            let this = self.clone();
            if let Err(error) = tauri::async_runtime::spawn_blocking(move || this.app.set_badge(unread)).await {
                // Une panique dans `set_badge`, hors de l'app livrée, où elle
                // ferme l'app (`panic = "abort"`) : la pastille ne bouge plus
                // jusqu'à la session suivante (#372).
                tracing::warn!("pastille figée jusqu'à la session suivante : {error}");
                return;
            }
        }
    }

    /// Fils de discussion : le SDK compte les non-lus de chacun (accusés de
    /// lecture propres aux fils), mais ne sait pas lister les fils d'un salon.
    /// On relève leurs racines dans les événements, et la liste des salons est
    /// recalculée quand l'un d'eux change.
    async fn threads_task(self: Arc<Self>, client: Client) {
        let Some(event_cache) = client.event_cache() else { return };
        let mut updates = event_cache.subscribe_to_room_generic_updates();
        // Un flux par fil : lu ailleurs (Element), un fil change d'état sans
        // nouvel événement, donc sans mise à jour du salon.
        let mut watched = SelectAll::new();
        for room in client.joined_rooms() {
            for root in self.note_threads(&client, room.room_id()).await.1 {
                watched.extend(Self::watch_thread(&client, room.room_id(), &root).await);
            }
        }
        self.rooms_refresh.notify_one();
        loop {
            tokio::select! {
                update = updates.recv() => match update {
                    Ok(update) => {
                        let (has_threads, new_roots) = self.note_threads(&client, &update.room_id).await;
                        for root in new_roots {
                            watched.extend(Self::watch_thread(&client, &update.room_id, &root).await);
                        }
                        // Un salon que le serveur compte : ses événements, une fois
                        // rangés ici, disent si ce compte rend le canal non lu (#500).
                        let counted = client
                            .get_room(&update.room_id)
                            .is_some_and(|room| room.unread_notification_counts().notification_count > 0);
                        // Ce salon seul est à recalculer (#702) : tout de suite s'il
                        // a des fils ou un compte du serveur, sinon au prochain passage.
                        if has_threads || counted {
                            self.rooms_refresh.room(update.room_id.as_str());
                        } else {
                            self.rooms_refresh.mark(update.room_id.as_str());
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => self.rooms_refresh.notify_one(),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                },
                Some(()) = watched.next() => self.rooms_refresh.notify_one(),
            }
        }
    }

    /// Relève les fils du salon parmi ses événements en mémoire. Rend `true`
    /// si le salon a des fils (leurs non-lus ont pu changer), et les racines
    /// vues pour la première fois.
    async fn note_threads(&self, client: &Client, room_id: &RoomId) -> (bool, Vec<OwnedEventId>) {
        let Some(event_cache) = client.event_cache() else { return (false, Vec::new()) };
        let roots: Vec<OwnedEventId> = match event_cache.room(room_id).await {
            Ok((cache, _drop_handles)) => match cache.events().await {
                Ok(events) => events.iter().filter_map(|event| extract_thread_root(event.raw())).collect(),
                Err(_) => Vec::new(),
            },
            Err(_) => Vec::new(),
        };
        let mut known = self.known_threads.lock().unwrap();
        if roots.is_empty() {
            return (known.contains_key(room_id.as_str()), Vec::new());
        }
        let room = known.entry(room_id.to_string()).or_default();
        let new_roots = roots.into_iter().filter(|root| room.insert(root.clone())).collect();
        (true, new_roots)
    }

    /// Changements d'un fil : nouvelles réponses ou nouvel accusé de lecture.
    async fn watch_thread(client: &Client, room_id: &RoomId, root: &EventId) -> Option<BoxStream<'static, ()>> {
        let (thread, _drop_handles) = client.event_cache()?.thread(room_id, root).await.ok()?;
        let subscriber = thread.subscribe_to_thread_info().await.ok()?;
        Some(
            futures_util::stream::unfold(subscriber, |mut subscriber| async move {
                subscriber.next().await.map(|_| ((), subscriber))
            })
            .boxed(),
        )
    }

    /// Fils du salon qui ont des réponses non lues, chacun avec les mentions
    /// qu'elles contiennent et l'heure de la dernière ; et le total de ces mentions.
    async fn thread_unreads(&self, client: &Client, room_id: &RoomId) -> (Vec<(OwnedEventId, u64, Option<u64>)>, u64) {
        let roots: Vec<OwnedEventId> = self
            .known_threads
            .lock()
            .unwrap()
            .get(room_id.as_str())
            .map(|roots| roots.iter().cloned().collect())
            .unwrap_or_default();
        let Some(event_cache) = client.event_cache() else { return (Vec::new(), 0) };
        let mut unread = Vec::new();
        let mut mentions = 0;
        for root in roots {
            let Ok((thread, _drop_handles)) = event_cache.thread(room_id, &root).await else { continue };
            // Le SDK compte aussi la racine et ce qui vise une réponse
            // supprimée, qu'aucun accusé du fil n'atteint : on recompte (#505).
            let thread_mentions = if thread.num_unread_mentions().await.unwrap_or(0) > 0 {
                receipts::unread_thread_mentions(&thread, &root).await
            } else {
                0
            };
            // Une réponse déjà lue, modifiée pour mentionner l'utilisateur : le
            // fil redevient non lu, sinon rien ne mènerait à cette mention.
            if thread.num_unread_messages().await.unwrap_or(0) > 0 || thread_mentions > 0 {
                let latest = receipts::latest_unread_reply(&thread, &root).await;
                unread.push((root, thread_mentions, latest));
            }
            mentions += thread_mentions;
        }
        (unread, mentions)
    }

    /// Dans un canal en sourdine, une réponse non lue du fil mentionne
    /// l'utilisateur (#378).
    async fn muted_thread_mentions(&self, client: &Client, room: &Room, root: &EventId) -> bool {
        let Some(event_cache) = client.event_cache() else { return false };
        let Ok((thread, _drop_handles)) = event_cache.thread(room.room_id(), root).await else { return false };
        receipts::unread_reply_mentions(&thread, root, room.own_user_id()).await
    }

    async fn build_rooms_update(
        &self,
        client: &Client,
        spaces: &SpaceService,
        notification_settings: &NotificationSettings,
        rooms: &Vector<RoomListItem>,
        rows: &mut room_rows::RowCache,
        dirty: &room_rows::Dirty,
    ) -> RoomsUpdate {
        let filters = spaces.space_filters().await;
        let mut teams = Vec::new();
        let mut membership: HashMap<String, Vec<String>> = HashMap::new();
        // Les filtres de niveau 0 (équipes) ne listent que leurs enfants directs ;
        // ceux de niveau 1 (sous-espaces, placés juste après leur équipe) listent
        // tous leurs descendants : on les rattache à l'équipe qui les contient.
        let mut team_of_subspaces: Option<String> = None;
        for filter in &filters {
            let team_id = if filter.level == 0 {
                let space_id = filter.space_room.room_id.to_string();
                teams.push(Team {
                    id: space_id.clone(),
                    name: notifications::named(filter.space_room.display_name.clone(), notifications::UNNAMED_TEAM),
                    avatar: filter.space_room.avatar_url.as_ref().map(|url| url.to_string()),
                    member_count: filter.space_room.num_joined_members,
                    can_add_channels: can_add_channels(client, &filter.space_room.room_id).await,
                });
                team_of_subspaces = Some(space_id.clone());
                space_id
            } else if let Some(team_id) = &team_of_subspaces {
                team_id.clone()
            } else {
                continue;
            };
            for room_id in &filter.descendants {
                let teams_of_room = membership.entry(room_id.to_string()).or_default();
                if !teams_of_room.contains(&team_id) {
                    teams_of_room.push(team_id.clone());
                }
            }
        }
        let access = self.access_rules.lock().unwrap().clone();
        let layout = match client.account().account_data_raw(sections::SETTINGS_EVENT.into()).await {
            Ok(Some(raw)) => Layout::read(&serde_json::from_str(raw.json().get()).unwrap_or_default()),
            _ => Layout::read(&sections::Settings::new()),
        };
        let mut channels = Vec::new();
        let mut team_invites = Vec::new();
        // Les règles du compte, pour les canaux où @room est ignoré (#500).
        let ruleset = notification_settings.ruleset().await;
        let mut present = HashSet::new();
        for (order, item) in rooms.iter().enumerate() {
            let room: &Room = item;
            if room.is_space() {
                // Une équipe rejointe vient des filtres d'espaces, plus haut. Une
                // invitation, elle, n'est que dans cette liste (#1080).
                if room.state() == RoomState::Invited {
                    team_invites.push(team_invite(room).await);
                }
                continue;
            }
            let id = room.room_id().to_string();
            present.insert(id.clone());
            // Salon inchangé (#702) : sa ligne d'avant, avec ce qui dépend de
            // toute la liste refait sans lecture de la base.
            let fingerprint = room_rows::fingerprint(room);
            if let Some(row) = rows.reusable(&id, fingerprint, dirty) {
                let mut channel = row.channel.clone();
                channel.order = order as u32;
                channel.team_ids = membership.get(&id).cloned().unwrap_or_default();
                channel.external = row.local_rule.or_else(|| access.get(&id).copied()).and_then(AccessRule::external);
                channel.ignore_room_mention = room_mentions::is_ignored(&ruleset, room.room_id());
                // L'avatar d'une personne connu depuis, sans changement du salon.
                if channel.avatar.is_none()
                    && let Some(peer) = &channel.peer
                {
                    channel.avatar = self.avatars.lock().unwrap().get(peer).cloned();
                }
                channels.push(channel);
                continue;
            }
            let targets = room.direct_targets();
            let kind = if !targets.is_empty() {
                if targets.len() > 1 { "group" } else { "dm" }
            } else {
                match room.join_rule() {
                    Some(JoinRule::Restricted(_)) | Some(JoinRule::KnockRestricted(_)) => "team",
                    Some(JoinRule::Public) => "forum",
                    _ => "invite",
                }
            };
            let counts = room.unread_notification_counts();
            let name =
                room.cached_display_name().map(|n| n.to_string()).or_else(|| room.name()).unwrap_or_else(|| id.clone());
            // Sans caractère visible : le nom de l'autre personne pour un message
            // direct à deux (#436), un libellé neutre sinon (#381). La rangée,
            // l'en-tête et le titre de la fenêtre disent quelque chose.
            let direct: Vec<String> = targets.iter().map(|target| target.as_str().to_owned()).collect();
            let name = notifications::room_label(name, false, &direct);
            let peer = if targets.len() == 1 { targets.iter().next().map(|t| t.as_str().to_owned()) } else { None };
            // Message direct sans avatar propre : celui de l'autre personne.
            let mut avatar = room.avatar_url().map(|url| url.to_string());
            if avatar.is_none()
                && let Some(peer) = &peer
            {
                avatar = room
                    .heroes()
                    .await
                    .into_iter()
                    .find(|hero| hero.user_id.as_str() == peer)
                    .and_then(|hero| hero.avatar_url)
                    .map(|url| url.to_string())
                    .or_else(|| self.avatars.lock().unwrap().get(peer).cloned());
            }
            // Étiquettes lues seulement s'il existe des sections.
            let section = if layout.sections.is_empty() {
                None
            } else {
                match room.tags().await {
                    Ok(Some(tags)) => layout.section_of(|id| tags.contains_key(&TagName::from(id))),
                    _ => None,
                }
            };
            // Réponses dans les fils : comptées à part, comme dans Element.
            let (threads, thread_mentions) = self.thread_unreads(client, room.room_id()).await;
            let notify =
                notification_settings.get_user_defined_room_notification_mode(room.room_id()).await.map(notify_mode);
            let ignore_room_mention = room_mentions::is_ignored(&ruleset, room.room_id());
            // Canal coupé : ni gras ni pastille, comme dans Element, sauf s'il
            // a été marqué non lu à la main. Les compteurs du serveur peuvent
            // dater d'avant le réglage.
            let muted = notify == Some(NotifyMode::Mute);
            // Ses fils non lus ne comptent plus dans « Fils de discussion »,
            // sauf ceux où l'utilisateur est mentionné (#378). La sourdine
            // cache ces mentions au SDK : elles se lisent dans les réponses.
            let mut unread_threads = Vec::new();
            let mut unread_thread_ts = BTreeMap::new();
            for (root, mentions, latest) in threads {
                if !muted || mentions > 0 || self.muted_thread_mentions(client, room, &root).await {
                    if let Some(latest) = latest {
                        unread_thread_ts.insert(root.to_string(), latest);
                    }
                    unread_threads.push(root.to_string());
                }
            }
            // Ses mentions : celles que l'on lit dans les messages non lus de la
            // conversation principale, plus une par fil gardé (#378). Sinon,
            // celles du SDK, sans ce qui se rattache à un fil (#505).
            let main_mentions = if muted {
                receipts::unread_main_mentions(client, room, &self.fetched_targets, true).await
                    + unread_threads.len() as u64
            } else if room.num_unread_mentions() > 0 {
                receipts::unread_main_mentions(client, room, &self.fetched_targets, false).await
            } else {
                0
            };
            // Le compteur du serveur voit ce que le SDK n'a pas : les messages
            // pas encore reçus, les réponses des fils (#366). Il compte aussi
            // les événements du canal qu'une règle fait notifier, un nouveau
            // nom en « Tous les messages » par exemple : ceux-là ne rendent
            // jamais un canal non lu (#500).
            let unread_messages = room.num_unread_messages();
            let server_unread = !muted
                && unread_messages == 0
                && unread_threads.is_empty()
                && counts.notification_count > 0
                && counts.notification_count > receipts::unread_state_notifications(client, room).await;
            let local_rule = local_access_rule(room).await;
            let mut channel = Channel {
                section,
                hidden: false,
                avatar,
                peer,
                team_ids: membership.get(&id).cloned().unwrap_or_default(),
                external: local_rule.or_else(|| access.get(&id).copied()).and_then(AccessRule::external),
                name,
                kind,
                encrypted: room.encryption_state().is_encrypted(),
                topic: room.topic().unwrap_or_default(),
                member_count: room.joined_members_count(),
                // Les réponses des fils ne rendent pas le canal non lu : l'ouvrir
                // le marque comme lu, comme dans Mattermost (#502). Les fils non
                // lus restent dans « Fils de discussion », et une mention dans un
                // fil garde sa pastille rouge.
                unread: room.is_marked_unread() || !muted && unread_messages > 0 || server_unread,
                // Le compteur du SDK seul : celui du serveur compte aussi les
                // réponses des fils, qui ont leur propre vue (#366). Rien pour
                // un canal en sourdine (#24).
                unread_count: if muted { 0 } else { unread_messages },
                mentions: if muted {
                    main_mentions
                } else {
                    (main_mentions + thread_mentions).max(counts.highlight_count)
                },
                unread_threads,
                unread_thread_ts,
                favourite: room.is_favourite(),
                low_priority: room.is_low_priority(),
                notify,
                ignore_room_mention,
                call_participants: room_rows::call_participants(room),
                invited: room.state() == RoomState::Invited,
                order: order as u32,
                aliases: room
                    .canonical_alias()
                    .into_iter()
                    .chain(room.alt_aliases())
                    .map(|alias| alias.to_string())
                    .collect(),
                id: id.clone(),
                replaced_by: None,
            };
            // Masquée de la liste (#1825), sauf si quelque chose y attend l'agent.
            if matches!(channel.kind, "dm" | "group") && !channel.invited {
                let waiting = channel.unread || channel.mentions > 0;
                channel.hidden = hidden::is_hidden(room, waiting).await;
            }
            rows.keep(id, fingerprint, local_rule, channel.clone());
            channels.push(channel);
        }
        rows.retain(&present);
        let replaced = replaced::set_aside(client, &mut channels);
        RoomsUpdate { teams, team_invites, channels, replaced, sections: layout.sections, section_order: layout.order }
    }

    // --------------------------------------------------------------- sections

    /// Réglages d'Element lus sur le serveur avant de les modifier : la copie
    /// locale peut avoir un temps de retard sur Tchap web.
    async fn web_settings(client: &Client) -> Result<sections::Settings> {
        let raw = client
            .account()
            .fetch_account_data(sections::SETTINGS_EVENT.into())
            .await
            .context("réglages du compte illisibles")?;
        match raw {
            Some(raw) => serde_json::from_str(raw.json().get()).context("réglages du compte illisibles"),
            None => Ok(sections::Settings::new()),
        }
    }

    /// Enregistre les réglages, puis attend que la synchronisation les rapporte.
    async fn save_web_settings(&self, client: &Client, settings: sections::Settings) -> Result<()> {
        let expected = Layout::read(&settings);
        let content = Raw::new(&settings)?.cast_unchecked();
        client
            .account()
            .set_account_data_raw(sections::SETTINGS_EVENT.into(), content)
            .await
            .context("Tchap a refusé le changement")?;
        for _ in 0..SETTLE_STEPS {
            let stored = client.account().account_data_raw(sections::SETTINGS_EVENT.into()).await.ok().flatten();
            let synced = stored
                .and_then(|raw| serde_json::from_str::<sections::Settings>(raw.json().get()).ok())
                .is_some_and(|stored| Layout::read(&stored) == expected);
            if synced {
                break;
            }
            tokio::time::sleep(SETTLE_PAUSE).await;
        }
        self.rooms_refresh.notify_one();
        Ok(())
    }

    /// Nouvelle section, créée dans une équipe (`None` : hors espace), avec les
    /// canaux à y ranger. Rend son identifiant.
    pub async fn create_section(&self, name: String, team_id: Option<String>, room_ids: Vec<String>) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(anyhow!("Donnez un nom à la section."));
        }
        let client = self.client().await?;
        let _turn = self.section_writes.lock().await;
        let tag = sections::new_tag()?;
        let settings = Self::web_settings(&client).await?;
        self.save_web_settings(&client, sections::add(&settings, &tag, name, team_id.as_deref())).await?;
        for room_id in room_ids {
            if let Some(room) = RoomId::parse(&room_id).ok().and_then(|id| client.get_room(&id)) {
                self.place_room(&room, &tag).await?;
            }
        }
        Ok(tag)
    }

    pub async fn rename_section(&self, id: String, name: String) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(anyhow!("Donnez un nom à la section."));
        }
        let client = self.client().await?;
        let _turn = self.section_writes.lock().await;
        let settings = Self::web_settings(&client).await?;
        self.save_web_settings(&client, sections::rename(&settings, &id, name)?).await
    }

    /// Supprime une section ; ses canaux retournent dans Canaux.
    pub async fn delete_section(&self, id: String) -> Result<()> {
        let client = self.client().await?;
        let _turn = self.section_writes.lock().await;
        let settings = Self::web_settings(&client).await?;
        self.save_web_settings(&client, sections::remove(&settings, &id)).await
    }

    /// Ordre des sections : identifiants des sections, `channels` et `dms`.
    pub async fn set_section_order(&self, order: Vec<String>) -> Result<()> {
        let client = self.client().await?;
        let _turn = self.section_writes.lock().await;
        let settings = Self::web_settings(&client).await?;
        self.save_web_settings(&client, sections::reorder(&settings, &order)).await
    }

    /// Range un canal : `fav` (Favoris), `low` (Basse priorité), l'identifiant
    /// d'une section, ou `none` (retour dans Canaux ou Messages directs).
    pub async fn set_channel_section(&self, room_id: String, target: String) -> Result<()> {
        let client = self.client().await?;
        let room = RoomId::parse(&room_id).ok().and_then(|id| client.get_room(&id)).context("canal inconnu")?;
        self.place_room(&room, &target).await
    }

    /// Notifications d'un canal : tous les messages, mentions et mots-clés, ou
    /// aucune (`None` : le réglage par défaut du compte). Le choix va dans les
    /// règles de notification du compte, comme avec Tchap web et Element : il
    /// vaut aussi sur le téléphone. Faux : le niveau est enregistré, mais @room,
    /// qui était ignoré, ne l'est peut-être plus (#1194).
    pub async fn set_notify_mode(&self, room_id: String, mode: Option<NotifyMode>) -> Result<bool> {
        let settings = self.active.lock().await.as_ref().context("non connecté")?.notification_settings.clone();
        let room_id = RoomId::parse(&room_id).context("canal inconnu")?;
        let own = self.client().await?.user_id().context("non connecté")?.to_owned();
        let _one_at_a_time = self.rule_changes.lock().await;
        // Le SDK efface toutes les règles sur mesure du salon, celles d'un
        // @room ignoré comprises (#500) : elles sont reposées ensuite, sauf en
        // sourdine, où plus rien ne notifie.
        let ignored = mode != Some(NotifyMode::Mute) && room_mentions::is_ignored(&settings.ruleset().await, &room_id);
        match mode {
            Some(mode) => settings.set_room_notification_mode(&room_id, room_notification_mode(mode)).await,
            None => settings.delete_user_defined_room_rules(&room_id).await,
        }
        .context("Tchap a refusé le réglage")?;
        let mut kept = true;
        if ignored && !room_mentions::is_ignored(&settings.ruleset().await, &room_id) {
            // Le niveau, lui, est enregistré : un échec ici n'est pas un refus du
            // réglage demandé. Après un second essai, l'interface le dit à l'agent.
            let mut rules = room_mentions::ignore(&settings, &own, &room_id).await;
            if rules.is_err() {
                rules = room_mentions::ignore(&settings, &own, &room_id).await;
            }
            if let Err(e) = rules {
                kept = false;
                tracing::warn!("@room n'est plus ignoré dans {room_id} après le changement de niveau : {e:#}");
            }
        }
        // Les règles gardées ici sont déjà à jour : la liste suit sans attendre
        // que la synchronisation les rapporte.
        self.rooms_refresh.notify_one();
        Ok(kept)
    }

    /// Ignorer @room dans ce canal, ou non (#500) : `room_mentions`.
    pub async fn set_room_mention_ignored(&self, room_id: String, ignored: bool) -> Result<()> {
        let settings = self.active.lock().await.as_ref().context("non connecté")?.notification_settings.clone();
        let room_id = RoomId::parse(&room_id).context("canal inconnu")?;
        let _one_at_a_time = self.rule_changes.lock().await;
        let result = if !ignored {
            room_mentions::notice(&settings, &room_id).await
        } else if settings.get_user_defined_room_notification_mode(&room_id).await == Some(RoomNotificationMode::Mute) {
            // Leurs règles passeraient avant celle de la sourdine.
            Err(anyhow!("ce canal est en sourdine"))
        } else {
            let own = self.client().await?.user_id().context("non connecté")?.to_owned();
            room_mentions::ignore(&settings, &own, &room_id).await
        };
        // Même après un refus : une des deux règles a pu passer.
        self.rooms_refresh.notify_one();
        result.context("Tchap a refusé le réglage")
    }

    /// Comme avec Element, un salon n'est qu'à une place : Favoris, Basse
    /// priorité ou une section. Le ranger quelque part le retire d'ailleurs.
    async fn place_room(&self, room: &Room, target: &str) -> Result<()> {
        let wanted = match target {
            "fav" => Some(TagName::Favorite),
            "low" => Some(TagName::LowPriority),
            "none" => None,
            tag if sections::is_section_tag(tag) => Some(TagName::from(tag)),
            _ => return Err(anyhow!("place inconnue\u{a0}: {target}")),
        };
        let is_place = |name: &TagName| {
            matches!(name, TagName::Favorite | TagName::LowPriority) || sections::is_section_tag(name.as_ref())
        };
        let tags = room.tags().await?.unwrap_or_default();
        if let Some(name) = &wanted
            && !tags.contains_key(name)
        {
            room.set_tag(name.clone(), TagInfo::new()).await.context("Tchap a refusé le rangement")?;
        }
        for name in tags.keys().filter(|name| is_place(name) && Some(*name) != wanted.as_ref()) {
            room.remove_tag(name.clone()).await.context("Tchap a refusé le rangement")?;
        }
        for _ in 0..SETTLE_STEPS {
            let now = room.tags().await.ok().flatten().unwrap_or_default();
            let placed: Vec<&TagName> = now.keys().filter(|name| is_place(name)).collect();
            if placed == wanted.iter().collect::<Vec<_>>() {
                break;
            }
            tokio::time::sleep(SETTLE_PAUSE).await;
        }
        self.rooms_refresh.notify_one();
        Ok(())
    }

    pub async fn browse(&self, space_id: String) -> Result<Vec<BrowseItem>> {
        let spaces = self.active.lock().await.as_ref().context("non connecté")?.spaces.clone();
        let list = spaces.space_room_list(RoomId::parse(&space_id)?).await;
        for _ in 0..20 {
            if matches!(list.pagination_state(), SpaceRoomListPaginationState::Idle { end_reached: true }) {
                break;
            }
            list.paginate().await.context("lecture de l'espace")?;
        }
        Ok(list
            .rooms()
            .await
            .into_iter()
            .filter(|r| r.room_id.as_str() != space_id)
            .map(|r| BrowseItem {
                kind: if matches!(r.room_type, Some(RoomType::Space)) {
                    "space"
                } else {
                    match r.join_rule {
                        Some(JoinRuleSummary::Restricted(_))
                        | Some(JoinRuleSummary::KnockRestricted(_))
                        | Some(JoinRuleSummary::Public) => "team",
                        _ => "invite",
                    }
                },
                id: r.room_id.to_string(),
                name: notifications::named(r.display_name.clone(), notifications::UNNAMED_CHANNEL),
                avatar: r.avatar_url.as_ref().map(|url| url.to_string()),
                topic: r.topic.clone().unwrap_or_default(),
                member_count: r.num_joined_members,
                joined: r.state == Some(RoomState::Joined),
                via: r.via.iter().map(|s| s.to_string()).collect(),
            })
            .collect())
    }

    pub async fn join(&self, room_id: String, via: Vec<String>) -> Result<()> {
        let client = self.client().await?;
        // Un identifiant (`!…`) ou une adresse (`#…`, /join #742).
        let target = <&RoomOrAliasId>::try_from(room_id.as_str()).context("adresse de canal invalide")?;
        let mut servers: Vec<OwnedServerName> = via.iter().filter_map(|s| ServerName::parse(s).ok()).collect();
        if servers.is_empty() {
            servers = replaced::servers_to(&client, &room_id).await;
        }
        // Une invitation à une équipe s'accepte par le même appel (#1080).
        let space = <&RoomId>::try_from(room_id.as_str()).ok().and_then(|id| client.get_room(id));
        let refused = if space.is_some_and(|room| room.is_space()) {
            "impossible de rejoindre cette équipe"
        } else {
            "impossible de rejoindre ce canal"
        };
        client.join_room_by_id_or_alias(target, &servers).await.context(refused)?;
        Ok(())
    }

    /// Crée un canal avec les réglages du client officiel Tchap (tchap-web-v4,
    /// `createTchapRoom.ts`) : chiffré, historique visible à partir de l'arrivée,
    /// règle d'accès Tchap (externes ou non), rangé dans l'équipe et ouvert à ses
    /// membres, ou sur invitation.
    pub async fn create_channel(&self, input: NewChannel) -> Result<String> {
        let client = self.client().await?;
        let name = input.name.trim();
        if name.is_empty() {
            return Err(anyhow!("Donnez un nom au canal."));
        }
        let me = client.user_id().context("non connecté")?.to_owned();
        let server = me.server_name().to_owned();
        let space = match &input.team_id {
            Some(id) => {
                let space = client.get_room(&RoomId::parse(id)?).context("équipe introuvable")?;
                if !can_add_channels(&client, space.room_id()).await {
                    return Err(anyhow!("Seuls les administrateurs de l'équipe peuvent y ajouter un canal."));
                }
                Some(space)
            }
            None => None,
        };
        let team_only = space.is_some() && input.access == "team";

        // Règle d'accès Tchap : « restricted » ferme le canal aux externes,
        // « unrestricted » le leur ouvre (le serveur interdit ensuite de revenir en arrière).
        let rule = if input.external { "unrestricted" } else { "restricted" };
        let mut initial_state = vec![
            InitialStateEvent::with_empty_state_key(RoomEncryptionEventContent::new(
                EventEncryptionAlgorithm::MegolmV1AesSha2,
            ))
            .to_raw_any(),
            InitialStateEvent::with_empty_state_key(RoomHistoryVisibilityEventContent::new(HistoryVisibility::Invited))
                .to_raw_any(),
        ];
        if !self.on_other_server() {
            initial_state.push(Raw::from_json(serde_json::value::to_raw_value(&serde_json::json!({
                "type": ACCESS_RULES_EVENT,
                "state_key": "",
                "content": { "rule": rule },
            }))?));
        }
        let mut room_version = None;
        if let Some(space) = &space {
            let mut parent = SpaceParentEventContent::new(vec![server.clone()]);
            parent.canonical = true;
            initial_state.push(InitialStateEvent::new(space.room_id().to_owned(), parent).to_raw_any());
            if team_only {
                let allow = vec![AllowRule::room_membership(space.room_id().to_owned())];
                initial_state.push(
                    InitialStateEvent::with_empty_state_key(RoomJoinRulesEventContent::restricted(allow)).to_raw_any(),
                );
                room_version = restricted_room_version(&client).await?;
            }
        }
        if !team_only {
            initial_state.push(
                InitialStateEvent::with_empty_state_key(RoomJoinRulesEventContent::new(JoinRule::Invite)).to_raw_any(),
            );
        }

        let mut request = create_room::v3::Request::new();
        request.name = Some(name.to_owned());
        request.topic = Some(input.topic.trim().to_owned()).filter(|t| !t.is_empty());
        request.preset = Some(RoomPreset::PrivateChat);
        request.creation_content =
            Some(Raw::from_json(serde_json::value::to_raw_value(&serde_json::json!({ "m.federate": true }))?));
        request.initial_state = initial_state;
        request.room_version = room_version;
        let room = client.create_room(request).await.context("le serveur a refusé la création du canal")?;
        let room_id = room.room_id().to_owned();

        if let Some(space) = space {
            space.send_state_event_for_key(&room_id, SpaceChildEventContent::new(vec![server])).await.with_context(
                || format!("le canal «\u{a0}{name}\u{a0}» a été créé, mais n'a pas pu être rangé dans l'équipe"),
            )?;
        }
        Ok(room_id.to_string())
    }

    // ------------------------------------------------- conversations directes

    /// Conversation directe déjà ouverte avec cette personne, s'il y en a une.
    pub async fn direct_room(&self, user_id: String) -> Result<Option<String>> {
        let client = self.client().await?;
        let user = UserId::parse(&user_id).context("identifiant Tchap invalide")?;
        Ok(find_direct(&client, &user).map(|room| room.room_id().to_string()))
    }

    /// Conversation à plusieurs déjà ouverte avec exactement ces personnes (#1777), s'il y en a une.
    pub async fn group_room(&self, user_ids: Vec<String>) -> Result<Option<String>> {
        let client = self.client().await?;
        Ok(find_group(&client, &user_ids.into_iter().collect()).map(|room| room.room_id().to_string()))
    }

    /// Range un canal dans les messages directs du compte, avec ces personnes (#1777). Tchap refuse
    /// une conversation directe à plus de deux : pour les autres, il reste un canal sur invitation.
    pub async fn mark_group(&self, room_id: String, user_ids: Vec<String>) -> Result<()> {
        let users = user_ids.iter().map(UserId::parse).collect::<Result<Vec<_>, _>>();
        let users = users.context("identifiant Tchap invalide")?;
        let account = self.client().await?.account();
        account.mark_as_dm(&RoomId::parse(&room_id)?, &users).await.context("rangement refusé")
    }

    /// Premier message à une personne, comme Element : dans la conversation
    /// directe qui existe déjà, sinon dans une nouvelle, créée pour ce message
    /// (chiffrée, historique visible à partir de l'invitation ; le serveur Tchap
    /// y pose lui-même la règle d'accès « direct »). Rend son identifiant.
    pub async fn start_direct(self: Arc<Self>, user_id: String, body: String) -> Result<String> {
        let body = body.trim().to_owned();
        if body.is_empty() {
            return Err(anyhow!("Écrivez un message."));
        }
        let client = self.client().await?;
        let user = UserId::parse(&user_id).context("identifiant Tchap invalide")?;
        if client.user_id() == Some(&*user) {
            return Err(anyhow!("C'est votre propre compte."));
        }
        let room = match find_direct(&client, &user) {
            Some(room) => room,
            None => {
                let mut request = create_room::v3::Request::new();
                request.invite = vec![user.clone()];
                request.is_direct = true;
                request.preset = Some(RoomPreset::TrustedPrivateChat);
                request.initial_state = vec![
                    InitialStateEvent::with_empty_state_key(RoomEncryptionEventContent::new(
                        EventEncryptionAlgorithm::MegolmV1AesSha2,
                    ))
                    .to_raw_any(),
                    InitialStateEvent::with_empty_state_key(RoomHistoryVisibilityEventContent::new(
                        HistoryVisibility::Invited,
                    ))
                    .to_raw_any(),
                ];
                // Le SDK note aussi la conversation comme directe (`m.direct`).
                client.create_room(request).await.context("Tchap a refusé de créer la conversation")?
            }
        };
        let room_id = room.room_id().to_string();
        self.send_message(room_id.clone(), None, body, None, Vec::new(), None).await?;
        Ok(room_id)
    }

    // ---------------------------------------------------------------- membres

    /// Membres d'un canal ou d'une équipe (présents et invités) et droits de
    /// l'utilisateur sur chacun.
    pub async fn members(&self, room_id: String) -> Result<Members> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        room.sync_members().await.context("lecture des membres")?;
        let me = client.user_id().context("non connecté")?.to_owned();
        let levels = room_levels(&room).await;
        let mut members: Vec<Member> = room
            .members(RoomMemberships::JOIN | RoomMemberships::INVITE)
            .await
            .context("lecture des membres")?
            .into_iter()
            .map(|m| {
                let target = m.user_id();
                // Pas d'action sur soi-même : se rétrograder serait sans retour.
                let other = target != &*me;
                let external = self.is_external(target);
                Member {
                    user_id: target.to_string(),
                    name: person_name(m.display_name(), target.as_str()),
                    avatar: m.avatar_url().map(|url| url.to_string()),
                    role: role_of(m.power_level()),
                    invited: *m.membership() == MembershipState::Invite,
                    external,
                    // Tchap refuse tout rôle à un externe.
                    can_change_role: other
                        && !external
                        && levels.as_ref().is_some_and(|l| l.user_can_change_user_power_level(&me, target)),
                    can_remove: other && levels.as_ref().is_some_and(|l| l.user_can_kick_user(&me, target)),
                }
            })
            .collect();
        members.sort_by_cached_key(|m| (m.invited, role_rank(m.role), m.name.to_lowercase()));
        let tchap = !self.on_other_server();
        let rules = if tchap { access_rules_content(&client, room.room_id()).await } else { None };
        let rule = rules.as_ref().and_then(|c| c.get("rule")).and_then(|r| r.as_str());
        let external_allowed = rule == Some("unrestricted");
        // Tchap refuse toute invitation de plus dans une conversation privée.
        let direct = rule == Some("direct");
        let forum = matches!(room.join_rule(), Some(JoinRule::Public));
        let may_change_rule =
            levels.as_ref().is_some_and(|l| l.user_can_send_state(&me, StateEventType::from(ACCESS_RULES_EVENT)));
        Ok(Members {
            members,
            can_invite: !direct && levels.as_ref().is_none_or(|l| l.user_can_invite(&me)),
            external_allowed,
            direct,
            can_open_to_externals: tchap && !external_allowed && !direct && !forum && may_change_rule,
            my_role: levels.as_ref().map_or("member", |l| role_of(l.for_user(&me))),
            can_mention_room: levels.as_ref().is_some_and(|l| l.user_can_trigger_room_notification(&me)),
        })
    }

    /// Change le rôle d'un membre : administrateur (100), modérateur (50) ou membre.
    pub async fn set_role(&self, room_id: String, user_id: String, role: String) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        let user_id = UserId::parse(&user_id)?;
        let level = match role.as_str() {
            "admin" => Int::from(100),
            "moderator" => Int::from(50),
            "member" => room.power_levels().await.context("lecture des droits")?.users_default,
            _ => return Err(anyhow!("rôle inconnu\u{a0}: {role}")),
        };
        room.update_power_levels(vec![(&user_id, level)]).await.context("Tchap a refusé le changement de rôle")?;
        Ok(())
    }

    /// Retire un membre d'un canal ou d'une équipe, ou annule son invitation.
    pub async fn remove_member(&self, room_id: String, user_id: String) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        room.kick_user(&UserId::parse(&user_id)?, None).await.context("Tchap a refusé le retrait")?;
        Ok(())
    }

    /// Nom et description d'un canal ou d'une équipe, et droit de les modifier.
    pub async fn room_settings(&self, room_id: String) -> Result<RoomSettings> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        let me = client.user_id().context("non connecté")?.to_owned();
        let levels = room_levels(&room).await;
        let can = |event: StateEventType| levels.as_ref().is_some_and(|l| l.user_can_send_state(&me, event));
        Ok(RoomSettings {
            name: room.name().unwrap_or_default(),
            topic: room.topic().unwrap_or_default(),
            can_edit_name: can(StateEventType::RoomName),
            can_edit_topic: can(StateEventType::RoomTopic),
        })
    }

    /// Renomme un canal ou une équipe et change sa description.
    pub async fn update_room_settings(&self, room_id: String, name: String, topic: String) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        let (name, topic) = (name.trim().to_owned(), topic.trim().to_owned());
        if name.is_empty() {
            return Err(anyhow!("Donnez un nom."));
        }
        if room.name().unwrap_or_default() != name {
            room.set_name(name).await.context("Tchap a refusé le nouveau nom")?;
        }
        if room.topic().unwrap_or_default() != topic {
            room.set_room_topic(&topic).await.context("Tchap a refusé la nouvelle description")?;
        }
        Ok(())
    }

    /// Cherche des personnes : par nom dans l'annuaire Tchap, ou par adresse e-mail
    /// (compte retrouvé par le serveur d'identité, comme dans le client web).
    pub async fn search_people(&self, term: String) -> Result<Vec<Person>> {
        let client = self.client().await?;
        let me = client.user_id().context("non connecté")?.to_owned();
        // Le client web Tchap passe la saisie en minuscules (adresses e-mail).
        let term = term.trim().to_lowercase();
        if term.chars().count() < 2 {
            return Ok(Vec::new());
        }
        if term.starts_with('@')
            && let Ok(user_id) = UserId::parse(&term)
        {
            return Ok(vec![Person {
                external: self.is_external(&user_id),
                name: user_id.localpart().to_owned(),
                avatar: None,
                user_id: Some(user_id.to_string()),
                email: None,
            }]);
        }
        if looks_like_email(&term) {
            self.require_tchap()?;
            return Ok(vec![self.find_by_email(&client, term).await?]);
        }
        let found = client.search_users(&term, 20).await.context("recherche dans l'annuaire Tchap")?;
        Ok(found
            .results
            .into_iter()
            .filter(|u| u.user_id != me)
            .map(|u| Person {
                external: self.is_external(&u.user_id),
                name: person_name(u.display_name.as_deref(), u.user_id.as_str()),
                avatar: u.avatar_url.as_ref().map(|url| url.to_string()),
                user_id: Some(u.user_id.to_string()),
                email: None,
            })
            .collect())
    }

    /// Personne derrière une adresse e-mail : son compte, retrouvé par le serveur
    /// d'identité, ou une invitation par e-mail. En secours, l'annuaire : sur Tchap,
    /// l'identifiant d'un compte reprend son adresse, « @ » devenu « - ».
    async fn find_by_email(&self, client: &Client, email: String) -> Result<Person> {
        let found = match self.lookup_email(client, &email).await {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!("recherche par e-mail : {error:#}");
                let localpart = email.replacen('@', "-", 1);
                let in_directory = client
                    .search_users(&localpart, 10)
                    .await
                    .ok()
                    .and_then(|r| r.results.into_iter().map(|u| u.user_id).find(|id| id.localpart() == localpart));
                match in_directory {
                    Some(user_id) => Some(user_id),
                    None => return Err(error.context("recherche par adresse e-mail impossible pour l'instant")),
                }
            }
        };
        let Some(user_id) = found else {
            let server = email_server(client, &email).await?;
            return Ok(Person {
                user_id: None,
                name: email.clone(),
                avatar: None,
                external: is_external_server(&server),
                email: Some(email),
            });
        };
        let profile = client.account().fetch_user_profile_of(&user_id).await.ok();
        let field = |name: &str| profile.as_ref().and_then(|p| p.get(name)).and_then(|v| v.as_str()).map(str::to_owned);
        let name = field("displayname").unwrap_or_else(|| email.clone());
        Ok(Person {
            external: self.is_external(&user_id),
            name,
            avatar: field("avatar_url"),
            user_id: Some(user_id.to_string()),
            email: Some(email),
        })
    }

    /// Invite une personne : par son identifiant, ou par e-mail quand elle n'a pas
    /// encore de compte Tchap (le serveur d'identité lui envoie l'invitation).
    pub async fn invite(&self, room_id: String, user_id: Option<String>, email: Option<String>) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        if let Some(user_id) = user_id {
            room.invite_user_by_id(&UserId::parse(&user_id)?).await.context("Tchap a refusé l'invitation")?;
        } else if let Some(address) = email {
            self.require_tchap()?;
            let token = self.identity_token(&client).await?;
            let invite = Invite3pidInit {
                id_server: IDENTITY_SERVER.to_owned(),
                id_access_token: token,
                medium: Medium::Email,
                address,
            };
            room.invite_user_by_3pid(invite.into()).await.context("Tchap a refusé l'invitation par e-mail")?;
        } else {
            return Err(anyhow!("personne à inviter manquante"));
        }
        Ok(())
    }

    /// Ouvre un canal aux externes (règle Tchap `unrestricted`). Définitif : le
    /// serveur interdit ensuite de revenir en arrière.
    pub async fn open_to_externals(self: Arc<Self>, room_id: String) -> Result<()> {
        self.require_tchap()?;
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        let mut content = access_rules_content(&client, room.room_id())
            .await
            .filter(|c| c.is_object())
            .unwrap_or_else(|| serde_json::json!({}));
        content["rule"] = serde_json::json!("unrestricted");
        room.send_state_event_raw(ACCESS_RULES_EVENT, "", content)
            .await
            .context("Tchap a refusé d'ouvrir le canal aux externes")?;
        self.fetch_access_rule(room).await;
        Ok(())
    }

    /// Jeton du serveur d'identité de Tchap, obtenu une fois par session à partir
    /// d'un jeton OpenID du serveur Tchap (procédure standard de Matrix).
    async fn identity_token(&self, client: &Client) -> Result<String> {
        let mut cached = self.identity.lock().await;
        if let Some(token) = cached.as_ref() {
            return Ok(token.clone());
        }
        let me = client.user_id().context("non connecté")?.to_owned();
        let openid = client
            .send(request_openid_token::v3::Request::new(me))
            .await
            .context("jeton pour le serveur d'identité")?;
        let body = serde_json::json!({
            "access_token": openid.access_token,
            "token_type": "Bearer",
            "matrix_server_name": openid.matrix_server_name,
            "expires_in": openid.expires_in.as_secs(),
        });
        let registered = identity_call(client, "/account/register", None, Some(body)).await?;
        let token = registered
            .get("token")
            .and_then(|t| t.as_str())
            .context("réponse inattendue du serveur d'identité")?
            .to_owned();
        *cached = Some(token.clone());
        Ok(token)
    }

    /// Compte Tchap d'une adresse e-mail. L'adresse ne part pas en clair : le
    /// serveur d'identité reçoit son empreinte SHA-256, salée par lui.
    async fn lookup_email(&self, client: &Client, email: &str) -> Result<Option<OwnedUserId>> {
        Ok(self.lookup_emails(client, &[email.to_owned()]).await?.remove(email))
    }

    /// Comptes Tchap de plusieurs adresses, en un seul appel au serveur d'identité :
    /// seules les adresses qui ont un compte figurent dans la réponse.
    async fn lookup_emails(&self, client: &Client, emails: &[String]) -> Result<HashMap<String, OwnedUserId>> {
        let token = self.identity_token(client).await?;
        let found = async {
            let details = identity_call(client, "/hash_details", Some(&token), None).await?;
            let pepper = details
                .get("lookup_pepper")
                .and_then(|p| p.as_str())
                .context("réponse inattendue du serveur d'identité")?;
            let hashes: Vec<(&String, String)> = emails
                .iter()
                .map(|email| {
                    let digest = Sha256::digest(format!("{email} email {pepper}").as_bytes());
                    (email, Base64::<UrlSafe, _>::new(digest.to_vec()).encode())
                })
                .collect();
            let addresses: Vec<&str> = hashes.iter().map(|(_, hash)| hash.as_str()).collect();
            let body = serde_json::json!({ "addresses": addresses, "algorithm": "sha256", "pepper": pepper });
            let result = identity_call(client, "/lookup", Some(&token), Some(body)).await?;
            let mappings = result.get("mappings");
            Ok::<_, anyhow::Error>(
                hashes
                    .into_iter()
                    .filter_map(|(email, hash)| {
                        let id = mappings?.get(&hash)?.as_str()?;
                        Some((email.clone(), UserId::parse(id).ok()?))
                    })
                    .collect(),
            )
        }
        .await;
        if found.is_err() {
            // Jeton peut-être expiré : le prochain essai en redemandera un.
            *self.identity.lock().await = None;
        }
        found
    }

    /// Marque un salon comme non lu, ou le rend lu, à la main (#498) : le
    /// drapeau `m.marked_unread` du compte, que Tchap web et Element montrent
    /// aussi. Un accusé ne peut pas reculer : c'est le salon entier qui est
    /// marqué, pas un message.
    pub async fn set_marked_unread(&self, room_id: String, unread: bool) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        room.set_unread_flag(unread).await.context(if unread {
            "impossible de marquer le canal comme non lu"
        } else {
            "impossible de marquer le canal comme lu"
        })?;
        self.rooms_refresh.notify_one();
        Ok(())
    }

    /// Adresse e-mail d'une personne, pour sa fiche (#503). Sur Tchap, l'identifiant
    /// reprend l'adresse, « @ » devenu « - » ; comme un domaine peut aussi avoir des
    /// tirets, chaque adresse possible est vérifiée auprès du serveur d'identité.
    /// `None` quand aucune ne mène à ce compte (externe, autre serveur Matrix).
    pub async fn person_email(&self, user_id: String) -> Result<Option<String>> {
        let user_id = UserId::parse(&user_id)?;
        let candidates = email_candidates(user_id.localpart());
        if candidates.is_empty() || self.on_other_server() {
            return Ok(None);
        }
        let client = self.client().await?;
        let found = self.lookup_emails(&client, &candidates).await?;
        Ok(candidates.into_iter().find(|email| found.get(email).is_some_and(|id| *id == user_id)))
    }

    // -------------------------------------------------------------- timelines

    fn key(room_id: &str, thread: Option<&str>) -> String {
        thread.map_or_else(|| room_id.to_owned(), |t| format!("{room_id}|{t}"))
    }

    /// Clé des messages épinglés d'un salon, suivis tant que le salon est ouvert.
    fn pins_key(room_id: &str) -> String {
        format!("{room_id}#pins")
    }

    /// Clé, parmi les ouvertures en cours, d'un canal qui s'ouvre autour d'un message (#1555).
    fn focusing_key(room_id: &str) -> String {
        format!("{room_id}#focus")
    }

    /// La timeline d'un canal, sans les réponses des fils, ou celle d'un fil.
    fn live_focus(thread_root: Option<&str>) -> Result<TimelineFocus> {
        Ok(match thread_root {
            Some(root) => TimelineFocus::Thread { thread_id: EventId::parse(root)? },
            None => TimelineFocus::Live { hide_threaded_events: true },
        })
    }

    async fn build_timeline(room: &Room, focus: TimelineFocus) -> Result<Arc<Timeline>> {
        // Les accusés posés sur un changement de membre passent au message
        // précédent : l'interface ne les affiche que sur les messages.
        let timeline = room
            .timeline_builder()
            .with_focus(focus)
            .track_read_marker_and_receipts(TimelineReadReceiptTracking::MessageLikeEvents)
            .build()
            .await
            .context("ouverture du canal")?;
        Ok(Arc::new(timeline))
    }

    /// Ouvre un canal ou un fil. Sa timeline se construit sans le verrou de la session
    /// (#1549) : quand le serveur tarde, seul ce canal attend. Une seconde ouverture
    /// attend la première ; une fermeture arrête les deux.
    pub async fn timeline_open(self: Arc<Self>, room_id: String, thread_root: Option<String>) -> Result<()> {
        let key = Self::key(&room_id, thread_root.as_deref());
        let focus = Self::live_focus(thread_root.as_deref())?;
        let opening = Arc::new(Opening::new(false));
        let room = loop {
            let mut guard = self.active.lock().await;
            let active = guard.as_mut().context("non connecté")?;
            if let Some(handle) = active.timelines.get(&key) {
                let device_key = trust::own_key(&handle.timeline.room().client()).await;
                let items = handle.timeline.items().await;
                self.emit_timeline(&handle.timeline, thread_root.as_deref(), &items, device_key.as_deref());
                if thread_root.is_none()
                    && let Some(refresh) =
                        active.timelines.get(&Self::pins_key(&room_id)).and_then(|pins| pins.refresh.as_ref())
                {
                    // La tâche des épinglés renvoie la liste qu'elle tient : elle est seule à
                    // l'envoyer (#1382).
                    refresh.notify_one();
                }
                return Ok(());
            }
            // Seul un abonnement est gardé : la première ouverture se finit quand elle lâche
            // son signal, qu'une référence d'ici retiendrait.
            let first = active.openings.get(&key).and_then(Weak::upgrade).map(|first| first.subscribe());
            if let Some(mut first) = first {
                drop(guard);
                if first.wait_for(|closed| *closed).await.is_ok() {
                    return Ok(());
                }
                // Ouvert, ou refusé : on reprend du début.
                continue;
            }
            let room = active.client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
            active.openings.insert(key.clone(), Arc::downgrade(&opening));
            break room;
        };
        let mut closed = opening.subscribe();
        let timeline = tokio::select! {
            built = Self::build_timeline(&room, focus) => built?,
            _ = closed.wait_for(|closed| *closed) => return Ok(()),
        };
        let mut guard = self.active.lock().await;
        let active = guard.as_mut().context("non connecté")?;
        if !active.end_opening(&key, &opening) {
            return Ok(());
        }
        // Ouvert entre-temps sur un message (`timeline_focus`) : cette timeline-là reste.
        if let Entry::Vacant(place) = active.timelines.entry(key) {
            let task = tauri::async_runtime::spawn(self.clone().timeline_task(timeline.clone(), thread_root.clone()));
            // Qui écrit : `m.typing` vaut pour tout le salon, fils compris ; on le suit avec le canal.
            let typing =
                thread_root.is_none().then(|| tauri::async_runtime::spawn(self.clone().typing_task(room.clone())));
            place.insert(TimelineHandle { timeline: timeline.clone(), task, typing, refresh: None });
            self.spawn_in_session(self.clone().load_names(timeline, thread_root.clone()));
        }
        // Abonnement au salon ouvert, comme dans Element X : la
        // synchronisation y envoie plus de messages récents et l'état
        // affiché à l'écran, dont la liste des messages épinglés. Les autres
        // salons ouverts gardent le leur : un fil reste à côté d'un autre canal (#1841).
        if thread_root.is_none() || !active.timelines.contains_key(&room_id) {
            let open = left_rooms::open_rooms(active);
            let others = open.iter().map(|id| &**id).filter(|id| *id != room.room_id());
            let shown: Vec<&RoomId> = std::iter::once(room.room_id()).chain(others).collect();
            active.sync.room_list_service().set_room_subscriptions(&shown).await;
        }
        if thread_root.is_none() {
            self.spawn_in_session(self.clone().refresh_threads(room.clone()));
            self.spawn_in_session(self.clone().open_pins(room.clone()));
            if !self.on_other_server()
                && !self.access_rules.lock().unwrap().contains_key(&room_id)
                && local_access_rule(&room).await.is_none()
            {
                let this = self.clone();
                self.spawn_in_session(async move {
                    this.fetch_access_rule(room).await;
                });
            }
        }
        Ok(())
    }

    /// La dernière position lue des canaux ouverts (pas de leurs fils) avance
    /// jusqu'à leur dernier message (#390) : quand l'app passe en arrière-plan,
    /// que sa fenêtre se ferme ou qu'elle quitte, comme en quittant le canal.
    /// Sinon, au retour, le repère « Nouveaux messages » s'afficherait
    /// au-dessus de messages déjà vus.
    pub async fn advance_read_markers(&self) {
        let timelines: Vec<Arc<Timeline>> = match self.active.lock().await.as_ref() {
            // Clés des canaux : l'identifiant seul. Celles des fils portent « | »,
            // celles des messages épinglés finissent par « #pins ».
            Some(active) => active
                .timelines
                .iter()
                .filter(|(key, _)| !key.contains('|') && !key.ends_with("#pins"))
                .filter(|(key, _)| !self.is_focused(key))
                .map(|(_, handle)| handle.timeline.clone())
                .collect(),
            None => return,
        };
        for timeline in timelines {
            advance_read_marker(&timeline).await;
        }
    }

    pub async fn timeline_close(&self, room_id: String, thread_root: Option<String>) {
        let key = Self::key(&room_id, thread_root.as_deref());
        // Canal ouvert sur un ancien message (#614) : la dernière position lue
        // n'avance pas jusqu'à lui, ce qui la ferait reculer. La marque se retire
        // une fois la session tenue, comme elle se pose : un message visé qui
        // arrive pendant l'attente la reposerait (#1615).
        let mut guard = self.active.lock().await;
        let focused = self.focused.lock().unwrap().remove(&key).is_some();
        if let Some(active) = guard.as_mut() {
            let focusing = thread_root.is_none().then(|| Self::focusing_key(&room_id));
            for key in [Some(&key), focusing.as_ref()].into_iter().flatten() {
                if let Some(opening) = active.openings.remove(key).and_then(|opening| opening.upgrade()) {
                    opening.send_replace(true);
                }
            }
            let pins = thread_root.is_none().then(|| active.timelines.remove(&Self::pins_key(&room_id))).flatten();
            let main = active.timelines.remove(&key);
            // En quittant le canal, la dernière position lue (m.fully_read,
            // partagée avec Tchap web) avance jusqu'au dernier message, comme
            // dans Element X (#366) : le repère « Nouveaux messages » reste en
            // place pendant la visite, et la suivante repart d'ici.
            if thread_root.is_none()
                && !focused
                && let Some(handle) = &main
            {
                let timeline = handle.timeline.clone();
                self.spawn_in_session(async move { advance_read_marker(&timeline).await });
            }
            for handle in [main, pins].into_iter().flatten() {
                handle.abort();
            }
            // Le canal ou l'un de ses fils reste ouvert : l'abonnement aussi (#1841).
            if !Self::room_is_open(active, &room_id)
                && let Ok(id) = RoomId::parse(&room_id)
            {
                active.sync.room_list_service().remove_room_subscriptions(&[&id]);
            }
        }
        if thread_root.is_none() {
            self.thread_marks.lock().unwrap().remove(&room_id);
        }
    }

    /// Qui écrit dans le canal ouvert (#605) : les noms des autres, à chaque
    /// `m.typing` de la synchronisation. Le SDK retire déjà l'utilisateur.
    async fn typing_task(self: Arc<Self>, room: Room) {
        let (_guard, mut changes) = room.subscribe_to_typing_notifications();
        let room_id = room.room_id().to_string();
        loop {
            let users = match changes.recv().await {
                Ok(users) => users,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return,
            };
            let mut names = Vec::with_capacity(users.len());
            for user in &users {
                let member = room.get_member_no_sync(user).await.ok().flatten();
                names.push(person_name(member.as_ref().and_then(|m| m.display_name()), user.as_str()));
            }
            let _ = self.app.emit("typing", Typing { room_id: room_id.clone(), names });
        }
    }

    /// Signale aux autres qu'on écrit, ou qu'on a cessé (#605). Le SDK espace
    /// les envois et n'envoie la fin que si le début est parti.
    pub async fn typing(&self, room_id: String, typing: bool) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        room.typing_notice(typing).await.context("état de saisie")?;
        Ok(())
    }

    /// Messages épinglés du salon (visio du canal, signets), suivis tant que
    /// le salon est ouvert. Le SDK les charge et les déchiffre, et suit les
    /// changements de la liste.
    async fn open_pins(self: Arc<Self>, room: Room) {
        let room_id = room.room_id().to_string();
        let timeline = match room.timeline_builder().with_focus(TimelineFocus::PinnedEvents).build().await {
            Ok(timeline) => Arc::new(timeline),
            Err(error) => {
                tracing::warn!("messages épinglés illisibles dans {room_id} : {error}");
                return;
            }
        };
        let mut guard = self.active.lock().await;
        let Some(active) = guard.as_mut() else { return };
        // Salon refermé entre-temps, ou épinglés déjà suivis.
        if !active.timelines.contains_key(&room_id) || active.timelines.contains_key(&Self::pins_key(&room_id)) {
            return;
        }
        let refresh = Arc::new(Notify::new());
        let task = tauri::async_runtime::spawn(self.clone().pins_task(timeline.clone(), refresh.clone()));
        active
            .timelines
            .insert(Self::pins_key(&room_id), TimelineHandle { timeline, task, typing: None, refresh: Some(refresh) });
    }

    /// Suit les épinglés du canal et les envoie à l'interface. Cette tâche est seule à le faire
    /// (#1382) : la question posée au serveur vit dans sa boucle et s'arrête avec elle — canal
    /// refermé, déconnexion. À la réponse, elle renvoie la liste qu'elle tient : elle ne peut
    /// prendre de l'avance sur le flux, ni rester en arrière. `refresh` : le canal rouvert, ou les
    /// droits du salon ont changé, renvoyer.
    async fn pins_task(self: Arc<Self>, timeline: Arc<Timeline>, refresh: Arc<Notify>) {
        let (mut items, stream) = timeline.subscribe().await;
        pin_mut!(stream);
        let mut question: Option<Question> = None;
        self.send_pins_or_ask(&timeline, &items, &mut question).await;
        loop {
            match self.pins_event(&mut stream, &refresh, &mut question).await {
                None => break,
                Some(PinsEvent::Refresh) => self.send_pins_or_ask(&timeline, &items, &mut question).await,
                Some(PinsEvent::Answer(answer)) => {
                    // La réponse rangée d'abord : la note « posée » s'efface avec la question, pas avant.
                    let kept = self.keep_answer(timeline.room().room_id().as_str(), answer);
                    drop(question.take());
                    // Une session fermée entre-temps a tout effacé : la réponse ne ressuscite rien.
                    if kept {
                        self.send_pins(&timeline, &items).await;
                    }
                }
                Some(PinsEvent::Diffs(diffs)) => {
                    for diff in diffs {
                        diff.apply(&mut items);
                    }
                    let open = settle(&mut stream, &mut items).await;
                    self.send_pins_or_ask(&timeline, &items, &mut question).await;
                    if !open {
                        break;
                    }
                }
            }
        }
    }

    /// Le salon a une timeline ouverte, ou en train de s'ouvrir (#1549) : le canal, autour d'un
    /// message (#1555), ou l'un de ses fils. L'interface montre le canal avant que sa timeline ne
    /// soit prête. Les clés sont l'identifiant du salon, suivi de « # » ou « | » pour ce qui s'y
    /// rattache.
    fn room_is_open(active: &Active, room_id: &str) -> bool {
        let of_room = |key: &String| {
            key.strip_prefix(room_id).is_some_and(|rest| rest.is_empty() || rest.starts_with(['#', '|']))
        };
        // Une ouverture refusée laisse sa clé, sans rien derrière.
        active.timelines.keys().any(of_room)
            || active.openings.iter().any(|(key, opening)| of_room(key) && opening.strong_count() > 0)
    }

    /// Les droits du salon ouvert ont changé : la tâche des épinglés renvoie (#1662), et
    /// l'interface relit les droits du canal et ses membres (#1681). Fermé, rien : à la première
    /// synchronisation, chaque salon passe par ici.
    async fn rights_changed(self: Arc<Self>, room_id: OwnedRoomId) {
        let refresh = {
            let guard = self.active.lock().await;
            let Some(active) = guard.as_ref().filter(|active| Self::room_is_open(active, room_id.as_str())) else {
                return;
            };
            active.timelines.get(&Self::pins_key(room_id.as_str())).and_then(|handle| handle.refresh.clone())
        };
        if let Some(refresh) = refresh {
            refresh.notify_one();
        }
        let _ = self.app.emit("room-rights", room_id.as_str());
    }

    /// Le prochain événement des épinglés ; `None` : le flux s'est arrêté.
    async fn pins_event<S>(
        &self,
        stream: &mut Pin<&mut S>,
        refresh: &Notify,
        question: &mut Option<Question>,
    ) -> Option<PinsEvent>
    where
        S: Stream<Item = Vec<VectorDiff<Arc<TimelineItem>>>>,
    {
        // Sans question posée, la branche se désactive d'elle-même : `select!` évalue toujours
        // l'expression d'une branche, même désactivée par une précondition.
        let answer = OptionFuture::from(question.as_mut().map(|question| question.answer.as_mut()));
        tokio::select! {
            diffs = stream.next() => diffs.map(PinsEvent::Diffs),
            _ = refresh.notified() => Some(PinsEvent::Refresh),
            Some(answer) = answer => Some(PinsEvent::Answer(answer)),
        }
    }

    /// Ce que la tâche des épinglés envoie, et s'il faut poser la question au serveur. Elle y est
    /// notée « posée » dès ici : elle ne part qu'une fois. La lecture est finie quand chaque
    /// épinglé connu du salon est dans la liste, parmi ceux que le SDK charge, les derniers.
    async fn send_pins(self: &Arc<Self>, timeline: &Arc<Timeline>, items: &Vector<Arc<TimelineItem>>) -> bool {
        let room = timeline.room();
        let room_id = room.room_id().to_string();
        let own = room.own_user_id();
        // Sur Tchap, seuls les administrateurs peuvent épingler par défaut.
        let can_pin = room_levels(room)
            .await
            .is_some_and(|levels| levels.user_can_send_state(own, StateEventType::RoomPinnedEvents));
        let device_key = trust::own_key(&room.client()).await;
        let messages = {
            let names = self.names.lock().unwrap();
            let avatars = self.avatars.lock().unwrap();
            let counts = self.thread_counts.lock().unwrap();
            let lost = self.replies_lost.lock().unwrap();
            let known = Known { names: &names, avatars: &avatars, lost: &lost, device_key: device_key.as_deref() };
            items
                .iter()
                .filter_map(|item| {
                    let event = item.as_event()?;
                    self.antivirus.remember(event);
                    map_event(&item.unique_id().0, event, own, &known, &counts)
                })
                .collect()
        };
        let mut ask = false;
        let known: Option<Vec<OwnedEventId>> = match room.pinned_event_ids() {
            Some(ids) => Some(ids),
            None => {
                let mut answers = self.pins_answers.lock().unwrap();
                match answers.get(&room_id).cloned() {
                    Some(PinsAnswer::Nothing) => Some(Vec::new()),
                    Some(PinsAnswer::Events(pinned)) => Some(pinned),
                    Some(PinsAnswer::Asked | PinsAnswer::Unanswered) => None,
                    None => {
                        answers.insert(room_id.clone(), PinsAnswer::Asked);
                        ask = true;
                        None
                    }
                }
            }
        };
        // Ce que le SDK charge, au plus : les derniers épinglés.
        let most = room.client().event_cache().map_or(usize::MAX, |cache| cache.config().max_pinned_events_to_load);
        let complete =
            known.is_some_and(|known| {
                known.iter().rev().take(most).all(|id| {
                    items.iter().any(|item| item.as_event().is_some_and(|event| event.event_id() == Some(id)))
                })
            });
        let _ = self.app.emit("pins", PinsUpdate { room_id, items: messages, can_pin, complete });
        ask
    }

    /// Envoie les épinglés ; la question au serveur s'impose et n'est pas posée : elle part.
    async fn send_pins_or_ask(
        self: &Arc<Self>,
        timeline: &Arc<Timeline>,
        items: &Vector<Arc<TimelineItem>>,
        question: &mut Option<Question>,
    ) {
        if !self.send_pins(timeline, items).await || question.is_some() {
            return;
        }
        question.replace(Question::new(self.clone(), timeline.clone()));
    }

    /// La question posée au serveur (#1382) : ce qui y est épinglé, quand l'état du salon ne le
    /// dit pas. Sa réponse vaut pour la session ; interrompue, elle repart à la réouverture du
    /// canal. En peu d'essais : sans réponse, on ne sait pas, et la fenêtre décide.
    async fn ask_pins(self: Arc<Self>, timeline: Arc<Timeline>) -> PinsAnswer {
        let room = timeline.room();
        match pinned_by_server(room).await {
            Ok(Some(pinned)) => PinsAnswer::Events(pinned),
            Ok(None) => PinsAnswer::Nothing,
            Err(error) => {
                tracing::warn!("messages épinglés de {} : le serveur n'a pas répondu : {error:#}", room.room_id());
                PinsAnswer::Unanswered
            }
        }
    }

    /// Range la réponse du serveur si la question l'est toujours : une session fermée entre-temps
    /// a effacé la note « posée », la réponse ne doit pas ressusciter (#1382).
    fn keep_answer(&self, room_id: &str, answer: PinsAnswer) -> bool {
        let mut answers = self.pins_answers.lock().unwrap();
        if !matches!(answers.get(room_id), Some(PinsAnswer::Asked)) {
            return false;
        }
        answers.insert(room_id.to_owned(), answer);
        true
    }

    /// Envoie un lien dans le canal et l'épingle : visio du canal ou signet.
    /// Tchap le montre aussi, dans son bandeau des messages épinglés.
    /// `replace` : message épinglé qui laisse sa place (ancienne visio).
    pub async fn pin_link(
        &self,
        room_id: String,
        url: String,
        title: Option<String>,
        replace: Option<String>,
    ) -> Result<String> {
        let url = Url::parse(url.trim()).context("lien invalide")?;
        if !matches!(url.scheme(), "https" | "http") {
            return Err(anyhow!("seuls les liens web (https) peuvent être épinglés"));
        }
        let replaced = replace.as_deref().map(EventId::parse).transpose()?;
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        let content = match title.as_deref().map(str::trim).filter(|title| !title.is_empty()) {
            Some(title) => RoomMessageEventContent::text_html(
                format!("{title} : {url}"),
                format!("<a href=\"{}\">{}</a>", escape_html(url.as_str()), escape_html(title)),
            ),
            None => RoomMessageEventContent::text_plain(url.as_str()),
        };
        let event_id = room.send(content).await.context("envoi du lien")?.response.event_id;
        update_pins(&room, |pinned| {
            pinned.retain(|id| Some(id) != replaced.as_ref());
            pinned.push(event_id.clone());
        })
        .await
        .context("lien envoyé, mais pas épinglé")?;
        Ok(event_id.to_string())
    }

    /// Épingle un message du canal, ou le retire des épinglés (il reste dans le canal).
    pub async fn set_pinned(&self, room_id: String, event_id: String, pinned: bool) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        let event_id = EventId::parse(&event_id)?;
        update_pins(&room, |list| {
            if !pinned {
                list.retain(|id| *id != event_id);
            } else if !list.contains(&event_id) {
                list.push(event_id.clone());
            }
        })
        .await
        .context(if pinned { "épinglage impossible" } else { "désépinglage impossible" })
    }

    async fn timeline(self: &Arc<Self>, room_id: &str, thread: Option<&str>) -> Result<Arc<Timeline>> {
        let key = Self::key(room_id, thread);
        let existing =
            |guard: &Option<Active>| guard.as_ref().and_then(|a| a.timelines.get(&key).map(|h| h.timeline.clone()));
        if let Some(timeline) = existing(&*self.active.lock().await) {
            return Ok(timeline);
        }
        self.clone().timeline_open(room_id.to_owned(), thread.map(str::to_owned)).await?;
        if let Some(timeline) = existing(&*self.active.lock().await) {
            return Ok(timeline);
        }
        // Fermé pendant son ouverture (#1549) : l'action demandée, un envoi par exemple, se
        // fait quand même. Sur une timeline à part : le canal, quitté, ne se rouvre pas.
        let room = self.client().await?.get_room(&RoomId::parse(room_id)?).context("salon introuvable")?;
        Self::build_timeline(&room, Self::live_focus(thread)?).await
    }

    async fn timeline_task(self: Arc<Self>, timeline: Arc<Timeline>, thread: Option<String>) {
        // La même pour toute la session.
        let device_key = trust::own_key(&timeline.room().client()).await;
        let (mut items, stream) = timeline.subscribe().await;
        pin_mut!(stream);
        self.emit_timeline(&timeline, thread.as_deref(), &items, device_key.as_deref());
        if thread.is_some() {
            // Un fil se charge jusqu'à sa racine (#490, #392). Le SDK n'en
            // donne qu'un morceau par appel : une page du serveur, ou un bloc
            // de son cache, parfois limité aux réponses vues par la
            // synchronisation. Et le panneau du fil ne demande pas la suite
            // quand on remonte.
            // Une page refusée laissait le panneau vide sans rien dire (#549).
            // Le cache d'événements repris d'une ancienne version peut échouer
            // une fois (« FOREIGN KEY constraint failed ») ; le SDK vide alors
            // le morceau du fil, et une nouvelle demande passe. On réessaie un
            // peu plus tard ; au-delà, l'erreur va au journal et au bandeau.
            let timeline = timeline.clone();
            let this = self.clone();
            self.spawn_in_session(async move {
                let mut pages = 0;
                let mut failures = 0;
                let outcome = loop {
                    if pages == THREAD_PAGES {
                        break "pages épuisées".to_owned();
                    }
                    match timeline.paginate_backwards(50).await {
                        Ok(false) => pages += 1,
                        Ok(true) => break "racine atteinte".to_owned(),
                        Err(e) if failures < THREAD_PAGE_RETRIES => {
                            failures += 1;
                            tracing::warn!("fil : page {} refusée, nouvel essai ({failures}) : {e:#}", pages + 1);
                            tokio::time::sleep(Duration::from_millis(500 * failures as u64)).await;
                        }
                        Err(e) => {
                            tracing::warn!("fil : page {} refusée : {e:#}", pages + 1);
                            this.notice(&format!("Les réponses de ce fil n’ont pas pu être chargées\u{a0}: {e}"));
                            break format!("erreur à la page {}", pages + 1);
                        }
                    }
                };
                let events = timeline.items().await.iter().filter(|item| item.as_event().is_some()).count();
                tracing::info!("fil ouvert : {events} événements, {pages} page(s) chargée(s), {outcome}");
            });
        } else if items.len() < 30 {
            let timeline = timeline.clone();
            self.spawn_in_session(async move {
                let _ = timeline.paginate_backwards(50).await;
            });
        }
        while let Some(diffs) = stream.next().await {
            for diff in diffs {
                diff.apply(&mut items);
            }
            let open = settle(&mut stream, &mut items).await;
            self.emit_timeline(&timeline, thread.as_deref(), &items, device_key.as_deref());
            if !open {
                break;
            }
        }
    }

    fn emit_timeline(
        self: &Arc<Self>,
        timeline: &Arc<Timeline>,
        thread: Option<&str>,
        items: &Vector<Arc<TimelineItem>>,
        device_key: Option<&str>,
    ) {
        // Deux envois calculés en même temps, sur deux fils d'exécution, pouvaient
        // partir dans le désordre : le dernier reçu par la page restait alors sans
        // le nombre de réponses que le serveur venait de donner.
        let _emitting = self.emitting.lock().unwrap();
        let room = timeline.room();
        let room_id = room.room_id().as_str();
        let own = room.own_user_id();
        let big = room.joined_members_count() > MEMBERS_FETCH_LIMIT;
        // Les noms et avatars que le SDK connaît servent aussi pour les lecteurs.
        {
            let mut names = self.names.lock().unwrap();
            let mut avatars = self.avatars.lock().unwrap();
            for event in items.iter().filter_map(|item| item.as_event()) {
                let TimelineDetails::Ready(profile) = event.sender_profile() else { continue };
                let user = event.sender().as_str();
                if let Some(name) = profile.display_name.as_deref().filter(|name| notifications::readable(name))
                    && names.get(user).map(String::as_str) != Some(name)
                {
                    names.insert(user.to_owned(), name.to_owned());
                }
                if let Some(url) = &profile.avatar_url
                    && avatars.get(user).map(String::as_str) != Some(url.as_str())
                {
                    avatars.insert(user.to_owned(), url.to_string());
                }
            }
        }
        let mut messages = Vec::with_capacity(items.len());
        let mut at_start = false;
        // Repère de lecture du compte (m.fully_read), placé par le SDK : le
        // message qui le suit est le premier à lire (#366).
        let mut after_read_marker = false;
        let mut read_marker = None;
        let mut unknown = HashSet::new();
        let mut empty_roots = Vec::new();
        // Réponses dont le message cité n'est pas dans la timeline (#602).
        let mut replies = Vec::new();
        let mut mark = DefaultHasher::new();
        {
            let names = self.names.lock().unwrap();
            let avatars = self.avatars.lock().unwrap();
            let counts = self.thread_counts.lock().unwrap();
            let lost = self.replies_lost.lock().unwrap();
            for item in items.iter() {
                if let Some(virtual_item) = item.as_virtual() {
                    match virtual_item {
                        VirtualTimelineItem::TimelineStart => at_start = true,
                        VirtualTimelineItem::ReadMarker => after_read_marker = thread.is_none(),
                        _ => {}
                    }
                    continue;
                }
                let Some(event) = item.as_event() else { continue };
                let known = Known { names: &names, avatars: &avatars, lost: &lost, device_key };
                let Some(message) = map_event(&item.unique_id().0, event, own, &known, &counts) else { continue };
                if after_read_marker {
                    after_read_marker = false;
                    read_marker = Some(message.id.clone());
                }
                self.antivirus.remember(event);
                if let TimelineItemContent::MsgLike(msg) = event.content()
                    && msg.in_reply_to.as_ref().is_some_and(|reply| reply.event.is_unavailable())
                    && let Some(event_id) = event.event_id()
                {
                    replies.push(event_id.to_owned());
                }
                if big && !names.contains_key(event.sender().as_str()) {
                    unknown.insert(event.sender().to_owned());
                }
                if let Some(summary) = event.content().thread_summary() {
                    event.event_id().hash(&mut mark);
                    summary.num_replies.hash(&mut mark);
                    // Fil que le SDK croit vide : le serveur dira combien il a de réponses.
                    if message.thread.is_none()
                        && let Some(event_id) = event.event_id()
                    {
                        empty_roots.push(event_id.to_owned());
                    }
                }
                messages.push(message);
            }
        }
        let _ = self.app.emit(
            "timeline",
            TimelineUpdate {
                room_id: room_id.to_owned(),
                thread_root: thread.map(str::to_owned),
                items: messages,
                at_start,
                read_marker,
                focus: self.focus_of(&Self::key(room_id, thread), timeline),
            },
        );

        let unknown: Vec<OwnedUserId> = {
            let mut asked = self.names_asked.lock().unwrap();
            unknown.into_iter().filter(|user: &OwnedUserId| asked.insert(user.to_string())).collect()
        };
        if !unknown.is_empty() {
            self.spawn_in_session(self.clone().ask_names(room.clone(), thread.map(str::to_owned), unknown));
        }
        let empty_roots: Vec<OwnedEventId> = {
            let mut asked = self.thread_roots_asked.lock().unwrap();
            empty_roots.into_iter().filter(|root| asked.insert(root.to_string())).collect()
        };
        if !empty_roots.is_empty() {
            self.spawn_in_session(self.clone().ask_thread_roots(room.clone(), empty_roots));
        }
        // Messages cités hors de la timeline : le SDK les cherche dans son cache,
        // puis auprès du serveur, et met la réponse à jour ; la timeline repart.
        let address = Arc::as_ptr(timeline) as usize;
        let replies: Vec<OwnedEventId> = {
            let mut asked = self.replies_asked.lock().unwrap();
            replies.into_iter().filter(|reply| asked.insert((address, reply.clone()))).collect()
        };
        if !replies.is_empty() {
            self.spawn_in_session(self.clone().ask_quotes(timeline.clone(), thread.map(str::to_owned), replies));
        }
        // Nouvelle réponse dans un fil : le SDK ne compte que ce qu'il a vu
        // passer, on redemande les nombres au serveur (une fois pour plusieurs).
        if thread.is_none() {
            let mark = mark.finish();
            let changed =
                self.thread_marks.lock().unwrap().insert(room_id.to_owned(), mark).is_some_and(|old| old != mark);
            if changed && self.threads_due.lock().unwrap().insert(room_id.to_owned()) {
                let this = self.clone();
                let room = room.clone();
                self.spawn_in_session(async move {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    this.threads_due.lock().unwrap().remove(room.room_id().as_str());
                    this.refresh_threads(room).await;
                });
            }
        }
    }

    /// Vignette carrée d'un avatar (`mxc://serveur/identifiant`), depuis le
    /// cache du SDK ou le serveur (médias authentifiés, comme le client web
    /// Tchap : les avatars ne passent pas par le proxy antivirus).
    pub async fn avatar(&self, server: &str, media_id: &str) -> Result<Vec<u8>> {
        let client = self.client().await?;
        let uri = OwnedMxcUri::from(format!("mxc://{server}/{media_id}"));
        uri.validate().context("adresse d'avatar invalide")?;
        let request = MediaRequestParameters {
            source: MediaSource::Plain(uri),
            format: MediaFormat::Thumbnail(MediaThumbnailSettings::with_method(
                Method::Crop,
                AVATAR_SIZE.into(),
                AVATAR_SIZE.into(),
            )),
        };
        client.media().get_media_content(&request, true).await.context("téléchargement d'un avatar")
    }

    /// Renvoie la timeline ouverte d'un canal ou d'un fil, quand des noms ou
    /// des nombres de réponses sont arrivés entre-temps.
    async fn reemit(self: &Arc<Self>, room_id: &str, thread: Option<&str>) {
        let timeline =
            self.active.lock().await.as_ref().and_then(|active| {
                active.timelines.get(&Self::key(room_id, thread)).map(|handle| handle.timeline.clone())
            });
        if let Some(timeline) = timeline {
            let device_key = trust::own_key(&timeline.room().client()).await;
            let items = timeline.items().await;
            self.emit_timeline(&timeline, thread, &items, device_key.as_deref());
        }
    }

    /// Noms des auteurs et des lecteurs d'un canal de taille raisonnable : la
    /// liste des membres est chargée une fois, le SDK la garde ensuite. Il ne
    /// garde pas les fiches de membres jointes à l'historique chargé.
    async fn load_names(self: Arc<Self>, timeline: Arc<Timeline>, thread: Option<String>) {
        let room = timeline.room().clone();
        if room.joined_members_count() > MEMBERS_FETCH_LIMIT {
            return;
        }
        if let Err(error) = room.sync_members().await {
            tracing::warn!(%error, room_id = %room.room_id(), "liste des membres");
            return;
        }
        if let Ok(members) = room.members_no_sync(RoomMemberships::ACTIVE).await {
            let mut names = self.names.lock().unwrap();
            let mut avatars = self.avatars.lock().unwrap();
            for member in &members {
                if let Some(name) = member.display_name().filter(|name| notifications::readable(name)) {
                    names.insert(member.user_id().to_string(), name.to_owned());
                }
                if let Some(url) = member.avatar_url() {
                    avatars.insert(member.user_id().to_string(), url.to_string());
                }
            }
        }
        timeline.fetch_members().await;
        self.reemit(room.room_id().as_str(), thread.as_deref()).await;
    }

    /// Cherche les messages cités par ces réponses. Trouvé ou refusé par le
    /// serveur, le SDK le dit dans la timeline. Mais il laisse la recherche « en
    /// cours » s'il trouve un message qu'on ne peut pas citer, et réessaie sans
    /// fin un serveur en panne : la citation est alors dite introuvable, jusqu'à
    /// la prochaine ouverture du canal (#1093).
    async fn ask_quotes(self: Arc<Self>, timeline: Arc<Timeline>, thread: Option<String>, replies: Vec<OwnedEventId>) {
        // `timeline` est gardée jusqu'au bout : son adresse ne peut pas resservir.
        let address = Arc::as_ptr(&timeline) as usize;
        futures_util::stream::iter(replies)
            .for_each_concurrent(QUOTES_AT_ONCE, |reply| {
                let (this, timeline, thread) = (&self, &timeline, thread.as_deref());
                async move {
                    let found = tokio::time::timeout(QUOTE_PATIENCE, timeline.fetch_details_for_event(&reply)).await;
                    if !matches!(found, Ok(Ok(()))) {
                        tracing::debug!("message cité introuvable pour {reply}\u{a0}: {found:?}");
                        this.replies_lost.lock().unwrap().insert(reply.clone());
                        this.reemit(timeline.room().room_id().as_str(), thread).await;
                    }
                    this.replies_asked.lock().unwrap().remove(&(address, reply));
                }
            })
            .await;
    }

    /// Très grand canal : profil de chaque auteur inconnu, une fois par session.
    async fn ask_names(self: Arc<Self>, room: Room, thread: Option<String>, users: Vec<OwnedUserId>) {
        let account = room.client().account();
        let mut found = false;
        for user in users {
            match account.fetch_user_profile_of(&user).await {
                Ok(profile) => {
                    let field = |name: &str| profile.get(name).and_then(|v| v.as_str()).filter(|v| !v.is_empty());
                    // Un nom sans caractère visible n'entre pas dans le cache (#381).
                    if let Some(name) = field("displayname").filter(|name| notifications::readable(name)) {
                        self.names.lock().unwrap().insert(user.to_string(), name.to_owned());
                        found = true;
                    }
                    if let Some(url) = field("avatar_url") {
                        self.avatars.lock().unwrap().insert(user.to_string(), url.to_owned());
                        found = true;
                    }
                }
                Err(error) => tracing::debug!(%error, "profil d'un auteur"),
            }
        }
        if found {
            self.reemit(room.room_id().as_str(), thread.as_deref()).await;
        }
    }

    /// Nombre de réponses des fils les plus actifs d'un canal, d'après le
    /// serveur. Le SDK ne compte que les réponses qu'il a vues passer : il lui
    /// en manque quand Alpaga était fermé, et un accusé de lecture posé dans
    /// le fil depuis un autre appareil peut même lui faire croire le fil vide.
    async fn refresh_threads(self: Arc<Self>, room: Room) {
        let options = ListThreadsOptions { limit: Some(THREADS_FETCHED.into()), ..Default::default() };
        let roots = match room.list_threads(options).await {
            Ok(roots) => roots,
            Err(error) => {
                tracing::warn!(%error, room_id = %room.room_id(), "liste des fils");
                return;
            }
        };
        {
            let mut counts = self.thread_counts.lock().unwrap();
            for event in &roots.chunk {
                if let (Some(id), Some(summary)) = (event.event_id(), event.thread_summary()) {
                    counts.insert(id.to_string(), summary.num_replies);
                }
            }
        }
        self.reemit(room.room_id().as_str(), None).await;
    }

    /// Fils que le SDK croit vides et absents de la liste des plus actifs : le
    /// serveur joint le nombre de réponses à la racine.
    async fn ask_thread_roots(self: Arc<Self>, room: Room, roots: Vec<OwnedEventId>) {
        let client = room.client();
        let mut found = false;
        for root in roots {
            let request = get_room_event::v3::Request::new(room.room_id().to_owned(), root.clone());
            match client.send(request).await {
                Ok(response) => {
                    if let Some(count) = bundled_thread_count(&response.event) {
                        self.thread_counts.lock().unwrap().insert(root.to_string(), count);
                        found = true;
                    }
                }
                Err(error) => tracing::debug!(%error, "racine d'un fil"),
            }
        }
        if found {
            self.reemit(room.room_id().as_str(), None).await;
        }
    }

    /// Le canal autour d'un message. Un message d'un fil montre son fil ; sinon, le canal
    /// sans les réponses des fils.
    async fn focused_timeline(room: &Room, target: OwnedEventId) -> Result<Timeline, TimelineError> {
        let focus = TimelineFocus::Event {
            target,
            num_context_events: FOCUS_CONTEXT,
            thread_mode: TimelineEventFocusThreadMode::Automatic { hide_threaded_events: true },
        };
        room.timeline_builder()
            .with_focus(focus)
            .track_read_marker_and_receipts(TimelineReadReceiptTracking::MessageLikeEvents)
            .build()
            .await
    }

    /// Le serveur donne ce message : à savoir avant de l'ouvrir (#1611). Pendant qu'il le
    /// demande, le SDK (0.20.1) garde le verrou de tous les canaux (`EventFocusedCache`), et
    /// insiste un quart d'heure sur une erreur 503 : aucun canal ne s'ouvrirait plus.
    async fn reachable(room: &Room, target: &EventId) -> Result<()> {
        let mut request = get_context::v3::Request::new(room.room_id().to_owned(), target.to_owned());
        request.limit = UInt::from(0u8);
        let client = room.client();
        let config = client.request_config().retry_limit(3);
        let answer = client.send(request).with_request_config(config);
        match tokio::time::timeout(PROBE_PATIENCE, answer).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(error)) if !outage::http_down(&error) => Err(anyhow!(error).context("message introuvable")),
            Ok(Err(error)) => Err(anyhow!(error).context(outage::NO_ANSWER)),
            Err(_) => Err(anyhow!(outage::NO_ANSWER)),
        }
    }

    /// Comme `focused_timeline`, même si le serveur a échoué une première fois sur ce
    /// message (#1575). Le SDK (0.20.1) garde alors un état à moitié fait et refuse ce
    /// message jusqu'au redémarrage : le canal s'ouvre autour d'un voisin, qui le montre aussi.
    async fn timeline_around(room: &Room, target: OwnedEventId) -> Result<Timeline> {
        let stuck = |built: &Result<Timeline, TimelineError>| {
            matches!(built, Err(TimelineError::EventCacheError(EventCacheError::CacheStateAlreadyExists)))
        };
        let mut built = Self::focused_timeline(room, target.clone()).await;
        if stuck(&built) {
            let around = room.event_with_context(&target, true, NEIGHBOURS.into(), None).await?;
            // Un voisin d'un autre fil, ou d'un fil quand le message n'y est pas, montrerait
            // autre chose que lui.
            let thread = |event: &TimelineEvent| extract_thread_root(event.raw());
            let root = around.event.as_ref().and_then(thread);
            let neighbours = around.events_before.iter().chain(&around.events_after);
            for neighbour in neighbours.filter(|event| thread(event) == root).filter_map(TimelineEvent::event_id) {
                built = Self::focused_timeline(room, neighbour.to_owned()).await;
                if !stuck(&built) {
                    break;
                }
            }
        }
        Ok(built?)
    }

    /// Ouvre un canal sur un message (#614) : résultat de recherche, lien ou
    /// citation. Sa timeline est remplacée par une timeline centrée sur ce
    /// message, chargée vers le haut (`timeline_paginate`) et vers le bas
    /// (`timeline_paginate_forward`). Elle ne reçoit pas les nouveaux messages :
    /// `timeline_close` puis `timeline_open` reviennent au direct.
    pub async fn timeline_focus(self: Arc<Self>, room_id: String, event_id: String) -> Result<()> {
        let key = Self::key(&room_id, None);
        let target = EventId::parse(&event_id)?;
        let focusing = Self::focusing_key(&room_id);
        let opening = Arc::new(Opening::new(false));
        let room = {
            let mut guard = self.active.lock().await;
            let active = guard.as_mut().context("non connecté")?;
            let room = active.client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
            active.openings.insert(focusing.clone(), Arc::downgrade(&opening));
            room
        };
        // À part, pour aller jusqu'au bout même canal fermé ou attente dépassée, puis se
        // jeter : arrêtée en route, le SDK refuserait ce message jusqu'au redémarrage
        // (`EventFocusedCache`, matrix-sdk 0.20.1).
        let around = async {
            Self::reachable(&room, &target).await?;
            let around = tauri::async_runtime::spawn({
                let room = room.clone();
                async move { Self::timeline_around(&room, target).await }
            });
            let Ok(built) = tokio::time::timeout(FOCUS_PATIENCE, around).await else {
                bail!(outage::NO_ANSWER);
            };
            built.context("ouverture interrompue")?.map_err(|error| {
                let reason = if outage::timeline_down(&error) { outage::NO_ANSWER } else { "message introuvable" };
                error.context(reason)
            })
        };
        let built = around.await;
        let mut guard = self.active.lock().await;
        let active = guard.as_mut().context("non connecté")?;
        // Canal quitté, ou parti vers un autre message : un échec ne s'y dit pas non plus.
        if !active.end_opening(&focusing, &opening) {
            return Ok(());
        }
        let timeline = Arc::new(built?);
        // Qui écrit (#605) se suit toujours avec le canal : la timeline remplacée
        // passe son suivi à la timeline centrée.
        let typing = match active.timelines.remove(&key) {
            Some(old) => {
                old.task.abort();
                old.typing
            }
            None => Some(tauri::async_runtime::spawn(self.clone().typing_task(room.clone()))),
        };
        self.focused.lock().unwrap().insert(
            key.clone(),
            Focused { timeline: Arc::as_ptr(&timeline) as usize, focus: Focus { event_id, at_end: false } },
        );
        let task = tauri::async_runtime::spawn(self.clone().timeline_task(timeline.clone(), None));
        active.timelines.insert(key, TimelineHandle { timeline: timeline.clone(), task, typing, refresh: None });
        self.spawn_in_session(self.clone().load_names(timeline, None));
        Ok(())
    }

    /// Canal ouvert sur un message (#614) : charge la suite, vers le dernier
    /// message. Vrai quand la suite est entière ; la timeline reste centrée.
    pub async fn timeline_paginate_forward(self: Arc<Self>, room_id: String) -> Result<bool> {
        let timeline = self.timeline(&room_id, None).await?;
        let at_end = timeline.paginate_forwards(40).await.context("chargement des messages suivants")?;
        if at_end {
            let key = Self::key(&room_id, None);
            if let Some(focused) = self.focused.lock().unwrap().get_mut(&key) {
                focused.focus.at_end = true;
            }
            self.reemit(&room_id, None).await;
        }
        Ok(at_end)
    }

    /// La timeline de `key` est centrée sur un message (#614).
    fn is_focused(&self, key: &str) -> bool {
        self.focused.lock().unwrap().contains_key(key)
    }

    /// Ce que l'interface sait du message visé, si `timeline` est bien celle
    /// qui le montre.
    fn focus_of(&self, key: &str, timeline: &Arc<Timeline>) -> Option<Focus> {
        let focused = self.focused.lock().unwrap();
        focused.get(key).filter(|f| f.timeline == Arc::as_ptr(timeline) as usize).map(|f| f.focus.clone())
    }

    pub async fn timeline_paginate(self: Arc<Self>, room_id: String, thread_root: Option<String>) -> Result<bool> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        timeline.paginate_backwards(40).await.context("chargement de l'historique")
    }

    /// Un envoi, à son tour dans ce canal (`turns.rs`, #1631). Refusé si le compte a changé
    /// pendant l'attente : il ne part pas au nom d'un autre.
    fn in_turn<F: Future<Output = Result<()>> + Send>(
        self: Arc<Self>,
        room_id: &str,
        send: F,
    ) -> impl Future<Output = Result<()>> + Send + use<F> {
        let account = |this: &Self| this.me.lock().unwrap().as_ref().map(|me| me.user_id.clone());
        let (this, author) = (self.clone(), account(&self));
        self.turns.take(room_id, async move {
            if author.is_some() && account(&this) != author {
                bail!("session fermée avant l'envoi");
            }
            send.await
        })
    }

    /// Envoie un message tapé en Markdown, avec ses mentions (voir `compose`).
    /// `reply_to` : message cité (#603), comme une réponse de Tchap.
    pub fn send_message(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        body: String,
        mentions: Option<compose::OutgoingMentions>,
        link_previews: Vec<previews::OutgoingPreview>,
        reply_to: Option<String>,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        let (this, to) = (self.clone(), room_id.clone());
        self.in_turn(&to, async move {
            let timeline = this.timeline(&room_id, thread_root.as_deref()).await?;
            let thread = thread_root.clone();
            // Aperçus préparés par la zone de saisie (#16), au premier niveau du contenu.
            let mut extra = previews::outgoing(&link_previews, &body);
            if let Some(extra) = extra.as_mut() {
                let room = timeline.room();
                previews::attach_images(&room.client(), room.encryption_state().is_encrypted(), extra, &link_previews)
                    .await;
            }
            let content = compose::message_content(body, mentions)?;
            let content = match reply_to {
                // Le SDK pose `m.in_reply_to` et mentionne l'auteur cité, comme
                // Element. Dans un fil, la réponse y reste.
                Some(event_id) => {
                    let enforce_thread = match thread_root {
                        Some(_) => EnforceThread::Threaded(ReplyWithinThread::Yes),
                        None => EnforceThread::MaybeThreaded,
                    };
                    let reply =
                        Reply { event_id: EventId::parse(&event_id)?, enforce_thread, add_mentions: AddMentions::Yes };
                    {
                        let made = timeline.room().make_reply_event(content, reply);
                        tokio::time::timeout(REPLY_PATIENCE, made)
                            .await
                            .map_err(|_| {
                                anyhow!("le serveur n'a pas donné à temps le message cité. Réessayez dans un moment.")
                            })?
                            .context("réponse au message cité")?
                    }
                }
                None => content.with_relation(None),
            };
            sending::wake(timeline.room());
            timeline.send_with_extra_content(content.into(), extra).await.context("envoi du message")?;
            if let Some(root) = thread {
                this.wrote_in_thread(&room_id, &root);
            }
            Ok(())
        })
    }

    /// « /me » (#742) : une action à la troisième personne (`m.emote`), comme
    /// dans Element et Mattermost. En Markdown, sans mention ni aperçu.
    pub fn send_emote(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        body: String,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        let (this, to) = (self.clone(), room_id.clone());
        self.in_turn(&to, async move {
            let timeline = this.timeline(&room_id, thread_root.as_deref()).await?;
            let content = RoomMessageEventContent::new(MessageType::Emote(EmoteMessageEventContent::markdown(body)));
            sending::wake(timeline.room());
            timeline.send(content.into()).await.context("envoi du message")?;
            if let Some(root) = thread_root {
                this.wrote_in_thread(&room_id, &root);
            }
            Ok(())
        })
    }

    /// Transfère un message vers un autre salon (#616), comme Element : son
    /// contenu repart tel quel (texte, mise en forme, ou fichier sans nouvel
    /// envoi, mêmes informations de fichier). Sans relation ni `m.mentions` :
    /// ni fil, ni réponse, et personne n'est prévenu à nouveau. Un fichier
    /// chiffré porte sa clé : il ne part que vers un salon chiffré.
    pub fn forward_message(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        event_id: String,
        to_room_id: String,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        let (this, to) = (self.clone(), to_room_id.clone());
        self.in_turn(&to, async move {
            let timeline = this.timeline(&room_id, thread_root.as_deref()).await?;
            let item = timeline.item_by_event_id(&EventId::parse(&event_id)?).await.context("message introuvable")?;
            let message = item.content().as_message().context("ce message ne peut pas être transféré")?;
            // Le texte transféré n'a ni la citation de repli d'une réponse ni son HTML (`<mx-reply>`),
            // qui citent un autre message et son auteur ; il garde ses lignes citées tapées.
            let kind = match message.msgtype() {
                MessageType::Text(_) => "text",
                MessageType::Notice(_) => "notice",
                MessageType::Emote(_) => "emote",
                _ => "other",
            };
            let text = message_text(&item, message, kind, message.is_edited());
            let mut msgtype = message.msgtype().clone();
            if let MessageType::Text(content) = &mut msgtype {
                content.body = text;
                content.formatted.iter_mut().for_each(without_html_reply);
            } else if let MessageType::Notice(content) = &mut msgtype {
                content.body = text;
                content.formatted.iter_mut().for_each(without_html_reply);
            } else if let MessageType::Emote(content) = &mut msgtype {
                content.body = text;
                content.formatted.iter_mut().for_each(without_html_reply);
            }
            let client = this.client().await?;
            let target = client.get_room(&RoomId::parse(&to_room_id)?).context("canal introuvable")?;
            if encrypted_media(&msgtype) && !target.encryption_state().is_encrypted() {
                return Err(anyhow!(
                    "Ce fichier est chiffré\u{a0}: il ne peut être transféré que vers un canal chiffré, pour ne pas y laisser sa clé en clair."
                ));
            }
            sending::wake(&target);
            target.send_queue().send(RoomMessageEventContent::new(msgtype).into()).await.context("transfert du message")?;
            Ok(())
        })
    }

    /// Vote à un sondage (#627), ou change son vote : la réponse remplace la
    /// précédente, comme dans Tchap. Au format MSC3381, celui de Tchap et d'Element.
    pub async fn poll_vote(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        poll_id: String,
        answers: Vec<String>,
    ) -> Result<()> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        let content = UnstablePollResponseEventContent::new(answers, EventId::parse(&poll_id)?);
        sending::wake(timeline.room());
        timeline.send(content.into()).await.context("vote au sondage")?;
        Ok(())
    }

    /// Crée un sondage (#637), au format MSC3381 de Tchap et d'Element : une
    /// question, de 2 à 20 réponses, votes visibles tout de suite ou à la
    /// clôture, une ou plusieurs réponses possibles. Le texte de repli liste
    /// les réponses, pour les clients sans sondages.
    pub fn poll_create(
        self: Arc<Self>,
        room_id: String,
        question: String,
        answers: Vec<String>,
        disclosed: bool,
        max_selections: u64,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        let (this, to) = (self.clone(), room_id.clone());
        self.in_turn(&to, async move {
            let question = question.trim().to_owned();
            let answers: Vec<String> = answers.iter().map(|a| a.trim().to_owned()).filter(|a| !a.is_empty()).collect();
            if question.is_empty() {
                return Err(anyhow!("Le sondage n'a pas de question."));
            }
            // ruma accepte une seule réponse ; Tchap et Element en demandent deux.
            if answers.len() < 2 {
                return Err(anyhow!("Un sondage a de 2 à 20 réponses."));
            }
            let choices: Vec<UnstablePollAnswer> = answers
                .iter()
                .enumerate()
                .map(|(i, text)| UnstablePollAnswer::new(format!("reponse-{}", i + 1), text))
                .collect();
            let choices =
                UnstablePollAnswers::try_from(choices).map_err(|_| anyhow!("Un sondage a de 2 à 20 réponses."))?;
            let mut block = UnstablePollStartContentBlock::new(question.clone(), choices);
            block.kind = if disclosed { PollKind::Disclosed } else { PollKind::Undisclosed };
            // Déjà de 2 à 20 réponses : la borne haute ne passe pas sous la basse.
            block.max_selections = UInt::from(max_selections.clamp(1, answers.len() as u64) as u32);
            let listed: Vec<String> =
                answers.iter().enumerate().map(|(i, text)| format!("{}. {text}", i + 1)).collect();
            let content =
                NewUnstablePollStartEventContent::plain_text(format!("{question}\n{}", listed.join("\n")), block);
            let timeline = this.timeline(&room_id, None).await?;
            sending::wake(timeline.room());
            timeline.send(UnstablePollStartEventContent::New(content).into()).await.context("envoi du sondage")?;
            Ok(())
        })
    }

    /// Clôt son sondage (#637) : plus de vote, et les résultats deviennent
    /// visibles à tous, comme dans Tchap.
    pub async fn poll_end(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        poll_id: String,
    ) -> Result<()> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        let content = UnstablePollEndEventContent::new("Le sondage est terminé.", EventId::parse(&poll_id)?);
        sending::wake(timeline.room());
        timeline.send(content.into()).await.context("clôture du sondage")?;
        Ok(())
    }

    /// Fichiers d'un canal (#671) : les images, fichiers, vidéos et sons de son
    /// historique, fils compris, les plus récents d'abord. Le serveur ne voit pas
    /// les fichiers d'un salon chiffré : on remonte l'historique sur l'appareil,
    /// déchiffré par le SDK, une page par appel `more`, seulement quand le
    /// panneau le demande. Sans `more`, la liste déjà trouvée, avec les fichiers
    /// arrivés depuis.
    pub async fn room_files(self: Arc<Self>, room_id: String, more: bool) -> Result<RoomFiles> {
        let known = {
            let guard = self.active.lock().await;
            let active = guard.as_ref().context("non connecté")?;
            match active.files.get(&room_id) {
                Some(timeline) => Ok(timeline.clone()),
                None => {
                    let room = active.client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
                    Err((room, active.store_dir.clone()))
                }
            }
        };
        let timeline = match known {
            Ok(timeline) => timeline,
            Err((room, store_dir)) => {
                // Sans le verrou, comme `timeline_open` (#1549) : le serveur peut tarder.
                let focus = TimelineFocus::Live { hide_threaded_events: false };
                let built = room.timeline_builder().with_focus(focus).build().await.context("fichiers du canal")?;
                let mut guard = self.active.lock().await;
                // Pas dans une session ouverte entre-temps : elle a sa propre base.
                let active = guard.as_mut().filter(|active| active.store_dir == store_dir).context("non connecté")?;
                active.files.entry(room_id.clone()).or_insert_with(|| Arc::new(built)).clone()
            }
        };
        let mut at_start = more && timeline.paginate_backwards(FILES_PAGE).await.context("historique du canal")?;
        let items = timeline.items().await;
        let room = timeline.room();
        let own = room.own_user_id();
        let device_key = trust::own_key(&room.client()).await;
        let names = self.names.lock().unwrap();
        let avatars = self.avatars.lock().unwrap();
        let counts = self.thread_counts.lock().unwrap();
        let lost = self.replies_lost.lock().unwrap();
        let known = Known { names: &names, avatars: &avatars, lost: &lost, device_key: device_key.as_deref() };
        let mut files = Vec::new();
        let mut searched_since = None;
        for item in items.iter() {
            if let Some(VirtualTimelineItem::TimelineStart) = item.as_virtual() {
                at_start = true;
                continue;
            }
            let Some(event) = item.as_event() else { continue };
            let ts = u64::from(event.timestamp().0);
            searched_since = Some(searched_since.map_or(ts, |since: u64| since.min(ts)));
            let TimelineItemContent::MsgLike(msg) = event.content() else { continue };
            let MsgLikeKind::Message(message) = &msg.kind else { continue };
            if attachment_of(message.msgtype()).is_none() {
                continue;
            }
            let Some(mapped) = map_event(&item.unique_id().0, event, own, &known, &counts) else { continue };
            // L'antivirus doit connaître le fichier pour le montrer ou le télécharger.
            self.antivirus.remember(event);
            files.push(RoomFile { message: mapped, thread_root: msg.thread_root.as_ref().map(|id| id.to_string()) });
        }
        files.reverse();
        Ok(RoomFiles { room_id, files, at_start, searched_since })
    }

    pub async fn toggle_reaction(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        event_id: String,
        key: String,
    ) -> Result<()> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        sending::wake(timeline.room());
        timeline
            .toggle_reaction(&TimelineEventItemId::EventId(EventId::parse(&event_id)?), &key)
            .await
            .context("réaction impossible")?;
        Ok(())
    }

    /// Accusé de lecture du canal ou d'un de ses fils. Comme dans Element,
    /// chaque fil a le sien : lire le canal ne lit pas ses fils.
    pub async fn mark_read(self: Arc<Self>, room_id: String, thread_root: Option<String>) -> Result<()> {
        // Canal ouvert sur un ancien message (#614) : lire autour de lui ne lit
        // pas les derniers messages.
        let key = Self::key(&room_id, thread_root.as_deref());
        if self.focused.lock().unwrap().get(&key).is_some_and(|f| !f.focus.at_end) {
            return Ok(());
        }
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        let room = timeline.room();
        let Some(root) = thread_root else {
            // L'accusé va au dernier événement de la conversation principale.
            // Le SDK prenait le dernier de sa timeline, qui peut se rattacher
            // à un fil sans qu'il le sache (modification d'une réponse qu'il
            // n'a pas chargée, ou qu'il n'a pas déchiffrée). Synapse refuse
            // alors l'accusé (« is not related to thread main »), et le salon
            // garde ses non-lus et ses mentions (#505).
            let known = self.fetched_targets.lock().unwrap().len();
            let latest = receipts::latest_main_event(room, &self.fetched_targets).await;
            // Ce qui visait un événement inconnu vient d'être rangé : les
            // mentions de la liste se recomptent.
            if self.fetched_targets.lock().unwrap().len() != known {
                self.rooms_refresh.notify_one();
            }
            match latest {
                Some(latest) => timeline.send_single_receipt(ReceiptType::Read, latest).await,
                // Rien d'un autre dans la conversation principale : au SDK de voir.
                None => timeline.mark_as_read(ReceiptType::Read).await,
            }
            .context("accusé de lecture")?;
            // Salon marqué non lu à la main (#498) : le SDK n'enlève le drapeau
            // que s'il envoie un accusé, et il n'en envoie pas pour un message
            // déjà lu.
            room.set_unread_flag(false).await.context("drapeau «\u{a0}non lu\u{a0}» du salon")?;
            return Ok(());
        };
        // Fil : l'accusé va à son dernier événement, la modification de la
        // dernière réponse comprise (#505), ou à défaut à sa dernière réponse
        // (#488). Le SDK le posait sur le dernier message de la timeline du
        // fil, qui peut être la racine d'un fil encore sans réponse, ou une
        // réponse supprimée, détachée du fil. Synapse refuse alors l'accusé
        // (« is not related to thread »), et le fil, comme le salon, reste
        // non lu sur le serveur.
        let root = EventId::parse(&root)?;
        let client = room.client();
        let from_cache = match client.event_cache() {
            Some(event_cache) => match event_cache.thread(room.room_id(), &root).await {
                Ok((thread, _drop_handles)) => receipts::thread_receipt_targets(&thread, &root).await,
                Err(_) => Vec::new(),
            },
            None => Vec::new(),
        };
        let targets = if from_cache.is_empty() {
            timeline
                .items()
                .await
                .iter()
                .rev()
                .filter_map(|item| {
                    let event = item.as_event().filter(|event| !event.content().is_redacted())?;
                    let in_thread = extract_thread_root(event.original_json()?).is_some_and(|thread| thread == root);
                    in_thread.then(|| event.event_id().map(ToOwned::to_owned)).flatten()
                })
                .collect()
        } else {
            from_cache
        };
        let thread = matrix_sdk::ruma::events::receipt::ReceiptThread::Thread(root);
        let current = room
            .load_user_receipt(matrix_sdk::ruma::events::receipt::ReceiptType::Read, &thread, room.own_user_id())
            .await
            .ok()
            .flatten()
            .map(|(event_id, _)| event_id);
        // Une réponse supprimée peut rester intacte dans la vue du fil, que la
        // suppression n'a pas atteinte (#496). Synapse la sait détachée du fil
        // et refuse l'accusé (400, « is not related to thread ») : il se pose
        // alors sur la réponse d'avant. Pas plus loin que l'accusé déjà là.
        for target in targets.into_iter().take(THREAD_RECEIPT_TRIES) {
            if current.as_ref() == Some(&target) {
                return Ok(());
            }
            match room.send_single_receipt(ReceiptType::Read, thread.clone(), target).await {
                Ok(()) => return Ok(()),
                Err(e) if e.as_client_api_error().is_some_and(|api| api.status_code.as_u16() == 400) => {
                    tracing::warn!("accusé du fil refusé, reposé sur l'événement d'avant : {e}");
                }
                Err(e) => return Err(anyhow::Error::from(e).context("accusé de lecture")),
            }
        }
        Ok(())
    }
}

/// Événements du fil essayés pour son accusé de lecture, quand Synapse
/// refuse le dernier (#496).
const THREAD_RECEIPT_TRIES: usize = 5;

/// La dernière position lue (m.fully_read) avance jusqu'au dernier message.
async fn advance_read_marker(timeline: &Timeline) {
    // Marqué non lu à la main (#498) : la position avancerait, et le SDK
    // enlèverait le drapeau avec elle. Elle avancera à la prochaine lecture.
    if timeline.room().is_marked_unread() {
        return;
    }
    if let Err(e) = timeline.mark_as_read(ReceiptType::FullyRead).await {
        tracing::warn!("dernière position lue non enregistrée : {e:#}");
    }
}

/// Applique aussi les changements qui suivent de près (40 ms) : une rafale ne
/// donne qu'un envoi à l'interface. `false` : la timeline s'est arrêtée.
async fn settle<S>(stream: &mut Pin<&mut S>, items: &mut Vector<Arc<TimelineItem>>) -> bool
where
    S: Stream<Item = Vec<VectorDiff<Arc<TimelineItem>>>>,
{
    let pause = tokio::time::sleep(Duration::from_millis(40));
    pin_mut!(pause);
    loop {
        tokio::select! {
            _ = &mut pause => return true,
            more = stream.next() => match more {
                Some(diffs) => for diff in diffs { diff.apply(items); },
                None => return false,
            },
        }
    }
}

/// Ce que la tâche des épinglés attend (#1382) : le flux du SDK, le canal rouvert ou ses droits
/// changés (#1662), la réponse du serveur.
enum PinsEvent {
    Diffs(Vec<VectorDiff<Arc<TimelineItem>>>),
    Refresh,
    Answer(PinsAnswer),
}

/// La question posée au serveur (#1382) : sa réponse à venir, et sa note « posée ».
struct Question {
    service: Arc<MatrixService>,
    room_id: String,
    answer: Pin<Box<dyn Future<Output = PinsAnswer> + Send>>,
}

impl Question {
    fn new(service: Arc<MatrixService>, timeline: Arc<Timeline>) -> Self {
        Self {
            service: service.clone(),
            room_id: timeline.room().room_id().to_string(),
            answer: Box::pin(service.ask_pins(timeline)),
        }
    }
}

/// Interrompue — canal refermé, déconnexion —, la question efface sa note « posée » avec elle :
/// sinon le canal rouvert ne redemanderait plus jamais. Répondue, la note a déjà été remplacée.
impl Drop for Question {
    fn drop(&mut self) {
        let mut answers = self.service.pins_answers.lock().unwrap();
        if matches!(answers.get(&self.room_id), Some(PinsAnswer::Asked)) {
            answers.remove(&self.room_id);
        }
    }
}

/// La réponse du serveur à « qu'a-t-on épinglé ? », pour un salon dont l'état ne le dit pas (#1382).
#[derive(Clone, Debug)]
enum PinsAnswer {
    /// Posée, la réponse n'est pas venue.
    Asked,
    /// Rien n'a jamais été épinglé.
    Nothing,
    /// Ces messages-là.
    Events(Vec<OwnedEventId>),
    /// Le serveur n'a pas répondu : on ne sait pas, et on ne redemande pas de la session.
    Unanswered,
}

/// Ce que le serveur dit d'épinglé dans un salon, en deux essais au plus (#1382) : facultative,
/// contrairement à la relance par défaut du SDK, qui insiste 15 min sur une erreur 5xx (#1544).
/// `None` : rien ne l'a jamais été (`M_NOT_FOUND`, une réponse ordinaire) ; un 404 qui n'est
/// pas du Matrix reste un échec (#735).
async fn pinned_by_server(room: &Room) -> std::result::Result<Option<Vec<OwnedEventId>>, matrix_sdk::Error> {
    let client = room.client();
    let request = get_state_event_for_key::v3::Request::new(
        room.room_id().to_owned(),
        StateEventType::RoomPinnedEvents,
        String::new(),
    );
    let response = client.send(request).with_request_config(client.request_config().retry_limit(2)).await;
    match response {
        Ok(response) => {
            Ok(Some(response.into_content().deserialize_as_unchecked::<RoomPinnedEventsEventContent>()?.pinned))
        }
        Err(error)
            if matches!(error.client_api_error_kind(), Some(matrix_sdk::ruma::api::error::ErrorKind::NotFound)) =>
        {
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

/// Les messages épinglés que le salon connaît : ceux de son état. Sans état
/// d'épinglage — pas encore arrivé, ou rien d'épinglé jamais —, ce que le
/// serveur en dit, et rien sinon. Pour qui veut écrire la liste : les envois
/// à l'interface n'attendent pas (`send_pins`).
async fn known_pins(room: &Room) -> Result<Vec<OwnedEventId>> {
    match room.pinned_event_ids() {
        Some(ids) => Ok(ids),
        None => Ok(room.load_pinned_events().await.context("lecture des messages épinglés")?.unwrap_or_default()),
    }
}

/// Change la liste des messages épinglés, en un seul événement d'état, puis
/// attend que la synchronisation la rapporte (5 s au plus) : le changement
/// suivant part de la bonne liste.
async fn update_pins(room: &Room, change: impl FnOnce(&mut Vec<OwnedEventId>)) -> Result<()> {
    let mut pinned = known_pins(room).await?;
    let before = pinned.clone();
    change(&mut pinned);
    if pinned == before {
        return Ok(());
    }
    room.send_state_event(RoomPinnedEventsEventContent::new(pinned.clone())).await?;
    for _ in 0..SETTLE_STEPS {
        if room.pinned_event_ids().as_ref() == Some(&pinned) {
            break;
        }
        tokio::time::sleep(SETTLE_PAUSE).await;
    }
    Ok(())
}

/// Texte placé dans du HTML, en contenu ou en valeur d'attribut entre guillemets.
fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Compte ou adresse du serveur des externes de Tchap (même règle que le client
/// web, `TchapUtils.isExternalHomeserver`).
fn is_external_server(server: &str) -> bool {
    server.split('.').any(|label| ["externe", "ext01", "e"].iter().any(|ext| label.eq_ignore_ascii_case(ext)))
}

/// Rôle Tchap d'après le niveau de pouvoir : 100 administrateur, 50 modérateur.
fn role_of(level: UserPowerLevel) -> &'static str {
    match level {
        UserPowerLevel::Int(n) => match i64::from(n) {
            100.. => "admin",
            50.. => "moderator",
            _ => "member",
        },
        // Créateur du salon (versions de salon récentes) : pouvoir illimité.
        _ => "admin",
    }
}

fn role_rank(role: &str) -> u8 {
    match role {
        "admin" => 0,
        "moderator" => 1,
        _ => 2,
    }
}

/// Adresses possibles derrière la partie locale d'un identifiant Tchap : chaque
/// tiret suivi d'un nom de domaine peut être l'« @ » de l'adresse
/// (`jean-pierre.dupont-seine-saint-denis.gouv.fr` en donne plusieurs).
fn email_candidates(localpart: &str) -> Vec<String> {
    localpart
        .match_indices('-')
        .map(|(at, _)| (&localpart[..at], &localpart[at + 1..]))
        .filter(|(local, domain)| {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with(['.', '-'])
                && !domain.ends_with(['.', '-'])
                && !domain.contains("..")
        })
        .map(|(local, domain)| format!("{local}@{domain}"))
        .collect()
}

fn looks_like_email(term: &str) -> bool {
    term.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && domain.contains('.') && !local.contains([' ', ':']) && !domain.contains(['@', ':', ' '])
    })
}

/// Conversation directe à deux avec cette personne, comme Element
/// (`findDMForUser`) : rejointe, notée directe avec elle seule, où elle est
/// présente ou invitée ; la plus récente s'il y en a plusieurs. Un salon dont
/// les effectifs ne sont pas encore connus (0) compte aussi.
fn find_direct(client: &Client, user: &UserId) -> Option<Room> {
    client
        .get_dm_rooms(user)
        .filter(|room| matches!(room.active_members_count(), 0 | 2))
        .max_by_key(|room| room.recency_stamp())
}

/// Conversation à plusieurs avec exactement ces personnes (#1777) : notée directe avec elles toutes,
/// et sans départ ni arrivée depuis. Effectifs inconnus et choix entre plusieurs : comme `find_direct`.
fn find_group(client: &Client, users: &HashSet<String>) -> Option<Room> {
    client
        .joined_rooms()
        .into_iter()
        .filter(|room| {
            let targets = room.direct_targets();
            let count = room.active_members_count();
            users.len() > 1
                && targets.len() == users.len()
                && targets.iter().all(|target| users.contains(target.as_str()))
                && (count == 0 || count == users.len() as u64 + 1)
        })
        .max_by_key(|room| room.recency_stamp())
}

/// Règle d'accès Tchap d'un salon d'après sa copie locale, que la
/// synchronisation tient à jour ; `None` si le SDK ne l'a pas encore reçue.
async fn local_access_rule(room: &Room) -> Option<AccessRule> {
    use matrix_sdk::deserialized_responses::RawAnySyncOrStrippedState;
    let content = match room.get_state_event(StateEventType::from(ACCESS_RULES_EVENT), "").await.ok()?? {
        RawAnySyncOrStrippedState::Sync(raw) => raw.get_field::<serde_json::Value>("content"),
        RawAnySyncOrStrippedState::Stripped(raw) => raw.get_field::<serde_json::Value>("content"),
    }
    .ok()??;
    Some(AccessRule::of(Some(&content)))
}

/// Le compte a une sauvegarde des clés sur le serveur. Une question restée sans
/// réponse compte pour non.
async fn backup_on_server(client: &Client) -> bool {
    client.encryption().backups().exists_on_server().await.unwrap_or(false)
}

/// Attend la première réponse du serveur à la synchronisation de la liste des
/// salons ; faux si la synchronisation s'arrête avant.
async fn first_sync(sync: &SyncService) -> bool {
    let synced = |state: &RoomListState| {
        !matches!(state, RoomListState::Init | RoomListState::Error { .. } | RoomListState::Terminated { .. })
    };
    let mut states = sync.room_list_service().state();
    if synced(&states.get()) {
        return true;
    }
    // L'état de la liste ne change qu'après une réponse du serveur.
    while let Some(state) = states.next().await {
        if synced(&state) {
            return true;
        }
    }
    false
}

/// Contenu de la règle d'accès Tchap d'un salon (`im.vector.room.access_rules`).
async fn access_rules_content(client: &Client, room_id: &RoomId) -> Option<serde_json::Value> {
    access_rules_state(client, room_id).await.ok().flatten()
}

/// La même, en distinguant le salon qui n'a pas cet événement (`Ok(None)` : le
/// serveur Matrix répond `M_NOT_FOUND`, une réponse ordinaire) de la lecture
/// qui échoue (#735). Un 404 qui n'est pas du Matrix, comme la page d'un
/// pare-feu, est un échec : le garder ferait passer le salon pour « sans
/// règle », pour toujours.
async fn access_rules_state(
    client: &Client,
    room_id: &RoomId,
) -> std::result::Result<Option<serde_json::Value>, matrix_sdk::HttpError> {
    let request = get_state_event_for_key::v3::Request::new(
        room_id.to_owned(),
        StateEventType::from(ACCESS_RULES_EVENT),
        String::new(),
    );
    match client.send(request).await {
        Ok(response) => Ok(serde_json::from_str(response.event_or_content.get()).ok()),
        Err(e) if matches!(e.client_api_error_kind(), Some(matrix_sdk::ruma::api::error::ErrorKind::NotFound)) => {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Appel au serveur d'identité de Tchap (API v2), avec le client HTTP du SDK.
async fn identity_call(
    client: &Client,
    path: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let url = format!("https://{IDENTITY_SERVER}/_matrix/identity/v2{path}");
    let http = client.http_client().raw();
    let mut request = if body.is_some() { http.post(&url) } else { http.get(&url) };
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(body) = body {
        request = request.header("Content-Type", "application/json").body(body.to_string());
    }
    let response = request.send().await.context("serveur d'identité de Tchap injoignable")?;
    let status = response.status();
    let text = response.text().await.context("réponse du serveur d'identité")?;
    if !status.is_success() {
        let reason = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned));
        return Err(match reason {
            Some(reason) => anyhow!("le serveur d'identité de Tchap a refusé la demande ({status})\u{a0}: {reason}"),
            None => anyhow!("le serveur d'identité de Tchap a refusé la demande ({status})"),
        });
    }
    serde_json::from_str(&text).context("réponse illisible du serveur d'identité")
}

/// Serveur Tchap d'une adresse e-mail (service public `info` de Tchap) : celui
/// des externes quand l'adresse n'appartient à aucune administration.
async fn email_server(client: &Client, email: &str) -> Result<String> {
    let mut url = client.homeserver().join("_matrix/identity/api/v1/info")?;
    url.query_pairs_mut().append_pair("medium", "email").append_pair("address", email);
    let response = client.http_client().raw().get(url).send().await.context("serveur Tchap injoignable")?;
    let text = response.error_for_status().context("serveur Tchap")?.text().await?;
    let value: serde_json::Value = serde_json::from_str(&text).context("réponse illisible du serveur Tchap")?;
    value.get("hs").and_then(|h| h.as_str()).map(str::to_owned).context("aucun serveur Tchap pour cette adresse")
}

/// Le serveur a fermé la session, ou ne la connaît déjà plus. Il a quelques secondes
/// pour répondre : en panne, le SDK insisterait un quart d'heure (#1608).
async fn server_told(client: &Client) -> bool {
    match tokio::time::timeout(LOGOUT_LIMIT, client.logout()).await {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            tracing::warn!("déconnexion refusée par le serveur : {error}");
            matches!(error.client_api_error_kind(), Some(matrix_sdk::ruma::api::error::ErrorKind::UnknownToken { .. }))
        }
        Err(_) => {
            tracing::warn!("déconnexion sans réponse du serveur après {LOGOUT_LIMIT:?}");
            false
        }
    }
}

/// Niveaux de pouvoir d'un salon, tels que la synchro les a reçus. Sans eux,
/// aucune action d'administration n'est proposée : la cause va au journal.
async fn room_levels(room: &Room) -> Option<RoomPowerLevels> {
    match room.power_levels().await {
        Ok(levels) => Some(levels),
        Err(error) => {
            tracing::warn!("droits illisibles dans {} : {error}", room.room_id());
            None
        }
    }
}

fn notify_mode(mode: RoomNotificationMode) -> NotifyMode {
    match mode {
        RoomNotificationMode::AllMessages => NotifyMode::All,
        RoomNotificationMode::MentionsAndKeywordsOnly => NotifyMode::Mentions,
        RoomNotificationMode::Mute => NotifyMode::Mute,
    }
}

fn room_notification_mode(mode: NotifyMode) -> RoomNotificationMode {
    match mode {
        NotifyMode::All => RoomNotificationMode::AllMessages,
        NotifyMode::Mentions => RoomNotificationMode::MentionsAndKeywordsOnly,
        NotifyMode::Mute => RoomNotificationMode::Mute,
    }
}

/// L'utilisateur peut-il ranger un canal dans cet espace (droit d'y envoyer
/// `m.space.child`) ? Sur Tchap, seuls les administrateurs le peuvent par défaut.
/// Droits pas encore connus : on laisse essayer, le serveur tranchera.
async fn can_add_channels(client: &Client, space_id: &RoomId) -> bool {
    let (Some(space), Some(me)) = (client.get_room(space_id), client.user_id()) else {
        return true;
    };
    match space.power_levels().await {
        Ok(levels) => levels.user_can_send_state(me, StateEventType::SpaceChild),
        Err(_) => true,
    }
}

/// Version de salon à demander pour un canal ouvert aux membres d'une équipe
/// (règle d'entrée « restricted », versions 8 et suivantes). `None` : la version
/// par défaut du serveur convient.
async fn restricted_room_version(client: &Client) -> Result<Option<RoomVersionId>> {
    let versions = client
        .send(get_capabilities::v3::Request::new())
        .await
        .context("lecture des capacités du serveur")?
        .capabilities
        .room_versions;
    let supports_restricted = |v: &RoomVersionId| v.as_str().parse::<u32>().is_ok_and(|n| n >= 8);
    if supports_restricted(&versions.default) {
        return Ok(None);
    }
    [RoomVersionId::V10, RoomVersionId::V9, RoomVersionId::V8]
        .into_iter()
        .find(|v| versions.available.contains_key(v))
        .map(Some)
        .context("ce serveur ne permet pas d'ouvrir un canal aux membres d'une équipe")
}

/// Une comparaison d'emojis ne vérifie quelque chose que si l'un des deux appareils l'est
/// déjà : lui seul peut signer l'autre.
async fn one_side_verified(client: &Client, other: &DeviceId) -> bool {
    let encryption = client.encryption();
    if encryption.verification_state().get() == VerificationState::Verified {
        return true;
    }
    let Some(me) = client.user_id() else { return false };
    // La liste des appareils peut dater (#1138). Serveur muet : celle d'ici répond.
    let _ = tokio::time::timeout(VERIFICATION_KNOWN, encryption.request_user_identity(me)).await;
    encryption.get_device(me, other).await.ok().flatten().is_some_and(|device| device.is_cross_signed_by_owner())
}

/// Raison d'annulation d'une vérification, en clair.
fn cancel_reason(info: &CancelInfo) -> String {
    match info.cancel_code() {
        CancelCode::User if info.cancelled_by_us() => "Vérification annulée.".into(),
        CancelCode::User => "Vérification refusée sur l'autre appareil.".into(),
        CancelCode::Timeout => "Délai dépassé\u{a0}: l'autre appareil n'a pas répondu à temps.".into(),
        CancelCode::MismatchedSas => {
            "Les emojis ne correspondaient pas\u{a0}: par sécurité, la vérification est annulée.".into()
        }
        CancelCode::Accepted => "La demande a été prise en charge par un autre de vos appareils.".into(),
        _ => format!("La vérification a échoué ({}).", info.reason()),
    }
}

fn device_name() -> String {
    let os = match std::env::consts::OS {
        "macos" => "Mac",
        "windows" => "Windows",
        "linux" => "Linux",
        "ios" => "iOS",
        "android" => "Android",
        other => other,
    };
    format!("Alpaga ({os})")
}

fn localpart(user_id: &str) -> String {
    user_id.trim_start_matches('@').split(':').next().unwrap_or(user_id).to_owned()
}

/// Lien qui ouvre une conversation avec ce compte : le client web Tchap pour
/// un compte Tchap (comme sa signature mail), matrix.to ailleurs.
fn permalink_for(user_id: &UserId) -> String {
    if user_id.server_name().as_str().ends_with(".tchap.gouv.fr") {
        format!("https://tchap.gouv.fr/#/user/{user_id}")
    } else {
        format!("https://matrix.to/#/{user_id}")
    }
}

/// Contenu de la donnée de compte « liste rouge » : `{"hide_profile": true}`.
fn hides_profile(json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|content| content.get("hide_profile")?.as_bool())
        .unwrap_or(false)
}

/// Un nom venu d'un autre compte, isolé du texte d'Alpaga qui l'entoure (#359) :
/// écrit de droite à gauche, ou chargé de caractères de contrôle du sens
/// d'écriture, il ne déplace pas « a rejoint le canal » ni les messages d'état
/// voisins. Ses propres contrôles sont retirés d'abord, comme dans les
/// notifications (#334) : un U+2069 caché dans le nom fermerait l'isolat trop
/// tôt. L'isolat (U+2068 à U+2069) prend le sens de sa première lettre.
fn isolated(name: &str) -> String {
    format!("\u{2068}{}\u{2069}", notifications::without_direction_controls(name))
}

/// Messages remontés à chaque « Chercher plus loin » du panneau « Fichiers » (#671).
const FILES_PAGE: u16 = 200;

/// Fichier chiffré de bout en bout : son contenu porte la clé pour le lire (#616).
fn encrypted_media(msgtype: &MessageType) -> bool {
    let source = match msgtype {
        MessageType::Image(content) => &content.source,
        MessageType::File(content) => &content.source,
        MessageType::Video(content) => &content.source,
        MessageType::Audio(content) => &content.source,
        _ => return false,
    };
    matches!(source, MediaSource::Encrypted(_))
}

/// Nom lisible tiré d'un identifiant Tchap, en attendant le vrai nom :
/// `@prenom.nom-domaine.gouv.fr:serveur` donne « Prenom Nom ». L'identifiant
/// Tchap reprend l'adresse e-mail, `@` remplacé par `-`.
fn fallback_name(user_id: &str) -> String {
    let local = localpart(user_id);
    let person = match local.rsplit_once('-') {
        Some((person, domain)) if domain.contains('.') && !person.is_empty() => person,
        _ => return local,
    };
    let capitalize = |word: &str| {
        let mut chars = word.chars();
        chars.next().map(|first| first.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
    };
    person
        .split('.')
        .filter(|word| !word.is_empty())
        .map(|word| word.split('-').map(capitalize).collect::<Vec<_>>().join("-"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Nom d'une personne : fiche de membre connue du SDK, sinon nom déjà vu,
/// sinon nom tiré de l'identifiant.
fn profile_name(profile: &TimelineDetails<Profile>, user: &UserId, names: &HashMap<String, String>) -> String {
    match profile {
        TimelineDetails::Ready(p) => p.display_name.clone(),
        _ => None,
    }
    .filter(|name| notifications::readable(name))
    .or_else(|| names.get(user.as_str()).cloned())
    .unwrap_or_else(|| fallback_name(user.as_str()))
}

/// Nom d'une personne qu'on peut lire : le sien, s'il a un caractère visible
/// ([`notifications::readable`]) ; sinon celui tiré de son identifiant ;
/// sinon l'identifiant entier. Un nom fait seulement de caractères de
/// contrôle du sens d'écriture ne cache pas ainsi qui écrit (#334).
pub(crate) fn person_name(name: Option<&str>, user_id: &str) -> String {
    [name.map(str::to_owned), Some(fallback_name(user_id))]
        .into_iter()
        .flatten()
        .find(|name| notifications::readable(name))
        .unwrap_or_else(|| user_id.to_owned())
}

/// Le nom du compte que la base locale connaît : celui de ses salons.
async fn stored_name(client: &Client) -> Option<String> {
    let me = client.user_id()?;
    // Un compte sans nom n'en a dans aucun salon : inutile de tous les lire.
    for room in client.joined_rooms().iter().take(20) {
        let member = room.get_member_no_sync(me).await.ok().flatten();
        if let Some(name) = member.as_ref().and_then(|member| member.display_name()) {
            return Some(name.to_owned());
        }
    }
    None
}

/// Ce que le serveur répond d'un champ du profil : sa valeur, ou rien s'il n'est pas
/// rempli, ce que le serveur dit par un 404. `None` : pas de réponse, à redemander.
fn profile_answer<T>(result: matrix_sdk::Result<Option<T>>) -> Option<Option<T>> {
    match result {
        Ok(value) => Some(value),
        Err(e) if e.as_client_api_error().is_some_and(|api| api.status_code.as_u16() == 404) => Some(None),
        Err(_) => None,
    }
}

/// Nombre de réponses que le serveur joint à la racine d'un fil.
fn bundled_thread_count<T>(raw: &Raw<T>) -> Option<u32> {
    let unsigned: serde_json::Value = raw.get_field("unsigned").ok().flatten()?;
    u32::try_from(unsigned.pointer("/m.relations/m.thread/count")?.as_u64()?).ok()
}

/// Corps HTML d'un message mis en forme ; rien pour un autre format ou un corps vide.
fn html_body(formatted: &FormattedBody) -> Option<String> {
    (formatted.format == MessageFormat::Html && !formatted.body.trim().is_empty()).then(|| formatted.body.clone())
}

/// Pièce jointe d'un message : le nom, la taille, le type et les dimensions
/// que l'envoyeur a donnés.
fn attachment_of(msgtype: &MessageType) -> Option<Attachment> {
    let (name, size, mimetype, width, height) = match msgtype {
        MessageType::Image(content) => {
            let info = content.info.as_deref();
            let size = info.and_then(|info| info.size);
            let mimetype = info.and_then(|info| info.mimetype.clone());
            (content.filename(), size, mimetype, info.and_then(|info| info.width), info.and_then(|info| info.height))
        }
        MessageType::Video(content) => {
            let info = content.info.as_deref();
            let size = info.and_then(|info| info.size);
            let mimetype = info.and_then(|info| info.mimetype.clone());
            (content.filename(), size, mimetype, info.and_then(|info| info.width), info.and_then(|info| info.height))
        }
        MessageType::File(content) => {
            let info = content.info.as_deref();
            (
                content.filename(),
                info.and_then(|info| info.size),
                info.and_then(|info| info.mimetype.clone()),
                None,
                None,
            )
        }
        MessageType::Audio(content) => {
            let info = content.info.as_deref();
            (
                content.filename(),
                info.and_then(|info| info.size),
                info.and_then(|info| info.mimetype.clone()),
                None,
                None,
            )
        }
        _ => return None,
    };
    Some(Attachment {
        name: name.to_owned(),
        size: size.map(u64::from),
        mimetype,
        width: width.map(u64::from),
        height: height.map(u64::from),
    })
}

/// Personnes à montrer pour une réaction, de la première à la dernière à
/// avoir réagi : le SDK les garde dans l'ordre d'arrivée, qui n'est pas
/// toujours celui des réactions (écho local, historique chargé ensuite).
fn reaction_senders<'a>(
    senders: impl IntoIterator<Item = (&'a OwnedUserId, &'a ReactionInfo)>,
) -> impl Iterator<Item = &'a OwnedUserId> {
    let mut senders: Vec<_> = senders.into_iter().collect();
    senders.sort_by_key(|(_, info)| info.timestamp);
    senders.into_iter().take(REACTION_SENDERS_SHOWN).map(|(user, _)| user)
}

/// Noms et avatars déjà connus, pour les personnes dont le SDK n'a pas la fiche.
struct Known<'a> {
    names: &'a HashMap<String, String>,
    avatars: &'a HashMap<String, String>,
    /// Réponses dont le message cité ne sera pas trouvé.
    lost: &'a HashSet<OwnedEventId>,
    /// La clé de cet appareil : un message qu'il a chiffré n'est pas à signaler (#1730).
    device_key: Option<&'a str>,
}

/// Traduit un élément de timeline du SDK en message pour l'interface.
/// `thread_counts` : nombres de réponses d'après le serveur (racine → nombre).
fn map_event(
    id: &str,
    event: &EventTimelineItem,
    own: &UserId,
    known: &Known,
    thread_counts: &HashMap<String, u32>,
) -> Option<Message> {
    let names = known.names;
    let mut thread = None;
    let mut edited = false;
    let mut html = None;
    let mut attachment = None;
    let mut link_previews = Vec::new();
    let mut reply_to = None;
    let mut poll = None;
    let mut location = None;
    let (kind, body): (&'static str, String) = match event.content() {
        TimelineItemContent::MsgLike(msg) => {
            reply_to = msg.in_reply_to.as_ref().map(|reply| {
                let lost = event.event_id().is_some_and(|id| known.lost.contains(id));
                quoted(reply, names, lost)
            });
            // Le plus grand des trois comptes : celui du SDK (réponses vues
            // passer), celui du serveur demandé à l'ouverture, celui joint à
            // la racine quand elle a été chargée.
            let summary = msg.thread_summary.as_ref();
            let server = event.event_id().and_then(|id| thread_counts.get(id.as_str()).copied());
            let bundled = summary.and_then(|_| event.original_json()).and_then(bundled_thread_count);
            let count = [summary.map(|s| s.num_replies), server, bundled].into_iter().flatten().max().unwrap_or(0);
            if count > 0 {
                let latest = summary.and_then(|summary| match &summary.latest_event {
                    TimelineDetails::Ready(latest) => Some(latest),
                    _ => None,
                });
                thread = Some(ThreadInfo {
                    count,
                    latest_ts: latest.map(|e| u64::from(e.timestamp.0)),
                    latest_sender: latest.map(|e| profile_name(&e.sender_profile, &e.sender, names)),
                });
            }
            match &msg.kind {
                MsgLikeKind::Message(message) => {
                    edited = message.is_edited();
                    let formatted = match message.msgtype() {
                        MessageType::Text(content) => content.formatted.as_ref(),
                        MessageType::Notice(content) => content.formatted.as_ref(),
                        MessageType::Emote(content) => content.formatted.as_ref(),
                        // Légende d'une pièce jointe, mise en forme.
                        MessageType::Image(content) => content.caption().and(content.formatted.as_ref()),
                        MessageType::File(content) => content.caption().and(content.formatted.as_ref()),
                        MessageType::Video(content) => content.caption().and(content.formatted.as_ref()),
                        MessageType::Audio(content) => content.caption().and(content.formatted.as_ref()),
                        _ => None,
                    };
                    html = formatted.and_then(html_body);
                    attachment = attachment_of(message.msgtype());
                    // Aperçus joints par l'expéditeur (#16), lus dans le contenu brut.
                    if let Some(content) = event
                        .original_json()
                        .and_then(|raw| raw.get_field::<serde_json::Value>("content").ok().flatten())
                    {
                        link_previews = previews::link_previews(&content, message.body());
                    }
                    let kind = match message.msgtype() {
                        MessageType::Notice(_) => "notice",
                        MessageType::Emote(_) => "emote",
                        MessageType::Image(_) => "image",
                        MessageType::File(_) => "file",
                        MessageType::Video(_) => "video",
                        MessageType::Audio(_) => "audio",
                        // Position partagée (#782) : texte ordinaire si son adresse est illisible.
                        MessageType::Location(content) => {
                            location = Location::from_geo_uri(&content.geo_uri);
                            if location.is_some() { "location" } else { "text" }
                        }
                        _ => "text",
                    };
                    (kind, message_text(event, message, kind, edited))
                }
                MsgLikeKind::Redacted => ("redacted", "Message supprimé".to_owned()),
                MsgLikeKind::UnableToDecrypt(_) => {
                    ("utd", "Message chiffré\u{a0}: la clé n’est pas encore disponible sur cet appareil.".to_owned())
                }
                MsgLikeKind::Sticker(_) => ("other", "Autocollant".to_owned()),
                MsgLikeKind::Poll(state) => {
                    let found = poll_of(state, own);
                    let question = found.question.clone();
                    poll = Some(found);
                    ("poll", question)
                }
                _ => return None,
            }
        }
        TimelineItemContent::MembershipChange(change) => {
            // Un nom vide, ou fait seulement de contrôles du sens d'écriture, ne dit
            // pas qui : celui des membres, ou celui tiré de l'identifiant, le remplace.
            let readable = |name: &String| notifications::readable(name);
            let who = change
                .display_name()
                .filter(readable)
                .or_else(|| names.get(change.user_id().as_str()).cloned().filter(readable))
                .unwrap_or_else(|| fallback_name(change.user_id().as_str()));
            let what = match change.change()? {
                MembershipChange::Joined | MembershipChange::InvitationAccepted => "a rejoint le canal",
                MembershipChange::Left => "a quitté le canal",
                MembershipChange::Invited => "a été invité",
                MembershipChange::Kicked => "a été retiré du canal",
                MembershipChange::Banned | MembershipChange::KickedAndBanned => "a été banni",
                _ => return None,
            };
            ("membership", format!("{} {what}", isolated(&who)))
        }
        _ => return None,
    };
    let send_state = match event.send_state() {
        Some(EventSendState::NotSentYet { .. }) => Some("sending"),
        Some(EventSendState::SendingFailed { .. }) => Some("failed"),
        _ => None,
    };
    // Lecteurs arrêtés ici, les plus récents d'abord. L'auteur a forcément lu
    // son message : on ne l'affiche pas, ni soi-même.
    let mut receipts: Vec<_> = event
        .read_receipts()
        .iter()
        .filter(|(user, _)| user.as_str() != own.as_str() && user.as_str() != event.sender().as_str())
        .collect();
    receipts.sort_by_key(|(_, receipt)| std::cmp::Reverse(receipt.ts));
    let readers_count = receipts.len();
    let readers = receipts
        .into_iter()
        .take(READERS_SHOWN)
        .map(|(user, _)| Reader {
            user_id: user.to_string(),
            name: names.get(user.as_str()).cloned().unwrap_or_else(|| fallback_name(user.as_str())),
            avatar: known.avatars.get(user.as_str()).cloned(),
        })
        .collect();
    Some(Message {
        id: id.to_owned(),
        event_id: event.event_id().map(|e| e.to_string()),
        sender: event.sender().to_string(),
        sender_name: profile_name(event.sender_profile(), event.sender(), names),
        sender_avatar: match event.sender_profile() {
            TimelineDetails::Ready(profile) => profile.avatar_url.as_ref().map(|url| url.to_string()),
            _ => None,
        }
        .or_else(|| known.avatars.get(event.sender().as_str()).cloned()),
        ts: u64::from(event.timestamp().0),
        body,
        html,
        kind,
        attachment,
        link_previews,
        own: event.is_own(),
        highlighted: event.is_highlighted(),
        edited,
        reactions: event
            .reactions()
            .iter()
            .map(|(key, senders)| Reaction {
                key: key.clone(),
                count: senders.len(),
                mine: senders.contains_key(own),
                senders: reaction_senders(senders)
                    .map(|user| ReactionSender {
                        user_id: user.to_string(),
                        name: names.get(user.as_str()).cloned().unwrap_or_else(|| fallback_name(user.as_str())),
                        avatar: known.avatars.get(user.as_str()).cloned(),
                    })
                    .collect(),
            })
            .collect(),
        thread,
        send_state,
        readers,
        readers_count,
        reply_to,
        poll,
        location,
        device_warning: trust::warning(event, known.device_key).filter(|_| kind != "redacted"),
    })
}

/// Un sondage et ses votes (#627) : ceux que le SDK a vus passer, un par
/// personne, comme les compte Element.
fn poll_of(state: &PollState, own: &UserId) -> Poll {
    let results = state.results();
    let mut voters = std::collections::HashSet::new();
    for users in results.votes.values() {
        voters.extend(users.iter().map(|user| user.as_str()));
    }
    let answers = results
        .answers
        .iter()
        .map(|answer| {
            let users = results.votes.get(&answer.id);
            PollAnswer {
                id: answer.id.clone(),
                text: answer.text.clone(),
                votes: users.map_or(0, Vec::len),
                mine: users.is_some_and(|users| users.iter().any(|user| user.as_str() == own.as_str())),
            }
        })
        .collect();
    Poll {
        question: results.question.clone(),
        disclosed: results.kind == PollKind::Disclosed,
        max_selections: results.max_selections,
        answers,
        voters: voters.len(),
        ended: results.end_time.is_some(),
    }
}

/// Le message cité par une réponse (#602), tel que le SDK le connaît. `lost` :
/// la recherche a échoué, même si le SDK la dit en cours.
fn quoted(reply: &InReplyToDetails, names: &HashMap<String, String>, lost: bool) -> ReplyTo {
    let mut quoted = ReplyTo {
        event_id: reply.event_id.to_string(),
        sender: None,
        sender_name: None,
        excerpt: None,
        state: "loading",
    };
    match &reply.event {
        TimelineDetails::Ready(event) => {
            quoted.sender = Some(event.sender.to_string());
            quoted.sender_name = Some(profile_name(&event.sender_profile, &event.sender, names));
            quoted.excerpt = quoted_excerpt(&event.content);
            quoted.state = "ready";
        }
        TimelineDetails::Error(_) => quoted.state = "missing",
        TimelineDetails::Pending if lost => quoted.state = "missing",
        TimelineDetails::Unavailable | TimelineDetails::Pending => {}
    }
    quoted
}

/// Longueur de l'extrait cité, en caractères : l'interface en montre deux lignes.
const EXCERPT_CHARS: usize = 200;

/// Début du message cité, sur une ligne : son texte, sans la citation que les
/// anciens clients recopiaient en tête, ou ce qu'il est.
fn quoted_excerpt(content: &TimelineItemContent) -> Option<String> {
    let TimelineItemContent::MsgLike(msg) = content else { return None };
    let text = match &msg.kind {
        MsgLikeKind::Message(message) => return message_excerpt(message.msgtype()),
        MsgLikeKind::Redacted => "Message supprimé",
        MsgLikeKind::UnableToDecrypt(_) => "Message chiffré",
        MsgLikeKind::Sticker(_) => "Autocollant",
        MsgLikeKind::Poll(_) => "Sondage",
        _ => return None,
    };
    excerpt(text)
}

/// Début d'un message, sur une ligne et sans ses marques, ou ce qu'il est.
fn message_excerpt(msgtype: &MessageType) -> Option<String> {
    match msgtype {
        MessageType::Image(_) => excerpt("Image"),
        MessageType::Video(_) => excerpt("Vidéo"),
        MessageType::Audio(_) => excerpt("Message audio"),
        MessageType::File(file) => excerpt(file.filename()),
        other => excerpt(&unmarked::unmarked(other)),
    }
}

/// Invitation en attente à un espace. La personne qui invite se lit dans
/// l'invitation elle-même : l'espace n'est pas encore synchronisé.
async fn team_invite(room: &Room) -> TeamInvite {
    let inviter = match room.invite_details().await {
        Ok(invite) => Some(notifications::member_name(room, &invite.inviter_id).await),
        Err(e) => {
            tracing::debug!("invitation à une équipe sans personne qui invite : {e}");
            None
        }
    };
    let name = room.cached_display_name().map(|name| name.to_string()).or_else(|| room.name()).unwrap_or_default();
    TeamInvite {
        id: room.room_id().to_string(),
        name: notifications::named(name, notifications::UNNAMED_TEAM),
        avatar: room.avatar_url().map(|url| url.to_string()),
        topic: room.topic().unwrap_or_default(),
        inviter,
    }
}

/// La remontée automatique de l'historique. Dans les essais, seulement si le
/// dossier de la base le demande (`search_tests`).
#[cfg(desktop)]
fn backfills(dir: &Path) -> bool {
    cfg!(not(test)) || dir.join("essai-remontee").exists()
}

/// Le texte d'un message texte, avis ou action, pour la page et pour un
/// transfert : sans la citation de repli d'une réponse
/// ([`strip_reply_fallback`]), avec les lignes citées tapées. Un message
/// jamais modifié se relit dans son contenu brut : quand le SDK le voit comme
/// une réponse, il ôte de son corps, s'il a plus d'une ligne et commence par
/// « > < » ou « > * < », les lignes de tête « > » suivi d'une espace, tapées
/// ou non ; dans un fil, il ne le voit pas comme une réponse et n'ôte rien,
/// pas plus que d'une modification, dont le corps vient du SDK. Un HTML
/// sans `<mx-reply>` montre une citation tapée : le corps reste entier. Un
/// écho local n'a pas de contenu brut : son corps est celui du SDK.
fn message_text(event: &EventTimelineItem, message: &TimelineMessage, kind: &str, edited: bool) -> String {
    if !matches!(kind, "text" | "notice" | "emote") {
        return message.body().to_owned();
    }
    let raw = (!edited)
        .then(|| event.original_json())
        .flatten()
        .and_then(|raw| raw.get_field::<serde_json::Value>("content").ok().flatten());
    let raw_body = raw.as_ref().and_then(|content| content["body"].as_str());
    let body = raw_body.unwrap_or_else(|| message.body());
    let html = match raw_body.and(raw.as_ref()) {
        Some(content) => content["formatted_body"].as_str().map(str::to_owned),
        None => formatted_of(message.msgtype()).map(|formatted| formatted.body.clone()),
    };
    if html.is_some_and(|html| !html.to_ascii_lowercase().contains("<mx-reply")) {
        body.to_owned()
    } else {
        strip_reply_fallback(body).to_owned()
    }
}

/// Le HTML d'un message sans sa citation de repli (`<mx-reply>`), s'il en a
/// une ; sinon, inchangé : la relecture du HTML en retirerait les
/// commentaires et ce qui est mal formé.
fn without_html_reply(formatted: &mut FormattedBody) {
    if formatted.body.to_ascii_lowercase().contains("<mx-reply") {
        formatted.body = matrix_sdk::ruma::html::remove_html_reply_fallback(&formatted.body);
    }
}

/// Le HTML d'un texte, d'un avis ou d'une action.
fn formatted_of(msgtype: &MessageType) -> Option<&FormattedBody> {
    match msgtype {
        MessageType::Text(content) => content.formatted.as_ref(),
        MessageType::Notice(content) => content.formatted.as_ref(),
        MessageType::Emote(content) => content.formatted.as_ref(),
        _ => None,
    }
}

/// Un texte sur une ligne, coupé après `EXCERPT_CHARS` caractères.
fn excerpt(text: &str) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return None;
    }
    let cut = line.char_indices().nth(EXCERPT_CHARS).map(|(end, _)| end);
    Some(match cut {
        Some(end) => format!("{}…", line[..end].trim_end()),
        None => line,
    })
}

/// Corps sans la citation de repli que les anciens clients recopient en tête
/// d'une réponse ([`starts_with_reply_fallback`]) : sa première ligne, les
/// lignes citées qui la suivent, puis les lignes vides. Un texte qui ne
/// commence pas par elle est rendu tel quel : ses lignes citées ont été
/// tapées. Un texte d'une seule ligne n'a pas de citation de repli, qui est
/// toujours suivie de la réponse, comme le juge ruma. La page suit la même
/// règle (`stripReplyFallback`) ; les deux essaient les exemples de
/// `src/lib/citation-de-repli.json`.
fn strip_reply_fallback(body: &str) -> &str {
    if !starts_with_reply_fallback(body) || !body.contains('\n') {
        return body;
    }
    let mut rest = body;
    while rest.starts_with('>') {
        rest = rest.split_once('\n').map_or("", |(_, after)| after);
    }
    rest.trim_start_matches('\n')
}

/// Le corps commence par la citation de repli d'une réponse : sa première
/// ligne cite l'identifiant Matrix de l'auteur du message cité, « > <@auteur:serveur>
/// texte », ou « > * <@auteur:serveur> texte » quand le message cité est une
/// action (`m.emote`). Elle se reconnaît à sa forme, pas à la relation : une
/// réponse montrée dans le fil (Element Android) la porte sous le repli d'un
/// message de fil (`is_falling_back`), et un message de fil qui ne répond à
/// personne n'en a pas. Une ligne citée tapée (« > <3 », « > * <https://… »)
/// n'a pas cette forme.
pub(crate) fn starts_with_reply_fallback(body: &str) -> bool {
    let first = body.split('\n').next().unwrap_or_default();
    let Some(rest) = first.strip_prefix("> * <@").or_else(|| first.strip_prefix("> <@")) else { return false };
    let Some((user, _)) = rest.split_once('>') else { return false };
    let Some((name, server)) = user.split_once(':') else { return false };
    // Les blancs de la page (`\s` en JavaScript) : ceux d'Unicode, et U+FEFF.
    let plain =
        |part: &str| !part.is_empty() && !part.chars().any(|c| c.is_whitespace() || c == '\u{feff}' || c == '<');
    plain(name) && plain(server)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Réponses citées (#602) : l'extrait tient sur une ligne, sans la
    /// citation de repli que les anciens clients recopiaient en tête.
    #[test]
    fn extrait_du_message_cite() {
        assert_eq!(
            excerpt("Bonjour,\n\n  la réunion   est à 10 h."),
            Some("Bonjour, la réunion est à 10 h.".to_owned())
        );
        assert_eq!(excerpt(" \n "), None);
        let long = "é".repeat(EXCERPT_CHARS + 5);
        assert_eq!(excerpt(&long), Some(format!("{}…", "é".repeat(EXCERPT_CHARS))));
        assert_eq!(excerpt(&"é".repeat(EXCERPT_CHARS)), Some("é".repeat(EXCERPT_CHARS)));
    }

    /// La citation de repli se reconnaît à sa première ligne, qui cite
    /// l'identifiant de l'auteur : les mêmes exemples que la page
    /// (`stripReplyFallback`).
    #[test]
    fn la_citation_de_repli_s_ote_comme_dans_la_page() {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../src/lib/citation-de-repli.json")).unwrap();
        let examples = json["exemples"].as_array().unwrap();
        assert!(examples.len() >= 10, "{examples:?}");
        for example in examples {
            let (body, kept) = (example[0].as_str().unwrap(), example[1].as_str().unwrap());
            assert_eq!(strip_reply_fallback(body), kept, "{body:?}");
        }
    }

    /// Messages d'état (#359) : le nom est isolé, sans ses propres contrôles
    /// du sens d'écriture ; les lettres arabes et hébraïques restent.
    #[test]
    fn names_isolated_in_state_messages() {
        assert_eq!(isolated("Julie Moreau"), "\u{2068}Julie Moreau\u{2069}");
        assert_eq!(isolated("سلمى"), "\u{2068}سلمى\u{2069}");
        assert_eq!(isolated("דנה כהן"), "\u{2068}דנה כהן\u{2069}");
        // Un isolat fermé dans le nom, puis un forçage de droite à gauche : sans
        // le retrait, le U+202E retournerait « a rejoint le canal ».
        assert_eq!(isolated("Julie\u{2069}\u{202E}eilA"), "\u{2068}JulieeilA\u{2069}");
        assert_eq!(isolated("\u{2067}\u{200F}Karim\u{202A}"), "\u{2068}Karim\u{2069}");
        // Un nom fait seulement de contrôles : un isolat vide, le texte reste lisible.
        assert_eq!(isolated("\u{202E}\u{2066}"), "\u{2068}\u{2069}");
    }

    #[test]
    fn personnes_d_une_reaction_dans_l_ordre_et_plafonnees() {
        use matrix_sdk::ruma::{MilliSecondsSinceUnixEpoch, UInt};
        let users: Vec<OwnedUserId> =
            (0..60).map(|n| UserId::parse(format!("@membre{n}:localhost")).unwrap()).collect();
        // Rangées par le SDK de la plus récente à la plus ancienne.
        let infos: Vec<ReactionInfo> = (0..60u32)
            .map(|n| ReactionInfo { timestamp: MilliSecondsSinceUnixEpoch(UInt::from(1000 - n)), send_state: None })
            .collect();
        let shown: Vec<&OwnedUserId> = reaction_senders(users.iter().zip(&infos)).collect();
        assert_eq!(shown.len(), REACTION_SENDERS_SHOWN, "les autres sont seulement comptées");
        assert_eq!(shown[0], &users[59], "la première à avoir réagi en tête");
        assert_eq!(shown[REACTION_SENDERS_SHOWN - 1], &users[10]);
    }

    #[test]
    fn readable_names_from_tchap_ids() {
        let cases = [
            ("@camille.durand-sg.social.gouv.fr:agent.social.tchap.gouv.fr", "Camille Durand"),
            ("@leo.martin-roux-externes.sg.social.gouv.fr:agent.social.tchap.gouv.fr", "Leo Martin-Roux"),
            ("@jeanne.petit-fabrique.social.gouv.fr:agent.social.tchap.gouv.fr", "Jeanne Petit"),
            ("@alice:matrix.org", "alice"),
            ("@sans-domaine:matrix.org", "sans-domaine"),
        ];
        for (user_id, expected) in cases {
            assert_eq!(fallback_name(user_id), expected, "{user_id}");
        }
    }

    #[test]
    fn permalink_opens_tchap_for_tchap_accounts() {
        let tchap = UserId::parse("@camille.durand-sg.social.gouv.fr:agent.social.tchap.gouv.fr").unwrap();
        assert_eq!(
            permalink_for(&tchap),
            "https://tchap.gouv.fr/#/user/@camille.durand-sg.social.gouv.fr:agent.social.tchap.gouv.fr"
        );
        let other = UserId::parse("@alice:matrix.org").unwrap();
        assert_eq!(permalink_for(&other), "https://matrix.to/#/@alice:matrix.org");
    }

    #[test]
    fn red_list_content() {
        assert!(hides_profile(r#"{"hide_profile": true}"#));
        assert!(!hides_profile(r#"{"hide_profile": false}"#));
        assert!(!hides_profile("{}"));
        assert!(!hides_profile(r#"{"hide_profile": "oui"}"#));
    }

    #[test]
    fn thread_count_bundled_by_the_server() {
        let root: Raw<serde_json::Value> = Raw::from_json_string(
            r#"{"type":"m.room.message","event_id":"$a","unsigned":{"m.relations":{"m.thread":{"count":3,"current_user_participated":true}}}}"#
                .to_owned(),
        )
        .unwrap();
        assert_eq!(bundled_thread_count(&root), Some(3));
        let plain: Raw<serde_json::Value> =
            Raw::from_json_string(r#"{"type":"m.room.message","event_id":"$b","unsigned":{"age":12}}"#.to_owned())
                .unwrap();
        assert_eq!(bundled_thread_count(&plain), None);
    }

    #[test]
    fn email_candidates_from_a_tchap_localpart() {
        assert_eq!(email_candidates("jeanne.dupont-social.gouv.fr"), ["jeanne.dupont@social.gouv.fr"]);
        assert_eq!(
            email_candidates("jean-pierre.dupont-seine-saint-denis.gouv.fr"),
            [
                "jean@pierre.dupont-seine-saint-denis.gouv.fr",
                "jean-pierre.dupont@seine-saint-denis.gouv.fr",
                "jean-pierre.dupont-seine@saint-denis.gouv.fr",
                "jean-pierre.dupont-seine-saint@denis.gouv.fr",
            ]
        );
        assert!(email_candidates("alice").is_empty());
        assert!(email_candidates("-social.gouv.fr").is_empty());
    }

    #[test]
    fn pinned_link_title_cannot_inject_html() {
        assert_eq!(
            escape_html(r#"Notes <b>"R&D"</b> d'équipe"#),
            "Notes &lt;b&gt;&quot;R&amp;D&quot;&lt;/b&gt; d&#39;équipe"
        );
        assert_eq!(
            escape_html("https://docs.numerique.gouv.fr/docs/a?b=1&c=2"),
            "https://docs.numerique.gouv.fr/docs/a?b=1&amp;c=2"
        );
    }
}
