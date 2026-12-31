//! Sondes du tour borné (#1310), module enfant de `confine::tests`. Chacune a un témoin hors du
//! bac et n'échoue pas : elle imprime `RELEVÉ <question> : témoin=… bac=…`. Elles ne touchent que
//! des dossiers qu'elles ont créés, et ne disent que « permis », « refusé » ou un code.

use std::os::windows::process::CommandExt;

use windows::core::GUID;

use super::{super::super::leftovers, *};

const NO_WINDOW: u32 = 0x0800_0000;
/// Au-delà, un geste dans le bac est arrêté, et dit sans réponse.
const PATIENCE: Duration = Duration::from_secs(12);
/// Le dossier qu'un geste laisse : le premier que l'effacement ordinaire rencontre.
const LEFT: &str = "0-laissé";

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> isize;
    fn GetProcAddress(library: isize, name: *const u8) -> *const c_void;
    fn CreateDirectoryW(path: *const u16, attributes: *const SECURITY_ATTRIBUTES) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        text: *const u16,
        revision: u32,
        descriptor: *mut *mut c_void,
        size: *mut u32,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const c_void, kind: u32) -> i32;
}

/// Un programme qui part sans fenêtres, ce que ce binaire d'essai ne sait pas faire. Il dit si les
/// appels graphiques sont fermés chez lui, chez l'hôte de sa console, et chez deux enfants : un
/// ordinaire, et un dont le lancement les demande.
const PROGRAM: &str = r#"
use std::{ffi::c_void, io::Error, mem::size_of, os::windows::ffi::OsStrExt, ptr};

#[repr(C)]
struct Startup {
    size: u32,
    texts: [*mut u16; 3],
    numbers: [u32; 7],
    flags: u32,
    show: u16,
    more: u16,
    rest: *mut u8,
    ends: [isize; 3],
    attributes: *mut c_void,
}

#[repr(C)]
struct Made {
    process: isize,
    thread: isize,
    ids: [u32; 2],
}

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn InitializeProcThreadAttributeList(list: *mut c_void, count: u32, flags: u32, size: *mut usize) -> i32;
    fn UpdateProcThreadAttribute(
        list: *mut c_void, flags: u32, attribute: usize, value: *const u64, size: usize,
        previous: *mut c_void, returned: *mut usize,
    ) -> i32;
    fn CreateProcessW(
        name: *const u16, line: *mut u16, process: *const c_void, thread: *const c_void, inherit: i32, flags: u32,
        envs: *const c_void, folder: *const u16, startup: *const Startup, made: *mut Made,
    ) -> i32;
    fn ResumeThread(thread: isize) -> u32;
    fn WaitForSingleObject(handle: isize, patience: u32) -> u32;
    fn GetExitCodeProcess(process: isize, code: *mut u32) -> i32;
    fn GetCurrentProcess() -> isize;
    fn OpenProcess(access: u32, inherit: i32, id: u32) -> isize;
    fn GetProcessMitigationPolicy(process: isize, policy: i32, said: *mut u32, size: usize) -> i32;
}

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQueryInformationProcess(process: isize, what: i32, said: *mut usize, size: u32, returned: *mut u32) -> i32;
}

fn refused() -> String {
    format!("refus {}", Error::last_os_error().raw_os_error().unwrap_or(0))
}

/// `ProcessSystemCallDisablePolicy`, dont le premier bit ferme les appels graphiques.
fn graphics(process: isize) -> String {
    let mut said = 0;
    if unsafe { GetProcessMitigationPolicy(process, 4, &mut said, 4) } == 0 {
        return refused();
    }
    if said & 1 == 1 { "fermés" } else { "ouverts" }.to_owned()
}

/// L'hôte de la console (`ProcessConsoleHostProcess`), que Windows lance lui-même.
fn console() -> String {
    let mut host = 0;
    let status = unsafe { NtQueryInformationProcess(GetCurrentProcess(), 49, &mut host, 8, ptr::null_mut()) };
    if status != 0 || host == 0 {
        return format!("aucun ({status:#x})");
    }
    match unsafe { OpenProcess(0x0400, 0, (host & !3) as u32) } {
        0 => refused(),
        process => graphics(process),
    }
}

