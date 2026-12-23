//! Les entrées d'onglets du menu de l'app, sur Mac. Elles sont actives même
//! quand le focus est dans la page d'un onglet, hors de la page du chat.
//!
//! - Réglage éteint : aucune entrée. Le menu est celui du chat, et ⌃Tab, ⌘1 à
//!   ⌘9 et ⌃W ne sont pas captés.
//! - Réglage allumé, sans onglet : les entrées sont là, inactives.
//! - Une intégration allumée qui s'ouvre seule a son entrée, « Ouvrir … »,
//!   active même sans onglet.
//! - Avec des onglets : onglet suivant et précédent, aller à l'onglet n,
//!   fermer l'onglet (inactif quand le chat est devant : il ne se ferme pas).
//!
//! `app_menu.rs` donne son menu « Fenêtre » à [`attach`] ; la coque y pose ses
//! entrées, les retire et les allume selon le réglage et les onglets.

use super::{registre::Registered, reglage::Settings};

/// Ce que le menu porte : rien, tant qu'aucune intégration du registre n'est
/// allumée ; sinon les entrées fixes, et les clés de celles qui s'ouvrent seules.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn wanted(settings: &Settings, registry: &[Registered]) -> Option<Vec<&'static str>> {
    settings.require_any(registry).ok()?;
    let openers = registry.iter().map(|(integration, _)| *integration).filter(|integration| integration.opens_alone);
    Some(openers.map(|integration| integration.key).filter(|key| settings.enabled(key)).collect())
}

#[cfg(target_os = "macos")]
mod native {
    use std::sync::Mutex;

    use tauri::{
        AppHandle, Wry,
        menu::{IsMenuItem, MenuItem, PredefinedMenuItem, Submenu},
    };

    use crate::coque::{OPEN_MENU, registre, reglage};

    /// Après « Fermer la fenêtre » et son séparateur ; le nôtre ferme le groupe.
    const POSITION: usize = 5;

    struct Entries {
        window: Submenu<Wry>,
        separator: PredefinedMenuItem<Wry>,
        next: MenuItem<Wry>,
        previous: MenuItem<Wry>,
        go: Submenu<Wry>,
        close: MenuItem<Wry>,
        /// « Ouvrir … », par clé d'intégration.
        openers: Vec<(&'static str, MenuItem<Wry>)>,
        /// Ce qui est dans le menu : rien, ou les entrées fixes et les clés
        /// des intégrations dont l'entrée « Ouvrir … » y est.
        shown: Option<Vec<&'static str>>,
    }

    impl Entries {
        /// Les entrées à poser, dans l'ordre du menu, avec celles qui ouvrent ces intégrations.
        fn items(&self, open: &[&'static str]) -> Vec<&dyn IsMenuItem<Wry>> {
            let mut items: Vec<&dyn IsMenuItem<Wry>> = vec![&self.next, &self.previous, &self.go, &self.close];
            for (_, item) in self.openers.iter().filter(|(key, _)| open.contains(key)) {
                items.push(item);
            }
            items.push(&self.separator);
            items
        }
    }

    static ENTRIES: Mutex<Option<Entries>> = Mutex::new(None);

    pub fn attach(app: &AppHandle, window: &Submenu<Wry>) -> tauri::Result<()> {
        let go = Submenu::new(app, "Aller à l’onglet", false)?;
        for rank in 1..=9 {
            let id = format!("tab-{rank}");
            go.append(&MenuItem::with_id(app, id, format!("Onglet {rank}"), true, Some(format!("Cmd+{rank}")))?)?;
        }
        let mut openers = Vec::new();
        for (integration, _) in registre::all().into_iter().filter(|(integration, _)| integration.opens_alone) {
            let id = format!("{OPEN_MENU}{}", integration.key);
            let label = format!("Ouvrir {}", integration.title);
            openers.push((integration.key, MenuItem::with_id(app, id, label, true, None::<&str>)?));
        }
        let entries = Entries {
            window: window.clone(),
            separator: PredefinedMenuItem::separator(app)?,
            next: MenuItem::with_id(app, "tab-next", "Onglet suivant", false, Some("Ctrl+Tab"))?,
            previous: MenuItem::with_id(app, "tab-previous", "Onglet précédent", false, Some("Ctrl+Shift+Tab"))?,
            go,
            close: MenuItem::with_id(app, "tab-close", "Fermer l’onglet", false, Some("Ctrl+W"))?,
            openers,
            shown: None,
        };
        *ENTRIES.lock().unwrap() = Some(entries);
        apply(app, false, false);
        Ok(())
    }

    /// Le menu ne se touche que sur le fil principal : un fil qui tiendrait le
    /// verrou en attendant le fil principal, pendant que celui-ci attend le
    /// verrou, bloquerait l'app.
    pub fn sync(app: &AppHandle, tabs: bool, closable: bool) {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || apply(&handle, tabs, closable));
    }

    /// `tabs` : il y a des onglets. `closable` : un autre onglet que le chat est devant.
    /// Sur le fil principal.
    fn apply(app: &AppHandle, tabs: bool, closable: bool) {
        let settings = reglage::current(app);
        let mut guard = ENTRIES.lock().unwrap();
        let Some(entries) = guard.as_mut() else { return };
        let wanted = super::wanted(&settings, &registre::all());
        if wanted != entries.shown {
            if let Some(shown) = entries.shown.take() {
                for item in entries.items(&shown) {
                    let _ = entries.window.remove(item);
                }
            }
            if let Some(wanted) = wanted
                && entries.window.insert_items(&entries.items(&wanted), POSITION).is_ok()
            {
                entries.shown = Some(wanted);
            }
        }
        let _ = entries.next.set_enabled(tabs);
        let _ = entries.previous.set_enabled(tabs);
        let _ = entries.go.set_enabled(tabs);
        let _ = entries.close.set_enabled(tabs && closable);
    }
}

#[cfg(not(target_os = "macos"))]
mod native {
    pub fn sync(_app: &tauri::AppHandle, _tabs: bool, _closable: bool) {}
}

#[cfg(target_os = "macos")]
pub use native::attach;
pub use native::sync;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coque::{essais, registre};

    /// Sans intégration allumée, le menu est celui du chat, même si un fichier de réglages
    /// nomme une intégration que l'app ne connaît pas, ou en nomme une sans l'allumer.
    #[test]
    fn le_menu_ne_change_qu_avec_une_integration_allumee() {
        let named = Settings::read(br#"{"tableau":true,"notes":true}"#);
        assert_eq!(wanted(&Settings::default(), &registre::all()), None);
        assert_eq!(wanted(&named, &registre::all()), None);
        let mut off = Settings::default();
        registre::all().iter().for_each(|(integration, _)| off.set(integration.key, false));
        assert_eq!(wanted(&off, &registre::all()), None);
        assert_eq!(wanted(&Settings::default(), &essais::registry()), None);
        assert_eq!(wanted(&Settings::read(br#"{"notes":true}"#), &essais::registry()), Some(vec![]));
        assert_eq!(wanted(&named, &essais::registry()), Some(vec!["tableau"]));
    }
}
