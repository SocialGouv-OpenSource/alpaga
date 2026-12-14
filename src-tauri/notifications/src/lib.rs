//! iPhone : cœur de l'extension de notification d'Alpaga (cible Xcode
//! `alpaga_NotificationService`, `gen/apple/NotificationService`).
//!
//! La passerelle ne transmet que l'identifiant du canal et celui du message
//! (format `event_id_only`) : la notification dit « Nouveau message ». À chaque
//! notification, iOS réveille l'extension, qui appelle
//! [`alpaga_notification_content`]. On reprend ici la session de l'app (son
//! élément du trousseau, partagé) et sa base locale (dans le groupe d'apps),
//! puis `NotificationClient` récupère et déchiffre le message, et applique les
//! règles de notification du compte. Le titre et le texte sont ceux des
//! bannières de l'app (`preview.rs`).
//!
//! Rien n'est journalisé ici, et la réponse ne porte aucun identifiant ni
//! message d'erreur : seulement le contenu à afficher et une issue
//! (« message », « introuvable »…), que l'extension peut journaliser.

#![cfg(target_vendor = "apple")]

#[path = "../../src/preview.rs"]
mod preview;

use std::ffi::{CStr, CString, c_char};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use matrix_sdk::{
    Client, SqliteStoreConfig, ThreadingSupport,
    authentication::matrix::MatrixSession,
    cross_process_lock::CrossProcessLockConfig,
    encryption::{BackupDownloadStrategy, EncryptionSettings},
    ruma::{EventId, RoomId},
    store::RoomLoadSettings,
};
use matrix_sdk_ui::notification_client::{
    NotificationClient, NotificationEvent, NotificationItem, NotificationProcessSetup, NotificationStatus,
};
use serde::{Deserialize, Serialize};

/// L'élément du trousseau où l'app range sa session (`storage.rs`).
const SERVICE: &str = "fr.gouv.social.alpaga";
const ACCOUNT: &str = "session";

/// Nom de l'extension pour le verrou entre processus de la base : l'app tient
/// la sienne sous le nom « main ».
const LOCK_HOLDER: &str = "extension";

/// La session telle que l'app la range (`storage::StoredSession`), réduite à ce
/// que lit l'extension. Un champ renommé dans l'app ferait retomber les
/// notifications sur « Nouveau message ».
#[derive(Deserialize)]
struct StoredSession {
    homeserver: String,
    session: MatrixSession,
    /// Phrase secrète de la base locale chiffrée.
    passphrase: String,
    /// Dossier de la base locale, sous `stores/`.
    store_id: String,
}

/// Réponse rendue à l'extension, en JSON. Sans titre ni texte, la notification
/// garde son texte d'origine.
#[derive(Serialize, Default)]
struct Answer {
    /// Ce qui s'est passé, sans détail : « message », « introuvable »…
    outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<String>,
    /// Les règles du compte demandent un son, que le serveur ne pouvait pas
    /// voir (mention dans un message chiffré).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    sound: bool,
}

impl Answer {
    fn keep(outcome: &'static str) -> Self {
        Self { outcome, ..Self::default() }
    }
}

/// Une notification à la fois : deux clients ouverts en même temps dans
/// l'extension se disputeraient le verrou de la base sous le même nom.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Contenu de la notification d'un message, en JSON : `outcome`, et `title`,
/// `body`, `sound` s'il y a de quoi remplacer « Nouveau message ». Rend un
/// pointeur nul si la réponse n'a pas pu être écrite. La chaîne rendue est à
/// libérer avec [`alpaga_notification_free`].
///
/// # Safety
///
/// `group`, `room_id` et `event_id` sont des chaînes C valides, terminées par
/// un zéro, ou des pointeurs nuls.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn alpaga_notification_content(
    group: *const c_char,
    room_id: *const c_char,
    event_id: *const c_char,
) -> *mut c_char {
    // SAFETY : garanti par l'appelant.
    let text = |p: *const c_char| if p.is_null() { None } else { unsafe { CStr::from_ptr(p) }.to_str().ok() };
    let answer = match (text(group), text(room_id), text(event_id)) {
        (Some(group), Some(room_id), Some(event_id)) => {
            std::panic::catch_unwind(|| content(Path::new(group), room_id, event_id))
                .unwrap_or_else(|_| Answer::keep("erreur"))
        }
        _ => Answer::keep("arguments"),
    };
    serde_json::to_string(&answer)
        .ok()
        .and_then(|json| CString::new(json).ok())
        .map_or(std::ptr::null_mut(), CString::into_raw)
}

/// Libère une réponse de [`alpaga_notification_content`].
///
/// # Safety
///
/// `text` vient de [`alpaga_notification_content`] (ou est nul), et n'est
/// libéré qu'une fois.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn alpaga_notification_free(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY : chaîne créée par `CString::into_raw`, rendue une seule fois.
        drop(unsafe { CString::from_raw(text) });
    }
}

/// Pile du fil qui attend la réponse du SDK.
const STACK: usize = 4 * 1024 * 1024;

fn content(group: &Path, room_id: &str, event_id: &str) -> Answer {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (Ok(room_id), Ok(event_id)) = (RoomId::parse(room_id), EventId::parse(event_id)) else {
        return Answer::keep("arguments");
    };
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() else {
        return Answer::keep("erreur");
    };
    // Le fil d'iOS qui appelle n'a que 512 Kio de pile : trop peu pour le SDK,
    // qui la dépasse pendant la requête (arrêt de l'extension par SIGBUS).
    let group = group.to_path_buf();
    let worker = std::thread::Builder::new().stack_size(STACK).spawn(move || {
        let answer = runtime.block_on(fetch(&group, &room_id, &event_id)).unwrap_or_else(Answer::keep);
        // La réponse part sans attendre les tâches de fond du SDK.
        runtime.shutdown_timeout(Duration::from_millis(200));
        answer
    });
    worker.ok().and_then(|worker| worker.join().ok()).unwrap_or_else(|| Answer::keep("erreur"))
}

