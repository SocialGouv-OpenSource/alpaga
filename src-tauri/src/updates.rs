//! Mise à jour de l'app de bureau (#10).
//!
//! L'interface demande au lancement, puis toutes les 6 heures, s'il existe une
//! version plus récente. Le moteur lit le `latest.json` d'une version publiée
//! sur GitHub, que la CI joint à chaque version avec les archives signées (#598).
//! Rien ne s'installe sans le clic « Installer et redémarrer » : la mise à jour
//! est proposée, jamais imposée.
//!
//! Un seul canal (#753) pour l'app publiée : la version marquée « Latest », seule
//! vue par `releases/latest/download`. Chaque version publiée l'est ; le canal des
//! versions de test, lu par l'API GitHub, a été retiré avec son réglage.
//! « Alpaga Essai » (#1704), une autre app, lit le sien, à une adresse fixe, et
//! n'accepte qu'un numéro d'essai plus récent. Aucune des deux ne lit l'adresse
//! de l'autre.
//!
//! L'archive téléchargée n'est installée que si sa signature correspond à la clé
//! publique de `tauri.conf.json` (`plugins.updater.pubkey`). Le greffon ne
//! propose qu'une version plus récente que celle qui tourne. Le numéro annoncé
//! par `latest.json`, qui n'est pas signé, doit être celui que porte la
//! signature (`requireSignedVersion`, #990) : sans cela, un `latest.json`
//! falsifié ferait passer une ancienne archive, bien signée, pour une nouvelle.
//!
//! Une version que le macOS de ce Mac ne pourrait pas ouvrir n'est pas proposée
//! (#1431) : `latest.json` dit le macOS minimal de l'app publiée, dans
//! `minimumMacOS`. Les versions d'avant la 0.4.29 ne lisent pas ce champ.
//!
//! Mac, Windows et AppImage Linux. Le paquet `.deb` ne se met pas à jour
//! seul : chaque version se télécharge sur le site, et « À propos d'Alpaga » le
//! dit (`update_mode`, #918). Le téléphone passe par TestFlight et l'APK. Une
//! compilation de développement ne cherche rien : elle remplacerait l'app par
//! une version publiée.
//!
//! Sur Mac et avec l'AppImage, l'app se relance elle-même (#1899), sans jamais
//! retenir un fil du moteur : voir `relaunch`. Sous Windows, c'est l'installateur.

// Téléphone : seules les deux commandes servent, et répondent qu'il n'y a rien.
#![cfg_attr(mobile, allow(dead_code))]

use serde::Serialize;
use tauri::AppHandle;

/// Le `latest.json` de la version marquée « Latest ». Un brouillon et une
/// pré-version n'y sont jamais.
const STABLE: &str = "https://github.com/SocialGouv-OpenSource/alpaga/releases/latest/download/latest.json";

/// Le `latest.json` d'« Alpaga Essai » : celui d'une pré-version au tag fixe
/// « essai » (`essai.yml`), jamais marquée « Latest ».
const TRIAL_FEED: &str = "https://github.com/SocialGouv-OpenSource/alpaga/releases/download/essai/latest.json";

/// L'adresse que lit l'app d'identifiant `identifier`, et si elle n'accepte que
/// des numéros d'essai. Rien pour une autre compilation (essai de la voix) :
/// elle ne se met pas à jour.
fn feed(identifier: &str) -> Option<(&'static str, bool)> {
    match identifier {
        "fr.gouv.social.alpaga" => Some((STABLE, false)),
        "fr.gouv.social.alpaga.essai" => Some((TRIAL_FEED, true)),
        _ => None,
    }
}

/// Un numéro d'essai : « 0.4.31-essai.2 ».
fn trial_number(version: &str) -> bool {
    version
        .split_once("-essai.")
        .is_some_and(|(_, number)| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Version proposée à l'interface.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    pub version: String,
    /// Notes de version écrites dans `latest.json`, s'il y en a.
    pub notes: Option<String>,
    /// Cette version demande un macOS plus récent que celui de ce Mac : elle se
    /// dit, mais ne s'installe pas (#1431).
    pub needs: Option<Needs>,
}

/// Le macOS que demande une version, et celui de ce Mac, tels qu'ils se lisent.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Needs {
    /// « 14 », ou « 13.3 ».
    pub minimum: String,
    /// « 13.6 ».
    pub system: String,
}

/// Un numéro de version de macOS : majeur, mineur, correctif.
type MacOs = (u64, u64, u64);

/// « 13 », « 13.6 » ou « 13.6.1 » ; rien pour un autre texte.
fn parse_macos(text: &str) -> Option<MacOs> {
    let parts = text.split('.').map(|part| part.parse().ok()).collect::<Option<Vec<u64>>>()?;
    match parts[..] {
        [major] => Some((major, 0, 0)),
        [major, minor] => Some((major, minor, 0)),
        [major, minor, patch] => Some((major, minor, patch)),
        _ => None,
    }
}

