//! Essais de la source, contre de faux serveurs de ce poste.
//!
//! L'intégration d'ici n'existe pas ailleurs : des relevés de marée, en lignes
//! « port;hauteur », à une adresse qui porte une question. Rien de sa forme n'est
//! dans la coque : c'est la preuve que la coque ne connaît aucun service.

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use matrix_sdk::test_utils::wiremock::{Mock, MockServer, Request, ResponseTemplate, matchers::any};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::mpsc,
};

use super::*;
use crate::coque::{
    Shell,
    declaration::{Network, REFRESH_GENRE},
    essais,
    regles::{Message, Rules},
};
use crate::model::SessionState;

const KEY: &str = "cle-fictive-pour-l-essai";
const LINES: &str = "Port-Neuf;4,2\nLa Crique;1,1\n";

// ---------------------------------------------------- l'intégration inventée

/// `marees.txt` : le serveur, puis le chemin de l'adresse. Une adresse entière est
/// prise telle quelle : une intégration qui se tromperait de serveur.
struct Tides {
    server: String,
    path: String,
}

impl Query for Tides {
    fn server(&self) -> &str {
        &self.server
    }
    fn address(&self) -> String {
        if self.path.contains("://") { self.path.clone() } else { format!("{}{}", self.server, self.path) }
    }
    fn read(&self, body: &[u8]) -> Result<Rows, Refusal> {
        let wrong = || Refusal { word: "PasDesMarees", said: "ce ne sont pas des marées. Prévenez le port".into() };
        let text = std::str::from_utf8(body).map_err(|_| wrong())?;
        let lines: Option<Vec<_>> = text.lines().map(|line| line.split_once(';')).collect();
        let lines = lines.filter(|lines| !lines.is_empty()).ok_or_else(wrong)?;
        Ok(Rows { count: lines.len(), data: json!(lines) })
    }
    fn refused(&self, status: u16, _body: &[u8]) -> Option<Refusal> {
        (status == 410).then(|| Refusal { word: "PortFerme", said: "le port est fermé. Revenez demain".into() })
    }
}

fn query(dir: &Path) -> Configured {
    let Ok(text) = std::fs::read_to_string(dir.join("marees.txt")) else { return Ok(None) };
    let (server, path) = text.split_once('\n').ok_or("ligne 2 absente")?;
    Ok(Some(Box::new(Tides { server: server.to_owned(), path: path.to_owned() })))
}

fn shown(_: &Path, state: &State) -> Value {
    json!({
        "source": state.configured,
        "marees": state.kept.as_ref().map(|kept| &kept.donnees),
        "lues": state.kept.as_ref().map(|kept| kept.quand),
        "erreur": state.failed,
    })
}

const TIDES: Integration = {
    let mut integration = Integration::new("marees", "alpaga-marees");
    integration.own_code = true;
    integration.title = "Marées";
    integration.setting.title = "Marées";
    integration.empty.phrase = "Aucune marée.";
    integration.source = Some(Source { secret: "Clé du port", query, shown });
    integration
};

// ------------------------------------------------------------------- le banc

/// Un trousseau en mémoire : les essais n'écrivent pas dans le vrai. Il compte
/// ses lectures, et peut se taire.
#[derive(Default)]
struct Memory {
    content: Mutex<Option<String>>,
    read: AtomicUsize,
    mute: AtomicBool,
}

impl Vault for Memory {
    fn read(&self, _: &str) -> Result<Option<String>, ()> {
        self.read.fetch_add(1, Ordering::SeqCst);
        if self.mute.load(Ordering::SeqCst) { Err(()) } else { Ok(self.content.lock().unwrap().clone()) }
    }
    fn write(&self, _: &str, content: &str) -> Result<(), ()> {
        *self.content.lock().unwrap() = Some(content.to_owned());
        Ok(())
    }
    fn erase(&self, _: &str) -> Result<(), ()> {
        if self.mute.load(Ordering::SeqCst) {
            return Err(());
        }
        *self.content.lock().unwrap() = None;
        Ok(())
    }
}

/// Une page ouverte devant sa source. Les essais d'une intégration s'en servent aussi.
pub(crate) struct Bench {
    reader: Reader,
    vault: &'static Memory,
    open: Arc<AtomicBool>,
    given: mpsc::UnboundedReceiver<Value>,
    give: mpsc::UnboundedSender<Value>,
    dir: PathBuf,
}

impl Bench {
    /// Une page ouverte, une clé enregistrée pour ce serveur, un délai court.
    fn new(name: &str, server: &str) -> Self {
        let bench = Self::bare(name);
        bench.configure(server, "/releve?port=tous");
        bench.keep(KEY);
        bench
    }

    fn bare(name: &str) -> Self {
        Self::of(&TIDES, name)
    }

    /// La page de cette intégration, sur un poste sans configuration ni clé.
    pub(crate) fn of(integration: &'static Integration, name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("alpaga-source-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let vault: &'static Memory = Box::leak(Box::default());
        let (give, given) = mpsc::unbounded_channel();
        let reader = Reader {
            key: integration.key,
            source: integration.source.unwrap(),
            config: dir.join("config"),
            data: dir.join("garde"),
            vault,
            reads: Box::leak(Box::default()),
            delay: Duration::from_secs(5),
            gap: Duration::ZERO,
        };
        Self { reader, vault, open: Arc::new(AtomicBool::new(true)), given, give, dir }
    }

