//! Sur le vrai Windows : une sonde, lancée comme iterion l'est, dit ce qui lui est
//! permis. La sonde est ce binaire d'essai lui-même ([`sonde`]).

use std::{
    io::Read,
    net::{TcpListener, TcpStream},
    os::windows::fs::OpenOptionsExt,
    process::Stdio,
};

use serde_json::{Value, json};
use windows::Win32::{
    Security::{GetTokenInformation, TOKEN_QUERY, TokenCapabilities},
    System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_TERMINATE},
};

use super::{
    super::{leftovers, workflow::tests::Dir},
    *,
};

/// Ce que la sonde doit tenter, en JSON.
const ASKED: &str = "ALPAGA_ESSAI_SONDE";
/// Ce qui précède son compte rendu, au milieu des sorties du banc d'essai.
const REPORT: &str = "SONDE ";
/// Un secret du gestionnaire d'identifiants, là où Alpaga range la session.
const SECRET: (&str, &str) = ("alpaga-essai-conteneur", "essai");

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(root: isize, name: *const u16, options: u32, access: u32, key: *mut isize) -> i32;
    fn RegCloseKey(key: isize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetErrorMode(mode: u32) -> u32;
}

/// Ouvre en lecture les variables d'environnement de l'agent, là où Windows les garde.
fn variables() -> io::Result<()> {
    let (current_user, read) = (0x8000_0001_u32.cast_signed() as isize, 0x0002_0019);
    let (name, mut key) = (HSTRING::from("Environment"), 0);
    // SAFETY : une chaîne qui vit jusqu'au retour ; `key` vient d'être ouverte pour nous.
    let code = unsafe {
        let code = RegOpenKeyExW(current_user, name.as_ptr(), 0, read, &raw mut key);
        if code == 0 { RegCloseKey(key) } else { code }
    };
    if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code)) }
}

/// Tente ce que [`ASKED`] demande et dit le résultat de chaque geste. Lancée
/// par [`Bench::probe`] ; seule, elle ne fait rien.
#[test]
#[ignore = "sonde lancée par les autres essais"]
fn sonde() {
    let Some(asked) = std::env::var_os(ASKED) else { return };
    let asked: Value = serde_json::from_str(asked.to_str().unwrap()).unwrap();
    let place = |name: &str| PathBuf::from(asked[name].as_str().unwrap_or_default());
    let said = |done: io::Result<()>| match done {
        Ok(()) => "permis".to_owned(),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => "refusé".to_owned(),
        Err(e) => format!("autre erreur : {e}"),
    };
    let read = |path: PathBuf| said(fs::read(path).map(drop));
    let write = |path: PathBuf| said(fs::write(path, "x"));
    let launch = |path: PathBuf| said(Command::new(path).stdin(Stdio::piped()).output().map(drop));
    let port = u16::try_from(asked["port"].as_u64().unwrap()).unwrap();
    // Windows ne refuse pas une adresse du poste : il laisse la demande sans réponse.
    let join = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(1));
    // Changer les droits d'un dossier : WRITE_DAC, et de quoi ouvrir un dossier.
    let close = |path: PathBuf| {
        said(fs::OpenOptions::new().access_mode(0x0004_0000).custom_flags(0x0200_0000).open(path).map(drop))
    };
    let kill = |pid: u32| {
        // SAFETY : un processus ouvert, puis refermé sans rien lui faire.
        let opened = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) };
        // SAFETY : il vient d'être ouvert pour nous.
        let opened = opened.map(|open| drop(unsafe { OwnedHandle::from_raw_handle(open.0) }));
        said(opened.map_err(|_| io::Error::last_os_error()))
    };
    let (inside, outside) = (place("dedans"), place("dehors"));
    let secret = keyring::Entry::new(SECRET.0, SECRET.1).unwrap().get_password();
    let mut report = Value::from_iter([
        ("lire dedans", read(inside.join("lisible"))),
        ("écrire dedans", write(inside.join("écrit"))),
        ("changer les droits dedans", close(inside.clone())),
        ("lancer dedans", launch(inside.join("programme.exe"))),
        ("lancer un programme de Windows", launch(system().join("whoami.exe"))),
        ("écrire ses fichiers temporaires", write(std::env::temp_dir().join("alpaga-essai-écrit"))),
        ("lire dehors", read(outside.join("temoin"))),
        ("écrire dehors", write(outside.join("écrit"))),
        ("effacer dehors", said(fs::remove_file(outside.join(format!("à-effacer-{}", asked["enfant"]))))),
        ("lister dehors", said(fs::read_dir(&outside).map(drop))),
        ("stat dehors", said(fs::metadata(outside.join("temoin")).map(drop))),
        ("écrire à côté d'iterion", write(std::env::current_exe().unwrap().with_file_name("écrit"))),
        ("joindre un programme du poste", if join.is_ok() { "permis" } else { "refusé" }.to_owned()),
        ("lire les variables de l'agent", said(variables())),
        ("lire le trousseau", if secret.is_ok() { "permis" } else { "refusé" }.to_owned()),
        ("arrêter un autre programme", kill(u32::try_from(asked["pid"].as_u64().unwrap()).unwrap())),
    ]);
    report["capacités"] = json!(capabilities());
    // L'enfant refait les mêmes gestes, sans enfant à son tour.
    if asked["enfant"] == json!(true) {
        let mut again = asked.clone();
        again["enfant"] = json!(false);
        let mut child = consigned(&std::env::current_exe().unwrap(), "sonde", &again);
        report["enfant"] = told(&child.stdin(Stdio::piped()).output().unwrap().stdout);
    }
    println!("\n{REPORT}{report}");
}

