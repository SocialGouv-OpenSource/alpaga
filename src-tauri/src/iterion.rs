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
//! iterion ne reçoit d'Alpaga qu'un environnement réduit à quelques variables
//! du système (`PASSED`) : rien de la session, rien du poste.
//!
//! Bureau seulement : ni iOS ni Android ne lancent un second programme.

// Téléphone : seules les deux commandes servent, et répondent qu'il n'y a pas de moteur.
#![cfg_attr(mobile, allow(dead_code))]

mod pin;

use serde::Serialize;
use tauri::AppHandle;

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
}

impl Engine {
    fn unsupported() -> Self {
        Self { supported: false, version: pin::VERSION, size: 0, installed: false }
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
    let state = desktop::root(&app).map(|root| desktop::state(&root, desktop::current()));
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
    /// Octets gardés de chaque sortie d'iterion ; le reste est lu, puis oublié.
    const KEPT: usize = 1 << 20;
    /// Dossier des moteurs, dans les données locales de l'app.
    const ENGINES: &str = "moteurs";
    /// Événement de l'interface : avancement du téléchargement.
    const PROGRESS: &str = "iterion-progress";
    /// Ce qu'iterion reçoit de l'environnement d'Alpaga : de quoi trouver le
    /// système, ses certificats et le mandataire du poste. Rien d'autre ne passe.
    const PASSED: &[&str] = &[
        "PATH",
        "SYSTEMROOT",
        "WINDIR",
        "TEMP",
        "TMP",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
        "ALL_PROXY",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
    ];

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

    /// Installé : un fichier de la bonne taille est là. Son empreinte est lue
    /// à l'installation, pas ici : la calculer prend une demi-seconde.
    pub fn state(root: &Path, asset: Option<&Asset>) -> Engine {
        let Some(asset) = asset else { return Engine::unsupported() };
        let installed = fs::metadata(binary(root, asset)).is_ok_and(|file| file.is_file() && file.len() == asset.size);
        Engine { supported: true, version: VERSION, size: asset.size, installed }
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
        let path = install(&root, asset, &source, progress).await?;
        answers(&path).await?;
        tracing::info!("iterion {VERSION} prêt");
        Ok(state(&root, Some(asset)))
    }

    /// Le client qui lit GitHub, et rien d'autre : chaque redirection est
    /// vérifiée. Le mandataire du poste est suivi, comme pour Tchap : c'est
    /// l'empreinte qui fait foi, pas le chemin.
    fn github() -> Result<Source> {
        let client = reqwest::Client::builder()
            .redirect(redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= MAX_REDIRECTS {
                    attempt.error("trop de redirections")
                } else if !from_github(attempt.url()) {
                    attempt.error("redirection hors de GitHub")
                } else {
                    attempt.follow()
                }
            }))
            .referer(false)
            .user_agent(USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .context("client HTTP du téléchargement d'iterion")?;
        Ok(Source { client, base: format!("{RELEASES}/{VERSION}"), patience: PATIENCE })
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
        let partial = dir.join(format!("{}.partiel", asset.name));
        if let Err(e) = fetch(source, asset, &partial, &mut progress).await {
            // Rien d'un téléchargement refusé ne reste sur le disque.
            let _ = fs::remove_file(&partial);
            return Err(e);
        }
        make_executable(&partial)?;
        fs::rename(&partial, &path).context("mise en place d'iterion")?;
        let removed = remove_other_versions(&root.join(ENGINES), &version_dir());
        if removed > 0 {
            tracing::info!("iterion : {removed} version(s) précédente(s) retirée(s)");
        }
        Ok(path)
    }

    /// Télécharge `asset` dans `dest`, et le refuse s'il n'est pas tel qu'épinglé.
    async fn fetch(source: &Source, asset: &Asset, dest: &Path, progress: &mut impl FnMut(u64, u64)) -> Result<()> {
        let url = format!("{}/{}", source.base, asset.name);
        let mut response = patient(source, source.client.get(&url).send())
            .await?
            .with_context(|| format!("téléchargement de {url}"))?;
        if !response.status().is_success() {
            bail!("téléchargement de {url} refusé\u{a0}: {}", response.status());
        }
        let mut file = create_private_file(dest).context("création du fichier d'iterion")?;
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

    /// Un fichier neuf, réservé à la session de l'agent sur Mac et Linux.
    fn create_private_file(path: &Path) -> std::io::Result<fs::File> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(path)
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
            .filter(|entry| fs::remove_dir_all(entry.path()).is_ok())
            .count()
    }

