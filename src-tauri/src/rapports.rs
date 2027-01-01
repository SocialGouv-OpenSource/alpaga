//! Rapports d'erreur (#1690, #1693) : ce qui est relevé quand Alpaga plante ou échoue.
//!
//! **Ce qu'un rapport contient** : le type de l'erreur, sa place dans le code, la
//! version d'Alpaga, le système et sa version, l'architecture, l'heure. Rien d'autre :
//! [`Report`] n'a pas d'autre champ, et aucun ne reçoit un texte libre. Le message
//! d'une panique ou d'une erreur de la page n'est jamais lu : il peut contenir un
//! nom, un salon, un chemin. Rien ne relie non plus deux rapports d'un même poste.
//!
//! **La place dans le code** est le seul texte ([`SourceFile`]). Elle vient du
//! compilateur, réduite à sa partie dans le dépôt : le chemin entier porterait le
//! dossier personnel de qui a construit l'app. Pour la page, c'est le nom d'un
//! fichier que l'app embarque, et le moteur le vérifie.
//!
//! **Éteint** sans l'adresse du serveur à la construction (`ALPAGA_RAPPORTS_ADRESSE`),
//! et tant que l'agent ne l'a pas accepté : aucun rapport n'est écrit.
//!
//! **Une panique** ferme l'app aussitôt (`panic = "abort"`) : le crochet écrit le
//! rapport sur le disque, et il part au lancement suivant (`rapports/envoi.rs`). Un
//! arrêt par le système (mémoire, pile dépassée) ne passe pas par le crochet : il n'est
//! pas relevé. Au téléphone, c'est aussi la fin normale d'une app endormie.
//!
//! Ce module ne dépend pas de Tauri : la TUI le compile aussi (`moteur.rs`).

use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    panic::Location,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, OnceLock, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

mod envoi;

/// L'adresse du serveur, donnée à la construction. Sans elle, tout est éteint.
const ADDRESS: Option<&str> = option_env!("ALPAGA_RAPPORTS_ADRESSE");

/// Tant que l'agent n'a rien choisi. Le responsable du projet décide seul de le changer
/// (#1690), avec `docs/donnees-personnelles.md`.
const WITHOUT_ANSWER: bool = false;

/// Les rapports en attente et le dernier parti, dans le dossier de données de l'app.
const DIR: &str = "rapports";
/// Le choix de l'agent, à côté : « oui » ou « non ». Absent : il n'a pas choisi.
const CHOICE: &str = "rapports-choix.txt";
/// Rapports par jour, au plus : ceux partis aujourd'hui et ceux qui attendent. Au-delà,
/// les suivants sont perdus.
const LIMIT: usize = 20;
/// Une heure, en secondes.
const HOUR: u64 = 3600;
/// Attente du verrou, au plus : une panique ne doit pas figer l'app au lieu de la fermer.
const PATIENCE: Duration = Duration::from_millis(100);

static REPORTS: OnceLock<Reports> = OnceLock::new();

/// Un rapport. Ajouter un champ, c'est changer ce qui part de chez l'agent : la liste
/// est fixée par #1690, et un essai échoue si elle change.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Report {
    id: EventId,
    kind: Kind,
    /// Rien quand la place n'est pas dans le code que nous livrons.
    place: Option<Place>,
    version: Numbers,
    system: System,
    system_version: Option<Numbers>,
    arch: Arch,
    /// L'heure, sans les minutes ni les secondes : elles ne servent pas au diagnostic, et
    /// rapprocheraient un rapport d'un moment précis. En secondes depuis 1970.
    at: u64,
}

/// L'identifiant que demande le serveur, tiré au hasard pour chaque rapport : il ne relie
/// ni un poste, ni une personne. Il évite qu'un rapport renvoyé compte deux fois.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(try_from = "String")]
struct EventId(String);

impl EventId {
    fn random() -> Option<Self> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).ok()?;
        Some(Self(format!("{:032x}", u128::from_be_bytes(bytes))))
    }
}

impl TryFrom<String> for EventId {
    type Error = &'static str;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        let hexadecimal = id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if id.len() == 32 && hexadecimal { Ok(Self(id)) } else { Err("identifiant de rapport") }
    }
}

/// Un numéro de version : majeur, mineur, correctif.
type Numbers = [u16; 3];

