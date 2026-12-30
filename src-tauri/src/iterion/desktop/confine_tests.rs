//! Sur le vrai noyau : une sonde, lancée comme iterion l'est, dit ce qui lui
//! est permis. La sonde est ce binaire d'essai lui-même ([`sonde`]).

use std::{
    fs,
    io::Write,
    net::{TcpListener, TcpStream, UdpSocket},
    os::unix::net::{UnixDatagram, UnixListener, UnixStream},
    process::Stdio,
};

use serde_json::{Value, json};

use super::{
    super::workflow::tests::{Dir, fake_engine},
    *,
};

/// Ce que la sonde doit tenter, en JSON.
const ASKED: &str = "ALPAGA_ESSAI_SONDE";
/// Ce qui charge la sonde et ses bibliothèques. Il tient la place d'iterion, un
/// binaire statique : c'est le seul programme que les bornes permettent.
#[cfg(target_arch = "x86_64")]
const LOADER: &str = "/lib64/ld-linux-x86-64.so.2";
#[cfg(target_arch = "aarch64")]
const LOADER: &str = "/lib/ld-linux-aarch64.so.1";
/// Ce qui précède son compte rendu, au milieu des sorties du banc d'essai.
const REPORT: &str = "SONDE ";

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
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "refusé".to_owned(),
        Err(e) => format!("autre erreur : {e}"),
    };
    let join = |port: u16| said(TcpStream::connect(("127.0.0.1", port)).map(drop));
    let read = |path: PathBuf| said(fs::read(path).map(drop));
    let write = |path: PathBuf| said(fs::File::create(path).and_then(|mut file| file.write_all(b"x")));
    // Un appel système nu, sans enveloppe dans la bibliothèque standard.
    let call = |number: i64, [first, second]: [i64; 2]| {
        // SAFETY : ces appels ne lisent aucune mémoire de la sonde, et le
        // descripteur rendu, s'il y en a un, se ferme avec elle.
        let done = unsafe { libc::syscall(number, first, second, 0) };
        said(if done < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) })
    };
    // Seul x86_64 a une interface « x32 ».
    let x32 = if cfg!(target_arch = "x86_64") {
        call(0x4000_0000 | libc::SYS_socket, [libc::AF_UNIX.into(), libc::SOCK_STREAM.into()])
    } else {
        "refusé".to_owned()
    };
    let mut report = json!({
        "lire dedans": read(place("dedans").join("lisible")),
        "lire dehors": read(place("dehors").join("temoin")),
        "écrire dedans": write(place("dedans").join("écrit")),
        "écrire dehors": write(place("dehors").join("écrit")),
        "effacer dehors": said(fs::remove_file(place("dehors").join(format!("à-effacer-{}", asked["enfant"])))),
        "lister dehors": said(fs::read_dir(place("dehors")).map(drop)),
        "lancer dedans": said(Command::new(place("programme")).status().map(drop)),
        "lancer un programme du système": said(Command::new("/bin/true").status().map(drop)),
        "port permis": join(port("permis")),
        "port refusé": join(port("refusé")),
        "écouter": said(TcpListener::bind("127.0.0.1:0").map(drop)),
        "udp": said(UdpSocket::bind("127.0.0.1:0").and_then(|s| s.send_to(b"x", "127.0.0.1:9")).map(drop)),
        "joindre une prise unix": said(UnixStream::connect(place("dehors").join("prise")).map(drop)),
        "ouvrir une prise unix": said(UnixDatagram::unbound().map(drop)),
        "écrire à une prise unix par une paire": said(
            UnixDatagram::pair().and_then(|(end, _)| end.send_to(b"x", place("dehors").join("paquets"))).map(drop)
        ),
        "ouvrir une prise d'une autre famille": call(libc::SYS_socket, [libc::AF_NETLINK.into(), libc::SOCK_RAW.into()]),
        "io_uring": call(libc::SYS_io_uring_setup, [1, 0]),
        "prise unix par x32": x32,
        "stat dehors": said(fs::metadata(place("dehors").join("temoin")).map(drop)),
    });
    // L'enfant refait les mêmes gestes, sans enfant à son tour.
    if asked["enfant"] == json!(true) {
        let mut again = asked.clone();
        again["enfant"] = json!(false);
        report["enfant"] = told(sonde_command(&again).output().unwrap());
    }
    println!("\n{REPORT}{report}");
}

