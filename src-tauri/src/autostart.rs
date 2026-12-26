//! Bureau : ouvrir Alpaga à l'ouverture de session (#778), comme Mattermost.
//!
//! Le greffon officiel `tauri-plugin-autostart` (accord d'ALPAGA du
//! 2026-12-21) déclare Alpaga au système : un agent de lancement dans
//! `~/Library/LaunchAgents` sur Mac, la clé `Run` de l'utilisateur sous
//! Windows, un fichier `.desktop` dans `~/.config/autostart` sous Linux. La
//! case est décochée par défaut : rien n'est déclaré tant que la personne ne
//! la coche pas. Ouvert ainsi, Alpaga reste dans la barre des menus, fenêtre
//! cachée. Aucune permission n'ouvre le greffon à l'interface : elle passe
//! par les deux commandes ci-dessous.

use tauri::AppHandle;

/// Ajouté à la ligne de commande du lancement à l'ouverture de session.
#[cfg_attr(mobile, allow(dead_code))]
const ARG: &str = "--ouverture-de-session";

#[cfg(desktop)]
pub(crate) fn plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    let builder = tauri_plugin_autostart::Builder::new().arg(ARG);
    // Mac : un agent de lancement, qui garde l'argument ; l'élément de
    // connexion par AppleScript demanderait d'autoriser Alpaga à piloter
    // « Événements système ».
    #[cfg(target_os = "macos")]
    let builder = builder.macos_launcher(tauri_plugin_autostart::MacosLauncher::LaunchAgent);
    builder.build()
}

/// Vrai si le système a ouvert Alpaga à l'ouverture de session : la fenêtre
/// reste alors cachée.
#[cfg_attr(mobile, allow(dead_code))]
pub(crate) fn at_login() -> bool {
    launched_by_login(std::env::args())
}

fn launched_by_login(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == ARG)
}

/// La case « Ouvrir Alpaga à l'ouverture de session » : ce que le système a
/// enregistré. Toujours faux sur le téléphone.
#[tauri::command]
pub fn autostart_enabled(app: AppHandle) -> Result<bool, String> {
    #[cfg(desktop)]
    {
        use tauri_plugin_autostart::ManagerExt;
        app.autolaunch().is_enabled().map_err(|e| e.to_string())
    }
    #[cfg(mobile)]
    {
        let _ = app;
        Ok(false)
    }
}

/// Coche ou décoche la case : déclare Alpaga au système, ou l'en retire.
#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    if cfg!(feature = "essai-onglets") {
        return Err("La version d’essai ne s’ouvre pas à l’ouverture de session.".into());
    }
    #[cfg(desktop)]
    {
        use tauri_plugin_autostart::ManagerExt;
        let manager = app.autolaunch();
        let done = if enabled { manager.enable() } else { manager.disable() };
        if let Err(e) = &done {
            tracing::warn!("ouverture à l'ouverture de session non changée : {e}");
        }
        done.map_err(|e| e.to_string())
    }
    #[cfg(mobile)]
    {
        let _ = (app, enabled);
        Err("sans objet sur le téléphone".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>().into_iter()
    }

    #[test]
    fn ouvert_par_le_systeme_a_l_ouverture_de_session() {
        assert!(launched_by_login(args(&["/Applications/Alpaga.app/Contents/MacOS/alpaga", ARG])));
    }

    /// Ouvert par la personne, ou par un lien : la fenêtre s'affiche.
    #[test]
    fn ouvert_par_la_personne() {
        assert!(!launched_by_login(args(&["alpaga"])));
        assert!(!launched_by_login(args(&["alpaga", "fr.gouv.social.alpaga://connexion"])));
    }
}