/// Le type de l'erreur : un code écrit par nous, jamais un message.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Le moteur s'est arrêté net.
    Panic,
    /// La base locale ne s'ouvre pas : la session est perdue.
    LocalStore,
    /// La liste des canaux ne démarre pas.
    RoomList,
    /// Android : le processus qui affiche la page a planté ; l'app l'a rouverte (#1696).
    WebviewCrash,
    /// Une erreur de la page.
    Page { origin: PageOrigin, name: PageErrorName },
}

/// Par où la page a relevé l'erreur.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum PageOrigin {
    /// L'événement `error` de la fenêtre.
    Error,
    /// `unhandledrejection` : une promesse refusée que personne n'attend.
    Rejection,
    /// Une erreur de React pendant l'affichage.
    Render,
}

/// Le nom d'une erreur JavaScript (`error.name`), parmi ceux du langage. Une page peut
/// donner à ses erreurs le nom qu'elle veut : tout autre nom devient `Other`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageErrorName {
    Error,
    TypeError,
    RangeError,
    ReferenceError,
    SyntaxError,
    #[serde(rename = "URIError")]
    UriError,
    EvalError,
    AggregateError,
    #[serde(other)]
    Other,
}

/// Ce que la page donne au moteur. Un champ de plus, un message par exemple, fait
/// refuser le tout.
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageError {
    origin: PageOrigin,
    name: PageErrorName,
    /// Le nom du fichier de l'app, sans son adresse : « index-Dk3f.js ».
    file: Option<String>,
    #[serde(default)]
    line: u32,
    #[serde(default)]
    column: u32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
enum System {
    MacOs,
    Windows,
    Linux,
    Ios,
    Android,
    Other,
}

impl System {
    const HERE: Self = if cfg!(target_os = "macos") {
        Self::MacOs
    } else if cfg!(windows) {
        Self::Windows
    } else if cfg!(target_os = "linux") {
        Self::Linux
    } else if cfg!(target_os = "ios") {
        Self::Ios
    } else if cfg!(target_os = "android") {
        Self::Android
    } else {
        Self::Other
    };
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Arch {
    Arm64,
    X64,
    Other,
}

impl Arch {
    const HERE: Self = if cfg!(target_arch = "aarch64") {
        Self::Arm64
    } else if cfg!(target_arch = "x86_64") {
        Self::X64
    } else {
        Self::Other
    };
}

/// Un endroit du code que nous livrons.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(deny_unknown_fields)]
struct Place {
    file: SourceFile,
    line: u32,
    column: u32,
}

impl Place {
    fn of(location: &Location<'_>) -> Option<Self> {
        Some(Self { file: SourceFile::built(location.file())?, line: location.line(), column: location.column() })
    }
}

/// Un fichier du code, par son chemin dans le dépôt, dans une dépendance ou dans la page
/// construite. Le contrôle vaut aussi à la relecture : un rapport retouché sur le disque
/// ne fait rien partir d'autre.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(try_from = "String")]
struct SourceFile(String);

impl TryFrom<String> for SourceFile {
    type Error = &'static str;

    fn try_from(path: String) -> Result<Self, Self::Error> {
        const ROOTS: [&str; 5] = ["src-tauri/", "tui/", "dependance/", "rust/", "page/"];
        let known = ROOTS.iter().any(|root| path.starts_with(root));
        let plain = path.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-./+".contains(&b));
        let code = path.ends_with(".rs") || path.ends_with(".js");
        if known && plain && code && path.len() <= 200 && !path.contains("..") {
            Ok(Self(path))
        } else {
            Err("chemin hors du code livré")
        }
    }
}

impl SourceFile {
    /// Le chemin que le compilateur a gardé, sans ce qui dépend du poste de construction.
    /// Rien s'il n'est pas reconnu : mieux vaut un rapport sans place.
    fn built(path: &str) -> Option<Self> {
        let path = path.replace('\\', "/");
        // Le texte après `mark` et les `skip` dossiers qui le suivent.
        let after = |mark: &str, skip: usize| {
            let (_, rest) = path.split_once(mark)?;
            rest.splitn(skip + 1, '/').nth(skip)
        };
        let reduced = if let Some(rest) = after("/registry/src/", 1).or_else(|| after("/rust/deps/", 0)) {
            // Le nom et la version d'un paquet public, puis son fichier.
            format!("dependance/{rest}")
        } else if let Some(rest) = after("/git/checkouts/", 2) {
            // Nos copies de ruma sont dans ce dépôt (Cargo.toml).
            if rest.starts_with("src-tauri/") { rest.to_owned() } else { format!("dependance/{rest}") }
        } else if let Some(rest) = after("/rustc/", 1).or_else(|| after("/rustlib/src/rust/", 0)) {
            format!("rust/{rest}")
        } else if let Some(start) = path.rfind("src-tauri/src/") {
            // La TUI compile ces fichiers depuis un autre dossier.
            path[start..].to_owned()
        } else if path.starts_with("src/") && cfg!(not(sans_tauri)) {
            format!("src-tauri/{path}")
        } else if path.starts_with("app/src/") {
            format!("tui/{path}")
        } else {
            return None;
        };
        reduced.try_into().ok()
    }

    /// Un fichier de la page, si l'app l'embarque.
    fn of_page(name: &str, embedded: impl FnOnce(&str) -> bool) -> Option<Self> {
        if name.contains('/') || !embedded(name) {
            return None;
        }
        format!("page/{name}").try_into().ok()
    }
}

/// Où en est l'envoi, pour l'écran des réglages.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Cette version a une adresse où envoyer. Sinon, il n'y a rien à montrer.
    available: bool,
    /// Le choix de l'agent ; rien s'il n'a pas choisi.
    choice: Option<bool>,
    /// Les erreurs sont relevées en ce moment.
    on: bool,
    /// Le dernier rapport parti, tel que le serveur l'a reçu.
    last: Option<String>,
}

/// Les erreurs déjà relevées.
type Seen = HashSet<(Kind, Option<Place>)>;

/// Les rapports de ce poste.
struct Reports {
    /// Le dossier de données de l'app.
    data: PathBuf,
    system_version: Option<Numbers>,
    on: AtomicBool,
    /// Ce qui est déjà relevé depuis le lancement : une même erreur ne l'est qu'une
    /// fois. Le verrou couvre aussi le dossier des rapports.
    seen: Mutex<Seen>,
    /// Un rapport de plus attend : la tâche d'envoi s'en occupe.
    wake: Notify,
}

impl Reports {
    fn open(data: &Path) -> Self {
        let on = read_choice(data).unwrap_or(WITHOUT_ANSWER);
        let reports = Self {
            data: data.to_owned(),
            system_version: system_version(),
            on: AtomicBool::new(on),
            seen: Mutex::default(),
            wake: Notify::new(),
        };
        if !on {
            // Un effacement qui n'avait pas abouti.
            let _ = reports.clear();
        }
        reports
    }

    /// Garde un rapport sur le disque ; vrai s'il y est. Appelé pendant une panique : rien
    /// ici ne doit paniquer, attendre longtemps, ni écrire dans le journal, dont le verrou
    /// est peut-être pris.
    fn record(&self, kind: Kind, place: Option<Place>) -> bool {
        let Some(mut seen) = self.lock() else { return false };
        // Lu sous le verrou : après « couper », plus rien ne s'écrit.
        if !self.on.load(Ordering::SeqCst)
            || seen.contains(&(kind, place.clone()))
            || self.waiting().len() + self.sent_today() >= LIMIT
        {
            return false;
        }
        let Some(id) = EventId::random() else { return false };
        let now = now();
        let report = Report {
            id,
            kind,
            place: place.clone(),
            version: numbers(env!("CARGO_PKG_VERSION")).unwrap_or_default(),
            system: System::HERE,
            system_version: self.system_version,
            arch: Arch::HERE,
            at: now.as_secs() / HOUR * HOUR,
        };
        let written = self.write(&format!("{}.json", now.as_nanos()), &report).is_ok();
        if written {
            seen.insert((kind, place));
        }
        written
    }

    fn write(&self, name: &str, report: &Report) -> io::Result<()> {
        let dir = self.dir();
        let text = serde_json::to_vec(report)?;
        let mut folder = fs::DirBuilder::new();
        folder.recursive(true);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        }
        folder.create(&dir)?;
        options.open(dir.join(name))?.write_all(&text)
    }

    fn dir(&self) -> PathBuf {
        self.data.join(DIR)
    }

    /// Les rapports en attente.
    fn waiting(&self) -> Vec<PathBuf> {
        let files = fs::read_dir(self.dir()).into_iter().flatten().flatten();
        files.map(|file| file.path()).filter(|path| path.extension().is_some_and(|kind| kind == "json")).collect()
    }

    /// Le choix de l'agent. Couper efface aussi les rapports, partis ou en attente, et vaut
    /// tout de suite, même si le choix ne s'écrit pas : l'erreur le dit alors à l'agent.
    fn choose(&self, send: bool) -> io::Result<()> {
        let _held = self.lock().ok_or(io::ErrorKind::WouldBlock)?;
        if send {
            write_choice(&self.data, true)?;
            self.on.store(true, Ordering::SeqCst);
            return Ok(());
        }
        self.on.store(false, Ordering::SeqCst);
        let cleared = self.clear();
        write_choice(&self.data, false).and(cleared)
    }

    fn clear(&self) -> io::Result<()> {
        match fs::remove_dir_all(self.dir()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn status(&self) -> Status {
        Status {
            available: true,
            choice: read_choice(&self.data),
            on: self.on.load(Ordering::SeqCst),
            last: self.last(),
        }
    }

    /// Le verrou, sans l'attendre plus que [`PATIENCE`].
    fn lock(&self) -> Option<MutexGuard<'_, Seen>> {
        const STEP: Duration = Duration::from_millis(5);
        for _ in 0..PATIENCE.as_millis() / STEP.as_millis() {
            match self.seen.try_lock() {
                Ok(seen) => return Some(seen),
                Err(TryLockError::Poisoned(seen)) => return Some(seen.into_inner()),
                Err(TryLockError::WouldBlock) => std::thread::sleep(STEP),
            }
        }
        None
    }
}

/// Le choix écrit. Un fichier abîmé ou illisible vaut un refus.
fn read_choice(data: &Path) -> Option<bool> {
    match fs::read_to_string(data.join(CHOICE)) {
        Ok(text) => Some(text.trim() == "oui"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(_) => Some(false),
    }
}

fn write_choice(data: &Path, send: bool) -> io::Result<()> {
    fs::create_dir_all(data)?;
    fs::write(data.join(CHOICE), if send { "oui\n" } else { "non\n" })
}

/// À appeler une fois, dès que le dossier de données est connu. Sans adresse de serveur,
/// ne fait rien : ni fichier, ni crochet.
pub fn start(data: &Path) {
    install(ADDRESS, data);
}

fn install(address: Option<&str>, data: &Path) {
    // Une adresse vide ou mal formée au moment de construire vaut pas d'adresse.
    let Some(endpoint) = address.and_then(envoi::Endpoint::parse) else { return };
    if REPORTS.set(Reports::open(data)).is_err() {
        return;
    }
    if let Some(reports) = REPORTS.get() {
        envoi::spawn(reports, endpoint);
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        // La place seulement : le message de la panique n'est pas lu.
        if let Some(reports) = REPORTS.get() {
            reports.record(Kind::Panic, panic.location().and_then(Place::of));
        }
        previous(panic);
    }));
}

