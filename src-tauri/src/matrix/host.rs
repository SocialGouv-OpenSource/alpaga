//! Ce que le service Matrix demande à l'app autour de lui : prévenir
//! l'interface, le dossier des bases locales, le navigateur, le trousseau et
//! la pastille.
//! Dans l'app, c'est Tauri ([`AppHandle`]). Dans les tests, c'est un faux, sans
//! fenêtre, sans navigateur et sans trousseau (`session_tests.rs`). Dans le
//! terminal, c'est la TUI (`tui/`), qui compile le moteur sans Tauri.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, Result};
use serde::Serialize;
#[cfg(not(sans_tauri))]
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    matrix::URL_SCHEME,
    notifications::{Alerts, Unread},
    storage::{self, StoredSession},
};

pub trait Host: Send + Sync {
    /// Événement pour l'interface, déjà en JSON.
    fn emit_json(&self, event: &str, json: String) -> Result<()>;
    /// Dossier de données de l'app (bases locales dans `stores/`).
    fn data_dir(&self) -> Result<PathBuf>;
    /// Ouvre une page dans le navigateur : la page de connexion du serveur.
    fn open_browser(&self, url: &str) -> Result<()>;
    /// L'adresse où le navigateur rend la connexion, avec son code `state`.
    /// Dans l'app, le lien `fr.gouv.social.alpaga://sso?…` (voir
    /// [`URL_SCHEME`]) ; la TUI répond sur une adresse locale, puis passe la
    /// réponse à `open_url` réécrite en ce lien (#762).
    fn sso_redirect(&self, state: &str) -> Result<String> {
        Ok(format!("{URL_SCHEME}://sso?state={state}"))
    }
    /// Session enregistrée dans le trousseau.
    fn load_session(&self) -> Result<Option<StoredSession>>;
    fn save_session(&self, session: &StoredSession) -> Result<()>;
    fn clear_session(&self);
    /// Dossier où vont les pièces jointes enregistrées : Téléchargements.
    fn download_dir(&self) -> Result<PathBuf>;
    /// Montre un fichier dans son dossier (Finder, Explorateur…).
    fn reveal(&self, path: &Path) -> Result<()>;
    /// Pastille de l'app, d'après les non-lus de la liste des salons. Peut
    /// attendre le fil principal : le moteur l'appelle hors de ses tâches
    /// (`badge_task`).
    fn set_badge(&self, unread: Unread);
    /// Le binaire d'iterion installé sur ce poste, relu et comparé à son
    /// épinglage (#1021) : la synthèse le lance. Une erreur s'il n'est pas
    /// installé, ou n'est plus celui épinglé. Bloquant.
    #[cfg(all(desktop, not(sans_tauri)))]
    fn engine(&self) -> Result<PathBuf>;
    /// Ouvre, ou ramène devant en la relisant, la fenêtre où l'agent confirme
    /// l'adresse du service de synthèse en attente (`digest_confirm.rs`).
    /// Elle n'existe que dans l'app.
    fn confirm_address(&self) -> Result<()> {
        Err(anyhow::anyhow!("La confirmation de l'adresse du service de synthèse n'existe que dans l'app de bureau."))
    }
}

impl dyn Host {
    /// Événement pour l'interface.
    pub(crate) fn emit(&self, event: &str, payload: impl Serialize) -> Result<()> {
        self.emit_json(event, serde_json::to_string(&payload)?)
    }
}

#[cfg(not(sans_tauri))]
impl Host for AppHandle {
    fn emit_json(&self, event: &str, json: String) -> Result<()> {
        Ok(Emitter::emit_str(self, event, json)?)
    }

    fn data_dir(&self) -> Result<PathBuf> {
        self.path().app_data_dir().context("dossier de données introuvable")
    }

    fn open_browser(&self, url: &str) -> Result<()> {
        crate::browser::open(self, url)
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

    fn download_dir(&self) -> Result<PathBuf> {
        self.path().download_dir().context("dossier Téléchargements introuvable")
    }

    fn reveal(&self, path: &Path) -> Result<()> {
        tauri_plugin_opener::reveal_item_in_dir(path).context("ouverture du dossier")
    }

    fn set_badge(&self, unread: Unread) {
        if let Some(alerts) = self.try_state::<Arc<Alerts>>() {
            alerts.set_badge(unread);
        }
    }

    #[cfg(desktop)]
    fn engine(&self) -> Result<PathBuf> {
        crate::iterion::workflow::installed(self)
    }

    fn confirm_address(&self) -> Result<()> {
        crate::digest_confirm::open(self)
    }
}
