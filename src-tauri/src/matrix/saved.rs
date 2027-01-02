//! Messages enregistrés (#101), retrouvés sur tous les appareils du compte (#26).
//!
//! La liste suit le compte dans ses données (account data), sous un type propre
//! à Alpaga : sur le bureau comme sur le téléphone, sans rien montrer aux autres
//! membres. Ces données ne sont pas chiffrées sur le serveur : elles ne portent
//! que les références (salon, message, fil), jamais le texte.
//!
//! Le texte, l'auteur et la date restent sur l'appareil, dans la base locale du
//! compte, pour montrer la liste sans attendre le réseau ; un message enregistré
//! sur un autre appareil est relu dans son salon. La base du SDK chiffre ses
//! propres données, mais pas les valeurs qu'une application range à côté
//! (`set_custom_value`) : seule leur clé est hachée. Ces détails sont donc
//! chiffrés ici, avec l'outil du SDK (`StoreCipher`) : une clé aléatoire, gardée
//! dans la base et protégée par la phrase de passe de la session (dans le
//! trousseau). Ils disparaissent avec la base à la déconnexion.

use std::{collections::HashSet, path::PathBuf};

use anyhow::anyhow;
use futures_util::{StreamExt, stream};
use matrix_sdk::{
    Client, RoomState,
    ruma::{EventId, serde::Raw},
};
use matrix_sdk_store_encryption::StoreCipher;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::sync::MutexGuard;

use super::{Arc, Context, MatrixService, Result, RoomId, SETTLE_PAUSE, SETTLE_STEPS, threads};

/// Les références, dans les données du compte (#26).
pub(super) const SAVED_EVENT: &str = "fr.gouv.social.alpaga.saved_messages";
/// Événement de l'interface : la liste a changé sur un autre appareil.
const SAVED_CHANGED: &str = "saved-messages";
/// Les détails des messages, chiffrés. Avant #26, toute la liste de l'appareil.
const LIST_KEY: &[u8] = b"alpaga.saved";
/// La clé qui chiffre les détails, elle-même chiffrée par la phrase de passe.
const CIPHER_KEY: &[u8] = b"alpaga.saved.cipher";
/// La liste de l'appareil (d'avant #26) a rejoint celle du compte.
const MERGED_KEY: &[u8] = b"alpaga.saved.merged";
/// Messages relus en même temps dans leur salon.
const FETCHES: usize = 8;

/// Un message enregistré, tel que l'interface l'affiche.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedMessage {
    pub key: String,
    pub room_id: String,
    pub thread_root: Option<String>,
    pub sender: String,
    pub sender_name: String,
    #[serde(default)]
    pub sender_avatar: Option<String>,
    pub body: String,
    pub ts: u64,
}

/// La liste du compte, des plus récents aux plus anciens. Une entrée illisible,
/// ou ce qu'une autre version d'Alpaga y aurait ajouté, est gardé tel quel.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
struct AccountList {
    #[serde(default)]
    messages: Vec<Value>,
    #[serde(flatten)]
    other: Map<String, Value>,
}

/// Une référence : le message, son salon, et la racine de son fil.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct SavedRef {
    room_id: String,
    event_id: String,
    #[serde(default)]
    thread_root: Option<String>,
}

impl AccountList {
    /// Les références lisibles, dans l'ordre, chacune une fois.
    fn refs(&self) -> Vec<SavedRef> {
        let mut seen = HashSet::new();
        self.messages
            .iter()
            .filter_map(|entry| SavedRef::deserialize(entry).ok())
            .filter(|saved| seen.insert(saved.event_id.clone()))
            .collect()
    }

    /// Ajoute le message à la place `at` (0 : en tête), s'il n'y est pas déjà.
    fn insert(&mut self, at: usize, message: &SavedMessage) -> bool {
        if self.messages.iter().any(|entry| entry["event_id"] == message.key) {
            return false;
        }
        let mut entry = json!({ "room_id": message.room_id, "event_id": message.key });
        if let Some(root) = &message.thread_root {
            entry["thread_root"] = json!(root);
        }
        self.messages.insert(at.min(self.messages.len()), entry);
        true
    }

    fn remove(&mut self, event_id: &str) -> bool {
        let before = self.messages.len();
        self.messages.retain(|entry| entry["event_id"] != event_id);
        self.messages.len() != before
    }
}