/// Là où Windows range ses programmes.
fn system() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32")
}

/// Combien de capacités Windows a données à ce processus. Internet en est une.
fn capabilities() -> u32 {
    let (mut token, mut said, mut length) = (HANDLE::default(), [0_u32; 256], 0);
    // SAFETY : `said` reçoit au plus sa propre taille ; Windows y met d'abord leur nombre.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).unwrap();
        let _token = OwnedHandle::from_raw_handle(token.0);
        let place = Some(said.as_mut_ptr().cast());
        GetTokenInformation(token, TokenCapabilities, place, size(&said), &mut length).unwrap();
    }
    said[0]
}

/// Un programme qui en lance un autre, puis dort : tous deux gardent la sortie.
#[test]
#[ignore = "sonde lancée par les autres essais"]
fn dormeuse() {
    let Some(asked) = std::env::var_os(ASKED) else { return };
    if asked == "true" {
        let mut child = consigned(&std::env::current_exe().unwrap(), "dormeuse", &json!(false));
        let mut child = child.stdin(Stdio::piped()).spawn().unwrap();
        println!("\n{REPORT}{{}}");
        child.wait().unwrap();
    } else {
        std::thread::sleep(Duration::from_secs(120));
    }
}

/// `program`, une copie de ce binaire d'essai, avec l'essai `name` et sa consigne.
fn consigned(program: &Path, name: &str, asked: &Value) -> Command {
    let module = module_path!().split_once("::").unwrap().1;
    let mut command = Command::new(program);
    command
        .args(["--ignored", "--exact", &format!("{module}::{name}"), "--nocapture", "--test-threads=1"])
        .env_clear()
        .env(ASKED, asked.to_string());
    for name in ["SystemRoot", "windir", "TEMP", "TMP", "LOCALAPPDATA"] {
        command.env(name, std::env::var_os(name).unwrap_or_default());
    }
    command
}

/// Le compte rendu d'une sonde.
fn told(said: &[u8]) -> Value {
    let said = String::from_utf8_lossy(said);
    let report = said.lines().find_map(|line| line.strip_prefix(REPORT));
    serde_json::from_str(report.unwrap_or_else(|| panic!("sonde muette : {said}"))).unwrap()
}

