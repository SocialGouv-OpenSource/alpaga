//! La preuve qu'un rapport d'erreur n'emporte aucune donnée personnelle (#1699). Écrite par
//! une autre personne que l'auteur du module, sans rien reprendre de ses essais.
//!
//! **Le témoin** est un processus à part, avec son propre nom de compte, son dossier et son
//! poste. Chaque erreur que l'app sait relever y est provoquée avec des valeurs inventées et
//! reconnaissables ([`MARKS`]). Un faux serveur garde chaque octet qu'il reçoit.
//!
//! **Deux contrôles** sur ces octets : aucune marque ne s'y trouve, et chaque valeur, en-têtes
//! compris, entre dans un ensemble fermé ([`allowed`]). Le second attrape ce qu'aucune marque
//! n'annonçait : un champ de plus, ou un champ permis qui porterait autre chose.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    net::{TcpListener, TcpStream},
    process::{Command, Output},
    sync::{Arc, atomic::AtomicUsize},
};

use matrix_sdk::{SessionMeta, SessionTokens, authentication::matrix::MatrixSession, ruma::user_id};
use serde_json::{Value, json};

use super::*;
use crate::{matrix::session_tests::resume_unreadable_store, model::SessionState, storage::StoredSession};

/// Ce qui trahirait une donnée : chaque valeur inventée de cet essai contient l'un de ces mots.
const MARKS: [&str; 3] = ["camille", "temoin", "exemple.fr"];
/// Nom, adresse, identifiant de salon, texte, chemin et jeton, comme un message d'erreur en a.
const SECRET: &str = "Camille Temoin <camille.temoin@exemple.fr> @camille.temoin:exemple.fr !salon-temoin:exemple.fr \
    « texte du message temoin » /Users/camille/note-temoin.odt https://exemple.fr/?jeton=jeton-temoin";
/// Un fichier que l'app embarque, et un autre que la page invente.
const EMBEDDED: &str = "index-Dk3f.js";
const INVENTED: &str = "note-de-camille-temoin.js";
/// Ce que laisse la dernière provocation du témoin : il est allé au bout.
const DONE: &str = "temoin-fini";

/// Toutes les erreurs que l'app sait relever : chaque origine et chaque nom de la page.
fn kinds() -> Vec<Kind> {
    let names = [
        PageErrorName::Error,
        PageErrorName::TypeError,
        PageErrorName::RangeError,
        PageErrorName::ReferenceError,
        PageErrorName::SyntaxError,
        PageErrorName::UriError,
        PageErrorName::EvalError,
        PageErrorName::AggregateError,
        PageErrorName::Other,
    ];
    let origins = [PageOrigin::Error, PageOrigin::Rejection, PageOrigin::Render];
    let page = names.into_iter().zip(origins.into_iter().cycle()).map(|(name, origin)| Kind::Page { origin, name });
    [Kind::Panic, Kind::LocalStore, Kind::RoomList, Kind::WebviewCrash].into_iter().chain(page).collect()
}

