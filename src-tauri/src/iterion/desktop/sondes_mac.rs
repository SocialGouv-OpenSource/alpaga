//! Sondes du second tour (mac2), sous `confine::tests` du Mac. À jouer une à une :
//! `cargo test --lib -- sondes:: --nocapture --test-threads=1`.
//!
//! Chaque geste se joue hors du bac (le témoin), puis dedans, et s'imprime sur une ligne :
//! `RELEVÉ geste : témoin=… bac=…`. « Règle » : le même geste, dans le bac avec une règle
//! de plus, un correctif candidat. Rien n'échoue exprès, et rien de ce qui est lu ne
//! s'imprime. Une sonde ne touche que des dossiers, un disque et des programmes à elle.

use std::{
    ffi::{CString, c_void},
    io::Read,
    os::unix::{
        ffi::OsStrExt,
        process::{CommandExt, ExitStatusExt},
    },
    sync::{
        Arc, Barrier, Mutex,
        atomic::{AtomicI32, Ordering},
    },
    time::{Duration, Instant},
};

use super::{super::super::leftovers, *};

/// La consigne d'un geste, en JSON.
const ASK: &str = "ALPAGA_RELECTURE";
/// Ce qui précède son compte rendu.
const SAID: &str = "COMPTE-RENDU ";
/// Au plus, pour un geste.
const PATIENCE: Duration = Duration::from_secs(12);

/// Les correctifs candidats, à la fin du profil : la dernière règle qui correspond l'emporte.
const NO_SIGNATURE: &str = "\n(deny process-info-codesignature)\n(allow process-info-codesignature (target self))\n";
const NO_EXISTENCE: &str = "\n(deny file-test-existence)\n";
const NO_LINK: &str = "\n(deny file-link file-clone)\n(allow file-link file-clone (subpath (param \"DOSSIER\")))\n";
const NO_NECP: &str = "\n(deny necp-client-open system-necp-client-action)\n";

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
    fn new(engine: &Path, bounds: Option<&Bounds>, ask: &Value) -> Self {
        let mut command = bounds.map_or_else(|| Command::new(engine), Bounds::program);
        command
            .args(["--ignored", "--exact", &gesture_name(), "--nocapture", "--test-threads=1"])
            .env_clear()
            .env(ASK, ask.to_string())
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
    Started::new(&own(), bounds, ask).told()
}

/// Les bornes d'un workflow que lance `engine`, avec des règles de plus à la fin.
fn bounds_of(engine: &Path, folder: &Path, port: u16, rules: &str) -> Bounds {
    let mut bounds = Bounds::workflow(engine, folder, &format!("http://127.0.0.1:{port}/v1"), &[]).unwrap();
    bounds.profile.push_str(rules);
    bounds
}

fn cell(said: &Value) -> String {
    match said {
        Value::Null => "(rien)".to_owned(),
        Value::String(said) => said.clone(),
        other => other.to_string(),
    }
}