    /// Le dossier de configuration de ce poste.
    pub(crate) fn config(&self) -> &Path {
        &self.reader.config
    }

    pub(crate) fn keep(&self, key: &str) {
        self.typed(key).unwrap();
    }

    /// Saisie dans les réglages, avec le serveur de la configuration sous les yeux.
    fn typed(&self, key: &str) -> Result<(), String> {
        let shown = self.reader.query().ok().flatten().and_then(|query| server(query.as_ref()).ok());
        self.reader.keep(key, shown.as_ref().map(|(_, name)| name.as_str()))
    }

    /// Ce que la page reçoit à l'ouverture, sans rien demander.
    pub(crate) fn opened(&self) -> Value {
        self.reader.shown(&self.reader.state(None))
    }

    fn configure(&self, server: &str, path: &str) {
        std::fs::write(self.dir.join("config/marees.txt"), format!("{server}\n{path}")).unwrap();
    }

    fn ask(&self) {
        let (open, give) = (self.open.clone(), self.give.clone());
        self.reader.refresh(move || open.load(Ordering::SeqCst), move |value| drop(give.send(value)));
    }

    /// Demande à relire, et rend ce que la page reçoit.
    pub(crate) async fn refresh(&mut self) -> Value {
        self.ask();
        self.next().await
    }

    async fn next(&mut self) -> Value {
        tokio::time::timeout(Duration::from_secs(20), self.given.recv()).await.expect("la page attend").unwrap()
    }

    /// Rien n'arrive à la page, même en attendant un peu.
    async fn silent(&mut self) -> bool {
        tokio::time::timeout(Duration::from_millis(400), self.given.recv()).await.is_err()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn service(answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(answer).mount(&server).await;
    server
}

fn fine() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_string(LINES)
}

async fn asked(server: &MockServer) -> Vec<Request> {
    server.received_requests().await.unwrap()
}

/// Un serveur qui répond ces octets, puis raccroche ou se tait.
async fn raw(answer: &'static str, hang: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let _ = stream.read(&mut [0; 4096]).await;
            let _ = stream.write_all(answer.as_bytes()).await;
            if hang {
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
        }
    });
    address
}

// ------------------------------------------------------------- la déclaration

/// Rien par défaut. Une source se déclare en entier, et sa page n'a pas de réseau.
#[test]
fn une_source_se_declare_en_entier() {
    assert!(Integration::new("vide", "alpaga-vide").source.is_none());
    assert_eq!(TIDES.faults(), Vec::<String>::new());
    let faulty = |change: fn(&mut Integration)| {
        let mut integration = TIDES;
        change(&mut integration);
        integration.faults()
    };
    assert_eq!(
        faulty(|i| i.source = Some(Source { secret: " ", ..TIDES.source.unwrap() })),
        ["source sans nom pour son secret"]
    );
    assert_eq!(
        faulty(|i| i.network = Network::ReadBeforeOpening { max: 1 }),
        ["source lue pour une page qui a son réseau"]
    );
    assert_eq!(faulty(|i| i.messages = &[REFRESH_GENRE]), ["genre de message réservé à la source"]);
    let policy = Rules::new(&TIDES, Vec::new(), None, Vec::new()).unwrap().csp(Some("abc"));
    assert!(policy.contains("connect-src 'self';") && !policy.contains("http"), "{policy}");
}

/// La page ne dit qu'un mot : ce qu'elle y ajoute n'arrive à personne. Sans source
/// déclarée, ce mot n'existe pas.
#[test]
fn la_page_ne_choisit_rien() {
    const PLAIN: Integration = {
        let mut integration = TIDES;
        integration.source = None;
        integration
    };
    let page = format!("{}/index.html", TIDES.origin());
    let said = |integration: &'static Integration, source: &str, contenu: &str| {
        let rules = Rules::new(integration, Vec::new(), None, Vec::new()).unwrap();
        rules.message(source, &json!({ "genre": REFRESH_GENRE, "rang": 7, "contenu": contenu }).to_string())
    };
    for contenu in ["", "https://ailleurs.exemple.fr/", "autre", "{\"adresse\":\"x\"}"] {
        let word = Message { genre: REFRESH_GENRE, rang: 0, contenu: String::new() };
        assert_eq!(said(&TIDES, &page, contenu), Some(word), "{contenu}");
        assert_eq!(said(&PLAIN, &page, contenu), None, "{contenu}");
        assert_eq!(said(&TIDES, "https://exemple.org/", contenu), None, "{contenu}");
    }
}

