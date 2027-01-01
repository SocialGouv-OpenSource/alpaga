//! Essai de la relance (#1901) : après une mise à jour, Alpaga doit se relancer
//! tout seul. Sur Mac, il restait figé (#1899), et l'essai de mise à jour de la
//! CI, qui fermait l'app lui-même, ne le voyait pas.
//!
//! Lancée avec la variable d'environnement `ALPAGA_ESSAI_RELANCE=<fichier>`,
//! l'app s'ouvre comme d'habitude. Dès que ce fichier existe, elle l'efface et
//! se relance par le même chemin qu'après une installation
//! (`updates::relaunch`). C'est à l'essai (`outils/essai-mise-a-jour-mac.sh`) de mesurer le temps que met la
//! nouvelle app à s'ouvrir.
//!
//! Les deux conditions du blocage sont réunies, sans serveur ni session :
//!
//! - la relance est demandée par une tâche que l'horloge du moteur vient de
//!   réveiller, donc depuis le fil qui sert cette horloge ;
//! - la sortie attend une réponse qui ne vient pas, jusqu'au bout de son délai,
//!   comme la position lue d'un canal ouvert quand le serveur ne répond pas.
//!
//! Sans la variable, rien de tout cela n'existe. Le fichier effacé, l'app
//! relancée ne se relance pas à son tour, même si elle reçoit la variable.

use std::{path::PathBuf, sync::OnceLock, time::Duration};

use tauri::AppHandle;

/// La variable d'environnement : le chemin du fichier qui demande la relance.
const VARIABLE: &str = "ALPAGA_ESSAI_RELANCE";
/// Entre deux regards sur le fichier.
const LOOK: Duration = Duration::from_millis(250);
/// Ce qu'attend la sortie : autant que la position lue (`RunEvent::Exit`).
const SILENCE: Duration = Duration::from_secs(2);

static SIGNAL: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Le fichier attendu, si l'app est lancée pour l'essai.
fn signal() -> Option<&'static PathBuf> {
    SIGNAL.get_or_init(|| std::env::var_os(VARIABLE).filter(|path| !path.is_empty()).map(PathBuf::from)).as_ref()
}

/// Au lancement : attend le fichier, puis relance l'app. Sans effet hors de l'essai.
pub fn watch(app: &AppHandle) {
    let Some(signal) = signal() else { return };
    tracing::info!("essai de la relance : en attente du signal");
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while !signal.exists() {
            tokio::time::sleep(LOOK).await;
        }
        // S'il restait là, l'app se relancerait sans fin.
        if let Err(e) = std::fs::remove_file(signal) {
            tracing::warn!("essai de la relance : signal non effacé, pas de relance : {e}");
            return;
        }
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
}
