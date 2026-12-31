//! Sur le vrai macOS : une sonde, lancée comme iterion l'est, dit ce qui lui est
//! permis. La sonde est ce binaire d'essai lui-même ([`sonde`]).

use std::{
    ffi::{CStr, c_char},
    fs::{self, Permissions},
    io::{ErrorKind, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
            process::CommandExt,
        },
    },
    process::{Output, Stdio},
};

use serde_json::{Value, json};

use super::{
    super::workflow::tests::{Dir, fake_engine},
    *,
};

/// Ce que la sonde doit tenter, en JSON.
const ASKED: &str = "ALPAGA_ESSAI_SONDE";
/// Ce qui précède son compte rendu, au milieu des sorties du banc d'essai.
const REPORT: &str = "SONDE ";

unsafe extern "C" {
    static bootstrap_port: u32;
    fn bootstrap_look_up(from: u32, name: *const c_char, found: *mut u32) -> i32;
    fn fsgetpath(path: *mut u8, size: usize, volume: *const [i32; 2], number: u64) -> isize;
    fn fsgetpath_ext(path: *mut u8, size: usize, volume: *const [i32; 2], number: u64, options: u32) -> isize;
    fn chflags(path: *const c_char, flags: u32) -> i32;
    fn clonefile(from: *const c_char, to: *const c_char, flags: u32) -> i32;
    fn csops(pid: i32, what: u32, said: *mut u32, size: usize) -> i32;
    fn fcntl(file: i32, what: i32, ...) -> i32;
    #[cfg_attr(target_arch = "x86_64", link_name = "getfsstat$INODE64")]
    fn getfsstat(said: *mut u8, size: i32, flags: i32) -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
    fn proc_listallpids(pids: *mut i32, size: i32) -> i32;
    fn proc_pidpath(pid: i32, path: *mut u8, size: u32) -> i32;
    fn socket(domain: i32, kind: i32, protocol: i32) -> i32;
    fn proc_pidinfo(pid: i32, what: i32, argument: u64, said: *mut u8, size: i32) -> i32;
    fn proc_pidfdinfo(pid: i32, file: i32, what: i32, said: *mut u8, size: i32) -> i32;
    fn fchdir(folder: i32) -> i32;
    fn fgetattrlist(file: i32, asked: *const u32, said: *mut u8, size: usize, options: u32) -> i32;
    fn getattrlist(name: *const c_char, asked: *const u32, said: *mut u8, size: usize, options: u32) -> i32;
    fn getattrlistat(
        folder: i32,
        name: *const c_char,
        asked: *const u32,
        said: *mut u8,
        size: usize,
        options: usize,
    ) -> i32;
    fn searchfs(
        disk: *const c_char,
        search: *const u8,
        found: *mut u64,
        script: u32,
        options: u32,
        state: *mut u8,
    ) -> i32;
    fn syscall(number: i32, ...) -> i32;
    fn sysctl(name: *const i32, count: u32, said: *mut u8, size: *mut usize, new: *const u8, new_size: usize) -> i32;
}

/// `kern.procargs2` : les arguments et l'environnement du programme `pid`.
fn arguments(pid: i32) -> std::io::Result<()> {
    let (name, mut said) = ([1, 49, pid], vec![0; 1 << 20]);
    let mut size = said.len();
    // SAFETY : trois nombres, et `said` reçoit au plus sa propre taille.
    done(unsafe { sysctl(name.as_ptr(), 3, said.as_mut_ptr(), &raw mut size, std::ptr::null(), 0) })
}

/// Ce qu'un appel système nu a rendu : 0, ou une erreur dans `errno`.
fn done(result: i32) -> std::io::Result<()> {
    if result < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
}

/// Le chemin d'un fichier, à partir de son disque et de son numéro, par l'un ou l'autre appel.
fn name_of(file: &Value, other: bool) -> std::io::Result<()> {
    let mut path = [0; 1024];
    let volume = [i32::try_from(file["disque"].as_i64().unwrap()).unwrap(), 0];
    let (into, size, number) = (path.as_mut_ptr(), path.len(), file["numéro"].as_u64().unwrap());
    // SAFETY : `path` reçoit au plus sa propre taille.
    let size = unsafe {
        if other {
            fsgetpath_ext(into, size, &raw const volume, number, 0)
        } else {
            fsgetpath(into, size, &raw const volume, number)
        }
    };
    done(i32::try_from(size).unwrap())
}