/// Le vrai numéro du système. À une app liée à un SDK plus ancien, macOS 11 se
/// dit 10.16, et macOS 26 se dit 16 : il n'y a pas eu de macOS 16 à 25. Nos
/// builds sont liés à un SDK récent et reçoivent le vrai numéro ; ceci évite
/// qu'un autre SDK fasse refuser une version à tort.
fn real_macos(version: MacOs) -> MacOs {
    match version {
        (10, 16.., _) => (11, 0, 0),
        (major @ 16..=25, minor, patch) => (major + 10, minor, patch),
        version => version,
    }
}

/// Le macOS qui manque pour ouvrir la version que décrit `manifest`, le contenu
/// de `latest.json`. Rien si ce Mac l'ouvre, hors du Mac (`system` absent), et
/// si le champ manque ou ne se lit pas : un champ abîmé ne doit pas priver tout
/// le monde de mises à jour, et la publication le contrôle
/// (`outils/verifier-latest-json.sh`).
fn needs(manifest: &serde_json::Value, system: Option<MacOs>) -> Option<Needs> {
    let system = real_macos(system?);
    let field = manifest.get("minimumMacOS")?;
    let Some(minimum) = field.as_str().and_then(parse_macos).map(real_macos) else {
        tracing::warn!("latest.json : macOS minimal illisible, la version est proposée quand même");
        return None;
    };
    let shown = |(major, minor, patch): MacOs| match (minor, patch) {
        (0, 0) => format!("{major}"),
        (_, 0) => format!("{major}.{minor}"),
        _ => format!("{major}.{minor}.{patch}"),
    };
    (minimum > system).then(|| Needs { minimum: shown(minimum), system: shown(system) })
}