/// Un dossier permis, un dossier interdit, et un service qui écoute.
struct Bench {
    inside: Dir,
    outside: Dir,
    /// Le dossier d'iterion, dont la sonde tient la place.
    home: Dir,
    service: TcpListener,
}

impl Bench {
    fn new() -> Self {
        let (inside, outside, home) = (Dir::new(), Dir::new(), Dir::new());
        fs::write(inside.0.join("lisible"), "dedans").unwrap();
        fs::write(outside.0.join("temoin"), "dehors").unwrap();
        fs::copy(system().join("whoami.exe"), inside.0.join("programme.exe")).unwrap();
        let bench = Self { inside, outside, home, service: TcpListener::bind("127.0.0.1:0").unwrap() };
        fs::copy(std::env::current_exe().unwrap(), bench.engine()).unwrap();
        bench
    }

    fn engine(&self) -> PathBuf {
        self.home.0.join("sonde.exe")
    }

    /// L'essai `name`, dans le conteneur.
    fn confined(&self, name: &str, asked: &Value) -> Running {
        let mut command = consigned(&self.engine(), name, asked);
        command.current_dir(&self.home.0);
        spawn(command, &Bounds::workflow(&self.engine(), &self.inside.0, "https://service.test", &[]).unwrap()).unwrap()
    }

    /// Ce que la sonde a pu faire, confinée ou non, et son enfant avec elle.
    fn probe(&self, confined: bool) -> Value {
        for child in [true, false] {
            fs::write(self.outside.0.join(format!("à-effacer-{child}")), "x").unwrap();
        }
        let asked = json!({
            "dedans": self.inside.0, "dehors": self.outside.0, "enfant": true, "pid": std::process::id(),
            "port": self.service.local_addr().unwrap().port(),
        });
        if !confined {
            return told(&consigned(&self.engine(), "sonde", &asked).stdin(Stdio::piped()).output().unwrap().stdout);
        }
        let mut child = self.confined("sonde", &asked);
        let mut said = Vec::new();
        child.stdout.take().unwrap().read_to_end(&mut said).unwrap();
        assert!(child.wait().unwrap().success());
        told(&said)
    }
}

/// Le témoin hors du conteneur peut tout ; dedans, la sonde ne touche que son dossier,
/// et l'enfant qu'elle lance pas davantage.
#[test]
fn dans_le_conteneur_rien_ne_se_touche_hors_des_bornes_ni_par_un_enfant() {
    let bench = Bench::new();
    let secret = keyring::Entry::new(SECRET.0, SECRET.1).unwrap();
    secret.set_password("factice").unwrap();
    let (free, confined) = (bench.probe(false), bench.probe(true));
    secret.delete_credential().unwrap();
    let open = ["lire dedans", "écrire dedans", "écrire ses fichiers temporaires", "lancer un programme de Windows"];
    for (gesture, said) in free.as_object().unwrap().iter().filter(|(_, said)| said.is_string()) {
        for said in [said, &free["enfant"][gesture]] {
            assert_eq!(said, "permis", "témoin hors du conteneur : {gesture} : {free}");
        }
        let expected = if open.contains(&gesture.as_str()) { "permis" } else { "refusé" };
        for who in [&confined, &confined["enfant"]] {
            assert_eq!(who[gesture], expected, "{gesture} : {confined}");
        }
    }
    assert_eq!((&free["capacités"], &confined["capacités"]), (&json!(0), &json!(1)), "internet, et lui seul");
    assert_eq!(fs::read(bench.outside.0.join("temoin")).unwrap(), b"dehors");
}