/// Une page à lire : chargée, et qui ne se ferme pas.
#[test]
fn seule_une_page_ouverte_se_lit() {
    let shell = Shell::new();
    let behaviour = essais::registry().remove(0).1;
    let mut pinnable = TIDES;
    pinnable.pinnable = true;
    let tides: &'static Integration = Box::leak(Box::new(pinnable));
    assert!(!shell.has_page("marees"));
    // Épinglé et vide, comme au lancement.
    assert!(shell.add_empty(tides, behaviour.clone(), true) && !shell.has_page("marees"));
    shell.reserve(tides, behaviour).unwrap();
    assert!(shell.has_page("marees"));
    shell.0.lock().unwrap().tabs[0].closing = Some(false);
    assert!(!shell.has_page("marees"));
    shell.finish("marees");
    assert!(!shell.has_page("marees"));
}

// ----------------------------------------------------------------- la lecture

/// Une lecture réussie : un seul `GET`, le secret dans son seul en-tête, des
/// données gardées avec leur date. La page n'a ni l'adresse ni le secret.
#[tokio::test]
async fn les_donnees_sont_lues_montrees_et_gardees() {
    let server = service(fine()).await;
    let mut bench = Bench::new("lues", &server.uri());
    assert_eq!(bench.reader.state(None).kept, None);
    let page = bench.refresh().await;
    assert_eq!(page["marees"], json!([["Port-Neuf", "4,2"], ["La Crique", "1,1"]]));
    assert_eq!((&page["source"], &page["erreur"]), (&json!(true), &Value::Null));
    assert!(page["lues"].as_u64().unwrap() > 1_700_000_000_000);
    let text = page.to_string();
    assert!(!text.contains(KEY) && !text.contains("127.0.0.1") && !text.contains("releve"), "{text}");

    let requests = asked(&server).await;
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(
        (request.method.as_str(), request.url.path(), request.url.query()),
        ("GET", "/releve", Some("port=tous"))
    );
    assert_eq!(request.headers["authorization"], format!("Bearer {KEY}"));
    assert!(request.body.is_empty() && !request.headers.contains_key("cookie"));

    // À la prochaine ouverture : les mêmes, tout de suite, sans rien demander.
    assert_eq!(bench.opened(), page);
    assert_eq!(asked(&server).await.len(), 1);
    let file = bench.reader.file();
    assert!(!std::fs::read_to_string(&file).unwrap().contains(KEY));
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions()) & 0o777,
        0o600
    );
    // Une autre adresse, même sur ce serveur, ne les montre pas. Un fichier abîmé non plus.
    bench.configure(&server.uri(), "/releve?port=autre");
    assert_eq!(bench.reader.state(None).kept, None);
    bench.configure(&server.uri(), "/releve?port=tous");
    assert!(bench.reader.state(None).kept.is_some());
    std::fs::write(file, b"{\"adresse\":").unwrap();
    assert_eq!(bench.reader.state(None).kept, None);
}

/// Sans configuration : aucune demande, aucun champ de clé, et le trousseau n'est
/// même pas ouvert.
#[tokio::test]
async fn sans_configuration_rien_ne_part() {
    let server = service(fine()).await;
    let mut bench = Bench::bare("sans");
    let nothing = json!({ "source": false, "marees": null, "lues": null, "erreur": null });
    assert_eq!(bench.opened(), nothing);
    assert_eq!(bench.refresh().await, nothing);
    assert_eq!(bench.reader.secret(), None);
    assert!(bench.typed(KEY).is_err());
    assert_eq!(bench.vault.read.load(Ordering::SeqCst), 0);
    assert!(bench.vault.content.lock().unwrap().is_none() && !bench.reader.data.exists());
    // Une configuration refusée se dit, sans rien envoyer non plus.
    std::fs::write(bench.dir.join("config/marees.txt"), server.uri()).unwrap();
    assert_eq!(bench.refresh().await["erreur"], "la configuration de ce poste est refusée (ligne 2 absente)");
    assert_eq!((bench.reader.secret(), bench.vault.read.load(Ordering::SeqCst)), (None, 0));
    assert!(asked(&server).await.is_empty());
}

/// Sans page ouverte, rien ne part. La fermer abandonne la lecture : rien n'est
/// donné, rien n'est gardé.
#[tokio::test]
async fn sans_page_ouverte_rien_ne_part() {
    let server = service(fine().set_delay(Duration::from_millis(600))).await;
    let mut bench = Bench::new("fermee", &server.uri());
    bench.open.store(false, Ordering::SeqCst);
    bench.ask();
    assert!(bench.silent().await && asked(&server).await.is_empty());

    bench.open.store(true, Ordering::SeqCst);
    bench.ask();
    while asked(&server).await.is_empty() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    bench.open.store(false, Ordering::SeqCst);
    bench.reader.reads.abandon("marees");
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(bench.silent().await && bench.reader.state(None).kept.is_none());
    assert_eq!(asked(&server).await.len(), 1);
    // Rouverte, elle se lit de nouveau.
    bench.open.store(true, Ordering::SeqCst);
    assert!(bench.refresh().await["marees"].is_array());
}

