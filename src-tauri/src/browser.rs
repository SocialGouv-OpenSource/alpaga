//! Ouvrir une adresse dans le navigateur (ou la messagerie) du système.
//!
//! Partout, c'est le greffon opener. Sauf dans une AppImage, sous Linux (#501) :
//! son lanceur démarre Alpaga avec l'environnement de l'AppImage, dont les
//! variables pointent dans son dossier monté (`APPDIR`) : bibliothèques
//! (`LD_LIBRARY_PATH`), modules GTK et GIO (`GIO_MODULE_DIR`,
//! `GDK_PIXBUF_MODULE_FILE`…), données (`XDG_DATA_DIRS`), programmes (`PATH`).
//! Le greffon le transmet tel quel à `xdg-open`, et le navigateur lancé ainsi
//! peut échouer sans rien dire : la page de connexion ne s'ouvrait pas. On
//! lance donc `xdg-open` nous-mêmes, avec l'environnement du système : chaque
//! variable perd les chemins de l'AppImage.

use anyhow::{Context, Result};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

/// Ouvre `url` hors de l'app. Le lancement est confirmé, pas l'ouverture.
pub fn open(app: &AppHandle, url: &str) -> Result<()> {
    #[cfg(target_os = "linux")]
    if let Some(appdir) = linux::appdir() {
        return linux::open(url, &appdir);
    }
    app.opener().open_url(url, None::<&str>).context("ouverture du navigateur")
}

/// Variables posées par le lanceur de l'AppImage sans chemin dans leur valeur :
/// le navigateur n'a pas à les voir. `GDK_BACKEND=x11` et `GTK_THEME`
/// (`Adwaita:light`, qui imposait le thème clair au navigateur) viennent du
/// module GTK de linuxdeploy.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
const APPIMAGE_ONLY: &[&str] = &["APPDIR", "APPIMAGE", "ARGV0", "OWD", "GDK_BACKEND", "GTK_THEME"];

/// Ce que devient une variable d'environnement pour le navigateur.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
enum Var {
    /// Rien de l'AppImage : transmise telle quelle.
    Kept,
    /// Que des chemins de l'AppImage, ou posée par elle : retirée.
    Removed,
    /// Une liste de chemins (`a:b:c`) sans ceux de l'AppImage.
    Set(String),
}

/// La variable `name=value`, débarrassée de l'AppImage montée dans `appdir`.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn clean(name: &str, value: &str, appdir: &str) -> Var {
    if APPIMAGE_ONLY.contains(&name) {
        return Var::Removed;
    }
    // Le module GTK écrit `$APPDIR//usr/…` : un chemin de l'AppImage commence
    // par le dossier suivi d'au moins une barre, pas par un dossier voisin.
    let inside = |entry: &str| entry == appdir || entry.strip_prefix(appdir).is_some_and(|rest| rest.starts_with('/'));
    if !value.split(':').any(inside) {
        return Var::Kept;
    }
    let rest: Vec<&str> = value.split(':').filter(|e| !e.is_empty() && !inside(e)).collect();
    if rest.is_empty() { Var::Removed } else { Var::Set(rest.join(":")) }
}

/// Dossier d'où lancer `xdg-open` (#539). Le lanceur de l'AppImage place
/// Alpaga dans son dossier monté (`/tmp/.mount_…/usr`). Depuis ce dossier,
/// sous WSL, l'appel à Windows (PowerShell, `wslview`) échoue, et la page de
/// connexion ne s'ouvre pas. On lance donc depuis le dossier d'où l'AppImage a
/// été lancée (`OWD`, posé par son lanceur), sinon depuis le dossier
/// personnel, jamais depuis l'AppImage elle-même.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn launch_dir<'a>(owd: Option<&'a str>, home: Option<&'a str>, appdir: &str) -> Option<&'a str> {
    let outside = |dir: &&str| !dir.is_empty() && *dir != appdir && !dir.starts_with(&format!("{appdir}/"));
    owd.filter(outside).or(home.filter(outside))
}

#[cfg(target_os = "linux")]
mod linux {
    use std::process::{Command, Stdio};

    use anyhow::{Result, anyhow, bail};

    use super::{Var, clean, launch_dir};

    /// Les lanceurs du système, dans l'ordre du greffon opener.
    const LAUNCHERS: &[(&str, &[&str])] = &[("xdg-open", &[]), ("gio", &["open"])];

    /// Dossier monté de l'AppImage, si Alpaga tourne dans l'une d'elles.
    pub fn appdir() -> Option<String> {
        std::env::var_os("APPIMAGE")?;
        std::env::var("APPDIR").ok().filter(|dir| !dir.is_empty())
    }

