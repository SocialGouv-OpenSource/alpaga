//! Lancer un workflow d'iterion (#1021), pour la synthèse des canaux (#1018).
//!
//! Chaque lancement a son dossier de travail, créé par le moteur puis effacé :
//! iterion y écrit en clair tout ce qu'il reçoit. L'adresse du service de
//! modèles et sa clé ne lui parviennent que par son environnement. Son issue
//! se lit dans le premier document JSON de sa sortie, jamais dans son code de
//! retour, et le moteur n'en garde que des mots (statut, code) : le texte
//! d'erreur d'iterion recopie celui du service, qui ne s'affiche ni ne se
//! journalise.
//!
//! Le service ([`Service`]) garde son adresse et sa clé pour ce fichier : la
//! clé ne part que vers cette adresse, dans l'environnement d'iterion
//! ([`launch`]) ou dans la demande de la liste des modèles ([`models`]).

use std::{
    ffi::OsString,
    fmt, fs,
    io::Write,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};
use matrix_sdk::reqwest::{self, redirect};
use serde::Deserialize;
use serde_json::Value;
use tauri::AppHandle;
use url::Url;

use super::{
    Asset,
    confine::{self, Bounds},
    leftovers,
};

/// Délai dur d'un lancement : au-delà, iterion est arrêté avec son groupe de
/// processus. Plus long que le délai qu'iterion se donne (`--timeout 150s`).
pub(crate) const HARD_LIMIT: Duration = Duration::from_secs(180);

/// Délai de la demande de la liste des modèles, connexion comprise.
pub(crate) const MODELS_LIMIT: Duration = Duration::from_secs(10);

/// Octets lus, au plus, de chaque réponse du service sur ses modèles : des
/// services publics rendent une liste de plus de 4 Mio.
const MODELS_BYTES: usize = 8 << 20;

/// Octets lus, au plus, de ce qu'iterion range d'un lancement (`run.json`) : un
/// lot au plafond en fait moins d'un Mio.
const RUN_BYTES: u64 = 2 << 20;

/// L'effort qui coupe le raisonnement du modèle (`--effort-for`).
const NO_REASONING: &str = "none";

/// Caractères d'une clé, au moins, pour qu'un texte qui la contient la porte
/// ([`Service::names_key`]).
const KEY_CHARS: usize = 16;

/// Ce qui remplace la clé du service dans ce qui part au modèle
/// ([`Service::redacted`]). Plus courte que toute clé qui compte : un texte
/// qui la reçoit ne s'allonge pas, et le lot reste dans ses plafonds.
pub(crate) const KEY_MARK: &str = "[clé retirée]";
const _: () = assert!(KEY_MARK.len() <= KEY_CHARS);

/// Le refus d'un nom de modèle qui porte la clé du service.
pub(crate) const MODEL_HOLDS_KEY: &str = "Modèle refusé\u{a0}: il contient la clé du service.";

/// Le service de modèles : son adresse et sa clé, ensemble. Ni l'une ni
/// l'autre ne se relit hors de ce fichier, et rien ne l'affiche : ni `Debug`,
/// ni journal.
#[derive(Clone)]
pub(crate) struct Service {
    base_url: String,
    key: String,
    /// Adresse locale permise : `http://` accepté, et
    /// `ITERION_LLM_ENDPOINT_ALLOW_PRIVATE=1` posée pour iterion.
    allow_local: bool,
}

impl Service {
    /// Le service saisi par l'agent : `https` exigé, adresse locale jamais
    /// permise. Hors essais, c'est le seul constructeur.
    pub(crate) fn new(base_url: String, key: String) -> Self {
        Self { base_url, key, allow_local: false }
    }

    /// Un faux service sur la boucle locale (`http://127.0.0.1:…`), pour les
    /// essais : adresse locale permise.
    #[cfg(test)]
    pub(crate) fn local(base_url: String, key: String) -> Self {
        Self { base_url, key, allow_local: true }
    }

    /// L'adresse à laquelle s'ajoutent les chemins des appels
    /// ([`api_root`]), si elle est permise : en `https`, ou celle d'un
    /// service local d'essai. Le seul passage vers l'adresse, pour iterion
    /// comme pour la liste des modèles : une adresse refusée ne reçoit rien.
    /// Le refus ne répète pas l'adresse.
    fn root(&self) -> Result<&str> {
        let https = Url::parse(&self.base_url).is_ok_and(|url| url.scheme() == "https");
        if !(https || self.allow_local) {
            bail!("Adresse du service refusée\u{a0}: elle doit commencer par https://.");
        }
        Ok(api_root(&self.base_url))
    }

    /// `text` porte la clé du service ([`Self::key_spans`]).
    pub(crate) fn names_key(&self, text: &str) -> bool {
        !self.key_spans(text).is_empty()
    }

