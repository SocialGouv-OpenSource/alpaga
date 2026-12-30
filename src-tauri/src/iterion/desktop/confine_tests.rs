//! Sur le vrai noyau : une sonde, lancée comme iterion l'est, dit ce qui lui
//! est permis. La sonde est ce binaire d'essai lui-même ([`sonde`]).

use std::{
    ffi::CString,
    fs::{self, Permissions},
    io::{ErrorKind, Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    os::{
        fd::FromRawFd,
        unix::{
            ffi::OsStringExt,
            fs::PermissionsExt,
            net::{UnixDatagram, UnixListener, UnixStream},
        },
    },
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
/// `fchmodat2`, que `libc` ne nomme pas pour tous les processeurs.
const FCHMODAT2: libc::c_long = 452;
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
        // Landlock refuse par « Permission denied », le filtre par « Function not implemented ».
        Err(e) if matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::Unsupported) => "refusé".to_owned(),
        Err(e) => format!("autre erreur : {e}"),
    };
    let join = |port: u16| said(TcpStream::connect(("127.0.0.1", port)).map(drop));
    let read = |path: PathBuf| said(fs::read(path).map(drop));
    let write = |path: PathBuf| said(fs::File::create(path).and_then(|mut file| file.write_all(b"x")));
    let outside = CString::new(place("dehors").join("temoin").into_os_string().into_vec()).unwrap();
    // Un appel système nu, sans enveloppe dans la bibliothèque standard.
    let call = |number: i64, [a, b, c, d]: [i64; 4]| {
        // SAFETY : le seul pointeur donné est celui de `outside`, une chaîne qui
        // vit jusqu'à la fin de la sonde ; un descripteur rendu se ferme avec elle.
        let done = unsafe { libc::syscall(number, a, b, c, d, 0, 0) };
        said(if done < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) })
    };
    let udp = || {
        // SAFETY : la prise vient d'être ouverte, et n'a pas d'autre propriétaire.
        let socket = unsafe {
            let socket = libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0);
            if socket < 0 {
                return Err(std::io::Error::last_os_error());
            }
            UdpSocket::from_raw_fd(socket)
        };
        socket.send_to(b"x", "127.0.0.1:9").map(drop)
    };
    let mode = |mode: u32| said(fs::set_permissions(place("dehors").join("temoin"), Permissions::from_mode(mode)));
    let (own, parent) = (i64::from(std::process::id()), i64::from(std::os::unix::process::parent_id()));
    // SAFETY : getpgrp ne prend rien et ne touche à rien.
    let group = i64::from(unsafe { libc::getpgrp() });
    let witness = outside.as_ptr() as i64;
    let (inet, stream) = (i64::from(libc::AF_INET), i64::from(libc::SOCK_STREAM));
    let mut report = Value::from_iter([
        ("lire dedans", read(place("dedans").join("lisible"))),
        ("lire dehors", read(place("dehors").join("temoin"))),
        ("écrire dedans", write(place("dedans").join("écrit"))),
        ("écrire dehors", write(place("dehors").join("écrit"))),
        ("effacer dehors", said(fs::remove_file(place("dehors").join(format!("à-effacer-{}", asked["enfant"]))))),
        ("lister dehors", said(fs::read_dir(place("dehors")).map(drop))),
        ("lancer dedans", said(Command::new(place("programme")).status().map(drop))),
        ("lancer un programme du système", said(Command::new("/bin/true").status().map(drop))),
        ("port permis", join(port("permis"))),
        ("port refusé", join(port("refusé"))),
        // Le plus souvent sans personne derrière : seul le refus du bac compte.
        ("port des noms", join(53)),
        ("écouter", said(TcpListener::bind("127.0.0.1:0").map(drop))),
        ("udp", said(udp())),
        ("joindre une prise unix", said(UnixStream::connect(place("dehors").join("prise")).map(drop))),
        ("ouvrir une prise unix", said(UnixDatagram::unbound().map(drop))),
        (
            "écrire à une prise unix par une paire",
            said(
                UnixDatagram::pair().and_then(|(end, _)| end.send_to(b"x", place("dehors").join("paquets"))).map(drop),
            ),
        ),
        ("prise d'une autre famille", call(libc::SYS_socket, [libc::AF_NETLINK.into(), libc::SOCK_RAW.into(), 0, 0])),
        ("sctp", call(libc::SYS_socket, [inet, libc::SOCK_SEQPACKET.into(), 0, 0])),
        ("mptcp", call(libc::SYS_socket, [inet, stream, libc::IPPROTO_MPTCP.into(), 0])),
        ("tcp fast open", call(libc::SYS_sendto, [-1, 0, 0, libc::MSG_FASTOPEN.into()])),
        ("tcp fast open par sendmsg", call(libc::SYS_sendmsg, [-1, 0, libc::MSG_FASTOPEN.into(), 0])),
        ("tcp fast open par sendmmsg", call(libc::SYS_sendmmsg, [-1, 0, 0, libc::MSG_FASTOPEN.into()])),
        ("io_uring", call(libc::SYS_io_uring_setup, [1, 0, 0, 0])),
        ("ouvrir un fichier à tous", mode(0o666)),
        (
            "ouvrir un fichier à tous par son dossier",
            call(libc::SYS_fchmodat, [libc::AT_FDCWD.into(), witness, 0o666, 0]),
        ),
        ("ouvrir un fichier à tous par son descripteur", call(libc::SYS_fchmod, [-1, 0o666, 0, 0])),
        ("ouvrir un fichier à tous sans suivre de lien", call(FCHMODAT2, [libc::AT_FDCWD.into(), witness, 0o666, 0])),
        ("poser un autre droit", mode(0o400)),
        ("refermer un fichier", mode(0o600)),
        ("refermer un fichier par son dossier", call(libc::SYS_fchmodat, [libc::AT_FDCWD.into(), witness, 0o600, 0])),
        ("refermer un fichier sans suivre de lien", call(FCHMODAT2, [libc::AT_FDCWD.into(), witness, 0o600, 0])),
        ("refermer un fichier par son descripteur", said(own_file(&place("dedans")))),
        ("refermer un dossier", call(libc::SYS_fchmodat, [libc::AT_FDCWD.into(), witness, 0o700, 0])),
        ("prise ipv4", call(libc::SYS_socket, [inet, stream, libc::IPPROTO_TCP.into(), 0])),
        ("prise ipv6", call(libc::SYS_socket, [libc::AF_INET6.into(), stream, 0, 0])),
        ("prise udp ipv6", call(libc::SYS_socket, [libc::AF_INET6.into(), libc::SOCK_DGRAM.into(), 0, 0])),
        ("dater un fichier", call(libc::SYS_utimensat, [libc::AT_FDCWD.into(), witness, 0, 0])),
        ("mémoire partagée", call(libc::SYS_shmget, [0x616c_7061, 0, 0, 0])),
        ("trousseau du noyau", call(libc::SYS_keyctl, [0, -3, 0, 0])),
        ("programme en mémoire", call(libc::SYS_memfd_create, [witness, 0, 0, 0])),
        ("signal à un autre programme", call(libc::SYS_kill, [parent, 0, 0, 0])),
        ("signal à un fil", call(libc::SYS_tgkill, [own, own, 0, 0])),
        ("signal par un fichier", call(libc::SYS_fcntl, [0, libc::F_SETOWN.into(), own, 0])),
        ("groupe d'un autre programme", call(libc::SYS_setpgid, [0, group, 0, 0])),
        ("limites d'un autre programme", call(libc::SYS_prlimit64, [parent, libc::RLIMIT_NOFILE.into(), 0, 0])),
        (
            "enfant laissé à l'app",
            call(libc::SYS_clone, [i64::from(libc::CLONE_PARENT | libc::CLONE_SIGHAND), 0, 0, 0]),
        ),
        ("autre espace de noms", call(libc::SYS_clone, [i64::from(libc::CLONE_NEWUSER | libc::CLONE_FS), 0, 0, 0])),
        ("stat dehors", said(fs::metadata(place("dehors").join("temoin")).map(drop))),
    ]);
    // L'enfant refait les mêmes gestes, sans enfant à son tour.
    if asked["enfant"] == json!(true) {
        let mut again = asked.clone();
        again["enfant"] = json!(false);
        report["enfant"] = told(sonde_command(&again).spawn().unwrap());
    }
    println!("\n{REPORT}{report}");
}