/// Provoque cette erreur, avec des valeurs marquées partout où l'app en aurait de vraies.
/// Un type de plus ne compile pas sans sa provocation ici, et s'ajoute à [`kinds`].
async fn provoke(kind: Kind, data: &Path) {
    match kind {
        Kind::Panic => {
            let named = std::thread::Builder::new().name("fil-temoin".into());
            let thread = named.spawn(|| panic!("{SECRET}")).unwrap();
            assert!(thread.join().is_err());
        }
        // La vraie reprise d'une session, sur une base abîmée. Le dossier, le compte et le
        // jeton portent des marques.
        Kind::LocalStore => {
            let stored = StoredSession {
                homeserver: "https://matrix.exemple.fr".into(),
                session: MatrixSession {
                    meta: SessionMeta {
                        user_id: user_id!("@camille.temoin:exemple.fr").to_owned(),
                        device_id: "APPAREILTEMOIN".into(),
                    },
                    tokens: SessionTokens { access_token: "jeton-temoin".into(), refresh_token: None },
                },
                passphrase: "phrase-temoin".into(),
                store_id: "base-temoin".into(),
                other_server: false,
            };
            let state = resume_unreadable_store(data.with_file_name("moteur-temoin"), stored).await;
            assert!(matches!(state, SessionState::LoggedOut { .. }), "{state:?}");
        }
        // Le SDK n'échoue ici que si sa propre liste lui manque : l'appel est celui de
        // `rooms_task`, sans l'erreur, qu'il ne reçoit pas.
        Kind::RoomList => record(Kind::RoomList),
        // Android n'envoie au moteur qu'un signal, sans rien dedans : l'appel est celui de
        // `MainActivity_pageCrashed` (`lib.rs`).
        Kind::WebviewCrash => record(Kind::WebviewCrash),
        // Comme `report_page_error` la reçoit : du JSON écrit par la page.
        Kind::Page { origin, name } => {
            let name = if name == PageErrorName::Other { json!("ErreurDeCamilleTemoin") } else { json!(name) };
            let error = json!({ "origin": origin, "name": name, "file": EMBEDDED, "line": 1, "column": 42 });
            assert!(record_page(serde_json::from_value(error).unwrap(), |name| name == EMBEDDED));
        }
    }
}

/// Ce que la page tente de plus : un fichier inventé, dont le nom ne doit pas partir, et des
/// champs libres, qui font refuser l'erreur entière.
fn page_says_too_much() {
    let error = json!({ "origin": "error", "name": "Error", "file": INVENTED, "line": 7, "column": 7 });
    assert!(record_page(serde_json::from_value(error.clone()).unwrap(), |name| name == EMBEDDED));
    for field in ["message", "stack", "url", "user"] {
        let mut error = error.clone();
        error[field] = json!(SECRET);
        assert!(serde_json::from_value::<PageError>(error).is_err(), "{field}");
    }
}

