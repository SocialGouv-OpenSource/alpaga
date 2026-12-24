//! Mac : la barre des menus d'Alpaga, en français, avec les raccourcis
//! habituels (#636). Sans elle, Tauri pose un menu par défaut en anglais.
//!
//! Les éléments du système (édition, fenêtre, masquer, quitter) sont ceux de
//! Tauri, avec un texte français. Les autres passent par l'interface
//! (événement `menu`) : « À propos », « Réglages… », « Aller à… »,
//! « Rechercher ». La taille du texte se règle ici : sur Mac, ses raccourcis
//! (⌘=, ⌘-, ⌘0) passent par ce menu, et la fenêtre n'a pas les siens.
//! Windows et Linux n'ont pas de barre de menus : ils gardent leurs raccourcis
//! Ctrl.

use std::sync::Mutex;

use tauri::{
    AppHandle, Emitter, Manager, Wry,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};

/// Le guide de l'utilisateur, et la page des tickets du dépôt public.
const GUIDE: &str = "https://github.com/SocialGouv-OpenSource/alpaga/blob/main/docs/guide.md";
const ISSUES: &str = "https://github.com/SocialGouv-OpenSource/alpaga/issues";

/// Tailles du texte, comme celles d'un navigateur.
const ZOOMS: &[f64] = &[0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
static ZOOM: Mutex<f64> = Mutex::new(1.0);

/// Actions que l'interface fait elle-même, comme à leur raccourci.
const PAGE_ACTIONS: &[&str] = &["about", "settings", "switcher", "find", "welcome", "shortcuts"];

pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item = |id: &str, text: &str, accelerator: Option<&str>| MenuItem::with_id(app, id, text, true, accelerator);
    let separator = || PredefinedMenuItem::separator(app);

    let alpaga = Submenu::with_items(
        app,
        "Alpaga",
        true,
        &[
            &item("about", "À propos d’Alpaga", None)?,
            &separator()?,
            &item("settings", "Réglages…", Some("CmdOrCtrl+,"))?,
            &separator()?,
            &PredefinedMenuItem::services(app, Some("Services"))?,
            &separator()?,
            &PredefinedMenuItem::hide(app, Some("Masquer Alpaga"))?,
            &PredefinedMenuItem::hide_others(app, Some("Masquer les autres"))?,
            &PredefinedMenuItem::show_all(app, Some("Tout afficher"))?,
            &separator()?,
            &PredefinedMenuItem::quit(app, Some("Quitter Alpaga"))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Édition",
        true,
        &[
            &PredefinedMenuItem::undo(app, Some("Annuler"))?,
            &PredefinedMenuItem::redo(app, Some("Rétablir"))?,
            &separator()?,
            &PredefinedMenuItem::cut(app, Some("Couper"))?,
            &PredefinedMenuItem::copy(app, Some("Copier"))?,
            &PredefinedMenuItem::paste(app, Some("Coller"))?,
            &PredefinedMenuItem::select_all(app, Some("Tout sélectionner"))?,
            &separator()?,
            &item("switcher", "Aller à…", Some("CmdOrCtrl+K"))?,
            &item("find", "Rechercher dans le canal…", Some("CmdOrCtrl+F"))?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "Présentation",
        true,
        &[
            &item("zoom-in", "Agrandir le texte", Some("CmdOrCtrl+="))?,
            &item("zoom-out", "Réduire le texte", Some("CmdOrCtrl+-"))?,
            &item("zoom-reset", "Taille réelle", Some("CmdOrCtrl+0"))?,
            &separator()?,
            &PredefinedMenuItem::fullscreen(app, Some("Plein écran"))?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Fenêtre",
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some("Réduire"))?,
            &PredefinedMenuItem::maximize(app, Some("Zoom"))?,
            &separator()?,
            &PredefinedMenuItem::close_window(app, Some("Fermer la fenêtre"))?,
            &separator()?,
            &PredefinedMenuItem::bring_all_to_front(app, Some("Tout ramener au premier plan"))?,
        ],
    )?;
    // La coque d'onglets pose ses entrées dans ce menu, quand elle est allumée.
    crate::coque::menus::attach(app, &window)?;
    let help = Submenu::with_items(
        app,
        "Aide",
        true,
        &[
            &item("welcome", "Découvrir Alpaga", None)?,
            &item("guide", "Guide d’Alpaga", None)?,
            &item("shortcuts", "Raccourcis clavier", Some("CmdOrCtrl+/"))?,
            &separator()?,
            &item("report", "Signaler un problème", None)?,
        ],
    )?;
    // Le système y ajoute la liste des fenêtres, et sa recherche dans les menus.
    window.set_as_windows_menu_for_nsapp()?;
    help.set_as_help_menu_for_nsapp()?;
    Menu::with_items(app, &[&alpaga, &edit, &view, &window, &help])
}

pub fn on_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    match id {
        _ if PAGE_ACTIONS.contains(&id) => {
            crate::show_main(app);
            let _ = app.emit("menu", id);
        }
        _ if id.starts_with("tab-") => crate::coque::menu(app, id),
        "zoom-in" => zoom(app, 1),
        "zoom-out" => zoom(app, -1),
        "zoom-reset" => zoom(app, 0),
        "guide" => open(app, GUIDE),
        "report" => open(app, ISSUES),
        _ => {}
    }
}

/// Taille suivante (`step` 1), précédente (-1), ou réelle (0).
fn next_zoom(current: f64, step: i32) -> f64 {
    let at = ZOOMS.iter().position(|z| (z - current).abs() < 0.001).unwrap_or(5);
    match step {
        0 => 1.0,
        1 => ZOOMS[(at + 1).min(ZOOMS.len() - 1)],
        _ => ZOOMS[at.saturating_sub(1)],
    }
}

fn zoom(app: &AppHandle, step: i32) {
    let Some(window) = app.get_webview_window("main") else { return };
    let mut current = ZOOM.lock().unwrap();
    let next = next_zoom(*current, step);
    if window.set_zoom(next).is_ok() {
        *current = next;
        crate::coque::zoomed(next);
    }
}

fn open(app: &AppHandle, url: &str) {
    if let Err(e) = crate::browser::open(app, url) {
        tracing::warn!("{url} ne s'ouvre pas : {e:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::next_zoom;

    #[test]
    fn tailles_du_texte_comme_un_navigateur() {
        assert_eq!(next_zoom(1.0, 1), 1.1);
        assert_eq!(next_zoom(1.0, -1), 0.9);
        assert_eq!(next_zoom(1.5, 0), 1.0);
        assert_eq!(next_zoom(3.0, 1), 3.0, "pas au-delà de 300 %");
        assert_eq!(next_zoom(0.5, -1), 0.5, "pas en deçà de 50 %");
    }
}
