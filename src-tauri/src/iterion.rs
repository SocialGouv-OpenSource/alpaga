//! iterion, le moteur des workflows d'IA (#1019) : la synthèse des canaux
//! (#1018) le lance.
//!
//! Il n'est pas livré avec l'app. C'est un programme de plus de 150 Mo, que
//! seuls téléchargent ceux qui activent une fonction qui s'en sert, depuis les
//! versions publiées d'iterion sur GitHub.
//!
//! Ce qui tourne est épinglé : `iterion/pin.rs` donne, pour une version et pour
//! chaque système, la taille et l'empreinte SHA-384 du binaire, relevées une
//! fois sa signature vérifiée (`outils/epingler-iterion.sh`). Un fichier qui
//! n'a pas cette taille et cette empreinte n'est ni gardé ni lancé : ni le
//! réseau, ni un mandataire, ni GitHub n'y changent rien.
//!
//! Alpaga ne passe à iterion qu'un environnement réduit à quelques variables
//! du système (`PASSED`), et le lance dans un dossier où un `.env` vide
//! l'empêche d'aller lire ceux du poste. Pour un workflow
//! (`iterion/desktop/workflow.rs`), s'y ajoutent l'adresse du service de
//! modèles et sa clé, qu'iterion ne reçoit que par cet environnement, et un
//! dossier de travail où il écrit en clair ce qu'il lit, effacé après chaque
//! lancement. Sous Linux et sur Mac, il tourne dans un bac du système
//! (`iterion/desktop/confine.rs`, `iterion/desktop/seatbelt.rs`). Sous Windows,
//! rien ne le confine encore : ce qui protège, c'est que seul le binaire épinglé
//! tourne.
//!
//! Bureau seulement : ni iOS ni Android ne lancent un second programme.

// Téléphone : seules les deux commandes servent, et répondent qu'il n'y a pas de moteur.
#![cfg_attr(mobile, allow(dead_code))]

mod pin;

use serde::Serialize;
use tauri::AppHandle;

// Lancer un workflow (#1021) : ce que la synthèse des canaux appelle.
#[cfg(desktop)]
pub(crate) use desktop::workflow;

/// Un binaire d'iterion : pour quel système, et ce qu'il doit être à l'octet près.
struct Asset {
    /// Système et processeur, comme `std::env::consts::OS` et `ARCH` les nomment.
    os: &'static str,
    arch: &'static str,
    /// Nom du fichier dans la version publiée.
    name: &'static str,
    size: u64,
    /// Empreinte SHA-384, en hexadécimal minuscule.
    sha384: &'static str,
}

/// Le moteur, tel que l'interface le montre.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Engine {
    /// Faux sur le téléphone, et sur un système sans binaire épinglé.
    pub supported: bool,
    pub version: &'static str,
    /// Octets à télécharger ; zéro sans moteur pour ce système.
    pub size: u64,
    pub installed: bool,
    /// Pourquoi ce système, qui a un moteur, ne peut pas le lancer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal: Option<&'static str>,
}

impl Engine {
    fn unsupported() -> Self {
        Self { supported: false, version: pin::VERSION, size: 0, installed: false, refusal: None }
    }
}

/// Avancement du téléchargement, pour la barre de l'interface.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Progress {
    downloaded: u64,
    total: u64,
}

/// Le moteur est-il possible sur ce poste, et déjà là ?
#[tauri::command]
pub async fn iterion_state(app: AppHandle) -> Result<Engine, String> {
    #[cfg(desktop)]
    let state = desktop::state_for(&app);
    #[cfg(mobile)]
    let state: anyhow::Result<Engine> = {
        let _ = &app;
        Ok(Engine::unsupported())
    };
    state.map_err(crate::fail)
}

/// Télécharge le moteur s'il n'est pas déjà là, vérifie sa taille et son
/// empreinte, puis qu'il se lance sur ce poste. L'avancement part vers la
/// page (`iterion-progress`).
#[tauri::command]
pub async fn iterion_install(app: AppHandle) -> Result<Engine, String> {
    #[cfg(desktop)]
    let done = desktop::install_for(&app).await;
    #[cfg(mobile)]
    let done: anyhow::Result<Engine> = {
        let _ = &app;
        Err(anyhow::anyhow!("pas de moteur de synthèse sur le téléphone"))
    };
    done.map_err(crate::fail)
}

#[cfg(desktop)]
mod desktop {
    use std::{
        ffi::OsString,
        fs,
        io::{Read, Write},
        path::{Path, PathBuf},
        process::{Command, Output, Stdio},
        thread::JoinHandle,
        time::{Duration, Instant},
    };

    use anyhow::{Context, Result, anyhow, bail};
    use matrix_sdk::reqwest::{self, redirect};
    use sha2::{Digest, Sha384};
    use tauri::{AppHandle, Emitter, Manager};
    use url::Url;

    use super::{
        Asset, Engine, Progress,
        pin::{ASSETS, VERSION},
    };

    /// Lancer un workflow dans un dossier de travail, et lire son issue (#1021).
    pub(crate) mod workflow;

    /// Lancer iterion dans le bac de processus du système (ADR 0003). Windows
    /// (#1310) le lance encore sans.
    #[cfg_attr(target_os = "macos", path = "seatbelt.rs")]
    #[cfg_attr(windows, path = "unconfined.rs")]
    mod confine;

    /// Lire et effacer ce qu'iterion laisse dans son dossier de travail.
    mod leftovers;

    /// Les versions publiées d'iterion.
    const RELEASES: &str = "https://github.com/iterion-cloud/iterion/releases/download";
    /// En-tête du téléchargement : il dit qui lit, sans rien du compte.
    const USER_AGENT: &str = concat!(
        "Alpaga/",
        env!("CARGO_PKG_VERSION"),
        " (moteur de synthese; +https://github.com/SocialGouv-OpenSource/alpaga)"
    );
    /// GitHub renvoie vers l'endroit où il range ses fichiers : une ou deux redirections.
    const MAX_REDIRECTS: usize = 5;
    const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
    /// Sans rien de reçu pendant ce délai, le téléchargement est abandonné.
    const PATIENCE: Duration = Duration::from_secs(60);
    /// Délai pour qu'iterion dise sa version.
    const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
    /// Intervalle entre deux regards sur un iterion qui tourne.
    const POLL: Duration = Duration::from_millis(50);
    /// Délai laissé aux sorties d'iterion pour se fermer, une fois qu'il a fini.
    const LINGER: Duration = Duration::from_secs(2);
    /// Octets gardés de chaque sortie d'iterion ; le reste est lu, puis oublié.
    const KEPT: usize = 1 << 20;
    /// Dossier des moteurs, dans les données locales de l'app.
    const ENGINES: &str = "moteurs";
    /// Événement de l'interface : avancement du téléchargement.
    const PROGRESS: &str = "iterion-progress";
    /// Ce qu'iterion reçoit de l'environnement d'Alpaga : de quoi trouver le
    /// système et ses certificats. Rien d'autre ne passe. Ni `PATH`, qui lui sert
    /// à lancer `git` dans son dossier ; ni le mandataire du poste, qu'il ne suit
    /// pas pour joindre un service de modèles, et dont l'adresse peut porter un
    /// mot de passe.
    const PASSED: &[&str] = &["SYSTEMROOT", "WINDIR", "TEMP", "TMP", "SSL_CERT_FILE", "SSL_CERT_DIR"];

    /// Un téléchargement à la fois : le second appel attend, puis trouve le moteur déjà là.
    static INSTALLING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// D'où vient le binaire : le client HTTP, l'adresse du dossier de la version,
    /// et le délai sans rien recevoir au bout duquel on renonce.
    struct Source {
        client: reqwest::Client,
        base: String,
        patience: Duration,
    }

    /// Les données locales de l'app : le moteur y reste d'un compte à l'autre.
    pub fn root(app: &AppHandle) -> Result<PathBuf> {
        app.path().app_local_data_dir().context("dossier des données locales")
    }