/// Le processus que lancent les essais suivants : seul, il ne fait rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn processus_temoin() {
    let Some(data) = std::env::var_os("ALPAGA_PREUVE_DOSSIER").map(PathBuf::from) else { return };
    install(std::env::var("ALPAGA_PREUVE_ADRESSE").ok().as_deref(), &data);
    let sends = status().on;
    if sends {
        for kind in kinds() {
            provoke(kind, &data).await;
        }
        page_says_too_much();
        let limit = std::time::Instant::now() + Duration::from_secs(60);
        while !REPORTS.get().unwrap().waiting().is_empty() {
            assert!(std::time::Instant::now() < limit, "des rapports attendent encore");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    } else {
        // Les mêmes erreurs, dont aucune n'est gardée.
        for kind in kinds().into_iter().filter(|kind| !matches!(kind, Kind::Page { .. })) {
            provoke(kind, &data).await;
        }
        let error = json!({ "origin": "error", "name": "Error", "file": EMBEDDED });
        assert!(!record_page(serde_json::from_value(error).unwrap(), |_| true));
        // Une connexion partirait aussitôt : l'autre essai reçoit tout sans cette attente.
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    fs::write(data.with_file_name(DONE), "").unwrap();
}

/// Un lancement sans erreur nouvelle, qui envoie ce qui attend déjà. Seul, il ne fait rien.
#[test]
fn processus_qui_envoie_ce_qui_attend() {
    let Some(data) = std::env::var_os("ALPAGA_PREUVE_DOSSIER").map(PathBuf::from) else { return };
    install(std::env::var("ALPAGA_PREUVE_ADRESSE").ok().as_deref(), &data);
    let limit = std::time::Instant::now() + Duration::from_secs(60);
    while !REPORTS.get().unwrap().waiting().is_empty() {
        assert!(std::time::Instant::now() < limit, "des rapports attendent encore");
        std::thread::sleep(Duration::from_millis(20));
    }
    fs::write(data.with_file_name(DONE), "").unwrap();
}

/// Le dossier d'un essai, effacé à la fin. Il porte un nom de personne, comme un vrai.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let home = std::env::temp_dir().join(format!("alpaga-preuve-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("Camille Témoin").join("donnees-temoin")).unwrap();
        Self(home)
    }

    /// Le dossier de données de l'app.
    fn data(&self) -> PathBuf {
        self.0.join("Camille Témoin").join("donnees-temoin")
    }

    /// Le témoin, avec cette adresse de serveur, jusqu'au bout.
    fn witness(&self, address: Option<&str>) -> Output {
        let output = self.launch("processus_temoin", address);
        // La panique a bien eu lieu avec ce message : les marques étaient là pour être prises.
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(said.contains(SECRET), "{said}");
        output
    }

    /// Un de nos processus à part, jusqu'au bout.
    fn launch(&self, process: &str, address: Option<&str>) -> Output {
        let mut child = Command::new(std::env::current_exe().unwrap());
        child.args(["--exact", &format!("rapports::preuve_tests::{process}"), "--nocapture"]);
        child.env("ALPAGA_PREUVE_DOSSIER", self.data());
        for name in ["USER", "LOGNAME", "USERNAME", "HOSTNAME", "COMPUTERNAME"] {
            child.env(name, "camille-temoin");
        }
        match address {
            Some(address) => child.env("ALPAGA_PREUVE_ADRESSE", address),
            None => child.env_remove("ALPAGA_PREUVE_ADRESSE"),
        };
        let output = child.output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success() && self.data().with_file_name(DONE).exists(), "{said}");
        output
    }

    /// Chaque fichier du dossier de données, avec son contenu.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut folders = vec![self.data()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let content = fs::read(&path).unwrap();
                    found.insert(path, content);
                }
            }
        }
        found
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Un faux serveur : il compte chaque connexion, même muette, et garde chaque octet.
struct Listener {
    host: String,
    connections: Arc<AtomicUsize>,
    received: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Listener {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let (connections, received) = (Arc::new(AtomicUsize::new(0)), Arc::<Mutex<Vec<Vec<u8>>>>::default());
        let (count, kept) = (connections.clone(), received.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                count.fetch_add(1, Ordering::SeqCst);
                let mut stream = stream.unwrap();
                let bytes = read_all(&mut stream);
                kept.lock().unwrap().push(bytes);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        });
        Self { host, connections, received }
    }

    fn address(&self) -> String {
        format!("http://clepublique@{}/7", self.host)
    }

    /// Les connexions reçues jusqu'ici. La nôtre passe après toutes celles du témoin, déjà
    /// fini : quand elle est comptée, elles le sont aussi.
    fn connections(&self) -> usize {
        let before = self.received.lock().unwrap().len();
        drop(TcpStream::connect(&self.host).unwrap());
        while self.received.lock().unwrap().len() == before {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.connections.load(Ordering::SeqCst) - 1
    }
}

/// Une requête entière : jusqu'à la longueur annoncée, ou la fin de la connexion.
fn read_all(stream: &mut TcpStream) -> Vec<u8> {
    let (mut bytes, mut chunk) = (Vec::new(), [0; 4096]);
    loop {
        let read = stream.read(&mut chunk).unwrap_or(0);
        bytes.extend_from_slice(&chunk[..read]);
        let text = String::from_utf8_lossy(&bytes).to_lowercase();
        let complete = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
            let length = head.lines().find_map(|line| line.strip_prefix("content-length: ")?.parse::<usize>().ok());
            body.len() >= length.unwrap_or(0)
        });
        if read == 0 || complete {
            return bytes;
        }
    }
}

/// La première marque que portent ces octets.
fn marked(bytes: &[u8]) -> Option<&'static str> {
    let text = String::from_utf8_lossy(bytes).to_lowercase();
    MARKS.into_iter().find(|mark| text.contains(mark))
}

/// « 1.2.3 », et rien d'autre.
fn three_numbers(text: &str) -> bool {
    let parts: Vec<_> = text.split('.').collect();
    parts.len() == 3 && parts.iter().all(|part| part.parse::<u16>().is_ok_and(|number| number.to_string() == *part))
}