/// Fermée pendant que le trousseau attend la personne : la demande ne part pas.
#[tokio::test]
async fn fermee_avant_l_envoi_la_demande_ne_part_pas() {
    let bench = Bench::new("avant", "https://marees.exemple.fr");
    let running = (7, tauri::async_runtime::spawn(async {}));
    let progress = Progress { running: Some(running), last: 7, ..Progress::default() };
    bench.reader.reads.0.lock().unwrap().insert("marees", progress);
    assert_eq!(bench.reader.leaving(6), Err(Failure::Nothing));
    assert_eq!(bench.reader.leaving(7), Ok(()));
    bench.reader.reads.abandon("marees");
    assert_eq!(bench.reader.leaving(7), Err(Failure::Nothing));
    let late = Kept { adresse: "https://marees.exemple.fr/".into(), quand: 1, donnees: Value::Null };
    assert_eq!(bench.reader.settle(7, Ok((late, 0)), Duration::ZERO), None);
    assert!(!bench.reader.file().exists());
}

/// Deux demandes de suite, une seule au serveur : pendant la lecture, puis juste
/// après, où la page reçoit ce qui vient d'être lu, ou l'échec qui vient d'avoir lieu.
#[tokio::test]
async fn deux_demandes_de_suite_n_en_font_qu_une() {
    for (name, answer) in [("deux", fine()), ("deux-echecs", ResponseTemplate::new(500))] {
        let server = service(answer.set_delay(Duration::from_millis(200))).await;
        let mut bench = Bench::new(name, &server.uri());
        bench.reader.gap = Duration::from_secs(60);
        bench.ask();
        bench.ask();
        // Une de plus quand la première est déjà au serveur.
        while asked(&server).await.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        bench.ask();
        let first = bench.next().await;
        assert!(bench.silent().await);
        assert_eq!(bench.refresh().await, first);
        assert_eq!(asked(&server).await.len(), 1);
        // Le délai passé, elle repart.
        bench.reader.gap = Duration::from_millis(1);
        bench.refresh().await;
        assert_eq!(asked(&server).await.len(), 2);
    }
}

/// Fermer et rouvrir en boucle ne passe pas outre le délai : la lecture attend son tour.
#[tokio::test]
async fn rouvrir_ne_passe_pas_outre_le_delai() {
    let server = service(fine().set_delay(Duration::from_millis(50))).await;
    let mut bench = Bench::new("tour", &server.uri());
    bench.reader.gap = Duration::from_millis(900);
    let started = Instant::now();
    bench.ask();
    while asked(&server).await.is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    for _ in 0..5 {
        bench.reader.reads.abandon("marees");
        bench.ask();
    }
    assert!(bench.next().await["marees"].is_array());
    assert!(started.elapsed() >= Duration::from_millis(900));
    assert_eq!(asked(&server).await.len(), 2);
}

// ----------------------------------------------------------------- les échecs

/// Chaque échec a sa phrase, avec ce que la personne peut faire. Les données
/// d'avant restent, avec leur date ; rien du serveur n'arrive à la page.
#[tokio::test]
async fn chaque_echec_se_dit_et_laisse_les_donnees_d_avant() {
    let error = |status| ResponseTemplate::new(status).set_body_string(format!("SECRET du serveur, {KEY}"));
    let cases = [
        (error(401), "la clé est refusée"),
        (error(500), "le serveur a répondu par une erreur (500)"),
        (error(410), "le port est fermé"),
        (error(200), "ce ne sont pas des marées"),
        (error(302).insert_header("location", "/ailleurs"), "le serveur renvoie vers une autre adresse"),
        (ResponseTemplate::new(200).set_body_bytes(vec![b';'; MAX_ANSWER + 1]), "la réponse est trop grande"),
        (fine().set_delay(Duration::from_secs(20)), "le serveur n’a pas répondu à temps"),
    ];
    let mut servers = Vec::new();
    let mut all = Vec::new();
    for (answer, said) in cases {
        let server = service(answer).await;
        all.push((server.uri(), said));
        servers.push(server);
    }
    // Un port où personne n'écoute, une réponse coupée, une autre qui n'en finit pas.
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
    all.push((format!("http://{closed}"), "le serveur est injoignable"));
    all.push((
        raw("HTTP/1.1 200 OK\r\ncontent-length: 90\r\n\r\nPort-Neuf;4,2\n", false).await,
        "la réponse s’est arrêtée",
    ));
    all.push((
        raw("HTTP/1.1 200 OK\r\ncontent-length: 91\r\n\r\nPort-Neuf;4,2\n", true).await,
        "le serveur n’a pas répondu à temps",
    ));

    let mut texts = BTreeSet::new();
    for (index, (uri, said)) in all.iter().enumerate() {
        let mut bench = Bench::new(&format!("echec-{index}"), uri);
        bench.reader.delay = Duration::from_secs(2);
        let before = Kept { adresse: format!("{uri}/releve?port=tous"), quand: 12, donnees: json!([["Hier", "3"]]) };
        bench.reader.save(&before).unwrap();
        let page = bench.refresh().await;
        let text = page["erreur"].as_str().unwrap().to_owned();
        assert!(text.starts_with(said), "{text}");
        assert!(text.contains(". ") || text.contains(", elle n’a pas été lue"), "sans suite\u{a0}: {text}");
        assert_eq!((&page["marees"], &page["lues"]), (&json!([["Hier", "3"]]), &json!(12)), "{said}");
        for hidden in [KEY, "SECRET", "127.0.0.1", "releve"] {
            assert!(!page.to_string().contains(hidden), "{hidden}\u{a0}: {page}");
        }
        assert_eq!(bench.reader.state(None).kept, Some(before));
        texts.insert(text);
    }
    // Trop lent se dit pareil, que la réponse tarde ou n'en finisse pas.
    assert_eq!(texts.len(), all.len() - 1);
    for server in servers {
        assert_eq!(asked(&server).await.len(), 1, "aucun renvoi suivi, aucune relance");
    }
}

