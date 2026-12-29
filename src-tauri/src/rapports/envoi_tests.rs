//! Essais de `envoi.rs` (#1693), sur un faux serveur qui garde chaque octet reçu.

use std::{
    io::Read,
    net::{TcpListener, TcpStream},
    sync::Arc,
    time::Instant,
};

use serde_json::Value;

use super::{
    super::tests::{Bench, CLOSED, SECRET, child, launch, panic_in_child, place},
    *,
};

/// Un faux serveur : il rend toujours la même réponse, et garde les requêtes entières.
struct Server {
    address: String,
    received: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn answering(status: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://cle@{}/dossier/7", listener.local_addr().unwrap());
        let received = Arc::<Mutex<Vec<String>>>::default();
        let kept = received.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                kept.lock().unwrap().push(read_request(&mut stream));
                let _ = write!(stream, "HTTP/1.1 {status} Essai\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        });
        Self { address, received }
    }

    fn received(&self) -> Vec<String> {
        self.received.lock().unwrap().clone()
    }

    /// Un passage de la tâche d'envoi.
    async fn send(&self, reports: &Reports) -> bool {
        let endpoint = Endpoint::parse(&self.address).unwrap();
        reports.send_waiting(&endpoint.client().unwrap(), &endpoint).await
    }
}

fn read_request(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        let read = stream.read(&mut chunk).unwrap();
        request.extend_from_slice(&chunk[..read]);
        let text = String::from_utf8_lossy(&request);
        if read == 0 {
            return text.into_owned();
        }
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length =
                head.lines().find_map(|line| line.to_lowercase().strip_prefix("content-length: ")?.parse().ok());
            if body.len() >= length.unwrap_or(0) {
                return text.into_owned();
            }
        }
    }
}

/// Tous les noms de champ d'un JSON, avec leur chemin.
fn paths(value: &Value, at: &str, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => fields.iter().for_each(|(name, value)| paths(value, &format!("{at}.{name}"), found)),
        Value::Array(items) => items.iter().for_each(|value| paths(value, at, found)),
        _ => found.push(at.to_owned()),
    }
}

