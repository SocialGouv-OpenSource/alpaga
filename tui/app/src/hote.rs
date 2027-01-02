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
//! - Le serveur rend la connexion à une adresse locale, que la TUI écoute
//!   (`liens::RetourLocal`, #762), et non au lien de l'app de bureau.

use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

use alpaga_moteur::{Host, notifications::Unread, storage::StoredSession};
use anyhow::{Context, Result, anyhow};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::liens::{DELAI_RETOUR, RetourLocal};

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
    /// Où vont les retours de connexion reçus à l'adresse locale. Sans lui
    /// (les essais), le serveur rend la connexion au lien de l'app.
    retours: Mutex<Option<UnboundedSender<url::Url>>>,
}

impl Hote {
    /// L'hôte de la TUI, et les événements du moteur.
    pub fn systeme() -> Result<(Self, UnboundedReceiver<Evenement>)> {
        let dossier = dossier_de_donnees()?;
        let (envoi, recus) = unbounded_channel();
        Ok((Self { dossier, envoi, trousseau: Trousseau::Systeme, navigateur: true, retours: Mutex::new(None) }, recus))
    }

    /// Pour les essais : un dossier donné, la session en mémoire, sans navigateur.
    /// Pour renvoyer à l'écran une réponse du moteur qui n'est pas un
    /// événement (les résultats d'une recherche).
    pub fn emetteur(&self) -> UnboundedSender<Evenement> {
        self.envoi.clone()
    }

    pub fn essai(dossier: PathBuf) -> (Self, UnboundedReceiver<Evenement>) {
        let (envoi, recus) = unbounded_channel();
        let trousseau = Trousseau::Memoire(Mutex::new(None));
        (Self { dossier, envoi, trousseau, navigateur: false, retours: Mutex::new(None) }, recus)
    }

    /// Les retours de connexion reçus à l'adresse locale, réécrits en lien
    /// de l'app : à passer à `MatrixService::open_url`.
    pub fn retours(&self) -> UnboundedReceiver<url::Url> {
        let (envoi, recus) = unbounded_channel();
        *self.retours.lock().unwrap() = Some(envoi);
        recus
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

/// Les réglages de la TUI, gardés d'un lancement à l'autre : un fichier vide du
/// dossier de données quand le réglage est actif. Ceux du bureau restent dans
/// l'app de bureau.
#[derive(Clone, Copy, Debug)]
pub enum Reglage {
    /// « Ne pas déranger » (#949).
    Silence,
    /// Signaler aux autres qu'on écrit (#1076).
    SignalerLaSaisie,
    /// L'information sur les rapports d'erreur a été donnée (#1697).
    RapportsAnnonces,
}

impl Reglage {
    fn fichier(self, dossier: &Path) -> PathBuf {
        dossier.join(match self {
            Self::Silence => "ne-pas-deranger",
            Self::SignalerLaSaisie => "signaler-la-saisie",
            Self::RapportsAnnonces => "rapports-annonces",
        })
    }

    pub fn lire(self, dossier: &Path) -> bool {
        self.fichier(dossier).exists()
    }

    pub fn garder(self, dossier: &Path, actif: bool) {
        let fichier = self.fichier(dossier);
        let fait = if actif { std::fs::write(fichier, b"") } else { std::fs::remove_file(fichier) };
        if let Err(e) = fait {
            tracing::warn!("réglage {self:?} non gardé : {e}");
        }
    }
}

/// Là où le moteur enregistre les pièces jointes.
pub(crate) fn telechargements() -> Result<PathBuf> {
    dirs::download_dir().context("dossier Téléchargements introuvable")
}

/// Ouvre une adresse ou un dossier avec le programme du système, sans attendre.
/// L'adresse est un argument, jamais passée à un shell.
pub(crate) fn ouvrir(cible: &str) -> Result<()> {
    let mut enfant = lancer(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }, cible)?;
    std::thread::spawn(move || enfant.wait());
    Ok(())
}

/// Comme [`ouvrir`], en attendant un peu : un système sans application pour ce
/// fichier le dit par un échec. Bloquant.
pub(crate) fn ouvrir_un_fichier(cible: &str) -> Result<()> {
    reussir(lancer(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }, cible)?)
}

/// `xdg-open` peut durer autant que l'application : sans échec rapide, c'est ouvert.
fn reussir(mut enfant: Child) -> Result<()> {
    let limite = Instant::now() + Duration::from_secs(3);
    while Instant::now() < limite {
        match enfant.try_wait()? {
            Some(fin) if fin.success() => return Ok(()),
            Some(_) => return Err(anyhow!("aucune application de ce poste ne l’a ouvert")),
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    std::thread::spawn(move || enfant.wait());
    Ok(())
}

fn lancer(programme: &str, cible: &str) -> Result<Child> {
    Command::new(programme)
        .arg(cible)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("{programme} introuvable"))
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

    fn sso_redirect(&self, state: &str) -> Result<String> {
        let lien_de_l_app = || format!("{}://sso?state={state}", alpaga_moteur::matrix::URL_SCHEME);
        let Some(envoi) = self.retours.lock().unwrap().clone() else { return Ok(lien_de_l_app()) };
        let retour = match RetourLocal::ouvrir(state) {
            Ok(retour) => retour,
            Err(e) => {
                tracing::warn!("pas d'adresse locale, retour par le lien de l'app : {e:#}");
                return Ok(lien_de_l_app());
            }
        };
        let adresse = retour.adresse()?;
        tokio::spawn(async move {
            match retour.attendre(DELAI_RETOUR).await {
                Ok(lien) => {
                    let _ = envoi.send(lien);
                }
                Err(e) => tracing::warn!("retour local de la connexion : {e:#}"),
            }
        });
        Ok(adresse)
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
        telechargements()
    }

    fn reveal(&self, path: &Path) -> Result<()> {
        let dossier = path.parent().unwrap_or(path);
        ouvrir(&dossier.to_string_lossy())
    }

    /// Pas de pastille dans le terminal : les non-lus sont dans la liste.
    fn set_badge(&self, _unread: Unread) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `false` et `true` tiennent la place d'`open` : rien ne s'ouvre vraiment.
    #[test]
    fn sans_application_l_ouverture_echoue() {
        let dit = reussir(lancer("false", "note.pdf").unwrap()).unwrap_err().to_string();
        assert!(dit.contains("aucune application"), "{dit}");
        assert!(reussir(lancer("true", "note.pdf").unwrap()).is_ok());
        assert!(lancer("alpaga-commande-absente", "note.pdf").unwrap_err().to_string().contains("introuvable"));
    }
}