/// Le serveur renvoie vers un autre : l'autre ne reçoit rien, donc pas la clé.
#[tokio::test]
async fn un_renvoi_vers_un_autre_serveur_n_est_pas_suivi() {
    let elsewhere = service(fine()).await;
    for status in [301, 302, 307, 308] {
        let server = service(ResponseTemplate::new(status).insert_header("location", elsewhere.uri().as_str())).await;
        let mut bench = Bench::new(&format!("renvoi-{status}"), &server.uri());
        assert!(bench.refresh().await["erreur"].as_str().unwrap().starts_with("le serveur renvoie"));
        assert_eq!(asked(&server).await.len(), 1);
    }
    assert!(asked(&elsewhere).await.is_empty());
}

/// Une intégration qui donne une adresse d'un autre serveur que celui de sa
/// configuration : refusée avant le trousseau, donc avant tout envoi.
#[tokio::test]
async fn une_adresse_d_un_autre_serveur_est_refusee() {
    let (server, elsewhere) = (service(fine()).await, service(fine()).await);
    let mut bench = Bench::new("adresse", &server.uri());
    let read = bench.vault.read.load(Ordering::SeqCst);
    for path in [
        elsewhere.uri(),
        server.uri().replace("http://", "http://moi:secret@"),
        format!("{}/#suite", server.uri()),
        "https://marees.exemple.fr/".into(),
        "file:///etc/passwd".into(),
    ] {
        bench.configure(&server.uri(), &path);
        let page = bench.refresh().await;
        assert!(page["erreur"].as_str().unwrap().starts_with("l’adresse à lire n’est pas"), "{path}\u{a0}: {page}");
    }
    // Un serveur sans https : refusé de même, avec sa phrase.
    bench.configure("http://marees.exemple.fr", "/releve");
    assert!(bench.refresh().await["erreur"].as_str().unwrap().starts_with("l’adresse du serveur n’est pas valide"));
    assert_eq!((bench.vault.read.load(Ordering::SeqCst), bench.reader.secret()), (read, None));
    assert!(asked(&server).await.is_empty() && asked(&elsewhere).await.is_empty());
}

/// Le serveur d'une configuration : en https, et rien de plus qu'un serveur.
#[test]
fn le_serveur_est_en_https() {
    let origin =
        |address: &str| server(&Tides { server: address.into(), path: String::new() }).map(|(origin, _)| origin).ok();
    assert_eq!(origin("https://marees.exemple.fr/equipe").as_deref(), Some("https://marees.exemple.fr"));
    assert_eq!(origin("https://MAREES.exemple.fr:8443").as_deref(), Some("https://marees.exemple.fr:8443"));
    for refused in [
        "http://marees.exemple.fr",
        "http://localhost",
        "https://moi:secret@marees.exemple.fr",
        "https://marees.exemple.fr/?cle=x",
        "https://marees.exemple.fr/#x",
        " https://marees.exemple.fr",
        "https://marees.exem\nple.fr",
        "ftp://marees.exemple.fr",
        "marees.exemple.fr",
        "",
    ] {
        assert_eq!(origin(refused), None, "{refused:?}");
    }
}

// ------------------------------------------------------------------ le secret

/// La clé ne part qu'au serveur pour lequel elle a été saisie. Les réglages en
/// disent l'état, jamais la valeur.
#[tokio::test]
async fn la_cle_est_liee_a_son_serveur() {
    let (here, moved) = (service(fine()).await, service(fine()).await);
    let mut bench = Bench::new("cle", &here.uri());
    let name = here.uri().replace("http://", "");
    let secret = bench.reader.secret().unwrap();
    assert_eq!(secret, Secret { libelle: "Clé du port", pour: name, etat: SecretState::Kept });
    assert!(!serde_json::to_string(&secret).unwrap().contains(KEY));

    // La configuration change de serveur : la clé reste ici.
    bench.configure(&moved.uri(), "/releve?port=tous");
    assert_eq!(bench.reader.secret().unwrap().etat, SecretState::Other);
    assert!(bench.refresh().await["erreur"].as_str().unwrap().contains("n’a pas été envoyée"));
    assert!(asked(&moved).await.is_empty());

    // Saisie de nouveau, pour celui-là.
    bench.typed(&format!("  {KEY}\n")).unwrap();
    assert_eq!(bench.reader.secret().unwrap().etat, SecretState::Kept);
    assert!(bench.refresh().await["marees"].is_array());

    // Mal formée : refusée sans être répétée, et celle d'avant reste.
    for refused in ["deux mots", "secrète-é", &"a".repeat(257)] {
        let said = bench.typed(refused).unwrap_err();
        assert!(!said.contains(refused), "{said}");
    }
    assert_eq!(bench.reader.secret().unwrap().etat, SecretState::Kept);
    // Un trousseau muet n'est pas une clé absente.
    bench.vault.mute.store(true, Ordering::SeqCst);
    assert_eq!(bench.reader.secret().unwrap().etat, SecretState::Unreadable);
    assert!(bench.refresh().await["erreur"].as_str().unwrap().starts_with("le trousseau de ce poste n’a pas répondu"));
    // Le vrai est hors d'atteinte des essais.
    assert!(Keychain.read("x").is_err() && Keychain.write("x", "x").is_err() && Keychain.erase("x").is_err());
}

