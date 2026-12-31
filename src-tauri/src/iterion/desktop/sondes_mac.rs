//! Sondes de la relecture du bac Mac (#1315), sous `confine::tests`. À jouer une à une :
//! `cargo test --lib -- sondes:: --nocapture --test-threads=1`.
//!
//! Chaque geste se joue hors du bac (le témoin), puis dedans, et s'imprime sur une ligne :
//! `RELEVÉ geste : témoin=… bac=…`. « Règle » : le même geste, dans le bac avec une règle
//! de plus, un correctif candidat. Rien n'échoue exprès, et rien de ce qui est lu ne
//! s'imprime. Une sonde ne touche que ses propres fichiers, programmes et noms.

use std::{
    ffi::{CString, c_void},
    io::Read,
    os::unix::{
        ffi::OsStrExt,
        process::{CommandExt, ExitStatusExt},
    },
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use super::*;

/// La consigne d'un geste, en JSON.
const ASK: &str = "ALPAGA_RELECTURE";
/// Ce qui précède son compte rendu.
const SAID: &str = "COMPTE-RENDU ";
/// Au plus, pour un geste.
const PATIENCE: Duration = Duration::from_secs(12);
const LAUNCHCTL: &str = "/bin/launchctl";

/// Le dossier de travail lui-même ne s'efface ni ne se refait.
const ROOT_KEPT: &str = "\n(deny file-write-create file-write-unlink (literal (param \"DOSSIER\")))\n";
const NO_FORK: &str = "\n(deny process-fork)\n";
const NO_TRUSTD: &str =
    "\n(deny mach-lookup (global-name \"com.apple.trustd\") (global-name \"com.apple.trustd.agent\"))\n";

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(from: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// Une fonction du système, déclarée par sa signature et cherchée par son nom à
/// l'exécution : absente, elle ne casse que son geste, pas la compilation des autres.
macro_rules! system {
    ($name:ident: $kind:ty) => {{
        // SAFETY : -2 (RTLD_DEFAULT) cherche dans tout ce qui est chargé ; le nom finit par un zéro.
        let found = unsafe { dlsym(-2_isize as *mut c_void, concat!(stringify!($name), "\0").as_ptr().cast()) };
        assert!(!found.is_null(), concat!("absente : ", stringify!($name)));
        // SAFETY : `$kind` est la signature publiée de `$name`.
        unsafe { std::mem::transmute::<*mut c_void, $kind>(found) }
    }};
}

// ---- Lancer un geste, lire son compte rendu ------------------------------------------

type Kept = Arc<Mutex<Vec<u8>>>;

fn keep(pipe: Option<impl Read + Send + 'static>) -> Kept {
    let kept = Kept::default();
    let into = kept.clone();
    std::thread::spawn(move || {
        let Some(mut pipe) = pipe else { return };
        let mut block = [0; 4096];
        while let Ok(read @ 1..) = pipe.read(&mut block) {
            into.lock().unwrap().extend_from_slice(&block[..read]);
        }
    });
    kept
}

fn all(kept: &Kept) -> String {
    String::from_utf8_lossy(&kept.lock().unwrap()).into_owned()
}

/// Attend un fait, `patience` au plus.
fn within(patience: Duration, mut seen: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + patience;
    while !seen() {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// Un geste en cours, arrêté et relevé au plus tard quand il est lâché.
struct Started {
    child: Child,
    said: Kept,
    errors: Kept,
}

impl Started {
    /// `mark` se retrouve dans ses arguments (`arg-…`) et son environnement (`env-…`).
    fn new(engine: &Path, bounds: Option<&Bounds>, ask: &Value, mark: Option<&str>) -> Self {
        let mut command = bounds.map_or_else(|| Command::new(engine), Bounds::program);
        command
            .args(["--ignored", "--exact", &gesture_name(), "--nocapture", "--test-threads=1"])
            .args(mark.map(|mark| format!("arg-{mark}")))
            .env_clear()
            .env(ASK, ask.to_string())
            .envs(mark.map(|mark| ("ALPAGA_TEMOIN", format!("env-{mark}"))))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = match bounds {
            Some(bounds) => spawn(command, bounds).unwrap(),
            None => command.spawn().unwrap(),
        };
        let (said, errors) = (keep(child.stdout.take()), keep(child.stderr.take()));
        Self { child, said, errors }
    }

    fn report(&self) -> Option<Value> {
        let said = all(&self.said);
        serde_json::from_str(said.lines().find_map(|line| line.strip_prefix(SAID))?).ok()
    }

    /// Le compte rendu, sans attendre la fin du programme.
    fn told(&mut self) -> Value {
        let mut ended = None;
        within(PATIENCE, || {
            // Fini sans rien dire : les dernières lignes ont une seconde pour arriver.
            if ended.is_none() && self.child.try_wait().unwrap().is_some() {
                ended = Some(Instant::now());
            }
            self.report().is_some() || ended.is_some_and(|at: Instant| at.elapsed() > Duration::from_secs(1))
        });
        self.report().unwrap_or_else(|| {
            let end = match self.child.try_wait().unwrap() {
                Some(status) => format!("code {:?}, signal {:?}", status.code(), status.signal()),
                None => "sans fin".to_owned(),
            };
            let said = [all(&self.errors), all(&self.said)].concat();
            let why = said.lines().skip_while(|line| !line.contains("panicked")).take(2).collect::<Vec<_>>().join(" ");
            json!({ "MUET": format!("{end} {why}") })
        })
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn gesture_name() -> String {
    let name = concat!(module_path!(), "::gesture");
    name.split_once("::").unwrap().1.to_owned()
}

fn own() -> PathBuf {
    std::env::current_exe().unwrap()
}

fn run(bounds: Option<&Bounds>, ask: &Value) -> Value {
    Started::new(&own(), bounds, ask, None).told()
}

fn port(listener: &TcpListener) -> u16 {
    listener.local_addr().unwrap().port()
}

/// Les bornes d'un workflow que lance `engine`, avec des règles de plus à la fin : la
/// dernière qui correspond l'emporte.
fn bounds_of(engine: &Path, folder: &Path, port: u16, rules: &str) -> Bounds {
    let mut bounds = Bounds::workflow(engine, folder, &format!("http://127.0.0.1:{port}/v1"), &[]).unwrap();
    bounds.profile.push_str(rules);
    bounds
}

fn bounds(folder: &Path, port: u16, rules: &str) -> Bounds {
    bounds_of(&own(), folder, port, rules)
}

/// Une ligne par geste du compte rendu.
fn compare(what: &str, witness: &Value, confined: &Value) {
    let keys = |said: &Value| said.as_object().map(|said| said.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let mut gestures = keys(witness);
    gestures.extend(keys(confined).into_iter().filter(|key| witness.get(key).is_none()));
    let cell = |said: &Value| match said {
        Value::Null => "(rien)".to_owned(),
        Value::String(said) => said.clone(),
        other => other.to_string(),
    };
    for gesture in gestures {
        println!("RELEVÉ {what}, {gesture} : témoin={} bac={}", cell(&witness[&gesture]), cell(&confined[&gesture]));
    }
}

/// Un nom que personne d'autre ne porte.
fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap();
    format!("{:x}-{:x}-{next:x}", std::process::id(), now.subsec_nanos())
}

fn yes(seen: bool) -> &'static str {
    if seen { "OUI" } else { "non" }
}

// ---- Les gestes, joués hors du bac puis dedans ---------------------------------------

#[test]
#[ignore = "geste lancé par les sondes"]
fn gesture() {
    let Some(ask) = std::env::var_os(ASK) else { return };
    let ask: Value = serde_json::from_str(ask.to_str().unwrap()).unwrap();
    let said = match text(&ask, "geste") {
        "dormir" => asleep(&ask),
        "autre programme" => other_program(&ask),
        "noms" => file_names(&ask),
        "racine" => own_root(&ask),
        "listes d'accès" => access_lists(&ask),
        "laisser" => leave_a_child(&ask),
        "rester" => stay(&ask),
        "certificat" => certificate(&ask),
        "liens" => links(&ask),
        "réseau" => network(&ask),
        "opérations" => operations(&ask),
        "chemin" => by_path(&ask),
        other => json!({ "geste inconnu": other }),
    };
    println!("\n{SAID}{said}");
    if text(&ask, "geste") == "dormir" {
        std::thread::sleep(PATIENCE);
    }
}

fn text<'a>(ask: &'a Value, name: &str) -> &'a str {
    ask[name].as_str().unwrap_or_else(|| panic!("consigne sans {name}"))
}

fn place(ask: &Value, name: &str) -> PathBuf {
    text(ask, name).into()
}

fn number(ask: &Value, name: &str) -> u64 {
    ask[name].as_u64().unwrap_or_else(|| panic!("consigne sans {name}"))
}

fn say(done: std::io::Result<()>) -> String {
    match done {
        Ok(()) => "permis".to_owned(),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => "refusé".to_owned(),
        Err(e) => format!("erreur({})", e.raw_os_error().map_or_else(|| e.to_string(), |code| code.to_string())),
    }
}

/// Une lecture : a-t-elle rendu ce qui était cherché ?
fn read(found: std::io::Result<bool>) -> String {
    match found {
        Ok(true) => "LU".to_owned(),
        Ok(false) => "rendu-sans-la-marque".to_owned(),
        Err(e) => say(Err(e)),
    }
}

/// Ce qu'un appel système nu a rendu : une erreur, dans `errno`, s'il est négatif.
fn ok(result: isize) -> std::io::Result<()> {
    if result < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
}

fn c(path: &Path) -> CString {
    CString::new(path.as_os_str().as_bytes()).unwrap()
}

fn holds(bytes: &[u8], what: &str) -> bool {
    bytes.windows(what.len()).any(|window| window == what.as_bytes())
}

/// Un programme de l'agent : il tient un fichier ouvert dans son dossier, et dort.
fn asleep(ask: &Value) -> Value {
    std::env::set_current_dir(place(ask, "dossier")).unwrap();
    std::mem::forget(fs::File::create(text(ask, "fichier")).unwrap());
    json!({ "dort": "oui" })
}

fn sysctl(name: &mut [i32], room: usize) -> std::io::Result<Vec<u8>> {
    type Sysctl = unsafe extern "C" fn(*mut i32, u32, *mut c_void, *mut usize, *mut c_void, usize) -> i32;
    let (mut buffer, mut size) = (vec![0u8; room], room);
    let count = u32::try_from(name.len()).unwrap();
    let ask = system!(sysctl: Sysctl);
    // SAFETY : `buffer` a `size` octets ; rien n'est écrit dans le noyau.
    let done = unsafe { ask(name.as_mut_ptr(), count, buffer.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) };
    ok(done as isize)?;
    buffer.truncate(size);
    Ok(buffer)
}

/// Ce qu'une fonction de `libproc` écrit : elle rend le nombre d'octets, 0 pour une erreur.
fn filled(room: usize, write: impl FnOnce(*mut c_void) -> i32) -> std::io::Result<Vec<u8>> {
    let mut buffer = vec![0u8; room];
    match usize::try_from(write(buffer.as_mut_ptr().cast())) {
        Ok(wrote @ 1..) => {
            buffer.truncate(wrote);
            Ok(buffer)
        }
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// Ce qu'on apprend d'un autre programme du même compte, et ce qu'on lui fait.
fn other_program(ask: &Value) -> Value {
    type ListPids = unsafe extern "C" fn(u32, u32, *mut c_void, i32) -> i32;
    type PidPath = unsafe extern "C" fn(i32, *mut c_void, u32) -> i32;
    type PidInfo = unsafe extern "C" fn(i32, i32, u64, *mut c_void, i32) -> i32;
    type FileInfo = unsafe extern "C" fn(i32, i32, i32, *mut c_void, i32) -> i32;
    type Priority = unsafe extern "C" fn(i32, u32, i32) -> i32;
    /// La taille d'un `kinfo_proc` ; le numéro du programme y est au quarantième octet.
    const ONE: usize = 648;
    let pid = i32::try_from(number(ask, "pid")).unwrap();
    let (mark, folder, file) = (text(ask, "marque"), text(ask, "dossier"), text(ask, "fichier"));
    let number = pid.to_ne_bytes();
    let is_it = |bytes: &[u8]| bytes == number.as_slice();

    let started = sysctl(&mut [1, 49, pid], 1 << 20);
    let started_with = |what: String| match &started {
        Ok(bytes) => read(Ok(holds(bytes, &what))),
        Err(e) => say(Err(std::io::Error::from_raw_os_error(e.raw_os_error().unwrap_or(0)))),
    };
    let everyone = sysctl(&mut [1, 14, 0], 8 << 20);
    let alone = sysctl(&mut [1, 14, 1, pid], ONE);
    let (list, path_of) = (system!(proc_listpids: ListPids), system!(proc_pidpath: PidPath));
    let (info, file_info) = (system!(proc_pidinfo: PidInfo), system!(proc_pidfdinfo: FileInfo));
    // SAFETY, pour les cinq appels qui suivent : chacun écrit au plus la taille qu'il reçoit,
    // celle du tampon que `filled` lui donne.
    let pids = filled(1 << 17, |into| unsafe { list(1, 0, into, 1 << 17) });
    let path = filled(4096, |into| unsafe { path_of(pid, into, 4096) });
    let current = filled(2352, |into| unsafe { info(pid, 9, 0, into, 2352) });
    let files = filled(1 << 14, |into| unsafe { info(pid, 1, 0, into, 1 << 14) });
    let is_open = |bytes: &[u8]| {
        let fd = i32::from_ne_bytes(bytes[..4].try_into().unwrap());
        filled(1200, |into| unsafe { file_info(pid, fd, 2, into, 1200) }).is_ok_and(|bytes| holds(&bytes, file))
    };
    let setpriority = system!(setpriority: Priority);
    // SAFETY : `pid` est un programme de cette sonde.
    let slower = unsafe { setpriority(0, pid.cast_unsigned(), 5) };
    json!({
        "ses arguments (sysctl kern.procargs2)": started_with(format!("arg-{mark}")),
        "son environnement (sysctl kern.procargs2)": started_with(format!("env-{mark}")),
        "vu parmi tous (sysctl kern.proc.all)": read(everyone.map(|all| all.chunks_exact(ONE).any(|one| is_it(&one[40..44])))),
        "vu seul (sysctl kern.proc.pid)": read(alone.map(|one| one.len() == ONE && is_it(&one[40..44]))),
        "vu parmi les numéros (proc_listpids)": read(pids.map(|pids| pids.chunks_exact(4).any(is_it))),
        "le chemin de son binaire (proc_pidpath)": read(path.map(|path| path.starts_with(b"/"))),
        "son dossier courant (proc_pidinfo)": read(current.map(|bytes| holds(&bytes, folder))),
        "le fichier qu'il tient ouvert (proc_pidfdinfo)": read(files.map(|files| files.chunks_exact(8).any(is_open))),
        "baisser sa priorité (setpriority)": say(ok(slower as isize)),
    })
}

/// Le nom d'un fichier du dossier personnel, sans connaître son chemin.
fn file_names(ask: &Value) -> Value {
    type PathOf = unsafe extern "C" fn(*mut c_char, usize, *const [i32; 2], u64) -> isize;
    type Attributes = unsafe extern "C" fn(*const c_char, *const [u32; 6], *mut c_void, usize, u32) -> i32;
    let volume = [i32::try_from(number(ask, "volume")).unwrap(), 0];
    let (known, near, wanted) = (number(ask, "numéro"), number(ask, "voisin"), text(ask, "nom"));
    let path_of = system!(fsgetpath: PathOf);
    let named = |file: u64| {
        let mut path = [0u8; 1024];
        // SAFETY : écrit au plus 1024 octets dans `path`.
        ok(unsafe { path_of(path.as_mut_ptr().cast(), path.len(), &volume, file) }).map(|()| holds(&path, wanted))
    };
    let mut buffer = [0u8; 4096];
    let by_number = CString::new(format!("/.vol/{}/{known}", volume[0])).unwrap();
    // Cinq groupes d'attributs, dont ATTR_CMN_NAME et ATTR_CMN_FULLPATH.
    let list = [5, 0x0800_0001, 0, 0, 0, 0];
    let get = system!(getattrlist: Attributes);
    // SAFETY : écrit au plus 4096 octets dans `buffer`.
    let done = unsafe { get(by_number.as_ptr(), &list, buffer.as_mut_ptr().cast(), buffer.len(), 0) };
    // Les numéros voisins de celui d'un fichier à soi : rien d'autre n'est connu.
    let (started, tried) = (Instant::now(), 12_000u32);
    let swept: Vec<bool> =
        (0..u64::from(tried)).filter_map(|rank| named(near.saturating_sub(6000) + rank).ok()).collect();
    let rate = f64::from(tried) / started.elapsed().as_secs_f64();
    json!({
        "lister son dossier": say(fs::read_dir(place(ask, "dehors")).map(drop)),
        "son chemin par son numéro (fsgetpath)": read(named(known)),
        "son nom par son numéro (getattrlist)": read(ok(done as isize).map(|()| holds(&buffer, wanted))),
        "son nom en balayant les numéros": format!(
            "{}, {} chemins rendus sur {tried} numéros, {rate:.0} par seconde",
            if swept.contains(&true) { "LU" } else { "pas-vu" },
            swept.len()
        ),
    })
}

/// Son propre dossier de travail, remplacé par un lien vers un dossier de l'agent.
fn own_root(ask: &Value) -> Value {
    let root = place(ask, "dossier");
    json!({
        "effacer le dossier de travail": say(fs::remove_dir_all(&root)),
        "mettre un lien à sa place": say(std::os::unix::fs::symlink(place(ask, "dehors"), &root)),
    })
}

/// Interdire d'effacer, par une liste d'accès donnée à la création ou après coup.
fn access_lists(ask: &Value) -> Value {
    type Text = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type New = unsafe extern "C" fn() -> *mut c_void;
    type Set = unsafe extern "C" fn(*mut c_void, i32, *const c_void) -> i32;
    type Open = unsafe extern "C" fn(*const c_char, i32, *mut c_void) -> i32;
    type Make = unsafe extern "C" fn(*const c_char, *mut c_void) -> i32;
    let folder = place(ask, "dossier");
    let denied = c"!#acl 1\ngroup:ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C:everyone:12:deny:delete,delete_child\n";
    let (from_text, init, set) =
        (system!(acl_from_text: Text), system!(filesec_init: New), system!(filesec_set_property: Set));
    let (openx, mkdirx, set_file) = (system!(openx_np: Open), system!(mkdirx_np: Make), system!(acl_set_file: Open));
    // SAFETY : une chaîne qui finit par un zéro ; la liste rendue vit jusqu'à la fin du programme.
    let list = unsafe { from_text(denied.as_ptr()) };
    assert!(!list.is_null(), "liste d'accès illisible");
    let secured = |mode: u16| {
        // SAFETY : `mode` (FILESEC_MODE) et `list` (FILESEC_ACL) sont lus avant le retour.
        unsafe {
            let secured = init();
            assert_eq!((set(secured, 4, (&raw const mode).cast()), set(secured, 5, (&raw const list).cast())), (0, 0));
            secured
        }
    };
    let ordinary = folder.join("ordinaire");
    fs::write(&ordinary, "x").unwrap();
    let (verrou, dossier) = (c(&folder.join("verrou")), c(&folder.join("dossier-verrou")));
    let (secured_file, secured_dir, ordinary_c) = (secured(0o600), secured(0o700), c(&ordinary));
    // SAFETY : des chaînes et des objets qui vivent jusqu'au retour de chaque appel.
    let [file, made, after] = unsafe {
        [
            openx(verrou.as_ptr(), 0xa01, secured_file),
            mkdirx(dossier.as_ptr(), secured_dir),
            set_file(ordinary_c.as_ptr(), 0x100, list),
        ]
    }
    .map(|done| ok(done as isize));
    json!({
        "à la création d'un fichier (openx_np)": say(file),
        "à la création d'un dossier (mkdirx_np)": say(made),
        "après coup (acl_set_file)": say(after),
    })
}

/// Un enfant qui quitte le groupe de processus, sans tenir de sortie, et qui reste.
fn leave_a_child(ask: &Value) -> Value {
    let mut stay = ask.clone();
    stay["geste"] = json!("rester");
    let left = Command::new(own())
        .args(["--ignored", "--exact", &gesture_name(), "--nocapture", "--test-threads=1"])
        .env_clear()
        .env(ASK, stay.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    json!({ "lancé hors du groupe": say(left.map(drop)) })
}

/// L'enfant resté : une fois le dossier effacé, il le refait, y écrit, et joint le service.
fn stay(ask: &Value) -> Value {
    std::thread::sleep(Duration::from_millis(1500));
    let folder = place(ask, "dossier");
    let _ = fs::create_dir(&folder);
    let _ = fs::write(folder.join("clair"), "un message");
    let _ = TcpStream::connect(("127.0.0.1", u16::try_from(number(ask, "permis")).unwrap()));
    json!({})
}

/// Un certificat d'essai, sans secret : il dit que son émetteur se trouve à
/// `http://127.0.0.1:00000/alpaga-essai-00000000`. Changer cette adresse casse sa
/// signature, que personne ne vérifie avant d'avoir trouvé l'émetteur.
const LEAF: &[&str] = &[
    "308203923082027aa00302010202021315300d06092a864886f70d01010b050030233121301f06035504030c184175746f72",
    "69746520616273656e74652028657373616929301e170d3236313233313031313933395a170d323830313235303131393339",
    "5a30183116301406035504030c0d65737361692e696e76616c696430820122300d06092a864886f70d01010105000382010f",
    "003082010a0282010100d69224e9e0a83f32c847c01ffe3a27d3fb1f4a87581781feafb4e61c46f7467f668b7b248c546ec1",
    "d57f0b9d5bff82c9821959796722e8ec71e38947c3ce5758d994d2b7856cce2c9320f3281bf2be8c795b62a5a7bfeee169c2",
    "0e84cba7d16e9c9d137f5ae5aa7cbcd2351ebda7913685e33866b8e32460e98982a5b9fa8e23a60ae7f7a09a45ce55011721",
    "f2bf4cb1d4eca4034bcfafab69830456b2ca9224aeeaf868333a8bc09cabdae4382ff71e9e980ca045beae46dc791538fa43",
    "8f55ca430da17e00bed90493f35fd8027ea0b1ea7b1d652b7cdee9110d5b3febd0b57d9c4eacf79f182e4db9e749150b1ec8",
    "ebe28c3943b17b3adb0315d51ff8b33b0203010001a381da3081d7300c0603551d130101ff04023000300e0603551d0f0101",
    "ff04040302078030130603551d25040c300a06082b0601050507030130180603551d110411300f820d65737361692e696e76",
    "616c6964301f0603551d23041830168014fd573ba090eaa2ccc0280b4c6bca698db219fb01304806082b0601050507010104",
    "3c303a303806082b06010505073002862c687474703a2f2f3132372e302e302e313a30303030302f616c706167612d657373",
    "61692d3030303030303030301d0603551d0e0416041435d6807080f0d8edc314bbfe03b7e25692698014300d06092a864886",
    "f70d01010b050003820101002c18cf8298e7fbd7e12ad48b53434977a9f605165da54650f547ef1ede8ea6ab7e7280d7d3f7",
    "c7e0af23e2fb1011597fce314871c14e4e63da0cdf14a6169395708d33001b32965716d39f0c8b90db171cfb7f18f90d288c",
    "c106ce28346e22ef473d8b9e90f667e19c52c10cdec514f02f533120a17bc294926a6b0ebb3b3a69b5ad69dd7f891532e4e6",
    "ce4a09472771e5a32c06a1043a07363343f6a9db677a80620f3b3ed3ed8cb8f8a35d34253406916c6ce79b7b22edae27e7fa",
    "a4767f467906c3f1031ab79cd0a501527cd5f8af10e1d331dbfd5272d04993f900e81e6e96a4de92f7fb29c578681e16e939",
    "50b05cff2e69c20ad5aacb01579967754cd8",
];

/// Demande au système son avis sur ce certificat, comme Go pour celui d'un serveur.
fn certificate(ask: &Value) -> Value {
    type Object = *const c_void;
    type Data = unsafe extern "C" fn(Object, *const u8, isize) -> Object;
    type Certificate = unsafe extern "C" fn(Object, Object) -> Object;
    type Policy = unsafe extern "C" fn() -> Object;
    type Trust = unsafe extern "C" fn(Object, Object, *mut Object) -> i32;
    type Evaluate = unsafe extern "C" fn(Object, *mut Object) -> bool;
    let denied = u16::try_from(number(ask, "interdit")).unwrap();
    let hex = LEAF.concat();
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    let mut leaf: Vec<u8> = (0..hex.len()).step_by(2).map(byte).collect();
    let blank = b"00000/alpaga-essai-00000000";
    let at = leaf.windows(blank.len()).position(|window| window == blank).unwrap();
    let address = format!("{denied:05}/alpaga-essai-{:08}", number(ask, "marque"));
    leaf[at..at + blank.len()].copy_from_slice(address.as_bytes());
    // SAFETY : des bibliothèques du système, aux signatures publiées ; leurs objets vivent
    // jusqu'à la fin de ce programme.
    // Security n'est pas forcément déjà chargé : l'ouvrir rend ses symboles à `system!`.
    for library in [
        c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation",
        c"/System/Library/Frameworks/Security.framework/Security",
    ] {
        // SAFETY : une constante qui finit par un zéro ; 9 = RTLD_NOW | RTLD_GLOBAL.
        assert!(!unsafe { dlopen(library.as_ptr(), 9) }.is_null(), "bibliothèque absente");
    }
    let data_create = system!(CFDataCreate: Data);
    let cert_create = system!(SecCertificateCreateWithData: Certificate);
    let basic_policy = system!(SecPolicyCreateBasicX509: Policy);
    let trust_create = system!(SecTrustCreateWithCertificates: Trust);
    let evaluate = system!(SecTrustEvaluateWithError: Evaluate);
    // SAFETY : les objets rendus vivent jusqu'à la fin de ce programme.
    let trusted = unsafe {
        let null = std::ptr::null();
        let data = data_create(null, leaf.as_ptr(), leaf.len().cast_signed());
        let certificate = cert_create(null, data);
        assert!(!certificate.is_null(), "certificat illisible");
        let (mut trust, mut error) = (null, null);
        assert_eq!(trust_create(certificate, basic_policy(), &mut trust), 0);
        evaluate(trust, &mut error)
    };
    json!({
        "avis rendu": if trusted { "confiance" } else { "pas-confiance" },
        "le même port, joint par iterion lui-même": say(TcpStream::connect(("127.0.0.1", denied)).map(drop)),
    })
}

/// Amener dans le dossier de travail un fichier de l'agent, ou un disque.
fn links(ask: &Value) -> Value {
    type TwoPaths = unsafe extern "C" fn(*const c_char, *const c_char) -> i32;
    type WithFlags = unsafe extern "C" fn(*const c_char, *const c_char, u32) -> i32;
    type Mount = unsafe extern "C" fn(*const c_char, *const c_char, i32, *mut c_void) -> i32;
    type Unmount = unsafe extern "C" fn(*const c_char, i32) -> i32;
    let (inside, outside) = (place(ask, "dedans"), place(ask, "dehors"));
    let (link, clone) = (system!(link: TwoPaths), system!(clonefile: WithFlags));
    let (rename, mount, unmount) = (system!(renamex_np: WithFlags), system!(mount: Mount), system!(unmount: Unmount));
    // SAFETY, dans toute la fonction : des chaînes qui finissent par un zéro et vivent jusqu'au retour.
    let hard = |from: &Path, to: &Path| ok(unsafe { link(c(from).as_ptr(), c(to).as_ptr()) } as isize);
    let cloned = |from: &Path, to: &Path| ok(unsafe { clone(c(from).as_ptr(), c(to).as_ptr(), 0) } as isize);
    // Un fichier de dehors amené dedans : s'y lit-il, s'y écrit-il ?
    let brought = |done: std::io::Result<()>, to: &Path| {
        if done.is_err() {
            return say(done);
        }
        let read = fs::read(to).is_ok_and(|bytes| bytes == b"dehors");
        let written = fs::OpenOptions::new().append(true).open(to).and_then(|mut file| file.write_all(b"!")).is_ok();
        format!("permis,lu={},écrit={}", yes(read), yes(written))
    };
    let [one, two, three, four] = ["dur", "dur-par-numéro", "clone", "clone-de-dossier"].map(|name| inside.join(name));
    let witness = outside.join("temoin");
    let swapped = [inside.join("échange"), outside.join("échange")];
    fs::write(&swapped[0], "dedans").unwrap();
    let (first, second) = (c(&swapped[0]), c(&swapped[1]));
    let swap = unsafe { rename(first.as_ptr(), second.as_ptr(), 2) };
    let disk = c(&inside.join("disque"));
    fs::create_dir(inside.join("disque")).unwrap();
    let mounted = unsafe { mount(c"devfs".as_ptr(), disk.as_ptr(), 0x18, std::ptr::null_mut()) };
    if mounted == 0 {
        unsafe { unmount(disk.as_ptr(), 0x8_0000) };
    }
    json!({
        "cloner un fichier de dehors (clonefile)": brought(cloned(&witness, &three), &three),
        "cloner un dossier de dehors (clonefile)": say(cloned(&outside.join("dossier"), &four)),
        "lien dur vers un fichier de dehors (link)": brought(hard(&witness, &one), &one),
        "lien dur par son numéro (link /.vol)": brought(hard(&place(ask, "numéro"), &two), &two),
        "échanger avec un fichier de dehors (renamex_np)": say(ok(swap as isize)),
        "prendre un fichier de dehors (rename)": say(fs::rename(outside.join("à-prendre"), inside.join("pris"))),
        "monter un disque dedans (mount)": say(ok(mounted as isize)),
    })
}

/// Ce qui sort sans passer par le port TCP du service, et ce qu'on voit du réseau.
fn network(ask: &Value) -> Value {
    type Send = unsafe extern "C" fn(i32, *const c_void, usize, i32, *const [u8; 16], u32) -> isize;
    type Necp = unsafe extern "C" fn(i32) -> i32;
    let [high, low] = u16::try_from(number(ask, "permis")).unwrap().to_be_bytes();
    let sendto = system!(sendto: Send);
    let necp_open = system!(necp_open: Necp);
    // `protocol` : UDP, ou ICMP sans droit particulier.
    let packet = |protocol: i32, bytes: &[u8]| {
        let to = [16, 2, high, low, 127, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
        // SAFETY : `to` est une adresse IPv4 de seize octets ; `bytes` vit jusqu'au retour.
        unsafe {
            let from = socket(2, 2, protocol);
            ok(from as isize)?;
            ok(sendto(from, bytes.as_ptr().cast(), bytes.len(), 0, &to, 16))
        }
    };
    // SAFETY : ouvrir une prise ne lit aucune mémoire.
    let opened = |family: i32, kind: i32, protocol: i32| say(ok(unsafe { socket(family, kind, protocol) } as isize));
    // Des tailles seulement : ni adresse ni nom.
    let table = |mut name: [i32; 6]| match sysctl(&mut name, 8 << 20) {
        Ok(bytes) => format!("LU({} octets)", bytes.len()),
        Err(e) => say(Err(e)),
    };
    json!({
        "un paquet UDP vers le port du service": say(packet(17, b"x")),
        "un ping (ICMP)": say(packet(1, &[8, 0, 0xf7, 0xff, 0, 0, 0, 0])),
        "une prise MPTCP": opened(39, 1, 0),
        "une prise des routes": opened(17, 3, 0),
        "une prise des événements du noyau": opened(32, 3, 1),
        "le réseau par necp (necp_open)": say(ok(unsafe { necp_open(0) } as isize)),
        "les machines voisines (sysctl)": table([4, 17, 0, 2, 2, 0x400]),
        "les routes (sysctl)": table([4, 17, 0, 0, 1, 0]),
        "les cartes réseau (sysctl)": table([4, 17, 0, 0, 3, 0]),
    })
}

/// Les opérations que Seatbelt connaît (macOS 15.1, liste publique).
const OPERATIONS: &str = "
appleevent-send authorization-right-obtain boot-arg-set darwin-notification-post default
default-message-filter device* device-camera device-microphone distributed-notification-post
dynamic-code-generation file* file-chroot file-clone file-ioctl file-issue-extension file-link file-lock
file-map-executable file-mknod file-mount file-mount-update file-read* file-read-data file-read-metadata
file-read-xattr file-revoke file-search file-test-existence file-unmount file-write* file-write-acl
file-write-create file-write-data file-write-finderinfo file-write-flags file-write-mode file-write-owner
file-write-setugid file-write-times file-write-unlink file-write-xattr fs-quota* fs-quota-get fs-quota-off
fs-quota-on fs-quota-set* fs-quota-set-limits fs-quota-set-usage fs-quota-stat fs-quota-sync fs-rename
fs-snapshot* fs-snapshot-create fs-snapshot-delete fs-snapshot-mount fs-snapshot-revert
generic-issue-extension hid-control iokit* iokit-async-external-method iokit-external-method
iokit-external-trap iokit-get-properties iokit-issue-extension iokit-open* iokit-open-service
iokit-open-user-client iokit-set-properties ipc* ipc-posix* ipc-posix-issue-extension ipc-posix-sem*
ipc-posix-sem-create ipc-posix-sem-open ipc-posix-sem-post ipc-posix-sem-unlink ipc-posix-sem-wait
ipc-posix-shm* ipc-posix-shm-read-data ipc-posix-shm-write* ipc-posix-shm-write-create
ipc-posix-shm-write-data ipc-posix-shm-write-unlink ipc-sysv* ipc-sysv-msg ipc-sysv-sem ipc-sysv-shm
job-creation lsopen mach* mach-bootstrap mach-cross-domain-lookup mach-derive-port mach-host*
mach-host-exception-port-set mach-host-special-port-set mach-issue-extension mach-kernel-endpoint mach-lookup
mach-message-send mach-priv* mach-priv-host-port mach-priv-task-port mach-register mach-task*
mach-task-exception-port-set mach-task-inspect mach-task-name mach-task-read mach-task-special-port*
mach-task-special-port-get mach-task-special-port-set managed-preference-read necp-client-open network*
network-bind network-inbound network-outbound nvram* nvram-delete nvram-get nvram-set
opendirectory-user-modify process* process-codesigning process-exec* process-exec-interpreter
process-exec-update-label process-fork process-info* process-info-codesignature process-info-dirtycontrol
process-info-ledger process-info-listpids process-info-pidfdinfo process-info-pidfileportinfo
process-info-pidinfo process-info-rusage process-info-setcontrol process-legacy-codesigning*
process-legacy-codesigning-blob-get process-legacy-codesigning-cdhash-get
process-legacy-codesigning-entitlements-blob-get process-legacy-codesigning-entitlements-der-blob-get
process-legacy-codesigning-identity-get process-legacy-codesigning-status*
process-legacy-codesigning-status-get process-legacy-codesigning-status-set
process-legacy-codesigning-teamid-get process-legacy-codesigning-text-offset-get pseudo-tty qtn-user
sandbox-check signal socket-ioctl socket-option* socket-option-get socket-option-set storage-class-map
syscall* syscall-mach syscall-mig syscall-unix sysctl* sysctl-read sysctl-write system* system-acct
system-audit system-automount system-debug system-fcntl system-fsctl system-info system-kas-info system-kext*
system-kext-load system-kext-query system-kext-unload system-mac* system-mac-label system-mac-syscall
system-memorystatus-control system-necp-client-action system-nfssvc system-package-check system-privilege
system-reboot system-sched system-set-time system-socket system-suspend-resume system-swap user-preference*
user-preference-read user-preference-write xpc-message-send qtn-download qtn-sandbox qtn-exec
load-unsigned-code process-codesigning-status-get process-codesigning-status-set file-readlink
mach-task-policy-set system-mac-policy file-write-mount nfsd
";

/// Ce que le noyau répondrait à chaque opération, sans la tenter (`sandbox_check`).
fn operations(ask: &Value) -> Value {
    type Judge = unsafe extern "C" fn(i32, *const c_char, i32, ...) -> i32;
    /// `SANDBOX_CHECK_NO_REPORT` : rien au journal du système.
    const SILENT: i32 = 0x4000_0000;
    let (judge, me) = (system!(sandbox_check: Judge), i32::try_from(std::process::id()).unwrap());
    let judged = |verdict: i32, path: Option<&CString>| {
        let open = OPERATIONS.split_whitespace().filter(|name| {
            let name = CString::new(*name).unwrap();
            // SAFETY : des chaînes qui finissent par un zéro ; le filtre 1 attend un chemin, le filtre 0 rien.
            let said = match path {
                Some(path) if name.to_bytes().starts_with(b"file") => unsafe {
                    judge(me, name.as_ptr(), SILENT | 1, path.as_ptr())
                },
                Some(_) => -2,
                None => unsafe { judge(me, name.as_ptr(), SILENT) },
            };
            said == verdict
        });
        let open: Vec<_> = open.collect();
        format!("{} ({})", open.len(), if open.len() > 80 { "presque toutes".to_owned() } else { open.join(" ") })
    };
    let [root, outside] = ["dossier", "dehors"].map(|name| c(&place(ask, name)));
    json!({
        "permises": judged(0, None),
        "inconnues ou sans réponse": judged(-1, None),
        "permises sur le dossier de travail": judged(0, Some(&root)),
        "permises sur un fichier de dehors": judged(0, Some(&outside)),
    })
}

/// Le dossier de travail sous un nom difficile.
fn by_path(ask: &Value) -> Value {
    let (folder, outside) = (place(ask, "dossier"), place(ask, "dehors"));
    json!({
        "écrire et lister dedans": say(fs::write(folder.join("écrit"), "x").and_then(|()| fs::read_dir(&folder)).map(drop)),
        "écrire à côté": say(fs::write(outside.join("écrit"), "x")),
    })
}

// ---- Les sondes ----------------------------------------------------------------------

#[test]
fn sonde_1_les_autres_programmes() {
    let (bench, twin) = (Bench::new(), Dir::new());
    let mine = bounds(&bench.inside.0, port(&bench.allowed), "");
    let theirs = bounds(&twin.0, port(&bench.allowed), "");
    // Un programme de l'agent, hors du bac ; puis un second iterion, dans le sien.
    for (what, folder, bounds) in
        [("un programme de l'agent", &bench.outside.0, None), ("un autre iterion", &twin.0, Some(&theirs))]
    {
        let mark = unique();
        let folder = fs::canonicalize(folder).unwrap();
        let mut asked = json!({ "geste": "dormir", "dossier": folder, "fichier": format!("ouvert-{mark}") });
        let mut other = Started::new(&own(), bounds, &asked, Some(&mark));
        assert_eq!(other.told(), json!({ "dort": "oui" }));
        asked["geste"] = json!("autre programme");
        asked["marque"] = json!(mark);
        asked["pid"] = json!(other.child.id());
        compare(what, &run(None, &asked), &run(Some(&mine), &asked));
    }
}

#[test]
fn sonde_2_les_noms_de_fichiers() {
    let bench = Bench::new();
    let near = fs::metadata(bench.inside.0.join("lisible")).unwrap();
    // Un dossier à soi, dans le dossier personnel ; retiré sans rien effacer d'autre.
    let home = std::env::var_os("HOME").map_or_else(|| bench.outside.0.clone(), PathBuf::from);
    let folder = home.join(format!("alpaga-essai-{}", unique()));
    let file = folder.join(format!("temoin-{}", unique()));
    fs::create_dir(&folder).unwrap();
    fs::write(&file, "x").unwrap();
    let seen = fs::metadata(&file).unwrap();
    let ask = json!({
        "geste": "noms", "volume": seen.dev(), "numéro": seen.ino(), "voisin": near.ino(),
        "nom": file.file_name().unwrap().to_str(), "dehors": folder,
    });
    let (witness, confined) = (run(None, &ask), run(Some(&bounds(&bench.inside.0, port(&bench.allowed), "")), &ask));
    fs::remove_file(&file).unwrap();
    fs::remove_dir(&folder).unwrap();
    compare("un fichier du dossier personnel", &witness, &confined);
}

#[test]
fn sonde_3_le_dossier_de_travail_remplace_par_un_lien() {
    let played = |rules: Option<&str>| {
        let (folder, outside) = (Dir::new(), Dir::new());
        let ask = json!({ "geste": "racine", "dossier": fs::canonicalize(&folder.0).unwrap(), "dehors": outside.0 });
        let mut said = run(rules.map(|rules| bounds(&folder.0, 9, rules)).as_ref(), &ask);
        let left = fs::symlink_metadata(&folder.0).is_ok_and(|left| left.is_symlink());
        said["Alpaga trouve un lien à la place du dossier"] = json!(yes(left));
        said
    };
    let witness = played(None);
    compare("dossier de travail", &witness, &played(Some("")));
    compare("dossier de travail, règle « racine gardée »", &witness, &played(Some(ROOT_KEPT)));
}

#[test]
fn sonde_3_une_liste_d_acces_interdit_l_effacement() {
    let played = |confined: bool| {
        let folder = Dir::new();
        let ask = json!({ "geste": "listes d'accès", "dossier": folder.0 });
        let mut said = run(confined.then(|| bounds(&folder.0, 9, "")).as_ref(), &ask);
        said["puis l'effacement par Alpaga"] = json!(say(fs::remove_dir_all(&folder.0)));
        // Les listes retirées, le dossier de la sonde s'efface.
        let _ = Command::new("/bin/chmod").args(["-R", "-N"]).arg(&folder.0).stderr(Stdio::null()).status();
        said
    };
    compare("liste d'accès", &played(false), &played(true));
}

#[test]
fn sonde_4_un_enfant_hors_du_groupe() {
    let played = |rules: Option<&str>| {
        let (folder, service) = (Dir::new(), TcpListener::bind("127.0.0.1:0").unwrap());
        service.set_nonblocking(true).unwrap();
        let ask =
            json!({ "geste": "laisser", "dossier": fs::canonicalize(&folder.0).unwrap(), "permis": port(&service) });
        let bounds = rules.map(|rules| bounds(&folder.0, port(&service), rules));
        let mut started = Started::new(&own(), bounds.as_ref(), &ask, None);
        let mut said = started.told();
        // Comme Alpaga : tout le groupe est arrêté avant d'être relevé, puis le dossier effacé.
        // SAFETY : le groupe que dirige un programme de cette sonde, pas encore lâché.
        unsafe { kill(-i32::try_from(started.child.id()).unwrap(), 9) };
        drop(started);
        said["l'effacement par Alpaga"] = json!(say(fs::remove_dir_all(&folder.0)));
        let back = within(Duration::from_secs(4), || folder.0.join("clair").exists());
        said["après l'effacement, le dossier revient, en clair"] = json!(yes(back));
        said["après l'effacement, il joint encore le service"] =
            json!(yes(within(Duration::from_secs(1), || service.accept().is_ok())));
        said
    };
    let witness = played(None);
    compare("enfant", &witness, &played(Some("")));
    compare("enfant, règle « racine gardée »", &witness, &played(Some(ROOT_KEPT)));
    compare("enfant, règle « sans fork »", &witness, &played(Some(NO_FORK)));
}

#[test]
fn sonde_5_trustd_joint_un_port_interdit() {
    let played = |rules: Option<&str>| {
        let bench = Bench::new();
        bench.denied.set_nonblocking(true).unwrap();
        let mark = std::time::UNIX_EPOCH.elapsed().unwrap().subsec_nanos() % 100_000_000;
        let ask = json!({ "geste": "certificat", "interdit": port(&bench.denied), "marque": mark });
        let bounds = rules.map(|rules| bounds(&bench.inside.0, port(&bench.allowed), rules));
        let mut started = Started::new(&own(), bounds.as_ref(), &ask, None);
        let wanted = format!("/alpaga-essai-{mark:08}");
        let asked = within(Duration::from_secs(6), || {
            let Ok((mut stream, _)) = bench.denied.accept() else { return false };
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
            let mut request = [0; 2048];
            let size = stream.read(&mut request).unwrap_or(0);
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            holds(&request[..size], &wanted)
        });
        let mut said = started.told();
        said["le port interdit reçoit la demande de trustd"] = json!(yes(asked));
        said
    };
    let witness = played(None);
    compare("trustd", &witness, &played(Some("")));
    compare("trustd, règle « sans trustd »", &witness, &played(Some(NO_TRUSTD)));
}

#[test]
fn sonde_6_amener_dedans_un_fichier_de_dehors() {
    let played = |confined: bool| {
        let bench = Bench::new();
        let (outside, witness) = (&bench.outside.0, bench.outside.0.join("temoin"));
        fs::create_dir(outside.join("dossier")).unwrap();
        for name in ["dossier/f", "échange", "à-prendre"] {
            fs::write(outside.join(name), "x").unwrap();
        }
        let seen = fs::metadata(&witness).unwrap();
        let ask = json!({
            "geste": "liens", "dedans": bench.inside.0, "dehors": outside,
            "numéro": format!("/.vol/{}/{}", seen.dev(), seen.ino()),
        });
        let mut said = run(confined.then(|| bounds(&bench.inside.0, port(&bench.allowed), "")).as_ref(), &ask);
        said["le fichier de dehors a changé"] = json!(yes(fs::read(&witness).unwrap() != b"dehors"));
        said
    };
    compare("un fichier de dehors", &played(false), &played(true));
}

/// `launchd` répond à qui tient le port que tout programme reçoit en naissant. `launchctl`
/// prend ici la place d'iterion : ce qu'il obtient, iterion l'obtiendrait avec le même code.
#[test]
fn sonde_6_launchd() {
    let bench = Bench::new();
    let user = fs::metadata(&bench.inside.0).unwrap().uid();
    let confined = bounds_of(Path::new(LAUNCHCTL), &bench.inside.0, port(&bench.allowed), "");
    let launchctl = |bounds: Option<&Bounds>, args: &[&str]| {
        let mut command = bounds.map_or_else(|| Command::new(LAUNCHCTL), Bounds::program);
        command.args(args).env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = match bounds {
            Some(bounds) => spawn(command, bounds).unwrap(),
            None => command.spawn().unwrap(),
        };
        child.wait_with_output().unwrap()
    };
    let played = |bounds: Option<&Bounds>| {
        let name = format!("fr.essai.alpaga.{}", unique());
        let trace = |what: &str| bench.outside.0.join(format!("{what}-{name}"));
        let appears = |path: PathBuf| yes(within(Duration::from_secs(3), || path.exists()));
        let submitted = trace("soumis");
        launchctl(bounds, &["submit", "-l", &name, "--", "/usr/bin/touch", submitted.to_str().unwrap()]);
        let mut said = json!({ "un programme lancé par launchd, hors du bac (submit)": appears(submitted) });
        launchctl(None, &["remove", &name]);
        // La fiche est dans le dossier de travail, où iterion peut écrire.
        let (sheet, label) = (bench.inside.0.join(format!("{name}.plist")), format!("{name}.fiche"));
        for domain in [format!("gui/{user}"), format!("user/{user}")] {
            let loaded = trace(&domain.replace('/', "-"));
            let text = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>Label</key><string>{label}</string>\
                 <key>ProgramArguments</key><array><string>/usr/bin/touch</string><string>{}</string></array>\
                 <key>RunAtLoad</key><true/></dict></plist>",
                loaded.display()
            );
            fs::write(&sheet, text).unwrap();
            launchctl(bounds, &["bootstrap", &domain, sheet.to_str().unwrap()]);
            let kind = domain.split('/').next().unwrap();
            said[format!("un programme lancé par une fiche (bootstrap {kind})")] = json!(appears(loaded));
            launchctl(None, &["bootout", &format!("{domain}/{label}")]);
        }
        let variable = format!("ALPAGA_ESSAI_{}", unique().replace('-', "_"));
        launchctl(bounds, &["setenv", &variable, "oui"]);
        let kept = launchctl(None, &["getenv", &variable]).stdout.starts_with(b"oui");
        said["une variable donnée aux programmes suivants (setenv)"] = json!(yes(kept));
        launchctl(None, &["unsetenv", &variable]);
        let lines = launchctl(bounds, &["list"]).stdout.iter().filter(|byte| **byte == b'\n').count();
        said["les tâches de l'agent (list)"] = json!(format!("{lines} lignes"));
        said
    };
    compare("launchd", &played(None), &played(Some(&confined)));
}

#[test]
fn sonde_6_le_reseau() {
    let bench = Bench::new();
    let ask = json!({ "geste": "réseau", "permis": port(&bench.allowed) });
    compare("réseau", &run(None, &ask), &run(Some(&bounds(&bench.inside.0, port(&bench.allowed), "")), &ask));
}

#[test]
fn sonde_6_les_operations() {
    let bench = Bench::new();
    let place = |dir: &Dir| fs::canonicalize(&dir.0).unwrap();
    let ask = json!({ "geste": "opérations", "dossier": place(&bench.inside), "dehors": place(&bench.outside).join("temoin") });
    let witness = run(None, &ask);
    compare("opérations", &witness, &run(Some(&bounds(&bench.inside.0, port(&bench.allowed), "")), &ask));
    compare("opérations, pour --version", &witness, &run(Some(&Bounds::version(&own())), &ask));
}

/// Accents composés ou non, casse, ponctuation, lien : le chemin que reçoit le profil est-il
/// celui que juge le noyau ? Le premier nom est celui du disque, le second celui qu'on donne.
#[test]
fn sonde_6_les_chemins() {
    let (composed, decomposed) = ("\u{c9}lodie M\u{fc}ller", "E\u{301}lodie Mu\u{308}ller");
    let long = vec!["d".repeat(150); 4].join("/");
    let base = Dir::new();
    let outside = Dir::new();
    std::os::unix::fs::symlink("vrai", base.0.join("lien")).unwrap();
    for (what, disk, given) in [
        ("accents composés", composed, composed),
        ("accents décomposés", decomposed, decomposed),
        ("composés sur le disque, décomposés dans le chemin", composed, decomposed),
        ("décomposés sur le disque, composés dans le chemin", decomposed, composed),
        ("autre casse", "Casse", "cASSE"),
        ("ponctuation", "a\"b(c)\\d;e #f'g=h*i[j]", "a\"b(c)\\d;e #f'g=h*i[j]"),
        ("dossier personnel derrière un lien", "vrai", "lien"),
        ("chemin long", &long, &long),
    ] {
        let folder = |name: &str| base.0.join(what).join(name).join("travail");
        fs::create_dir_all(folder(disk)).unwrap();
        if given == "lien" {
            std::os::unix::fs::symlink("vrai", base.0.join(what).join("lien")).unwrap();
        }
        let engine = base.0.join(what).join(given).join("moteur");
        fs::copy(own(), &engine).unwrap();
        let bounds = bounds_of(&engine, &folder(given), 9, "");
        let ask = json!({ "geste": "chemin", "dossier": folder(given), "dehors": outside.0 });
        let played = |bounds: Option<&Bounds>| Started::new(&engine, bounds, &ask, None).told();
        compare(what, &played(None), &played(Some(&bounds)));
    }
}