/// Seuls les messages envoyés ont une référence que les autres appareils connaissent.
fn is_event_id(key: &str) -> bool {
    key.starts_with('$')
}

/// La clé des détails, ouverte pour la base d'une session.
pub(crate) struct Cipher {
    store_dir: PathBuf,
    cipher: Arc<StoreCipher>,
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn saved_list(service: tauri::State<'_, Arc<MatrixService>>) -> Result<Vec<SavedMessage>, String> {
    service.inner().clone().saved_list().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn saved_add(
    service: tauri::State<'_, Arc<MatrixService>>,
    message: SavedMessage,
) -> Result<Vec<SavedMessage>, String> {
    service.inner().clone().saved_add(message).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn saved_remove(
    service: tauri::State<'_, Arc<MatrixService>>,
    key: String,
) -> Result<Vec<SavedMessage>, String> {
    service.inner().clone().saved_remove(key).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn saved_import(
    service: tauri::State<'_, Arc<MatrixService>>,
    legacy: Vec<serde_json::Value>,
) -> Result<Vec<SavedMessage>, String> {
    service.inner().clone().saved_import(legacy).await.map_err(crate::fail)
}

impl MatrixService {
    /// La liste du compte connecté. Sans réseau la première fois sur
    /// l'appareil, sa propre liste est montrée telle quelle, en attendant de
    /// rejoindre celle du compte.
    pub async fn saved_list(self: Arc<Self>) -> Result<Vec<SavedMessage>> {
        let store = self.saved_store().await?;
        match store.account_list().await {
            Ok(account) => store.resolve(&account).await,
            Err(e) => {
                tracing::warn!("messages enregistrés pas encore repris dans le compte : {e:#}");
                store.read().await
            }
        }
    }

    /// Enregistre un message, en tête de la liste du compte ; ses détails
    /// restent sur l'appareil. Rend la liste.
    pub async fn saved_add(self: Arc<Self>, message: SavedMessage) -> Result<Vec<SavedMessage>> {
        if !is_event_id(&message.key) {
            return Err(anyhow!("Message pas encore envoyé\u{a0}: enregistrez-le dans un instant."));
        }
        let store = self.saved_store().await?;
        store.account_list().await?;
        let mut details = store.read().await?;
        if !details.iter().any(|kept| kept.key == message.key) {
            details.insert(0, message.clone());
            store.write(&details).await?;
        }
        let mut account = store.server_account_list().await?;
        if account.insert(0, &message) {
            store.save_account_list(&account).await?;
        }
        store.resolve(&account).await
    }

    /// Retire un message de la liste du compte, donc de tous les appareils.
    /// Rend la liste.
    pub async fn saved_remove(self: Arc<Self>, key: String) -> Result<Vec<SavedMessage>> {
        let store = self.saved_store().await?;
        store.account_list().await?;
        let mut account = store.server_account_list().await?;
        if account.remove(&key) {
            store.save_account_list(&account).await?;
        }
        store.resolve(&account).await
    }

    /// Reprend la liste que l'interface gardait en clair avant #101, et rend la
    /// liste complète. Un autre compte du poste a pu la faire : seuls passent les
    /// messages des salons où ce compte est. Les entrées illisibles sont laissées.
    /// Les messages repris rejoignent la liste du compte.
    pub async fn saved_import(self: Arc<Self>, legacy: Vec<serde_json::Value>) -> Result<Vec<SavedMessage>> {
        let store = self.saved_store().await?;
        // La liste de l'appareil d'abord : la suite ne garde que les détails des
        // messages du compte.
        let account = store.account_list().await?;
        let joined = |room_id: &str| {
            RoomId::parse(room_id)
                .ok()
                .and_then(|id| store.client.get_room(&id))
                .is_some_and(|room| room.state() == RoomState::Joined)
        };
        let kept = store.read().await?;
        let details = merge_legacy(kept.clone(), legacy, joined);
        let imported: Vec<SavedMessage> =
            details.iter().filter(|message| !kept.iter().any(|old| old.key == message.key)).cloned().collect();
        if imported.is_empty() {
            return store.resolve(&account).await;
        }
        store.write(&details).await?;
        let account = store.merge_into_account(&imported).await?;
        store.resolve(&account).await
    }

    /// La liste a changé dans les données du compte : un autre appareil en a
    /// ajouté ou retiré, ou c'est l'écho d'une écriture d'ici. L'interface
    /// reçoit la nouvelle liste.
    pub(super) async fn saved_changed(self: Arc<Self>) {
        let sent: Result<()> = async {
            let store = self.saved_store().await?;
            let account = store.account_list().await?;
            let list = store.resolve(&account).await?;
            // Verrou tenu : deux changements de suite arrivent dans l'ordre.
            self.app.emit(SAVED_CHANGED, list)
        }
        .await;
        if let Err(e) = sent {
            tracing::warn!("messages enregistrés pas mis à jour : {e:#}");
        }
    }

    /// Un message enregistré sur un autre appareil, relu dans son salon
    /// (déchiffré quand l'appareil a la clé). Rend aussi s'il est à garder sur
    /// l'appareil : pas tant qu'il reste illisible. Rien si le salon n'est pas
    /// connu ou si le message ne se lit pas : il reste dans la liste du compte,
    /// et sera relu la prochaine fois.
    async fn saved_from_room(&self, client: &Client, saved: &SavedRef) -> Option<(SavedMessage, bool)> {
        let room = client.get_room(&RoomId::parse(&saved.room_id).ok()?)?;
        let event_id = EventId::parse(&saved.event_id).ok()?;
        let event = room
            .load_or_fetch_event(&event_id, None)
            .await
            .inspect_err(|e| tracing::warn!("message enregistré pas encore lisible : {e}"))
            .ok()?;
        let sender = event.sender()?;
        let (kind, body) = threads::root_content(event.raw());
        let (sender_name, sender_avatar) = self.person(&room, &sender).await;
        let message = SavedMessage {
            key: saved.event_id.clone(),
            room_id: saved.room_id.clone(),
            thread_root: saved.thread_root.clone(),
            sender: sender.to_string(),
            sender_name,
            sender_avatar,
            body,
            ts: event.timestamp().map_or(0, |ts| u64::from(ts.0)),
        };
        Some((message, kind != "utd"))
    }

    /// Ouvre la liste du compte connecté pour une opération. La clé est lue dans
    /// la base, ou créée au premier usage, puis gardée en mémoire jusqu'à la fin
    /// de la session.
    pub(super) async fn saved_store(&self) -> Result<SavedStore<'_>> {
        let base = {
            let active = self.active.lock().await;
            let active = active.as_ref().context("non connecté")?;
            LocalBase {
                client: active.client.clone(),
                store_dir: active.store_dir.clone(),
                passphrase: active.passphrase.clone(),
            }
        };
        let mut turn = self.saved_cipher.lock().await;
        let cipher = base.open(&mut turn).await?;
        Ok(SavedStore { service: self, client: base.client, cipher, _turn: turn })
    }

    /// Le chiffrement seul, pour une session qui s'ouvre encore (`unsent.rs`).
    pub(super) async fn device_cipher(&self, base: &LocalBase) -> Result<Arc<StoreCipher>> {
        base.open(&mut *self.saved_cipher.lock().await).await
    }
}

/// La base d'une session, et de quoi en ouvrir la clé.
#[derive(Clone)]
pub(super) struct LocalBase {
    pub(super) client: Client,
    pub(super) store_dir: PathBuf,
    pub(super) passphrase: String,
}

impl LocalBase {
    async fn open(&self, kept: &mut Option<Cipher>) -> Result<Arc<StoreCipher>> {
        // La clé gardée en mémoire ne vaut que pour la base de cette session.
        if let Some(open) = kept.as_ref().filter(|open| open.store_dir == self.store_dir) {
            return Ok(open.cipher.clone());
        }
        let store = self.client.state_store();
        let stored = store.get_custom_value(CIPHER_KEY).await.context("lecture de la clé")?;
        let passphrase = self.passphrase.clone();
        // La phrase de passe passe par un dérivateur lent (PBKDF2) : hors des tâches asynchrones.
        let (cipher, created) = tauri::async_runtime::spawn_blocking(move || open_cipher(&passphrase, stored))
            .await
            .context("ouverture de la clé")??;
        if let Some(exported) = created {
            store.set_custom_value_no_read(CIPHER_KEY, exported).await.context("écriture de la clé")?;
        }
        let cipher = Arc::new(cipher);
        *kept = Some(Cipher { store_dir: self.store_dir.clone(), cipher: cipher.clone() });
        Ok(cipher)
    }
}

/// La liste du compte connecté, ouverte pour une opération. Le verrou tenu
/// jusqu'à la fin fait passer les opérations une à une : une reprise ne perd pas
/// une écriture faite pendant qu'elle lit.
pub(super) struct SavedStore<'a> {
    service: &'a MatrixService,
    client: Client,
    cipher: Arc<StoreCipher>,
    _turn: MutexGuard<'a, Option<Cipher>>,
}

impl SavedStore<'_> {
    /// Les détails gardés sur l'appareil.
    async fn read(&self) -> Result<Vec<SavedMessage>> {
        read_list(&self.client, &self.cipher).await
    }

    async fn write(&self, list: &[SavedMessage]) -> Result<()> {
        write_list(&self.client, &self.cipher, list).await
    }

    /// Une autre liste gardée sur l'appareil, chiffrée avec la même clé : le
    /// journal des mentions (#629). Rien d'écrit : la valeur par défaut.
    pub(super) async fn read_value<T: serde::de::DeserializeOwned + Default>(&self, key: &[u8]) -> Result<T> {
        #[cfg(all(test, unix, desktop, not(sans_tauri)))]
        pause::check(key).await;
        match self.client.state_store().get_custom_value(key).await.context("lecture de la base")? {
            Some(data) => self.cipher.decrypt_value(&data).context("déchiffrement"),
            None => Ok(T::default()),
        }
    }

    /// Comme `read_value`, mais une valeur qui ne se déchiffre ou ne se relit plus compte pour
    /// absente : l'écriture suivante la remplace. Une base qui ne répond pas reste une erreur :
    /// ce qu'elle garde n'est pas perdu.
    pub(super) async fn read_value_or_restart<T: serde::de::DeserializeOwned + Default>(
        &self,
        key: &[u8],
    ) -> Result<T> {
        #[cfg(test)]
        failure::check_read(self.service, key)?;
        let Some(data) = self.client.state_store().get_custom_value(key).await.context("lecture de la base")? else {
            return Ok(T::default());
        };
        Ok(self.cipher.decrypt_value(&data).unwrap_or_else(|e| {
            tracing::warn!("{} illisible, repart de rien : {e}", String::from_utf8_lossy(key));
            T::default()
        }))
    }

    pub(super) async fn write_value<T: Serialize>(&self, key: &[u8], value: &T) -> Result<()> {
        #[cfg(test)]
        failure::check(self.service, key)?;
        let data = self.cipher.encrypt_value(value).context("chiffrement")?;
        self.client.state_store().set_custom_value_no_read(key, data).await.context("écriture dans la base")
    }

    /// Efface une valeur de la base ; rien d'écrit : rien à faire.
    pub(super) async fn remove_value(&self, key: &[u8]) -> Result<()> {
        #[cfg(test)]
        failure::note_removal(self.service, key);
        #[cfg(test)]
        failure::check(self.service, key)?;
        self.client.state_store().remove_custom_value(key).await.context("effacement dans la base")?;
        Ok(())
    }

    /// La liste du compte. La première fois sur l'appareil, celle qu'il
    /// gardait seul la rejoint d'abord, lue sur le serveur ; ensuite, la copie
    /// locale, que la synchronisation tient à jour.
    async fn account_list(&self) -> Result<AccountList> {
        let merged = self.client.state_store().get_custom_value(MERGED_KEY).await.context("lecture de la reprise")?;
        if merged.is_some() {
            return self.stored_account_list().await;
        }
        let account = self.merge_into_account(&self.read().await?).await?;
        self.client
            .state_store()
            .set_custom_value_no_read(MERGED_KEY, vec![1])
            .await
            .context("écriture de la reprise")?;
        Ok(account)
    }

    /// Ajoute les messages à la fin de la liste du compte, sauf ceux qu'elle a
    /// déjà, et rend la liste.
    async fn merge_into_account(&self, messages: &[SavedMessage]) -> Result<AccountList> {
        let mut account = self.server_account_list().await?;
        let mut changed = false;
        for message in messages.iter().filter(|message| is_event_id(&message.key)) {
            let end = account.messages.len();
            changed |= account.insert(end, message);
        }
        if changed {
            self.save_account_list(&account).await?;
        }
        Ok(account)
    }

    /// La copie locale de la liste du compte.
    async fn stored_account_list(&self) -> Result<AccountList> {
        let raw = self.client.account().account_data_raw(SAVED_EVENT.into()).await.context("lecture de la liste")?;
        parse_account_list(raw.map(|raw| raw.into_json()))
    }

    /// La liste lue sur le serveur, avant de la changer : la copie locale peut
    /// avoir un temps de retard sur un autre appareil.
    async fn server_account_list(&self) -> Result<AccountList> {
        let raw = self.client.account().fetch_account_data(SAVED_EVENT.into()).await.context("lecture de la liste")?;
        parse_account_list(raw.map(|raw| raw.into_json()))
    }

    /// Écrit la liste du compte, puis attend que la synchronisation la
    /// rapporte : les lectures suivantes la trouvent dans la copie locale.
    async fn save_account_list(&self, account: &AccountList) -> Result<()> {
        let content = Raw::new(account)?.cast_unchecked();
        self.client
            .account()
            .set_account_data_raw(SAVED_EVENT.into(), content)
            .await
            .context("Tchap a refusé la liste des messages enregistrés")?;
        for _ in 0..SETTLE_STEPS {
            if self.stored_account_list().await.is_ok_and(|stored| stored == *account) {
                break;
            }
            tokio::time::sleep(SETTLE_PAUSE).await;
        }
        Ok(())
    }

    /// Les messages de la liste du compte, dans son ordre : les détails gardés
    /// sur l'appareil, sinon relus dans leur salon. Les détails gardés suivent
    /// la liste : ceux qu'elle n'a plus partent.
    async fn resolve(&self, account: &AccountList) -> Result<Vec<SavedMessage>> {
        let kept = self.read().await?;
        let refs = account.refs();
        // Les tâches d'abord, puis le flux : une fermeture dans le flux l'empêcherait
        // de passer d'un fil d'exécution à l'autre (`Send`).
        let lookups: Vec<_> = refs.iter().map(|saved| self.lookup(&kept, saved)).collect();
        let found: Vec<Option<(SavedMessage, bool)>> = stream::iter(lookups).buffered(FETCHES).collect().await;
        let mut list = Vec::new();
        let mut details = Vec::new();
        for (message, keep) in found.into_iter().flatten() {
            if keep {
                details.push(message.clone());
            }
            list.push(message);
        }
        if details != kept {
            self.write(&details).await?;
        }
        Ok(list)
    }

    /// Un message de la liste : ses détails gardés, sinon relu dans son salon.
    async fn lookup(&self, kept: &[SavedMessage], saved: &SavedRef) -> Option<(SavedMessage, bool)> {
        match kept.iter().find(|message| message.key == saved.event_id) {
            Some(message) => Some((message.clone(), true)),
            None => self.service.saved_from_room(&self.client, saved).await,
        }
    }
}

/// Le contenu des données du compte ; rien d'enregistré : une liste vide.
fn parse_account_list(json: Option<Box<serde_json::value::RawValue>>) -> Result<AccountList> {
    match json {
        Some(json) => serde_json::from_str(json.get()).context("liste des messages enregistrés illisible"),
        None => Ok(AccountList::default()),
    }
}

async fn read_list(client: &Client, cipher: &StoreCipher) -> Result<Vec<SavedMessage>> {
    let stored = client.state_store().get_custom_value(LIST_KEY).await.context("lecture des messages enregistrés")?;
    match stored {
        Some(data) => cipher.decrypt_value(&data).context("déchiffrement des messages enregistrés"),
        None => Ok(Vec::new()),
    }
}

async fn write_list(client: &Client, cipher: &StoreCipher, list: &[SavedMessage]) -> Result<()> {
    let data = cipher.encrypt_value(&list).context("chiffrement des messages enregistrés")?;
    client.state_store().set_custom_value_no_read(LIST_KEY, data).await.context("écriture des messages enregistrés")
}

/// Ouvre la clé gardée dans la base, ou en crée une : elle revient alors aussi
/// chiffrée par la phrase de passe, à ranger dans la base.
fn open_cipher(passphrase: &str, stored: Option<Vec<u8>>) -> Result<(StoreCipher, Option<Vec<u8>>)> {
    if let Some(data) = stored {
        return Ok((StoreCipher::import(passphrase, &data).context("clé des messages enregistrés illisible")?, None));
    }
    let cipher = StoreCipher::new().context("création de la clé")?;
    let exported = export_cipher(&cipher, passphrase).context("protection de la clé")?;
    Ok((cipher, Some(exported)))
}

#[cfg(not(test))]
fn export_cipher(cipher: &StoreCipher, passphrase: &str) -> Result<Vec<u8>, matrix_sdk_store_encryption::Error> {
    cipher.export(passphrase)
}

/// Dans les tests : le même format, avec moins de tours de dérivation.
#[cfg(test)]
fn export_cipher(cipher: &StoreCipher, passphrase: &str) -> Result<Vec<u8>, matrix_sdk_store_encryption::Error> {
    cipher._insecure_export_fast_for_testing(passphrase)
}

/// Ajoute à la liste, après ses messages, ceux de l'ancienne liste qu'elle n'a
/// pas encore et dont le salon passe `keep`.
fn merge_legacy(
    mut list: Vec<SavedMessage>,
    legacy: Vec<serde_json::Value>,
    keep: impl Fn(&str) -> bool,
) -> Vec<SavedMessage> {
    for entry in legacy.into_iter().filter_map(|value| serde_json::from_value::<SavedMessage>(value).ok()) {
        if keep(&entry.room_id) && !list.iter().any(|saved| saved.key == entry.key) {
            list.push(entry);
        }
    }
    list
}

/// Essais : une commande arrêtée au moment où elle lit une valeur, la base prise. Les autres
/// passent alors derrière elle, dans un ordre que l'essai connaît. L'arrêt ne vaut que pour cette
/// commande : une tâche de fond qui lit la même valeur, comme le suivi des salons, passe.
/// Compilé seulement là où le sont les essais qui s'en servent (`digest/run_tests.rs`) : ni sous
/// Windows, ni sur téléphone, ni dans la version terminal. Ailleurs, clippy le dit inutilisé.
#[cfg(all(test, unix, desktop, not(sans_tauri)))]
pub(super) mod pause {
    use std::cell::Cell;