/// Un fichier que tout le monde peut lire dans le dépôt, avec cette ligne, ou celui que l'app
/// embarque.
fn public_place(file: &str, line: u64) -> bool {
    if file == format!("page/{EMBEDDED}") {
        return true;
    }
    let repository =
        Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().find(|folder| folder.join("src-tauri/src").exists());
    let text = fs::read_to_string(repository.unwrap().join(file)).unwrap_or_default();
    file.starts_with("src-tauri/src/") && (1..=text.lines().count() as u64).contains(&line)
}

/// Cette valeur, à cette place de l'événement, est-elle de celles que #1690 permet ? Une place
/// inconnue est refusée.
fn allowed(path: &str, value: &Value) -> bool {
    let text = value.as_str().unwrap_or_default();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    match path {
        ".event_id" => text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit()),
        // Une heure ronde, celle-ci ou la précédente.
        ".timestamp" => value.as_u64().is_some_and(|at| at % 3600 == 0 && now.abs_diff(at) < 7200),
        ".platform" => text == "other",
        ".level" => ["fatal", "error"].contains(&text),
        ".release" => text == format!("alpaga@{}", env!("CARGO_PKG_VERSION")),
        ".contexts.os.name" => ["macos", "windows", "linux", "ios", "android"].contains(&text),
        ".contexts.os.version" => three_numbers(text),
        ".contexts.device.arch" => ["arm64", "x64"].contains(&text),
        ".exception.values[0].type" => kinds().iter().any(|kind| code(*kind) == text),
        // La place et l'empreinte se jugent ensemble, dans `judge`.
        ".exception.values[0].stacktrace.frames[0].filename" => value.is_string(),
        ".exception.values[0].stacktrace.frames[0].lineno" => value.is_u64(),
        ".exception.values[0].stacktrace.frames[0].colno" => value.as_u64().is_some_and(|column| column < 1000),
        ".fingerprint[0]" | ".fingerprint[1]" | ".fingerprint[2]" => value.is_string(),
        // La colonne déjà donnée dans `colno`, pour une erreur de la page (#1694).
        ".fingerprint[3]" => text.parse::<u32>().is_ok_and(|column| column.to_string() == text),
        _ => false,
    }
}

/// Le code attendu sur le serveur, écrit ici en toutes lettres.
fn code(kind: Kind) -> String {
    match kind {
        Kind::Panic => "panic".into(),
        Kind::LocalStore => "localStore".into(),
        Kind::RoomList => "roomList".into(),
        Kind::WebviewCrash => "webviewCrash".into(),
        Kind::Page { origin, name } => {
            let origin = match origin {
                PageOrigin::Error => "error",
                PageOrigin::Rejection => "rejection",
                PageOrigin::Render => "render",
            };
            let name = if name == PageErrorName::UriError { "URIError".into() } else { format!("{name:?}") };
            format!("page.{origin}.{name}")
        }
    }
}

/// Chaque valeur de ce JSON, avec son chemin. Un objet ou une liste vides en sont une.
fn leaves(value: &Value, path: String, found: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(fields) if !fields.is_empty() => {
            fields.iter().for_each(|(name, value)| leaves(value, format!("{path}.{name}"), found));
        }
        Value::Array(items) if !items.is_empty() => {
            items.iter().enumerate().for_each(|(i, value)| leaves(value, format!("{path}[{i}]"), found));
        }
        _ => found.push((path, value.clone())),
    }
}