    /// `text` où chaque passage qui porte la clé du service
    /// ([`Self::key_spans`]) est remplacé par [`KEY_MARK`] ; rien s'il ne la
    /// porte pas. Le reste du texte ne change pas, caractères invisibles
    /// compris.
    pub(crate) fn redacted(&self, text: &str) -> Option<String> {
        let spans = self.key_spans(text);
        if spans.is_empty() {
            return None;
        }
        let mut kept = String::with_capacity(text.len());
        let mut from = 0;
        for span in spans {
            kept.push_str(&text[from..span.start]);
            kept.push_str(KEY_MARK);
            from = span.end;
        }
        kept.push_str(&text[from..]);
        Some(kept)
    }

    /// Les passages de `text`, en octets, qui portent la clé du service : ses
    /// caractères dans l'ordre, séparés ou non par des caractères qui ne
    /// s'affichent pas, ou seulement comme un blanc ([`hides_key`]). Coupée
    /// par l'un d'eux, un modèle la lirait encore. La clé se compare sans ces
    /// caractères. Une clé de moins de `KEY_CHARS` caractères ne compte pas :
    /// c'est une valeur de remplissage (« x ») que bien des textes contiennent
    /// sans rien en dire.
    fn key_spans(&self, text: &str) -> Vec<Range<usize>> {
        let key: Vec<char> = self.key.chars().filter(|&c| !hides_key(c)).collect();
        if key.len() < KEY_CHARS {
            return Vec::new();
        }
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let mut spans = Vec::new();
        let mut start = 0;
        while start < chars.len() {
            match key_end(&chars, start, &key) {
                Some(end) => {
                    let end_byte = chars.get(end).map_or(text.len(), |&(byte, _)| byte);
                    spans.push(chars[start].0..end_byte);
                    start = end;
                }
                None => start += 1,
            }
        }
        spans
    }
}

/// Un caractère qui peut couper la clé sans la cacher à un modèle : il ne
/// s'affiche pas, ou seulement comme un blanc (`texte::invisible`), ou c'est
/// un caractère de mise en forme (`texte::is_format`).
fn hides_key(c: char) -> bool {
    crate::texte::invisible(c) || crate::texte::is_format(c)
}

/// L'indice, dans `chars`, qui suit la clé `key` lue à partir de `start`, des
/// caractères [`hides_key`] permis entre deux des siens ; rien si elle ne s'y
/// lit pas.
fn key_end(chars: &[(usize, char)], start: usize, key: &[char]) -> Option<usize> {
    let mut at = start;
    for (rank, &wanted) in key.iter().enumerate() {
        if rank > 0 {
            while chars.get(at).is_some_and(|&(_, c)| hides_key(c)) {
                at += 1;
            }
        }
        if chars.get(at)?.1 != wanted {
            return None;
        }
        at += 1;
    }
    Some(at)
}

/// Ce qu'un lancement demande. Ne s'affiche pas : la clé y est.
pub(crate) struct Launch {
    /// Le binaire d'iterion, tel que [`installed`] le rend.
    pub(crate) binary: PathBuf,
    /// Le dossier où [`launch`] crée le dossier de travail.
    pub(crate) parent: PathBuf,
    /// La source du workflow, écrite telle quelle dans le dossier de travail.
    pub(crate) bot: &'static str,
    /// La recette, écrite en JSON : ses variables y restent des valeurs natives.
    pub(crate) recipe: Value,
    /// Le nœud du workflow dont la sortie est rendue, et que `--model` vise.
    pub(crate) node: &'static str,
    pub(crate) service: Service,
    /// L'identifiant du modèle chez le service, sans préfixe.
    pub(crate) model: String,
    pub(crate) effort: Option<String>,
}

/// Un mot d'iterion, statut ou code : lettres ASCII, chiffres et « _ », 40 au
/// plus. Aucune phrase n'y tient : rien du texte du service ne passe par lui.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Label(String);

impl Label {
    /// Longueur d'un mot, au plus.
    const CHARS: usize = 40;

    /// Le mot, s'il en est un ; rien pour tout autre texte.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let word = !text.is_empty()
            && text.len() <= Self::CHARS
            && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        word.then(|| Self(text.to_owned()))
    }

    /// Le mot, tel qu'iterion l'a écrit.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// L'issue d'un lancement. `Finished` porte le texte du modèle, qui ne se
