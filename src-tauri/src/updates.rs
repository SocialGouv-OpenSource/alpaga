//! Mise à jour de l'app de bureau (#10).
//!
//! L'interface demande au lancement, puis toutes les 6 heures, s'il existe une
//! version plus récente. Le moteur lit le `latest.json` d'une version publiée
//! sur GitHub, que la CI joint à chaque version avec les archives signées (#598).
//! Rien ne s'installe sans le clic « Installer et redémarrer » : la mise à jour
//! est proposée, jamais imposée.
//!
//! Deux canaux, selon le réglage « Recevoir les versions de test » :
//! - test : la plus récente des versions publiées, pré-versions comprises, que
//!   donne l'API GitHub ; à défaut, le canal stable ;
//! - stable : la version marquée « Latest », seule vue par
//!   `releases/latest/download`.
//!
//! L'archive téléchargée n'est installée que si sa signature correspond à la clé
//! publique de `tauri.conf.json` (`plugins.updater.pubkey`). Le greffon ne
//! propose qu'une version plus récente que celle qui tourne.
//!
//! Mac, Windows et AppImage Linux. Le paquet `.deb` se met à jour par le
//! système, et le téléphone par TestFlight et l'APK. Une compilation de
//! développement ne cherche rien : elle remplacerait l'app par une version
//! publiée.

// Téléphone : seules les deux commandes servent, et répondent qu'il n'y a rien.
#![cfg_attr(mobile, allow(dead_code))]

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use url::Url;

/// Le `latest.json` de la version marquée « Latest ». Un brouillon et une
/// pré-version n'y sont jamais.
const STABLE: &str = "https://github.com/SocialGouv-OpenSource/alpaga/releases/latest/download/latest.json";

/// Les versions publiées, de la plus récente à la plus ancienne. Sans jeton,
/// l'API ne montre pas les brouillons.
const RELEASES: &str = "https://api.github.com/repos/SocialGouv-OpenSource/alpaga/releases?per_page=20";

/// Nom du fichier joint à chaque version par la CI (#598).
const MANIFEST: &str = "latest.json";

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