    use tokio::sync::oneshot;

    /// La valeur, de quoi dire que la lecture y est, et de quoi attendre qu'on la relâche.
    type Stop = (&'static [u8], oneshot::Sender<()>, oneshot::Receiver<()>);

    tokio::task_local! {
        static STOP: Cell<Option<Stop>>;
    }

    /// `command`, arrêtée à sa prochaine lecture (`read_value`) de `key`. Le premier canal dit
    /// qu'elle y est ; le second la relâche, comme son abandon.
    pub(in crate::matrix) fn on_read<F: Future>(
        key: &'static [u8],
        command: F,
    ) -> (impl Future<Output = F::Output>, oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (reached, reading) = oneshot::channel();
        let (release, released) = oneshot::channel();
        (STOP.scope(Cell::new(Some((key, reached, released))), command), reading, release)
    }

    pub(super) async fn check(key: &[u8]) {
        let stop = STOP.try_with(|stop| match stop.take() {
            Some(found) if found.0 == key => Some(found),
            other => {
                stop.set(other);
                None
            }
        });
        if let Ok(Some((_, reached, released))) = stop {
            let _ = reached.send(());
            let _ = released.await;
        }
    }
}

/// Essais : une panne de la base sur une valeur. Une écriture ou un effacement
/// qui échoue au milieu d'une suite ne se provoque pas autrement. La panne ne
/// vaut que pour le moteur qui l'a posée, pas pour les essais voisins, et
/// cesse avec sa garde.
#[cfg(test)]
pub(super) mod failure {
    use std::sync::Mutex;