/// journalise pas : son `Debug` ne montre que le nom de l'issue et ses mots.
#[derive(PartialEq)]
pub(crate) enum Outcome {
    /// iterion dit `finished` : la sortie du nœud, lue dans `run.json`
    /// (`.checkpoint.outputs.<nœud>`). L'appelant la revalide en entier.
    Finished(Value),
    /// Le service refuse la clé (`paused_waiting_human`, `AUTH_FAILED`).
    KeyRefused,
    /// Le service est saturé (`paused_waiting_human`, `RATE_LIMITED`).
    Saturated,
    /// Le service refuse la demande elle-même (code 400).
    Rejected,
    /// Tout autre état : le statut et le code qu'iterion donne, s'il en donne.
    /// Sortie vide, illisible ou sans sortie du nœud : sans code.
    Failed { status: Option<Label>, code: Option<Label> },
    /// Arrêté par la poignée : déconnexion, désactivation, sortie de l'app.
    Stopped,
    /// Arrêté au délai dur.
    TimedOut,
    /// Rien n'est lancé : ce système ne sait pas confiner iterion, et voici pourquoi.
    Unconfined(&'static str),
}

impl fmt::Debug for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Finished(_) => f.write_str("Finished"),
            Self::KeyRefused => f.write_str("KeyRefused"),
            Self::Saturated => f.write_str("Saturated"),
            Self::Rejected => f.write_str("Rejected"),
            Self::Failed { status, code } => {
                f.debug_struct("Failed").field("status", status).field("code", code).finish()
            }
            Self::Stopped => f.write_str("Stopped"),
            Self::TimedOut => f.write_str("TimedOut"),
            Self::Unconfined(_) => f.write_str("Unconfined"),
        }
    }
}

/// Ce que dit le premier document de la sortie d'iterion, avant toute lecture
/// de son store.
#[derive(Debug, PartialEq)]
enum Report {
    /// `finished` : la sortie du nœud est à lire dans `runs/<run_id>/run.json`.
    Finished {
        run_id: String,
    },
    KeyRefused,
    Saturated,
    Rejected,
    /// Tout autre état. Sortie vide (processus tué) ou document sans `status`
    /// (refus avant exécution) : `status` absent.
    Other {
        status: Option<Label>,
        code: Option<Label>,
    },
}

/// Comment iterion a fini.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// De lui-même, quel que soit son code de retour : il n'est pas gardé.
    Exited,
    /// Arrêté par la poignée.
    Stopped,
    /// Arrêté au délai dur.
    TimedOut,
}

/// Ce qu'un lancement laisse : sa fin, et la sortie d'iterion gardée jusqu'au
/// plafond. Ne s'affiche ni ne se journalise : elle recopie le texte du
/// service.
struct Exit {
    end: End,
    stdout: Vec<u8>,
    /// La sortie d'erreur d'iterion, pour les essais sur le vrai binaire,
    /// sur Mac et Linux. Ailleurs elle est lue jusqu'au bout, jamais gardée.
    #[cfg(all(test, unix))]
    stderr: Vec<u8>,
}

impl Exit {
    /// Une fin sans sortie : iterion n'a pas été lancé, ou a été arrêté.
    fn silent(end: End) -> Self {
        Self {
            end,
            stdout: Vec::new(),
            #[cfg(all(test, unix))]
            stderr: Vec::new(),
        }
    }
}

/// Les arguments et l'environnement complets d'un lancement. Ne s'affiche
/// pas : la clé y est.
struct Invocation {
    args: Vec<OsString>,
    envs: Vec<(OsString, OsString)>,
}

/// Le dossier de travail d'un lancement, que seul un lancement crée : `cwd/`
/// (dossier de lancement, où n'entre que le `.env` vide), `store/`, `home/`
/// et `tmp/`. Le `.bot` et la recette sont à côté, hors de `cwd/`.
pub(crate) struct Workdir {
    root: PathBuf,
}

impl Workdir {
    /// Crée `<parent>/<aléa>/` et ses quatre sous-dossiers, réservés à la
    /// session de l'agent (0700 sur Mac et Linux).
    fn create(parent: &Path) -> Result<Self> {
        let dir = Self { root: parent.join(crate::storage::random_hex(16)?) };
        for path in [dir.root.clone(), dir.cwd(), dir.store(), dir.home(), dir.tmp()] {
            crate::logs::create_private_dir(&path).context("création du dossier de travail d'iterion")?;
        }
        // Sur Mac, le bac juge le vrai chemin : iterion reçoit le même, et non celui d'un lien
        // qu'il n'a pas le droit de suivre.
        #[cfg(target_os = "macos")]
        let dir = Self { root: dir.root.canonicalize().context("dossier de travail d'iterion")? };
        Ok(dir)
    }

    /// Le dossier lui-même, `<parent>/<aléa>/`.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Le dossier où iterion est lancé.
    pub(crate) fn cwd(&self) -> PathBuf {
        self.root.join("cwd")
    }

    /// Le `--store-dir` d'iterion.
    pub(crate) fn store(&self) -> PathBuf {
        self.root.join("store")
    }

    /// `HOME` et `ITERION_HOME` d'iterion, dans le même dossier.
    pub(crate) fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// `TMPDIR`, `TEMP` et `TMP` d'iterion.
    pub(crate) fn tmp(&self) -> PathBuf {
        self.root.join("tmp")
    }

    /// Le fichier du workflow (`digest.bot`).
    pub(crate) fn bot(&self) -> PathBuf {
        self.root.join("digest.bot")
    }