/// Une version publiée, telle que la décrit l'API GitHub.
#[derive(Deserialize)]
struct Release {
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Le `latest.json` de la plus récente des versions publiées qui en a un,
/// pré-versions comprises. Seule une adresse de GitHub en `https` est gardée.
fn test_manifest(releases: &[Release]) -> Option<Url> {
    releases
        .iter()
        .filter(|release| !release.draft)
        .find_map(|release| release.assets.iter().find(|asset| asset.name == MANIFEST))
        .and_then(|asset| Url::parse(&asset.browser_download_url).ok())
        .filter(|url| url.scheme() == "https" && url.host_str() == Some("github.com"))
}

/// Cherche une version plus récente, sur le canal choisi. Rien sur le téléphone,
/// ni dans une compilation de développement, ni hors d'une AppImage sous Linux.
#[tauri::command]
pub async fn update_check(app: AppHandle, test_versions: bool) -> Result<Option<Available>, String> {
    #[cfg(desktop)]
    let found = desktop::check(&app, test_versions).await;
    #[cfg(mobile)]
    let found: anyhow::Result<Option<Available>> = {
        let _ = (&app, test_versions);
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
    use matrix_sdk::reqwest;
    use tauri::{AppHandle, Emitter, Manager};
    use tauri_plugin_updater::{Update, UpdaterExt};
    use url::Url;

    use super::{Available, MANIFEST, Progress, RELEASES, Release, STABLE, test_manifest};

    /// Délai pour lire la liste des versions et `latest.json`.
    const CHECK_TIMEOUT: Duration = Duration::from_secs(20);

    /// Délai pour télécharger l'archive, quelques dizaines de mégaoctets.
    const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

    /// La mise à jour trouvée, en attente du clic « Installer et redémarrer ».
    #[derive(Default)]
    pub struct Pending(Mutex<Option<Update>>);

    /// Faux dans une compilation de développement, et sous Linux hors d'une
    /// AppImage : le paquet `.deb` se met à jour par le système.
    fn supported() -> bool {
        if cfg!(debug_assertions) {
            return false;
        }
        if cfg!(target_os = "linux") {
            return std::env::var_os("APPIMAGE").is_some();
        }
        true
    }

    pub async fn check(app: &AppHandle, test_versions: bool) -> Result<Option<Available>> {
        if !supported() {
            return Ok(None);
        }
        let mut endpoints = Vec::new();
        if test_versions {
            match latest_test_manifest().await {
                Ok(Some(url)) => endpoints.push(url),
                Ok(None) => tracing::info!("aucune version publiée ne porte {MANIFEST}"),
                Err(e) => tracing::warn!("liste des versions illisible, canal stable seul : {e:#}"),
            }
        }
        endpoints.push(Url::parse(STABLE)?);
        let builder = app.updater_builder().endpoints(endpoints)?.timeout(CHECK_TIMEOUT);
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

    /// Le `latest.json` de la version de test, par l'API GitHub.
    async fn latest_test_manifest() -> Result<Option<Url>> {
        let client = reqwest::Client::builder()
            .user_agent(concat!("Alpaga/", env!("CARGO_PKG_VERSION")))
            .timeout(CHECK_TIMEOUT)
            .build()?;
        let response =
            client.get(RELEASES).header("Accept", "application/vnd.github+json").send().await?.error_for_status()?;
        let releases: Vec<Release> = serde_json::from_slice(&response.bytes().await?)?;
        Ok(test_manifest(&releases))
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

    fn releases(json: &str) -> Vec<Release> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn la_version_de_test_est_la_plus_recente_qui_porte_latest_json() {
        let list = releases(
            r#"[
                {"draft": true, "prerelease": true, "assets": [
                    {"name": "latest.json", "browser_download_url": "https://github.com/SocialGouv-OpenSource/alpaga/releases/download/v0.6.0/latest.json"}
                ]},
                {"draft": false, "prerelease": true, "assets": [
                    {"name": "Alpaga_0.5.1_x64-setup.exe", "browser_download_url": "https://github.com/SocialGouv-OpenSource/alpaga/releases/download/v0.5.1/Alpaga_0.5.1_x64-setup.exe"}
                ]},
                {"draft": false, "prerelease": true, "assets": [
                    {"name": "Alpaga_0.5.0_x64-setup.exe", "browser_download_url": "https://github.com/SocialGouv-OpenSource/alpaga/releases/download/v0.5.0/Alpaga_0.5.0_x64-setup.exe"},
                    {"name": "latest.json", "browser_download_url": "https://github.com/SocialGouv-OpenSource/alpaga/releases/download/v0.5.0/latest.json"}
                ]},
                {"draft": false, "prerelease": false, "assets": [
                    {"name": "latest.json", "browser_download_url": "https://github.com/SocialGouv-OpenSource/alpaga/releases/download/v0.4.9/latest.json"}
                ]}
            ]"#,
        );
        assert_eq!(
            test_manifest(&list).map(String::from),
            Some("https://github.com/SocialGouv-OpenSource/alpaga/releases/download/v0.5.0/latest.json".to_owned())
        );
    }

    #[test]
    fn sans_latest_json_ni_adresse_de_github_pas_de_version_de_test() {
        assert_eq!(test_manifest(&releases("[]")), None);
        let ailleurs = releases(
            r#"[{"draft": false, "assets": [
                {"name": "latest.json", "browser_download_url": "https://exemple.invalid/latest.json"}
            ]}]"#,
        );
        assert_eq!(test_manifest(&ailleurs), None);
        let en_clair = releases(
            r#"[{"draft": false, "assets": [
                {"name": "latest.json", "browser_download_url": "http://github.com/SocialGouv-OpenSource/alpaga/releases/download/v0.5.0/latest.json"}
            ]}]"#,
        );
        assert_eq!(test_manifest(&en_clair), None);
    }

    #[test]
    fn la_version_proposee_se_lit_en_camel_case() {
        let json = serde_json::to_value(Available { version: "0.5.0".into(), notes: None }).unwrap();
        assert_eq!(json, serde_json::json!({ "version": "0.5.0", "notes": null }));
    }
}