/// Le lancement que lance l'essai suivant : seul, il ne fait rien.
#[test]
fn processus_qui_envoie() {
    let Some((data, address)) = child("envoi") else { return };
    install(address.as_deref(), &data);
    let limit = Instant::now() + Duration::from_secs(20);
    while status().last.is_none() && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn une_panique_part_au_lancement_suivant_et_une_seule_fois() {
    let bench = Bench::new("deux-lancements");
    write_choice(&bench.0, true).unwrap();
    // Au premier lancement, le serveur ne répond pas : le rapport reste.
    panic_in_child(&bench.0, Some(CLOSED));
    assert_eq!(bench.waiting().len(), 1);
    let server = Server::answering(200);
    for _ in 0..2 {
        let test = "rapports::envoi::tests::processus_qui_envoie";
        assert!(launch(test, "envoi", &bench.0, Some(&server.address)).status.success());
    }
    let received = server.received();
    assert_eq!(received.len(), 1, "{received:?}");
    assert_eq!(bench.waiting().len(), 0);
    for request in &received {
        for part in SECRET.split([' ', ':', '/', '@', '!']).filter(|part| !part.is_empty()) {
            assert!(!request.contains(part), "« {part} » dans {request}");
        }
    }
}

/// Les trois lignes de l'enveloppe.
fn body(request: &str) -> Vec<Value> {
    let (_, body) = request.split_once("\r\n\r\n").unwrap();
    body.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

/// Tout ce qui part, en-têtes compris. Un champ de plus se décide dans #1690, pas ici.
#[tokio::test]
async fn la_requete_n_a_que_les_champs_permis() {
    let (bench, mut reports) = Bench::accepted("requete");
    // Une distribution Linux peut n'en donner aucune.
    reports.system_version = Some([1, 2, 3]);
    let server = Server::answering(200);
    assert!(reports.record(Kind::Panic, place(12)));
    let report: Report = serde_json::from_str(&bench.waiting()[0]).unwrap();
    assert!(server.send(&reports).await);

    let received = server.received();
    let [request] = &received[..] else { panic!("une seule requête attendue : {received:?}") };
    let (head, text) = request.split_once("\r\n\r\n").unwrap();
    let mut lines = head.lines();
    assert_eq!(lines.next(), Some("POST /dossier/api/7/envelope/ HTTP/1.1"));
    let mut headers: Vec<_> = lines.map(|line| line.split_once(": ").unwrap()).collect();
    headers.sort_unstable();
    let names: Vec<_> = headers.iter().map(|(name, _)| name.to_lowercase()).collect();
    for name in &names {
        let allowed =
            ["accept", "accept-encoding", "content-length", "content-type", "host", "user-agent", "x-sentry-auth"];
        assert!(allowed.contains(&name.as_str()), "en-tête {name}");
    }
    let header = |wanted: &str| headers.iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted)).unwrap().1;
    assert_eq!(header("user-agent"), concat!("Alpaga/", env!("CARGO_PKG_VERSION")));
    assert_eq!(header("x-sentry-auth"), "Sentry sentry_version=7, sentry_key=cle");

    // Ce que l'agent peut voir est, à l'octet près, ce qui est parti.
    assert_eq!(reports.status().last.as_deref(), Some(text));

    let [head, item, event] = &body(request)[..] else { panic!("un seul élément attendu : {text}") };
    assert_eq!(*head, json!({ "event_id": report.id }));
    assert_eq!(*item, json!({ "type": "event", "length": text.lines().nth(2).unwrap().len() }));
    let mut found = Vec::new();
    paths(event, "", &mut found);
    found.sort_unstable();
    assert_eq!(
        found,
        [
            ".contexts.device.arch",
            ".contexts.os.name",
            ".contexts.os.version",
            ".event_id",
            ".exception.values.stacktrace.frames.colno",
            ".exception.values.stacktrace.frames.filename",
            ".exception.values.stacktrace.frames.lineno",
            ".exception.values.type",
            ".level",
            ".platform",
            ".release",
            ".timestamp",
        ]
    );
    assert_eq!(event["exception"]["values"][0]["type"], "panic");
    assert_eq!(event["level"], "fatal");
    assert_eq!(event["timestamp"].as_u64().unwrap() % 3600, 0);
}

#[test]
fn chaque_erreur_a_son_code() {
    for (kind, code) in [
        (Kind::Panic, "panic"),
        (Kind::LocalStore, "localStore"),
        (Kind::RoomList, "roomList"),
        (Kind::Page { origin: PageOrigin::Rejection, name: PageErrorName::UriError }, "page.rejection.URIError"),
    ] {
        assert_eq!(kind.code(), code);
    }
}

#[tokio::test]
async fn un_refus_garde_le_rapport_et_n_insiste_pas() {
    for status in [401, 429, 503] {
        let (bench, reports) = Bench::accepted(&format!("refus-{status}"));
        let server = Server::answering(status);
        assert!(reports.record(Kind::RoomList, place(1)));
        assert!(reports.record(Kind::RoomList, place(2)));
        assert!(!server.send(&reports).await);
        assert_eq!(server.received().len(), 1, "{status}");
        assert_eq!(bench.waiting().len(), 2, "{status}");
        assert_eq!(reports.status().last, None);
    }
}

#[tokio::test]
async fn sans_serveur_le_rapport_attend() {
    let (bench, reports) = Bench::accepted("sans-serveur");
    assert!(reports.record(Kind::RoomList, place(1)));
    let endpoint = Endpoint::parse(CLOSED).unwrap();
    assert!(!reports.send_waiting(&endpoint.client().unwrap(), &endpoint).await);
    assert_eq!(bench.waiting().len(), 1);
}

#[tokio::test]
async fn un_rapport_dont_le_serveur_ne_veut_pas_s_efface() {
    let (bench, reports) = Bench::accepted("invalide");
    let server = Server::answering(400);
    assert!(reports.record(Kind::RoomList, place(1)));
    assert!(server.send(&reports).await);
    assert_eq!(bench.waiting().len(), 0);
    assert_eq!(reports.status().last, None);
}

