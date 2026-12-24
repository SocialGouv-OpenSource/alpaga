//! Le plein écran d'un onglet, et la veille de l'écran pendant ce temps.
//!
//! Sur Mac, c'est le plein écran « simple » : la fenêtre couvre l'écran sans
//! ouvrir d'Espace. Il prend effet tout de suite, dans les deux sens, ce qui
//! compte ici : une notification cliquée ou une fermeture doit en sortir avant
//! de montrer autre chose. Si la fenêtre est déjà en plein écran par le bouton
//! vert, il ne change rien, et n'y touche pas en sortant : seule la barre se
//! retire, puis revient.
//!
//! Le Dock n'y vient pas avec la souris : la page a ses commandes jusqu'au bord de
//! l'écran. macOS ne tient ce choix que pendant qu'Alpaga est l'app active : avec une
//! autre devant, sur un second écran par exemple, le Dock peut revenir sur la page.
//! Prouvé dans une vraie app sur puce Apple, macOS 26.7.3 ; pas sur Intel (#1250).
//!
//! Sous Windows, la fenêtre perd ses bords et couvre l'écran où elle est ;
//! Windows lui rend ensuite sa place exacte, normale ou agrandie.

#[cfg(target_os = "macos")]
mod native {
    use std::cell::RefCell;

    use objc2::{
        class, msg_send,
        rc::Retained,
        runtime::{AnyObject, ProtocolObject},
    };
    use objc2_foundation::{NSActivityOptions, NSObjectProtocol, NSProcessInfo, NSString};
    use tauri::{AppHandle, Manager};

    thread_local! {
        /// Tant qu'il est tenu, l'écran ne se met pas en veille. Sans droit
        /// particulier : c'est ce que fait un lecteur vidéo.
        static AWAKE: RefCell<Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>> = const { RefCell::new(None) };
    }

    // `NSApplicationPresentationOptions`. Au repos : le Dock, ou la barre des menus, paraît quand
    // la souris va à lui.
    const DOCK_AT_REST: usize = 1 << 0;
    const NO_DOCK: usize = 1 << 1;
    const MENU_BAR_AT_REST: usize = 1 << 2;

    /// Les options du plein écran simple (`tao`), sans aucun Dock. Rien pour toute autre
    /// combinaison : le plein écran du bouton vert, ou une fenêtre ordinaire, n'est pas à nous.
    fn without_dock(asked: usize) -> Option<usize> {
        (asked == DOCK_AT_REST | MENU_BAR_AT_REST).then_some(NO_DOCK | MENU_BAR_AT_REST)
    }

    /// Retire le Dock. En sortant, `tao` rend les options d'avant l'entrée.
    fn remove_dock() {
        // SAFETY : l'app existe, et on est sur son fil principal. macOS refuse par une exception,
        // qui fermerait l'app, une combinaison qu'il n'admet pas : celle-ci est prouvée sur puce Apple,
        // macOS 26.7.3 ; pas sur Intel (#1250).
        unsafe {
            let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
            let asked: usize = msg_send![&*app, presentationOptions];
            if let Some(options) = without_dock(asked) {
                let () = msg_send![&*app, setPresentationOptions: options];
            }
        }
    }

    /// Sur le fil principal.
    pub fn enter(app: &AppHandle) {
        set(app, true);
        remove_dock();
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

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Seules les options du plein écran simple changent. Toutes les autres restent telles
        /// quelles : aucune, celles du bouton vert, et chaque combinaison possible.
        #[test]
        fn seul_le_plein_ecran_simple_perd_le_dock() {
            assert_eq!((DOCK_AT_REST, NO_DOCK, MENU_BAR_AT_REST), (0x1, 0x2, 0x4));
            assert_eq!(without_dock(0x5), Some(0x6));
            // 0x400 : le plein écran du bouton vert, qui masque aussi le Dock et la barre au repos.
            assert_eq!([0, 0x400, 0x405].map(without_dock), [None; 3]);
            assert!((0..1 << 16).filter(|asked| *asked != 0x5).all(|asked| without_dock(asked).is_none()));
            // Déjà sans Dock : une seconde entrée ne change rien.
            assert_eq!(without_dock(0x6), None);
        }

        /// Le Dock se retire une fois la fenêtre en plein écran : avant, les options de `tao`
        /// n'y sont pas encore, et il garderait les nôtres pour la sortie.
        #[test]
        fn le_dock_se_retire_apres_l_entree() {
            let source = include_str!("ecran.rs");
            let enter = source.split("pub fn enter(app: &AppHandle) {").nth(1).unwrap();
            let entered = enter.find("set(app, true);").unwrap();
            assert!(entered < enter.find("remove_dock();").unwrap());
        }
    }
}

#[cfg(windows)]
mod native {
    use std::cell::Cell;

    use tauri::{AppHandle, Manager};
    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState};

    thread_local! {
        /// La fenêtre était déjà en plein écran : en sortir n'est pas à nous.
        static BEFORE: Cell<bool> = const { Cell::new(false) };
    }

    /// Sur le fil principal : la demande de garder l'écran allumé vaut pour le fil
    /// qui la fait, tant qu'il ne la retire pas.
    pub fn enter(app: &AppHandle) {
        let already = app.get_webview_window("main").is_some_and(|window| window.is_fullscreen().unwrap_or(false));
        BEFORE.set(already);
        if !already {
            set(app, true);
        }
        // SAFETY : un appel sans pointeur.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED) };
    }

    /// Sur le fil principal.
    pub fn leave(app: &AppHandle) {
        if !BEFORE.take() {
            set(app, false);
        }
        // SAFETY : un appel sans pointeur.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }

    fn set(app: &AppHandle, on: bool) {
        let Some(window) = app.get_webview_window("main") else { return };
        if let Err(error) = window.set_fullscreen(on) {
            tracing::warn!("coque : plein écran inchangé : {error}");
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod native {
    use tauri::AppHandle;

    pub fn enter(_app: &AppHandle) {}
    pub fn leave(_app: &AppHandle) {}
}

pub use native::{enter, leave};