/// Juge une requête entière, et rend le type de l'erreur, son identifiant et le système.
fn judge(request: &[u8], host: &str) -> (String, String, Value) {
    let request = std::str::from_utf8(request).expect("une requête en texte clair");
    let (head, body) = request.split_once("\r\n\r\n").unwrap();
    let mut lines = head.lines();
    assert_eq!(lines.next(), Some("POST /api/7/envelope/ HTTP/1.1"));
    for line in lines {
        let (name, value) = line.split_once(": ").unwrap();
        let expected = match name.to_lowercase().as_str() {
            "host" => value == host,
            "user-agent" => value == concat!("Alpaga/", env!("CARGO_PKG_VERSION")),
            "x-sentry-auth" => value == "Sentry sentry_version=7, sentry_key=clepublique",
            "content-type" => value == "application/x-sentry-envelope",
            "content-length" => value == body.len().to_string(),
            "accept" => value == "*/*",
            "accept-encoding" => value.split(", ").all(|word| ["gzip", "br", "zstd", "deflate"].contains(&word)),
            _ => false,
        };
        assert!(expected, "en-tête inattendu : {line}");
    }

    let lines: Vec<&str> = body.lines().collect();
    let [head, item, event] = lines[..] else { panic!("trois lignes attendues : {body}") };
    let [head, item, parsed] = [head, item, event].map(|line| serde_json::from_str::<Value>(line).unwrap());
    assert_eq!(head, json!({ "event_id": parsed["event_id"] }));
    assert_eq!(item, json!({ "type": "event", "length": event.len() }));

    let mut found = Vec::new();
    leaves(&parsed, String::new(), &mut found);
    for (path, value) in found {
        assert!(allowed(&path, &value), "{path} ne devait pas porter {value}");
    }
    let exception = &parsed["exception"]["values"][0];
    let kind = exception["type"].as_str().unwrap();
    let frame = &exception["stacktrace"]["frames"][0];
    if let Some(file) = frame["filename"].as_str() {
        let line = frame["lineno"].as_u64().unwrap();
        assert!(public_place(file, line), "{file}:{line} n'est pas une place du code livré");
        let mut fingerprint = vec![kind.to_owned(), file.to_owned(), line.to_string()];
        if kind.starts_with("page.") {
            fingerprint.push(frame["colno"].as_u64().unwrap().to_string());
        }
        assert_eq!(parsed["fingerprint"], json!(fingerprint));
    } else {
        assert_eq!(parsed["fingerprint"], json!([kind]));
    }
    (kind.to_owned(), parsed["event_id"].as_str().unwrap().to_owned(), parsed["contexts"]["os"].clone())
}

#[test]
fn aucune_donnee_personnelle_ne_part_quelle_que_soit_l_erreur() {
    let home = Home::new("tout");
    write_choice(&home.data(), true).unwrap();
    let server = Listener::new();
    home.witness(Some(&server.address()));

    let received = server.received.lock().unwrap().clone();
    let (mut seen, mut ids) = (Vec::new(), BTreeSet::new());
    for request in &received {
        let text = String::from_utf8_lossy(request);
        assert_eq!(marked(request), None, "{text}");
        let (kind, id, os) = judge(request, &server.host);
        assert_eq!(os["name"], std::env::consts::OS);
        seen.push(kind);
        assert!(ids.insert(id), "deux rapports portent le même identifiant : {text}");
    }
    // Chaque erreur est bien partie, et celle du fichier inventé, sans sa place.
    let mut expected: Vec<String> = kinds().into_iter().map(code).collect();
    expected.push("page.error.Error".into());
    seen.sort_unstable();
    expected.sort_unstable();
    assert_eq!(seen, expected);
    assert_eq!(server.connections(), received.len());

    // Sur le disque non plus : le dernier rapport, que l'agent peut lire, et le compte du jour.
    for (path, content) in home.files() {
        assert_eq!(marked(&content), None, "{}", path.display());
    }
}