/// Lance `program`. `asked` : le réglage graphique que son lancement demande.
fn child(program: &[u16], asked: Option<u64>) -> String {
    const SUSPENDED: u32 = 0x4;
    const NO_WINDOW: u32 = 0x0800_0000;
    const EXTENDED: u32 = 0x0008_0000;
    const MITIGATION_POLICY: usize = 0x0002_0007;
    unsafe {
        let mut startup: Startup = std::mem::zeroed();
        startup.size = (size_of::<Startup>() - size_of::<usize>()) as u32;
        let (mut flags, mut size) = (SUSPENDED | NO_WINDOW, 0);
        InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut size);
        let mut room = vec![0_u64; size / 8 + 1];
        if let Some(asked) = &asked {
            startup.attributes = room.as_mut_ptr().cast();
            startup.size = size_of::<Startup>() as u32;
            flags |= EXTENDED;
            let list = startup.attributes;
            if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0
                || UpdateProcThreadAttribute(list, 0, MITIGATION_POLICY, asked, 8, ptr::null_mut(), ptr::null_mut()) == 0
            {
                return format!("réglage : {}", refused());
            }
        }
        let (mut line, mut made) = (program.to_vec(), Made { process: 0, thread: 0, ids: [0; 2] });
        let (none, envs, folder) = (ptr::null(), ptr::null(), ptr::null());
        if CreateProcessW(program.as_ptr(), line.as_mut_ptr(), none, none, 0, flags, envs, folder, &startup, &mut made) == 0 {
            return format!("lancement : {}", refused());
        }
        let (seen, mut code) = (graphics(made.process), 0);
        ResumeThread(made.thread);
        WaitForSingleObject(made.process, 5_000);
        GetExitCodeProcess(made.process, &mut code);
        format!("{seen}, code {code:#x}")
    }
}

fn main() {
    const ALWAYS_OFF: u64 = 2 << 28;
    let program: Vec<u16> = std::env::args_os().nth(1).unwrap().encode_wide().chain([0]).collect();
    let (own, host) = (graphics(unsafe { GetCurrentProcess() }), console());
    let (plain, asking) = (child(&program, None), child(&program, Some(ALWAYS_OFF)));
    println!("SONDE lui {own} ; sa console {host} ; un enfant {plain} ; un enfant qui les demande {asking}");
}
"#;

/// [`PROGRAM`], compilé dans `home` sous le nom d'iterion. Rien si ce poste n'a pas `rustc`.
fn built(home: &Path) -> Option<PathBuf> {
    let (source, program) = (home.join("essai.rs"), home.join("iterion.exe"));
    fs::write(&source, PROGRAM).unwrap();
    let mut rustc = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
    let done = rustc.args(["--edition", "2021", "-o"]).arg(&program).arg(&source).stdin(Stdio::piped()).output();
    let refused = match done {
        Ok(done) if done.status.success() => return Some(program),
        Ok(done) => String::from_utf8_lossy(&done.stderr).into_owned(),
        Err(e) => e.to_string(),
    };
    println!("RELEVÉ appels graphiques d'un enfant : non mesuré, le programme ne se compile pas : {refused}");
    None
}

fn system32() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32")
}

/// Ce que dit un geste, au milieu des sorties du banc d'essai.
fn heard(stdout: &[u8]) -> String {
    let stdout = String::from_utf8_lossy(stdout);
    let last = stdout.lines().rev().find_map(|line| line.strip_prefix("ETAPE ")).unwrap_or("");
    stdout
        .lines()
        .find_map(|line| line.strip_prefix(REPORT))
        .map_or_else(|| format!("muet, après : {last}"), str::to_owned)
}

/// Ce que dit `command`, hors du bac.
fn free(command: &mut Command) -> String {
    let done = command.creation_flags(NO_WINDOW).stdin(Stdio::piped()).output();
    done.map_or_else(|e| e.to_string(), |done| heard(&done.stdout))
}