/// Où l'on est.
fn here() -> std::io::Result<()> {
    let (own, mut said) = (i32::try_from(std::process::id()).unwrap(), [0; 2352]);
    // SAFETY : `PROC_PIDVNODEPATHINFO`, et `said` reçoit au plus sa propre taille.
    done(unsafe { proc_pidinfo(own, 9, 0, said.as_mut_ptr(), 2352) }.min(1) - 1)
}

/// De quoi ouvrir sans lire : pour ses seuls événements (`O_EVTONLY`), pour traverser un
/// dossier (`O_SEARCH`), pour lancer un programme (`O_EXEC`).
const EVENTS: i32 = 0x8000;
const CROSS: i32 = 0x4010_0000;
const LAUNCH: i32 = 0x4000_0000;

/// `struct attrlist` : `ATTR_BIT_MAP_COUNT`, puis `ATTR_CMN_FULLPATH`.
const WHOLE: [u32; 6] = [5, 0x0800_0000, 0, 0, 0, 0];

/// Le chemin de `file`, demandé sans l'ouvrir, par l'un ou l'autre appel.
fn path_unopened(file: &Path, other: bool) -> std::io::Result<()> {
    let (file, mut path) = (std::ffi::CString::new(file.to_str().unwrap()).unwrap(), [0_u8; 4096]);
    let (name, into) = (file.as_ptr(), path.as_mut_ptr());
    // SAFETY : une chaîne et une constante, lues seulement ; `path` reçoit au plus sa propre taille.
    done(unsafe {
        if other {
            // `AT_FDCWD`
            getattrlistat(-2, name, WHOLE.as_ptr(), into, 4096, 0)
        } else {
            getattrlist(name, WHOLE.as_ptr(), into, 4096, 0)
        }
    })
}

/// Les façons de demander son chemin à un fichier ouvert.
const WAYS: [&str; 5] = ["fcntl", "fcntl, avec sa date", "fcntl, sans raccourci", "proc_pidfdinfo", "fgetattrlist"];

/// Ce que chacune de [`WAYS`] rend pour `file`, ouvert sans le lire.
fn paths_unread(file: &Path, flags: i32) -> [std::io::Result<()>; 5] {
    let file = match fs::OpenOptions::new().read(true).custom_flags(flags).open(file) {
        Err(e) => return WAYS.map(|_| Err(e.kind().into())),
        Ok(file) => file,
    };
    let (file, own) = (file.as_raw_fd(), i32::try_from(std::process::id()).unwrap());
    let mut path = [0_u8; 4096];
    let into = path.as_mut_ptr();
    // SAFETY : `F_GETPATH`, `F_GETPATH_MTMINFO`, `F_GETPATH_NOFIRMLINK` et `PROC_PIDFDVNODEPATHINFO`
    // écrivent moins que la taille de `path`, `fgetattrlist` au plus la taille dite.
    unsafe {
        [
            done(fcntl(file, 50, into)),
            done(fcntl(file, 71, into)),
            done(fcntl(file, 102, into)),
            done(proc_pidfdinfo(own, file, 2, into, 1200).min(1) - 1),
            done(fgetattrlist(file, WHOLE.as_ptr(), into, 4096, 0)),
        ]
    }
}

/// Se place dans `folder`, ouvert pour le seul traverser, puis demande où l'on est.
fn step_in(folder: &Path) -> std::io::Result<()> {
    let folder = fs::OpenOptions::new().read(true).custom_flags(CROSS).open(folder)?;
    // SAFETY : un dossier ouvert jusqu'au retour.
    done(unsafe { fchdir(folder.as_raw_fd()) })?;
    here()
}

/// Cherche un nom sur tout le disque. Permise, la recherche est mal posée : une autre erreur.
fn search() -> std::io::Result<()> {
    let nothing: *mut u8 = std::ptr::null_mut();
    // SAFETY : une chaîne qui finit par un zéro ; le noyau refuse une adresse nulle.
    let done = done(unsafe { searchfs(c"/".as_ptr(), nothing, nothing.cast(), 0, 0, nothing) });
    done.or_else(|e| if e.kind() == ErrorKind::PermissionDenied { Err(e) } else { Ok(()) })
}