    /// Le binaire se lance sur ce poste et annonce la version épinglée.
    async fn answers(binary: &Path) -> Result<()> {
        let dir = binary.parent().context("dossier d'iterion")?;
        let mut command = command(binary, dir);
        command.arg("--version");
        let output = tauri::async_runtime::spawn_blocking(move || run(command, CHECK_TIMEOUT))
            .await
            .context("lancement d'iterion")??;
        confirms(&output)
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

    /// La commande qui lance iterion : dans `dir`, sans entrée, sans fenêtre,
    /// avec le seul environnement qui passe.
    fn command(binary: &Path, dir: &Path) -> Command {
        let mut command = Command::new(binary);
        command.current_dir(dir).env_clear().envs(passed(std::env::vars_os())).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW : pas de console qui clignote.
            command.creation_flags(0x0800_0000);
        }
        command
    }

    /// Les variables de `vars` qu'iterion reçoit. Windows écrit leurs noms à
    /// sa façon (`Path`, `SystemRoot`) : la casse ne compte pas.
    fn passed(vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, OsString)> {
        vars.filter(|(name, _)| {
            name.to_str().is_some_and(|name| PASSED.iter().any(|passed| passed.eq_ignore_ascii_case(name)))
        })
        .collect()
    }

    /// Lance la commande et attend sa fin, `limit` au plus : passé ce délai,
    /// le processus est arrêté. Bloquant.
    fn run(mut command: Command, limit: Duration) -> Result<Output> {
        let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("lancement d'iterion")?;
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().context("attente d'iterion")? {
                break status;
            }
            if started.elapsed() >= limit {
                let _ = child.kill();
                let _ = child.wait();
                bail!("iterion n'a pas fini en {} s\u{a0}: arrêté", limit.as_secs());
            }
            std::thread::sleep(POLL);
        };
        Ok(Output { status, stdout: stdout.join().unwrap_or_default(), stderr: stderr.join().unwrap_or_default() })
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

        /// SHA-384 de « abc », le vecteur d'essai de FIPS 180.
        const ABC: &str =
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7";

        /// Un binaire d'essai de trois octets, « abc ».
        const ESSAI: Asset = Asset { os: "essai", arch: "essai", name: "iterion-essai", size: 3, sha384: ABC };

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

        #[test]
        fn l_etat_dit_installe_a_la_bonne_taille_seulement() {
            let dir = Dir::new("etat");
            assert_eq!(state(&dir.0, None), Engine { supported: false, version: VERSION, size: 0, installed: false });
            let absent = Engine { supported: true, version: VERSION, size: 3, installed: false };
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
                ["PATH", "Path", "SystemRoot", "https_proxy", "SSL_CERT_FILE", "HOME", "OPENAI_API_KEY", "PATHS"];
            let names: Vec<String> = passed(given.into_iter().map(var))
                .into_iter()
                .map(|(name, _)| name.to_string_lossy().into_owned())
                .collect();
            assert_eq!(names, ["PATH", "Path", "SystemRoot", "https_proxy", "SSL_CERT_FILE"]);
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
            let mut command = command(Path::new("/bin/sh"), &dir.0);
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
            let mut command = command(Path::new("/bin/sh"), &dir.0);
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
            let mut command = command(Path::new("/bin/sh"), &dir.0);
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
            let mut command = command(Path::new("/bin/sh"), &dir.0);
            command.args(["-c", "echo \"manifeste=${CARGO_MANIFEST_DIR:-absent}\"; pwd"]);
            let output = run(command, Duration::from_secs(20)).unwrap();
            let said = String::from_utf8_lossy(&output.stdout);
            let mut lines = said.lines();
            assert_eq!(lines.next(), Some("manifeste=absent"));
            let cwd = fs::canonicalize(lines.next().unwrap()).unwrap();
            assert_eq!(cwd, fs::canonicalize(&dir.0).unwrap(), "iterion tourne dans son dossier");
        }

        /// Le vrai chemin : GitHub, le binaire épinglé de ce poste, puis son lancement.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        #[ignore = "télécharge iterion depuis GitHub, environ 160 Mo"]
        async fn reel_iterion_telecharge_verifie_et_repond() {
            let dir = Dir::new("reel");
            let asset = current().expect("un binaire épinglé pour ce poste");
            let installed = install(&dir.0, asset, &github().unwrap(), |_, _| {}).await.unwrap();
            assert!(state(&dir.0, Some(asset)).installed);
            answers(&installed).await.unwrap();
        }
    }
}
