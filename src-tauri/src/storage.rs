//! Session enregistrée dans le trousseau du système (Trousseau macOS,
//! Gestionnaire d'identification Windows). Rien de secret n'est écrit en clair
//! sur le disque : la base locale SQLite est chiffrée avec une phrase secrète
//! qui ne vit que dans le trousseau.

use anyhow::Result;
use keyring::Entry;
use matrix_sdk::authentication::matrix::MatrixSession;
use serde::{Deserialize, Serialize};

const SERVICE: &str = "fr.gouv.social.causerie";
const ACCOUNT: &str = "session";

#[derive(Clone, Serialize, Deserialize)]
pub struct StoredSession {
    /// URL du serveur Matrix, par ex. `https://matrix.agent.social.tchap.gouv.fr`.
    pub homeserver: String,
    pub session: MatrixSession,
    /// Phrase secrète de la base locale chiffrée.
    pub passphrase: String,
    /// Dossier de la base locale, sous `stores/`.
    pub store_id: String,
}

pub fn load() -> Result<Option<StoredSession>> {
    match Entry::new(SERVICE, ACCOUNT)?.get_password() {
        Ok(json) => Ok(Some(serde_json::from_str(&json)?)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn save(session: &StoredSession) -> Result<()> {
    Entry::new(SERVICE, ACCOUNT)?.set_password(&serde_json::to_string(session)?)?;
    Ok(())
}

pub fn clear() {
    if let Ok(entry) = Entry::new(SERVICE, ACCOUNT) {
        let _ = entry.delete_credential();
    }
}

/// Chaîne aléatoire en hexadécimal (`bytes` octets d'entropie).
pub fn random_hex(bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| anyhow::anyhow!("aléa indisponible : {e}"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}