    use super::MatrixService;

    /// Des pannes posées : le moteur (son adresse) et la valeur.
    type Failing = Mutex<Vec<(usize, &'static [u8])>>;

    /// Les pannes d'écriture et d'effacement.
    static FAILING: Failing = Mutex::new(Vec::new());
    /// Les pannes de lecture.
    static FAILING_READS: Failing = Mutex::new(Vec::new());
    /// Les effacements tentés, dans l'ordre, par moteur.
    static REMOVED: Mutex<Vec<(usize, Vec<u8>)>> = Mutex::new(Vec::new());

    /// Tant qu'elle vit, écrire ou effacer sa valeur dans la base de son moteur échoue ;
    /// ou la lire, si elle vient d'`on_read`.
    pub(in crate::matrix) struct Failure {
        list: &'static Failing,
        at: usize,
        key: &'static [u8],
    }

    pub(in crate::matrix) fn on(service: &MatrixService, key: &'static [u8]) -> Failure {
        pose(&FAILING, service, key)
    }

    /// Une lecture qui échoue (`read_value_or_restart`), alors que l'écriture marcherait.
    pub(in crate::matrix) fn on_read(service: &MatrixService, key: &'static [u8]) -> Failure {
        pose(&FAILING_READS, service, key)
    }

    fn pose(list: &'static Failing, service: &MatrixService, key: &'static [u8]) -> Failure {
        let at = std::ptr::from_ref(service) as usize;
        list.lock().unwrap().push((at, key));
        Failure { list, at, key }
    }

    impl Drop for Failure {
        fn drop(&mut self) {
            self.list.lock().unwrap().retain(|&(at, key)| (at, key) != (self.at, self.key));
        }
    }

    pub(super) fn check(service: &MatrixService, key: &[u8]) -> anyhow::Result<()> {
        injected(&FAILING, service, key)
    }

    pub(super) fn check_read(service: &MatrixService, key: &[u8]) -> anyhow::Result<()> {
        injected(&FAILING_READS, service, key)
    }

    fn injected(list: &Failing, service: &MatrixService, key: &[u8]) -> anyhow::Result<()> {
        let at = std::ptr::from_ref(service) as usize;
        if list.lock().unwrap().iter().any(|&(failing_at, failing)| failing_at == at && failing == key) {
            anyhow::bail!("panne injectée sur {}", String::from_utf8_lossy(key));
        }
        Ok(())
    }

    /// Note un effacement tenté, qu'il réussisse ou non.
    pub(super) fn note_removal(service: &MatrixService, key: &[u8]) {
        REMOVED.lock().unwrap().push((std::ptr::from_ref(service) as usize, key.to_vec()));
    }

    /// Les effacements tentés pour ce moteur depuis le dernier appel, dans l'ordre.
    pub(in crate::matrix) fn removals(service: &MatrixService) -> Vec<Vec<u8>> {
        let at = std::ptr::from_ref(service) as usize;
        let mut removed = REMOVED.lock().unwrap();
        let mine = removed.iter().filter(|(by, _)| *by == at).map(|(_, key)| key.clone()).collect();
        removed.retain(|(by, _)| *by != at);
        mine
    }
}

/// Avec un compte sur le faux serveur : reprise, ajout, retrait, mise à jour en direct.
#[cfg(test)]
#[path = "saved_tests.rs"]
mod account_tests;

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sample(key: &str, room_id: &str) -> SavedMessage {
        SavedMessage {
            key: key.into(),
            room_id: room_id.into(),
            thread_root: None,
            sender: "@alice:example.org".into(),
            sender_name: "Alice".into(),
            sender_avatar: None,
            body: "Texte confidentiel du message".into(),
            ts: 1_765_000_000_000,
        }
    }