async fn fetch(group: &Path, room_id: &RoomId, event_id: &EventId) -> Result<Answer, &'static str> {
    let stored = load_session()?;
    let dir = group.join("stores").join(&stored.store_id);
    // Base restée dans le dossier de l'app (déplacement impossible) : l'extension
    // n'y a pas accès.
    if !dir.is_dir() {
        return Err("sans base");
    }
    let store = SqliteStoreConfig::with_low_memory_config(&dir).passphrase(Some(&stored.passphrase));
    // Mêmes réglages que le client de l'app (`matrix.rs`), sauf le verrou.
    let client = Client::builder()
        .homeserver_url(&stored.homeserver)
        .sqlite_store_with_config_and_cache_path(store, None::<&Path>)
        .cross_process_store_config(CrossProcessLockConfig::multi_process(LOCK_HOLDER))
        .with_encryption_settings(EncryptionSettings {
            auto_enable_cross_signing: false,
            backup_download_strategy: BackupDownloadStrategy::AfterDecryptionFailure,
            auto_enable_backups: false,
        })
        .with_threading_support(ThreadingSupport::Enabled { with_subscriptions: false })
        .build()
        .await
        .map_err(|_| "base")?;
    // Seulement le canal de la notification : la mémoire d'une extension est
    // comptée (environ 24 Mo).
    client
        .matrix_auth()
        .restore_session(stored.session, RoomLoadSettings::One(room_id.to_owned()))
        .await
        .map_err(|_| "session")?;
    let notifications = NotificationClient::new(client, NotificationProcessSetup::MultipleProcesses)
        .await
        .map_err(|_| "notifications")?;
    let status = notifications.get_notification(room_id, event_id).await.map_err(|_| "serveur")?;
    Ok(match status {
        NotificationStatus::Event(item) => shown(*item),
        NotificationStatus::EventNotFound => Answer::keep("introuvable"),
        // Règles du compte (canal en sourdine, réaction…) ou expéditeur ignoré.
        // Il faudrait retirer la notification (#99) ; elle garde son texte.
        NotificationStatus::EventFilteredOut => Answer::keep("filtrée"),
        NotificationStatus::EventRedacted => Answer::keep("supprimée"),
    })
}

fn load_session() -> Result<StoredSession, &'static str> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|_| "session")?;
    let json = match entry.get_password() {
        Ok(json) => json,
        Err(keyring::Error::NoEntry) => return Err("sans session"),
        Err(_) => return Err("session"),
    };
    serde_json::from_str(&json).map_err(|_| "session")
}

/// Titre et texte d'une notification trouvée, comme les bannières de l'app.
fn shown(item: NotificationItem) -> Answer {
    let sender = item.sender_display_name.clone().unwrap_or_else(|| item.event.sender().localpart().to_owned());
    let room = &item.room_computed_display_name;
    let (outcome, (title, body)) = match &item.event {
        NotificationEvent::Timeline(event) => {
            // Modification d'un message, réaction… : rien à annoncer. Il
            // faudrait retirer la notification (#99) ; elle garde son texte.
            let Some(what) = preview::describe(event) else { return Answer::keep("ignorée") };
            let highlight = item.has_mention == Some(true);
            ("message", preview::compose(what, &sender, room, item.room_is_dm, highlight, true))
        }
        NotificationEvent::Invite(member) => {
            let direct = member.content.is_direct == Some(true);
            ("invitation", preview::invitation(&sender, room, direct, item.is_space))
        }
    };
    Answer { outcome, title: Some(title), body: Some(body), sound: item.is_noisy == Some(true) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_json() {
        let kept = serde_json::to_string(&Answer::keep("introuvable")).unwrap();
        assert_eq!(kept, r#"{"outcome":"introuvable"}"#);
        let shown =
            Answer { outcome: "message", title: Some("Julie".into()), body: Some("On se voit ?".into()), sound: true };
        assert_eq!(
            serde_json::to_string(&shown).unwrap(),
            r#"{"outcome":"message","title":"Julie","body":"On se voit ?","sound":true}"#
        );
    }

    #[test]
    fn stored_session_from_app() {
        // Forme écrite par l'app (`storage::save`), avec un champ que
        // l'extension ne lit pas.
        let json = r#"{"homeserver":"https://matrix.example.org","session":{"user_id":"@julie:example.org",
            "device_id":"ABCDEFGH","access_token":"jeton"},"passphrase":"phrase","store_id":"0123abcd","autre":1}"#;
        let stored: StoredSession = serde_json::from_str(json).unwrap();
        assert_eq!(stored.store_id, "0123abcd");
        assert_eq!(stored.session.meta.device_id.as_str(), "ABCDEFGH");
    }

    #[test]
    fn bad_arguments_keep_the_text() {
        let answer = unsafe { alpaga_notification_content(std::ptr::null(), std::ptr::null(), std::ptr::null()) };
        let json = unsafe { CStr::from_ptr(answer) }.to_str().unwrap().to_owned();
        unsafe { alpaga_notification_free(answer) };
        assert_eq!(json, r#"{"outcome":"arguments"}"#);
        let answer = content(Path::new("/nulle/part"), "pas un salon", "$e");
        assert_eq!(answer.outcome, "arguments");
    }
}
