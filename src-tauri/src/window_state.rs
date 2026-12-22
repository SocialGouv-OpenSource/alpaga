//! Bureau : la fenêtre principale rouvre à sa taille et à sa place (#777).
//!
//! Le greffon officiel `tauri-plugin-window-state` (accord d'ALPAGA du
//! 2026-12-21) retient la taille, la position, l'état agrandi et le plein
//! écran dans `.window-state.json`, dans le dossier de configuration de l'app.
//! Il les rend à la création de la fenêtre. Une position sur un écran débranché
//! depuis est ignorée : le système place alors la fenêtre.

use tauri::{AppHandle, Runtime, plugin::TauriPlugin};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

/// Ce qui est retenu. Ni la visibilité, sinon une fenêtre fermée (Alpaga reste
/// dans la barre des menus) resterait cachée au lancement suivant, ni les
/// décorations, fixées par tauri.conf.json.
pub(crate) const FLAGS: StateFlags =
    StateFlags::SIZE.union(StateFlags::POSITION).union(StateFlags::MAXIMIZED).union(StateFlags::FULLSCREEN);

pub(crate) fn plugin<R: Runtime>() -> TauriPlugin<R> {
    tauri_plugin_window_state::Builder::new().with_state_flags(FLAGS).build()
}

/// Écrit l'état sur le disque. Le greffon le fait seul à la sortie normale ;
/// on le fait aussi quand la fenêtre se ferme ou se range, et avant une mise
/// à jour : sous Windows, l'installateur arrête l'app sans passer par cette sortie.
pub(crate) fn save<R: Runtime>(app: &AppHandle<R>) {
    if let Err(e) = app.save_window_state(FLAGS) {
        tracing::warn!("taille et place de la fenêtre non enregistrées : {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une fenêtre fermée à l'arrière-plan s'ouvre quand même au lancement suivant.
    #[test]
    fn la_visibilite_n_est_pas_retenue() {
        assert!(!FLAGS.contains(StateFlags::VISIBLE));
        assert!(!FLAGS.contains(StateFlags::DECORATIONS));
        assert!(
            FLAGS.contains(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED | StateFlags::FULLSCREEN)
        );
    }
}
