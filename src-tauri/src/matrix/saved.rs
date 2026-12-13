//! Messages enregistrés (#101), rangés dans la base locale du compte.
//!
//! La base du SDK chiffre ses propres données, mais pas les valeurs qu'une
//! application range à côté (`set_custom_value`) : seule leur clé est hachée.
//! La liste est donc chiffrée ici, avec l'outil du SDK (`StoreCipher`) : une
//! clé aléatoire, gardée dans la base et protégée par la phrase de passe de la
//! session (dans le trousseau). Chaque compte a sa liste, et elle disparaît avec
//! la base à la déconnexion.

use std::path::PathBuf;

use matrix_sdk::{Client, RoomState};
use matrix_sdk_store_encryption::StoreCipher;
use serde::{Deserialize, Serialize};
use tokio::sync::MutexGuard;

use super::{Arc, Context, MatrixService, Result, RoomId};

/// La liste, chiffrée.
const LIST_KEY: &[u8] = b"alpaga.saved";
/// La clé qui chiffre la liste, elle-même chiffrée par la phrase de passe.
const CIPHER_KEY: &[u8] = b"alpaga.saved.cipher";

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

/// La clé de la liste, ouverte pour la base d'une session.
pub(crate) struct Cipher {
    store_dir: PathBuf,
    cipher: Arc<StoreCipher>,
}

#[tauri::command]
pub async fn saved_list(service: tauri::State<'_, Arc<MatrixService>>) -> Result<Vec<SavedMessage>, String> {
    service.inner().clone().saved_list().await.map_err(crate::fail)
}

#[tauri::command]
pub async fn saved_set(service: tauri::State<'_, Arc<MatrixService>>, list: Vec<SavedMessage>) -> Result<(), String> {
    service.inner().clone().saved_set(list).await.map_err(crate::fail)
}

#[tauri::command]
pub async fn saved_import(
    service: tauri::State<'_, Arc<MatrixService>>,
    legacy: Vec<serde_json::Value>,
) -> Result<Vec<SavedMessage>, String> {
    service.inner().clone().saved_import(legacy).await.map_err(crate::fail)
}

impl MatrixService {
    /// La liste du compte connecté ; vide s'il n'a encore rien enregistré.
    pub async fn saved_list(self: Arc<Self>) -> Result<Vec<SavedMessage>> {
        self.saved_store().await?.read().await
    }

    /// Remplace la liste du compte connecté.
    pub async fn saved_set(self: Arc<Self>, list: Vec<SavedMessage>) -> Result<()> {
        self.saved_store().await?.write(&list).await
    }

    /// Reprend la liste que l'interface gardait en clair avant #101, et rend la
    /// liste complète. Un autre compte du poste a pu la faire : seuls passent les
    /// messages des salons où ce compte est. Les entrées illisibles sont laissées.
    pub async fn saved_import(self: Arc<Self>, legacy: Vec<serde_json::Value>) -> Result<Vec<SavedMessage>> {
        let store = self.saved_store().await?;
        let joined = |room_id: &str| {
            RoomId::parse(room_id)
                .ok()
                .and_then(|id| store.client.get_room(&id))
                .is_some_and(|room| room.state() == RoomState::Joined)
        };
        let list = merge_legacy(store.read().await?, legacy, joined);
        store.write(&list).await?;
        Ok(list)
    }

    /// Ouvre la liste du compte connecté pour une opération. La clé est lue dans
    /// la base, ou créée au premier usage, puis gardée en mémoire jusqu'à la fin
    /// de la session.
    async fn saved_store(&self) -> Result<SavedStore<'_>> {
        let (client, store_dir, passphrase) = {
            let active = self.active.lock().await;
            let active = active.as_ref().context("non connecté")?;
            (active.client.clone(), active.store_dir.clone(), active.passphrase.clone())
        };
        let mut turn = self.saved_cipher.lock().await;
        // La clé gardée en mémoire ne vaut que pour la base de cette session.
        if let Some(open) = turn.as_ref().filter(|open| open.store_dir == store_dir) {
            let cipher = open.cipher.clone();
            return Ok(SavedStore { client, cipher, _turn: turn });
        }
        let stored = client.state_store().get_custom_value(CIPHER_KEY).await.context("lecture de la clé")?;
        // La phrase de passe passe par un dérivateur lent (PBKDF2) : hors des tâches asynchrones.
        let (cipher, created) = tauri::async_runtime::spawn_blocking(move || open_cipher(&passphrase, stored))
            .await
            .context("ouverture de la clé")??;
        if let Some(exported) = created {
            client.state_store().set_custom_value_no_read(CIPHER_KEY, exported).await.context("écriture de la clé")?;
        }
        let cipher = Arc::new(cipher);
        *turn = Some(Cipher { store_dir, cipher: cipher.clone() });
        Ok(SavedStore { client, cipher, _turn: turn })
    }
}

/// La liste du compte connecté, ouverte pour une opération. Le verrou tenu
/// jusqu'à la fin fait passer les opérations une à une : une reprise ne perd pas
/// une écriture faite pendant qu'elle lit.
struct SavedStore<'a> {
    client: Client,
    cipher: Arc<StoreCipher>,
    _turn: MutexGuard<'a, Option<Cipher>>,
}

impl SavedStore<'_> {
    async fn read(&self) -> Result<Vec<SavedMessage>> {
        read_list(&self.client, &self.cipher).await
    }

    async fn write(&self, list: &[SavedMessage]) -> Result<()> {
        write_list(&self.client, &self.cipher, list).await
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