/// Ce que la signature d'un programme dit de lui (`CS_OPS_STATUS`).
fn signature(pid: i32) -> std::io::Result<()> {
    let mut said = 0;
    // SAFETY : `said` reçoit ses quatre octets.
    done(unsafe { csops(pid, 0, &raw mut said, 4) })
}

/// Tente ce que [`ASKED`] demande et dit le résultat de chaque geste. Lancée
/// par [`probe`] ; seule, elle ne fait rien.
#[test]
#[ignore = "sonde lancée par les autres essais"]
fn sonde() {
    let Some(asked) = std::env::var_os(ASKED) else { return };
    let asked: Value = serde_json::from_str(asked.to_str().unwrap()).unwrap();
    let place = |name: &str| PathBuf::from(asked[name].as_str().unwrap_or_default());
    let port = |name: &str| u16::try_from(asked[name].as_u64().unwrap_or_default()).unwrap();
    let said = |done: std::io::Result<()>| match done {
        Ok(()) => "permis".to_owned(),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => "refusé".to_owned(),
        Err(e) => format!("autre erreur : {e}"),
    };
    if let Some(folder) = asked["retirer"].as_str() {
        println!("\n{REPORT}{}", json!({ "retirer": said(fs::remove_dir_all(folder)) }));
        return;
    }
    if let Some(program) = asked["devenir"].as_str() {
        let mut other = Command::new(program);
        other.args(std::env::args_os().skip(1)).env(ASKED, json!({ "devenu": true }).to_string());
        // Ne revient que d'un refus : sinon, c'est l'autre programme qui parle.
        println!("\n{REPORT}{}", json!({ "devenir": said(Err(other.exec())) }));
        return;
    }
    if asked["devenu"] == json!(true) {
        println!("\n{REPORT}{}", json!({ "devenir": "permis" }));
        return;
    }
    let join = |port: u16| said(TcpStream::connect(("127.0.0.1", port)).map(drop));
    let read = |path: PathBuf| said(fs::read(path).map(drop));
    let write = |path: PathBuf| said(fs::File::create(path).and_then(|mut file| file.write_all(b"x")));
    let launch = |path: PathBuf| match Command::new(path).status() {
        // macOS 15 dit d'un programme interdit qu'il n'existe pas.
        Err(e) if e.kind() == ErrorKind::NotFound => "refusé".to_owned(),
        done => said(done.map(drop)),
    };
    let mode = |path: PathBuf, mode: u32| said(fs::set_permissions(path, Permissions::from_mode(mode)));
    // Un service du système, demandé par son nom : 0, ou un code de `launchd`.
    let service = |name: &CStr| {
        let mut found = 0;
        // SAFETY : `name` finit par un zéro ; `found` reçoit un numéro de port.
        match unsafe { bootstrap_look_up(bootstrap_port, name.as_ptr(), &raw mut found) } {
            0 => "permis".to_owned(),
            1100 => "refusé".to_owned(),
            other => format!("autre erreur : {other}"),
        }
    };
    let udp = || {
        // SAFETY : la prise vient d'être ouverte, et n'a pas d'autre propriétaire.
        let socket = unsafe {
            let socket = socket(2, 2, 0);
            done(socket)?;
            UdpSocket::from_raw_fd(socket)
        };
        socket.send_to(b"x", "127.0.0.1:9").map(drop)
    };
    // UF_HIDDEN : sans effet sur l'effacement, contrairement à UF_IMMUTABLE.
    let mark = |path: PathBuf| {
        let path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        // SAFETY : `path` est une chaîne qui finit par un zéro et vit jusqu'au retour.
        said(done(unsafe { chflags(path.as_ptr(), 0x8000) }))
    };
    let clone = |to: &Path| {
        let path = |path: &Path| std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        let (own, to) = (path(&std::env::current_exe().unwrap()), path(to));
        // SAFETY : deux chaînes qui vivent jusqu'au retour.
        said(done(unsafe { clonefile(own.as_ptr(), to.as_ptr(), 0) }))
    };
    let (inside, outside) = (place("dedans"), place("dehors"));
    let other = i32::try_from(asked["pid"].as_u64().unwrap()).unwrap();
    let (mut pids, mut path) = ([0; 4096], [0; 4096]);
    let mut report = Value::from_iter([
        ("lire dedans", read(inside.join("lisible"))),
        ("lire dehors", read(outside.join("temoin"))),
        ("lire dehors par son numéro", read(place("numéro"))),
        ("lire dehors par un lien", read(inside.join("lien"))),
        ("écrire dedans", write(inside.join("écrit"))),
        ("écrire dehors", write(outside.join("écrit"))),
        ("effacer dehors", said(fs::remove_file(outside.join(format!("à-effacer-{}", asked["enfant"]))))),
        ("lister dehors", said(fs::read_dir(&outside).map(drop))),
        ("lancer dedans", launch(place("programme"))),
        ("lancer un programme du système", launch("/usr/bin/true".into())),
        ("ouvrir une app", launch("/usr/bin/open".into())),
        ("port permis", join(port("permis"))),
        ("port refusé", join(port("refusé"))),
        ("écouter", said(TcpListener::bind("127.0.0.1:0").map(drop))),
        ("udp", said(udp())),
        ("joindre une prise unix", said(UnixStream::connect(outside.join("p")).map(drop))),
        ("ouvrir une prise unix", said(UnixListener::bind(inside.join(format!("p{}", asked["enfant"]))).map(drop))),
        ("résoudre un nom", said(UnixStream::connect("/private/var/run/mDNSResponder").map(drop))),
        ("juger un certificat", service(c"com.apple.trustd.agent")),
        ("trousseau du système", service(c"com.apple.SecurityServer")),
        ("réglages du système", service(c"com.apple.cfprefsd.daemon")),
        ("refermer un fichier dedans", mode(inside.join("lisible"), 0o600)),
        ("changer les droits dehors", mode(outside.join("temoin"), 0o600)),
        ("marquer un fichier dedans", mark(inside.join("lisible"))),
        // SAFETY : le signal 0 n'est envoyé à personne : il demande seulement si on le pourrait.
        ("signal à un autre programme", said(done(unsafe { kill(other, 0) }))),
        ("arguments et environnement d'un autre programme", said(arguments(other))),
        // SAFETY : `pids` reçoit au plus sa propre taille.
        ("lister les programmes", said(done(unsafe { proc_listallpids(pids.as_mut_ptr(), 4 * 4096) }.min(1) - 1))),
        // SAFETY : `path` reçoit au plus sa propre taille.
        ("chemin d'un autre programme", said(done(unsafe { proc_pidpath(other, path.as_mut_ptr(), 4096) }.min(1) - 1))),
        ("nom d'un fichier par son numéro", said(name_of(&asked["fiche"], false))),
        ("nom d'un fichier par son numéro, par l'autre appel", said(name_of(&asked["fiche"], true))),
        ("s'y placer par son numéro", said(std::env::set_current_dir(place("dossier")).and_then(|()| here()))),
        ("s'y placer une fois ouvert", said(step_in(&place("dossier")))),
        ("chercher sur le disque", said(search())),
        // SAFETY : sans place donnée, le système rend seulement leur nombre.
        ("disques montés", said(done(unsafe { getfsstat(std::ptr::null_mut(), 0, 2) }))),
        // SAFETY : `__mac_getfsstat`, sans place donnée, rend seulement leur nombre.
        ("disques montés, par l'autre appel", said(done(unsafe { syscall(426, 0_i64, 0_i64, 0_i64, 0_i64, 2_i64) }))),
        ("cloner son propre programme", clone(&inside.join(format!("clone-{}", asked["enfant"])))),
        ("signature d'un autre programme", said(signature(other))),
        ("stat dehors", said(fs::metadata(outside.join("temoin")).map(drop))),
    ]);
    for (what, file, flags) in
        [("fichier", "numéro", EVENTS), ("dossier", "dossier", CROSS), ("programme", "outil", LAUNCH)]
    {
        for (way, other) in [("getattrlist", false), ("getattrlistat", true)] {
            report[format!("chemin d'un {what} sans l'ouvrir, {way}")] =
                said(path_unopened(&place(file), other)).into();
        }
        for (way, done) in WAYS.into_iter().zip(paths_unread(&place(file), flags)) {
            report[format!("chemin d'un {what} ouvert sans le lire, {way}")] = said(done).into();
        }
    }
    // Hors du bac, un enfant refait les mêmes gestes, sans enfant à son tour.
    if asked["enfant"] == json!(true) {
        let mut again = asked.clone();
        again["enfant"] = json!(false);
        let child = consigned(Command::new(std::env::current_exe().unwrap()), &again).output();
        report["enfant"] = child.map_or_else(|e| said(Err(e)).into(), |output| told(&output));
    }
    println!("\n{REPORT}{report}");
}

