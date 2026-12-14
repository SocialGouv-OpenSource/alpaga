//! Ce que le service Matrix demande à l'app autour de lui : prévenir
//! l'interface, le dossier des bases locales, le navigateur et le trousseau.
//! Dans l'app, c'est Tauri ([`AppHandle`]). Dans les tests, c'est un faux, sans
//! fenêtre, sans navigateur et sans trousseau (`session_tests.rs`).

use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::storage::{self, StoredSession};

pub(crate) trait Host: Send + Sync {
    /// Événement pour l'interface, déjà en JSON.
    fn emit_json(&self, event: &str, json: String) -> Result<()>;
    /// Dossier de données de l'app (bases locales dans `stores/`).
    fn data_dir(&self) -> Result<PathBuf>;
    /// Ouvre une page dans le navigateur : la page de connexion du serveur.
    fn open_browser(&self, url: &str) -> Result<()>;
    /// Session enregistrée dans le trousseau.
    fn load_session(&self) -> Result<Option<StoredSession>>;
    fn save_session(&self, session: &StoredSession) -> Result<()>;
    fn clear_session(&self);
    /// iPhone : demande à Apple le jeton des notifications push (`push.rs`).
    /// Rien par défaut : le faux des tests n'a pas de notifications.
    #[cfg(target_os = "ios")]
    fn register_push(&self) {}
}

impl dyn Host {
    /// Événement pour l'interface.
    pub(crate) fn emit(&self, event: &str, payload: impl Serialize) -> Result<()> {
        self.emit_json(event, serde_json::to_string(&payload)?)
    }
}

impl Host for AppHandle {
    fn emit_json(&self, event: &str, json: String) -> Result<()> {
        Ok(Emitter::emit_str(self, event, json)?)
    }

    fn data_dir(&self) -> Result<PathBuf> {
        self.path().app_data_dir().context("dossier de données introuvable")
    }

    fn open_browser(&self, url: &str) -> Result<()> {
        self.opener().open_url(url, None::<&str>).context("ouverture du navigateur")
    }

    fn load_session(&self) -> Result<Option<StoredSession>> {
        storage::load()
    }

    fn save_session(&self, session: &StoredSession) -> Result<()> {
        storage::save(session)
    }

    fn clear_session(&self) {
        storage::clear();
    }

    #[cfg(target_os = "ios")]
    fn register_push(&self) {
        crate::push::register(self);
    }
}