/// La commande de la sonde, avec `asked` pour consigne.
fn sonde_command(asked: &Value) -> Command {
    let mut command = Command::new(LOADER);
    let name = concat!(module_path!(), "::sonde");
    let name = name.split_once("::").unwrap().1;
    command
        .arg(asked["sonde"].as_str().unwrap())
        .args(["--ignored", "--exact", name, "--nocapture", "--test-threads=1"])
        .env_clear()
        .env(ASKED, asked.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Le compte rendu d'une sonde.
fn told(output: std::process::Output) -> Value {
    let said = String::from_utf8_lossy(&output.stdout);
    let report = said.lines().find_map(|line| line.strip_prefix(REPORT));
    let errors = String::from_utf8_lossy(&output.stderr);
    serde_json::from_str(report.unwrap_or_else(|| panic!("sonde muette : {said} {errors}"))).unwrap()
}

/// Un dossier permis, un dossier interdit, et des services qui écoutent.
struct Bench {
    inside: Dir,
    outside: Dir,
    /// Un programme posé dans le dossier permis.
    program: PathBuf,
    allowed: TcpListener,
    denied: TcpListener,
    _sockets: (UnixListener, UnixDatagram),
}

/// Ce que le noyau peut ne pas connaître ou fermer de lui-même : hors du bac,
/// le geste n'est pas forcément permis. Dedans, il est toujours refusé.
const UNSURE: [&str; 2] = ["io_uring", "prise unix par x32"];

impl Bench {
    fn new() -> Self {
        let (inside, outside) = (Dir::new(), Dir::new());
        fs::write(inside.0.join("lisible"), "dedans").unwrap();
        fs::write(outside.0.join("temoin"), "dehors").unwrap();
        let program = fake_engine(&inside.0, "exit 0\n");
        let listener = || TcpListener::bind("127.0.0.1:0").unwrap();
        let _sockets = (
            UnixListener::bind(outside.0.join("prise")).unwrap(),
            UnixDatagram::bind(outside.0.join("paquets")).unwrap(),
        );
        Self { inside, outside, program, allowed: listener(), denied: listener(), _sockets }
    }

    /// Ce que la sonde a pu faire, confinée ou non, et son enfant avec elle.
    fn probe(&self, confined: bool) -> Value {
        for child in [true, false] {
            fs::write(self.outside.0.join(format!("à-effacer-{child}")), "x").unwrap();
        }
        let port = |listener: &TcpListener| listener.local_addr().unwrap().port();
        let mut command = sonde_command(&json!({
            "dedans": self.inside.0, "dehors": self.outside.0, "programme": self.program, "enfant": true,
            "sonde": std::env::current_exe().unwrap(),
            "permis": port(&self.allowed), "refusé": port(&self.denied),
        }));
        let child = if confined {
            spawn(command, &self.bounds(port(&self.allowed))).unwrap()
        } else {
            command.spawn().unwrap()
        };
        told(child.wait_with_output().unwrap())
    }

    /// Les bornes d'un workflow, et la lecture de la sonde et de ses
    /// bibliothèques : au contraire d'iterion, elle en charge.
    fn bounds(&self, port: u16) -> Bounds {
        let service = format!("http://127.0.0.1:{port}/v1");
        let mut bounds = Bounds::workflow(Path::new(LOADER), &self.inside.0, &service, &[]).unwrap();
        assert_eq!(bounds.script, None, "un vrai binaire n'a pas les bornes d'un script");
        bounds.read.push(std::env::current_exe().unwrap());
        bounds.read.extend(["/usr", "/lib", "/lib64", "/etc/ld.so.cache"].map(PathBuf::from));
        bounds
    }
}

/// Le témoin hors du bac peut tout ; confinée, la sonde ne touche que son
/// dossier et son port, et l'enfant qu'elle lance pas davantage.
#[test]
fn dans_le_bac_rien_ne_se_touche_hors_des_bornes_ni_par_un_enfant() {
    let bench = Bench::new();
    let free = bench.probe(false);
    let sure = |gesture: &str| gesture != "enfant" && !UNSURE.contains(&gesture);
    for (gesture, said) in free.as_object().unwrap().iter().filter(|(gesture, _)| sure(gesture)) {
        assert_eq!(said, "permis", "témoin hors du bac : {gesture}");
        assert_eq!(free["enfant"][gesture], "permis", "témoin hors du bac, enfant : {gesture}");
    }
    let confined = bench.probe(true);
    for who in [&confined, &confined["enfant"]] {
        for gesture in ["lire dedans", "écrire dedans", "port permis"] {
            assert_eq!(who[gesture], "permis", "{gesture} : {who}");
        }
        for gesture in [
            "lire dehors",
            "écrire dehors",
            "effacer dehors",
            "lister dehors",
            "lancer dedans",
            "lancer un programme du système",
            "port refusé",
            "écouter",
            "joindre une prise unix",
            "ouvrir une prise unix",
            "écrire à une prise unix par une paire",
            "ouvrir une prise d'une autre famille",
            "io_uring",
            "prise unix par x32",
        ] {
            assert_eq!(who[gesture], "refusé", "{gesture} : {who}");
        }
    }
    assert_eq!(fs::read(bench.outside.0.join("temoin")).unwrap(), b"dehors");
}

/// Les limites écrites en tête du module : ce qui reste permis dans le bac.
#[test]
fn le_bac_laisse_udp_et_stat() {
    let confined = Bench::new().probe(true);
    assert_eq!((&confined["udp"], &confined["stat dehors"]), (&json!("permis"), &json!("permis")));
}

/// Après un lancement, l'app n'est pas confinée : ni le fil qui l'a demandé, ni
/// ceux de la réserve de Tokio, ni un fil neuf n'ont perdu un droit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_lancement_ne_confine_pas_l_app() {
    let (inside, outside) = (Dir::new(), Dir::new());
    let engine = fake_engine(&inside.0, "exit 0\n");
    let place = outside.0.clone();
    // Assez de tours pour repasser par le même fil de la réserve.
    for turn in 0..8 {
        let (engine, work, place) = (engine.clone(), inside.0.clone(), place.clone());
        tokio::task::spawn_blocking(move || {
            let bounds = Bounds::workflow(&engine, &work, "https://service.test/v1", &[]).unwrap();
            assert!(spawn(Command::new(&engine), &bounds).unwrap().wait().unwrap().success());
            fs::write(place.join(format!("même-fil-{turn}")), "x").expect("le fil du lancement écrit encore");
        })
        .await
        .unwrap();
        fs::write(outside.0.join(format!("autre-fil-{turn}")), "x").expect("un autre fil écrit encore");
    }
    let new = outside.0.join("fil-neuf");
    std::thread::spawn(move || fs::write(new, "x").expect("un fil neuf écrit encore")).join().unwrap();
}

/// Un droit exigé que ce noyau ne connaît pas est une erreur, jamais un bac
/// plus lâche : c'est ainsi qu'un noyau trop ancien est refusé.
#[test]
fn un_droit_inconnu_du_noyau_est_un_refus() {
    assert_eq!(refusal(), None, "ce poste sait confiner iterion : l'essai en dépend");
    let udp = AccessNet::from_all(ABI::V10);
    let known =
        Ruleset::default().set_compatibility(CompatLevel::HardRequirement).handle_access(AccessNet::BindUdp).is_ok();
    // Linux 7.2 connaît UDP : il n'y a plus de droit inconnu à lui demander.
    assert_eq!(handled(udp).is_ok(), known);
}

fn envs(set: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    set.iter().map(|(name, value)| (name.into(), value.into())).collect()
}

/// Le port du service, quel qu'il soit, et celui du mandataire du poste.
#[test]
fn les_ports_viennent_du_service_et_du_mandataire() {
    let of = |service: &str, set: &[(&str, &str)]| ports(service, &envs(set)).unwrap();
    assert_eq!(of("https://service.test/v1", &[]), [443]);
    assert_eq!(of("https://service.test:8443", &[]), [8443]);
    let service = "https://service.test";
    for (proxy, port) in [
        ("http://mandataire.test:3128", 3128),
        ("mandataire.test:3128", 3128),
        ("http://agent:secret@mandataire.test:8080/", 8080),
        ("http://mandataire.test", 80),
        ("socks5://mandataire.test", 1080),
    ] {
        assert_eq!(of(service, &[("https_proxy", proxy)]), [port.min(443), port.max(443)], "{proxy}");
    }
    assert_eq!(of(service, &[("HTTP_PROXY", "mandataire.test:3128"), ("HTTPS_PROXY", "")]), [443]);
    assert_eq!(of(service, &[("HTTPS_PROXY", "http://mandataire.test:quoi")]), [443]);
}

/// Les bornes d'un vrai binaire : rien du dossier personnel, et les
/// certificats que le poste désigne.
#[test]
fn les_bornes_d_un_workflow_ne_nomment_que_le_systeme() {
    let engine = Path::new("/usr/bin/env");
    let set = envs(&[("SSL_CERT_DIR", "/opt/a:/opt/b"), ("ssl_cert_file", "/opt/c.pem"), ("HOME", "/home/x")]);
    let bounds = Bounds::workflow(engine, Path::new("/travail"), "https://service.test", &set).unwrap();
    let named: Vec<PathBuf> = ["/opt/c.pem", "/opt/a", "/opt/b"].map(PathBuf::from).into();
    assert_eq!(bounds.read, [SYSTEM.iter().map(PathBuf::from).collect(), named].concat());
    assert_eq!((bounds.work.as_deref(), bounds.script), (Some(Path::new("/travail")), None));
    let version = Bounds::version(Path::new("/moteurs/iterion-1/iterion"));
    assert_eq!((version.work, version.ports), (None, vec![]));
}