    /// Le fichier de la recette (`recette.json`).
    pub(crate) fn recipe(&self) -> PathBuf {
        self.root.join("recette.json")
    }

    /// Efface le dossier et tout ce qu'iterion y a laissé. Un dossier qui
    /// reste est une erreur : son contenu est en clair. Un dossier déjà
    /// parti, avec la base du compte, n'en est pas une.
    fn remove(self) -> Result<()> {
        let erase = || leftovers::erase(std::slice::from_ref(&self.root));
        #[cfg(windows)]
        let done = leftovers::insist(erase);
        #[cfg(unix)]
        let done = erase();
        done.context("effacement du dossier de travail d'iterion")
    }
}

/// Efface les dossiers de travail restés sous `parent` après un plantage ou
/// un arrêt forcé : de vrais dossiers seulement, sans suivre de lien. Sans
/// `parent`, rien à faire ; un `parent` qui n'est pas un vrai dossier est une
/// erreur, et rien n'est effacé à travers lui. Un reste qui résiste n'empêche pas
/// d'effacer les autres : la première erreur se rend à la fin.
pub(crate) fn sweep(parent: &Path) -> Result<()> {
    // Les conteneurs d'un plantage, et l'un n'empêche pas l'autre.
    #[cfg(windows)]
    let containers = confine::forget();
    #[cfg(unix)]
    let containers = Ok(());
    sweep_folders(parent).and(containers)
}

fn sweep_folders(parent: &Path) -> Result<()> {
    match fs::symlink_metadata(parent) {
        Ok(found) if found.is_dir() => {}
        Ok(_) => bail!("le dossier des lancements d'iterion n'est pas un dossier\u{a0}: rien n'y est effacé"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).context("lecture du dossier des lancements d'iterion"),
    }
    // Un autre effacement peut y déposer ce qu'il remonte : fini quand il n'y a plus rien.
    loop {
        let mut found = Vec::new();
        let entries = match fs::read_dir(parent) {
            // Parti entre-temps, avec la base du compte.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            entries => entries.context("lecture du dossier des lancements d'iterion")?,
        };
        for entry in entries {
            let entry = entry.context("lecture du dossier des lancements d'iterion")?;
            // `file_type` ne suit pas un lien : seul un vrai dossier part.
            if entry.file_type().context("lecture d'un reste de lancement d'iterion")?.is_dir() {
                found.push(entry.path());
            }
        }
        if found.is_empty() {
            return Ok(());
        }
        leftovers::erase(&found).context("effacement d'un reste de lancement d'iterion")?;
    }
}

/// De quoi arrêter un lancement depuis un autre fil, et attendre qu'il ait
/// rendu la main. Une poignée sert à un lancement ; arrêtée, elle le reste.
#[derive(Clone, Default)]
pub(crate) struct Handle {
    shared: Arc<(Mutex<Held>, Condvar)>,
}

/// Ce que la poignée partage avec le lancement. Le processus d'iterion n'y
/// est pas : seul le fil du lancement le tient, et lui seul l'arrête.
#[derive(Default)]
struct Held {
    stopped: bool,
    /// Un lancement tient cette poignée, de la lecture de `stopped` à
    /// l'effacement de son dossier de travail.
    busy: bool,
}

/// Un lancement tient la poignée. La lâcher la rend, et réveille qui attend
/// la fin du lancement ([`Handle::wait`]).
struct Turn<'a>(&'a Handle);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.held().busy = false;
        self.0.shared.1.notify_all();
    }
}

impl Handle {
    /// Une poignée neuve, pour un lancement.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Demande l'arrêt et réveille le lancement, qui arrête iterion aussitôt,
    /// avec son groupe de processus sur Mac et Linux. N'attend pas la fin du
    /// lancement. Avant le lancement : rien n'est créé ni lancé.
    pub(crate) fn stop(&self) {
        self.held().stopped = true;
        self.shared.1.notify_all();
    }

    /// L'arrêt a été demandé.
    pub(crate) fn stopped(&self) -> bool {
        self.held().stopped
    }

    /// Attend que le lancement de cette poignée ait rendu la main, dossier de
    /// travail effacé, `patience` au plus ; faux si elle ne suffit pas. Sans
    /// lancement en cours : vrai aussitôt. Bloquant.
    pub(crate) fn wait(&self, patience: Duration) -> bool {
        let (held, _) = self.shared.1.wait_timeout_while(self.held(), patience, |held| held.busy).unwrap();
        !held.busy
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.shared.0.lock().unwrap()
    }

