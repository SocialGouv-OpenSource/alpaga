//! Essai de la relance (#1901) : après une mise à jour, Alpaga doit se relancer
//! tout seul. Sur Mac, il restait figé (#1899), et l'essai de mise à jour de la
//! CI, qui fermait l'app lui-même, ne le voyait pas.
//!
//! Lancée avec la variable d'environnement `ALPAGA_ESSAI_RELANCE=<dossier>`,
//! l'app s'ouvre comme d'habitude. Dès que ce dossier existe, elle le retire et
//! se relance par le même chemin qu'après une installation
//! (`updates::relaunch`). Un dossier, et vide : l'app ne peut ainsi effacer
//! aucun fichier, quel que soit le chemin donné. C'est à l'essai
//! (`outils/essai-mise-a-jour-mac.sh`) de mesurer le temps que met la nouvelle
//! app à s'ouvrir.
//!
//! Les deux conditions du blocage sont réunies, sans serveur ni session :
//!
//! - la relance est demandée par une tâche que l'horloge du moteur vient de
//!   réveiller, donc depuis le fil qui sert cette horloge ;
//! - la sortie attend une réponse qui ne vient pas, jusqu'au bout de son délai,
//!   comme la position lue d'un canal ouvert quand le serveur ne répond pas.
//!
//! Sans la variable, rien de tout cela n'existe. Le dossier retiré, l'app
//! relancée ne se relance pas à son tour, même si elle reçoit la variable.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

use tauri::AppHandle;

/// La variable d'environnement : le chemin du dossier qui demande la relance.
const VARIABLE: &str = "ALPAGA_ESSAI_RELANCE";
/// Entre deux regards sur ce dossier.
const LOOK: Duration = Duration::from_millis(250);
/// Ce qu'attend la sortie : autant que la position lue (`RunEvent::Exit`).
const SILENCE: Duration = Duration::from_secs(2);

static SIGNAL: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Le dossier attendu, si l'app est lancée pour l'essai.
fn signal() -> Option<&'static PathBuf> {
    SIGNAL.get_or_init(|| std::env::var_os(VARIABLE).filter(|path| !path.is_empty()).map(PathBuf::from)).as_ref()
}

/// Prend le signal : vrai si le dossier était là, et qu'il est retiré. S'il restait, l'app se
/// relancerait sans fin : une erreur arrête donc l'essai.
fn take(signal: &Path) -> std::io::Result<bool> {
    match std::fs::remove_dir(signal) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Au lancement : attend le dossier, puis relance l'app. Sans effet hors de l'essai.
pub fn watch(app: &AppHandle) {
    let Some(signal) = signal() else { return };
    tracing::info!("essai de la relance : en attente du signal");
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(LOOK).await;
            match tauri::async_runtime::spawn_blocking(|| take(signal)).await {
                Ok(Ok(true)) => break,
                Ok(Ok(false)) => {}
                Ok(Err(e)) => return tracing::warn!("essai de la relance : signal non retiré, pas de relance : {e}"),
                Err(e) => return tracing::warn!("essai de la relance : lecture du signal interrompue : {e}"),
            }
        }
        // Le dossier a été retiré par un autre fil : c'est l'horloge qui doit réveiller celui-ci.
        tokio::time::sleep(LOOK).await;
        tracing::info!("essai de la relance : signal reçu, redémarrage");
        crate::updates::relaunch(&app);
    });
}

/// À la sortie : une réponse qui ne vient pas. Sans effet hors de l'essai.
pub async fn silent_server() {
    if signal().is_some() {
        let _ = tokio::time::timeout(SILENCE, std::future::pending::<()>()).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hors_de_l_essai_la_sortie_n_attend_rien() {
        assert!(std::env::var_os(VARIABLE).is_none(), "variable de l'essai présente dans les essais");
        assert!(signal().is_none());
        // Sans horloge dans ce moteur, attendre un délai paniquerait.
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(silent_server());
    }

    #[test]
    fn le_signal_se_prend_une_fois_et_n_efface_aucun_fichier() {
        let folder = std::env::temp_dir().join(format!("alpaga-essai-relance-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let signal = folder.join("signal");
        assert!(!take(&signal).unwrap(), "rien n'est encore demandé");
        std::fs::create_dir(&signal).unwrap();
        assert!(take(&signal).unwrap());
        assert!(!take(&signal).unwrap(), "une seule relance par signal");
        // Un fichier, ou un dossier qui en contient un, reste intact.
        let file = folder.join("fichier");
        std::fs::write(&file, "contenu").unwrap();
        assert!(take(&file).is_err());
        assert!(take(&folder).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "contenu");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
