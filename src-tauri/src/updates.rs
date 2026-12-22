//! Mise à jour de l'app de bureau (#10).
//!
//! L'interface demande au lancement, puis toutes les 6 heures, s'il existe une
//! version plus récente. Le moteur lit le `latest.json` d'une version publiée
//! sur GitHub, que la CI joint à chaque version avec les archives signées (#598).
//! Rien ne s'installe sans le clic « Installer et redémarrer » : la mise à jour
//! est proposée, jamais imposée.
//!
//! Un seul canal (#753) : la version marquée « Latest », seule vue par
//! `releases/latest/download`. Chaque version publiée l'est ; le canal des
//! versions de test, lu par l'API GitHub, a été retiré avec son réglage.
//!
//! L'archive téléchargée n'est installée que si sa signature correspond à la clé
//! publique de `tauri.conf.json` (`plugins.updater.pubkey`). Le greffon ne
//! propose qu'une version plus récente que celle qui tourne.
//!
//! Mac, Windows et AppImage Linux. Le paquet `.deb` ne se met pas à jour
//! seul : chaque version se télécharge sur le site, et « À propos d'Alpaga » le
//! dit (`update_mode`, #918). Le téléphone passe par TestFlight et l'APK. Une
//! compilation de développement ne cherche rien : elle remplacerait l'app par
//! une version publiée.

// Téléphone : seules les deux commandes servent, et répondent qu'il n'y a rien.
#![cfg_attr(mobile, allow(dead_code))]

use serde::Serialize;
use tauri::AppHandle;

/// Le `latest.json` de la version marquée « Latest ». Un brouillon et une
/// pré-version n'y sont jamais.
const STABLE: &str = "https://github.com/SocialGouv-OpenSource/alpaga/releases/latest/download/latest.json";

/// Version proposée à l'interface.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    pub version: String,
    /// Notes de version écrites dans `latest.json`, s'il y en a.
    pub notes: Option<String>,
}

/// Avancement du téléchargement, pour la barre de l'interface.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
}

/// Comment cette installation reçoit ses nouvelles versions (#918).
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Alpaga cherche, propose et installe.
    Auto,
    /// Rien n'est cherché : chaque version se télécharge et s'installe à la
    /// main. Le paquet `.deb` sous Linux.
    Manual,
    /// Compilation de développement : rien n'est cherché.
    Dev,
}

/// `dev` : compilation de développement. `appimage` : lancé depuis une
/// AppImage, seule forme qui se remplace elle-même sous Linux.
fn mode_of(dev: bool, linux: bool, appimage: bool) -> Mode {
    if dev {
        Mode::Dev
    } else if linux && !appimage {
        Mode::Manual
    } else {
        Mode::Auto
    }
}

/// Dit à l'interface si cette installation se met à jour seule. Sans cela,
/// « Rechercher une mise à jour » répondait « Alpaga est à jour » à qui a
/// installé le paquet `.deb`, même avec une version plus récente publiée.
#[tauri::command]
pub fn update_mode() -> Mode {
    #[cfg(desktop)]
    let mode = desktop::mode();
    #[cfg(mobile)]
    let mode = Mode::Manual;
    mode
}

/// Cherche une version plus récente. Rien sur le téléphone, ni dans une
/// compilation de développement, ni hors d'une AppImage sous Linux.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Available>, String> {
    #[cfg(desktop)]
    let found = desktop::check(&app).await;
    #[cfg(mobile)]
    let found: anyhow::Result<Option<Available>> = {
        let _ = &app;
        Ok(None)
    };
    found.map_err(|e| format!("{e:#}"))
}

/// Télécharge la version trouvée par `update_check`, vérifie sa signature,
/// l'installe et redémarre Alpaga. Sous Windows, l'app se termine, et
/// l'installateur attend sa fin, remplace les fichiers et la relance ; s'il
/// échoue, il relance l'ancienne version (`nsis/hooks.nsh`, #713).
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    let done = desktop::install(&app).await;
    #[cfg(mobile)]
    let done: anyhow::Result<()> = {
        let _ = &app;
        Err(anyhow::anyhow!("mise à jour par la boutique d'applications"))
    };
    done.map_err(|e| format!("{e:#}"))
}

#[cfg(desktop)]
pub use desktop::Pending;

#[cfg(desktop)]
mod desktop {
    use std::{
        sync::{Mutex, PoisonError},
        time::Duration,
    };

    use anyhow::{Context, Result};
    use tauri::{AppHandle, Emitter, Manager};
    use tauri_plugin_updater::{Update, UpdaterExt};
    use url::Url;

    use super::{Available, Mode, Progress, STABLE, mode_of};

    /// Délai pour lire `latest.json`.
    const CHECK_TIMEOUT: Duration = Duration::from_secs(20);

    /// Délai pour télécharger l'archive, quelques dizaines de mégaoctets.
    const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

    /// La mise à jour trouvée, en attente du clic « Installer et redémarrer ».
    #[derive(Default)]
    pub struct Pending(Mutex<Option<Update>>);

    pub fn mode() -> Mode {
        mode_of(cfg!(debug_assertions), cfg!(target_os = "linux"), std::env::var_os("APPIMAGE").is_some())
    }

    /// Faux dans une compilation de développement, et sous Linux hors d'une
    /// AppImage : le paquet `.deb` ne se remplace pas lui-même.
    fn supported() -> bool {
        mode() == Mode::Auto
    }