/// Relève une erreur du moteur, à la ligne qui appelle. Pour ce qui ne devrait jamais
/// arriver : ni une panne de réseau, ni un refus du serveur.
#[track_caller]
pub fn record(kind: Kind) {
    if let Some(reports) = REPORTS.get()
        && reports.record(kind, Place::of(Location::caller()))
    {
        reports.wake.notify_one();
    }
}

/// Relève une erreur de la page ; vrai si elle est gardée. `embedded` dit si l'app
/// embarque ce fichier : un autre nom n'entre pas dans le rapport.
pub fn record_page(error: PageError, embedded: impl FnOnce(&str) -> bool) -> bool {
    let Some(reports) = REPORTS.get() else { return false };
    let kept = reports.record_page(error, embedded);
    if kept {
        reports.wake.notify_one();
    }
    kept
}

impl Reports {
    fn record_page(&self, error: PageError, embedded: impl FnOnce(&str) -> bool) -> bool {
        let place = error.file.and_then(|name| SourceFile::of_page(&name, embedded)).map(|file| Place {
            file,
            line: error.line,
            column: error.column,
        });
        self.record(Kind::Page { origin: error.origin, name: error.name }, place)
    }
}

pub fn status() -> Status {
    REPORTS.get().map(Reports::status).unwrap_or_default()
}