/// La configuration change pendant que les réglages sont ouverts : la clé saisie n'est pas
/// gardée pour un serveur que la personne n'a pas vu. L'effacer, si.
#[test]
fn la_cle_ne_se_lie_qu_au_serveur_affiche() {
    let bench = Bench::bare("affiche");
    bench.configure("https://marees.exemple.fr", "/releve");
    let shown = bench.reader.secret().unwrap().pour;
    bench.configure("https://autre.exemple.fr:8443", "/releve");
    for seen in [Some(shown.as_str()), Some(""), None] {
        let said = bench.reader.keep(KEY, seen).unwrap_err();
        assert!(said.contains("maintenant autre.exemple.fr:8443. La clé n’a pas été gardée"), "{said}");
        assert!(!said.contains(KEY) && bench.vault.content.lock().unwrap().is_none());
    }
    // Relu, le serveur affiché est le bon.
    bench.reader.keep(KEY, Some(&bench.reader.secret().unwrap().pour)).unwrap();
    assert_eq!(bench.reader.secret().unwrap().etat, SecretState::Kept);
    // Un refus laisse la clé d'avant ; un effacement ne regarde pas le serveur.
    assert!(bench.reader.keep("autre-cle", Some(&shown)).is_err());
    assert!(bench.vault.content.lock().unwrap().as_ref().unwrap().contains(KEY));
    bench.reader.keep("", Some(&shown)).unwrap();
    assert!(bench.vault.content.lock().unwrap().is_none());
}

/// Sur Mac, le trousseau s'efface sans lecture, et l'élément est recréé à chaque écriture. Lu
/// dans le source : le vrai trousseau est hors d'atteinte des essais.
#[test]
fn le_trousseau_du_mac_s_efface_sans_lire() {
    let own = include_str!("../source.rs");
    let vault = own.split("impl Vault for Keychain {").nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    let write = vault.split("fn write(").nth(1).unwrap();
    assert!(write.find("self.erase(key)?;").unwrap() < write.find("set_password(").unwrap());
    let mac = vault.split("#[cfg(target_os = \"macos\")]\n    fn erase(").nth(1).unwrap();
    let mac = mac.split("#[cfg(not(target_os = \"macos\"))]").next().unwrap();
    // L'entrée d'abord : elle est refusée aux essais, avant tout appel au système.
    assert!(mac.find("Self::entry(key)?;").unwrap() < mac.find("delete_from_keychain(").unwrap());
    assert!(!mac.contains("get_password") && !mac.contains("delete_credential"));
}

/// La clé effacée emporte les données gardées, même si une lecture était en cours.
#[tokio::test]
async fn la_cle_effacee_emporte_les_donnees() {
    let server = service(fine().set_delay(Duration::from_millis(300))).await;
    let mut bench = Bench::new("effacee", &server.uri());
    bench.refresh().await;
    assert!(bench.reader.file().exists());
    bench.ask();
    while asked(&server).await.len() < 2 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    bench.typed("").unwrap();
    assert!(bench.silent().await && !bench.reader.file().exists());
    assert_eq!(std::fs::read_dir(&bench.reader.data).unwrap().count(), 0);
    assert_eq!(bench.reader.secret().unwrap().etat, SecretState::Absent);
    let page = bench.refresh().await;
    assert_eq!(page["marees"], Value::Null);
    assert!(page["erreur"].as_str().unwrap().starts_with("aucune clé n’est enregistrée"));
    assert_eq!(asked(&server).await.len(), 2);
    // Une clé changée, elle, laisse les données : ce sont toujours celles de cette adresse.
    bench.typed(KEY).unwrap();
    bench.refresh().await;
    bench.typed("autre-cle").unwrap();
    assert!(bench.reader.state(None).kept.is_some());
}

/// Une clé effacée sans ses données, ou l'inverse : chacun se dit, et l'état relu est le vrai.
#[tokio::test]
async fn un_effacement_a_moitie_fait_se_dit() {
    let bench = Bench::new("moitie", "https://marees.exemple.fr");
    // Un dossier à la place du fichier : il ne s'efface pas.
    std::fs::create_dir_all(bench.reader.file()).unwrap();
    assert_eq!(bench.typed("").unwrap_err(), "La clé est effacée, mais pas les dernières données lues.");
    assert_eq!(bench.reader.secret().unwrap().etat, SecretState::Absent);

    std::fs::remove_dir(bench.reader.file()).unwrap();
    bench.keep(KEY);
    std::fs::write(bench.reader.file(), b"{}").unwrap();
    bench.vault.mute.store(true, Ordering::SeqCst);
    assert!(bench.typed("").unwrap_err().starts_with("Les données lues sont effacées, mais pas la clé"));
    assert!(!bench.reader.file().exists());
    bench.vault.mute.store(false, Ordering::SeqCst);
    assert_eq!(bench.reader.secret().unwrap().etat, SecretState::Kept);
}