#[tokio::test]
async fn vingt_envois_par_jour_au_plus() {
    let (bench, reports) = Bench::accepted("par-jour");
    let server = Server::answering(200);
    for line in 0..12 {
        assert!(reports.record(Kind::RoomList, place(line)));
    }
    assert!(server.send(&reports).await);
    // Relancer l'app ne remet pas le compte à zéro.
    let reports = Reports::open(&bench.0);
    for line in 0..12 {
        assert_eq!(reports.record(Kind::RoomList, place(line)), line < 8, "{line}");
    }
    assert!(server.send(&reports).await);
    assert_eq!(server.received().len(), LIMIT);
    assert!(!reports.record(Kind::LocalStore, place(1)));

    // Vingt attendaient d'hier, et vingt sont déjà partis aujourd'hui : rien ne part.
    let (bench, reports) = Bench::accepted("par-jour-attente");
    assert!(reports.record(Kind::RoomList, place(1)));
    fs::write(reports.dir().join(TODAY), format!("{} {LIMIT}", today())).unwrap();
    assert!(server.send(&reports).await);
    assert_eq!((server.received().len(), bench.waiting().len()), (LIMIT, 1));
    // Le lendemain, il part.
    fs::write(reports.dir().join(TODAY), format!("{} {LIMIT}", today() - 1)).unwrap();
    assert!(server.send(&reports).await);
    assert_eq!((server.received().len(), bench.waiting().len()), (LIMIT + 1, 0));
}

#[tokio::test]
async fn un_rapport_de_plus_de_trente_jours_s_efface_sans_partir() {
    let (bench, reports) = Bench::accepted("trente-jours");
    let server = Server::answering(200);
    for (line, days) in [(1, 31), (2, 29)] {
        assert!(reports.record(Kind::RoomList, place(line)));
        let path = reports.waiting().into_iter().find(|path| read_report(path).unwrap().place == place(line)).unwrap();
        let mut report = read_report(&path).unwrap();
        report.at -= days * DAY;
        fs::write(&path, serde_json::to_vec(&report).unwrap()).unwrap();
    }
    // Un fichier abîmé s'efface aussi.
    fs::write(reports.dir().join("1.json"), SECRET).unwrap();
    assert!(server.send(&reports).await);
    let received = server.received();
    assert_eq!(received.len(), 1);
    assert_eq!(body(&received[0])[2]["exception"]["values"][0]["stacktrace"]["frames"][0]["lineno"], 2);
    assert_eq!(bench.waiting().len(), 0);
}

#[tokio::test]
async fn couper_arrete_l_envoi_et_efface_le_dernier() {
    let (bench, reports) = Bench::accepted("couper");
    let server = Server::answering(200);
    assert!(reports.record(Kind::RoomList, place(1)));
    assert!(server.send(&reports).await);
    assert!(reports.status().last.is_some());
    assert!(reports.record(Kind::RoomList, place(2)));
    let path = reports.waiting().remove(0);
    reports.choose(false).unwrap();
    // Un envoi déjà en route ne laisse rien derrière lui.
    reports.sent(&path, Some("enveloppe"));
    assert!(server.send(&reports).await);
    assert_eq!(server.received().len(), 1);
    assert!(!bench.0.join(DIR).exists());
}

#[test]
fn l_adresse_du_serveur_est_en_https_et_complete() {
    let endpoint = Endpoint::parse("https://abc123@rapports.exemple.fr/42").unwrap();
    assert_eq!(endpoint.url.as_str(), "https://rapports.exemple.fr/api/42/envelope/");
    assert!(!endpoint.local);
    for address in [
        "",
        "rapports.exemple.fr",
        "http://abc@rapports.exemple.fr/1",
        "https://rapports.exemple.fr/1",
        "https://abc@rapports.exemple.fr/",
        "https://abc@rapports.exemple.fr/un projet",
        "ftp://abc@rapports.exemple.fr/1",
    ] {
        assert!(Endpoint::parse(address).is_none(), "{address}");
    }
}