    pub async fn check(app: &AppHandle) -> Result<Option<Available>> {
        if !supported() {
            return Ok(None);
        }
        let builder = app.updater_builder().endpoints(vec![Url::parse(STABLE)?])?.timeout(CHECK_TIMEOUT);
        // Windows (#713) : l'installateur attend la fin de ce processus avant
        // de remplacer l'app (`nsis/hooks.nsh`). Sans cela, il la voyait encore
        // se fermer, renonçait, et l'agent restait sans Alpaga.
        #[cfg(windows)]
        let builder = builder.installer_arg(format!("/ALPAGAPID={}", std::process::id()));
        let updater = builder.build().context("vérification des mises à jour")?;
        let update = updater.check().await.context("recherche d'une mise à jour")?;
        let found = update.as_ref().map(|update| Available {
            version: update.version.clone(),
            notes: update.body.clone().filter(|notes| !notes.trim().is_empty()),
        });
        if let Some(found) = &found {
            tracing::info!("version {} disponible", found.version);
        }
        *app.state::<Pending>().0.lock().unwrap_or_else(PoisonError::into_inner) = update;
        Ok(found)
    }

    pub async fn install(app: &AppHandle) -> Result<()> {
        let mut update = app
            .state::<Pending>()
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .context("aucune mise à jour en attente")?;
        update.timeout = Some(DOWNLOAD_TIMEOUT);
        // Sous Windows, l'installateur arrête l'app sans sortie normale (#777).
        crate::window_state::save(app);
        let handle = app.clone();
        let mut downloaded = 0u64;
        let mut shown = None;
        update
            .download_and_install(
                |chunk, total| {
                    downloaded += chunk as u64;
                    // Un événement par pour cent, ou par mégaoctet sans taille connue.
                    let step = match total {
                        Some(total) if total > 0 => downloaded * 100 / total,
                        _ => downloaded >> 20,
                    };
                    if shown != Some(step) {
                        shown = Some(step);
                        let _ = handle.emit("update-progress", Progress { downloaded, total });
                    }
                },
                || {},
            )
            .await
            .context("installation de la mise à jour")?;
        tracing::info!("version {} installée, redémarrage", update.version);
        app.restart()
    }
}

/// Supprime les dossiers que les mises à jour précédentes ont laissés dans le
/// dossier temporaire (#747). Le greffon y télécharge chaque installateur,
/// dans `Alpaga-0.4.9-updater-XXXXXX` (environ 16 Mo sous Windows), et le garde
/// exprès : l'installateur s'y lance une fois l'app fermée. Au lancement
/// suivant, il ne sert plus. Un dossier encore ouvert, par un installateur qui
/// finit, reste : il partira au prochain lancement.
pub fn clear_leftovers(app_name: &str) {
    let removed = remove_leftovers(&std::env::temp_dir(), app_name);
    if removed > 0 {
        tracing::info!("mises à jour précédentes : {removed} dossier(s) temporaire(s) supprimé(s)");
    }
}

/// Les dossiers `{app_name}-{version}-updater-…` de `dir` : rend le nombre supprimé.
fn remove_leftovers(dir: &std::path::Path, app_name: &str) -> usize {
    let prefix = format!("{app_name}-");
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with(&prefix) && name.contains("-updater-") && entry.file_type().is_ok_and(|t| t.is_dir())
        })
        .filter(|entry| std::fs::remove_dir_all(entry.path()).is_ok())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_dossiers_des_mises_a_jour_precedentes_sont_supprimes() {
        let dir = std::env::temp_dir().join(format!("alpaga-essai-747-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for name in ["Alpaga-0.4.9-updater-a1b2c3", "Alpaga-0.4.12-updater-d4e5f6"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("Alpaga_setup.exe"), b"installateur").unwrap();
        }
        // Ni un autre logiciel, ni un autre dossier de l'app, ni un fichier.
        std::fs::create_dir_all(dir.join("Autre-1.0.0-updater-x")).unwrap();
        std::fs::create_dir_all(dir.join("Alpaga-cache")).unwrap();
        std::fs::write(dir.join("Alpaga-0.4.9-updater-fichier"), b"x").unwrap();

        assert_eq!(remove_leftovers(&dir, "Alpaga"), 2);
        let mut left: Vec<String> =
            std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["Alpaga-0.4.9-updater-fichier", "Alpaga-cache", "Autre-1.0.0-updater-x"]);
        assert_eq!(remove_leftovers(&dir.join("absent"), "Alpaga"), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn seule_une_app_publiee_hors_du_paquet_deb_se_met_a_jour_seule() {
        // Mac et Windows.
        assert_eq!(mode_of(false, false, false), Mode::Auto);
        // Linux : l'AppImage se remplace elle-même, pas le paquet `.deb`.
        assert_eq!(mode_of(false, true, true), Mode::Auto);
        assert_eq!(mode_of(false, true, false), Mode::Manual);
        // Une compilation de développement ne cherche rien, où qu'elle tourne.
        for (linux, appimage) in [(false, false), (true, false), (true, true)] {
            assert_eq!(mode_of(true, linux, appimage), Mode::Dev);
        }
        assert_eq!(
            serde_json::to_value([Mode::Auto, Mode::Manual, Mode::Dev]).unwrap(),
            serde_json::json!(["auto", "manual", "dev"])
        );
    }

    #[test]
    fn la_version_proposee_se_lit_en_camel_case() {
        let json = serde_json::to_value(Available { version: "0.5.0".into(), notes: None }).unwrap();
        assert_eq!(json, serde_json::json!({ "version": "0.5.0", "notes": null }));
    }
}