// ------------------------------------------------------- la session du chat

/// Ces états du chat, dans l'ordre, tels que le moteur les envoie : combien de fois
/// faut-il effacer ?
fn erasures(states: &[SessionState]) -> usize {
    let mut session = Session::default();
    states.iter().filter(|state| session.left(&serde_json::to_string(state).unwrap())).count()
}

/// Seule la déconnexion voulue d'une session vue ouverte efface. Le piège : au lancement qui
/// suit une session perdue, le moteur envoie le même état qu'à une déconnexion voulue.
#[test]
fn seule_une_deconnexion_voulue_efface() {
    let user_id = || "@fictif:exemple.fr".to_owned();
    let out = |error: Option<&str>, kept, notice: Option<&str>| SessionState::LoggedOut {
        error: error.map(str::to_owned),
        kept,
        notice: notice.map(str::to_owned),
    };
    let left = || out(None, false, None);
    let lost = || out(Some("Votre session a expiré."), false, None);
    let syncing = || SessionState::Syncing { user_id: user_id() };
    let locked = || SessionState::NeedsRecovery { user_id: user_id(), error: None };
    let ready = || SessionState::Ready {
        user_id: user_id(),
        display_name: "Fictif".into(),
        avatar: None,
        verified: true,
        keys_missing: false,
        other_server: false,
    };
    let entering = || SessionState::LoggingIn { homeserver: "exemple.fr".into(), url: None };
    // Déconnexion voulue, d'où qu'elle parte.
    for open in [syncing(), locked(), ready()] {
        assert_eq!(erasures(&[SessionState::Loading, open, left()]), 1);
    }
    // Session expirée, puis le lancement suivant, sans session.
    assert_eq!(erasures(&[SessionState::Loading, syncing(), ready(), lost()]), 0);
    assert_eq!(erasures(&[SessionState::Loading, lost()]), 0);
    assert_eq!(erasures(&[SessionState::Loading, left()]), 0);
    // Perdue pendant ce lancement : ce qui suit ne compte plus, tant qu'on ne se reconnecte pas.
    assert_eq!(
        erasures(&[ready(), lost(), left(), entering(), out(Some("Connexion annulée."), false, None), left()]),
        0
    );
    assert_eq!(erasures(&[ready(), lost(), entering(), syncing(), ready(), left(), left()]), 1);
    // Trousseau du chat illisible, ou absent : même après une session ouverte.
    let unread = || out(Some("Impossible de lire le trousseau"), true, None);
    let missing = |kept| out(None, kept, Some("Pas de trousseau"));
    for end in [unread(), missing(false), missing(true), out(None, true, None)] {
        assert_eq!(erasures(&[SessionState::Loading, end.clone()]), 0);
        assert_eq!(erasures(&[ready(), end]), 0);
    }
    assert_eq!(erasures(&[SessionState::Rescue, SessionState::Loading, left()]), 0);
    // Ce qui n'est pas un état du chat n'efface rien.
    let mut session = Session { open: true };
    for payload in ["", "pas du json", "\"loggedOut\"", r#"{"kind":"loggedOut"}"#] {
        assert!(!session.left(payload), "{payload}");
    }
}

