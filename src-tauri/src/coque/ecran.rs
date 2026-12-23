//! Le plein écran d'un onglet, et la veille de l'écran pendant ce temps.
//!
//! Sur Mac, c'est le plein écran « simple » : la fenêtre couvre l'écran sans
//! ouvrir d'Espace. Il prend effet tout de suite, dans les deux sens, ce qui
//! compte ici : une notification cliquée ou une fermeture doit en sortir avant
//! de montrer autre chose. Si la fenêtre est déjà en plein écran par le bouton
//! vert, il ne change rien, et n'y touche pas en sortant : seule la barre se
//! retire, puis revient.

#[cfg(target_os = "macos")]
mod native {
    use std::cell::RefCell;

    use objc2::{rc::Retained, runtime::ProtocolObject};
    use objc2_foundation::{NSActivityOptions, NSObjectProtocol, NSProcessInfo, NSString};
    use tauri::{AppHandle, Manager};

    thread_local! {
        /// Tant qu'il est tenu, l'écran ne se met pas en veille. Sans droit
        /// particulier : c'est ce que fait un lecteur vidéo.
        static AWAKE: RefCell<Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>> = const { RefCell::new(None) };
    }

    /// Sur le fil principal.
    pub fn enter(app: &AppHandle) {
        set(app, true);
        AWAKE.with(|awake| {
            awake.borrow_mut().get_or_insert_with(|| {
                let options = NSActivityOptions::IdleDisplaySleepDisabled | NSActivityOptions::UserInitiated;
                let reason = NSString::from_str("Un onglet en plein écran");
                NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &reason)
            });
        });
    }

    /// Sur le fil principal.
    pub fn leave(app: &AppHandle) {
        set(app, false);
        if let Some(awake) = AWAKE.with(|awake| awake.borrow_mut().take()) {
            // SAFETY : le jeton rendu par `beginActivityWithOptions:reason:`, une seule fois.
            unsafe { NSProcessInfo::processInfo().endActivity(&awake) };
        }
    }

    fn set(app: &AppHandle, on: bool) {
        let Some(window) = app.get_webview_window("main") else { return };
        if let Err(error) = window.set_simple_fullscreen(on) {
            tracing::warn!("coque : plein écran inchangé : {error}");
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod native {
    use tauri::AppHandle;

    pub fn enter(_app: &AppHandle) {}
    pub fn leave(_app: &AppHandle) {}
}

pub use native::{enter, leave};