    /// Prend la poignée pour un lancement, sous le verrou qui lit l'arrêt :
    /// rien si elle est arrêtée. Une poignée déjà prise est une erreur : son
    /// attente ([`Handle::wait`]) ne vaudrait plus pour les deux lancements.
    fn take(&self) -> Result<Option<Turn<'_>>> {
        let mut held = self.held();
        if held.stopped {
            return Ok(None);
        }
        if held.busy {
            bail!("cette poignée sert déjà à un lancement d'iterion");
        }
        held.busy = true;
        Ok(Some(Turn(self)))
    }

    /// Attend l'arrêt, `pause` au plus : vrai s'il est demandé. La demande
    /// réveille aussitôt qui attend ici.
    fn stopped_within(&self, pause: Duration) -> bool {
        let (held, _) = self.shared.1.wait_timeout_while(self.held(), pause, |held| !held.stopped).unwrap();
        held.stopped
    }
}

/// Le binaire épinglé de ce poste, déjà installé : relu en entier, sa taille
/// et son empreinte comparées à l'épinglage. Ne télécharge rien. Bloquant.
pub(crate) fn installed(app: &AppHandle) -> Result<PathBuf> {
    let asset = super::current().context("pas de moteur de synthèse pour ce système")?;
    installed_in(&super::root(app)?, asset)
}

/// Le binaire de `asset` à sa place sous `root`, tel qu'épinglé. Bloquant.
fn installed_in(root: &Path, asset: &Asset) -> Result<PathBuf> {
    let path = super::binary(root, asset);
    let (size, sha384) = super::measure(&path)?;
    super::check(asset, size, &sha384)?;
    Ok(path)
}

/// L'adresse à laquelle s'ajoutent `/v1/chat/completions` (iterion) et
/// `/v1/models` : celle du service, sans barre finale ni `/v1` final.
fn api_root(base_url: &str) -> &str {
    let root = base_url.trim_end_matches('/');
    // Un chemin qui finit par `/v1`, pas un serveur nommé « v1 » (`https://v1`).
    match root.strip_suffix("/v1") {
        Some(rest) if !rest.ends_with('/') => rest,
        _ => root,
    }
}

/// Le client de la liste des modèles : aucune redirection suivie, et `limit`
/// en tout pour une demande, connexion comprise.
pub(crate) fn models_client(limit: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(redirect::Policy::none())
        .referer(false)
        .timeout(limit)
        .build()
        .context("client HTTP de la liste des modèles")
}

/// La réponse du service à `GET /v1/models` : ses autres champs sont ignorés.
#[derive(Deserialize)]
struct Listed {
    data: Vec<Model>,
}

#[derive(Deserialize)]
struct Model {
    id: String,
}