/// Un poste qui ne nomme aucune intégration n'est pas suivi. Éteinte, elle l'est : sa clé
/// est peut-être encore là.
#[test]
fn seul_un_poste_qui_nomme_une_source_est_suivi() {
    let behaviour = essais::registry().remove(0).1;
    let tides: &'static Integration = Box::leak(Box::new(TIDES));
    const PLAIN: Integration = Integration::new("simple", "alpaga-simple");
    let plain: &'static Integration = Box::leak(Box::new(PLAIN));
    let registry = [(tides, behaviour.clone()), (plain, behaviour)];
    for (file, followed) in [
        ("", false),
        ("pas du json", false),
        (r#"{"simple":true,"inconnue":true}"#, false),
        (r#"{"marees":false}"#, true),
        (r#"{"marees":true}"#, true),
    ] {
        assert_eq!(may_keep(&Settings::read(file.as_bytes()), &registry), followed, "{file}");
    }
}

/// L'app n'a aucune intégration, donc aucune source, quoi que dise le fichier du poste : la
/// session du chat n'est pas écoutée, aucune case ne demande de clé, et rien n'atteint le
/// trousseau ni un fichier. Ces derniers chemins sont lus dans le source : ils demandent l'app.
#[test]
fn sans_integration_rien_ne_change() {
    let registry = registre::all();
    assert!(registry.is_empty());
    for file in ["", "{}", r#"{"marees":true,"notes":true}"#] {
        let settings = Settings::read(file.as_bytes());
        assert!(!may_keep(&settings, &registry), "{file}");
        assert!(settings.boxes(registry.iter().map(|(integration, _)| *integration)).is_empty(), "{file}");
    }
    let own = include_str!("../source.rs");
    let body = |name: &str| own.split(name).nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    // Sans source au registre, on sort avant d'écouter.
    let watch = body("pub fn watch(");
    assert!(watch.find("return;").unwrap() < watch.find("listen_any(").unwrap());
    // Le vrai trousseau et les dossiers de l'app n'ont qu'une porte, `reader`. Elle demande
    // une intégration : celles du registre, ou celle de l'onglet qui s'ouvre.
    assert_eq!(own.matches("&Keychain").count(), 1);
    assert_eq!(own.matches("app_local_data_dir()").count(), 1);
    assert!(body("fn reader(").contains("&Keychain") && body("fn reader(").contains("app_local_data_dir()"));
    assert_eq!(own.matches("reader(app, integration)").count(), 3);
    for name in ["fn erase_all(", "fn known("] {
        assert!(body(name).contains("registre::all().into_iter()"), "{name}");
    }
}

/// Ce qui manque encore à une source, tant que ces deux tickets sont ouverts. Celui qui les
/// ferme retire cet essai.
#[test]
fn aucune_source_au_registre_avant_ses_corrections() {
    for (integration, _) in registre::all() {
        assert!(
            integration.source.is_none(),
            "«\u{a0}{}\u{a0}» déclare une source\u{a0}: corriger d'abord #1248 (la clé, son effacement, son serveur) et #1249 \
             (la lecture, sans gêner le chat ni les réglages)",
            integration.key
        );
    }
}

/// L'app publiée garde le nom de toujours ; une version d'essai ne lit pas ses clés.
#[test]
fn chaque_version_a_ses_cles_au_trousseau() {
    assert_eq!(vault_name(IDENTIFIER), "fr.gouv.social.alpaga.source");
    let trial: Value = serde_json::from_str(include_str!("../../../tauri.essai.conf.json")).unwrap();
    assert_ne!(vault_name(trial["identifier"].as_str().unwrap()), vault_name(IDENTIFIER));
    // Un seul endroit ouvre le trousseau, et le nom n'y est pas écrit en dur.
    let own = include_str!("../source.rs");
    assert_eq!(own.matches("keyring::Entry::new(").count(), 1);
    assert!(own.contains("keyring::Entry::new(&vault_name(IDENTIFIER), key)"));
}

/// La configuration retirée, une lecture en cours : la déconnexion efface quand même tout,
/// et la lecture n'écrit rien après.
#[tokio::test]
async fn la_deconnexion_efface_sans_configuration() {
    let server = service(fine().set_delay(Duration::from_millis(300))).await;
    let mut bench = Bench::new("deconnexion", &server.uri());
    bench.refresh().await;
    bench.ask();
    while asked(&server).await.len() < 2 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    std::fs::remove_file(bench.dir.join("config/marees.txt")).unwrap();
    assert_eq!(bench.reader.secret(), None);
    bench.reader.erase().unwrap();
    assert!(bench.silent().await);
    assert!(bench.vault.content.lock().unwrap().is_none());
    assert_eq!(std::fs::read_dir(&bench.reader.data).unwrap().count(), 0);
    // Rien à effacer n'est pas un échec.
    bench.reader.erase().unwrap();
}

/// Une clé changée après un échec : la lecture repart sans attendre le délai.
#[tokio::test]
async fn une_cle_changee_se_verifie_aussitot() {
    let server = service(ResponseTemplate::new(401)).await;
    let mut bench = Bench::new("changee", &server.uri());
    bench.reader.gap = Duration::from_secs(60);
    bench.refresh().await;
    bench.typed("autre-cle").unwrap();
    bench.refresh().await;
    let sent: Vec<_> = asked(&server).await.iter().map(|one| one.headers["authorization"].clone()).collect();
    assert_eq!(sent, [format!("Bearer {KEY}").as_str(), "Bearer autre-cle"]);
}

/// Le journal : une durée, un nombre de lignes, le nom d'un échec.
#[test]
fn le_journal_ne_dit_ni_adresse_ni_valeur() {
    let took = Duration::from_millis(41);
    let kept = Kept { adresse: "https://marees.exemple.fr/SECRET".into(), quand: 1, donnees: json!("SECRET") };
    let line = told("marees", &Ok((kept, 3)), took);
    assert_eq!(line, "source de «\u{a0}marees\u{a0}»\u{a0}: 3 lignes lues en 41 ms");
    let own = Refusal { word: "PortFerme", said: "SECRET".into() };
    for (failure, word) in [
        (Failure::Own(own), "PortFerme"),
        (Failure::Config("SECRET".into()), "Config"),
        (Failure::Server(500), "Server"),
        (Failure::KeyRefused, "KeyRefused"),
    ] {
        let line = told("marees", &Err(failure), took);
        assert_eq!(line, format!("source de «\u{a0}marees\u{a0}»\u{a0}: rien de lu en 41 ms ({word})"));
    }
}