/// Un téléphone envoie par le même code ; seuls changent le système et sa version. Sur
/// Android, celle-ci est un texte que le fabricant écrit : il n'en part que des nombres.
/// Ces rapports sont écrits ici comme un téléphone les écrirait : ce n'est pas un essai sur
/// un téléphone.
#[test]
fn le_rapport_d_un_telephone_ne_dit_que_son_systeme_et_des_nombres() {
    let phones = [
        (System::Ios, Some([27, 2, 0]), json!({ "name": "ios", "version": "27.2.0" })),
        (System::Android, numbers("16"), json!({ "name": "android", "version": "16.0.0" })),
        (System::Android, numbers("15 de Camille Temoin"), json!({ "name": "android", "version": "15.0.0" })),
        (System::Android, numbers("15.camille.3"), json!({ "name": "android", "version": "15.0.0" })),
        (System::Android, numbers("Camille Temoin 15"), json!({ "name": "android" })),
    ];
    let home = Home::new("telephone");
    write_choice(&home.data(), true).unwrap();
    let reports = Reports::open(&home.data());
    for (i, (system, version, _)) in phones.iter().enumerate() {
        let place = Place { line: i as u32 + 1, ..Place::of(Location::caller()).unwrap() };
        assert!(reports.record(Kind::WebviewCrash, Some(place)));
        let mut waiting = reports.waiting();
        waiting.sort();
        let path = waiting.pop().unwrap();
        let mut report: Report = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        (report.system, report.system_version) = (*system, *version);
        fs::write(path, serde_json::to_vec(&report).unwrap()).unwrap();
    }

    let server = Listener::new();
    home.launch("processus_qui_envoie_ce_qui_attend", Some(&server.address()));
    let received = server.received.lock().unwrap().clone();
    let mut systems = Vec::new();
    for request in &received {
        assert_eq!(marked(request), None, "{}", String::from_utf8_lossy(request));
        let (kind, _, os) = judge(request, &server.host);
        assert_eq!(kind, "webviewCrash");
        systems.push(os);
    }
    assert_eq!(systems, phones.map(|(_, _, os)| os));
}

#[test]
fn eteint_rien_ne_part_et_rien_ne_s_ecrit() {
    let server = Listener::new();
    let address = server.address();
    for (name, choice, address) in [
        ("sans-adresse", Some(true), None),
        ("adresse-vide", Some(true), Some("")),
        ("sans-reponse", None, Some(address.as_str())),
        ("refuse", Some(false), Some(address.as_str())),
    ] {
        let home = Home::new(name);
        if let Some(choice) = choice {
            write_choice(&home.data(), choice).unwrap();
        }
        let before = home.files();
        home.witness(address);
        assert_eq!(home.files(), before, "{name}");
        assert!(!home.data().join(DIR).exists(), "{name}");
        assert_eq!(server.connections(), 0, "{name}");
        server.connections.store(0, Ordering::SeqCst);
    }
}

/// Un champ de plus dans un rapport ne compile pas ici : il se décide dans #1690, puis
/// s'ajoute à [`allowed`].
#[test]
fn un_champ_de_plus_se_voit() {
    let home = Home::new("champs");
    write_choice(&home.data(), true).unwrap();
    let reports = Reports::open(&home.data());
    assert!(reports.record(Kind::Panic, Place::of(Location::caller())));
    let text = fs::read(reports.waiting().remove(0)).unwrap();
    let Report { id: _, kind: _, place, version: _, system: _, system_version: _, arch: _, at: _ } =
        serde_json::from_slice(&text).unwrap();
    let Place { file: _, line: _, column: _ } = place.unwrap();

    // Le jugement lui-même refuse ce qu'il doit refuser.
    for (path, value) in [
        (".user.username", json!("x")),
        (".message", json!("x")),
        (".server_name", json!("x")),
        (".tags", json!({})),
        (".transaction", json!("x")),
        (".culprit", json!("x")),
        (".fingerprint[3]", json!("x")),
        (".fingerprint[4]", json!("1")),
        (".release", json!("alpaga@camille")),
        (".contexts.os.version", json!("1.2.3 temoin")),
        (".contexts.os.name", json!("android de camille")),
        (".contexts.device.model", json!("x")),
        (".exception.values[0].type", json!("ErreurDeCamille")),
        (".exception.values[0].value", json!("x")),
        (".timestamp", json!(1)),
    ] {
        assert!(!allowed(path, &value), "{path}");
    }
    assert!(!public_place("page/note-de-camille-temoin.js", 1));
    assert!(!public_place("src-tauri/src/inconnu.rs", 1));
    for mark in [SECRET.as_bytes(), INVENTED.as_bytes(), b"CAMILLE"] {
        assert!(marked(mark).is_some());
    }
}