/// Une réponse du service à propos de ses modèles : `GET <racine><route>`, la
/// clé en `Authorization: Bearer`, lue jusqu'à `MODELS_BYTES` octets. Une erreur est
/// une phrase fixe, avec le code HTTP s'il y en a un : ni l'adresse, ni la clé,
/// ni la réponse.
async fn asked(client: &reqwest::Client, service: &Service, route: &str) -> Result<Vec<u8>> {
    let url = format!("{}{route}", service.root()?);
    // La cause n'est jointe à aucune erreur : celle de `reqwest` cite l'adresse demandée.
    let silent = |e: reqwest::Error| {
        tracing::warn!(timeout = e.is_timeout(), connect = e.is_connect(), "liste des modèles : pas de réponse");
        anyhow!("Le service n'a pas répondu à la demande de la liste des modèles.")
    };
    let mut response = client.get(url).bearer_auth(&service.key).send().await.map_err(silent)?;
    let status = response.status().as_u16();
    match status {
        200..=299 => {}
        401 | 403 => bail!("Le service refuse la clé (code {status})."),
        _ => bail!("Le service a refusé la demande de la liste des modèles (code {status})."),
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(silent)? {
        // Un flux sans fin ne remplit pas la mémoire.
        if body.len() + chunk.len() > MODELS_BYTES {
            bail!("La liste des modèles rendue par le service est trop longue.");
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Une réponse lue par [`asked`]. La cause n'est pas jointe : une erreur de
/// lecture cite le texte lu.
fn listed<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|_| anyhow!("Le service a rendu une liste des modèles illisible."))
}

/// Les modèles que le service annonce (`GET <racine>/v1/models`) : les `id` de
/// `data`, dans l'ordre, tels que le service les écrit, sauf ceux qui portent
/// la clé ([`Service::names_key`]).
pub(crate) async fn models(client: &reqwest::Client, service: &Service) -> Result<Vec<String>> {
    let listed: Listed = listed(&asked(client, service, "/v1/models").await?)?;
    Ok(listed.data.into_iter().map(|model| model.id).filter(|id| !service.names_key(id)).collect())
}

/// Ce que le service dit d'un déploiement d'un modèle.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Described {
    pub(crate) name: String,
    /// Son genre : « chat », « embedding », …
    pub(crate) mode: Option<String>,
    /// Il sait appeler un outil.
    pub(crate) tools: Option<bool>,
}

/// La réponse de LiteLLM à `GET /v1/model/info`. Chaque déploiement se lit à
/// part : l'administrateur du service en écrit une partie à la main.
#[derive(Deserialize)]
struct Deployments {
    data: Vec<Value>,
}

/// Ce que le service dit de ses modèles (`GET <racine>/v1/model/info`, une
/// route de LiteLLM) : un service d'une autre sorte la refuse, et l'appelant
/// s'en passe. Un champ d'une forme inattendue ne dit rien, et un déploiement
/// sans nom est ignoré.
pub(crate) async fn described(client: &reqwest::Client, service: &Service) -> Result<Vec<Described>> {
    let deployments: Deployments = listed(&asked(client, service, "/v1/model/info").await?)?;
    let read = |deployment: &Value| {
        let info = &deployment["model_info"];
        Some(Described {
            name: deployment["model_name"].as_str()?.to_owned(),
            mode: info["mode"].as_str().map(str::to_owned),
            tools: info["supports_function_calling"].as_bool(),
        })
    };
    Ok(deployments.data.iter().filter_map(read).collect())
}

/// Ce qu'iterion reçoit : ses arguments et tout son environnement, soit ce
/// qui passe de `inherited` plus ce que le moteur pose. Pure. Le modèle est
/// donné au nœud du lancement (`--model <nœud>=openai_compatible/<modèle>`) :
/// un « = » dans son identifiant n'est alors pas lu comme un sélecteur.
/// Refuse une adresse que [`Service::root`] refuse, et un modèle dont le nom
/// porte la clé : sous Linux, les arguments d'un processus se lisent depuis
/// les autres comptes du poste.
fn invocation(
    launch: &Launch,
    dir: &Workdir,
    inherited: impl Iterator<Item = (OsString, OsString)>,
) -> Result<Invocation> {
    let root = launch.service.root()?;
    if launch.service.names_key(&launch.model) {
        bail!(MODEL_HOLDS_KEY);
    }
    let mut args: Vec<OsString> = vec![
        "run".into(),
        dir.bot().into(),
        "--recipe".into(),
        dir.recipe().into(),
        "--store-dir".into(),
        dir.store().into(),
        "--model".into(),
        format!("{}=openai_compatible/{}", launch.node, launch.model).into(),
    ];
    if let Some(effort) = &launch.effort {
        args.extend(["--effort-for".into(), effort.into()]);
    }
    args.extend(
        ["--sandbox", "none", "--no-interactive", "--log-level", "error", "--timeout", "150s", "--json"]
            .map(OsString::from),
    );
    let mut set: Vec<(&str, OsString)> = vec![
        ("OPENAI_COMPATIBLE_BASE_URL", root.into()),
        ("OPENAI_COMPATIBLE_API_KEY", (&launch.service.key).into()),
        ("ITERION_HOME", dir.home().into()),
        ("HOME", dir.home().into()),
        ("TMPDIR", dir.tmp().into()),
        ("TEMP", dir.tmp().into()),
        ("TMP", dir.tmp().into()),
        // Sans elle, iterion va lire la liste des modèles d'un site public.
        ("ITERION_MODEL_SPECS", "off".into()),
        // Sans elle, iterion lance le serveur MCP que nomme un `.mcp.json` posé à côté du workflow.
        ("ITERION_MCP_AUTOLOAD", "false".into()),
    ];
    if launch.service.allow_local {
        set.push(("ITERION_LLM_ENDPOINT_ALLOW_PRIVATE", "1".into()));
    }
    // Ce que le moteur pose ne vient jamais du poste, quelle que soit la casse du nom.
    let posed = |name: &OsString| {
        name.to_str().is_some_and(|name| set.iter().any(|(posed, _)| posed.eq_ignore_ascii_case(name)))
    };
    let mut envs: Vec<(OsString, OsString)> =
        super::passed(inherited).into_iter().filter(|(name, _)| !posed(name)).collect();
    envs.extend(set.iter().map(|(name, value)| (OsString::from(name), value.clone())));
    Ok(Invocation { args, envs })
}

/// Écrit `bytes` dans un fichier neuf, réservé à la session de l'agent.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    super::private_file().create_new(true).open(path)?.write_all(bytes)
}