    #[test]
    fn the_list_is_encrypted_and_reads_back_with_the_same_key() {
        let (cipher, created) = open_cipher("phrase", None).unwrap();
        let exported = created.expect("une clé neuve est à ranger");
        let data = cipher.encrypt_value(&vec![sample("$ev1", "!a:example.org")]).unwrap();
        assert!(!String::from_utf8_lossy(&data).contains("confidentiel"), "le texte ne doit pas être lisible");
        // Session suivante : la clé rangée s'ouvre avec la même phrase de passe.
        let (reopened, created) = open_cipher("phrase", Some(exported)).unwrap();
        assert!(created.is_none());
        let list: Vec<SavedMessage> = reopened.decrypt_value(&data).unwrap();
        assert_eq!(list, vec![sample("$ev1", "!a:example.org")]);
    }

    #[test]
    fn another_passphrase_cannot_open_the_key() {
        let (_, created) = open_cipher("phrase", None).unwrap();
        assert!(open_cipher("autre", created).is_err());
    }

    #[test]
    fn the_import_keeps_the_account_rooms_only() {
        let list = vec![sample("$ev1", "!a:example.org")];
        let legacy = vec![
            // Déjà dans la liste.
            serde_json::to_value(sample("$ev1", "!a:example.org")).unwrap(),
            // Salon du compte, enregistrement d'avant les avatars (sans `senderAvatar`).
            json!({"key": "$ev2", "roomId": "!a:example.org", "threadRoot": null, "sender": "@alice:example.org",
                "senderName": "Alice", "body": "Texte confidentiel du message", "ts": 1_765_000_000_000_u64}),
            // Salon d'un autre compte du poste.
            serde_json::to_value(sample("$ev3", "!b:example.org")).unwrap(),
            // Entrée illisible.
            json!({"key": "$ev4"}),
        ];
        let merged = merge_legacy(list, legacy, |room_id| room_id == "!a:example.org");
        assert_eq!(merged, vec![sample("$ev1", "!a:example.org"), sample("$ev2", "!a:example.org")]);
    }