/// Le choix de l'agent. Sans adresse de serveur, rien n'est écrit.
pub fn choose(send: bool) -> anyhow::Result<Status> {
    if let Some(reports) = REPORTS.get() {
        reports.choose(send)?;
    }
    Ok(status())
}

fn now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

/// « 26.2 », « 0.4.30 » ou « 24.04 » : trois nombres au plus, et rien de ce qui les suit.
fn numbers(text: &str) -> Option<Numbers> {
    let mut numbers = Numbers::default();
    for (i, (number, part)) in numbers.iter_mut().zip(text.trim().split('.')).enumerate() {
        let digits = part.find(|c: char| !c.is_ascii_digit()).unwrap_or(part.len());
        match part[..digits].parse() {
            Ok(read) => *number = read,
            Err(_) if i == 0 => return None,
            Err(_) => break,
        }
    }
    Some(numbers)
}

/// La version du système, lue une fois au lancement.
#[cfg(target_vendor = "apple")]
fn system_version() -> Option<Numbers> {
    use objc2::{Encode, Encoding, class, msg_send, runtime::AnyObject};

    /// `NSOperatingSystemVersion`.
    #[repr(C)]
    struct Version([isize; 3]);
    // SAFETY: trois NSInteger de suite, comme la structure de Foundation.
    unsafe impl Encode for Version {
        const ENCODING: Encoding = Encoding::Struct("?", &[isize::ENCODING, isize::ENCODING, isize::ENCODING]);
    }

    // SAFETY: `processInfo` rend toujours l'objet du processus, que Foundation garde.
    let Version(version) = unsafe {
        let process: *mut AnyObject = msg_send![class!(NSProcessInfo), processInfo];
        msg_send![process, operatingSystemVersion]
    };
    Some(version.map(|number| u16::try_from(number).unwrap_or(0)))
}