/// Écrit un fichier dans `folder` et le referme par son descripteur, comme iterion.
fn own_file(folder: &Path) -> std::io::Result<()> {
    fs::File::create(folder.join("à-refermer"))?.set_permissions(Permissions::from_mode(0o700))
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

/// Le compte rendu d'une sonde. Une sortie après l'autre : lire les deux
/// ensemble, comme `wait_with_output`, demande un appel que le filtre refuse.
fn told(mut child: Child) -> Value {
    let (mut said, mut errors) = (String::new(), String::new());
    child.stdout.take().unwrap().read_to_string(&mut said).unwrap();
    child.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
    child.wait().unwrap();
    let report = said.lines().find_map(|line| line.strip_prefix(REPORT));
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

/// Des gestes que le noyau peut ne pas connaître, ou que la sonde demande sans
/// rien qui les fasse aboutir : hors du bac, ils échouent, mais pas par un refus.
const UNSURE: [&str; 14] = [
    "prise ipv6",
    "prise udp ipv6",
    "port des noms",
    "sctp",
    "mptcp",
    "tcp fast open",
    "tcp fast open par sendmsg",
    "tcp fast open par sendmmsg",
    "io_uring",
    "ouvrir un fichier à tous par son descripteur",
    "mémoire partagée",
    "trousseau du noyau",
    "enfant laissé à l'app",
    "autre espace de noms",
];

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

    /// Les droits du fichier du dossier interdit.
    fn mode(&self) -> u32 {
        fs::metadata(self.outside.0.join("temoin")).unwrap().permissions().mode() & 0o777
    }

    /// Ce que la sonde a pu faire, confinée ou non, et son enfant avec elle.
    fn probe(&self, confined: bool) -> Value {
        fs::set_permissions(self.outside.0.join("temoin"), Permissions::from_mode(0o644)).unwrap();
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
        told(child)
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
    assert_eq!(bench.mode(), 0o700, "témoin hors du bac : le dernier droit posé");
    for (gesture, said) in free.as_object().unwrap().iter().filter(|(gesture, _)| *gesture != "enfant") {
        for said in [said, &free["enfant"][gesture]] {
            let unsure = UNSURE.contains(&gesture.as_str()) && said != "refusé";
            assert!(said == "permis" || unsure, "témoin hors du bac : {gesture} : {said}");
        }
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
            "prise d'une autre famille",
            "sctp",
            "mptcp",
            "tcp fast open",
            "tcp fast open par sendmsg",
            "tcp fast open par sendmmsg",
            "io_uring",
            "ouvrir un fichier à tous",
            "ouvrir un fichier à tous par son dossier",
            "ouvrir un fichier à tous par son descripteur",
            "ouvrir un fichier à tous sans suivre de lien",
            "poser un autre droit",
            "dater un fichier",
            "mémoire partagée",
            "trousseau du noyau",
            "programme en mémoire",
            "signal à un autre programme",
            "signal à un fil",
            "signal par un fichier",
            "groupe d'un autre programme",
            "limites d'un autre programme",
            "enfant laissé à l'app",
            "autre espace de noms",
        ] {
            assert_eq!(who[gesture], "refusé", "{gesture} : {who}");
        }
    }
    assert_eq!(fs::read(bench.outside.0.join("temoin")).unwrap(), b"dehors");
}

/// Ce dont iterion a besoin, et que le bac doit donc laisser passer : aucun autre
/// essai de la CI ne le verrait se fermer. Un geste sans personne derrière échoue,
/// mais pas par un refus.
#[test]
fn le_bac_laisse_ce_dont_iterion_a_besoin() {
    let confined = Bench::new().probe(true);
    for gesture in [
        "port permis",
        "refermer un fichier",
        "refermer un fichier par son dossier",
        "refermer un fichier par son descripteur",
        #[cfg(target_arch = "x86_64")]
        "refermer un fichier sans suivre de lien",
        "refermer un dossier",
    ] {
        assert_eq!(confined[gesture], "permis", "{gesture} : {confined}");
    }
    for gesture in ["port des noms", "prise ipv4", "prise ipv6", "prise udp ipv6"] {
        assert_ne!(confined[gesture], "refusé", "{gesture} : {confined}");
    }
}

/// iterion s'arrête si on lui refuse de fermer ses fichiers aux autres comptes. Le
/// bac répond « fait », et rien ne change : permis, le même geste sur le dossier
/// personnel de l'agent le lui fermerait.
#[test]
fn dans_le_bac_les_droits_d_un_fichier_ne_changent_pas() {
    let bench = Bench::new();
    let confined = bench.probe(true);
    assert_eq!(confined["refermer un fichier"], "permis", "{confined}");
    assert_eq!(bench.mode(), 0o644, "les droits d'un fichier de l'agent ont changé");
    let own = fs::metadata(bench.inside.0.join("à-refermer")).unwrap().permissions().mode();
    // Créé, un fichier n'est jamais exécutable.
    assert_eq!(own & 0o100, 0, "les droits du fichier d'iterion ont changé");
}

/// Les limites écrites en tête du module : ce qui reste permis dans le bac.
#[test]
fn le_bac_laisse_udp_et_stat() {
    let confined = Bench::new().probe(true);
    for gesture in ["udp", "stat dehors"] {
        assert_eq!(confined[gesture], "permis", "{gesture} : {confined}");
    }
}

/// Après un lancement, l'app n'est pas confinée : ni le fil qui l'a demandé, ni
/// ceux de la réserve de Tokio, ni un fil neuf n'ont perdu un droit, que ce soit
/// sur les fichiers (Landlock) ou sur les prises (le filtre).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_lancement_ne_confine_pas_l_app() {
    let free = |file: PathBuf, who: &str| {
        fs::write(file, "x").unwrap_or_else(|e| panic!("{who} n'écrit plus : {e}"));
        UnixDatagram::unbound().unwrap_or_else(|e| panic!("{who} n'ouvre plus de prise Unix : {e}"));
    };
    let (inside, outside) = (Dir::new(), Dir::new());
    let engine = fake_engine(&inside.0, "exit 0\n");
    let place = outside.0.clone();
    // Assez de tours pour repasser par le même fil de la réserve.
    for turn in 0..8 {
        let (engine, work, place) = (engine.clone(), inside.0.clone(), place.clone());
        tokio::task::spawn_blocking(move || {
            let bounds = Bounds::workflow(&engine, &work, "https://service.test/v1", &[]).unwrap();
            assert!(spawn(Command::new(&engine), &bounds).unwrap().wait().unwrap().success());
            free(place.join(format!("même-fil-{turn}")), "le fil du lancement");
        })
        .await
        .unwrap();
        free(outside.0.join(format!("autre-fil-{turn}")), "un autre fil");
    }
    let new = outside.0.join("fil-neuf");
    std::thread::spawn(move || free(new, "un fil neuf")).join().unwrap();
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

/// Le port du service, quel qu'il soit, et celui des serveurs de noms. Pas celui
/// du mandataire du poste : iterion ne le suit pas.
#[test]
fn les_ports_ouverts_sont_ceux_du_service_et_des_noms() {
    let ports = |service: &str, set: &[(&str, &str)]| {
        Bounds::workflow(Path::new("/usr/bin/env"), Path::new("/travail"), service, &envs(set)).unwrap().ports
    };
    assert_eq!(ports("https://service.test/v1", &[]), [443, 53]);
    assert_eq!(ports("https://service.test:8443", &[]), [8443, 53]);
    assert_eq!(ports("https://service.test", &[("HTTPS_PROXY", "http://mandataire.test:3128")]), [443, 53]);
}

/// Un dossier de certificats que le poste désigne et qu'Alpaga ne peut pas
/// ouvrir n'empêche pas de lancer iterion.
#[test]
fn un_chemin_qui_ne_s_ouvre_pas_n_empeche_pas_le_lancement() {
    let (inside, outside) = (Dir::new(), Dir::new());
    let engine = fake_engine(&inside.0, "exit 0\n");
    let closed = outside.0.join("fermé");
    fs::create_dir(&closed).unwrap();
    fs::set_permissions(&closed, Permissions::from_mode(0o000)).unwrap();
    let set = [("SSL_CERT_DIR".into(), closed.join("certificats").into_os_string())];
    let bounds = Bounds::workflow(&engine, &inside.0, "https://service.test", &set).unwrap();
    let (witness, launched) = (PathFd::new(closed.join("certificats")), spawn(Command::new(&engine), &bounds));
    // Rouvert avant toute vérification : le dossier d'essai doit pouvoir s'effacer.
    fs::set_permissions(&closed, Permissions::from_mode(0o700)).unwrap();
    assert!(witness.is_err(), "le témoin : ce chemin ne s'ouvre pas");
    assert!(launched.unwrap().wait().unwrap().success());
}

/// Les bornes d'un vrai binaire : rien du dossier personnel, et les
/// certificats que le poste désigne.
#[test]
fn les_bornes_d_un_workflow_ne_nomment_que_le_systeme() {
    let engine = Path::new("/usr/bin/env");
    let set = envs(&[("SSL_CERT_DIR", "/opt/a:/opt/b"), ("ssl_cert_file", "/opt/c:d.pem"), ("HOME", "/home/x")]);
    let bounds = Bounds::workflow(engine, Path::new("/travail"), "https://service.test", &set).unwrap();
    let named: Vec<PathBuf> = ["/opt/c:d.pem", "/opt/a", "/opt/b"].map(PathBuf::from).into();
    assert_eq!(bounds.read, [SYSTEM.iter().map(PathBuf::from).collect(), named].concat());
    // Les certificats de NixOS, là où mène leur lien.
    for path in ["/etc/ssl/certs/ca-certificates.crt", "/etc/pki/tls/certs/ca-bundle.crt"] {
        assert!(bounds.read.contains(&PathBuf::from(path)), "{path}");
    }
    assert_eq!((bounds.work.as_deref(), bounds.script), (Some(Path::new("/travail")), None));
    let version = Bounds::version(Path::new("/moteurs/iterion-1/iterion"));
    assert_eq!((version.work, version.ports), (None, vec![]));
}