    /// Les données du compte : seulement les références, et ce qu'Alpaga ne
    /// connaît pas reste tel quel.
    #[test]
    fn the_account_list_holds_references_only_and_keeps_the_rest() {
        let mut account: AccountList = serde_json::from_value(json!({
            "messages": [
                {"room_id": "!a:example.org", "event_id": "$ev1", "plus_tard": true},
                {"event_id": "$sans-salon"},
                {"room_id": "!a:example.org", "event_id": "$ev1"},
            ],
            "version": 2,
        }))
        .unwrap();
        let mut in_thread = sample("$ev2", "!b:example.org");
        in_thread.thread_root = Some("$racine".into());
        assert!(account.insert(0, &in_thread));
        assert!(!account.insert(0, &sample("$ev1", "!a:example.org")), "déjà dans la liste");
        assert!(account.insert(account.messages.len(), &sample("$ev3", "!a:example.org")));
        assert_eq!(
            serde_json::to_value(&account).unwrap(),
            json!({
                "messages": [
                    {"room_id": "!b:example.org", "event_id": "$ev2", "thread_root": "$racine"},
                    {"room_id": "!a:example.org", "event_id": "$ev1", "plus_tard": true},
                    {"event_id": "$sans-salon"},
                    {"room_id": "!a:example.org", "event_id": "$ev1"},
                    {"room_id": "!a:example.org", "event_id": "$ev3"},
                ],
                "version": 2,
            })
        );
        let ids: Vec<String> = account.refs().into_iter().map(|saved| saved.event_id).collect();
        assert_eq!(ids, ["$ev2", "$ev1", "$ev3"], "lisibles, chacune une fois");
        assert!(!serde_json::to_string(&account).unwrap().contains("confidentiel"), "jamais le texte");
        assert!(account.remove("$ev1"));
        assert!(!account.remove("$ev1"));
        let ids: Vec<String> = account.refs().into_iter().map(|saved| saved.event_id).collect();
        assert_eq!(ids, ["$ev2", "$ev3"]);
        assert_eq!(account.messages.len(), 3, "l'entrée illisible reste");
    }