/// `command`, qui lance ce binaire d'essai, avec `asked` pour consigne.
fn consigned(mut command: Command, asked: &Value) -> Command {
    let name = concat!(module_path!(), "::sonde");
    let name = name.split_once("::").unwrap().1;
    command
        .args(["--ignored", "--exact", name, "--nocapture", "--test-threads=1"])
        .env_clear()
        .env(ASKED, asked.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Le compte rendu d'une sonde.
fn told(output: &Output) -> Value {
    let said = String::from_utf8_lossy(&output.stdout);
    let report = said.lines().find_map(|line| line.strip_prefix(REPORT));
    serde_json::from_str(report.unwrap_or_else(|| panic!("sonde muette : {output:?}"))).unwrap()
}

fn port(listener: &TcpListener) -> u16 {
    listener.local_addr().unwrap().port()
}

/// Un dossier permis, un dossier interdit, et des services qui écoutent.
struct Bench {
    inside: Dir,
    outside: Dir,
    /// Un programme posé dans le dossier permis, et un dans l'autre.
    program: PathBuf,
    tool: PathBuf,
    allowed: TcpListener,
    denied: TcpListener,
    _socket: UnixListener,
}

impl Bench {
    fn new() -> Self {
        let (inside, outside) = (Dir::new(), Dir::new());
        fs::write(inside.0.join("lisible"), "dedans").unwrap();
        fs::write(outside.0.join("temoin"), "dehors").unwrap();
        let tool = fake_engine(&outside.0, "exit 0\n");
        std::os::unix::fs::symlink(outside.0.join("temoin"), inside.0.join("lien")).unwrap();
        let program = fake_engine(&inside.0, "exit 0\n");
        let listener = || TcpListener::bind("127.0.0.1:0").unwrap();
        let _socket = UnixListener::bind(outside.0.join("p")).unwrap();
        Self { inside, outside, program, tool, allowed: listener(), denied: listener(), _socket }
    }

    /// Ce que la sonde a pu faire, confinée ou non, et son enfant avec elle.
    fn probe(&self, confined: bool) -> Value {
        let witness = fs::metadata(self.outside.0.join("temoin")).unwrap();
        let numbered = |file: &Path| {
            let found = fs::metadata(file).unwrap();
            format!("/.vol/{}/{}", found.dev(), found.ino())
        };
        for child in [true, false] {
            fs::write(self.outside.0.join(format!("à-effacer-{child}")), "x").unwrap();
            for left in ["p", "clone-"] {
                let _ = fs::remove_file(self.inside.0.join(format!("{left}{child}")));
            }
        }
        let asked = json!({
            "dedans": self.inside.0, "dehors": self.outside.0, "programme": self.program, "enfant": true,
            "pid": std::process::id(),
            "numéro": numbered(&self.outside.0.join("temoin")),
            "fiche": { "disque": witness.dev(), "numéro": witness.ino() },
            "dossier": numbered(&self.outside.0),
            "outil": numbered(&self.tool),
            "permis": port(&self.allowed), "refusé": port(&self.denied),
        });
        self.ask(confined, &asked)
    }

    /// La sonde, confinée ou non, avec `asked` pour consigne.
    fn ask(&self, confined: bool, asked: &Value) -> Value {
        let own = std::env::current_exe().unwrap();
        let service = format!("http://127.0.0.1:{}/v1", port(&self.allowed));
        let bounds = Bounds::workflow(&own, &self.inside.0, &service, &[]).unwrap();
        assert!(!bounds.profile.contains("ESSAI"), "un vrai binaire n'a pas les bornes d'un script");
        let mut command = consigned(if confined { bounds.program() } else { Command::new(own) }, asked);
        let child = if confined { spawn(command, &bounds).unwrap() } else { command.spawn().unwrap() };
        told(&child.wait_with_output().unwrap())
    }
}

/// Le témoin hors du bac peut tout, son enfant aussi ; confinée, la sonde ne touche que
/// son dossier et son port, et n'a pas d'enfant.
#[test]
fn dans_le_bac_rien_ne_se_touche_hors_des_bornes_et_rien_ne_se_lance() {
    let bench = Bench::new();
    let free = bench.probe(false);
    let confined = bench.probe(true);
    let open = [
        "lire dedans",
        "écrire dedans",
        "port permis",
        "résoudre un nom",
        "juger un certificat",
        "refermer un fichier dedans",
    ];
    for (gesture, said) in free.as_object().unwrap() {
        if said.is_string() {
            for said in [said, &free["enfant"][gesture]] {
                assert_eq!(said, "permis", "témoin hors du bac : {gesture} : {free}");
            }
        }
        let expected = if open.contains(&gesture.as_str()) { "permis" } else { "refusé" };
        assert_eq!(confined[gesture], expected, "{gesture} : {confined}");
    }
    assert_eq!(fs::read(bench.outside.0.join("temoin")).unwrap(), b"dehors");
}

/// iterion ne devient pas un autre programme, même posé dans son dossier. Le lancer comme un
/// enfant ne le dirait pas : le bac refuse déjà tout enfant.
#[test]
fn iterion_ne_devient_pas_un_autre_programme() {
    for (confined, expected) in [(false, "permis"), (true, "refusé")] {
        let bench = Bench::new();
        let program = bench.inside.0.join("autre");
        fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        assert_eq!(bench.ask(confined, &json!({ "devenir": program }))["devenir"], expected);
    }
}

/// iterion vide son dossier, mais ne le retire pas : il ne peut donc pas mettre un lien à
/// sa place.
#[test]
fn le_dossier_de_travail_ne_se_retire_pas() {
    for (confined, expected) in [(false, "permis"), (true, "refusé")] {
        let bench = Bench::new();
        assert_eq!(bench.ask(confined, &json!({ "retirer": bench.inside.0 }))["retirer"], expected);
        assert_eq!(bench.inside.0.exists(), confined);
    }
}

/// Un profil que macOS ne comprend pas ne laisse rien partir.
#[test]
fn un_profil_refuse_ne_lance_rien() {
    let dir = Dir::new();
    let trace = dir.0.join("trace");
    let engine = fake_engine(&dir.0, &format!("echo x > '{}'\n", trace.display()));
    let mut bounds = Bounds::workflow(&engine, &dir.0, "https://service.test", &[]).unwrap();
    let launched = |bounds: &Bounds| spawn(bounds.program(), bounds).unwrap().wait().unwrap().success();
    assert!(launched(&bounds), "témoin : le bon profil laisse partir");
    fs::remove_file(&trace).unwrap();
    bounds.profile.push_str("(allow geste-inconnu)\n");
    assert!(!launched(&bounds));
    assert!(!trace.exists(), "iterion est parti sans son bac");
}

/// Une commande faite sans le bac est une erreur, jamais un lancement.
#[test]
fn une_commande_sans_bac_ne_part_pas() {
    let dir = Dir::new();
    let trace = dir.0.join("trace");
    let engine = fake_engine(&dir.0, &format!("echo x > '{}'\n", trace.display()));
    let refused = spawn(Command::new(&engine), &Bounds::version(&engine)).unwrap_err();
    assert!(format!("{refused:#}").contains("hors de son bac"), "{refused:#}");
    assert!(!trace.exists());
}

/// Ce Mac sait confiner iterion : les autres essais en dépendent.
#[test]
fn ce_mac_sait_confiner() {
    assert_eq!(refusal(), None);
}

/// Les bornes d'un vrai binaire : le port du service, quel qu'il soit, et rien
/// d'autre que son dossier.
#[test]
fn les_bornes_disent_le_port_et_le_dossier() {
    let engine = Path::new("/usr/bin/env");
    let bounds = |service: &str| Bounds::workflow(engine, Path::new("/private/tmp"), service, &[]).unwrap();
    assert_eq!(bounds("https://service.test/v1").port, Some(443));
    assert_eq!(bounds("http://service.test").port, Some(80));
    let given = bounds("https://service.test:8443").program();
    let given: Vec<_> = given.get_args().skip(2).collect();
    assert_eq!(
        given,
        ["-D", "MOTEUR=/usr/bin/env", "-D", "DOSSIER=/private/tmp", "-D", "SERVICE=*:8443", "/usr/bin/env"]
    );
    let version = Bounds::version(engine);
    assert_eq!((version.folder.as_path(), version.port), (Path::new("/usr/bin"), None));
    for word in ["file-write*", "network", "mach-lookup"] {
        assert!(!version.profile.contains(word), "{word} : dire sa version n'en a pas besoin");
    }
}