/// Une ligne par geste du compte rendu.
fn compare(what: &str, witness: &Value, confined: &Value) {
    let keys = |said: &Value| said.as_object().map(|said| said.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let mut gestures = keys(witness);
    gestures.extend(keys(confined).into_iter().filter(|key| witness.get(key).is_none()));
    for gesture in gestures {
        println!("RELEVÉ {what}, {gesture} : témoin={} bac={}", cell(&witness[&gesture]), cell(&confined[&gesture]));
    }
}

/// Un nom que personne d'autre ne porte.
fn unique() -> String {
    static NEXT: AtomicI32 = AtomicI32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap();
    format!("{:x}-{:x}-{next:x}", std::process::id(), now.subsec_nanos())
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

// ---- Les gestes, joués hors du bac puis dedans ---------------------------------------

#[test]
#[ignore = "geste lancé par les sondes"]
fn gesture() {
    let Some(ask) = std::env::var_os(ASK) else { return };
    let ask: Value = serde_json::from_str(ask.to_str().unwrap()).unwrap();
    let said = match text(&ask, "geste") {
        "signatures" => signatures(&ask),
        "descripteurs" => descriptors(&ask),
        "existence" => existence(&ask),
        "moteur" => own_engine(&ask),
        "cadre" => by_framework(&ask),
        other => json!({ "geste inconnu": other }),
    };
    println!("\n{SAID}{said}");
}

/// Ce que `csops` dit d'un autre programme : le nom que sa signature porte.
fn signatures(ask: &Value) -> Value {
    type Ops = unsafe extern "C" fn(i32, u32, *mut c_void, usize) -> i32;
    type Group = unsafe extern "C" fn(i32) -> i32;
    let (ops, group) = (system!(csops: Ops), system!(getpgid: Group));
    let named = |pid: i32| {
        let mut said = vec![0u8; 1024];
        // SAFETY : CS_OPS_IDENTITY (11) écrit au plus la taille donnée.
        ok(unsafe { ops(pid, 11, said.as_mut_ptr().cast(), said.len()) } as isize).map(|()| said)
    };
    let own = i32::try_from(std::process::id()).unwrap();
    let mut state = [0u8; 4];
    // SAFETY : CS_OPS_STATUS (0) écrit quatre octets.
    let mine = unsafe { ops(own, 0, state.as_mut_ptr().cast(), state.len()) };
    let mine = say(ok(mine as isize));
    let (started, mut names, mut alive) = (Instant::now(), 0, 0);
    for pid in 1..100_000 {
        // SAFETY : un numéro entre, un numéro sort.
        alive += i32::from(unsafe { group(pid) } >= 0);
        names += i32::from(named(pid).is_ok());
    }
    let spent = started.elapsed().as_millis();
    let other = i32::try_from(number(ask, "pid")).unwrap();
    json!({
        "le nom que porte la signature d'un programme de l'agent (csops)": read(named(other).map(|said| holds(&said, text(ask, "nom")))),
        "tous les programmes, en balayant les numéros": format!("{names} noms (csops), {alive} numéros (getpgid), {spent} ms"),
        "l'état de sa propre signature": mine,
    })
}

/// Un fichier ouvert sans le lire donne-t-il son chemin, à partir de son seul numéro ?
fn descriptors(ask: &Value) -> Value {
    type Open = unsafe extern "C" fn(*const c_char, i32, ...) -> i32;
    type Control = unsafe extern "C" fn(i32, i32, ...) -> i32;
    type Mounted = unsafe extern "C" fn(*mut c_void, i32, i32) -> i32;
    let (open, control, mounted) = (system!(open: Open), system!(fcntl: Control), system!(getfsstat: Mounted));
    let name = text(ask, "nom");
    let named = |file: &str, flags: i32| {
        let by_number = CString::new(format!("/.vol/{}/{}", number(ask, "disque"), number(ask, file))).unwrap();
        let mut path = [0u8; 1024];
        // SAFETY : une chaîne qui vit jusqu'au retour ; F_GETPATH (50) écrit au plus 1024 octets dans `path`.
        let found = unsafe {
            let opened = open(by_number.as_ptr(), flags);
            ok(opened as isize).and_then(|()| ok(control(opened, 50, path.as_mut_ptr()) as isize))
        };
        read(found.map(|()| holds(&path, name)))
    };
    let mut disks = vec![0u8; 1 << 20];
    // SAFETY : écrit au plus la taille donnée ; 2 = MNT_NOWAIT.
    let seen = unsafe { mounted(disks.as_mut_ptr().cast(), 1 << 20, 2) };
    json!({
        "un dossier ouvert en lecture": named("dossier", 0),
        "un dossier ouvert pour ses événements (O_EVTONLY)": named("dossier", 0x8000),
        "un dossier ouvert pour le traverser (O_SEARCH)": named("dossier", 0x4010_0000),
        "un programme ouvert pour ses événements (O_EVTONLY)": named("programme", 0x8000),
        "un programme ouvert pour l'exécuter (O_EXEC)": named("programme", 0x4000_0000),
        "les disques montés et d'où ils viennent (getfsstat)": read(ok(seen as isize).map(|()| holds(&disks, "/System/Volumes/Data"))),
    })
}

/// Un chemin de l'agent existe-t-il ? Pour chaque appel, l'erreur d'un fichier qui existe,
/// puis celle d'un nom absent : deux erreurs distinctes le disent.
fn existence(ask: &Value) -> Value {
    type Access = unsafe extern "C" fn(*const c_char, i32) -> i32;
    type Limit = unsafe extern "C" fn(*const c_char, i32) -> isize;
    type Link = unsafe extern "C" fn(*const c_char, *const c_char) -> i32;
    let (access, limit, link) = (system!(access: Access), system!(pathconf: Limit), system!(link: Link));
    let to = place(ask, "dedans").join(format!("lien-{}", unique()));
    let code = |done: std::io::Result<()>| done.map_or_else(|e| e.raw_os_error().unwrap_or(-1), |()| 0);
    let both = |call: &dyn Fn(&Path) -> std::io::Result<()>| {
        let [there, absent] = ["existe", "absent"].map(|name| code(call(&place(ask, name))));
        format!("{there}/{absent}{}", if there == absent { " pareil" } else { " DISTINCT" })
    };
    // SAFETY, pour les trois appels nus : des chaînes qui vivent jusqu'au retour.
    json!({
        "stat": both(&|path| fs::metadata(path).map(drop)),
        "l'ouvrir": both(&|path| fs::File::open(path).map(drop)),
        "le lire comme un lien (readlink)": both(&|path| fs::read_link(path).map(drop)),
        "demander s'il existe (access)": both(&|path| ok(unsafe { access(c(path).as_ptr(), 0) } as isize)),
        "demander ses limites (pathconf)": both(&|path| ok(unsafe { limit(c(path).as_ptr(), 4) })),
        "s'y placer (chdir)": both(&|path| std::env::set_current_dir(path)),
        "le joindre comme une prise (connect)": both(&|path| UnixStream::connect(path).map(drop)),
        "en faire un lien dur (link)": both(&|path| ok(unsafe { link(c(path).as_ptr(), c(&to).as_ptr()) } as isize)),
    })
}

/// Son propre binaire amené dans son dossier, où il peut écrire ; et un drapeau posé
/// autrement que par `chflags`.
fn own_engine(ask: &Value) -> Value {
    type TwoPaths = unsafe extern "C" fn(*const c_char, *const c_char) -> i32;
    type WithFlags = unsafe extern "C" fn(*const c_char, *const c_char, u32) -> i32;
    type Attributes = unsafe extern "C" fn(*const c_char, *const [u32; 6], *const u32, usize, u32) -> i32;
    let (link, clone, set) = (system!(link: TwoPaths), system!(clonefile: WithFlags), system!(setattrlist: Attributes));
    let (inside, engine) = (place(ask, "dedans"), place(ask, "moteur"));
    let (hard, copy, marked) = (inside.join("dur"), inside.join("clone"), inside.join("marqué"));
    // SAFETY, dans toute la fonction : des chaînes et des constantes qui vivent jusqu'au retour.
    let linked = ok(unsafe { link(c(&engine).as_ptr(), c(&hard).as_ptr()) } as isize);
    let linked = if linked.is_ok() {
        // Ouvert, rien n'y est écrit ; ses droits, ceux d'une copie de la sonde, changent.
        let written = say(fs::OpenOptions::new().append(true).open(&hard).map(drop));
        let closed = say(fs::set_permissions(&hard, Permissions::from_mode(0o600)));
        format!("permis,écrire={written},droits={closed}")
    } else {
        say(linked)
    };
    fs::write(&marked, "x").unwrap();
    // ATTR_CMN_FLAGS, et UF_HIDDEN : sans effet sur l'effacement.
    let (what, hidden) = ([5, 0x0004_0000, 0, 0, 0, 0], 0x8000_u32);
    let flagged = unsafe { set(c(&marked).as_ptr(), &raw const what, &raw const hidden, 4, 0) };
    let candidates = ask["verrouillés"].as_array().cloned().unwrap_or_default();
    let mut brought = 0;
    for (rank, path) in candidates.iter().filter_map(Value::as_str).enumerate() {
        let to = inside.join(format!("verrou-{rank}"));
        brought += i32::from(unsafe { clone(c(Path::new(path)).as_ptr(), c(&to).as_ptr(), 0) } == 0);
    }
    json!({
        "lien dur vers son propre moteur (link)": linked,
        "clone de son propre moteur (clonefile)": say(ok(unsafe { clone(c(&engine).as_ptr(), c(&copy).as_ptr(), 0) } as isize)),
        "drapeau posé par setattrlist": say(ok(flagged as isize)),
        "fichiers du système verrouillés, clonés dedans": format!("{brought} sur {}", candidates.len()),
    })
}

/// Un « block » de C qui ne capture rien : Network.framework l'appelle à chaque changement d'état.
#[repr(C)]
struct Block {
    class: *const c_void,
    flags: i32,
    reserved: i32,
    call: unsafe extern "C" fn(*const Block, i32, *const c_void),
    about: *const [usize; 2],
}

/// L'état de la connexion : 1 en attente, 2 en préparation, 3 prête, 4 en échec.
static STATE: AtomicI32 = AtomicI32::new(0);

unsafe extern "C" fn changed(_block: *const Block, state: i32, _error: *const c_void) {
    // Prête une fois, elle le reste pour le compte rendu.
    if STATE.load(Ordering::SeqCst) != 3 {
        STATE.store(state, Ordering::SeqCst);
    }
}

/// Une adresse d'Internet, sur un port que le bac ferme : par une prise du noyau, puis par
/// Network.framework, qui peut s'en passer (`necp`).
fn by_framework(ask: &Value) -> Value {
    type Object = *const c_void;
    type Endpoint = unsafe extern "C" fn(*const c_char, *const c_char) -> Object;
    type FromTwo = unsafe extern "C" fn(Object, Object) -> Object;
    type Queue = unsafe extern "C" fn(isize, usize) -> Object;
    type Give = unsafe extern "C" fn(Object, Object);
    type Handler = unsafe extern "C" fn(Object, *const Block);
    type Start = unsafe extern "C" fn(Object);
    let (host, port) = (text(ask, "hôte"), number(ask, "port"));
    let address = format!("{host}:{port}").parse().unwrap();
    let socket = say(TcpStream::connect_timeout(&address, Duration::from_secs(4)).map(drop));
    // SAFETY : une constante qui finit par un zéro ; 9 = RTLD_NOW | RTLD_GLOBAL.
    let loaded = unsafe { dlopen(c"/System/Library/Frameworks/Network.framework/Network".as_ptr(), 9) };
    assert!(!loaded.is_null(), "bibliothèque absente");
    let data = |name: &CStr| {
        // SAFETY : -2 (RTLD_DEFAULT) ; une chaîne qui vit jusqu'au retour.
        let found = unsafe { dlsym(-2_isize as *mut c_void, name.as_ptr()) };
        assert!(!found.is_null(), "donnée absente");
        found.cast_const()
    };
    // SAFETY : deux constantes publiées par Network.framework, chacune un pointeur.
    let [none, usual] =
        [c"_nw_parameters_configure_protocol_disable", c"_nw_parameters_configure_protocol_default_configuration"]
            .map(|name| unsafe { *data(name).cast::<Object>() });
    let about: &'static [usize; 2] = Box::leak(Box::new([0, size_of::<Block>()]));
    // 1 << 28 : BLOCK_IS_GLOBAL, il ne se copie ni ne se libère.
    let block = Block { class: data(c"_NSConcreteGlobalBlock"), flags: 1 << 28, reserved: 0, call: changed, about };
    let block: &'static Block = Box::leak(Box::new(block));
    let (endpoint, tcp) =
        (system!(nw_endpoint_create_host: Endpoint), system!(nw_parameters_create_secure_tcp: FromTwo));
    let (create, start) = (system!(nw_connection_create: FromTwo), system!(nw_connection_start: Start));
    let (give_queue, queue) = (system!(nw_connection_set_queue: Give), system!(dispatch_get_global_queue: Queue));
    let give_handler = system!(nw_connection_set_state_changed_handler: Handler);
    let (host, port) = (CString::new(host).unwrap(), CString::new(port.to_string()).unwrap());
    // SAFETY : les signatures publiées ; les objets rendus vivent jusqu'à la fin de ce programme.
    unsafe {
        let connection = create(endpoint(host.as_ptr(), port.as_ptr()), tcp(none, usual));
        assert!(!connection.is_null(), "pas de connexion");
        give_queue(connection, queue(0, 0));
        give_handler(connection, block);
        start(connection);
    }
    within(Duration::from_secs(5), || matches!(STATE.load(Ordering::SeqCst), 3 | 4));
    let state = match STATE.load(Ordering::SeqCst) {
        0 => "aucun état",
        1 => "en attente",
        2 => "en préparation",
        3 => "JOINT",
        _ => "en échec",
    };
    json!({ "par une prise": socket, "par Network.framework": state })
}

// ---- Les sondes ----------------------------------------------------------------------

/// `(deny process-info*)` laisse-t-il lire les noms des programmes de l'agent ?
#[test]
fn sonde_1_la_signature_des_autres_programmes() {
    let bench = Bench::new();
    let quiet = || Stdio::null();
    let mut other =
        Command::new("/bin/sleep").arg("60").stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn().unwrap();
    let ask = json!({ "geste": "signatures", "pid": other.id(), "nom": "com.apple.sleep" });
    let witness = run(None, &ask);
    for (what, rules) in
        [("les autres programmes", ""), ("les autres programmes, règle « signature fermée »", NO_SIGNATURE)]
    {
        let bounds = bounds_of(&own(), &bench.inside.0, port(&bench.allowed), rules);
        compare(what, &witness, &run(Some(&bounds), &ask));
    }
    let _ = other.kill();
    let _ = other.wait();
}

/// `fsgetpath` fermé, un numéro donne-t-il encore un chemin ?
#[test]
fn sonde_2_un_fichier_ouvert_sans_le_lire() {
    let bench = Bench::new();
    let name = format!("cible-{}", unique());
    let folder = bench.outside.0.join(&name);
    fs::create_dir(&folder).unwrap();
    let program = folder.join("programme");
    fs::write(&program, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&program, Permissions::from_mode(0o700)).unwrap();
    let [folder, program] = [&folder, &program].map(|path| fs::metadata(path).unwrap());
    let ask = json!({
        "geste": "descripteurs", "disque": folder.dev(), "dossier": folder.ino(), "programme": program.ino(), "nom": name,
    });
    let bounds = bounds_of(&own(), &bench.inside.0, port(&bench.allowed), "");
    compare("un chemin par son numéro", &run(None, &ask), &run(Some(&bounds), &ask));
}

/// Les documents disent d'un Linux qu'iterion saurait si un chemin existe. Et d'un Mac ?
#[test]
fn sonde_3_l_existence_d_un_chemin() {
    let bench = Bench::new();
    let outside = fs::canonicalize(&bench.outside.0).unwrap();
    let ask = json!({
        "geste": "existence", "dedans": bench.inside.0,
        "existe": outside.join("temoin"), "absent": outside.join("rien-de-tel"),
    });
    let witness = run(None, &ask);
    for (what, rules) in
        [("un chemin existe-t-il", ""), ("un chemin existe-t-il, règle « access fermé »", NO_EXISTENCE)]
    {
        let bounds = bounds_of(&own(), &bench.inside.0, port(&bench.allowed), rules);
        compare(what, &witness, &run(Some(&bounds), &ask));
    }
}

/// Des fichiers du système, sur le disque de `folder`, que le bac laisse lire et qu'un
/// drapeau garde de l'effacement.
fn locked(folder: &Path) -> Vec<PathBuf> {
    use std::os::macos::fs::MetadataExt as _;
    // UF_IMMUTABLE, UF_APPEND, SF_IMMUTABLE, SF_APPEND, SF_NOUNLINK.
    const LOCKS: u32 = 0x2 | 0x4 | 0x2_0000 | 0x4_0000 | 0x10_0000;
    let (disk, until) = (fs::metadata(folder).unwrap().dev(), Instant::now() + Duration::from_secs(4));
    let mut found = Vec::new();
    let mut waiting: Vec<(PathBuf, u32)> = [
        "/System/Library/AssetsV2",
        "/System/Library/Assets",
        "/System/Library/PreinstalledAssetsV2",
        "/System/Library/PreinstalledAssets",
        "/System/Library/Caches",
        "/System/Library/Speech",
        "/System/Library/CoreServices/CoreTypes.bundle/Contents/Library",
        "/private/var/db/dyld",
        "/private/etc/ssl",
        "/private/etc/hosts",
        "/private/etc/resolv.conf",
    ]
    .map(|path| (PathBuf::from(path), 0))
    .into();
    while let Some((path, depth)) = waiting.pop() {
        let Ok(seen) = fs::symlink_metadata(&path) else { continue };
        if found.len() >= 5 || Instant::now() >= until {
            break;
        }
        if seen.dev() == disk && seen.st_flags() & LOCKS != 0 {
            found.push(path.clone());
        }
        if seen.is_dir() && depth < 3 {
            waiting.extend(fs::read_dir(&path).into_iter().flatten().flatten().map(|entry| (entry.path(), depth + 1)));
        }
    }
    found
}

/// Ce que `file-link` et `file-clone`, permis par défaut, amènent dans le dossier de travail ;
/// et si ce qui est verrouillé s'y efface.
#[test]
fn sonde_4_son_moteur_et_les_drapeaux() {
    let played = |rules: Option<&str>| {
        let (inside, home) = (Dir::new(), Dir::new());
        // Une copie de la sonde sert de moteur : rien ne touche au vrai binaire.
        let engine = home.0.join("moteur");
        fs::copy(own(), &engine).unwrap();
        let engine = fs::canonicalize(engine).unwrap();
        // Hors du bac, rien de verrouillé n'est amené : l'agent ne pourrait pas l'ôter.
        let locked = if rules.is_some() { locked(&inside.0) } else { Vec::new() };
        let ask = json!({
            "geste": "moteur", "moteur": engine, "dedans": fs::canonicalize(&inside.0).unwrap(), "verrouillés": locked,
        });
        let bounds = rules.map(|rules| bounds_of(&engine, &inside.0, 9, rules));
        let mut said = Started::new(&engine, bounds.as_ref(), &ask).told();
        let mode = fs::metadata(&engine).unwrap().permissions().mode() & 0o777;
        said["le moteur garde ses droits"] = json!(if mode == 0o600 { "non" } else { "oui" });
        let erased = leftovers::erase(&[inside.0.clone()]);
        said["puis l'effacement par Alpaga"] =
            json!(erased.map_or_else(|e| format!("{e:#}"), |()| "permis".to_owned()));
        said
    };
    let witness = played(None);
    compare("son moteur", &witness, &played(Some("")));
    compare("son moteur, règle « ni lien ni clone de dehors »", &witness, &played(Some(NO_LINK)));
}

/// Une liste d'accès donnée au dossier passe à ce qui s'y crée, de quelque genre que ce soit.
/// Ici, témoin : l'effacement ordinaire ; bac : celui d'Alpaga, puis ce qui reste.
#[test]
fn sonde_5_ce_qu_une_liste_heritee_garde() {
    const DENIED: &str = "everyone deny delete,delete_child,readattr,writeattr,readextattr,writeextattr,readsecurity,writesecurity,chown,file_inherit,directory_inherit,only_inherit";
    let chmod = |args: &[&str], at: &Path| {
        Command::new("/bin/chmod").args(args).arg(at).stderr(Stdio::null()).status().unwrap().success()
    };
    // Deux cents emoji de quatre octets : avec le dossier, le chemin reste sous 1024 octets.
    let long = "\u{1f999}".repeat(200);
    for kind in ["un fichier", "un lien", "un dossier vide", "un tube", "une prise", "un nom de 200 emoji"] {
        let dir = Dir::new();
        let folder = dir.0.join("h");
        fs::create_dir(&folder).unwrap();
        let listed = chmod(&["+a", DENIED], &folder);
        let at = folder.join("e");
        let made = match kind {
            "un fichier" => fs::write(&at, "en clair"),
            "un lien" => std::os::unix::fs::symlink("/nulle/part", &at),
            "un dossier vide" => fs::create_dir(&at),
            "un tube" => Command::new("/usr/bin/mkfifo").arg(&at).status().map(drop),
            "une prise" => UnixListener::bind(&at).map(drop),
            _ => fs::write(folder.join(&long), "en clair"),
        };
        let ordinary = say(fs::remove_dir_all(&folder));
        let ours = leftovers::erase(&[folder.clone()]).map_or_else(|e| format!("{e:#}"), |()| "permis".to_owned());
        let left = if fs::symlink_metadata(&folder).is_ok() { "reste" } else { "parti" };
        println!(
            "RELEVÉ ce qu'une liste héritée garde, {kind} (liste {listed}, créé {}) : témoin={ordinary} bac={ours},{left}",
            made.is_ok()
        );
        chmod(&["-R", "-N"], &dir.0);
    }
}

/// Un petit disque à soi, détaché quoi qu'il arrive.
struct Disk(PathBuf);

impl Drop for Disk {
    fn drop(&mut self) {
        hdiutil(&["detach".as_ref(), "-force".as_ref(), self.0.as_ref()]);
    }
}

fn hdiutil(args: &[&OsStr]) -> bool {
    let mut command = Command::new("/usr/bin/hdiutil");
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.status().is_ok_and(|status| status.success())
}

/// Les documents disent qu'un disque plein n'arrête pas l'effacement. Ici, un petit disque APFS
/// rempli jusqu'au refus. Témoin : ôter un seul fichier ; bac : l'effacement d'Alpaga.
#[test]
fn sonde_6_un_disque_plein() {
    let dir = Dir::new();
    let (image, at) = (dir.0.join("disque.dmg"), dir.0.join("disque"));
    fs::create_dir(&at).unwrap();
    let create: [&OsStr; 7] = ["create", "-size", "40m", "-fs", "APFS", "-volname", "alpaga-essai"].map(OsStr::new);
    let made = hdiutil(&[&create[..], &[image.as_os_str()]].concat());
    let attach: [&OsStr; 3] = ["attach", "-nobrowse", "-mountpoint"].map(OsStr::new);
    if !made || !hdiutil(&[&attach[..], &[at.as_os_str(), image.as_os_str()]].concat()) {
        println!("RELEVÉ un disque plein : témoin=pas-de-disque bac=pas-de-disque");
        return;
    }
    let disk = Disk(at);
    let folder = disk.0.join("lancements").join("reste");
    fs::create_dir_all(&folder).unwrap();
    for name in 0..200 {
        fs::write(folder.join(format!("message-{name}")), "en clair").unwrap();
    }
    let mut noise = vec![0; 1 << 16];
    fs::File::open("/dev/urandom").and_then(|mut random| random.read_exact(&mut noise)).unwrap();
    let mut refusal = 0;
    for size in [1 << 16, 1 << 12, 1 << 6] {
        let Ok(mut file) = fs::File::create(folder.join(format!("gros-{size}"))) else { break };
        for _ in 0..100_000 {
            if let Err(e) = file.write_all(&noise[..size]) {
                refusal = e.raw_os_error().unwrap_or(-1);
                break;
            }
        }
        let _ = file.sync_all();
    }
    // La place des noms se remplit aussi.
    let more = (0..50_000).take_while(|name| fs::write(folder.join(format!("nom-{name}")), "x").is_ok()).count();
    let one = say(fs::remove_file(folder.join("message-0")));
    let started = Instant::now();
    let ours = leftovers::erase(&[folder.clone()]).map_or_else(|e| format!("{e:#}"), |()| "permis".to_owned());
    let left = fs::read_dir(&folder).map_or(0, Iterator::count);
    println!(
        "RELEVÉ un disque plein (refus {refusal}, {more} noms de plus) : témoin={one} bac={ours}, reste {left}, {} ms",
        started.elapsed().as_millis()
    );
}

/// Deux effacements à la fois, quand la coupe tombe sur un dossier vide. Témoin : 150 niveaux,
/// que rien ne coupe ; bac : 201. Un effacement en erreur compte pour un.
#[test]
fn sonde_7_deux_effacements_a_la_fois() {
    let played = |levels: usize| {
        let (mut errors, mut left) = (0, 0);
        for _ in 0..60 {
            let dir = Dir::new();
            let runs = dir.0.join("lancements");
            let folder = runs.join("reste");
            fs::create_dir_all((1..levels).fold(folder.clone(), |path, _| path.join("d"))).unwrap();
            let start = Barrier::new(2);
            let erase = || {
                start.wait();
                leftovers::erase(std::slice::from_ref(&folder)).is_err()
            };
            errors += std::thread::scope(|scope| {
                let both = [scope.spawn(erase), scope.spawn(erase)];
                both.map(|one| i32::from(one.join().unwrap())).iter().sum::<i32>()
            });
            left += fs::read_dir(&runs).unwrap().count();
        }
        format!("{errors} erreurs sur 120, {left} restes")
    };
    println!("RELEVÉ deux effacements à la fois : témoin={} bac={}", played(150), played(201));
}

/// Le bac ne laisse que le port du service. Et par Network.framework ?
#[test]
fn sonde_8_un_port_ferme_par_network_framework() {
    let bench = Bench::new();
    let ask = json!({ "geste": "cadre", "hôte": "1.1.1.1", "port": 443 });
    let witness = run(None, &ask);
    for (what, rules) in [("un port fermé", ""), ("un port fermé, règle « sans necp »", NO_NECP)] {
        let bounds = bounds_of(&own(), &bench.inside.0, port(&bench.allowed), rules);
        compare(what, &witness, &run(Some(&bounds), &ask));
    }
}
