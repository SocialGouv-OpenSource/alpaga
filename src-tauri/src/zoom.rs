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

/// Taille suivante (`step` 1), précédente (-1), ou réelle (0). `current` peut
/// être entre deux crans : un onglet règle le chat sur ses propres crans
/// (`coque/touches.rs`), qui vont de 25 à 500 %.
fn next_zoom(current: f64, step: i32) -> f64 {
    const NEAR: f64 = 0.005;
    match step {
        0 => 1.0,
        1 => ZOOMS.iter().copied().find(|zoom| *zoom > current + NEAR).unwrap_or(current),
        _ => ZOOMS.iter().rev().copied().find(|zoom| *zoom < current - NEAR).unwrap_or(current),
    }
}

/// La taille suivante, posée par `set` ; retenue si elle a pris.
pub fn apply(step: i32, set: impl FnOnce(f64) -> tauri::Result<()>) -> tauri::Result<f64> {
    let mut current = ZOOM.lock().unwrap();
    let next = next_zoom(*current, step);
    set(next)?;
    *current = next;
    Ok(next)
}

/// Retient la taille du texte du chat posée hors d'ici, par un onglet sous
/// Windows : le raccourci suivant part d'elle. Pendant [`apply`], qui tient la
/// taille, rien à faire : `apply` retient la sienne. Seules les vues WebView2
/// des onglets règlent le chat hors d'ici.
#[cfg(any(windows, test))]
pub fn note(zoom: f64) {
    if !(zoom.is_finite() && zoom > 0.0) {
        return;
    }
    if let Ok(mut current) = ZOOM.try_lock() {
        *current = zoom;
    }
}

/// La taille du texte de la fenêtre qui appelle, et d'aucune autre. Pour la
/// fenêtre principale, les onglets prennent la même (#1240) : WebView2
/// n'annonce pas une taille réglée par programme (`ZoomFactorChanged`), ils
/// l'apprennent donc ici. La fenêtre de confirmation ne règle jamais la leur.
/// Rend la taille posée : sous Windows, la molette se lit avec elle (#1395).
#[tauri::command]
pub fn window_zoom(webview: tauri::Webview, step: i32) -> Result<f64, String> {
    let next =
        apply(step, |next| webview.set_zoom(next)).map_err(|e| format!("taille du texte inchangée\u{a0}: {e}"))?;
    if webview.label() == "main" {
        crate::coque::zoomed(next);
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::{ZOOM, apply, next_zoom, note};

    #[test]
    fn tailles_du_texte_comme_un_navigateur() {
        assert_eq!(next_zoom(1.0, 1), 1.1);
        assert_eq!(next_zoom(1.0, -1), 0.9);
        assert_eq!(next_zoom(1.5, 0), 1.0);
        assert_eq!(next_zoom(3.0, 1), 3.0, "pas au-delà de 300 %");
        assert_eq!(next_zoom(0.5, -1), 0.5, "pas en deçà de 50 %");
    }

    #[test]
    fn une_taille_entre_deux_crans_passe_au_cran_voisin() {
        assert_eq!(next_zoom(1.3, 1), 1.5);
        assert_eq!(next_zoom(1.3, -1), 1.25);
        assert_eq!(next_zoom(4.0, -1), 3.0, "une taille d'onglet au-delà de 300 % redescend");
        assert_eq!(next_zoom(4.0, 1), 4.0, "et ne remonte pas plus haut");
        assert_eq!(next_zoom(0.25, 1), 0.5);
    }

    /// Un onglet a réglé le chat à 150 % : le raccourci suivant part de là. Pendant un
    /// raccourci, qui tient la taille, une taille notée ne bloque pas et ne la change pas.
    #[test]
    fn le_raccourci_part_de_la_taille_posee_par_un_onglet() {
        note(1.5);
        let mut posed = 0.0;
        apply(1, |next| {
            posed = next;
            note(4.0);
            Ok(())
        })
        .unwrap();
        assert_eq!(posed, 1.75);
        assert_eq!(*ZOOM.lock().unwrap(), 1.75);
        note(f64::NAN);
        assert_eq!(*ZOOM.lock().unwrap(), 1.75, "une valeur absurde ne change rien");
        note(1.0);
    }
}