/// La version du système : majeur, mineur, numéro de build.
#[cfg(windows)]
fn system_version() -> Option<Numbers> {
    /// `OSVERSIONINFOW`. Un champ que nous ne lisons pas commence par « _ ».
    #[repr(C)]
    struct Info {
        _size: u32,
        major: u32,
        minor: u32,
        build: u32,
        _platform: u32,
        _service_pack: [u16; 128],
    }
    // `GetVersionEx` ment aux apps sans manifeste ; celle-ci non.
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn RtlGetVersion(info: *mut Info) -> i32;
    }
    let size = u32::try_from(size_of::<Info>()).ok()?;
    let mut info = Info { _size: size, major: 0, minor: 0, build: 0, _platform: 0, _service_pack: [0; 128] };
    // SAFETY: `info` a la forme et la taille qu'attend Windows.
    if unsafe { RtlGetVersion(&raw mut info) } != 0 {
        return None;
    }
    Some([info.major, info.minor, info.build].map(|number| u16::try_from(number).unwrap_or(0)))
}

/// La version de la distribution, sans son nom.
#[cfg(target_os = "linux")]
fn system_version() -> Option<Numbers> {
    let text = fs::read_to_string("/etc/os-release").ok()?;
    let version = text.lines().find_map(|line| line.strip_prefix("VERSION_ID="))?;
    numbers(version.trim_matches(['"', '\'']))
}

#[cfg(target_os = "android")]
fn system_version() -> Option<Numbers> {
    use std::ffi::{CStr, c_char, c_int};

    unsafe extern "C" {
        fn __system_property_get(name: *const c_char, value: *mut c_char) -> c_int;
    }
    // `PROP_VALUE_MAX`, zéro final compris.
    let mut value = [0 as c_char; 92];
    // SAFETY: `value` a la taille que demande Android, qui y écrit un texte fini par zéro.
    let text = unsafe {
        __system_property_get(c"ro.build.version.release".as_ptr(), value.as_mut_ptr());
        CStr::from_ptr(value.as_ptr())
    };
    numbers(text.to_str().ok()?)
}

#[cfg(not(any(target_vendor = "apple", windows, target_os = "linux", target_os = "android")))]
fn system_version() -> Option<Numbers> {
    None
}

#[cfg(test)]
#[path = "rapports_tests.rs"]
mod tests;

#[cfg(test)]
mod preuve_tests;
