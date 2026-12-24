//! Windows : efface, une seule fois, ce que la saisie automatique de WebView2 a
//! gardé des mots tapés dans Alpaga (#1129).
//!
//! Jusqu'à la 0.4.20, WebView2 proposait les mots déjà tapés dans les champs, et
//! les gardait dans son profil, hors de la base chiffrée. `tauri.conf.json` coupe
//! maintenant cette saisie automatique (`generalAutofillEnabled`) : rien ne s'y
//! ajoute plus. Ce module efface ce qui y était déjà.
//!
//! Seulement la saisie automatique (`GENERAL_AUTOFILL`) : ni les cookies, ni le
//! stockage local (thème, réglages), ni les mots de passe. La session n'est pas
//! dans ce profil : elle est dans le Gestionnaire d'identification de Windows, et
//! les messages dans la base chiffrée (`storage.rs`).
//!
//! La marque « fait » n'est écrite qu'après un effacement réussi. Un moteur
//! WebView2 trop ancien, ou une erreur, donne une ligne au journal, sans gêner le
//! démarrage : l'effacement est retenté au lancement suivant.

// Hors de Windows, seuls les essais s'en servent.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::Path;

/// `COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL`, et rien d'autre. Ces
/// valeurs se combinent : une de plus effacerait autre chose que la saisie.
const GENERAL_AUTOFILL: i32 = 1 << 10;

/// La marque « fait », à côté du profil WebView2, dans les données locales de l'app.
/// `outils/essai-mise-a-jour-windows.ps1` la cherche, ainsi que les lignes de `finish`.
/// Un essai vérifie que son nom y est.
const MARK: &str = "saisie-automatique-effacee";

/// Reste-t-il à effacer, d'après la marque ?
fn pending(dir: &Path) -> bool {
    !dir.join(MARK).exists()
}

/// La fin d'un effacement : la marque est posée s'il a réussi, et seulement alors.
fn finish(dir: &Path, outcome: Result<(), String>) {
    match outcome.and_then(|()| std::fs::write(dir.join(MARK), "").map_err(|e| format!("marque non écrite\u{a0}: {e}")))
    {
        Ok(()) => tracing::info!("saisie automatique de WebView2 : effacée"),
        Err(e) => {
            tracing::warn!("saisie automatique de WebView2 non effacée, nouvel essai au prochain lancement : {e}")
        }
    }
}

/// Efface la saisie automatique du profil de la fenêtre principale, si ce n'est
/// pas déjà fait. Rend la main tout de suite : WebView2 efface de son côté.
#[cfg(windows)]
pub fn clear_once(app: &tauri::AppHandle) {
    use tauri::Manager;

    let dir = match app.path().app_local_data_dir() {
        Ok(dir) => dir,
        Err(e) => return tracing::warn!("saisie automatique de WebView2 non effacée : {e}"),
    };
    if !pending(&dir) {
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return tracing::warn!("saisie automatique de WebView2 non effacée : fenêtre absente");
    };
    // `with_webview` passe par le fil de la fenêtre, comme tout appel à WebView2.
    let asked = window.with_webview(move |webview| {
        if let Err(e) = clear(&webview.controller(), dir.clone()) {
            finish(&dir, Err(e.to_string()));
        }
    });
    if let Err(e) = asked {
        tracing::warn!("saisie automatique de WebView2 non effacée : {e}");
    }
}

/// Demande l'effacement ; `finish` en reçoit l'issue. Une erreur ici vient d'un
/// moteur trop ancien, qui n'a pas ces interfaces, et rien n'a été demandé.
#[cfg(windows)]
fn clear(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    dir: std::path::PathBuf,
) -> windows::core::Result<()> {
    use webview2_com::{
        ClearBrowsingDataCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_BROWSING_DATA_KINDS, COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL, ICoreWebView2_13,
            ICoreWebView2Profile2,
        },
    };
    use windows::core::Interface;

    // La valeur essayée plus bas est bien celle de WebView2 : vérifié à la compilation.
    const _: () = assert!(GENERAL_AUTOFILL == COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL.0);

    let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |outcome| {
        finish(&dir, outcome.map_err(|e| e.to_string()));
        Ok(())
    }));
    // SAFETY : appels COM sur le fil de la fenêtre (`with_webview`), à des objets
    // que WebView2 garde vivants par leur compte de références.
    unsafe {
        controller
            .CoreWebView2()?
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile2>()?
            .ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS(GENERAL_AUTOFILL), &handler)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("alpaga-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Les valeurs voisines, d'après `COREWEBVIEW2_BROWSING_DATA_KINDS` : aucune
    /// ne doit partir avec la saisie automatique. Le profil entier, les cookies ou le
    /// stockage local feraient perdre des réglages à l'agent.
    #[test]
    fn seule_la_saisie_automatique_est_effacee() {
        assert_eq!(GENERAL_AUTOFILL, 1024);
        assert_eq!(GENERAL_AUTOFILL.count_ones(), 1, "une seule sorte de données");
        for (other, name) in [
            (4, "stockage local"),
            (32, "stockage du site"),
            (64, "cookies"),
            (128, "tout le site"),
            (2048, "mots de passe"),
            (4096, "historique"),
            (8192, "réglages"),
            (16384, "tout le profil"),
        ] {
            assert_eq!(GENERAL_AUTOFILL & other, 0, "{name}");
        }
    }

    #[test]
    fn une_seule_fois_et_seulement_apres_un_effacement_reussi() {
        let dir = temp_dir("saisie");
        assert!(pending(&dir), "premier lancement");
        // Moteur trop ancien, ou erreur : le lancement suivant réessaie.
        finish(&dir, Err("interface absente".into()));
        assert!(pending(&dir), "un échec ne pose pas la marque");
        finish(&dir, Ok(()));
        assert!(!pending(&dir), "effacé : plus jamais redemandé");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sans_dossier_la_marque_n_est_pas_posee_et_rien_ne_casse() {
        let dir = temp_dir("saisie-absente");
        std::fs::remove_dir_all(&dir).unwrap();
        finish(&dir, Ok(()));
        assert!(pending(&dir));
    }

    /// L'essai de mise à jour Windows reconnaît à ce nom, dans le binaire, une version
    /// qui sait effacer. Renommée ici seulement, il ne ferait plus qu'avertir.
    #[test]
    fn l_essai_de_mise_a_jour_cherche_cette_marque() {
        let script = include_str!("../../outils/essai-mise-a-jour-windows.ps1");
        assert!(script.contains(&format!("\"{MARK}\"")), "renommer aussi la marque dans le script");
    }

    /// `webview2-com` est celle de wry (`Cargo.toml`) : avec deux versions, la
    /// fenêtre de Tauri et ce module ne parleraient plus des mêmes types.
    #[test]
    fn une_seule_version_de_webview2_com() {
        let lock = include_str!("../Cargo.lock");
        let versions = lock.lines().filter(|line| *line == r#"name = "webview2-com""#).count();
        assert_eq!(versions, 1, "monter webview2-com en même temps que wry, dans la même version");
    }
}