/// Écrit le `.bot` et la recette dans `dir`, y lance iterion, et attend sa
/// fin, `limit` au plus, ou l'arrêt de la poignée : c'est ici, et ici
/// seulement, qu'iterion est arrêté. Bloquant. N'efface rien, ne lit pas
/// l'issue. Ni son erreur ni le journal ne citent les sorties d'iterion.
fn execute(launch: &Launch, dir: &Workdir, handle: &Handle, limit: Duration) -> Result<Exit> {
    // Sous Windows, iterion voit son dossier par une lettre de lecteur.
    #[cfg(windows)]
    let view = confine::View::new(dir.root())?;
    #[cfg(windows)]
    let seen = &Workdir { root: view.root() };
    #[cfg(unix)]
    let seen = dir;
    let invocation = invocation(launch, seen, std::env::vars_os())?;
    write_private(&dir.bot(), launch.bot.as_bytes()).context("écriture du workflow d'iterion")?;
    let recipe = serde_json::to_vec(&launch.recipe).context("écriture de la recette d'iterion")?;
    write_private(&dir.recipe(), &recipe).context("écriture de la recette d'iterion")?;
    let bounds = Bounds::workflow(&launch.binary, dir.root(), launch.service.root()?, &invocation.envs)?;
    let mut command = super::command(bounds.program(), &seen.cwd())?;
    command.args(&invocation.args).env_clear().envs(invocation.envs);
    super::watched(&mut command);
    // Relue juste avant de lancer : un arrêt demandé entre-temps ne lance rien.
    if handle.stopped() {
        return Ok(Exit::silent(End::Stopped));
    }
    let mut child = confine::spawn(command, &bounds)?;
    let stdout = super::drain(child.stdout.take());
    let stderr = super::drain(child.stderr.take());
    let started = Instant::now();
    let end = loop {
        match super::exited(&mut child) {
            Ok(true) => break End::Exited,
            Ok(false) => {}
            Err(e) => {
                super::stop(&mut child);
                return Err(e).context("attente d'iterion");
            }
        }
        let left = limit.saturating_sub(started.elapsed());
        if left.is_zero() {
            super::stop(&mut child);
            break End::TimedOut;
        }
        // L'arrêt de la poignée réveille cette attente.
        if handle.stopped_within(left.min(super::POLL)) {
            super::stop(&mut child);
            break End::Stopped;
        }
    };
    // Les sorties se ferment quand plus aucun processus ne les tient : un
    // descendant qui en garde une ne fait pas attendre davantage.
    let closing = Instant::now();
    while !(stdout.is_finished() && stderr.is_finished()) {
        if closing.elapsed() >= super::LINGER {
            if end == End::Exited {
                super::stop(&mut child);
                bail!("iterion a fini, mais un de ses descendants garde ses sorties ouvertes");
            }
            return Ok(Exit::silent(end));
        }
        std::thread::sleep(super::POLL);
    }
    // Fini sans être relevé (`exited`) : il l'est maintenant, ses sorties fermées, et ce
    // qu'il aurait laissé tourner s'arrête avec lui.
    if end == End::Exited {
        super::stop(&mut child);
    }
    Ok(Exit {
        end,
        stdout: stdout.join().unwrap_or_default(),
        #[cfg(all(test, unix))]
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Le premier document JSON de la sortie d'iterion : ses objets tiennent sur
/// plusieurs lignes, et un second peut suivre. Rien pour une sortie vide ou
/// illisible.
fn first_document(stdout: &[u8]) -> Option<Value> {
    serde_json::Deserializer::from_slice(stdout).into_iter::<Value>().next()?.ok()
}

/// Un identifiant de run d'iterion : des chiffres hexadécimaux et des tirets.
/// Il devient un nom de dossier sous le store : rien d'autre n'y passe.
fn is_run_id(text: &str) -> bool {
    !text.is_empty() && text.len() <= 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
}

/// L'échec `error` dit que le service a refusé la demande elle-même (400), et
/// iterion n'en sait pas la raison : un texte trop long ou un budget épuisé ont
/// leur code, et refaire la demande n'y change rien. iterion écrit
/// « API error <code>: » avant de citer le service : seule la première de ces
/// mentions compte.
fn rejected(error: &str) -> bool {
    error
        .strip_prefix("[EXECUTION_FAILED]")
        .and_then(|error| error.split_once("API error "))
        .is_some_and(|(_, said)| said.starts_with("400:"))
}

/// L'issue que dit la sortie d'iterion. Le code de retour ne compte pas ; un
/// `run_id` qui n'est pas fait de chiffres hexadécimaux et de tirets est
/// refusé.
fn report(stdout: &[u8]) -> Report {
    let Some(document) = first_document(stdout) else { return Report::Other { status: None, code: None } };
    let text = |value: &Value, field: &str| value.get(field).and_then(Value::as_str).map(str::to_owned);
    let Some(status) = text(&document, "status") else { return Report::Other { status: None, code: None } };
    let code = match status.as_str() {
        "finished" => match text(&document, "run_id").filter(|run_id| is_run_id(run_id)) {
            Some(run_id) => return Report::Finished { run_id },
            None => None,
        },
        "paused_waiting_human" => {
            match document.get("questions").and_then(|questions| text(questions, "recovery_code")).as_deref() {
                Some("AUTH_FAILED") => return Report::KeyRefused,
                Some("RATE_LIMITED") => return Report::Saturated,
                code => code.and_then(Label::parse),
            }
        }
        // Un échec du nœud commence par son code entre crochets ; le reste du
        // texte est celui du service.
        _ => {
            let error = text(&document, "error").unwrap_or_default();
            if rejected(&error) {
                return Report::Rejected;
            }
            error.strip_prefix('[').and_then(|error| error.split_once(']')).and_then(|(code, _)| Label::parse(code))
        }
    };
    Report::Other { status: Label::parse(&status), code }
}

/// La sortie du nœud `node` d'un run fini : `<store>/runs/<run_id>/run.json`,
/// `.checkpoint.outputs.<node>`. Rien si le fichier ou la sortie manque, ou si
/// le fichier n'en est pas un vrai, ou dépasse [`RUN_BYTES`].
fn node_output(dir: &Workdir, run_id: &str, node: &str) -> Option<Value> {
    let run = dir.store().join("runs").join(run_id).join("run.json");
    let run = leftovers::read(dir.root(), &run, RUN_BYTES).ok()?;
    let mut run: Value = serde_json::from_slice(&run).ok()?;
    Some(run.get_mut("checkpoint")?.get_mut("outputs")?.get_mut(node)?.take())
}

/// L'issue d'un lancement, d'après sa fin, sa sortie et le store de `dir`.
/// N'écrit rien dans le journal de ce qu'iterion a dit.
fn outcome(exit: &Exit, dir: &Workdir, node: &str) -> Outcome {
    match exit.end {
        End::Stopped => return Outcome::Stopped,
        End::TimedOut => return Outcome::TimedOut,
        End::Exited => {}
    }
    match report(&exit.stdout) {
        Report::Finished { run_id } => match node_output(dir, &run_id, node) {
            Some(output) => Outcome::Finished(output),
            None => Outcome::Failed { status: Label::parse("finished"), code: None },
        },
        Report::KeyRefused => Outcome::KeyRefused,
        Report::Saturated => Outcome::Saturated,
        Report::Rejected => Outcome::Rejected,
        Report::Other { status, code } => Outcome::Failed { status, code },
    }
}

/// Ce que [`launch`] fait dans son fil. La poignée est lue et prise sous un
/// même verrou, avant toute écriture : arrêtée, rien n'est créé et l'issue
/// est `Stopped`. Sinon le dossier de travail est créé sous `launch.parent`,
/// iterion lancé, l'issue lue, le dossier effacé quelle qu'elle soit, et la
/// poignée rendue en dernier. Bloquant.
fn blocking(launch: &Launch, handle: &Handle, limit: Duration) -> Result<Outcome> {
    // Prise en premier, rendue en dernier : l'attente de la poignée ne finit
    // qu'une fois le dossier effacé.
    let Some(_turn) = handle.take()? else { return Ok(Outcome::Stopped) };
    if let Some(refusal) = confine::refusal() {
        return Ok(Outcome::Unconfined(refusal));
    }
    let dir = Workdir::create(&launch.parent)?;
    let run = execute(launch, &dir, handle, limit).map(|exit| outcome(&exit, &dir, launch.node));
    // Effacé quelle que soit l'issue : iterion y a écrit en clair ce qu'il a reçu.
    if let Err(left) = dir.remove() {
        if let Err(failed) = &run {
            tracing::warn!("lancement d'iterion en échec : {failed:#}");
        }
        return Err(left);
    }
    let outcome = run?;
    tracing::info!("lancement d'iterion fini : {outcome:?}");
    Ok(outcome)
}

/// Un lancement entier, dans un fil bloquant que l'abandon de la tâche
/// n'arrête pas. Une erreur ne cite jamais iterion.
pub(crate) async fn launch(launch: Launch, handle: Handle, limit: Duration) -> Result<Outcome> {
    tauri::async_runtime::spawn_blocking(move || with_fallback(launch, &handle, limit))
        .await
        .context("lancement d'iterion")?
}

/// Un lancement ([`blocking`]), refait une fois sans raisonnement si le service
/// refuse la demande et qu'aucun effort n'est choisi. iterion impose l'outil
/// qui porte la réponse, et un modèle qui raisonne d'office peut le refuser :
/// DeepSeek rend alors un 400. Les deux lancements tiennent dans `limit`.
fn with_fallback(mut launch: Launch, handle: &Handle, limit: Duration) -> Result<Outcome> {
    let started = Instant::now();
    let outcome = blocking(&launch, handle, limit)?;
    if outcome != Outcome::Rejected || launch.effort.is_some() {
        return Ok(outcome);
    }
    tracing::info!("iterion relancé sans raisonnement : le service refuse la demande");
    launch.effort = Some(NO_REASONING.to_owned());
    blocking(&launch, handle, limit.saturating_sub(started.elapsed()))
}

/// Sur de faux iterion (scripts `sh`) : commande, dossier de travail, arrêt,
/// lecture de l'issue. Les aides servent aussi aux essais de la synthèse.
#[cfg(test)]
#[path = "workflow_tests.rs"]
pub(crate) mod tests;
