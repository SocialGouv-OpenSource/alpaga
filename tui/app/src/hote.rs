//! L'hôte du moteur dans le terminal : ce que l'app fait par Tauri
//! (`src-tauri/src/matrix/host.rs`), sans fenêtre.
//!
//! - Les événements du moteur partent dans un canal, que la boucle de l'écran lit.
//! - **Un appareil à part** : son dossier de données (`alpaga-tui`) et son
//!   entrée du trousseau (compte `session-terminal`). La base locale est
//!   chiffrée comme dans l'app, avec sa phrase secrète dans le trousseau. Elle
//!   n'est jamais celle de l'app de bureau : deux processus sur la même base la
//!   corrompraient.
//! - Le navigateur s'ouvre par `open` (Mac) ou `xdg-open` (Linux). Sans lui, la
//!   connexion attend quand même : l'écran donne le lien à copier.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};

use alpaga_moteur::{Host, notifications::Unread, storage::StoredSession};
use anyhow::{Context, Result, anyhow};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Entrée du trousseau : le service de l'app, un compte à part.
const SERVICE: &str = "fr.gouv.social.alpaga";
const COMPTE: &str = "session-terminal";

/// Un événement du moteur pour l'écran : son nom et son contenu JSON.
#[derive(Debug)]
pub struct Evenement {
    pub nom: String,
    pub json: String,
}

enum Trousseau {
    /// Le trousseau du système (Trousseau macOS, Secret Service sous Linux).
    Systeme,
    /// En mémoire : pour les essais, jamais le vrai trousseau.
    Memoire(Mutex<Option<StoredSession>>),
}

pub struct Hote {
    dossier: PathBuf,
    envoi: UnboundedSender<Evenement>,
    trousseau: Trousseau,
    /// Faux pour les essais : aucune page ne s'ouvre.
    navigateur: bool,
}

impl Hote {
    /// L'hôte de la TUI, et les événements du moteur.
    pub fn systeme() -> Result<(Self, UnboundedReceiver<Evenement>)> {
        let dossier = dossier_de_donnees()?;
        let (envoi, recus) = unbounded_channel();
        Ok((Self { dossier, envoi, trousseau: Trousseau::Systeme, navigateur: true }, recus))
    }

    /// Pour les essais : un dossier donné, la session en mémoire, sans navigateur.
    /// Pour renvoyer à l'écran une réponse du moteur qui n'est pas un
    /// événement (les résultats d'une recherche).
    pub fn emetteur(&self) -> UnboundedSender<Evenement> {
        self.envoi.clone()
    }

    pub fn essai(dossier: PathBuf) -> (Self, UnboundedReceiver<Evenement>) {
        let (envoi, recus) = unbounded_channel();
        (Self { dossier, envoi, trousseau: Trousseau::Memoire(Mutex::new(None)), navigateur: false }, recus)
    }

    pub fn dossier(&self) -> &Path {
        &self.dossier
    }
}

/// Le dossier de données de la TUI : `~/Library/Application Support/alpaga-tui`
/// sur Mac, `~/.local/share/alpaga-tui` sous Linux.
pub fn dossier_de_donnees() -> Result<PathBuf> {
    Ok(dirs::data_dir().context("dossier de données introuvable")?.join("alpaga-tui"))
}

/// Ouvre une adresse ou un dossier avec le programme du système, sans attendre.
/// L'adresse est un argument, jamais passée à un shell.
fn ouvrir(cible: &str) -> Result<()> {
    let programme = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut enfant = Command::new(programme)
        .arg(cible)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("{programme} introuvable"))?;
    std::thread::spawn(move || enfant.wait());
    Ok(())
}

impl Host for Hote {
    fn emit_json(&self, event: &str, json: String) -> Result<()> {
        // Écran fermé : plus personne à prévenir.
        let _ = self.envoi.send(Evenement { nom: event.to_owned(), json });
        Ok(())
    }

    fn data_dir(&self) -> Result<PathBuf> {
        Ok(self.dossier.clone())
    }

    fn open_browser(&self, url: &str) -> Result<()> {
        if !self.navigateur {
            return Err(anyhow!("pas de navigateur dans les essais"));
        }
        ouvrir(url)
    }

    fn load_session(&self) -> Result<Option<StoredSession>> {
        match &self.trousseau {
            Trousseau::Memoire(session) => Ok(session.lock().unwrap().clone()),
            Trousseau::Systeme => match keyring::Entry::new(SERVICE, COMPTE)?.get_password() {
                Ok(json) => Ok(Some(serde_json::from_str(&json)?)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(e.into()),
            },
        }
    }

    fn save_session(&self, session: &StoredSession) -> Result<()> {
        match &self.trousseau {
            Trousseau::Memoire(gardee) => {
                *gardee.lock().unwrap() = Some(session.clone());
                Ok(())
            }
            // L'erreur de keyring reste lisible par le moteur : sans trousseau
            // (`storage::missing_keyring`), la session dure le temps du lancement.
            Trousseau::Systeme => {
                keyring::Entry::new(SERVICE, COMPTE)?.set_password(&serde_json::to_string(session)?)?;
                Ok(())
            }
        }
    }

    fn clear_session(&self) {
        match &self.trousseau {
            Trousseau::Memoire(gardee) => *gardee.lock().unwrap() = None,
            Trousseau::Systeme => {
                if let Ok(entree) = keyring::Entry::new(SERVICE, COMPTE) {
                    let _ = entree.delete_credential();
                }
            }
        }
    }

    fn download_dir(&self) -> Result<PathBuf> {
        dirs::download_dir().context("dossier Téléchargements introuvable")
    }

    fn reveal(&self, path: &Path) -> Result<()> {
        let dossier = path.parent().unwrap_or(path);
        ouvrir(&dossier.to_string_lossy())
    }

    /// Pas de pastille dans le terminal : les non-lus sont dans la liste.
    fn set_badge(&self, _unread: Unread) {}
}