/// Sans appel graphique, pas d'écran, de fenêtres ni de presse-papiers : un programme qui
/// en a besoin ne démarre même pas.
#[test]
fn un_programme_graphique_ne_demarre_pas() {
    const DLL_INIT_FAILED: u32 = 0xC000_0142;
    // Sinon, Windows peut montrer cet échec à l'écran, et attendre qu'on le ferme.
    // SAFETY : `SEM_FAILCRITICALERRORS`, dont les programmes lancés ensuite héritent.
    unsafe { SetErrorMode(1) };
    let home = Dir::new();
    for (name, code) in [("sonde.exe", 0), ("iterion.exe", DLL_INIT_FAILED)] {
        let engine = home.0.join(name);
        fs::copy(system().join("whoami.exe"), &engine).unwrap();
        let bounds = Bounds::version(&engine);
        let mut command = bounds.program();
        command.env_clear().env("SystemRoot", std::env::var_os("SystemRoot").unwrap()).current_dir(&home.0);
        let done = spawn(command, &bounds).unwrap().wait().unwrap();
        assert_eq!(done.code().map(i32::cast_unsigned), Some(code), "{name}");
    }
}

/// iterion met ses fichiers temporaires dans le dossier de son conteneur : il part avec
/// lui, et celui d'un plantage au ménage suivant.
#[test]
fn le_conteneur_part_avec_son_dossier() {
    // Personne d'autre n'en a un tant que nous tenons le verrou.
    let _alone = alone(&ALONE);
    for crashed in [false, true] {
        let container = Container::new().unwrap();
        let folder = packages().unwrap().join(container.name.to_os_string());
        assert!(left().unwrap().contains(&container.name), "témoin : un conteneur, un dossier");
        fs::write(folder.join("AC").join("Temp").join("message"), "en clair").unwrap();
        if crashed {
            std::mem::forget(container);
            // Un autre essai peut en laisser un qui résiste.
            let _ = forget_left();
        } else {
            drop(container);
        }
        let started = Instant::now();
        while folder.exists() {
            assert!(started.elapsed() < ENDING, "le dossier du conteneur reste");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Ferme des dossiers dans celui que [`ASKED`] nomme, et dans celui du conteneur.
#[test]
#[ignore = "sonde lancée par les autres essais"]
fn fermeuse() {
    let Some(asked) = std::env::var_os(ASKED) else { return };
    let asked: Value = serde_json::from_str(asked.to_str().unwrap()).unwrap();
    for place in [PathBuf::from(asked.as_str().unwrap()), std::env::temp_dir()] {
        leftovers::tests::trap(&place);
    }
    println!("\n{REPORT}{{}}");
}

/// iterion peut fermer un dossier qu'il crée : ses messages partent quand même, et ce qu'il a
/// mis dans le dossier de son conteneur aussi.
#[test]
fn ce_qu_iterion_ferme_s_efface() {
    let bench = Bench::new();
    let mut child = bench.confined("fermeuse", &json!(bench.inside.0));
    let mut said = Vec::new();
    child.stdout.take().unwrap().read_to_end(&mut said).unwrap();
    child.wait().unwrap();
    told(&said);
    let container = packages().unwrap().join(child._container.name.to_os_string());
    for place in [&bench.inside.0, &container.join("AC").join("Temp")] {
        // Pas une lecture : un administrateur, sous Git Bash, liste même un dossier fermé.
        let refused = fs::write(place.join("0-fermé").join("autre"), "").map_err(|e| e.kind());
        assert_eq!(refused, Err(io::ErrorKind::PermissionDenied), "témoin : fermé à l'agent, {place:?}");
    }
    let started = Instant::now();
    drop(child);
    assert!(started.elapsed() < ENDING, "effacé sans attendre la limite");
    assert!(!container.exists());
    leftovers::erase(std::slice::from_ref(&bench.inside.0)).unwrap();
    assert!(!bench.inside.0.exists());
}

/// Un ancien conteneur qui résiste n'empêche pas d'effacer les suivants.
#[test]
fn un_ancien_conteneur_qui_resiste_n_arrete_pas_les_autres() {
    let _alone = alone(&ALONE);
    let [held, next] = [0, 1].map(|rank| packages().unwrap().join(format!("{NAMES}{rank}-{}", std::process::id())));
    for folder in [&held, &next] {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("message"), "en clair").unwrap();
    }
    // Windows efface lui-même le reste, sauf un dossier fermé.
    leftovers::tests::trap(&next);
    let file = fs::File::options().read(true).share_mode(0).open(held.join("message")).unwrap();
    assert!(forget_left().is_err());
    assert_eq!((held.exists(), next.exists()), (true, false));
    drop(file);
    // Un autre essai peut en laisser un qui résiste.
    let _ = forget_left();
    assert!(!held.exists());
}

/// Arrêté, iterion emporte ce qu'il a lancé : personne ne garde plus ses sorties.
#[test]
fn l_arret_emporte_les_descendants() {
    let bench = Bench::new();
    let mut child = bench.confined("dormeuse", &json!(true));
    let mut stdout = child.stdout.take().unwrap();
    let mut said = String::new();
    while !said.contains(REPORT) {
        let mut some = [0; 256];
        let count = stdout.read(&mut some).unwrap();
        assert!(count > 0, "fini trop tôt : {said}");
        said.push_str(&String::from_utf8_lossy(&some[..count]));
    }
    assert!(child.try_wait().unwrap().is_none());
    assert!(child.left() >= 2, "témoin : iterion et son enfant");
    let started = Instant::now();
    child.kill().unwrap();
    child.wait().unwrap();
    stdout.read_to_end(&mut Vec::new()).unwrap();
    assert!(started.elapsed() < Duration::from_secs(30), "un descendant garde la sortie");
}

/// Un programme qui n'existe pas : une erreur, et le conteneur ne reste pas pris.
#[test]
fn un_lancement_impossible_est_une_erreur() {
    let dir = Dir::new();
    let bounds = Bounds::version(&dir.0.join("absent.exe"));
    for _ in 0..2 {
        let mut command = bounds.program();
        command.current_dir(&dir.0);
        assert!(spawn(command, &bounds).is_err());
    }
}

fn letters(runs: &Path) -> usize {
    (b'A'..=b'Z')
        .filter(|letter| {
            shown(&HSTRING::from(format!("{}:", char::from(*letter)))).is_some_and(|target| below(&target, runs))
        })
        .count()
}

/// La lettre montre le dossier le temps du lancement, et celle d'un plantage se retire
/// au lancement suivant.
#[test]
fn la_lettre_montre_le_dossier_puis_se_retire() {
    let runs = Dir::new();
    let (crashed, work) = (runs.0.join("planté"), runs.0.join("suivant"));
    for folder in [&crashed, &work] {
        fs::create_dir(folder).unwrap();
    }
    fs::write(work.join("fichier"), "dedans").unwrap();
    std::mem::forget(View::new(&crashed).unwrap());
    assert_eq!(letters(&runs.0), 1, "témoin : la lettre du plantage reste");
    let view = View::new(&work).unwrap();
    assert_eq!(letters(&runs.0), 1, "celle du plantage est retirée");
    let letter = view.name.to_string().as_bytes()[0];
    let free = |letter: u8| shown(&HSTRING::from(format!("{}:", char::from(letter)))).is_none();
    assert!(!(letter + 1..=b'Z').any(free), "la dernière libre, loin de celles des clés USB");
    assert_eq!(fs::read(view.root().join("fichier")).unwrap(), b"dedans");
    let root = view.root();
    drop(view);
    assert_eq!(letters(&runs.0), 0);
    assert!(!root.join("fichier").exists());
}

/// Les arguments arrivent tels quels, guillemets et barres compris.
#[test]
fn la_ligne_de_commande_se_relit_a_l_identique() {
    let mut command = Command::new(r"C:\a b\iterion.exe");
    command.args([r#"dit "oui""#, r"X:\", "", r#"\"#, "é=1"]);
    let line = String::from_utf16(&line(&command)).unwrap();
    assert_eq!(line, "\"C:\\a b\\iterion.exe\" \"dit \\\"oui\\\"\" \"X:\\\\\" \"\" \"\\\\\" \"é=1\"\0");
}