    /// Le binaire épinglé pour ce poste, s'il y en a un.
    pub fn current() -> Option<&'static Asset> {
        find(std::env::consts::OS, std::env::consts::ARCH)
    }

    fn find(os: &str, arch: &str) -> Option<&'static Asset> {
        ASSETS.iter().find(|asset| asset.os == os && asset.arch == arch)
    }

    /// Nom du dossier de la version épinglée, dans celui des moteurs.
    fn version_dir() -> String {
        format!("iterion-{VERSION}")
    }

    fn binary(root: &Path, asset: &Asset) -> PathBuf {
        root.join(ENGINES).join(version_dir()).join(asset.name)
    }

    /// Le moteur de ce poste, tel que l'interface le montre.
    pub fn state_for(app: &AppHandle) -> Result<Engine> {
        Ok(offered(&root(app)?, current(), confine::refusal()))
    }

    /// Un système qui ne sait pas confiner iterion n'a pas de moteur, même
    /// installé : la page dit pourquoi, et ne télécharge rien.
    fn offered(root: &Path, asset: Option<&Asset>, refusal: Option<&'static str>) -> Engine {
        if refusal.is_some() { Engine { refusal, ..Engine::unsupported() } } else { state(root, asset) }
    }

    /// Installé : un fichier de la bonne taille est là. Son empreinte est lue
    /// à l'installation, pas ici : la calculer prend une demi-seconde.
    fn state(root: &Path, asset: Option<&Asset>) -> Engine {
        let Some(asset) = asset else { return Engine::unsupported() };
        let installed = fs::metadata(binary(root, asset)).is_ok_and(|file| file.is_file() && file.len() == asset.size);
        Engine { supported: true, version: VERSION, size: asset.size, installed, refusal: None }
    }

    /// Le moteur de ce poste, installé, vérifié, et qui répond.
    pub async fn install_for(app: &AppHandle) -> Result<Engine> {
        let root = root(app)?;
        let asset = current().context("pas de moteur de synthèse pour ce système")?;
        let source = github()?;
        let handle = app.clone();
        let mut shown = None;
        // Un événement par pour cent.
        let progress = |downloaded: u64, total: u64| {
            let step = downloaded * 100 / total.max(1);
            if shown != Some(step) {
                shown = Some(step);
                let _ = handle.emit(PROGRESS, Progress { downloaded, total });
            }
        };
        ready(&root, asset, &source, confine::refusal(), progress).await?;
        tracing::info!("iterion {VERSION} prêt");
        Ok(state(&root, Some(asset)))
    }

    /// Le binaire de `asset` installé tel qu'épinglé, et qui répond sur ce poste.
    /// Avec un `refusal` du système, rien n'est téléchargé.
    async fn ready(
        root: &Path,
        asset: &Asset,
        source: &Source,
        refusal: Option<&'static str>,
        progress: impl FnMut(u64, u64),
    ) -> Result<PathBuf> {
        if let Some(refusal) = refusal {
            bail!(refusal);
        }
        let path = install(root, asset, source, progress).await?;
        answers(&path).await?;
        Ok(path)
    }

    /// Le client qui lit GitHub, et rien d'autre : chaque redirection est
    /// vérifiée. Le mandataire du poste est suivi, comme pour Tchap : c'est
    /// l'empreinte qui fait foi, pas le chemin.
    fn github() -> Result<Source> {
        github_from(reqwest::Client::builder())
    }

    /// [`github`] à partir de `builder` : un essai y coupe le mandataire du
    /// poste, sans toucher à la politique de redirection qu'il vérifie.
    fn github_from(builder: reqwest::ClientBuilder) -> Result<Source> {
        let client = builder
            .redirect(redirect::Policy::custom(|attempt| match refusal(attempt.previous().len(), attempt.url()) {
                Some(why) => attempt.error(why),
                None => attempt.follow(),
            }))
            .referer(false)
            .user_agent(USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .context("client HTTP du téléchargement d'iterion")?;
        Ok(Source { client, base: format!("{RELEASES}/{VERSION}"), patience: PATIENCE })
    }

    /// Pourquoi une redirection n'est pas suivie, après `previous` adresses
    /// déjà visitées : une de trop, ou une adresse hors de GitHub.
    fn refusal(previous: usize, url: &Url) -> Option<&'static str> {
        if previous >= MAX_REDIRECTS {
            Some("trop de redirections")
        } else if !from_github(url) {
            Some("redirection hors de GitHub")
        } else {
            None
        }
    }

    /// Une adresse de GitHub, en HTTPS : la page de la version, puis là où
    /// GitHub range ses fichiers.
    fn from_github(url: &Url) -> bool {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url.host_str().is_some_and(|host| host == "github.com" || host.ends_with(".githubusercontent.com"))
    }

    /// Le binaire de `asset` à sa place sous `root`, téléchargé s'il n'y est
    /// pas déjà, tel qu'épinglé. Les versions précédentes sont retirées.
    async fn install(
        root: &Path,
        asset: &Asset,
        source: &Source,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<PathBuf> {
        let _turn = INSTALLING.lock().await;
        let path = binary(root, asset);
        if path.is_file() {
            match verified(&path, asset).await {
                Ok(()) => return Ok(path),
                Err(e) => {
                    tracing::warn!("iterion déjà là mais refusé, téléchargé de nouveau : {e:#}");
                    fs::remove_file(&path).context("retrait d'un iterion refusé")?;
                }
            }
        }
        let dir = path.parent().context("dossier d'iterion")?;
        crate::logs::create_private_dir(dir).context("création du dossier d'iterion")?;
        let partial = partial(dir, asset, std::process::id());
        // Le reste d'un processus disparu, qui portait ce numéro.
        if let Err(e) = fs::remove_file(&partial)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e).context("retrait d'un ancien téléchargement d'iterion");
        }
        download(source, asset, &partial, &path, &mut progress).await?;
        remove_partials(dir, asset);
        let removed = remove_other_versions(&root.join(ENGINES), &version_dir());
        if removed > 0 {
            tracing::info!("iterion : {removed} version(s) précédente(s) retirée(s)");
        }
        Ok(path)
    }

    /// Le fichier où le processus `process` écrit son téléchargement : à lui
    /// seul. Deux Alpaga qui installent en même temps n'écrivent jamais dans
    /// le même fichier.
    fn partial(dir: &Path, asset: &Asset, process: u32) -> PathBuf {
        dir.join(format!("{}.partiel-{process}", asset.name))
    }

    /// Télécharge `asset` dans `partial`, un fichier neuf, puis le met à sa
    /// place, `path`. Le fichier reste verrouillé jusque-là : un autre Alpaga
    /// qui finit son propre téléchargement ne le retire pas
    /// ([`remove_partials`]). Rien d'un téléchargement refusé ne reste sur le
    /// disque.
    async fn download(
        source: &Source,
        asset: &Asset,
        partial: &Path,
        path: &Path,
        progress: &mut impl FnMut(u64, u64),
    ) -> Result<()> {
        let mut file = private_file().create_new(true).open(partial).context("création du fichier d'iterion")?;
        let placed = async {
            file.lock().context("verrou du téléchargement d'iterion")?;
            fetch(source, asset, &mut file, progress).await?;
            make_executable(partial)?;
            fs::rename(partial, path).context("mise en place d'iterion")
        }
        .await;
        drop(file);
        if placed.is_err() {
            let _ = fs::remove_file(partial);
        }
        placed
    }

    /// Retire de `dir` les téléchargements abandonnés, quel que soit le
    /// processus qui les a laissés. Celui qu'un autre Alpaga écrit encore est
    /// verrouillé, et reste. Entre la création de son fichier et son verrou,
    /// il peut encore être retiré : son téléchargement échoue alors, et se
    /// refait à la demande suivante.
    fn remove_partials(dir: &Path, asset: &Asset) {
        let prefix = format!("{}.partiel-", asset.name);
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) && !held(&entry) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Un téléchargement qu'un autre Alpaga écrit encore : il en tient le
    /// verrou. Ce qui n'est pas un fichier ordinaire (lien, tube) n'en est pas
    /// un, et ne s'ouvre pas : un tube bloquerait l'ouverture. Ouvert en
    /// lecture : ouvert en écriture, il ferait refuser le lancement du binaire
    /// qu'un autre Alpaga vient d'y mettre en place (« Text file busy »). Sur
    /// NFS, un verrou exclusif sur un fichier ouvert en lecture échoue : un
    /// téléchargement y est pris pour abandonné. Un fichier qu'on ne peut ni
    /// ouvrir ni verrouiller, pour une autre raison qu'un verrou tenu, n'est
    /// tenu par personne.
    fn held(entry: &fs::DirEntry) -> bool {
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            return false;
        }
        let Ok(file) = fs::File::open(entry.path()) else { return false };
        matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock))
    }

    /// Télécharge `asset` dans `file`, et le refuse s'il n'est pas tel qu'épinglé.
    async fn fetch(
        source: &Source,
        asset: &Asset,
        file: &mut fs::File,
        progress: &mut impl FnMut(u64, u64),
    ) -> Result<()> {
        let url = format!("{}/{}", source.base, asset.name);
        let mut response = patient(source, source.client.get(&url).send())
            .await?
            .with_context(|| format!("téléchargement de {url}"))?;
        if !response.status().is_success() {
            bail!("téléchargement de {url} refusé\u{a0}: {}", response.status());
        }
        let mut hasher = Sha384::new();
        let mut received = 0u64;
        loop {
            let chunk = patient(source, response.chunk()).await?.context("lecture du téléchargement d'iterion")?;
            let Some(chunk) = chunk else { break };
            received += chunk.len() as u64;
            // Un flux sans fin ne remplit pas le disque.
            if received > asset.size {
                bail!("iterion refusé\u{a0}: fichier plus long que prévu");
            }
            hasher.update(&chunk);
            file.write_all(&chunk).context("écriture d'iterion")?;
            progress(received, asset.size);
        }
        file.sync_all().context("écriture d'iterion")?;
        check(asset, received, &hex(&hasher.finalize()))
    }

    /// Attend une étape du téléchargement, la patience de la source au plus : un
    /// serveur qui se tait ne le fait pas durer.
    async fn patient<T>(source: &Source, step: impl Future<Output = T>) -> Result<T> {
        tokio::time::timeout(source.patience, step)
            .await
            .map_err(|_| anyhow!("téléchargement d'iterion interrompu\u{a0}: plus rien reçu"))
    }

    /// Le seul juge de ce qui est gardé et lancé : la taille et l'empreinte épinglées.
    fn check(asset: &Asset, size: u64, sha384: &str) -> Result<()> {
        if size != asset.size {
            bail!("iterion refusé\u{a0}: {size} octets au lieu de {}", asset.size);
        }
        if sha384 != asset.sha384 {
            bail!("iterion refusé\u{a0}: son empreinte n'est pas celle de la version {VERSION}");
        }
        Ok(())
    }

    /// Relit un binaire déjà sur le disque : il est encore tel qu'épinglé.
    async fn verified(path: &Path, asset: &Asset) -> Result<()> {
        let file = path.to_owned();
        let (size, sha384) =
            tauri::async_runtime::spawn_blocking(move || measure(&file)).await.context("lecture d'iterion")??;
        check(asset, size, &sha384)
    }

    /// Taille et empreinte SHA-384 d'un fichier. Bloquant : il est lu en entier.
    fn measure(path: &Path) -> Result<(u64, String)> {
        let mut file = fs::File::open(path).context("ouverture d'iterion")?;
        let mut hasher = Sha384::new();
        let mut buffer = vec![0u8; 1 << 16];
        let mut size = 0u64;
        loop {
            let read = file.read(&mut buffer).context("lecture d'iterion")?;
            if read == 0 {
                break;
            }
            size += read as u64;
            hasher.update(&buffer[..read]);
        }
        Ok((size, hex(&hasher.finalize())))
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// De quoi ouvrir en écriture un fichier réservé à la session de l'agent
    /// sur Mac et Linux.
    fn private_file() -> fs::OpenOptions {
        let mut options = fs::OpenOptions::new();
        options.write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
    }

    /// Mac et Linux : le droit de lancer le fichier, pour l'agent seul.
    fn make_executable(path: &Path) -> Result<()> {
        #[cfg(unix)]
        fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .context("droit de lancer iterion")?;
        #[cfg(not(unix))]
        let _ = path;
        Ok(())
    }

    /// Les dossiers `iterion-…` de `engines` autres que `keep` : rend le nombre supprimé.
    fn remove_other_versions(engines: &Path, keep: &str) -> usize {
        let Ok(entries) = fs::read_dir(engines) else { return 0 };
        entries
            .flatten()
            .filter(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                // `file_type` ne suit pas un lien : seul un vrai dossier part.
                name.starts_with("iterion-") && name != keep && entry.file_type().is_ok_and(|kind| kind.is_dir())
            })
            // Le téléchargement en cours d'un Alpaga d'une autre version y reste, avec son dossier.
            .filter(|entry| {
                !fs::read_dir(entry.path()).is_ok_and(|inner| {
                    inner.flatten().any(|file| file.file_name().to_string_lossy().contains(".partiel-") && held(&file))
                })
            })
            .filter(|entry| fs::remove_dir_all(entry.path()).is_ok())
            .count()
    }

    /// Le binaire se lance sur ce poste et annonce la version épinglée.
    async fn answers(binary: &Path) -> Result<()> {
        confirms(&version(binary).await?)
    }

    /// Ce qu'iterion répond à `--version`, lancé dans son dossier.
    async fn version(binary: &Path) -> Result<Output> {
        let dir = binary.parent().context("dossier d'iterion")?;
        let bounds = confine::Bounds::version(binary);
        let mut command = command(bounds.program(), dir)?;
        command.arg("--version");
        tauri::async_runtime::spawn_blocking(move || run(command, &bounds, CHECK_TIMEOUT))
            .await
            .context("lancement d'iterion")?
    }

    /// Ce qu'iterion a répondu à `--version` : il a fini sans erreur, et c'est
    /// la version épinglée.
    fn confirms(output: &Output) -> Result<()> {
        let said = String::from_utf8_lossy(&output.stdout);
        if !output.status.success() || !announces(&said, VERSION) {
            let errors = String::from_utf8_lossy(&output.stderr);
            bail!(
                "iterion ne répond pas comme la version {VERSION} ({})\u{a0}: «\u{a0}{}\u{a0}»",
                output.status,
                format!("{said} {errors}").trim()
            );
        }
        Ok(())
    }

    /// `said` est la version `version`, suivie ou non de son commit (`v1.2.3+abc`).
    fn announces(said: &str, version: &str) -> bool {
        said.trim().strip_prefix(version).is_some_and(|rest| rest.is_empty() || rest.starts_with('+'))
    }

    /// Prépare `command`, qui lance iterion : dans `dir`, sans entrée, sans
    /// fenêtre, avec le seul environnement qui passe, et sans `.env` du poste.
    fn command(mut command: Command, dir: &Path) -> Result<Command> {
        fence(dir)?;
        command.current_dir(dir).env_clear().envs(passed(std::env::vars_os())).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW : pas de console qui clignote.
            command.creation_flags(0x0800_0000);
        }
        Ok(command)
    }

    /// Pose dans `dir` un `.env` vide. iterion charge le `.env` le plus proche
    /// en remontant depuis son dossier, jusqu'à celui du dossier personnel, et
    /// y prend des variables que son environnement ne pose pas ; un fichier
    /// vide dans son dossier arrête la remontée. Un dossier à ce nom ne
    /// l'arrêterait pas, et écrire à travers un lien viderait un autre
    /// fichier : dans les deux cas, iterion n'est pas lancé.
    fn fence(dir: &Path) -> Result<()> {
        let path = dir.join(".env");
        match fs::symlink_metadata(&path) {
            Ok(found) if !found.is_file() => {
                bail!("le «\u{a0}.env\u{a0}» du dossier d'iterion n'est pas un fichier\u{a0}: iterion n'est pas lancé")
            }
            Ok(found) if found.len() == 0 => Ok(()),
            _ => private_file()
                .create(true)
                .truncate(true)
                .open(&path)
                .map(drop)
                .context("création du .env vide du dossier d'iterion"),
        }
    }

    /// Les variables de `vars` qu'iterion reçoit. Windows écrit leurs noms à
    /// sa façon (`Path`, `SystemRoot`) : la casse ne compte pas.
    fn passed(vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, OsString)> {
        vars.filter(|(name, _)| {
            name.to_str().is_some_and(|name| PASSED.iter().any(|passed| passed.eq_ignore_ascii_case(name)))
        })
        .collect()
    }

    /// Lance la commande dans les bornes `bounds` et attend sa fin
    /// ([`finish`]). Bloquant.
    fn run(mut command: Command, bounds: &confine::Bounds, limit: Duration) -> Result<Output> {
        watched(&mut command);
        finish(confine::spawn(command, bounds)?, limit)
    }

    /// De quoi suivre et arrêter ce que `command` lancera : ses sorties dans
    /// des tuyaux et, sur Mac et Linux, son propre groupe de processus, pour
    /// l'arrêter avec ses descendants.
    fn watched(command: &mut Command) {
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(command, 0);
    }

    /// Attend la fin de `child` ([`watched`]), `limit` au plus, puis la fermeture
    /// de ses sorties, `LINGER` au plus : au-delà, iterion est arrêté, avec
    /// ceux de ses descendants restés dans son groupe de processus (sous
    /// Windows, iterion seul). Bloquant.
    fn finish(mut child: std::process::Child, limit: Duration) -> Result<Output> {
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());
        let started = Instant::now();
        loop {
            if exited(&mut child).context("attente d'iterion")? {
                break;
            }
            if started.elapsed() >= limit {
                stop(&mut child);
                bail!("iterion n'a pas fini en {} s\u{a0}: arrêté", limit.as_secs());
            }
            std::thread::sleep(POLL);
        }
        // Un descendant qui garde une sortie ouverte ne fait pas attendre davantage.
        let ended = Instant::now();
        while !(stdout.is_finished() && stderr.is_finished()) {
            if ended.elapsed() >= LINGER {
                stop(&mut child);
                bail!("iterion a fini, mais un de ses descendants garde ses sorties ouvertes");
            }
            std::thread::sleep(POLL);
        }
        // Ce qu'il aurait laissé tourner s'arrête avec lui. Déjà fini, il garde son code.
        stop(&mut child);
        let status = child.wait().context("attente d'iterion")?;
        Ok(Output { status, stdout: stdout.join().unwrap_or_default(), stderr: stderr.join().unwrap_or_default() })
    }

    /// iterion a-t-il fini ? Sur Mac et Linux, il n'est pas relevé
    /// (`waitid` avec `WNOWAIT`) : son numéro reste pris jusqu'à `wait`, et
    /// avec lui celui de son groupe de processus, que [`stop`] peut donc
    /// arrêter sans toucher un autre groupe qui l'aurait repris. Sous Windows,
    /// il est relevé : il n'y a pas de groupe à arrêter.
    fn exited(child: &mut std::process::Child) -> std::io::Result<bool> {
        #[cfg(unix)]
        {
            ended_unreaped(child.id())
        }
        #[cfg(not(unix))]
        {
            child.try_wait().map(|status| status.is_some())
        }
    }

    /// `waitid(P_PID, pid, …, WEXITED | WNOHANG | WNOWAIT)`. Les valeurs et la
    /// place de `si_pid` dans `siginfo_t` sont celles de la crate libc 0.2.191
    /// (Linux 64 bits avec glibc, Mac).
    #[cfg(unix)]
    fn ended_unreaped(pid: u32) -> std::io::Result<bool> {
        const P_PID: u32 = 1;
        const WNOHANG: i32 = 0x1;
        const WEXITED: i32 = 0x4;
        #[cfg(target_os = "linux")]
        const WNOWAIT: i32 = 0x0100_0000;
        #[cfg(target_os = "macos")]
        const WNOWAIT: i32 = 0x20;
        // Après si_signo, si_errno et si_code, plus le remplissage du 64 bits sous Linux.
        #[cfg(target_os = "linux")]
        const SI_PID: usize = 16;
        #[cfg(target_os = "macos")]
        const SI_PID: usize = 12;
        /// `siginfo_t` : 128 octets sous Linux, 104 sous Mac, alignés sur 8.
        #[repr(C, align(8))]
        struct SigInfo([u8; 128]);
        unsafe extern "C" {
            fn waitid(idtype: u32, id: u32, infop: *mut SigInfo, options: i32) -> i32;
        }
        // si_pid reste à 0 si iterion n'a pas fini : la seule façon portable de le savoir.
        let mut info = SigInfo([0; 128]);
        // SAFETY : waitid(2) n'écrit que dans `info`, au plus sizeof(siginfo_t) octets, qui tiennent
        // dans ses 128 octets alignés sur 8 ; avec WNOWAIT, il ne relève pas le processus.
        if unsafe { waitid(P_PID, pid, &mut info, WEXITED | WNOHANG | WNOWAIT) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let si_pid = i32::from_ne_bytes(info.0[SI_PID..SI_PID + 4].try_into().expect("quatre octets"));
        Ok(si_pid != 0)
    }

    /// Arrête iterion et, sur Mac et Linux, le groupe de processus qu'il dirige,
    /// puis le relève.
    fn stop(child: &mut std::process::Child) {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn kill(pid: i32, signal: i32) -> i32;
            }
            if let Ok(group) = i32::try_from(child.id()) {
                // SAFETY : kill(2) n'a pas d'autre effet que d'envoyer SIGKILL (9) au
                // groupe `group`, celui qu'iterion dirige depuis `process_group(0)`.
                // iterion n'est relevé qu'ici ou par `wait`, après cet appel ([`exited`]
                // ne le relève pas) : le numéro du groupe n'a pas pu être repris. Limite :
                // un Alpaga lancé avec SIGCHLD ignoré laisse le système relever iterion
                // seul, et ce numéro peut alors avoir été repris.
                unsafe { kill(-group, 9) };
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }

    /// Lit une sortie jusqu'au bout, dans un fil à part : un tuyau plein
    /// bloquerait iterion, un tuyau fermé l'arrêterait. Garde `KEPT` octets au
    /// plus ; le reste est lu, puis oublié.
    fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            let Some(pipe) = pipe else { return kept };
            let mut head = pipe.take(KEPT as u64);
            let _ = head.read_to_end(&mut kept);
            let _ = std::io::copy(&mut head.into_inner(), &mut std::io::sink());
            kept
        })
    }

    #[cfg(test)]
    mod tests {
        use matrix_sdk::test_utils::wiremock::{
            Mock, MockServer, ResponseTemplate,
            matchers::{method, path},
        };

        use super::*;

        /// [`super::run`] hors du bac : ces essais portent sur l'attente et l'arrêt.
        fn run(mut command: Command, limit: Duration) -> Result<Output> {
            watched(&mut command);
            finish(command.spawn().context("lancement d'iterion")?, limit)
        }

        /// SHA-384 de « abc », le vecteur d'essai de FIPS 180.
        const ABC: &str =
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7";

        /// Un binaire d'essai de trois octets, « abc ».
        pub(super) const ESSAI: Asset =
            Asset { os: "essai", arch: "essai", name: "iterion-essai", size: 3, sha384: ABC };

        /// Un dossier de l'essai, supprimé à sa fin.
        struct Dir(PathBuf);

        impl Dir {
            fn new(name: &str) -> Self {
                let dir = std::env::temp_dir().join(format!("alpaga-essai-iterion-{}-{name}", std::process::id()));
                let _ = fs::remove_dir_all(&dir);
                fs::create_dir_all(&dir).unwrap();
                Self(dir)
            }
        }

        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        /// Un serveur qui rend `body` pour le binaire d'essai, `hits` fois attendues.
        async fn serving(body: &[u8], status: u16, hits: u64) -> (MockServer, Source) {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/v/iterion-essai"))
                .respond_with(ResponseTemplate::new(status).set_body_bytes(body))
                .expect(hits)
                .mount(&server)
                .await;
            let source = source(format!("{}/v", server.uri()));
            (server, source)
        }

        /// Attend un fait, dix secondes au plus.
        async fn until(what: &str, mut seen: impl FnMut() -> bool) {
            let started = Instant::now();
            while !seen() {
                assert!(started.elapsed() < Duration::from_secs(10), "jamais vu : {what}");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }

        /// Refait `step` jusqu'à ce qu'il réussisse, dix secondes au plus. Un
        /// verrou relâché par `drop` peut rester tenu un instant : un processus
        /// qu'un autre essai lance au même moment garde, entre son `fork` et son
        /// `exec`, une copie de chaque fichier ouvert, et le verrou suit la copie.
        fn once_released(what: &str, mut step: impl FnMut() -> bool) {
            let started = Instant::now();
            while !step() {
                assert!(started.elapsed() < Duration::from_secs(10), "toujours tenu : {what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        /// Le processus `pid` tourne encore (un processus fini mais pas encore relevé ne compte pas).
        #[cfg(unix)]
        fn running(pid: &str) -> bool {
            let seen = std::process::Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
            let state = String::from_utf8_lossy(&seen.stdout).trim().to_owned();
            !state.is_empty() && !state.starts_with('Z')
        }

        /// La source des essais : sans mandataire, et vite lasse d'un serveur qui se tait.
        fn source(base: String) -> Source {
            let client = reqwest::Client::builder().no_proxy().build().unwrap();
            Source { client, base, patience: Duration::from_millis(500) }
        }

        /// Un serveur qui annonce les trois octets du binaire d'essai, envoie
        /// `sent`, puis se tait sans fermer. Rend l'adresse à lui donner.
        fn stalling_after(sent: &'static [u8]) -> String {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}/v", listener.local_addr().unwrap());
            std::thread::spawn(move || {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\n");
                let _ = stream.write_all(sent);
                let _ = stream.flush();
                // Jusqu'à ce que le client renonce et ferme ; au pire, quinze secondes.
                let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
                let _ = stream.read(&mut request);
            });
            base
        }

        /// Les fichiers du dossier de la version, triés.
        fn files(root: &Path) -> Vec<String> {
            let Ok(entries) = fs::read_dir(root.join(ENGINES).join(version_dir())) else { return Vec::new() };
            let mut names: Vec<String> =
                entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        }

        #[test]
        fn chaque_cible_publiee_a_son_binaire_epingle() {
            for (os, arch) in [("linux", "x86_64"), ("macos", "aarch64"), ("macos", "x86_64"), ("windows", "x86_64")] {
                let asset = find(os, arch).unwrap_or_else(|| panic!("pas de binaire pour {os} {arch}"));
                assert!(asset.size > 100 << 20, "{} : taille {}", asset.name, asset.size);
                assert_eq!(asset.sha384.len(), 96, "{}", asset.name);
                assert!(asset.sha384.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{}", asset.name);
            }
            let mut names: Vec<&str> = ASSETS.iter().map(|asset| asset.name).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), ASSETS.len(), "un nom de fichier par cible");
            assert!(find("linux", "riscv64").is_none());
            assert!(VERSION.starts_with('v'));
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_telechargement_conforme_est_installe_et_ne_se_refait_pas() {
            let dir = Dir::new("conforme");
            // Une seule lecture attendue : le second appel trouve le moteur déjà là.
            let (_server, source) = serving(b"abc", 200, 1).await;
            let mut seen = Vec::new();
            let installed =
                install(&dir.0, &ESSAI, &source, |downloaded, total| seen.push((downloaded, total))).await.unwrap();
            assert_eq!(installed, binary(&dir.0, &ESSAI));
            assert_eq!(fs::read(&installed).unwrap(), b"abc");
            assert_eq!(files(&dir.0), ["iterion-essai"], "ni fichier partiel ni autre reste");
            assert_eq!(seen.last(), Some(&(3, 3)));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(fs::metadata(&installed).unwrap().permissions().mode() & 0o777, 0o700);
                let engine_dir = installed.parent().unwrap();
                assert_eq!(fs::metadata(engine_dir).unwrap().permissions().mode() & 0o777, 0o700);
            }
            assert!(state(&dir.0, Some(&ESSAI)).installed);
            assert_eq!(install(&dir.0, &ESSAI, &source, |_, _| {}).await.unwrap(), installed);
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn une_empreinte_fausse_est_refusee_et_rien_ne_reste() {
            let dir = Dir::new("empreinte");
            // La bonne taille, un octet changé.
            let (_server, source) = serving(b"abd", 200, 1).await;
            let refused = install(&dir.0, &ESSAI, &source, |_, _| {}).await.unwrap_err();
            assert!(format!("{refused:#}").contains("empreinte"), "{refused:#}");
            assert_eq!(files(&dir.0), Vec::<String>::new());
            assert!(!state(&dir.0, Some(&ESSAI)).installed);
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_fichier_trop_court_est_refuse() {
            let dir = Dir::new("court");
            let (_server, source) = serving(b"ab", 200, 1).await;
            let refused = install(&dir.0, &ESSAI, &source, |_, _| {}).await.unwrap_err();
            assert!(format!("{refused:#}").contains("2 octets au lieu de 3"), "{refused:#}");
            assert_eq!(files(&dir.0), Vec::<String>::new());
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_fichier_trop_long_est_refuse_avant_sa_fin() {
            let dir = Dir::new("long");
            let (_server, source) = serving(b"abcd", 200, 1).await;
            let refused = install(&dir.0, &ESSAI, &source, |_, _| {}).await.unwrap_err();
            assert!(format!("{refused:#}").contains("plus long que prévu"), "{refused:#}");
            assert_eq!(files(&dir.0), Vec::<String>::new());
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_refus_du_serveur_est_une_erreur_et_rien_ne_reste() {
            let dir = Dir::new("refus");
            // Le bon contenu, mais avec un refus : il n'est pas lu.
            let (_server, source) = serving(b"abc", 404, 1).await;
            let refused = install(&dir.0, &ESSAI, &source, |_, _| {}).await.unwrap_err();
            assert!(format!("{refused:#}").contains("404"), "{refused:#}");
            assert_eq!(files(&dir.0), Vec::<String>::new());
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_serveur_qui_se_tait_avant_de_repondre_est_abandonne() {
            let dir = Dir::new("muet");
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/v/iterion-essai"))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(b"abc").set_delay(Duration::from_secs(20)))
                .mount(&server)
                .await;
            let started = Instant::now();
            let refused = install(&dir.0, &ESSAI, &source(format!("{}/v", server.uri())), |_, _| {}).await.unwrap_err();
            assert!(format!("{refused:#}").contains("plus rien reçu"), "{refused:#}");
            assert!(started.elapsed() < Duration::from_secs(10), "abandonné à la patience, pas à la réponse");
            assert_eq!(files(&dir.0), Vec::<String>::new());
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_serveur_qui_se_tait_en_cours_de_route_est_abandonne_et_rien_ne_reste() {
            let dir = Dir::new("interrompu");
            let mut seen = Vec::new();
            let started = Instant::now();
            let refused =
                install(&dir.0, &ESSAI, &source(stalling_after(b"ab")), |downloaded, _| seen.push(downloaded))
                    .await
                    .unwrap_err();
            assert!(format!("{refused:#}").contains("plus rien reçu"), "{refused:#}");
            assert!(started.elapsed() < Duration::from_secs(10), "abandonné à la patience");
            assert_eq!(seen, [2], "les deux premiers octets étaient arrivés");
            assert_eq!(files(&dir.0), Vec::<String>::new());
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_binaire_change_sur_le_disque_est_remplace() {
            let dir = Dir::new("change");
            let place = binary(&dir.0, &ESSAI);
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            // La bonne taille : l'état le dit installé, l'empreinte le refuse.
            fs::write(&place, b"abd").unwrap();
            assert!(state(&dir.0, Some(&ESSAI)).installed);
            let (_server, source) = serving(b"abc", 200, 1).await;
            install(&dir.0, &ESSAI, &source, |_, _| {}).await.unwrap();
            assert_eq!(fs::read(&place).unwrap(), b"abc");
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn les_versions_precedentes_sont_retirees() {
            let dir = Dir::new("precedentes");
            let engines = dir.0.join(ENGINES);
            fs::create_dir_all(engines.join("iterion-v0.0.1")).unwrap();
            fs::write(engines.join("iterion-v0.0.1").join("iterion-essai"), b"ancien").unwrap();
            // Ni un autre dossier, ni un fichier.
            fs::create_dir_all(engines.join("autre-moteur")).unwrap();
            fs::write(engines.join("iterion-fichier"), b"x").unwrap();
            let (_server, source) = serving(b"abc", 200, 1).await;
            install(&dir.0, &ESSAI, &source, |_, _| {}).await.unwrap();
            let mut left: Vec<String> = fs::read_dir(&engines)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            left.sort();
            assert_eq!(left, ["autre-moteur".to_owned(), "iterion-fichier".to_owned(), version_dir()]);
        }

        /// Un système qui ne sait pas confiner iterion : le moteur, même là, n'est
        /// pas proposé, la page reçoit la raison, et rien n'est demandé au réseau.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn sans_bac_possible_rien_n_est_telecharge_et_la_raison_est_dite() {
            let dir = Dir::new("sans-bac");
            let (_server, source) = serving(b"abc", 200, 0).await;
            let refused = ready(&dir.0, &ESSAI, &source, Some("pas de bac"), |_, _| {}).await.unwrap_err();
            assert_eq!(refused.to_string(), "pas de bac");
            assert_eq!(files(&dir.0), Vec::<String>::new());
            let place = binary(&dir.0, &ESSAI);
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            fs::write(&place, b"abc").unwrap();
            assert!(offered(&dir.0, Some(&ESSAI), None).installed);
            let refused = offered(&dir.0, Some(&ESSAI), Some("pas de bac"));
            assert_eq!(refused, Engine { refusal: Some("pas de bac"), ..Engine::unsupported() });
            // La page ne reçoit le champ qu'avec une raison.
            assert_eq!(serde_json::to_value(&refused).unwrap()["refusal"], "pas de bac");
            assert!(serde_json::to_value(Engine::unsupported()).unwrap().get("refusal").is_none());
        }

        #[test]
        fn l_etat_dit_installe_a_la_bonne_taille_seulement() {
            let dir = Dir::new("etat");
            assert_eq!(state(&dir.0, None), Engine::unsupported());
            let absent = Engine { supported: true, version: VERSION, size: 3, installed: false, refusal: None };
            assert_eq!(state(&dir.0, Some(&ESSAI)), absent);
            let place = binary(&dir.0, &ESSAI);
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            fs::write(&place, b"ab").unwrap();
            assert_eq!(state(&dir.0, Some(&ESSAI)), absent);
            fs::write(&place, b"abc").unwrap();
            assert_eq!(state(&dir.0, Some(&ESSAI)), Engine { installed: true, ..absent });
        }

        #[test]
        fn seul_github_en_https_est_suivi() {
            let followed = |url: &str| from_github(&Url::parse(url).unwrap());
            assert!(followed("https://github.com/iterion-cloud/iterion/releases/download/v1.0.0/iterion-linux-amd64"));
            assert!(followed("https://release-assets.githubusercontent.com/github-production-release-asset/1?sig=x"));
            assert!(followed("https://objects.githubusercontent.com/x"));
            assert!(!followed("http://github.com/x"), "HTTPS seulement");
            assert!(!followed("https://exemple.fr/x"));
            assert!(!followed("https://githubusercontent.com.exemple.fr/x"), "le nom finit par celui de GitHub");
            assert!(!followed("https://fauxgithubusercontent.com/x"), "un sous-domaine, pas un nom qui lui ressemble");
            assert!(!followed("https://github.com.exemple.fr/x"));
            assert!(!followed("https://github.com@exemple.fr/x"), "le nom est celui d'après l'arobase");
            assert!(!followed("https://quelquun@github.com/x"), "pas d'identifiant devant le nom");
            assert!(!followed("https://:secret@github.com/x"), "ni de mot de passe");
            assert!(!followed("https://github.com:8443/x"), "pas d'autre port");
            assert!(!followed("https://127.0.0.1/x"));
        }

        #[test]
        fn seul_l_environnement_utile_passe() {
            let var = |name: &str| (OsString::from(name), OsString::from("valeur"));
            let given =
                ["PATH", "Path", "SystemRoot", "https_proxy", "SSL_CERT_FILE", "HOME", "OPENAI_API_KEY", "TEMPS"];
            let names: Vec<String> = passed(given.into_iter().map(var))
                .into_iter()
                .map(|(name, _)| name.to_string_lossy().into_owned())
                .collect();
            assert_eq!(names, ["SystemRoot", "SSL_CERT_FILE"]);
        }

        #[test]
        fn la_version_annoncee_est_celle_epinglee() {
            assert!(announces("v7.60.0+3a3d3b7dea48\n", "v7.60.0"));
            assert!(announces("v7.60.0", "v7.60.0"));
            assert!(!announces("v7.60.1+3a3d3b7dea48", "v7.60.0"));
            assert!(!announces("v7.60.01", "v7.60.0"), "pas un préfixe d'une autre version");
            assert!(!announces("iterion v7.60.0", "v7.60.0"));
            assert!(!announces("", "v7.60.0"));
        }

        #[cfg(unix)]
        #[test]
        fn une_sortie_plus_grosse_qu_un_tuyau_est_lue_jusqu_au_bout() {
            let dir = Dir::new("sortie");
            let mut command = command(Command::new("/bin/sh"), &dir.0).unwrap();
            command.args(["-c", "head -c 200000 /dev/zero; echo fin >&2"]);
            let output = run(command, Duration::from_secs(20)).unwrap();
            assert!(output.status.success());
            assert_eq!(output.stdout.len(), 200_000);
            assert_eq!(output.stderr, b"fin\n");
        }

        #[cfg(unix)]
        #[test]
        fn une_sortie_enorme_est_lue_jusqu_au_bout_et_gardee_jusqu_au_plafond() {
            let dir = Dir::new("plafond");
            let mut command = command(Command::new("/bin/sh"), &dir.0).unwrap();
            // Une écriture refusée (tuyau fermé avant la fin) se voit au code de sortie.
            command.args(["-c", "head -c 3000000 /dev/zero || exit 9; echo fin >&2"]);
            let output = run(command, Duration::from_secs(20)).unwrap();
            assert!(output.status.success(), "tout a pu être écrit : {}", output.status);
            assert_eq!(output.stdout.len(), KEPT);
            assert_eq!(output.stderr, b"fin\n");
        }

        #[cfg(unix)]
        #[test]
        fn la_reponse_d_iterion_doit_finir_sans_erreur_et_dire_la_version_epinglee() {
            use std::os::unix::process::ExitStatusExt;
            let answer = |code: i32, said: &str| Output {
                status: std::process::ExitStatus::from_raw(code << 8),
                stdout: said.as_bytes().to_vec(),
                stderr: Vec::new(),
            };
            let pinned = format!("{VERSION}+3a3d3b7dea48\n");
            confirms(&answer(0, &pinned)).unwrap();
            // La bonne version, mais une fin en erreur.
            let failed = confirms(&answer(3, &pinned)).unwrap_err();
            assert!(format!("{failed:#}").contains("ne répond pas"), "{failed:#}");
            // Une fin sans erreur, mais une autre version.
            let other = confirms(&answer(0, "v0.0.1+abc\n")).unwrap_err();
            assert!(format!("{other:#}").contains("ne répond pas"), "{other:#}");
        }

        #[cfg(unix)]
        #[test]
        fn un_iterion_qui_ne_finit_pas_est_arrete_au_delai() {
            let dir = Dir::new("delai");
            let mut command = command(Command::new("/bin/sh"), &dir.0).unwrap();
            command.args(["-c", "exec sleep 30"]);
            let started = Instant::now();
            let stopped = run(command, Duration::from_millis(200)).unwrap_err();
            assert!(format!("{stopped:#}").contains("arrêté"), "{stopped:#}");
            assert!(started.elapsed() < Duration::from_secs(10), "arrêté au délai, pas à la fin du sommeil");
        }

        #[cfg(unix)]
        #[test]
        fn iterion_ne_voit_que_l_environnement_qui_passe() {
            let dir = Dir::new("environnement");
            // CARGO_MANIFEST_DIR est posé par cargo pour les essais, et ne passe pas.
            assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
            let mut command = command(Command::new("/bin/sh"), &dir.0).unwrap();
            command.args(["-c", "echo \"manifeste=${CARGO_MANIFEST_DIR:-absent}\"; pwd"]);
            let output = run(command, Duration::from_secs(20)).unwrap();
            let said = String::from_utf8_lossy(&output.stdout);
            let mut lines = said.lines();
            assert_eq!(lines.next(), Some("manifeste=absent"));
            let cwd = fs::canonicalize(lines.next().unwrap()).unwrap();
            assert_eq!(cwd, fs::canonicalize(&dir.0).unwrap(), "iterion tourne dans son dossier");
        }

        #[test]
        fn le_dossier_de_lancement_recoit_un_env_vide() {
            let dir = Dir::new("env-vide");
            command(Command::new("/bin/sh"), &dir.0).unwrap();
            let fence = dir.0.join(".env");
            assert_eq!(fs::read(&fence).unwrap(), b"");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(fs::metadata(&fence).unwrap().permissions().mode() & 0o777, 0o600);
            }
            // Rempli entre-temps, il est vidé au lancement suivant.
            fs::write(&fence, "OPENAI_API_KEY=sk-essai\n").unwrap();
            command(Command::new("/bin/sh"), &dir.0).unwrap();
            assert_eq!(fs::read(&fence).unwrap(), b"");
        }

        #[test]
        fn un_env_qui_est_un_dossier_empeche_le_lancement() {
            let dir = Dir::new("env-dossier");
            fs::create_dir(dir.0.join(".env")).unwrap();
            let refused = command(Command::new("/bin/sh"), &dir.0).unwrap_err();
            assert!(format!("{refused:#}").contains("n'est pas un fichier"), "{refused:#}");
        }

        #[cfg(unix)]
        #[test]
        fn un_env_qui_est_un_lien_empeche_le_lancement_et_sa_cible_reste_intacte() {
            let dir = Dir::new("env-lien");
            let target = dir.0.join("ailleurs");
            fs::write(&target, "contenu d'un autre fichier").unwrap();
            std::os::unix::fs::symlink(&target, dir.0.join(".env")).unwrap();
            let refused = command(Command::new("/bin/sh"), &dir.0).unwrap_err();
            assert!(format!("{refused:#}").contains("n'est pas un fichier"), "{refused:#}");
            assert_eq!(fs::read_to_string(&target).unwrap(), "contenu d'un autre fichier");
        }

        #[cfg(unix)]
        #[test]
        fn au_delai_les_descendants_d_iterion_sont_arretes_aussi() {
            let dir = Dir::new("descendants");
            let mut command = command(Command::new("/bin/sh"), &dir.0).unwrap();
            // Un descendant qui survivrait trente secondes à l'arrêt de son parent.
            command.args(["-c", "sleep 30 & echo $! > descendant; wait"]);
            let stopped = run(command, Duration::from_secs(2)).unwrap_err();
            assert!(format!("{stopped:#}").contains("arrêté"), "{stopped:#}");
            let pid = fs::read_to_string(dir.0.join("descendant")).unwrap().trim().to_owned();
            let started = Instant::now();
            while running(&pid) {
                assert!(started.elapsed() < Duration::from_secs(10), "le descendant {pid} tourne encore");
                std::thread::sleep(POLL);
            }
        }

        #[cfg(unix)]
        #[test]
        fn iterion_fini_garde_son_numero_jusqu_a_ce_qu_il_soit_releve() {
            let mut child = std::process::Command::new("/bin/sh").args(["-c", "exit 3"]).spawn().unwrap();
            let pid = child.id().to_string();
            let started = Instant::now();
            while !exited(&mut child).unwrap() {
                assert!(started.elapsed() < Duration::from_secs(10), "jamais vu fini");
                std::thread::sleep(POLL);
            }
            // Fini mais pas relevé : son numéro reste pris, et celui de son groupe avec lui.
            let seen = std::process::Command::new("ps").args(["-o", "stat=", "-p", &pid]).output().unwrap();
            let state = String::from_utf8_lossy(&seen.stdout).trim().to_owned();
            assert!(state.starts_with('Z'), "le processus {pid} n'est plus là : relevé trop tôt ({state:?})");
            // Redemandé, il est toujours fini ; `wait` le relève alors, avec son code.
            assert!(exited(&mut child).unwrap());
            assert_eq!(child.wait().unwrap().code(), Some(3));
        }

        #[cfg(unix)]
        #[test]
        fn un_descendant_qui_garde_la_sortie_ne_fait_pas_attendre() {
            let dir = Dir::new("sortie-gardee");
            let mut command = command(Command::new("/bin/sh"), &dir.0).unwrap();
            // Le processus lancé finit aussitôt ; son descendant garde la sortie trente secondes.
            command.args(["-c", "sleep 30 & echo $! > descendant; echo fini"]);
            let started = Instant::now();
            let stopped = run(command, Duration::from_secs(60)).unwrap_err();
            assert!(format!("{stopped:#}").contains("garde ses sorties ouvertes"), "{stopped:#}");
            assert!(started.elapsed() < Duration::from_secs(20), "rendu sans attendre la fin du descendant");
            // Lui aussi est arrêté.
            let pid = fs::read_to_string(dir.0.join("descendant")).unwrap().trim().to_owned();
            let stopping = Instant::now();
            while running(&pid) {
                assert!(stopping.elapsed() < Duration::from_secs(10), "le descendant {pid} tourne encore");
                std::thread::sleep(POLL);
            }
        }

        #[cfg(unix)]
        #[test]
        fn a_la_fin_les_descendants_d_iterion_sont_arretes_aussi() {
            let dir = Dir::new("descendants-a-la-fin");
            let mut command = command(Command::new("/bin/sh"), &dir.0).unwrap();
            // Ses sorties fermées, rien ne dit que le descendant tourne encore.
            command.args(["-c", "sleep 30 > /dev/null 2>&1 & echo $! > descendant; exit 3"]);
            let done = run(command, Duration::from_secs(60)).unwrap();
            assert_eq!(done.status.code(), Some(3), "le code d'iterion, pas celui d'un arrêt");
            let pid = fs::read_to_string(dir.0.join("descendant")).unwrap().trim().to_owned();
            let started = Instant::now();
            while running(&pid) {
                assert!(started.elapsed() < Duration::from_secs(10), "le descendant {pid} tourne encore");
                std::thread::sleep(POLL);
            }
        }

        #[test]
        fn une_redirection_de_trop_ou_hors_de_github_n_est_pas_suivie() {
            let github = Url::parse("https://release-assets.githubusercontent.com/x").unwrap();
            let elsewhere = Url::parse("https://exemple.fr/x").unwrap();
            assert_eq!(refusal(0, &github), None);
            assert_eq!(refusal(MAX_REDIRECTS - 1, &github), None);
            assert_eq!(refusal(MAX_REDIRECTS, &github), Some("trop de redirections"));
            assert_eq!(refusal(0, &elsewhere), Some("redirection hors de GitHub"));
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn le_client_de_github_refuse_une_redirection_hors_de_github() {
            let dir = Dir::new("redirection");
            let server = MockServer::start().await;
            let elsewhere = format!("{}/ailleurs/iterion-essai", server.uri());
            Mock::given(method("GET"))
                .and(path("/v/iterion-essai"))
                .respond_with(ResponseTemplate::new(302).insert_header("Location", elsewhere.as_str()))
                .mount(&server)
                .await;
            // Le bon contenu attend là où la redirection mène : il n'est jamais demandé.
            Mock::given(method("GET"))
                .and(path("/ailleurs/iterion-essai"))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(b"abc"))
                .expect(0)
                .mount(&server)
                .await;
            // Le vrai client, celui de `github()`, sans le mandataire du poste qui mènerait ailleurs
            // que vers le serveur de l'essai ; seule l'adresse de départ est celle de l'essai.
            let source = Source {
                base: format!("{}/v", server.uri()),
                patience: Duration::from_secs(5),
                ..github_from(reqwest::Client::builder().no_proxy()).unwrap()
            };
            let refused = install(&dir.0, &ESSAI, &source, |_, _| {}).await.unwrap_err();
            assert!(format!("{refused:#}").contains("redirection hors de GitHub"), "{refused:#}");
            assert_eq!(files(&dir.0), Vec::<String>::new());
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn deux_alpaga_qui_installent_ensemble_n_ecrivent_pas_dans_le_meme_fichier() {
            let dir = Dir::new("ensemble");
            let size: usize = 64 * 1024;
            let good: Vec<u8> = (0..size).map(|i| ((i as u32).wrapping_mul(2_654_435_761) >> 13) as u8).collect();
            let sha384 = hex(&Sha384::digest(&good));
            let asset = Asset {
                os: "essai",
                arch: "essai",
                name: "iterion-ensemble",
                size: size as u64,
                sha384: Box::leak(sha384.into_boxed_str()),
            };
            let half = size / 2;

            // Le serveur du premier : la première moitié, puis la seconde sur signal.
            let (go, wait) = std::sync::mpsc::channel::<()>();
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            // Le premier attend sa seconde moitié le temps que le second soit refusé.
            let first_source = Source {
                patience: Duration::from_secs(10),
                ..source(format!("http://{}/v", listener.local_addr().unwrap()))
            };
            let body = good.clone();
            std::thread::spawn(move || {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n").as_bytes());
                let _ = stream.write_all(&body[..half]);
                let _ = stream.flush();
                let _ = wait.recv();
                let _ = stream.write_all(&body[half..]);
                let _ = stream.flush();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
                let _ = stream.read(&mut request);
            });

            // Le serveur du second : quatre kibioctets d'autre chose, puis plus rien.
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let second_source = source(format!("http://{}/v", listener.local_addr().unwrap()));
            std::thread::spawn(move || {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n").as_bytes());
                let _ = stream.write_all(&b"PIEGE-".repeat(683));
                let _ = stream.flush();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
                let _ = stream.read(&mut request);
            });

            let engine = binary(&dir.0, &asset).parent().unwrap().to_owned();
            let mine = partial(&engine, &asset, std::process::id());
            // Un autre Alpaga : un autre numéro de processus.
            let theirs = partial(&engine, &asset, std::process::id().wrapping_add(1));
            let first = install(&dir.0, &asset, &first_source, |_, _| {});
            let second = async {
                until("la première moitié écrite par le premier", || {
                    fs::metadata(&mine).is_ok_and(|file| file.len() >= half as u64)
                })
                .await;
                // Ce que ferait son `install` : télécharger, et ne rien garder d'un refus.
                let refused = download(&second_source, &asset, &theirs, &binary(&dir.0, &asset), &mut |_, _| {}).await;
                go.send(()).unwrap();
                refused
            };
            let (installed, refused) = tokio::join!(first, second);
            assert!(refused.is_err(), "le second téléchargement, incomplet, est refusé");
            let installed = installed.unwrap();
            assert_eq!(fs::read(&installed).unwrap(), good, "le fichier installé est celui qui a été vérifié");
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_telechargement_ne_s_ecrit_que_dans_un_fichier_neuf() {
            let dir = Dir::new("neuf");
            let taken = dir.0.join("deja-la");
            fs::write(&taken, "le fichier de quelqu'un d'autre").unwrap();
            // Le fichier se crée avant toute demande : refusé, rien n'est demandé au serveur.
            let (_server, source) = serving(b"abc", 200, 0).await;
            let refused = download(&source, &ESSAI, &taken, &dir.0.join("binaire"), &mut |_, _| {}).await.unwrap_err();
            assert!(format!("{refused:#}").contains("création du fichier d'iterion"), "{refused:#}");
            assert_eq!(fs::read_to_string(&taken).unwrap(), "le fichier de quelqu'un d'autre");
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn les_restes_de_telechargements_sont_retires() {
            let dir = Dir::new("restes");
            let engine = binary(&dir.0, &ESSAI).parent().unwrap().to_owned();
            fs::create_dir_all(&engine).unwrap();
            // Le reste d'un processus disparu qui portait ce numéro, et celui d'un autre.
            fs::write(partial(&engine, &ESSAI, std::process::id()), b"reste").unwrap();
            fs::write(partial(&engine, &ESSAI, std::process::id().wrapping_add(1)), b"reste").unwrap();
            // Ni un autre fichier, ni un dossier à ce nom.
            fs::write(engine.join("autre.partiel-1"), b"x").unwrap();
            fs::create_dir(engine.join("iterion-essai.partiel-dossier")).unwrap();
            let (_server, source) = serving(b"abc", 200, 1).await;
            install(&dir.0, &ESSAI, &source, |_, _| {}).await.unwrap();
            assert_eq!(files(&dir.0), ["autre.partiel-1", "iterion-essai", "iterion-essai.partiel-dossier"]);
        }

        #[test]
        fn un_telechargement_verrouille_n_est_pas_retire() {
            let dir = Dir::new("verrouille");
            let theirs = partial(&dir.0, &ESSAI, std::process::id().wrapping_add(1));
            fs::write(&theirs, b"en cours").unwrap();
            // Un autre Alpaga l'écrit encore : il tient son verrou.
            let held = fs::File::open(&theirs).unwrap();
            held.lock().unwrap();
            remove_partials(&dir.0, &ESSAI);
            assert_eq!(fs::read(&theirs).unwrap(), b"en cours");
            // Abandonné : plus de verrou, il est retiré.
            drop(held);
            once_released("le téléchargement abandonné", || {
                remove_partials(&dir.0, &ESSAI);
                !theirs.exists()
            });
        }

        #[cfg(unix)]
        #[test]
        fn un_tube_au_nom_d_un_telechargement_ne_bloque_pas_le_menage() {
            let dir = Dir::new("tube");
            let tube = partial(&dir.0, &ESSAI, std::process::id().wrapping_add(1));
            assert!(std::process::Command::new("mkfifo").arg(&tube).status().unwrap().success());
            let (done, finished) = std::sync::mpsc::channel();
            let path = dir.0.clone();
            std::thread::spawn(move || {
                remove_partials(&path, &ESSAI);
                let _ = done.send(());
            });
            // Ouvrir un tube sans lecteur bloquerait : il n'est pas ouvert, seulement retiré.
            assert!(finished.recv_timeout(Duration::from_secs(5)).is_ok(), "le ménage reste bloqué sur un tube");
            assert!(fs::symlink_metadata(&tube).is_err());
        }

        #[cfg(unix)]
        #[test]
        fn un_telechargement_qu_on_ne_peut_pas_ouvrir_n_est_tenu_par_personne() {
            use std::os::unix::fs::PermissionsExt;
            let dir = Dir::new("sans-droit");
            let left = partial(&dir.0, &ESSAI, std::process::id().wrapping_add(1));
            fs::write(&left, b"reste").unwrap();
            // Ni lisible ni modifiable : il ne s'ouvre pas, donc personne n'en tient le verrou.
            fs::set_permissions(&left, fs::Permissions::from_mode(0o000)).unwrap();
            remove_partials(&dir.0, &ESSAI);
            assert!(!left.exists());
        }

        #[cfg(unix)]
        #[test]
        fn un_telechargement_tenu_en_lecture_seule_reste() {
            use std::os::unix::fs::PermissionsExt;
            let dir = Dir::new("lecture-seule");
            let theirs = partial(&dir.0, &ESSAI, std::process::id().wrapping_add(1));
            fs::write(&theirs, b"en cours").unwrap();
            let held = fs::File::open(&theirs).unwrap();
            held.lock().unwrap();
            // Le ménage l'ouvre en lecture : un fichier qu'il ne pourrait pas ouvrir en écriture se juge quand même.
            fs::set_permissions(&theirs, fs::Permissions::from_mode(0o400)).unwrap();
            remove_partials(&dir.0, &ESSAI);
            assert!(theirs.exists(), "un téléchargement tenu reste, même en lecture seule");
        }

        #[test]
        fn le_dossier_d_une_autre_version_qui_telecharge_encore_reste() {
            let dir = Dir::new("autre-version");
            let engines = dir.0.join("moteurs");
            let other = engines.join("iterion-v0.0.0-autre");
            fs::create_dir_all(&other).unwrap();
            let theirs = partial(&other, &ESSAI, std::process::id().wrapping_add(1));
            fs::write(&theirs, b"en cours").unwrap();
            let held = fs::File::open(&theirs).unwrap();
            held.lock().unwrap();
            assert_eq!(remove_other_versions(&engines, "iterion-v9.9.9"), 0);
            assert!(theirs.exists(), "le téléchargement en cours d'une autre version reste");
            // Abandonné : le dossier part.
            drop(held);
            let mut removed = 0;
            once_released("le dossier d'une autre version abandonné", || {
                removed += remove_other_versions(&engines, "iterion-v9.9.9");
                !other.exists()
            });
            assert_eq!(removed, 1);
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_alpaga_qui_finit_ne_retire_pas_le_telechargement_d_un_autre() {
            let dir = Dir::new("vivant");
            let size: usize = 64 * 1024;
            let good: Vec<u8> = (0..size).map(|i| ((i as u32).wrapping_mul(2_654_435_761) >> 13) as u8).collect();
            let sha384 = hex(&Sha384::digest(&good));
            let asset = Asset {
                os: "essai",
                arch: "essai",
                name: "iterion-vivant",
                size: size as u64,
                sha384: Box::leak(sha384.into_boxed_str()),
            };
            let half = size / 2;
            // Le serveur du second : la première moitié, puis la seconde sur signal.
            let (go, wait) = std::sync::mpsc::channel::<()>();
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let second_source = Source {
                patience: Duration::from_secs(10),
                ..source(format!("http://{}/v", listener.local_addr().unwrap()))
            };
            let body = good.clone();
            std::thread::spawn(move || {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n").as_bytes());
                let _ = stream.write_all(&body[..half]);
                let _ = stream.flush();
                let _ = wait.recv();
                let _ = stream.write_all(&body[half..]);
                let _ = stream.flush();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
                let _ = stream.read(&mut request);
            });
            // Le serveur du premier : tout, d'un coup.
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/v/iterion-vivant"))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(good.clone()))
                .mount(&server)
                .await;
            let first_source = source(format!("{}/v", server.uri()));

            let engine = binary(&dir.0, &asset).parent().unwrap().to_owned();
            crate::logs::create_private_dir(&engine).unwrap();
            // Un autre Alpaga : un autre numéro de processus, qui télécharge en même temps.
            let theirs = partial(&engine, &asset, std::process::id().wrapping_add(1));
            let installed = binary(&dir.0, &asset);
            let mut quiet = |_, _| {};
            let second = download(&second_source, &asset, &theirs, &installed, &mut quiet);
            let first = async {
                until("la première moitié écrite par le second", || {
                    fs::metadata(&theirs).is_ok_and(|file| file.len() >= half as u64)
                })
                .await;
                // Le premier finit, et retire les téléchargements abandonnés : pas celui du second.
                let installed = install(&dir.0, &asset, &first_source, |_, _| {}).await;
                assert!(theirs.exists(), "le téléchargement en cours du second est encore là");
                go.send(()).unwrap();
                installed
            };
            let (second, first) = tokio::join!(second, first);
            first.unwrap();
            second.unwrap();
            assert_eq!(fs::read(binary(&dir.0, &asset)).unwrap(), good);
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn un_binaire_installe_qui_ne_se_lance_pas_est_une_erreur() {
            let dir = Dir::new("ne-se-lance-pas");
            // Trois octets conformes à l'épinglage de l'essai, mais qui ne sont pas un programme.
            let (_server, source) = serving(b"abc", 200, 1).await;
            let refused = ready(&dir.0, &ESSAI, &source, None, |_, _| {}).await.unwrap_err();
            // Linux et Windows refusent de lancer un fichier qui n'est pas un programme. Le Mac le
            // confie à /bin/sh, qui ne le comprend pas : c'est sa réponse qui est refusée.
            let expected =
                if cfg!(target_os = "macos") { "ne répond pas comme la version" } else { "lancement d'iterion" };
            assert!(format!("{refused:#}").contains(expected), "{refused:#}");
            assert_eq!(files(&dir.0), [".env", "iterion-essai"]);
        }

        /// `--version` se demande aussi dans le bac : un faux iterion répond, sans
        /// pouvoir écrire hors de son dossier.
        #[cfg(unix)]
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn la_version_se_demande_dans_le_bac() {
            let (inside, outside) = (Dir::new("bac-dedans"), Dir::new("bac-dehors"));
            let trace = outside.0.join("trace");
            let script = format!("echo x > '{}'\necho répond\n", trace.display());
            let engine = workflow::tests::fake_engine(&inside.0, &script);
            assert!(Command::new(&engine).output().unwrap().status.success());
            fs::remove_file(&trace).expect("témoin : hors du bac, la trace s'écrit");

            let output = version(&engine).await.unwrap();
            assert_eq!(String::from_utf8_lossy(&output.stdout), "répond\n");
            assert!(!trace.exists(), "iterion a écrit hors de son dossier");
        }

        /// Le vrai chemin : GitHub, le binaire épinglé de ce poste, puis son
        /// lancement. Un `.env` posé plus haut dans l'arborescence, comme celui
        /// d'un dossier personnel, n'est pas lu. À lancer à la main : son nom
        /// reste hors du filtre que la CI applique aux essais contre Synapse.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        #[ignore = "télécharge iterion depuis GitHub, environ 160 Mo"]
        async fn vrai_iterion_telecharge_verifie_et_repond_sans_lire_de_env() {
            let dir = Dir::new("vrai");
            // iterion dit sur sa sortie d'erreur chaque adresse de mandataire qu'il trouve dans un `.env`.
            fs::write(dir.0.join(".env"), "HTTPS_PROXY=http://mandataire.invalid:1\n").unwrap();
            let asset = current().expect("un binaire épinglé pour ce poste");
            let installed = ready(&dir.0, asset, &github().unwrap(), None, |_, _| {}).await.unwrap();
            assert!(state(&dir.0, Some(asset)).installed);
            // Le témoin : lancée sans la barrière, à la même profondeur, cette version
            // d'iterion lit bien ce `.env` et le dit. Sans lui, l'essai ne prouverait rien.
            let bare = dir.0.join("temoin").join("sans-barriere");
            fs::create_dir_all(&bare).unwrap();
            let mut witness = Command::new(&installed);
            witness.current_dir(&bare).env_clear().stdin(Stdio::null()).arg("--version");
            let told = run(witness, CHECK_TIMEOUT).unwrap();
            assert!(
                String::from_utf8_lossy(&told.stderr).contains(".env"),
                "sans la barrière, iterion ne dit plus qu'il lit un `.env` : cet essai ne prouve plus rien"
            );
            let output = version(&installed).await.unwrap();
            confirms(&output).unwrap();
            assert_eq!(String::from_utf8_lossy(&output.stderr), "", "iterion n'a lu aucun `.env` du poste");
        }
    }
}
