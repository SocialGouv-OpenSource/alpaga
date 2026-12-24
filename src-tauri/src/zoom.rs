//! La taille du texte de la fenêtre principale, comme celle d'un navigateur.
//! Sur Mac, le menu Présentation la règle (`app_menu.rs`) ; sous Windows et
//! Linux, les raccourcis Ctrl + = − 0 et Ctrl + molette de la page
//! (`ZOOM_KEYS` de `lib.rs`) appellent [`window_zoom`], qui ne règle que la
//! fenêtre qui l'appelle. La capacité de la fenêtre principale n'a donc pas
//! `set_webview_zoom`, qui viserait aussi une autre fenêtre par son étiquette
//! (#1033).

use std::sync::Mutex;

/// Tailles du texte, comme celles d'un navigateur.
const ZOOMS: &[f64] = &[0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
static ZOOM: Mutex<f64> = Mutex::new(1.0);

/// Taille suivante (`step` 1), précédente (-1), ou réelle (0).
fn next_zoom(current: f64, step: i32) -> f64 {
    let at = ZOOMS.iter().position(|z| (z - current).abs() < 0.001).unwrap_or(5);
    match step {
        0 => 1.0,
        1 => ZOOMS[(at + 1).min(ZOOMS.len() - 1)],
        _ => ZOOMS[at.saturating_sub(1)],
    }
}

/// La taille suivante, posée par `set` ; retenue si elle a pris.
pub fn apply(step: i32, set: impl FnOnce(f64) -> tauri::Result<()>) -> tauri::Result<()> {
    let mut current = ZOOM.lock().unwrap();
    let next = next_zoom(*current, step);
    set(next)?;
    *current = next;
    Ok(())
}

/// La taille du texte de la fenêtre qui appelle, et d'aucune autre.
#[tauri::command]
pub fn window_zoom(webview: tauri::Webview, step: i32) -> Result<(), String> {
    apply(step, |next| webview.set_zoom(next)).map_err(|e| format!("taille du texte inchangée\u{a0}: {e}"))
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