    fn command(program: &str, args: &[&str], url: &str, appdir: &str) -> Command {
        let mut command = Command::new(program);
        command.args(args).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        for (name, value) in std::env::vars_os() {
            let name = name.to_string_lossy().into_owned();
            match clean(&name, &value.to_string_lossy(), appdir) {
                Var::Kept => {}
                Var::Removed => {
                    command.env_remove(&name);
                }
                Var::Set(value) => {
                    command.env(&name, value);
                }
            }
        }
        // Après le nettoyage, qui retire `PWD` quand il dit l'AppImage : il
        // suit le dossier de lancement (#539).
        let (owd, home) = (std::env::var("OWD").ok(), std::env::var("HOME").ok());
        if let Some(dir) = launch_dir(owd.as_deref(), home.as_deref(), appdir)
            && std::path::Path::new(dir).is_dir()
        {
            command.current_dir(dir).env("PWD", dir);
        }
        command
    }

    /// Lance le premier lanceur présent. `xdg-open` peut attendre la fin du
    /// navigateur : on l'attend hors de l'appel, et s'il échoue, on essaie le
    /// suivant.
    pub fn open(url: &str, appdir: &str) -> Result<()> {
        // `xdg-open` n'a pas de `--` : une adresse ne doit pas se lire comme une option.
        if url.starts_with('-') {
            bail!("adresse refusée");
        }
        for (i, (program, args)) in LAUNCHERS.iter().enumerate() {
            let Ok(mut child) = command(program, args, url, appdir).spawn() else { continue };
            tracing::info!("adresse ouverte par {program}, hors de l'environnement de l'AppImage");
            let (url, appdir) = (url.to_owned(), appdir.to_owned());
            std::thread::spawn(move || {
                let status = match child.wait() {
                    Ok(status) if status.success() => return,
                    Ok(status) => status.to_string(),
                    Err(e) => e.to_string(),
                };
                tracing::warn!("{program} n'a pas ouvert l'adresse : {status}");
                for (program, args) in &LAUNCHERS[i + 1..] {
                    match command(program, args, &url, &appdir).status() {
                        Ok(status) if status.success() => return,
                        Ok(status) => tracing::warn!("{program} n'a pas ouvert l'adresse : {status}"),
                        Err(_) => {}
                    }
                }
            });
            return Ok(());
        }
        Err(anyhow!("ni xdg-open ni gio\u{a0}: impossible d'ouvrir le navigateur"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = "/tmp/.mount_AlpagaX1";

    #[test]
    fn les_chemins_de_l_appimage_sont_retires_des_listes() {
        assert_eq!(
            clean("XDG_DATA_DIRS", &format!("{DIR}/usr/share:/usr/share:/usr/local/share"), DIR),
            Var::Set("/usr/share:/usr/local/share".into())
        );
        assert_eq!(clean("PATH", &format!("{DIR}/usr/bin:/usr/bin:/bin"), DIR), Var::Set("/usr/bin:/bin".into()));
    }

    #[test]
    fn une_variable_qui_ne_pointe_que_dans_l_appimage_est_retiree() {
        assert_eq!(clean("LD_LIBRARY_PATH", &format!("{DIR}/usr/lib"), DIR), Var::Removed);
        // Écriture du module GTK de linuxdeploy, avec deux barres.
        assert_eq!(clean("GIO_MODULE_DIR", &format!("{DIR}//usr/lib/gio/modules"), DIR), Var::Removed);
        assert_eq!(clean("GSETTINGS_SCHEMA_DIR", DIR, DIR), Var::Removed);
    }

    #[test]
    fn les_variables_du_lanceur_de_l_appimage_sont_retirees() {
        for name in ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "GDK_BACKEND", "GTK_THEME"] {
            assert_eq!(clean(name, "x11", DIR), Var::Removed, "{name}");
        }
    }

    #[test]
    fn xdg_open_part_du_dossier_de_lancement_jamais_de_l_appimage() {
        let home = Some("/home/agent");
        assert_eq!(launch_dir(Some("/home/agent/Téléchargements"), home, DIR), Some("/home/agent/Téléchargements"));
        // Sans OWD, ou s'il est vide : le dossier personnel.
        assert_eq!(launch_dir(None, home, DIR), home);
        assert_eq!(launch_dir(Some(""), home, DIR), home);
        // Lancée depuis l'AppImage montée : le dossier personnel.
        assert_eq!(launch_dir(Some(&format!("{DIR}/usr")), home, DIR), home);
        // Rien d'utilisable : le dossier courant, faute de mieux.
        assert_eq!(launch_dir(None, None, DIR), None);
    }

    #[test]
    fn le_reste_de_l_environnement_est_garde() {
        assert_eq!(clean("HOME", "/home/agent", DIR), Var::Kept);
        assert_eq!(clean("DISPLAY", ":0", DIR), Var::Kept);
        assert_eq!(clean("WAYLAND_DISPLAY", "wayland-0", DIR), Var::Kept);
        // Un dossier voisin qui commence pareil n'est pas l'AppImage.
        assert_eq!(clean("LD_LIBRARY_PATH", &format!("{DIR}2/usr/lib"), DIR), Var::Kept);
    }
}