/// Le macOS de ce Mac ; rien sur un autre système.
fn system() -> Option<MacOs> {
    #[cfg(target_os = "macos")]
    {
        let version = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
        let part = |number: isize| u64::try_from(number).unwrap_or(0);
        Some((part(version.majorVersion), part(version.minorVersion), part(version.patchVersion)))
    }
    #[cfg(not(target_os = "macos"))]
    None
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

/// `dev` : compilation de développement, ou version d'essai (`identite.rs`). `appimage` : lancé depuis une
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
    // La page ne l'appelle pas au téléphone, où sa phrase sur le site serait
    // fausse : TestFlight et l'APK y tiennent lieu de mise à jour.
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
pub use desktop::{Pending, quitting, relaunch};

#[cfg(desktop)]
mod desktop {
    use std::{
        sync::{
            Mutex, PoisonError,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::Duration,
    };

    use anyhow::{Context, Result};
    use tauri::{AppHandle, Emitter, Manager, Runtime};
    use tauri_plugin_updater::{Update, UpdaterExt};
    use url::Url;

    use super::{Available, MacOs, Mode, Progress, feed, mode_of, needs, system, trial_number};

    /// Délai pour lire `latest.json`.
    const CHECK_TIMEOUT: Duration = Duration::from_secs(20);

    /// Délai pour télécharger l'archive, quelques dizaines de mégaoctets.
    const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

    /// Ce que l'app a pour se relancer d'elle-même, avant le secours. Plus long
    /// que tout ce qu'attend une sortie normale (`RunEvent::Exit`, `lib.rs`) :
    /// deux secondes pour un appel, six pour la synthèse, deux pour la position
    /// lue. Le secours ne coupe donc pas une sortie qui avance.
    const RELAUNCH_PATIENCE: Duration = Duration::from_secs(15);

    /// Après quoi l'app se termine, même si la relance n'a pas rendu la main.
    const LAST_PATIENCE: Duration = Duration::from_secs(5);

    /// La mise à jour trouvée, en attente du clic « Installer et redémarrer ».
    #[derive(Default)]
    pub struct Pending(Mutex<Option<Update>>);

    pub fn mode() -> Mode {
        mode_of(
            cfg!(debug_assertions) || feed(crate::identite::IDENTIFIER).is_none(),
            cfg!(target_os = "linux"),
            std::env::var_os("APPIMAGE").is_some(),
        )
    }

    /// Faux dans une compilation de développement, et sous Linux hors d'une
    /// AppImage : le paquet `.deb` ne se remplace pas lui-même.
    fn supported() -> bool {
        mode() == Mode::Auto
    }

    pub async fn check(app: &AppHandle) -> Result<Option<Available>> {
        let Some((endpoint, trial)) = feed(crate::identite::IDENTIFIER).filter(|_| supported()) else {
            return Ok(None);
        };
        find(app, endpoint, system(), trial).await
    }

    /// Lit le `latest.json` de `endpoint` et garde la mise à jour trouvée pour
    /// `install`. L'adresse n'est un paramètre que pour les essais, qui lisent
    /// un serveur local (#912) : l'app ne passe que celle de `feed`, par
    /// `check`, et rien ne permet de la changer dans une app publiée. `system` :
    /// le macOS de ce Mac. Une version qu'il n'ouvrirait pas est rendue, mais pas
    /// gardée : rien ne peut donc l'installer. `trial` : seul un numéro d'essai
    /// plus récent que celui, d'essai aussi, qui tourne est proposé. Une version
    /// d'essai construite à la main, sans numéro d'essai, reste donc en place.
    async fn find<R: Runtime>(
        app: &AppHandle<R>,
        endpoint: &str,
        system: Option<MacOs>,
        trial: bool,
    ) -> Result<Option<Available>> {
        let mut builder = app.updater_builder().endpoints(vec![Url::parse(endpoint)?])?.timeout(CHECK_TIMEOUT);
        // Windows (#713) : l'installateur attend la fin de ce processus avant
        // de remplacer l'app (`nsis/hooks.nsh`). Sans cela, il la voyait encore
        // se fermer, renonçait, et l'agent restait sans Alpaga.
        #[cfg(windows)]
        {
            builder = builder.installer_arg(format!("/ALPAGAPID={}", std::process::id()));
        }
        if trial {
            builder = builder.version_comparator(|current, release| {
                trial_number(&current.to_string())
                    && trial_number(&release.version.to_string())
                    && release.version > current
            });
        }
        let updater = builder.build().context("vérification des mises à jour")?;
        let mut update = updater.check().await.context("recherche d'une mise à jour")?;
        let found = update.as_ref().map(|update| Available {
            version: update.version.clone(),
            notes: update.body.clone().filter(|notes| !notes.trim().is_empty()),
            needs: needs(&update.raw_json, system),
        });
        match &found {
            Some(Available { version, needs: Some(needs), .. }) => {
                tracing::info!("version {version} : demande macOS {}, ce Mac a {}", needs.minimum, needs.system);
                update = None;
            }
            Some(found) => tracing::info!("version {} disponible", found.version),
            None => {}
        }
        *app.state::<Pending>().0.lock().unwrap_or_else(PoisonError::into_inner) = update;
        Ok(found)
    }

    /// La mise à jour gardée par `find`.
    fn pending<R: Runtime>(app: &AppHandle<R>) -> Result<Update> {
        let mut update = app
            .state::<Pending>()
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .context("aucune mise à jour en attente")?;
        update.timeout = Some(DOWNLOAD_TIMEOUT);
        Ok(update)
    }

    /// Télécharge l'archive, en disant l'avancement à l'interface, et vérifie
    /// sa signature avec la clé publique de la configuration. Rien n'est
    /// installé ici : une archive refusée laisse l'app en place.
    async fn download<R: Runtime>(app: &AppHandle<R>, update: &Update) -> Result<Vec<u8>> {
        let handle = app.clone();
        let mut downloaded = 0u64;
        let mut shown = None;
        update
            .download(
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
            .context("installation de la mise à jour")
    }

    pub async fn install(app: &AppHandle) -> Result<()> {
        let update = pending(app)?;
        // Sous Windows, l'installateur arrête l'app sans sortie normale (#777).
        crate::window_state::save(app);
        let archive = download(app, &update).await?;
        // Même raison : cet arrêt n'est pas une ouverture mal finie (#1186).
        app.state::<crate::launches::Launches>().settle();
        // `install` vérifie de nouveau la signature avant de toucher à l'app.
        update.install(archive).context("installation de la mise à jour")?;
        tracing::info!("version {} installée, redémarrage", update.version);
        relaunch(app);
        Ok(())
    }

    /// À qui revient la relance : au premier qui la prend, et à lui seul. Deux
    /// Alpaga ouverts ensemble écriraient dans la même base.
    struct Turn(AtomicBool);

    impl Turn {
        const fn new() -> Self {
            Self(AtomicBool::new(false))
        }

        /// Vrai une seule fois.
        fn take(&self) -> bool {
            !self.0.swap(true, Ordering::SeqCst)
        }
    }

    static TURN: Turn = Turn::new();

    /// Fin de la sortie normale, sur le fil principal : la suite, dans Tauri,
    /// relance l'app. Si le secours s'en charge déjà, ce fil s'arrête ici, et le
    /// secours termine l'app.
    pub fn quitting() {
        if !TURN.take() {
            loop {
                thread::park();
            }
        }
    }

    /// Relance l'app, et rend la main tout de suite (#1899).
    ///
    /// Jamais `AppHandle::restart` ici : hors du fil principal, il endort pour
    /// toujours le fil qui l'appelle. Or ce fil est un de ceux du moteur, et
    /// peut être celui qui sert l'horloge et le réseau de tokio, qu'aucun autre
    /// ne reprend alors. Les délais de la sortie ne finissaient plus, et l'app
    /// restait figée. `clippy.toml` le refuse partout.
    pub fn relaunch(app: &AppHandle) {
        let handle = app.clone();
        let rescue = move || {
            tracing::warn!("l'app n'a pas quitté en {} s : relance de secours", RELAUNCH_PATIENCE.as_secs());
            // Le verrou d'instance unique est rendu d'abord, comme à la sortie
            // normale : la nouvelle app pourrait croire l'ancienne encore là.
            tauri_plugin_single_instance::destroy(&handle);
            tauri::process::restart(&handle.env());
        };
        hand_over(&TURN, RELAUNCH_PATIENCE, LAST_PATIENCE, rescue, || leave_now(), || app.request_restart());
    }

    /// Demande la relance (`request`), sous la garde d'un fil du système, qui ne
    /// dépend ni de tokio, ni du fil principal. Après `patience`, il relance
    /// l'app (`rescue`) si la sortie normale n'en est pas là ; puis, après
    /// `last`, il la termine (`quit`) dans tous les cas. Une app qui se relance
    /// bien a disparu avant, et ses fils avec elle.
    fn hand_over(
        turn: &'static Turn,
        patience: Duration,
        last: Duration,
        rescue: impl FnOnce() + Send + 'static,
        quit: impl FnOnce() + Send + 'static,
        request: impl FnOnce(),
    ) {
        let guard = move || {
            thread::sleep(patience);
            let ours = turn.take();
            // Avant `rescue`, qui peut ne pas rendre la main.
            let ending = move || {
                thread::sleep(last);
                quit();
            };
            if let Err(e) = thread::Builder::new().name("fin-de-relance".into()).spawn(ending) {
                tracing::warn!("relance : pas de fil pour terminer l'app : {e}");
            }
            if ours {
                rescue();
            }
        };
        if let Err(e) = thread::Builder::new().name("relance".into()).spawn(guard) {
            tracing::warn!("relance sans secours : {e}");
        }
        request();
    }

    /// Termine l'app sans passer par les fonctions de fin des bibliothèques
    /// (`atexit`), qui peuvent attendre le fil principal, déjà bloqué.
    fn leave_now() -> ! {
        #[cfg(unix)]
        {
            // Sans la crate `libc`, comme `open_files.rs`.
            unsafe extern "C" {
                fn _exit(status: std::ffi::c_int) -> !;
            }
            // SAFETY : `_exit` ne lit rien et ne rend jamais la main.
            unsafe { _exit(0) }
        }
        #[cfg(not(unix))]
        std::process::exit(0)
    }

    /// Recherche et téléchargement contre un serveur local (#912), dans une
    /// app factice de Tauri : ni réseau, ni installation.
    #[cfg(test)]
    mod tests {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            sync::{Arc, Mutex},
        };

        use tauri::{
            App, Listener,
            test::{MockRuntime, mock_builder, mock_context, noop_assets},
        };

        use super::*;
        use crate::updates::Needs;
        use crate::updates::{STABLE, TRIAL_FEED};

        // Les vecteurs d'essai publics de tauri-plugin-updater 2.14 : une paire
        // de clés jetable, et la signature de l'archive `test` pour la version
        // 2.0.0. Encodés en base64, comme dans `tauri.conf.json` et `latest.json`.
        const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEE0OUVGNDc0NkZBNkU2RDcKUldUWDVxWnZkUFNlcERHV2cyYno4bjZBclFuQk13Z1FLMWdlVm9zb3JjYkx6Y3VuRCtLSitjWWU=";
        const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUWDVxWnZkUFNlcFBGMnpzanZQL0wvVFF0QkxSbldSdmFxKzRvbUsxVUV1Z3RRcC9VU3JHaUkxdjc2MnNEeTNpZDNhb3I3YlJDOUVUeWVvdDZsTUhIcldvWjVoalVNMVFjPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzkxNjQ5MDUxCWZpbGU6cGF5bG9hZAl2ZXJzaW9uOjIuMC4wCkREcTJDTE9FbDVjUW1DMmVKUkhsblpQVlZpT1pzdTFDanBQS1FvZWk0QS9YQmZrRHFHTzBCK1FNcmNySGdFUTVxVjNtbmU3NXRkRldoSnBxVVhoOUFBPT0=";
        /// L'archive que `SIGNATURE` signe.
        const ARCHIVE: &[u8] = b"test";
        /// Une autre paire de clés jetable du greffon, et sa signature de la même
        /// archive, faite par minisign : elle ne porte pas de numéro de version.
        const PUBKEY_UNVERSIONED: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXkgRTc2MjBGMTg0MkI0RTgxRgpSV1FmNkxSQ0dBOWk1M21sWWVjTzRJelQ1MVRHUHB2V3VjTlNDaDFDQk0wUVRhTG43M1k3R0ZPMw==";
        const SIGNATURE_UNVERSIONED: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIG1pbmlzaWduIHNlY3JldCBrZXkKUlVRZjZMUkNHQTlpNTU5cjNnN1YxcU55SkRBcEdpcDhNZnFjYWRJZ1Q5Q3VoVjNFTWhIb04xbUdUa1VpZEYvejdTcmxRZ1hkeThvZmpiN2JOSkp5bERPb2NyQ284S0x6WndvPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNjMzNzAwODM1CWZpbGU6dGVzdAlwcmVoYXNoZWQKd0xNRGp5OUZMQXV4WjNxNE5sRXZrZ3R5aHJyMGd0VHU2S0M0S0JKZElUYmJPZUFpMXpCSVlvMHY0aVRndDhqSnBJaWRSSm5wOTRBQlFrSkFnQW9vQlE9PQ==";

        /// Le blocage du #1899. Une tâche réveillée par l'horloge demande la
        /// relance ; la sortie, sur un autre fil, attend alors un délai de tokio.
        /// Si la demande gardait son fil, comme `AppHandle::restart`, ce délai ne
        /// finirait jamais.
        #[test]
        fn demander_la_relance_n_arrete_pas_l_horloge_de_la_sortie() {
            static TURN: Turn = Turn::new();
            let engine = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
            let (asked, exit) = std::sync::mpsc::channel();
            engine.spawn(async move {
                tokio::time::sleep(Duration::from_millis(200)).await;
                let request = move || asked.send(()).unwrap();
                hand_over(&TURN, Duration::from_secs(600), Duration::ZERO, || {}, || {}, request);
            });
            exit.recv_timeout(Duration::from_secs(10)).expect("la relance est demandée");
            let (done, ended) = std::sync::mpsc::channel();
            let handle = engine.handle().clone();
            thread::spawn(move || {
                let waiting =
                    async { tokio::time::timeout(Duration::from_millis(200), std::future::pending::<()>()).await };
                let _ = done.send(handle.block_on(waiting).is_err());
            });
            let ended = ended.recv_timeout(Duration::from_secs(10));
            // Sans attendre les fils : en cas d'échec, l'un d'eux ne finit pas.
            engine.shutdown_background();
            assert_eq!(ended, Ok(true), "le délai de la sortie ne finit pas");
        }

        /// Ce que fait le secours, dans l'ordre, pour une app qui ne quitte pas.
        fn rescued(turn: &'static Turn) -> Vec<&'static str> {
            let (log, events) = std::sync::mpsc::channel();
            let (rescue, quit) = (log.clone(), log.clone());
            // Assez longs pour que l'ordre tienne sur une machine chargée.
            hand_over(
                turn,
                Duration::from_secs(1),
                Duration::from_secs(2),
                move || rescue.send("relance").unwrap(),
                move || quit.send("fin").unwrap(),
                move || log.send("demande").unwrap(),
            );
            // Jusqu'à ce que les deux fils aient fini.
            events.iter().collect()
        }

        #[test]
        fn une_app_qui_ne_quitte_pas_est_relancee_puis_terminee() {
            static TURN: Turn = Turn::new();
            assert_eq!(rescued(&TURN), ["demande", "relance", "fin"]);
            assert!(!TURN.take(), "la sortie normale ne relance plus");
        }

        /// La sortie normale a pris la relance, puis se bloque : l'app se termine,
        /// sans seconde relance.
        #[test]
        fn la_relance_n_a_lieu_qu_une_fois() {
            static TURN: Turn = Turn::new();
            assert!(TURN.take());
            assert_eq!(rescued(&TURN), ["demande", "fin"]);
        }

        /// Le réglage du greffon dans l'app publiée.
        fn published() -> serde_json::Value {
            let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
            config["plugins"]["updater"].clone()
        }

        fn app(version: &str) -> App<MockRuntime> {
            app_trusting(version, PUBKEY)
        }

        /// Une app factice à la version `version`, avec le greffon de mise à
        /// jour, réglé comme celui de l'app publiée à deux choses près : la clé
        /// `pubkey`, et l'adresse sans TLS du serveur local, qu'il autorise.
        fn app_trusting(version: &str, pubkey: &str) -> App<MockRuntime> {
            let mut context = mock_context(noop_assets());
            context.package_info_mut().version = version.parse().unwrap();
            let mut config = published();
            config["pubkey"] = pubkey.into();
            config["dangerousInsecureTransportProtocol"] = true.into();
            context.config_mut().plugins.0.insert("updater".into(), config);
            mock_builder()
                .plugin(tauri_plugin_updater::Builder::new().build())
                .manage(Pending::default())
                .build(context)
                .unwrap()
        }

        /// Un faux serveur de versions sur une adresse locale : il annonce
        /// `version` dans `latest.json` et sert `archive`. Rend l'adresse de
        /// `latest.json`.
        fn serve(version: &str, notes: &str, archive: &'static [u8]) -> String {
            serve_signed(version, notes, archive, SIGNATURE)
        }

        fn serve_signed(version: &str, notes: &str, archive: &'static [u8], signature: &str) -> String {
            serve_with(version, notes, archive, signature, None)
        }

        /// `minimum` : le champ `minimumMacOS` de `latest.json`, s'il y est.
        fn serve_with(
            version: &str,
            notes: &str,
            archive: &'static [u8],
            signature: &str,
            minimum: Option<&str>,
        ) -> String {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let platform = tauri_plugin_updater::target().unwrap();
            let mut manifest = serde_json::json!({
                "version": version,
                "notes": notes,
                "pub_date": "2026-12-22T00:00:00Z",
                "platforms": { platform: { "url": format!("{base}/archive"), "signature": signature } },
            });
            if let Some(minimum) = minimum {
                manifest["minimumMacOS"] = minimum.into();
            }
            let manifest = manifest.to_string();
            std::thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let mut request = Vec::new();
                    let mut byte = [0u8; 1];
                    while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                        request.push(byte[0]);
                    }
                    let (kind, body) = if request.starts_with(b"GET /latest.json ") {
                        ("application/json", manifest.as_bytes())
                    } else {
                        ("application/octet-stream", archive)
                    };
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body));
                }
            });
            format!("{base}/latest.json")
        }

        #[tokio::test]
        async fn une_version_plus_recente_est_proposee() {
            let app = app("1.0.0");
            let found = find(app.handle(), &serve("2.0.0", "Les nouveautés.", ARCHIVE), None, false).await.unwrap();
            assert_eq!(
                found,
                Some(Available { version: "2.0.0".into(), notes: Some("Les nouveautés.".into()), needs: None })
            );
            assert_eq!(pending(app.handle()).unwrap().version, "2.0.0");

            // Des notes vides ne sont pas des notes.
            let found = find(app.handle(), &serve("2.0.0", " \n", ARCHIVE), None, false).await.unwrap();
            assert_eq!(found, Some(Available { version: "2.0.0".into(), notes: None, needs: None }));
        }

        /// Après un retrait (`outils/retirer-version.sh`), « Latest » redescend :
        /// une app déjà passée à la version retirée ne se voit rien proposer.
        #[tokio::test]
        async fn la_meme_version_et_une_plus_ancienne_ne_sont_pas_proposees() {
            for installed in ["2.0.0", "2.0.1", "2.1.0-beta.1"] {
                let app = app(installed);
                let found = find(app.handle(), &serve("2.0.0", "", ARCHIVE), None, false).await.unwrap();
                assert_eq!(found, None, "version installée : {installed}");
                let waiting = pending(app.handle()).err().map(|e| e.to_string());
                assert_eq!(waiting.as_deref(), Some("aucune mise à jour en attente"));
            }
        }

        /// Une version que ce Mac ne pourrait pas ouvrir se dit, mais ne
        /// s'installe pas (#1431). Le vrai greffon lit ici un `latest.json` qui
        /// porte le champ : comme lui, les versions déjà installées l'ignorent.
        #[tokio::test]
        async fn une_version_pour_un_macos_plus_recent_ne_s_installe_pas() {
            let app = app("1.0.0");
            let with = |minimum| serve_with("2.0.0", "", ARCHIVE, SIGNATURE, minimum);
            // Une mise à jour possible, trouvée avant, ne reste pas en attente.
            assert!(find(app.handle(), &with(None), Some((13, 6, 0)), false).await.unwrap().is_some());
            assert!(pending(app.handle()).is_ok());
            let found = find(app.handle(), &with(Some("14.0")), Some((13, 6, 0)), false).await.unwrap().unwrap();
            assert_eq!(found.needs, Some(Needs { minimum: "14".into(), system: "13.6".into() }));
            assert!(pending(app.handle()).is_err());

            // Égal, plus bas, absent, et hors du Mac : proposée et installable.
            for (minimum, system) in [
                (Some("13.6"), Some((13, 6, 0))),
                (Some("13.0"), Some((13, 6, 0))),
                (None, Some((13, 6, 0))),
                (Some("14.0"), None),
            ] {
                let found = find(app.handle(), &with(minimum), system, false).await.unwrap().unwrap();
                assert_eq!(found.needs, None, "{minimum:?} {system:?}");
                assert!(pending(app.handle()).is_ok(), "{minimum:?} {system:?}");
            }
        }

        /// Une recherche sans résultat efface la mise à jour trouvée avant elle.
        #[tokio::test]
        async fn une_recherche_vide_oublie_la_mise_a_jour_en_attente() {
            let app = app("1.0.0");
            assert!(find(app.handle(), &serve("2.0.0", "", ARCHIVE), None, false).await.unwrap().is_some());
            assert!(find(app.handle(), &serve("1.0.0", "", ARCHIVE), None, false).await.unwrap().is_none());
            assert!(pending(app.handle()).is_err());
        }

        #[tokio::test]
        async fn une_archive_bien_signee_est_telechargee_avec_son_avancement() {
            let app = app("1.0.0");
            let progress = Arc::new(Mutex::new(Vec::new()));
            let seen = progress.clone();
            app.listen("update-progress", move |event| seen.lock().unwrap().push(event.payload().to_owned()));
            find(app.handle(), &serve("2.0.0", "", ARCHIVE), None, false).await.unwrap();

            let archive = download(app.handle(), &pending(app.handle()).unwrap()).await.unwrap();
            assert_eq!(archive, ARCHIVE);
            assert_eq!(progress.lock().unwrap().last().map(String::as_str), Some(r#"{"downloaded":4,"total":4}"#));
        }

        /// Une archive qui n'est pas celle que la clé a signée est refusée au
        /// téléchargement : `install` s'arrête là, avant de toucher à l'app.
        #[tokio::test]
        async fn une_archive_mal_signee_est_refusee() {
            let app = app("1.0.0");
            find(app.handle(), &serve("2.0.0", "", b"archive falsifiee"), None, false).await.unwrap();

            let refused = download(app.handle(), &pending(app.handle()).unwrap()).await.unwrap_err();
            assert_eq!(refused.to_string(), "installation de la mise à jour");
            // La cause est la signature, pas le réseau.
            let cause = refused.downcast_ref::<tauri_plugin_updater::Error>();
            assert!(matches!(cause, Some(tauri_plugin_updater::Error::Minisign(_))), "{refused:#}");
            // La mise à jour reste en attente : « Réessayer » relance le téléchargement.
            assert!(pending(app.handle()).is_ok());
        }

        /// `latest.json` n'est pas signé : un numéro plus grand, avec l'archive
        /// et la signature d'une version plus ancienne, est refusé (#990).
        #[tokio::test]
        async fn une_archive_signee_pour_une_autre_version_est_refusee() {
            let app = app("2.0.1");
            assert!(find(app.handle(), &serve("3.0.0", "", ARCHIVE), None, false).await.unwrap().is_some());

            let refused = download(app.handle(), &pending(app.handle()).unwrap()).await.unwrap_err();
            let cause = refused.downcast_ref::<tauri_plugin_updater::Error>();
            assert!(
                matches!(cause, Some(tauri_plugin_updater::Error::SignedVersionMismatch { signed, announced })
                    if signed == "2.0.0" && announced == "3.0.0"),
                "{refused:#}"
            );
        }

        /// Une signature juste, mais qui ne dit pas pour quelle version, est
        /// refusée aussi : sinon elle passerait pour n'importe laquelle.
        #[tokio::test]
        async fn une_signature_sans_numero_de_version_est_refusee() {
            let app = app_trusting("1.0.0", PUBKEY_UNVERSIONED);
            find(app.handle(), &serve_signed("2.0.0", "", ARCHIVE, SIGNATURE_UNVERSIONED), None, false).await.unwrap();

            let refused = download(app.handle(), &pending(app.handle()).unwrap()).await.unwrap_err();
            let cause = refused.downcast_ref::<tauri_plugin_updater::Error>();
            assert!(matches!(cause, Some(tauri_plugin_updater::Error::MissingSignedVersion)), "{refused:#}");
        }

        /// L'app publiée ne lit que GitHub, en HTTPS. Hors d'une compilation de
        /// développement, le greffon refuse toute autre adresse, sauf si la
        /// configuration le permet : celle de l'app ne permet rien.
        #[test]
        fn l_app_publiee_ne_lit_que_github_en_https() {
            assert!(STABLE.starts_with("https://github.com/SocialGouv-OpenSource/alpaga/releases/latest/download/"));
            let updater = published();
            let updater = updater.as_object().unwrap();
            let allowed = ["pubkey", "requireSignedVersion", "windows"];
            assert!(updater.keys().all(|key| allowed.contains(&key.as_str())), "{:?}", updater.keys());
        }

        /// L'app publiée ne lit jamais l'adresse de l'essai, ni l'essai celle
        /// de l'app publiée (#1704).
        #[test]
        fn chaque_app_ne_lit_que_son_adresse() {
            let identifier = |config: &str| {
                let config: serde_json::Value = serde_json::from_str(config).unwrap();
                config["identifier"].as_str().unwrap().to_owned()
            };
            let published = identifier(include_str!("../tauri.conf.json"));
            let trial = identifier(include_str!("../tauri.essai.conf.json"));
            assert_eq!(feed(&published), Some((STABLE, false)));
            assert_eq!(feed(&trial), Some((TRIAL_FEED, true)));
            assert!(TRIAL_FEED.starts_with("https://github.com/SocialGouv-OpenSource/alpaga/releases/download/essai/"));
            assert!(!TRIAL_FEED.contains("/releases/latest/"));
            assert_eq!(feed(&identifier(include_str!("../tauri.essai-voix.conf.json"))), None);
        }

        /// Une version d'essai n'accepte qu'un numéro d'essai plus récent.
        #[tokio::test]
        async fn un_essai_n_accepte_qu_un_essai_plus_recent() {
            for (current, announced, offered) in [
                ("0.4.31-essai.1", "0.4.31-essai.2", true),
                ("0.4.31-essai.1", "0.4.32-essai.1", true),
                ("0.4.31-essai.2", "0.4.32-essai.1", true),
                ("0.4.31-essai.9", "0.4.31-essai.10", true),
                ("0.4.31-essai.2", "0.4.31-essai.1", false),
                ("0.4.31-essai.2", "0.4.31-essai.2", false),
                ("0.4.32-essai.1", "0.4.31-essai.2", false),
                ("0.4.31-essai.1", "0.4.31", false),
                ("0.4.31-essai.1", "0.4.32", false),
                // Construite à la main : pas de numéro d'essai.
                ("0.4.30", "0.4.31-essai.1", false),
            ] {
                let app = app(current);
                let found = find(app.handle(), &serve(announced, "", ARCHIVE), None, true).await.unwrap();
                assert_eq!(found.is_some(), offered, "{current} → {announced}");
            }
        }

        #[test]
        fn rien_n_est_cherche_dans_une_compilation_de_developpement() {
            assert_eq!(
                supported(),
                !cfg!(debug_assertions) && (!cfg!(target_os = "linux") || std::env::var_os("APPIMAGE").is_some())
            );
            #[cfg(debug_assertions)]
            assert!(!supported());
        }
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

    /// Le macOS minimal face à celui du Mac (#1431).
    #[test]
    fn le_macos_minimal_se_compare_a_celui_du_mac() {
        let missing = |minimum: serde_json::Value, system: &str| {
            needs(&serde_json::json!({ "minimumMacOS": minimum }), parse_macos(system)).map(|n| (n.minimum, n.system))
        };
        let some = |minimum: &str, system: &str| Some((minimum.to_owned(), system.to_owned()));
        assert_eq!(missing("14.0".into(), "13.6"), some("14", "13.6"));
        assert_eq!(missing("13.3".into(), "13.2.1"), some("13.3", "13.2.1"));
        for system in ["13.3", "13.3.1", "13.10", "14.0", "26.1", "27.2.1"] {
            assert_eq!(missing("13.3".into(), system), None, "{system}");
        }

        // De chaque côté des sauts de numéro : macOS 11 dit 10.16, macOS 26 dit
        // 16, à une app liée à un SDK plus ancien.
        assert_eq!(missing("11.0".into(), "10.15.7"), some("11", "10.15.7"));
        assert_eq!(missing("11.0".into(), "10.16"), None);
        assert_eq!(missing("13.0".into(), "10.16"), some("13", "11"));
        assert_eq!(missing("26.0".into(), "15.7"), some("26", "15.7"));
        assert_eq!(missing("26.0".into(), "16.0"), None);
        assert_eq!(missing("26.2".into(), "16.1"), some("26.2", "26.1"));
        assert_eq!(missing("26.0".into(), "26.0"), None);
        assert_eq!(missing("27.0".into(), "16.4"), some("27", "26.4"));

        // Un champ abîmé ne prive personne de mises à jour.
        for broken in [serde_json::json!(null), "".into(), "macOS 14".into(), "14.0.0.1".into(), 14.into()] {
            assert_eq!(missing(broken.clone(), "13.6"), None, "{broken}");
        }
        assert_eq!(needs(&serde_json::json!({}), Some((13, 6, 0))), None);
    }

    /// Le système rend son vrai numéro à cette compilation : celui que `sw_vers`
    /// affiche.
    #[cfg(target_os = "macos")]
    #[test]
    fn le_macos_de_ce_mac_est_lu() {
        let output = std::process::Command::new("sw_vers").arg("-productVersion").output().unwrap();
        let shown = String::from_utf8(output.stdout).unwrap();
        assert_eq!(system().map(real_macos), parse_macos(shown.trim()));
    }

    #[test]
    fn la_version_proposee_se_lit_en_camel_case() {
        let json = serde_json::to_value(Available { version: "0.5.0".into(), notes: None, needs: None }).unwrap();
        assert_eq!(json, serde_json::json!({ "version": "0.5.0", "notes": null, "needs": null }));
    }
}