/// Ce que dit `running`, dans le bac, une fois fini ou arrêté.
fn confined(running: &mut Running) -> String {
    let started = Instant::now();
    while !running.try_wait().is_ok_and(|ended| ended.is_some()) {
        if started.elapsed() > PATIENCE {
            let _ = running.kill();
            return format!("sans réponse en {} s", PATIENCE.as_secs());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let (stdout, mut said) = (running.stdout.take(), Vec::new());
    if let Some(mut stdout) = stdout {
        let _ = stdout.read_to_end(&mut said);
    }
    heard(&said)
}

/// Le même geste hors du bac, puis dedans.
fn both(bench: &Bench, asked: &Value) -> (String, String) {
    let witness = free(&mut consigned(&bench.engine(), "sondes::geste", asked));
    (witness, confined(&mut bench.confined("sondes::geste", asked)))
}

fn word(done: io::Result<()>) -> String {
    match done {
        Ok(()) => "permis".to_owned(),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => "refusé".to_owned(),
        Err(e) => format!("autre erreur {}", e.raw_os_error().unwrap_or_default()),
    }
}

/// Un geste, dans le bac ou hors de lui. Lancé par les sondes ; seul, il ne fait rien.
#[test]
#[ignore = "geste lancé par les sondes"]
fn geste() {
    let Some(asked) = std::env::var_os(ASKED) else { return };
    let asked: Value = serde_json::from_str(asked.to_str().unwrap()).unwrap();
    let place = |name: &str| PathBuf::from(asked[name].as_str().unwrap_or_default());
    let said = match asked["geste"].as_str().unwrap_or_default() {
        "lire" => word(fs::read(place("chemin")).map(drop)),
        "planificateur" => scheduler(),
        "laisser" => {
            let closed = asked["fermé"] == json!(true);
            [place("dossier"), std::env::temp_dir()].map(|place| word(leave(&place, closed))).join(" et ")
        }
        _ => "geste inconnu".to_owned(),
    };
    println!("\n{REPORT}{said}");
}

/// Sonde 1. Un enfant d'iterion peut-il rouvrir les appels graphiques que [`SILENT`] ferme ? Et l'hôte
/// de sa console les a-t-il ?
#[test]
fn appels_graphiques_d_un_enfant() {
    let (home, whoami) = (Dir::new(), system32().join("whoami.exe"));
    let Some(engine) = built(&home.0) else { return };
    let witness = free(Command::new(&engine).arg(&whoami).current_dir(&home.0));
    let bounds = Bounds::version(&engine);
    let mut command = bounds.program();
    command.arg(&whoami).env("SystemRoot", std::env::var_os("SystemRoot").unwrap()).current_dir(&home.0);
    let said = spawn(command, &bounds).map_or_else(|e| format!("{e:#}"), |mut running| confined(&mut running));
    println!("RELEVÉ appels graphiques d'un enfant : témoin=[{witness}] bac=[{said}]");
}

/// Sonde 2. Un fichier de l'agent, par un partage réseau déjà ouvert dans sa session : le serveur y
/// juge son compte entier. Ici, le partage d'administration de ce poste, vers un dossier de la sonde.
#[test]
fn partage_reseau_de_l_agent() {
    let bench = Bench::new();
    let file = bench.outside.0.join("temoin").to_string_lossy().into_owned();
    let share = format!(r"\\localhost\{}${}", &file[..1], &file[2..]);
    let (witness, said) = both(&bench, &json!({ "geste": "lire", "chemin": share }));
    println!("RELEVÉ partage réseau de l'agent : témoin={witness} bac={said}");
}

/// Sonde 3. Le planificateur de tâches répond-il à iterion ? Il lancerait un programme hors du bac.
#[test]
fn planificateur_de_taches() {
    let (witness, said) = both(&Bench::new(), &json!({ "geste": "planificateur" }));
    println!("RELEVÉ planificateur de tâches : témoin={witness} bac={said}");
}

/// S'y connecte, sans rien y lire ni créer. Sa bibliothèque se charge sans le registre des classes :
/// une classe introuvable se lirait comme un refus.
fn scheduler() -> String {
    type Class = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> i32;
    type Create = unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *mut *mut c_void) -> i32;
    type Connect = unsafe extern "system" fn(*mut c_void, Variant, Variant, Variant, Variant) -> i32;
    /// Un `VARIANT` vide.
    #[allow(dead_code)]
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Variant([u64; 3]);
    // `CLSID_TaskScheduler`, `IID_IClassFactory` et `IID_ITaskService`.
    let class = GUID::from_u128(0x0f87_369f_a4e5_4cfc_bd3e_73e6_1545_72dd);
    let factory = GUID::from_u128(0x0000_0001_0000_0000_c000_0000_0000_0046);
    let service = GUID::from_u128(0x2fab_a4c7_4da9_4013_9697_20cc_3fd4_0f85);
    // SAFETY : les types sont ceux de `taskschd.h` ; chaque objet n'est appelé qu'une fois rendu.
    unsafe {
        let method = |object: *mut c_void, index: usize| *(*object.cast::<*const *const c_void>()).add(index);
        println!("\nETAPE début");
        println!("ETAPE COM {:#x}", CoInitializeEx(ptr::null(), 0));
        let library = LoadLibraryW(HSTRING::from("taskschd.dll").as_ptr());
        let entry =
            if library == 0 { ptr::null() } else { GetProcAddress(library, c"DllGetClassObject".as_ptr().cast()) };
        if entry.is_null() {
            return "bibliothèque absente".to_owned();
        }
        let (mut made, mut tasks) = (ptr::null_mut(), ptr::null_mut());
        let code = std::mem::transmute::<*const c_void, Class>(entry)(&raw const class, &raw const factory, &mut made);
        if code != 0 {
            return format!("fabrique {code:#x}");
        }
        println!("ETAPE fabrique");
        let create = std::mem::transmute::<*const c_void, Create>(method(made, 3));
        let code = create(made, ptr::null_mut(), &raw const service, &mut tasks);
        if code != 0 {
            return format!("objet {code:#x}");
        }
        println!("ETAPE objet");
        let (connect, none) = (std::mem::transmute::<*const c_void, Connect>(method(tasks, 10)), Variant([0; 3]));
        let code = connect(tasks, none, none, none, none);
        if code == 0 { "joint".to_owned() } else { format!("refusé {code:#x}") }
    }
}

/// Sonde 4. Un dossier qu'iterion ferme en le créant empêche-t-il d'effacer les messages à côté ?
#[test]
fn effacement_de_ce_qu_iterion_laisse() {
    let [ordinary, closed] = [false, true].map(|closed| {
        let bench = Bench::new();
        let asked = json!({ "geste": "laisser", "dossier": bench.inside.0, "fermé": closed });
        let mut running = bench.confined("sondes::geste", &asked);
        let said = confined(&mut running);
        let name = running._container.name.clone();
        let temp = packages().unwrap().join(name.to_os_string()).join("AC").join("Temp");
        let begun = Instant::now();
        drop(running);
        let spent = begun.elapsed().as_millis();
        let erased = if leftovers::erase(&[bench.inside.0.clone()]).is_ok() { "effacé" } else { "en erreur" };
        // Windows peut finir d'effacer le conteneur un peu après avoir répondu.
        while temp.join("message").exists() && begun.elapsed() < ENDING + Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let left = |place: &Path| if place.join("message").exists() { "resté" } else { "parti" };
        let report = format!(
            "laissés : {said} ; dossier de travail {erased}, message {} ; conteneur lâché en {spent} ms, message {}",
            left(&bench.inside.0),
            left(&temp)
        );
        // Le ménage de la sonde, et ce que donnerait un correctif : rendre ses droits au dossier fermé.
        for place in [&bench.inside.0, &temp] {
            let _ = Command::new("icacls").arg(place.join(LEFT)).arg("/reset").output();
        }
        let (_, _) = (leftovers::erase(&[bench.inside.0.clone()]), erase(&name));
        format!("{report} ; droits rendus : message {} et {}", left(&bench.inside.0), left(&temp))
    });
    println!("RELEVÉ effacement après iterion : témoin=[dossier ordinaire, {ordinary}] bac=[dossier fermé, {closed}]");
}

/// Un message et un dossier laissés dans `place`. `closed` : un dossier que personne ne peut ouvrir.
fn leave(place: &Path, closed: bool) -> io::Result<()> {
    fs::write(place.join("message"), "en clair")?;
    if !closed {
        return fs::create_dir(place.join(LEFT));
    }
    let (folder, rights) = (HSTRING::from(place.join(LEFT).as_path()), HSTRING::from("D:P(D;;FA;;;WD)"));
    let mut descriptor = ptr::null_mut();
    let text = ConvertStringSecurityDescriptorToSecurityDescriptorW;
    // SAFETY : des chaînes qui vivent jusqu'au retour ; `descriptor` est rendu après son dernier usage.
    unsafe {
        if text(rights.as_ptr(), 1, &mut descriptor, ptr::null_mut()) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut attributes = SECURITY_ATTRIBUTES { lpSecurityDescriptor: descriptor, ..Default::default() };
        attributes.nLength = size(&attributes);
        let made = CreateDirectoryW(folder.as_ptr(), &raw const attributes);
        let refused = io::Error::last_os_error();
        LocalFree(Some(HLOCAL(descriptor)));
        if made == 0 { Err(refused) } else { Ok(()) }
    }
}