    #[test]
    fn only_sent_messages_have_a_reference() {
        assert!(is_event_id("$ev1"));
        assert!(!is_event_id("local-1"));
    }

    /// Dossier de test, supprimé même si le test échoue.
    struct TempDir(std::path::PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Dans une vraie base du SDK (sans serveur) : la liste se relit, et aucun
    /// fichier de la base, journal compris, ne contient le texte ni l'auteur.
    /// Témoin : une valeur rangée sans chiffrement, elle, s'y lit.
    #[tokio::test]
    async fn nothing_readable_on_disk() {
        let dir =
            TempDir(std::env::temp_dir().join(format!("alpaga-saved-{}", crate::storage::random_hex(8).unwrap())));
        let client = MatrixService::build_client("http://localhost:1", &dir.0, "phrase").await.unwrap();
        let (cipher, created) = open_cipher("phrase", None).unwrap();
        client.state_store().set_custom_value_no_read(CIPHER_KEY, created.unwrap()).await.unwrap();
        let list = vec![sample("$ev1", "!a:example.org")];
        write_list(&client, &cipher, &list).await.unwrap();
        assert_eq!(read_list(&client, &cipher).await.unwrap(), list);
        client.state_store().set_custom_value_no_read(b"temoin", b"valeur-temoin-en-clair".to_vec()).await.unwrap();
        // Base encore ouverte : le journal (`-wal`) est là, avec les dernières écritures.
        let found = |secret: &[u8]| {
            std::fs::read_dir(&dir.0).unwrap().flatten().any(|entry| {
                // Un fichier peut disparaître entre-temps (fermeture d'une connexion).
                std::fs::read(entry.path())
                    .is_ok_and(|bytes| bytes.windows(secret.len()).any(|window| window == secret))
            })
        };
        assert!(found(b"valeur-temoin-en-clair"), "le témoin doit se lire");
        for secret in ["confidentiel", "@alice:example.org", "!a:example.org"] {
            assert!(!found(secret.as_bytes()), "{secret} lisible sur le disque");
        }
        drop(client);
    }
}
