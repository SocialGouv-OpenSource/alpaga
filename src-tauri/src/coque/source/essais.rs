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
    net::{TcpListener, TcpStream},
    sync::{mpsc, watch},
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

/// Les mêmes, sur un poste qui garde la clé sans compte : une ligne de plus dans son fichier.
struct Alone(Tides);

impl Query for Alone {
    fn server(&self) -> &str {
        self.0.server()
    }
    fn address(&self) -> String {
        self.0.address()
    }
    fn read(&self, body: &[u8]) -> Result<Rows, Refusal> {
        self.0.read(body)
    }
    fn without_account(&self) -> bool {
        true
    }
}

fn query(dir: &Path) -> Configured {
    let Ok(text) = std::fs::read_to_string(dir.join("marees.txt")) else { return Ok(None) };
    let (server, path) = text.split_once('\n').ok_or("ligne 2 absente")?;
    if let Some((path, last)) = path.split_once('\n') {
        let tides = Tides { server: server.to_owned(), path: path.to_owned() };
        return if last == "sans compte" { Ok(Some(Box::new(Alone(tides)))) } else { Err("ligne 3 inconnue".into()) };
    }
    Ok(Some(Box::new(Tides { server: server.to_owned(), path: path.to_owned() })))
}

fn shown(_: &Path, state: &State) -> Value {
    json!({
        "source": state.configured,
        "marees": state.kept.as_ref().map(|kept| &kept.donnees),
        "lues": state.kept.as_ref().map(|kept| kept.quand),
        "erreur": state.failed,
        "suspendue": state.held,
    })
}

const TIDES: Integration = {
    let mut integration = Integration::new("marees", "alpaga-marees");
    integration.own_code = true;
    integration.title = "Marées";
    integration.setting.title = "Marées";
    integration.empty.phrase = "Aucune marée.";
    integration.generated = &["marees.json"];
    integration.source = Some(Source { secret: "Clé du port", query, shown, file: "marees.json" });
    integration
};

// ------------------------------------------------------------------- le banc

/// Un trousseau en mémoire : les essais n'écrivent pas dans le vrai. Il compte
/// ses lectures, peut se taire, et peut refuser d'écrire.
#[derive(Default)]
struct Memory {
    /// Il attend la personne avant de répondre.
    slow: AtomicBool,
    /// Ses premières lectures, tant : elles attendent encore quand les suivantes ont leur réponse.
    stuck: AtomicUsize,
    /// Ses premières lectures, tant : elles ont leur réponse quand les suivantes attendent encore.
    freed: AtomicUsize,
    /// Ce que rend la prochaine lecture à répondre, à la place de ce qu'il porte.
    held: Mutex<Option<String>>,
    content: Mutex<Option<String>>,
    read: AtomicUsize,
    /// Les lectures qui l'attendent en ce moment, et le plus qu'il y en ait eu à la fois.
    waiting: AtomicUsize,
    most: AtomicUsize,
    mute: AtomicBool,
    refuse: Mutex<Option<Unwritten>>,
    /// Combien de fois on lui a demandé d'effacer.
    erased: AtomicUsize,
    /// Ce qu'il portait quand la dernière écriture est arrivée.
    replaced: Mutex<Option<String>>,
}

impl Vault for Memory {
    fn read(&self, _: &str) -> Result<Option<String>, ()> {
        let rank = self.read.fetch_add(1, Ordering::SeqCst);
        self.most.fetch_max(self.waiting.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        // Borné : un essai manqué se dit, au lieu de tout retenir.
        let asked = Instant::now();
        while rank >= self.freed.load(Ordering::SeqCst)
            && (self.slow.load(Ordering::SeqCst) || rank < self.stuck.load(Ordering::SeqCst))
            && asked.elapsed() < Duration::from_secs(60)
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        if self.mute.load(Ordering::SeqCst) {
            return Err(());
        }
        Ok(self.held.lock().unwrap().take().or_else(|| self.content.lock().unwrap().clone()))
    }
    fn write(&self, _: &str, content: &str) -> Result<(), Unwritten> {
        if self.mute.load(Ordering::SeqCst) {
            return Err(Unwritten::Intact);
        }
        if let Some(before) = *self.refuse.lock().unwrap() {
            if before == Unwritten::Gone {
                *self.content.lock().unwrap() = None;
            }
            return Err(before);
        }
        *self.replaced.lock().unwrap() = self.content.lock().unwrap().replace(content.to_owned());
        Ok(())
    }
    fn erase(&self, _: &str) -> Result<(), ()> {
        self.erased.fetch_add(1, Ordering::SeqCst);
        if self.mute.load(Ordering::SeqCst) {
            return Err(());
        }
        *self.content.lock().unwrap() = None;
        Ok(())
    }
}

/// Un compte du chat, inventé.
const US: &str = "@fictif:exemple.fr";

/// Une page ouverte devant sa source. Les essais d'une intégration s'en servent aussi.
pub(crate) struct Bench {
    reader: Reader,
    vault: &'static Memory,
    account: Arc<Mutex<Option<String>>>,
    /// Sans compte ouvert : on ne sait pas s'il y en a un.
    unsure: Arc<AtomicBool>,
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
        let account = Arc::new(Mutex::new(Some(US.to_owned())));
        let unsure = Arc::new(AtomicBool::new(false));
        let (who, doubt) = (account.clone(), unsure.clone());
        let (give, given) = mpsc::unbounded_channel();
        let reader = Reader {
            key: integration.key,
            source: integration.source.unwrap(),
            config: dir.join("config"),
            data: dir.join("garde"),
            vault,
            account: Arc::new(move || match who.lock().unwrap().clone() {
                Some(account) => Chat::Open(account),
                None if doubt.load(Ordering::SeqCst) => Chat::Unsure,
                None => Chat::Nobody,
            }),
            locks: Box::leak(Box::default()),
            reads: Box::leak(Box::default()),
            delay: Duration::from_secs(5),
            gap: Duration::ZERO,
            retries: &[],
            later: Duration::from_millis(20),
            asks_again: false,
        };
        Self { reader, vault, account, unsure, open: Arc::new(AtomicBool::new(true)), given, give, dir }
    }

    /// Ce compte ouvre sa session, ou il n'y en a plus.
    fn signed_in(&self, account: Option<&str>) {
        *self.account.lock().unwrap() = account.map(str::to_owned);
    }

    /// Alpaga quitté puis relancé : ce que seule l'app qui tourne savait est oublié.
    fn relaunched(&mut self) {
        self.reader.locks = Box::leak(Box::default());
        self.reader.reads = Box::leak(Box::default());
    }

    /// Le trousseau porte cette clé.
    fn holds(&self, key: &str) -> bool {
        self.vault.content.lock().unwrap().as_ref().is_some_and(|content| content.contains(key))
    }

    fn vault_is_empty(&self) -> bool {
        self.vault.content.lock().unwrap().is_none()
    }

    /// Ce que l'app garde sur ce poste : les noms des fichiers.
    fn files(&self) -> Vec<String> {
        let Ok(dir) = std::fs::read_dir(&self.reader.data) else { return Vec::new() };
        let mut names: Vec<_> = dir.map(|one| one.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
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

/// Ce que `matrix-sdk` écrit dans son `user-agent`, et rien d'autre.
const MATRIX: &str = "matrix-rust-sdk";

/// Les demandes qu'un faux serveur a reçues, moins celles d'un client Matrix.
///
/// Des essais du chat laissent derrière eux un client qui redemande encore à un port refermé.
/// Le système peut redonner ce port à un serveur d'ici. Seul ce nom exact est écarté : une
/// demande sans nom, ou d'un programme inconnu, compte.
pub(crate) struct Received {
    counted: Vec<Request>,
    all: Vec<String>,
}

impl std::ops::Deref for Received {
    type Target = [Request];
    fn deref(&self) -> &[Request] {
        &self.counted
    }
}

impl Received {
    /// Ce compte, ni plus ni moins. Sinon, dit tout ce qui est arrivé, sans les autres en-têtes :
    /// l'un d'eux porte la clé.
    #[track_caller]
    pub(crate) fn exactly(&self, count: usize) {
        let all = self.all.join("\n  ");
        assert_eq!(self.counted.len(), count, "demandes reçues, client Matrix compris\u{a0}:\n  {all}");
    }
}

pub(crate) async fn asked(server: &MockServer) -> Received {
    let agent =
        |one: &Request| one.headers.get("user-agent").map(|name| String::from_utf8_lossy(name.as_bytes()).into_owned());
    let received = server.received_requests().await.unwrap();
    let all = received
        .iter()
        .map(|one| format!("{} {} ({})", one.method, one.url.path(), agent(one).unwrap_or("sans nom".into())))
        .collect();
    Received { counted: received.into_iter().filter(|one| agent(one).as_deref() != Some(MATRIX)).collect(), all }
}

/// Une porte devant un faux serveur. Les demandes passent toujours, et il les compte. Fermée, elle
/// garde les réponses jusqu'à ce que l'essai l'ouvre : ce qu'il fait « pendant la lecture » l'est
/// vraiment, même sur une machine très chargée.
struct Gate {
    address: String,
    open: watch::Sender<bool>,
}

impl Gate {
    /// Ouverte.
    async fn before(server: &MockServer) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (open, opened) = watch::channel(true);
        let behind = *server.address();
        tokio::spawn(async move {
            while let Ok((page, _)) = listener.accept().await {
                let mut opened = opened.clone();
                tokio::spawn(async move {
                    let (mut asks, mut receives) = page.into_split();
                    let (mut answers, mut listens) = TcpStream::connect(behind).await.unwrap().into_split();
                    tokio::spawn(async move { tokio::io::copy(&mut asks, &mut listens).await });
                    let mut start = [0; 4096];
                    let read = answers.read(&mut start).await.unwrap_or(0);
                    if opened.wait_for(|open| *open).await.is_ok() && receives.write_all(&start[..read]).await.is_ok() {
                        let _ = tokio::io::copy(&mut answers, &mut receives).await;
                    }
                });
            }
        });
        Self { address, open }
    }

    /// Ferme : la prochaine réponse attend `release`. La lecture ne renonce pas d'elle-même avant.
    fn hold(&self, bench: &mut Bench) {
        bench.reader.delay = Duration::from_secs(3600);
        self.open.send_replace(false);
    }

    fn release(&self) {
        self.open.send_replace(true);
    }
}

/// Attend que le serveur ait reçu ce nombre de demandes.
async fn until_asked(server: &MockServer, count: usize) {
    while asked(server).await.len() < count {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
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
    assert_eq!(faulty(|i| i.generated = &[]), ["source sans le fichier où la page la lit"]);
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
    requests.exactly(1);
    let request = &requests[0];
    assert_eq!(
        (request.method.as_str(), request.url.path(), request.url.query()),
        ("GET", "/releve", Some("port=tous"))
    );
    assert_eq!(request.headers["authorization"], format!("Bearer {KEY}"));
    assert!(request.body.is_empty() && !request.headers.contains_key("cookie"));

    // À la prochaine ouverture : les mêmes, tout de suite, sans rien demander.
    assert_eq!(bench.opened(), page);
    asked(&server).await.exactly(1);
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
    let nothing = json!({ "source": false, "marees": null, "lues": null, "erreur": null, "suspendue": false });
    assert_eq!(bench.opened(), nothing);
    assert_eq!(bench.refresh().await, nothing);
    assert_eq!(bench.reader.secret(true), None);
    assert!(bench.typed(KEY).is_err());
    assert_eq!(bench.vault.read.load(Ordering::SeqCst), 0);
    assert!(bench.vault.content.lock().unwrap().is_none() && !bench.reader.data.exists());
    // Une configuration refusée se dit, sans rien envoyer non plus.
    std::fs::write(bench.dir.join("config/marees.txt"), server.uri()).unwrap();
    assert_eq!(bench.refresh().await["erreur"], "la configuration de ce poste est refusée (ligne 2 absente)");
    assert_eq!((bench.reader.secret(true), bench.vault.read.load(Ordering::SeqCst)), (None, 0));
    asked(&server).await.exactly(0);
}

/// Sans page ouverte, rien ne part. La fermer abandonne la lecture : rien n'est
/// donné, rien n'est gardé.
#[tokio::test]
async fn sans_page_ouverte_rien_ne_part() {
    let server = service(fine()).await;
    let gate = Gate::before(&server).await;
    let mut bench = Bench::new("fermee", &gate.address);
    bench.open.store(false, Ordering::SeqCst);
    bench.ask();
    assert!(bench.silent().await);
    asked(&server).await.exactly(0);

    bench.open.store(true, Ordering::SeqCst);
    gate.hold(&mut bench);
    bench.ask();
    until_asked(&server, 1).await;
    bench.open.store(false, Ordering::SeqCst);
    bench.reader.reads.abandon("marees");
    gate.release();
    assert!(bench.silent().await && bench.reader.state(None).kept.is_none());
    asked(&server).await.exactly(1);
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

/// La même chose dans l'ordre réel : le trousseau attend la personne, elle ferme la page,
/// puis il répond. Une déconnexion pendant cette attente l'arrête aussi.
#[tokio::test]
async fn le_trousseau_repond_apres_la_fermeture() {
    let server = service(fine()).await;
    for logs_out in [false, true] {
        let mut bench = Bench::new("tard", &server.uri());
        bench.vault.slow.store(true, Ordering::SeqCst);
        bench.ask();
        while bench.vault.read.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        if logs_out {
            *bench.account.lock().unwrap() = None;
            clearing(vec![bench.reader.clone()], Turn::Left)();
        } else {
            bench.open.store(false, Ordering::SeqCst);
            bench.reader.reads.abandon("marees");
        }
        bench.vault.slow.store(false, Ordering::SeqCst);
        assert!(bench.silent().await, "{logs_out}");
        asked(&server).await.exactly(0);
        assert_eq!(bench.files(), if logs_out { vec![] } else { vec!["trace-marees.json"] });
    }
}

impl Bench {
    /// Combien de fois la clé a été lue, et combien de lectures ont attendu à la fois, au plus.
    fn vault_reads(&self) -> (usize, usize) {
        (self.vault.read.load(Ordering::SeqCst), self.vault.most.load(Ordering::SeqCst))
    }

    /// La page demande à relire, et le trousseau attend la personne.
    async fn waits_for_someone(&self) {
        self.vault.slow.store(true, Ordering::SeqCst);
        self.ask();
        self.until("le trousseau n'est pas lu", || self.vault.waiting.load(Ordering::SeqCst) > 0).await;
    }

    /// Attend ce fait.
    async fn until(&self, otherwise: &str, fact: impl Fn() -> bool) {
        let seen = async {
            while !fact() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), seen).await.expect(otherwise);
    }

    /// Combien tiennent la lecture en cours : la table, qui l'a lancée, et chacun de ceux qui l'attendent.
    fn holders(&self) -> usize {
        self.reader.locks.openings.lock().unwrap().get("marees").map_or(0, Arc::strong_count)
    }

    /// Quelqu'un d'autre rejoint la lecture en cours. Ce qu'il reçoit, ou rien au bout de huit secondes.
    async fn someone_waits(
        &self,
    ) -> tokio::task::JoinHandle<Result<Result<Option<String>, ()>, std::sync::mpsc::RecvTimeoutError>> {
        let (reader, (tell, told)) = (self.reader.clone(), std::sync::mpsc::channel());
        let holders = self.holders();
        std::thread::spawn(move || tell.send(reader.entry(None)));
        self.until("personne n'attend", || self.holders() > holders).await;
        tokio::task::spawn_blocking(move || told.recv_timeout(Duration::from_secs(8)))
    }

    /// L'onglet se ferme, puis se rouvre. Rend la main une fois que sa lecture a rejoint celle qui
    /// attend, ou qu'elle a rappelé le trousseau.
    async fn reopened(&self) {
        let before = (self.holders(), self.vault_reads().0);
        self.reader.reads.abandon("marees");
        self.ask();
        self.until("l'onglet rouvert ne lit rien", || self.holders() > before.0 || self.vault_reads().0 > before.1)
            .await;
    }
}

/// Sur un trousseau verrouillé, chaque lecture peut faire venir une demande du système. L'onglet
/// fermé puis rouvert pendant qu'elle attend n'en ouvre pas d'autre, et sa réponse sert à la
/// page ouverte, une seule fois.
#[tokio::test]
async fn rouvrir_ne_redemande_pas_la_cle_qui_attend() {
    let server = service(fine()).await;
    let mut bench = Bench::new("rouvert", &server.uri());
    bench.waits_for_someone().await;
    for _ in 0..3 {
        bench.reopened().await;
    }
    let reads = bench.vault_reads();
    bench.vault.slow.store(false, Ordering::SeqCst);
    assert_eq!(reads, (1, 1));
    assert_eq!(bench.next().await["marees"], json!([["Port-Neuf", "4,2"], ["La Crique", "1,1"]]));
    assert!(bench.silent().await);
    asked(&server).await.exactly(1);
    assert_eq!(bench.vault_reads(), (1, 1));
}

/// Refusée, la même demande le dit à la page rouverte, sans revenir.
#[tokio::test]
async fn un_refus_vaut_pour_la_page_rouverte() {
    let server = service(fine()).await;
    let mut bench = Bench::new("refus-rouvert", &server.uri());
    bench.waits_for_someone().await;
    bench.reopened().await;
    bench.vault.mute.store(true, Ordering::SeqCst);
    bench.vault.slow.store(false, Ordering::SeqCst);
    assert!(bench.next().await["erreur"].as_str().unwrap().starts_with("le trousseau de ce poste n’a pas répondu"));
    assert!(bench.silent().await);
    assert_eq!(bench.vault_reads(), (1, 1));
    asked(&server).await.exactly(0);
}

/// Le trousseau muet : là où relire refait sa demande, la page ne relit plus d'elle-même, et la
/// phrase dit quoi faire. Ailleurs, et pour tout autre échec, ses relectures continuent.
#[tokio::test]
async fn seul_le_trousseau_qui_redemande_arrete_les_relectures() {
    let server = service(ResponseTemplate::new(500)).await;
    for asks_again in [true, false] {
        let mut bench = Bench::new("redemande", &server.uri());
        bench.reader.asks_again = asks_again;
        let page = bench.refresh().await;
        assert_eq!(page["suspendue"], false, "{page}");
        bench.vault.mute.store(true, Ordering::SeqCst);
        let page = bench.refresh().await;
        let then = if asks_again { "choisissez «\u{a0}Actualiser\u{a0}»" } else { "réessayez" };
        let said = format!("le trousseau de ce poste n’a pas répondu. Déverrouillez-le, puis {then}");
        assert_eq!((&page["erreur"], &page["suspendue"]), (&json!(said), &json!(asks_again)));
        // Redonné sans relire, l'arrêt reste.
        bench.reader.gap = Duration::from_secs(60);
        let reads = bench.vault_reads();
        assert_eq!((bench.refresh().await, bench.vault_reads()), (page, reads));
    }
    let mac = include_str!("../source.rs");
    assert!(mac.contains("asks_again: cfg!(target_os = \"macos\"),"));
}

/// Les réglages ouverts pendant qu'elle attend : pas d'autre demande, et ils se montrent quand même.
#[tokio::test]
async fn les_reglages_n_attendent_pas_la_demande_de_la_page() {
    let server = service(fine()).await;
    let mut bench = Bench::new("reglages-attente", &server.uri());
    bench.waits_for_someone().await;
    let (reader, (tell, told)) = (bench.reader.clone(), std::sync::mpsc::channel());
    std::thread::spawn(move || tell.send(reader.secret(true).unwrap().etat));
    let seen = tokio::task::spawn_blocking(move || told.recv_timeout(Duration::from_secs(8))).await.unwrap();
    let reads = bench.vault_reads();
    bench.vault.slow.store(false, Ordering::SeqCst);
    assert_eq!((seen, reads), (Ok(SecretState::Unreadable), (1, 1)));
    assert!(bench.next().await["marees"].is_array());
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept);
}

/// Une clé enregistrée pendant qu'elle attend : le trousseau vient de répondre. Personne n'attend
/// plus l'ancienne demande : les réglages disent la clé gardée, et la page lit avec la nouvelle.
#[tokio::test]
async fn une_cle_enregistree_n_attend_pas_l_ancienne_demande() {
    let server = service(fine()).await;
    let mut bench = Bench::new("enregistree-attente", &server.uri());
    bench.waits_for_someone().await;
    let old = bench.vault.content.lock().unwrap().clone();
    let told = bench.someone_waits().await;
    // La première demande reste à l'écran ; les suivantes auront leur réponse.
    bench.vault.stuck.store(1, Ordering::SeqCst);
    bench.vault.slow.store(false, Ordering::SeqCst);
    bench.typed("cle-neuve").unwrap();
    let told = told.await;
    let (reader, waited) = (bench.reader.clone(), bench.vault.waiting.load(Ordering::SeqCst));
    let seen = tokio::task::spawn_blocking(move || reader.secret(true).unwrap().etat).await.unwrap();
    bench.ask();
    let page = tokio::time::timeout(Duration::from_secs(8), bench.given.recv()).await;
    // L'ancienne répond enfin, avec la clé d'avant : elle ne sert à personne.
    *bench.vault.held.lock().unwrap() = old;
    bench.vault.stuck.store(0, Ordering::SeqCst);
    assert_eq!((waited, seen), (1, SecretState::Kept));
    assert!(told.unwrap().expect("il attend encore").unwrap().unwrap().contains("cle-neuve"));
    assert!(page.expect("la page attend l'ancienne demande").unwrap()["marees"].is_array());
    assert!(bench.silent().await);
    let sent: Vec<_> = asked(&server).await.iter().map(|one| one.headers["authorization"].clone()).collect();
    assert_eq!(sent, ["Bearer cle-neuve"]);
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept);
}

/// L'ancienne demande répond pendant que la lecture de la nouvelle clé attend à son tour : elle ne
/// la fait pas oublier, et une autre lecture la rejoint au lieu de rappeler le trousseau.
#[tokio::test]
async fn l_ancienne_demande_ne_fait_pas_oublier_la_nouvelle() {
    let server = service(fine()).await;
    let mut bench = Bench::new("nouvelle-attente", &server.uri());
    bench.waits_for_someone().await;
    let old = Arc::downgrade(&bench.reader.locks.openings.lock().unwrap()["marees"]);
    bench.typed("cle-neuve").unwrap();
    bench.ask();
    bench.until("la nouvelle clé ne se lit pas", || bench.vault.waiting.load(Ordering::SeqCst) == 2).await;
    bench.vault.freed.store(1, Ordering::SeqCst);
    bench.until("l'ancienne demande n'a pas fini", || old.strong_count() == 0).await;
    let kept = bench.holders() > 0;
    let told = bench.someone_waits().await;
    bench.vault.slow.store(false, Ordering::SeqCst);
    let told = told.await.unwrap().expect("il attend encore");
    assert_eq!((kept, bench.vault_reads()), (true, (2, 2)));
    assert!(told.unwrap().unwrap().contains("cle-neuve"));
    assert!(bench.next().await["marees"].is_array());
}

/// Refusée après que l'ancienne a été effacée : il n'y a plus de clé à attendre.
#[tokio::test]
async fn une_cle_perdue_n_est_plus_attendue() {
    let server = service(fine()).await;
    let bench = Bench::new("perdue-attente", &server.uri());
    bench.waits_for_someone().await;
    let told = bench.someone_waits().await;
    *bench.vault.refuse.lock().unwrap() = Some(Unwritten::Gone);
    assert!(bench.typed("cle-neuve").is_err());
    let told = told.await;
    let reads = bench.vault_reads();
    bench.vault.slow.store(false, Ordering::SeqCst);
    assert_eq!((told.unwrap(), reads), (Ok(Ok(None)), (1, 1)));
}

/// Un effacement raté pendant qu'elle attend : la clé est toujours là, sa réponse vaut toujours, et
/// un onglet fermé entre-temps ne rappelle pas le trousseau.
#[tokio::test]
async fn un_effacement_rate_ne_redemande_pas_la_cle() {
    let server = service(fine()).await;
    let mut bench = Bench::new("efface-attente", &server.uri());
    bench.waits_for_someone().await;
    bench.reopened().await;
    bench.vault.mute.store(true, Ordering::SeqCst);
    assert!(bench.typed("").is_err());
    bench.vault.slow.store(false, Ordering::SeqCst);
    bench.until("la demande n'a pas fini", || bench.holders() == 0).await;
    assert!(bench.silent().await);
    assert_eq!(bench.vault_reads(), (1, 1));
    asked(&server).await.exactly(0);
}

/// Un autre compte s'ouvre et saisit sa clé pendant qu'elle attend : la réponse, qui porte
/// l'ancienne, ne lui sert pas. C'est le seul cas où le trousseau est lu deux fois à la fois : il
/// vient de garder une clé, donc il répond, et l'ancienne demande n'a plus rien à apprendre.
#[tokio::test]
async fn la_reponse_attendue_ne_sert_pas_a_un_autre_compte() {
    let server = service(fine()).await;
    let mut bench = Bench::new("autre-attente", &server.uri());
    bench.waits_for_someone().await;
    let old = bench.vault.content.lock().unwrap().clone();
    bench.reader.reads.abandon("marees");
    clearing(vec![bench.reader.clone()], Turn::Left)();
    bench.signed_in(Some("@autre:exemple.fr"));
    // Sans clé à lui, il n'attend rien, et le trousseau n'est pas rappelé.
    assert!(bench.refresh().await["erreur"].as_str().unwrap().starts_with("aucune clé n’est enregistrée"));
    bench.typed("cle-de-l-autre").unwrap();
    bench.reopened().await;
    bench.until("la clé de l'autre ne se lit pas", || bench.vault.waiting.load(Ordering::SeqCst) == 2).await;
    let (reads, new) = (bench.vault_reads(), bench.vault.content.lock().unwrap().clone());
    bench.vault.stuck.store(1, Ordering::SeqCst);
    bench.vault.slow.store(false, Ordering::SeqCst);
    let page = bench.next().await;
    // L'ancienne demande rend ce que le système avait trouvé en arrivant : la clé d'avant.
    *bench.vault.held.lock().unwrap() = old;
    bench.vault.stuck.store(0, Ordering::SeqCst);
    assert!(page["marees"].is_array());
    assert!(bench.silent().await);
    assert_eq!((reads, new.unwrap().contains("cle-de-l-autre")), ((2, 2), true));
    assert_eq!(bench.vault_reads(), (2, 2));
    let sent: Vec<_> = asked(&server).await.iter().map(|one| one.headers["authorization"].clone()).collect();
    assert_eq!(sent, ["Bearer cle-de-l-autre"]);
}

/// « Relis » juste après une lecture : ce qui vient d'être lu est relu et redonné sur un
/// autre fil que celui du chat, qui le demande.
#[tokio::test]
async fn redonner_ne_retient_pas_le_fil_du_chat() {
    let server = service(fine()).await;
    let mut bench = Bench::new("redonne", &server.uri());
    bench.reader.gap = Duration::from_secs(60);
    let first = bench.refresh().await;
    let (give, given) = tokio::sync::oneshot::channel();
    bench.reader.refresh(|| true, move |shown| give.send((shown, std::thread::current().id())).unwrap());
    let (shown, thread) = given.await.unwrap();
    assert_eq!(shown, first);
    assert_ne!(thread, std::thread::current().id());
    asked(&server).await.exactly(1);
    // Abandonnée pendant qu'elle se relit : elle n'a plus rien à donner.
    let reading = bench.account.lock().unwrap();
    bench.ask();
    std::thread::sleep(Duration::from_millis(100));
    bench.reader.reads.abandon("marees");
    drop(reading);
    assert!(bench.silent().await);
}

/// Pendant que les données s'écrivent, le fil du chat peut encore fermer la page ou demander
/// une lecture. Abandonnée à ce moment, la lecture ne laisse rien.
#[tokio::test]
async fn ecrire_ne_retient_pas_le_fil_du_chat() {
    let server = service(fine()).await;
    let mut bench = Bench::new("ecrit", &server.uri());
    // Une écriture longue, sur son fil.
    let (locks, (held, holding), (free, freed)) =
        (bench.reader.locks, std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
    let writing = std::thread::spawn(move || {
        let _data = locks.data.lock().unwrap();
        held.send(()).unwrap();
        let _ = freed.recv();
    });
    holding.recv().unwrap();
    bench.ask();
    while asked(&server).await.is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    bench.ask();
    bench.reader.reads.abandon("marees");
    drop(free);
    writing.join().unwrap();
    assert!(bench.silent().await);
    assert_eq!(bench.files(), ["trace-marees.json"]);
}

/// Des données que ce poste ne saurait pas relire ne s'écrivent pas. La page les reçoit, et
/// celles d'avant restent, avec leur date.
#[test]
fn des_donnees_trop_grandes_ne_s_ecrivent_pas() {
    let bench = Bench::new("grandes", "https://marees.exemple.fr");
    let settle = |donnees: Value| {
        let running = (7, tauri::async_runtime::spawn(async {}));
        let progress = Progress { running: Some(running), last: 7, ..Progress::default() };
        bench.reader.reads.0.lock().unwrap().insert("marees", progress);
        let adresse = "https://marees.exemple.fr/releve?port=tous".into();
        bench.reader.settle(7, Ok((Kept { adresse, quand: 1, donnees }, 1)), Duration::ZERO).unwrap().kept.unwrap()
    };
    settle(json!(["Port inventé"]));
    let big = Value::String("a".repeat(MAX_KEPT as usize));
    assert_eq!(settle(big.clone()).donnees, big);
    assert_eq!(bench.reader.state(None).kept.unwrap().donnees, json!(["Port inventé"]));
    assert_eq!(bench.files(), ["source-marees.json", "trace-marees.json"]);
    // Le plus grand fichier écrit se relit.
    let around = std::fs::metadata(bench.reader.file()).unwrap().len() as usize - r#"["Port inventé"]"#.len();
    let most = Value::String("a".repeat(MAX_KEPT as usize - around - 2));
    settle(most.clone());
    assert_eq!(std::fs::metadata(bench.reader.file()).unwrap().len(), MAX_KEPT);
    assert_eq!(bench.reader.state(None).kept.unwrap().donnees, most);
}

/// Sans session, une page rouverte ne montre rien de ce qui est gardé. La session ouverte,
/// elle se relit sans attendre.
#[tokio::test]
async fn une_page_ouverte_avant_la_session_se_relit_ensuite() {
    let server = service(fine()).await;
    let mut bench = Bench::new("tot", &server.uri());
    bench.reader.gap = Duration::from_secs(60);
    let first = bench.refresh().await;
    assert!(first["marees"].is_array());
    bench.reader.reads.0.lock().unwrap().clear();
    *bench.account.lock().unwrap() = None;
    assert!(bench.opened()["marees"].is_null());
    let without = bench.refresh().await;
    assert!(without["marees"].is_null() && without["erreur"].is_string());
    *bench.account.lock().unwrap() = Some(US.into());
    let then = bench.refresh().await;
    assert!(then["marees"].is_array() && then["erreur"].is_null());
    asked(&server).await.exactly(2);
}

/// Deux demandes de suite, une seule au serveur : pendant la lecture, puis juste
/// après, où la page reçoit ce qui vient d'être lu, ou l'échec qui vient d'avoir lieu.
#[tokio::test]
async fn deux_demandes_de_suite_n_en_font_qu_une() {
    for (name, answer) in [("deux", fine()), ("deux-echecs", ResponseTemplate::new(500))] {
        let server = service(answer).await;
        let gate = Gate::before(&server).await;
        let mut bench = Bench::new(name, &gate.address);
        bench.reader.gap = Duration::from_secs(60);
        gate.hold(&mut bench);
        bench.ask();
        bench.ask();
        // Une de plus quand la première est déjà au serveur.
        until_asked(&server, 1).await;
        bench.ask();
        gate.release();
        let first = bench.next().await;
        assert!(bench.silent().await);
        assert_eq!(bench.refresh().await, first);
        asked(&server).await.exactly(1);
        // Le délai passé, elle repart.
        bench.reader.gap = Duration::from_millis(1);
        bench.refresh().await;
        asked(&server).await.exactly(2);
    }
}

/// Fermer et rouvrir en boucle ne passe pas outre le délai : la lecture attend son tour.
#[tokio::test]
async fn rouvrir_ne_passe_pas_outre_le_delai() {
    let server = service(fine()).await;
    let gate = Gate::before(&server).await;
    let mut bench = Bench::new("tour", &gate.address);
    bench.reader.gap = Duration::from_millis(900);
    gate.hold(&mut bench);
    let started = Instant::now();
    bench.ask();
    until_asked(&server, 1).await;
    for _ in 0..5 {
        bench.reader.reads.abandon("marees");
        bench.ask();
    }
    gate.release();
    assert!(bench.next().await["marees"].is_array());
    assert!(started.elapsed() >= Duration::from_millis(900));
    asked(&server).await.exactly(2);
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
        put(&bench.reader.file(), &before).unwrap();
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
        // Aucun renvoi suivi, aucune relance.
        asked(&server).await.exactly(1);
    }
}

/// Un client Matrix oublié par un autre essai écrit au serveur d'ici : il ne change pas le
/// compte, et l'échec le nomme. Tout autre programme compte, même sans nom.
#[tokio::test]
async fn un_client_matrix_oublie_ne_change_pas_le_compte() {
    let server = service(fine()).await;
    let ask = |name: Option<&str>, path: &str| {
        let request = reqwest::Client::new().get(format!("{}{path}", server.uri())).bearer_auth(KEY);
        name.map_or(request.try_clone().unwrap(), |name| request.header("user-agent", name)).send()
    };
    ask(Some(MATRIX), "/_matrix/client/versions").await.unwrap();
    let mut bench = Bench::new("oublie", &server.uri());
    assert!(bench.refresh().await["marees"].is_array());
    ask(Some(MATRIX), "/_matrix/client/versions").await.unwrap();
    asked(&server).await.exactly(1);

    ask(None, "/sans-nom").await.unwrap();
    ask(Some("matrix-rust-sdk/2"), "/presque").await.unwrap();
    let received = asked(&server).await;
    received.exactly(3);
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| received.exactly(1))).unwrap_err();
    let said = failure.downcast_ref::<String>().unwrap();
    for line in [
        "GET /_matrix/client/versions (matrix-rust-sdk)",
        "GET /releve (Alpaga)",
        "GET /sans-nom (sans nom)",
        "GET /presque (matrix-rust-sdk/2)",
    ] {
        assert!(said.contains(line), "{line}\u{a0}: {said}");
    }
    assert!(!said.contains(KEY) && !said.contains("Bearer") && !said.contains("port=tous"), "{said}");
}

/// Le serveur renvoie vers un autre : l'autre ne reçoit rien, donc pas la clé.
#[tokio::test]
async fn un_renvoi_vers_un_autre_serveur_n_est_pas_suivi() {
    let elsewhere = service(fine()).await;
    for status in [301, 302, 307, 308] {
        let server = service(ResponseTemplate::new(status).insert_header("location", elsewhere.uri().as_str())).await;
        let mut bench = Bench::new(&format!("renvoi-{status}"), &server.uri());
        assert!(bench.refresh().await["erreur"].as_str().unwrap().starts_with("le serveur renvoie"));
        asked(&server).await.exactly(1);
    }
    asked(&elsewhere).await.exactly(0);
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
    // La clé d'avant ne sert plus : on ne peut que l'effacer, sans ouvrir le trousseau.
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Left);
    assert_eq!(bench.vault.read.load(Ordering::SeqCst), read);
    asked(&server).await.exactly(0);
    asked(&elsewhere).await.exactly(0);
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
    let secret = bench.reader.secret(true).unwrap();
    assert_eq!(secret, Secret { libelle: "Clé du port", pour: name, etat: SecretState::Kept, sans_compte: false });
    assert!(!serde_json::to_string(&secret).unwrap().contains(KEY));

    // La configuration change de serveur : la clé reste ici.
    bench.configure(&moved.uri(), "/releve?port=tous");
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Other);
    assert!(bench.refresh().await["erreur"].as_str().unwrap().contains("n’a pas été envoyée"));
    asked(&moved).await.exactly(0);

    // Saisie de nouveau, pour celui-là.
    bench.typed(&format!("  {KEY}\n")).unwrap();
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept);
    assert!(bench.refresh().await["marees"].is_array());

    // Mal formée : refusée sans être répétée, et celle d'avant reste.
    for refused in ["deux mots", "secrète-é", &"a".repeat(257)] {
        let said = bench.typed(refused).unwrap_err();
        assert!(!said.contains(refused), "{said}");
    }
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept);
    // Un trousseau muet n'est pas une clé absente.
    bench.vault.mute.store(true, Ordering::SeqCst);
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Unreadable);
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
    let shown = bench.reader.secret(true).unwrap().pour;
    bench.configure("https://autre.exemple.fr:8443", "/releve");
    for seen in [Some(shown.as_str()), Some(""), None] {
        let said = bench.reader.keep(KEY, seen).unwrap_err();
        assert!(said.contains("maintenant autre.exemple.fr:8443. La clé n’a pas été gardée"), "{said}");
        assert!(!said.contains(KEY) && bench.vault.content.lock().unwrap().is_none());
    }
    // Relu, le serveur affiché est le bon.
    bench.reader.keep(KEY, Some(&bench.reader.secret(true).unwrap().pour)).unwrap();
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept);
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
    assert!(
        write.find("self.erase(key).map_err(|()| Unwritten::Intact)?;").unwrap() < write.find("set_password(").unwrap()
    );
    let mac = vault.split("#[cfg(target_os = \"macos\")]\n    fn erase(").nth(1).unwrap();
    let mac = mac.split("#[cfg(not(target_os = \"macos\"))]").next().unwrap();
    // L'entrée d'abord : elle est refusée aux essais, avant tout appel au système.
    assert!(mac.find("Self::entry(key)?;").unwrap() < mac.find("delete_from_keychain(").unwrap());
    assert!(!mac.contains("get_password") && !mac.contains("delete_credential"));
}

/// La clé effacée emporte les données gardées, même si une lecture était en cours.
#[tokio::test]
async fn la_cle_effacee_emporte_les_donnees() {
    let server = service(fine()).await;
    let gate = Gate::before(&server).await;
    let mut bench = Bench::new("effacee", &gate.address);
    bench.refresh().await;
    assert!(bench.reader.file().exists());
    gate.hold(&mut bench);
    bench.ask();
    until_asked(&server, 2).await;
    bench.typed("").unwrap();
    gate.release();
    assert!(bench.silent().await && !bench.reader.file().exists());
    assert_eq!(std::fs::read_dir(&bench.reader.data).unwrap().count(), 0);
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Absent);
    let page = bench.refresh().await;
    assert_eq!(page["marees"], Value::Null);
    assert!(page["erreur"].as_str().unwrap().starts_with("aucune clé n’est enregistrée"));
    asked(&server).await.exactly(2);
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
    // Ce qui reste se dit, et le geste se refait.
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Doomed);
    std::fs::remove_dir(bench.reader.file()).unwrap();
    bench.keep(KEY);
    std::fs::write(bench.reader.file(), b"{}").unwrap();
    bench.vault.mute.store(true, Ordering::SeqCst);
    assert!(bench.typed("").unwrap_err().starts_with("Les données lues sont effacées, mais pas la clé"));
    assert!(!bench.reader.file().exists());
    bench.vault.mute.store(false, Ordering::SeqCst);
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Doomed);
    bench.typed("").unwrap();
    assert!(bench.vault_is_empty() && bench.files().is_empty());
}

// ------------------------------------------------- la trace, et le compte

/// La trace dit à quel compte est la clé, sans le nommer, et rien d'autre.
#[test]
fn la_trace_ne_nomme_personne() {
    let (one, two) = (Trace::of(US).unwrap(), Trace::of(US).unwrap());
    // Un sel par trace : deux postes d'une même personne ne se rapprochent pas.
    assert!(one.sel != two.sel && one.compte != two.compte);
    assert!(one.is(US) && !one.is("@autre:exemple.fr") && !one.is(""));
    let bench = Bench::new("trace", "https://marees.exemple.fr");
    assert_eq!(bench.files(), ["trace-marees.json"]);
    let text = std::fs::read_to_string(bench.reader.trace()).unwrap();
    for hidden in [KEY, US, "fictif", "exemple"] {
        assert!(!text.contains(hidden), "{hidden}\u{a0}: {text}");
    }
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(bench.reader.trace()).unwrap().permissions())
            & 0o777,
        0o600
    );
}

/// Jamais de clé sans trace : si elle ne peut pas s'écrire, ou sans session ouverte, la clé
/// n'est pas gardée et la personne le voit.
#[test]
fn sans_trace_la_cle_n_est_pas_gardee() {
    let bench = Bench::bare("sans-trace");
    bench.configure("https://marees.exemple.fr", "/releve");
    // Un dossier à la place du fichier voisin : la trace ne s'écrit pas.
    let next = bench.reader.trace().with_extension("nouveau");
    std::fs::create_dir_all(&next).unwrap();
    assert!(bench.typed(KEY).unwrap_err().contains("la clé n’a pas été gardée"));
    assert!(bench.vault_is_empty());
    std::fs::remove_dir(next).unwrap();
    bench.signed_in(None);
    assert!(bench.typed(KEY).unwrap_err().starts_with("Votre session n’est pas ouverte"));
    assert!(bench.vault_is_empty() && bench.files().is_empty());
}

/// Session perdue : rien ne se lit ni ne se montre, et rien n'est effacé. Le même compte
/// retrouve sa clé et ses données ; un autre ne voit rien, et tout s'efface.
#[tokio::test]
async fn un_autre_compte_n_herite_de_rien() {
    let server = service(fine()).await;
    let mut bench = Bench::new("compte", &server.uri());
    let page = bench.refresh().await;
    let read = bench.vault.read.load(Ordering::SeqCst);

    bench.signed_in(None);
    assert_eq!(bench.opened()["marees"], Value::Null);
    let said = bench.refresh().await;
    assert!(said["erreur"].as_str().unwrap().starts_with("votre session n’est pas encore ouverte"), "{said}");
    assert_eq!(bench.reader.clean(|_| true), None);
    bench.signed_in(Some(US));
    assert_eq!((bench.reader.clean(|_| true), bench.opened()), (None, page));

    bench.signed_in(Some("@autre:exemple.fr"));
    // Avant même l'effacement.
    assert_eq!(bench.opened()["marees"], Value::Null);
    let said = bench.refresh().await;
    assert!(
        said["marees"].is_null() && said["erreur"].as_str().unwrap().starts_with("ce que ce poste gardait"),
        "{said}"
    );
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Doomed);
    asked(&server).await.exactly(1);
    assert_eq!(bench.vault.read.load(Ordering::SeqCst), read);
    assert_eq!(bench.reader.clean(|_| true), Some(Ok(())));
    assert!(bench.vault_is_empty() && bench.files().is_empty());

    // S'il saisit sa clé avant : les données de l'autre partent d'abord.
    bench.keep(KEY);
    bench.refresh().await;
    bench.signed_in(Some(US));
    bench.keep("autre-cle");
    assert_eq!((bench.files(), bench.reader.clean(|_| true)), (vec!["trace-marees.json".to_owned()], None));
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept);
}

/// Une trace qu'on ne peut pas comparer : on efface, même sans session.
#[test]
fn une_trace_abimee_fait_effacer() {
    let compte = Trace::mark("", US);
    for broken in
        ["", "{", "{}", &format!(r#"{{"compte":"{compte}"}}"#), &format!(r#"{{"sel":"","compte":"{compte}"}}"#)]
    {
        let bench = Bench::new("abimee", "https://marees.exemple.fr");
        std::fs::write(bench.reader.trace(), broken).unwrap();
        assert!(bench.reader.ours().is_err(), "{broken}");
        assert_eq!(bench.reader.clean(|_| true), Some(Ok(())), "{broken}");
        assert!(bench.vault_is_empty() && bench.files().is_empty(), "{broken}");
    }
}

/// Le disque ne répond pas, le temps d'un antivirus ou d'une sauvegarde : rien ne sert, rien
/// ne s'efface, et la personne n'est pas renvoyée à sa session. Puis tout revient.
#[tokio::test]
async fn une_erreur_de_disque_n_efface_rien() {
    let server = service(fine()).await;
    let mut bench = Bench::new("disque", &server.uri());
    let page = bench.refresh().await;
    let (data, aside) = (bench.reader.data.clone(), bench.dir.join("a-cote"));
    // La trace, un dossier : elle ne se lit pas. Puis, hors de Windows, le dossier entier, un
    // fichier : on ne sait même plus si la marque est là.
    for whole in [false, true] {
        if whole && cfg!(windows) {
            continue;
        }
        let place = if whole { data.clone() } else { bench.reader.trace() };
        std::fs::rename(&place, &aside).unwrap();
        if whole {
            std::fs::write(&place, b"").unwrap()
        } else {
            std::fs::create_dir(&place).unwrap()
        }

        assert_eq!((bench.reader.owner(), bench.reader.clean(|_| true)), (Owner::Unreadable, None));
        assert!(bench.opened()["marees"].is_null());
        let said = bench.refresh().await;
        assert!(said["erreur"].as_str().unwrap().starts_with("Alpaga n’a pas pu lire son dossier"), "{said}");
        assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Unreadable);
        assert!(bench.typed("autre-cle").unwrap_err().starts_with("Alpaga n’a pas pu lire son dossier"));
        assert!(bench.holds(KEY));

        if whole {
            std::fs::remove_file(&place).unwrap()
        } else {
            std::fs::remove_dir(&place).unwrap()
        }
        std::fs::rename(&aside, &place).unwrap();
        assert_eq!((bench.reader.owner(), bench.opened()), (Owner::Us, page.clone()));
    }
    asked(&server).await.exactly(1);
}

/// Le trousseau refuse d'écrire : l'état dit ce qui est vraiment là, et la personne apprend
/// si sa clé d'avant est partie.
#[test]
fn un_trousseau_qui_refuse_n_annonce_aucune_cle() {
    let bench = Bench::bare("refus");
    bench.configure("https://marees.exemple.fr", "/releve");
    let refuse = |before| *bench.vault.refuse.lock().unwrap() = before;
    let state = |on| bench.reader.secret(on).map(|secret| secret.etat);
    for before in [Unwritten::Intact, Unwritten::Gone] {
        refuse(Some(before));
        assert!(bench.typed(KEY).unwrap_err().ends_with("elle n’a pas été gardée. Déverrouillez-le, puis réessayez."));
        assert_eq!((bench.files().len(), state(true), state(false)), (0, Some(SecretState::Absent), None));
    }
    refuse(None);
    bench.keep(KEY);
    std::fs::write(bench.reader.file(), b"{}").unwrap();
    // Celle d'avant est restée.
    refuse(Some(Unwritten::Intact));
    assert!(bench.typed("autre-cle").unwrap_err().ends_with("Celle d’avant est toujours là."));
    assert!(bench.holds(KEY) && bench.files().len() == 2);
    assert_eq!(state(true), Some(SecretState::Kept));
    // Sur Mac, elle a laissé la place : ses données partent avec elle.
    refuse(Some(Unwritten::Gone));
    assert!(bench.typed("autre-cle").unwrap_err().contains("celle d’avant est déjà effacée"));
    assert_eq!((bench.files().len(), state(true), state(false)), (0, Some(SecretState::Absent), None));
}

/// Tout est parti, sauf le fichier qui le signale : le message ne parle pas des données.
#[test]
fn seule_la_marque_reste_et_le_dit() {
    let bench = Bench::new("marque", "https://marees.exemple.fr");
    let inside = bench.reader.doomed().join("dedans");
    std::fs::create_dir_all(&inside).unwrap();
    let said = bench.typed("").unwrap_err();
    assert!(said.starts_with("La clé et les données lues sont effacées, mais pas le fichier"), "{said}");
    assert!(bench.vault_is_empty() && bench.files() == ["trace-marees.effacer"]);
    std::fs::remove_dir_all(bench.reader.doomed()).unwrap();
}

/// L'app quittée, ou le trousseau muet, juste après la déconnexion : la clé ne sert déjà
/// plus, même au même compte, et l'effacement reprend au lancement suivant.
#[tokio::test]
async fn un_effacement_interrompu_reprend() {
    let server = service(fine()).await;
    let mut bench = Bench::new("reprise", &server.uri());
    bench.refresh().await;
    bench.reader.doom().unwrap();
    assert_eq!(bench.files(), ["source-marees.json", "trace-marees.effacer"]);
    // Rien n'est encore effacé, et rien ne sert plus.
    assert!(!bench.vault_is_empty() && bench.opened()["marees"].is_null());
    assert!(bench.refresh().await["erreur"].as_str().unwrap().starts_with("ce que ce poste gardait"));
    asked(&server).await.exactly(1);

    // Au lancement suivant, avant toute session, le trousseau ne répond toujours pas.
    bench.signed_in(None);
    bench.vault.mute.store(true, Ordering::SeqCst);
    assert!(bench.reader.clean(|_| true).unwrap().is_err());
    assert_eq!(bench.files(), ["trace-marees.effacer"]);
    // Il ne laisse pas non plus enregistrer une clé par-dessus.
    bench.signed_in(Some(US));
    assert!(bench.typed("autre-cle").unwrap_err().starts_with("Ce qui était gardé avant n’a pas pu"));
    assert!(bench.vault.content.lock().unwrap().as_ref().unwrap().contains(KEY));
    // Puis il répond.
    bench.vault.mute.store(false, Ordering::SeqCst);
    assert_eq!(bench.reader.clean(|_| true), Some(Ok(())));
    assert!(bench.vault_is_empty() && bench.files().is_empty());
}

/// Reconnecté, une clé saisie avant que l'effacement prévu ne passe : il ne l'emporte pas.
#[test]
fn la_reprise_laisse_une_cle_saisie_depuis() {
    let bench = Bench::new("depuis", "https://marees.exemple.fr");
    bench.reader.doom().unwrap();
    bench.keep("autre-cle");
    assert_eq!(bench.reader.clean(|_| true), None);
    assert!(bench.vault.content.lock().unwrap().as_ref().unwrap().contains("autre-cle"));
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept);
}

/// Déconnecté pendant une lecture : ce qui arrive ensuite ne s'écrit ni ne se montre.
#[tokio::test]
async fn une_lecture_ne_survit_pas_a_la_deconnexion() {
    let server = service(fine()).await;
    let gate = Gate::before(&server).await;
    let mut bench = Bench::new("pendant", &gate.address);
    gate.hold(&mut bench);
    bench.ask();
    until_asked(&server, 1).await;
    bench.reader.doom().unwrap();
    gate.release();
    assert!(bench.next().await["marees"].is_null());
    assert_eq!(bench.files(), ["trace-marees.effacer"]);
}

/// Éteinte ou sans configuration, l'intégration dit seulement qu'une clé reste, sans ouvrir
/// le trousseau ; elle s'efface de là.
#[test]
fn eteinte_la_cle_qui_reste_s_efface() {
    let bench = Bench::bare("eteinte");
    bench.configure("https://marees.exemple.fr", "/releve");
    assert_eq!(bench.reader.secret(false), None);
    bench.keep(KEY);
    let left = Secret { libelle: "Clé du port", pour: String::new(), etat: SecretState::Left, sans_compte: false };
    assert_eq!(bench.reader.secret(false), Some(left.clone()));
    std::fs::remove_file(bench.dir.join("config/marees.txt")).unwrap();
    assert_eq!(bench.reader.secret(true), Some(left));
    assert_eq!(bench.vault.read.load(Ordering::SeqCst), 0);
    bench.typed("").unwrap();
    assert_eq!((bench.reader.secret(true), bench.reader.secret(false)), (None, None));
    assert!(bench.vault_is_empty() && bench.files().is_empty());
}

/// La marque s'écrit dans l'événement même, avant la tâche de fond : l'app peut être
/// quittée juste après. Une session qui s'ouvre ne marque rien.
#[test]
fn la_marque_n_attend_pas_la_tache_de_fond() {
    let bench = Bench::new("fond", "https://marees.exemple.fr");
    drop(clearing(vec![bench.reader.clone()], Turn::Opened));
    assert_eq!(bench.files(), ["trace-marees.json"]);
    let rest = clearing(vec![bench.reader.clone()], Turn::Left);
    assert!(bench.files() == ["trace-marees.effacer"] && bench.holds(KEY));
    rest();
    assert!(bench.vault_is_empty() && bench.files().is_empty());
}

/// Le dossier de l'app vidé à la main : plus de trace, mais la clé est encore au trousseau.
/// Se déconnecter l'efface quand même, et reprend si le trousseau se tait.
#[test]
fn sans_trace_la_deconnexion_efface_quand_meme() {
    let mut bench = Bench::new("videe", "https://marees.exemple.fr");
    std::fs::remove_dir_all(&bench.reader.data).unwrap();
    bench.vault.mute.store(true, Ordering::SeqCst);
    clearing(vec![bench.reader.clone()], Turn::Left)();
    assert!(bench.holds(KEY) && bench.files() == ["trace-marees.effacer"]);
    bench.relaunched();
    bench.vault.mute.store(false, Ordering::SeqCst);
    clearing(vec![bench.reader.clone()], Turn::Opened)();
    assert!(bench.vault_is_empty() && bench.files().is_empty());
}

/// Le dossier de l'app refuse d'écrire, et le trousseau se tait. Aucune marque ne s'écrit, et rien
/// ne s'efface ; mais rien ne sert plus, à personne, et les réglages le disent. Les deux reviennent
/// l'un après l'autre : la clé finit effacée, sans relancer l'app.
#[cfg(unix)]
#[tokio::test]
async fn un_effacement_rate_se_reessaie_sans_relancer() {
    use std::os::unix::fs::PermissionsExt;
    let server = service(fine()).await;
    for (machine, turn) in [(true, Turn::Opened), (false, Turn::Left)] {
        let mut bench =
            if machine { Bench::alone("reessai", &server.uri()) } else { Bench::new("reessai", &server.uri()) };
        let data = bench.reader.data.clone();
        let writable =
            |yes| std::fs::set_permissions(&data, PermissionsExt::from_mode(if yes { 0o755 } else { 0o555 }));
        writable(false).unwrap();
        bench.vault.mute.store(true, Ordering::SeqCst);
        // Un compte s'ouvre et trouve la clé du poste, ou celui de la clé s'en va.
        let after = if machine { Chat::Open(US.into()) } else { Chat::Nobody };
        bench.chat(after);
        clearing(vec![bench.reader.clone()], turn)();
        assert!(bench.holds(KEY) && bench.files() == ["trace-marees.json"], "{turn:?}");
        // Puis la session change encore : la clé serait de nouveau à elle, sans la marque.
        let back = if machine { Chat::Nobody } else { Chat::Open(US.into()) };
        bench.chat(back);
        assert_eq!(bench.reader.owner(), Owner::Stale, "{turn:?}");
        let secret = bench.reader.secret(true).unwrap();
        assert_eq!((secret.etat, secret.sans_compte), (SecretState::Doomed, false), "{turn:?}");
        let page = bench.refresh().await;
        assert!(page["erreur"].as_str().unwrap().starts_with("ce que ce poste gardait"), "{turn:?} {page}");
        assert_eq!(bench.typed("autre-cle").unwrap_err(), Reader::NOT_ERASED, "{turn:?}");

        let retry = tokio::spawn(bench.reader.clone().clean_later());
        tokio::time::sleep(Duration::from_millis(100)).await;
        // Une seule reprise à la fois, et elle insiste.
        assert!(!bench.reader.clone().clean_later().await && !retry.is_finished(), "{turn:?}");
        assert!(bench.holds(KEY));
        // Le trousseau revient : la clé part, et il reste à retirer sa trace.
        bench.vault.mute.store(false, Ordering::SeqCst);
        while bench.holds(KEY) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!retry.is_finished() && bench.reader.owner() == Owner::Stale, "{turn:?}");
        // Le dossier revient aussi : tout est fini.
        writable(true).unwrap();
        assert!(tokio::time::timeout(Duration::from_secs(20), retry).await.unwrap().unwrap(), "{turn:?}");
        assert!(bench.vault_is_empty() && bench.files().is_empty(), "{turn:?}");
        assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Absent, "{turn:?}");
        // Rien à effacer : rien ne se réessaie.
        assert!(!bench.reader.clone().clean_later().await, "{turn:?}");
        bench.keep(KEY);
        assert!(bench.refresh().await["marees"].is_array(), "{turn:?}");
    }
}

/// Le trousseau a pu demander à la personne, qui a refusé : il n'est rappelé qu'après le long délai.
/// Les essais rapprochés sont pour le disque, et s'arrêtent si le trousseau refuse à son tour.
#[tokio::test(flavor = "multi_thread")]
async fn le_trousseau_qui_refuse_n_est_pas_rappele_aussitot() {
    const CLOSE: &[Duration] = &[Duration::from_millis(5); 5];
    const SLOWER: &[Duration] = &[Duration::from_secs(1); 5];
    let hour = Duration::from_secs(3600);
    // Ce que le trousseau a reçu, une fois passé le temps de tous les essais rapprochés.
    let settled = async |bench: &Bench| {
        tokio::time::sleep(Duration::from_millis(1200)).await;
        bench.vault.erased.load(Ordering::SeqCst)
    };
    let start = |bench: &mut Bench, retries| {
        (bench.reader.retries, bench.reader.later) = (retries, hour);
        bench.vault.erased.store(0, Ordering::SeqCst);
        clearing(vec![bench.reader.clone()], Turn::Left)();
        assert_eq!(bench.vault.erased.load(Ordering::SeqCst), 1);
        tokio::spawn(bench.reader.clone().clean_later())
    };

    // Le trousseau refuse : une fois, et plus rien avant le long délai.
    let mut bench = Bench::new("refus-trousseau", "https://marees.exemple.fr");
    bench.vault.mute.store(true, Ordering::SeqCst);
    let retry = start(&mut bench, CLOSE);
    assert_eq!((settled(&bench).await, retry.is_finished()), (1, false));
    // Le bouton, lui, réessaie sans attendre.
    bench.vault.mute.store(false, Ordering::SeqCst);
    bench.typed("").unwrap();
    assert!(bench.vault_is_empty() && bench.files().is_empty());
    retry.abort();

    // Le disque refuse : un dossier est à la place des données. Les cinq essais ont lieu.
    let mut bench = Bench::new("refus-disque", "https://marees.exemple.fr");
    std::fs::create_dir_all(bench.reader.file()).unwrap();
    let retry = start(&mut bench, CLOSE);
    while bench.vault.erased.load(Ordering::SeqCst) < 6 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!((settled(&bench).await, retry.is_finished()), (6, false));
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Doomed);
    retry.abort();

    // Le disque refuse, puis le trousseau, au bouton, pendant une courte attente.
    let mut bench = Bench::new("refus-deux", "https://marees.exemple.fr");
    std::fs::create_dir_all(bench.reader.file()).unwrap();
    let retry = start(&mut bench, SLOWER);
    // Il attend déjà.
    tokio::time::sleep(Duration::from_millis(50)).await;
    bench.vault.mute.store(true, Ordering::SeqCst);
    assert!(bench.typed("").is_err());
    assert_eq!((settled(&bench).await, retry.is_finished()), (2, false));
    retry.abort();

    // De même, mais la courte attente est finie : l'essai attendait que la personne réponde.
    let mut bench = Bench::new("refus-verrou", "https://marees.exemple.fr");
    std::fs::create_dir_all(bench.reader.file()).unwrap();
    let retry = start(&mut bench, CLOSE);
    {
        let _asking = bench.reader.locks.vault.lock().unwrap();
        bench.vault.erased.store(0, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(200));
        bench.vault.mute.store(true, Ordering::SeqCst);
        assert!(bench.reader.erase().is_err());
    }
    assert_eq!((settled(&bench).await, retry.is_finished()), (1, false));
    retry.abort();
}

/// Le disque et le trousseau refusent ensemble, puis le disque revient. La marque s'écrit sans
/// attendre le long délai ni rappeler le trousseau : quitté puis relancé, Alpaga ne se sert plus
/// de la clé, à qui qu'elle soit.
#[cfg(unix)]
#[tokio::test]
async fn la_marque_n_attend_pas_le_trousseau() {
    use std::os::unix::fs::PermissionsExt;
    for (machine, turn) in [(true, Turn::Opened), (false, Turn::Left)] {
        let server = "https://marees.exemple.fr";
        let mut bench = if machine { Bench::alone("marque-seule", server) } else { Bench::new("marque-seule", server) };
        // Plus courts que la panne du disque : le dernier délai se répète.
        (bench.reader.retries, bench.reader.later) =
            (const { &[Duration::from_millis(5); 2] }, Duration::from_secs(3600));
        let data = bench.reader.data.clone();
        let mode = |mode| std::fs::set_permissions(&data, PermissionsExt::from_mode(mode)).unwrap();
        mode(0o555);
        bench.vault.mute.store(true, Ordering::SeqCst);
        bench.vault.erased.store(0, Ordering::SeqCst);
        bench.chat(if machine { Chat::Open(US.into()) } else { Chat::Nobody });
        clearing(vec![bench.reader.clone()], turn)();
        let retry = tokio::spawn(bench.reader.clone().clean_later());
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(bench.files(), ["trace-marees.json"], "{turn:?}");
        mode(0o755);
        let marked = async {
            while bench.files() != ["trace-marees.effacer"] {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        assert!(tokio::time::timeout(Duration::from_secs(10), marked).await.is_ok(), "{turn:?} {:?}", bench.files());
        // Le trousseau, lui, n'a été appelé qu'une fois, et la clé y est encore.
        assert_eq!((bench.vault.erased.load(Ordering::SeqCst), retry.is_finished()), (1, false), "{turn:?}");
        assert!(bench.holds(KEY));
        retry.abort();
        bench.relaunched();
        bench.chat(if machine { Chat::Nobody } else { Chat::Open(US.into()) });
        assert_eq!(bench.reader.owner(), Owner::Stale, "{turn:?}");
    }
}

/// De même quand la reprise dort déjà : elle attendait qu'une trace redevienne lisible, et la marque
/// n'est refusée qu'ensuite, à la déconnexion.
#[cfg(unix)]
#[tokio::test]
async fn la_marque_refusee_pendant_l_attente_se_reessaie_aussi() {
    use std::os::unix::fs::PermissionsExt;
    let mut bench = Bench::new("marque-tardive", "https://marees.exemple.fr");
    (bench.reader.retries, bench.reader.later) = (const { &[Duration::from_millis(5); 2] }, Duration::from_secs(3600));
    std::fs::remove_file(bench.reader.trace()).unwrap();
    std::fs::create_dir(bench.reader.trace()).unwrap();
    let retry = tokio::spawn(bench.reader.clone().clean_later());
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!((bench.reader.owner(), bench.reader.is_unwritten()), (Owner::Unreadable, false));

    let data = bench.reader.data.clone();
    let mode = |mode| std::fs::set_permissions(&data, PermissionsExt::from_mode(mode)).unwrap();
    mode(0o555);
    bench.vault.mute.store(true, Ordering::SeqCst);
    bench.vault.erased.store(0, Ordering::SeqCst);
    bench.signed_in(None);
    clearing(vec![bench.reader.clone()], Turn::Left)();
    assert_eq!(bench.files(), ["trace-marees.json"]);
    mode(0o755);
    let marked = async {
        while bench.files() != ["trace-marees.effacer"] {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    assert!(tokio::time::timeout(Duration::from_secs(10), marked).await.is_ok(), "{:?}", bench.files());
    assert_eq!((bench.vault.erased.load(Ordering::SeqCst), retry.is_finished()), (1, false));
    retry.abort();
}

/// Une reprise dort pour longtemps, et la personne efface tout par le bouton. Un nouvel échec a ses
/// propres essais, tout de suite. L'ancienne reprise, à son réveil, ne fait plus rien.
#[tokio::test]
async fn une_reprise_qui_dort_ne_retient_pas_la_suivante() {
    let mut bench = Bench::new("dort", "https://marees.exemple.fr");
    bench.reader.later = Duration::from_millis(1500);
    bench.vault.mute.store(true, Ordering::SeqCst);
    clearing(vec![bench.reader.clone()], Turn::Left)();
    let asleep = tokio::spawn(bench.reader.clone().clean_later());
    tokio::time::sleep(Duration::from_millis(50)).await;
    // Le bouton, puis ce que font les réglages après lui.
    bench.vault.mute.store(false, Ordering::SeqCst);
    bench.keep("");
    assert!(!bench.reader.clone().clean_later().await);

    // Une autre clé, une autre déconnexion, et cette fois le disque refuse un moment.
    bench.keep("autre-cle");
    std::fs::create_dir_all(bench.reader.file()).unwrap();
    (bench.reader.retries, bench.reader.later) = (const { &[Duration::from_millis(20); 5] }, Duration::from_secs(3600));
    clearing(vec![bench.reader.clone()], Turn::Left)();
    assert_eq!(bench.reader.owner(), Owner::Stale);
    let next = tokio::spawn(bench.reader.clone().clean_later());
    std::fs::remove_dir(bench.reader.file()).unwrap();
    let done = tokio::time::timeout(Duration::from_secs(20), next).await;
    assert!(done.is_ok_and(|done| done.unwrap()) && bench.files().is_empty());

    // L'ancienne se réveille alors qu'un troisième échec a sa reprise : elle s'arrête, sans rien appeler.
    bench.keep(KEY);
    bench.vault.mute.store(true, Ordering::SeqCst);
    clearing(vec![bench.reader.clone()], Turn::Left)();
    let last = tokio::spawn(bench.reader.clone().clean_later());
    let called = bench.vault.erased.load(Ordering::SeqCst);
    assert!(!tokio::time::timeout(Duration::from_secs(20), asleep).await.unwrap().unwrap());
    assert_eq!((bench.vault.erased.load(Ordering::SeqCst), last.is_finished()), (called, false));
    last.abort();
}

/// Le trousseau vient de refuser. La session qui change, dans un sens ou dans l'autre, ne le
/// rappelle pas : il ne l'est qu'après le long délai, ou par le bouton. Rien ne sert entre-temps.
/// Si le système rouvre sa demande à un seul appel, cet essai ne peut pas le dire.
#[test]
fn une_session_qui_change_ne_rappelle_pas_le_trousseau() {
    let mut bench = Bench::new("rappel", "https://marees.exemple.fr");
    bench.reader.later = Duration::from_secs(3600);
    bench.vault.mute.store(true, Ordering::SeqCst);
    let called = |bench: &Bench| (bench.vault.erased.load(Ordering::SeqCst), bench.vault.read.load(Ordering::SeqCst));
    bench.signed_in(None);
    clearing(vec![bench.reader.clone()], Turn::Left)();
    let once = called(&bench);
    for (account, turn) in [(Some(US), Turn::Opened), (None, Turn::Left), (Some("@autre:exemple.fr"), Turn::Opened)] {
        bench.signed_in(account);
        clearing(vec![bench.reader.clone()], turn)();
        assert_eq!(called(&bench), once, "{account:?}");
        assert_eq!(bench.reader.owner(), Owner::Stale, "{account:?}");
    }
    // Le long délai passé, la session qui s'ouvre le rappelle.
    bench.reader.later = Duration::ZERO;
    bench.vault.mute.store(false, Ordering::SeqCst);
    clearing(vec![bench.reader.clone()], Turn::Opened)();
    assert!(bench.vault_is_empty() && bench.files().is_empty());
}

/// Une clé saisie pendant qu'un effacement est réessayé : celle d'avant est partie d'abord, et les
/// essais s'arrêtent sans emporter la nouvelle.
#[tokio::test]
async fn les_reessais_laissent_une_cle_saisie_depuis() {
    let mut bench = Bench::new("reessai-saisie", "https://marees.exemple.fr");
    bench.reader.later = Duration::from_millis(200);
    // Sans trace, et la marque ne peut pas s'écrire : un dossier est à la place de son voisin.
    std::fs::remove_file(bench.reader.trace()).unwrap();
    let inside = bench.reader.doomed().with_extension("nouveau").join("dedans");
    std::fs::create_dir_all(&inside).unwrap();
    bench.vault.mute.store(true, Ordering::SeqCst);
    clearing(vec![bench.reader.clone()], Turn::Left)();
    assert!(bench.holds(KEY) && bench.reader.owner() == Owner::Stale);
    let retry = tokio::spawn(bench.reader.clone().clean_later());
    while bench.reader.locks.retried.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    std::fs::remove_dir_all(inside.parent().unwrap()).unwrap();
    bench.vault.mute.store(false, Ordering::SeqCst);
    bench.keep("autre-cle");
    assert!(tokio::time::timeout(Duration::from_secs(20), retry).await.unwrap().unwrap());
    assert!(bench.holds("autre-cle") && bench.files() == ["trace-marees.json"]);
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept);
}

/// Une trace illisible plus longtemps que les premières relectures, un compte ouvert : elle se relit
/// encore. Lisible, la clé du poste s'efface, et celle de ce compte reste.
#[tokio::test]
async fn une_trace_longtemps_illisible_se_relit_encore() {
    for machine in [true, false] {
        let server = "https://marees.exemple.fr";
        let bench = if machine { Bench::alone("tardive", server) } else { Bench::new("tardive", server) };
        let (trace, aside) = (bench.reader.trace(), bench.dir.join("a-cote"));
        std::fs::rename(&trace, &aside).unwrap();
        std::fs::create_dir(&trace).unwrap();
        bench.chat(Chat::Open(US.into()));
        clearing(vec![bench.reader.clone()], Turn::Opened)();
        let retry = tokio::spawn(bench.reader.clone().clean_later());
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(bench.holds(KEY) && !retry.is_finished(), "poste {machine}");
        {
            // Aucun essai ne lit pendant l'échange : sans trace du tout, il s'arrêterait là.
            let _vault = bench.reader.locks.vault.lock().unwrap();
            let _retried = bench.reader.locks.retried.lock().unwrap();
            std::fs::remove_dir(&trace).unwrap();
            std::fs::rename(&aside, &trace).unwrap();
        }
        assert!(tokio::time::timeout(Duration::from_secs(20), retry).await.unwrap().unwrap(), "poste {machine}");
        assert_eq!((bench.holds(KEY), bench.files().is_empty()), (!machine, machine), "poste {machine}");
    }
}

/// Dans l'app, chaque effacement qui peut rater est suivi de ses réessais. Ces chemins demandent
/// l'app : ils ne sont que lus.
#[test]
fn le_source_reessaie_apres_chaque_effacement() {
    let own = include_str!("../source.rs");
    let body = |name: &str| own.split(name).nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    for (name, first) in [
        ("fn clean_all(", "        clear();"),
        ("pub fn secret(", ".secret(on)"),
        ("pub fn keep(", ".keep(typed, shown)"),
    ] {
        let (_, after) = body(name).split_once(first).unwrap();
        assert!(after.contains("clean_later("), "{name}");
    }
}

// ------------------------------------------------ la clé du poste, sans compte

const ALONE: &str = "/releve?port=tous\nsans compte";

impl Bench {
    /// Aucun compte, et c'est sûr. Ce poste garde la clé sans compte, et l'a.
    fn alone(name: &str, server: &str) -> Self {
        let bench = Self::bare(name);
        bench.configure(server, ALONE);
        bench.signed_in(None);
        bench.keep(KEY);
        bench
    }

    /// La session du chat, dans cet état.
    fn chat(&self, chat: Chat) {
        self.unsure.store(chat == Chat::Unsure, Ordering::SeqCst);
        self.signed_in(if let Chat::Open(account) = &chat { Some(account) } else { None });
    }

    fn wipe(&self) {
        std::fs::remove_file(self.reader.trace()).unwrap();
        *self.vault.content.lock().unwrap() = None;
    }
}

/// À qui est la clé, dans chaque cas : la trace, la session du chat, et le réglage du poste.
#[test]
fn a_qui_est_la_cle_dans_chaque_cas() {
    use Owner::{Asleep, Stale, Unknown, Us};
    let server = "https://marees.exemple.fr";
    let bench = Bench::bare("tableau");
    let chats = [Chat::Open(US.into()), Chat::Nobody, Chat::Unsure];
    let owners = || {
        chats.clone().map(|chat| {
            bench.chat(chat);
            bench.reader.owner()
        })
    };
    // À un compte : le réglage n'y change rien.
    bench.configure(server, ALONE);
    bench.keep(KEY);
    for (path, name) in [(ALONE, "réglage vrai"), ("/releve", "réglage absent")] {
        bench.configure(server, path);
        assert_eq!(owners(), [Us, Unknown, Unknown], "{name}");
        bench.signed_in(Some("@autre:exemple.fr"));
        assert_eq!(bench.reader.owner(), Stale, "{name}");
    }
    // Au poste.
    bench.wipe();
    bench.configure(server, ALONE);
    bench.chat(Chat::Nobody);
    bench.keep(KEY);
    assert_eq!(owners(), [Stale, Us, Asleep]);
    for path in ["/releve", "/releve\nautre chose"] {
        bench.configure(server, path);
        assert_eq!(owners(), [Stale, Asleep, Asleep], "{path}");
        // Rien ne sert, rien ne s'efface, et le bouton qui supprime reste.
        for chat in [Chat::Nobody, Chat::Unsure] {
            bench.chat(chat);
            assert_eq!((bench.reader.clean(|_| true), bench.holds(KEY)), (None, true), "{path}");
            assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Left, "{path}");
        }
    }
    bench.typed("").unwrap();
    assert!(bench.vault_is_empty() && bench.files().is_empty());
}

/// Aucun compte, et c'est sûr : une déconnexion voulue ou un poste sans session, rien d'autre.
#[test]
fn seule_une_absence_sure_vaut_aucun_compte() {
    let out = |error: Option<&str>, kept, notice: Option<&str>| SessionState::LoggedOut {
        error: error.map(str::to_owned),
        kept,
        notice: notice.map(str::to_owned),
    };
    assert_eq!(Chat::of(out(None, false, None)), Chat::Nobody);
    assert_eq!(Chat::of(ready(US)), Chat::Open(US.into()));
    let entering = SessionState::LoggingIn { homeserver: "exemple.fr".into(), url: None };
    for state in [
        SessionState::Loading,
        SessionState::Rescue,
        entering,
        out(Some("Votre session a expiré."), false, None),
        out(None, true, None),
        out(None, false, Some("Pas de trousseau")),
    ] {
        assert_eq!(Chat::of(state.clone()), Chat::Unsure, "{state:?}");
    }
}

/// Une clé saisie sans compte : il faut le réglage, et une absence sûre. Avec un compte ouvert,
/// elle est à ce compte, et ne devient jamais celle du poste.
#[test]
fn une_cle_saisie_sans_compte_se_demande() {
    let server = "https://marees.exemple.fr";
    let bench = Bench::bare("saisie");
    for (path, chat, said) in
        [("/releve", Chat::Nobody, false), (ALONE, Chat::Unsure, false), (ALONE, Chat::Nobody, true)]
    {
        bench.configure(server, path);
        bench.chat(chat);
        // Ce que les réglages annoncent avant la saisie est ce qui se passe.
        assert_eq!(bench.reader.secret(true).unwrap().sans_compte, said);
        let kept = bench.typed(KEY);
        assert_eq!((kept.is_ok(), bench.holds(KEY)), (said, said));
        if !said {
            assert!(kept.is_err() && bench.files().is_empty());
        }
    }
    assert_eq!(std::fs::read_to_string(bench.reader.trace()).unwrap(), r#"{"poste":true}"#);
    // Remplacée, elle reste au poste.
    bench.typed("autre-cle").unwrap();
    assert!(bench.holds("autre-cle") && bench.reader.owner() == Owner::Us);

    // Un compte ouvert : celle du poste part, la nouvelle est à lui, même avec le réglage.
    bench.signed_in(Some(US));
    assert!(!bench.reader.secret(true).unwrap().sans_compte);
    bench.keep(KEY);
    bench.signed_in(None);
    assert_eq!(bench.reader.owner(), Owner::Unknown);
    let left = bench.reader.secret(true).unwrap();
    assert_eq!((left.etat, left.sans_compte), (SecretState::Left, false));
    assert!(bench.typed("autre-cle").unwrap_err().starts_with("Votre session n’est pas ouverte"));
    assert!(bench.holds(KEY));
}

/// Se connecter efface la clé du poste : quand elle ne peut pas servir, rien ne le conseille.
/// Chaque cas dit sa raison, à la page comme à la saisie. La clé d'un compte garde ses messages.
#[tokio::test]
async fn la_cle_du_poste_n_invite_pas_a_se_connecter() {
    const UNSURE: &str = "la clé gardée par ce poste ne sert que si aucun compte n’est ouvert, et Alpaga n’en est pas sûr. Relancez Alpaga sans vous connecter";
    const REMOVED: &str = "la configuration de ce poste ne permet plus de garder une clé sans compte";
    let server = service(fine()).await;
    let mut bench = Bench::alone("poste-messages", &server.uri());
    let refused = |why: &str| format!("La clé n’a pas été gardée\u{a0}: {why}.");
    let absent = ALONE.split('\n').next().unwrap();
    for (path, chat, why) in
        [(ALONE, Chat::Unsure, UNSURE), (absent, Chat::Nobody, REMOVED), (absent, Chat::Unsure, REMOVED)]
    {
        bench.configure(&server.uri(), path);
        bench.chat(chat);
        assert_eq!(bench.refresh().await["erreur"], why);
        assert_eq!(bench.typed("autre-cle").unwrap_err(), refused(why));
        assert!(bench.holds(KEY));
    }
    // Un fichier refusé : son erreur suffit.
    bench.configure(&server.uri(), "/releve\nautre chose");
    assert_eq!(bench.refresh().await["erreur"], "la configuration de ce poste est refusée (ligne 3 inconnue)");

    // Rien n'est encore gardé, et on ne sait pas.
    bench.wipe();
    bench.configure(&server.uri(), ALONE);
    bench.chat(Chat::Unsure);
    assert_eq!(bench.typed(KEY).unwrap_err(), refused(UNSURE));
    bench.configure(&server.uri(), absent);
    assert!(bench.typed(KEY).unwrap_err().starts_with("Votre session n’est pas ouverte"));

    // La clé d'un compte, même avec le réglage.
    bench.signed_in(Some(US));
    bench.keep(KEY);
    for (path, chat) in [(ALONE, Chat::Unsure), (ALONE, Chat::Nobody), (absent, Chat::Unsure)] {
        bench.configure(&server.uri(), path);
        bench.chat(chat);
        let said = bench.refresh().await;
        assert!(said["erreur"].as_str().unwrap().starts_with("votre session n’est pas encore ouverte"), "{said}");
        assert!(bench.typed("autre-cle").unwrap_err().starts_with("Votre session n’est pas ouverte"));
    }
    asked(&server).await.exactly(0);
}

/// Le fichier de trace, réécrit à la main au nom d'un autre, ne lui donne pas la clé : l'entrée du
/// trousseau dit à qui elle est. Rien ne part, et les réglages offrent d'effacer celle qui reste.
#[tokio::test]
async fn une_trace_reecrite_ne_donne_pas_la_cle() {
    const OTHER: &str = "@autre:exemple.fr";
    const MACHINE: &str = r#"{"poste":true}"#;
    let of = |account| serde_json::to_string(&Trace::of(account).unwrap()).unwrap();
    let cases = [
        // La clé d'un compte, donnée au poste, puis à un autre compte.
        (Chat::Open(US.into()), MACHINE.to_owned(), Chat::Nobody),
        (Chat::Open(US.into()), of(OTHER), Chat::Open(OTHER.into())),
        // Celle du poste, donnée à un compte.
        (Chat::Nobody, of(US), Chat::Open(US.into())),
    ];
    for (owner, forged, thief) in cases {
        let server = service(fine()).await;
        let mut bench = Bench::bare("reecrite");
        bench.configure(&server.uri(), ALONE);
        bench.chat(owner.clone());
        bench.keep(KEY);
        let trace = std::fs::read(bench.reader.trace()).unwrap();

        std::fs::write(bench.reader.trace(), &forged).unwrap();
        bench.chat(thief.clone());
        // Le fichier seul le dirait à nous.
        assert_eq!(bench.reader.owner(), Owner::Us, "{thief:?}");
        let page = bench.refresh().await;
        assert!(page["erreur"].as_str().unwrap().starts_with("une clé est encore gardée"), "{thief:?} {page}");
        assert!(page["marees"].is_null(), "{thief:?}");
        asked(&server).await.exactly(0);
        assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Left, "{thief:?}");
        assert!(bench.holds(KEY), "{thief:?}");

        // À qui elle est vraiment, elle sert encore.
        std::fs::write(bench.reader.trace(), trace).unwrap();
        bench.chat(owner.clone());
        assert!(bench.refresh().await["marees"].is_array(), "{owner:?}");
        assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept, "{owner:?}");
    }
}

/// Une entrée du trousseau qui ne dit pas à qui elle est ne sert pas. Elle s'efface, et une autre
/// se saisit.
#[tokio::test]
async fn une_cle_sans_signature_ne_sert_pas() {
    let server = service(fine()).await;
    let mut bench = Bench::new("sans-signature", &server.uri());
    let mut entry: Value = serde_json::from_str(bench.vault.content.lock().unwrap().as_ref().unwrap()).unwrap();
    entry.as_object_mut().unwrap().remove("signe").unwrap();
    *bench.vault.content.lock().unwrap() = Some(entry.to_string());
    assert!(bench.refresh().await["erreur"].as_str().unwrap().starts_with("une clé est encore gardée"));
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Left);
    asked(&server).await.exactly(0);
    bench.typed("").unwrap();
    assert!(bench.vault_is_empty());
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Absent);
    bench.keep(KEY);
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Kept);
}

/// La session se perd pendant que le trousseau répond : c'est elle que la page nomme, pas la clé.
#[tokio::test]
async fn une_session_perdue_pendant_que_le_trousseau_repond_se_dit() {
    let server = service(fine()).await;
    let mut bench = Bench::new("perdue-pendant", &server.uri());
    bench.vault.slow.store(true, Ordering::SeqCst);
    bench.ask();
    tokio::time::timeout(Duration::from_secs(20), async {
        while bench.vault.read.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("le trousseau n'est pas lu");
    bench.chat(Chat::Unsure);
    bench.vault.slow.store(false, Ordering::SeqCst);
    assert!(bench.next().await["erreur"].as_str().unwrap().starts_with("votre session n’est pas encore ouverte"));
    asked(&server).await.exactly(0);
}

/// Un compte remplace sa clé, et le fichier de trace passe « au poste » à cet instant, quel qu'il
/// soit : la nouvelle clé reste à ce compte, ou n'est pas gardée. Jamais au poste.
#[test]
fn remplacer_une_cle_ne_la_donne_jamais_au_poste() {
    const MACHINE: &str = r#"{"poste":true}"#;
    let server = "https://marees.exemple.fr";
    let (mut kept, mut moments) = (0, 0);
    for moment in 0.. {
        let mut bench = Bench::bare("remplacee");
        bench.configure(server, ALONE);
        bench.keep(KEY);
        // Le fichier change à la énième fois que la saisie demande où en est la session.
        let (trace, asked) = (bench.reader.trace(), Arc::new(AtomicUsize::new(0)));
        let (path, count) = (trace.clone(), asked.clone());
        let before = std::mem::replace(
            &mut bench.reader.account,
            Arc::new(move || {
                if count.fetch_add(1, Ordering::SeqCst) == moment {
                    std::fs::write(&path, MACHINE).unwrap();
                }
                Chat::Open(US.into())
            }),
        );
        let typed = bench.typed("autre-cle");
        if asked.load(Ordering::SeqCst) <= moment {
            break;
        }
        moments += 1;
        kept += usize::from(typed.is_ok());

        // Le compte parti, le fichier dit la clé au poste.
        bench.reader.account = before;
        bench.chat(Chat::Nobody);
        std::fs::write(&trace, MACHINE).unwrap();
        assert_eq!(bench.reader.owner(), Owner::Us, "moment {moment}");
        let left = bench.reader.secret(true).unwrap().etat;
        assert_eq!(left, SecretState::Left, "moment {moment}, {typed:?}");
    }
    // Il y a bien eu des moments à essayer, dont un où la clé a été gardée.
    assert!(moments >= 3 && kept >= 1, "{moments} moments, {kept} clés gardées");
}

/// La session change pendant la saisie, à n'importe quel moment avant que la clé soit signée : elle
/// n'est gardée pour personne, surtout pas pour la session suivante.
#[test]
fn une_cle_saisie_n_est_pas_a_la_session_suivante() {
    const OTHER: &str = "@autre:exemple.fr";
    let (us, other) = (Chat::Open(US.into()), Chat::Open(OTHER.into()));
    let cases = [(us.clone(), other.clone()), (us.clone(), Chat::Nobody), (us, Chat::Unsure), (Chat::Nobody, other)];
    // Sans clé gardée avant, et avec une.
    for ((typing, next), before) in cases.into_iter().flat_map(|case| [(case.clone(), false), (case, true)]) {
        let mut moments = 0;
        for moment in 1.. {
            let mut bench = Bench::bare("suivante");
            bench.configure("https://marees.exemple.fr", ALONE);
            bench.chat(typing.clone());
            if before {
                bench.keep(KEY);
            }
            let asked = Arc::new(AtomicUsize::new(0));
            let (count, first, then) = (asked.clone(), typing.clone(), next.clone());
            bench.reader.account =
                Arc::new(
                    move || {
                        if count.fetch_add(1, Ordering::SeqCst) < moment { first.clone() } else { then.clone() }
                    },
                );
            let typed = bench.typed("autre-cle");
            if asked.load(Ordering::SeqCst) <= moment {
                break;
            }
            moments += 1;
            let case = format!("{typing:?} puis {next:?}, moment {moment}, {typed:?}");
            assert!(typed.is_err() && !bench.holds("autre-cle"), "{case}");
        }
        assert!(moments >= 2, "{typing:?} puis {next:?}");
    }
}

/// Un autre enregistrement tient le verrou : la session de la saisie est celle d'avant l'attente.
#[test]
fn l_attente_ne_change_pas_a_qui_est_la_cle_saisie() {
    let bench = Bench::bare("attente");
    bench.configure("https://marees.exemple.fr", "/releve");
    let (asked, mut reader) = (Arc::new(AtomicUsize::new(0)), bench.reader.clone());
    let (count, now) = (asked.clone(), bench.reader.account.clone());
    reader.account = Arc::new(move || {
        let chat = now();
        count.fetch_add(1, Ordering::SeqCst);
        chat
    });
    let held = bench.reader.locks.vault.lock().unwrap();
    let typing = std::thread::spawn(move || reader.keep(KEY, Some("marees.exemple.fr")));
    let start = Instant::now();
    while asked.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(5));
    }
    bench.signed_in(Some("@autre:exemple.fr"));
    drop(held);
    assert!(typing.join().unwrap().unwrap_err().starts_with("Votre session a changé"));
    assert!(bench.vault_is_empty() && bench.files().is_empty());
}

/// Le fichier de trace change sans arrêt pendant qu'un compte remplace sa clé : ce que le trousseau
/// garde ne vient jamais de ce fichier.
#[test]
fn le_fichier_de_trace_n_entre_pas_au_trousseau() {
    let bench = Bench::new("melangee", "https://marees.exemple.fr");
    let (trace, over) = (bench.reader.trace(), AtomicBool::new(false));
    let ours = std::fs::read(&trace).unwrap();
    let ours_too = serde_json::from_slice::<Value>(&ours).unwrap();
    // À la première saisie, les deux portent la même : elle est remplacée une fois, au calme.
    bench.keep(KEY);
    assert!(!bench.holds(ours_too["sel"].as_str().unwrap()));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let next = trace.with_extension("melange");
            while !over.load(Ordering::SeqCst) {
                for content in [br#"{"poste":true}"#.as_slice(), &ours] {
                    let _ = std::fs::write(&next, content).and_then(|()| std::fs::rename(&next, &trace));
                }
            }
        });
        let start = Instant::now();
        let mut copied = false;
        while !copied && start.elapsed() < Duration::from_secs(1) {
            let _ = bench.typed(KEY);
            let content = bench.vault.content.lock().unwrap().clone();
            let entry = content.map(|content| serde_json::from_str::<Value>(&content).unwrap()["signe"].clone());
            copied = entry.is_some_and(|signed| signed["poste"] == true || signed == ours_too);
        }
        over.store(true, Ordering::SeqCst);
        assert!(!copied, "la signature du trousseau vient du fichier");
    });
}

/// Une version d'avant ce réglage lit la trace du poste comme une trace abîmée : elle efface.
#[test]
fn une_version_plus_ancienne_efface_la_cle_du_poste() {
    #[derive(Deserialize)]
    #[allow(dead_code)]
    struct Before {
        sel: String,
        compte: String,
    }
    let bench = Bench::alone("ancienne", "https://marees.exemple.fr");
    let machine = std::fs::read(bench.reader.trace()).unwrap();
    assert!(serde_json::from_slice::<Before>(&machine).is_err());
    // Celle d'un compte se lit des deux côtés.
    let account = serde_json::to_vec(&Trace::of(US).unwrap()).unwrap();
    assert!(serde_json::from_slice::<Before>(&account).is_ok());
    // Un champ qui ne dit pas vrai est une trace abîmée ici aussi.
    for broken in [r#"{"poste":false}"#, r#"{"poste":"oui"}"#, r#"{"poste":null}"#] {
        std::fs::write(bench.reader.trace(), broken).unwrap();
        assert_eq!(bench.reader.owner(), Owner::Stale, "{broken}");
    }
}

/// Garde 1 : la clé du poste ne part qu'au serveur affiché à la saisie. Garde 2 : la page ne
/// reçoit ni elle, ni l'adresse.
#[tokio::test]
async fn la_cle_du_poste_ne_part_qu_a_son_serveur() {
    let (here, moved) = (service(fine()).await, service(fine()).await);
    let mut bench = Bench::alone("poste-serveur", &here.uri());
    let page = bench.refresh().await;
    assert_eq!(page["marees"], json!([["Port-Neuf", "4,2"], ["La Crique", "1,1"]]));
    assert_eq!(asked(&here).await[0].headers["authorization"], format!("Bearer {KEY}"));
    let secret = serde_json::to_string(&bench.reader.secret(true).unwrap()).unwrap();
    for hidden in [KEY, "127.0.0.1", "releve"] {
        assert!(!page.to_string().contains(hidden) && !bench.opened().to_string().contains(hidden), "{hidden}");
    }
    assert!(!secret.contains(KEY));

    let shown = bench.reader.secret(true).unwrap().pour;
    bench.configure(&moved.uri(), ALONE);
    assert_eq!(bench.reader.secret(true).unwrap().etat, SecretState::Other);
    let page = bench.refresh().await;
    assert!(page["erreur"].as_str().unwrap().contains("n’a pas été envoyée") && page["marees"].is_null(), "{page}");
    assert!(bench.reader.keep("autre-cle", Some(&shown)).unwrap_err().contains("Le serveur a changé"));
    assert!(bench.holds(KEY));
    asked(&moved).await.exactly(0);
}

/// Garde 3 : un compte s'ouvre. La clé, les données et la trace s'effacent, une lecture en cours
/// n'écrit rien, et la page déjà ouverte reçoit de quoi ne plus montrer les produits.
#[tokio::test]
async fn un_compte_qui_s_ouvre_efface_la_cle_du_poste() {
    let empty = |page: &Value, said: &str| {
        assert!(page["marees"].is_null() && page["erreur"].as_str().unwrap().starts_with(said), "{page}");
    };
    // Le trousseau efface tout de suite, ou se fait attendre.
    for waits in [false, true] {
        let server = service(fine()).await;
        let gate = Gate::before(&server).await;
        let mut bench = Bench::alone("poste-compte", &gate.address);
        assert!(bench.refresh().await["marees"].is_array());
        gate.hold(&mut bench);
        bench.ask();
        until_asked(&server, 2).await;
        // Une connexion commence : rien ne sert, rien ne s'efface encore.
        bench.chat(Chat::Unsure);
        assert!(bench.opened()["marees"].is_null() && bench.holds(KEY));
        bench.chat(Chat::Open(US.into()));
        let clear = clearing(vec![bench.reader.clone()], Turn::Opened);
        gate.release();
        if waits {
            // La lecture en cours est arrêtée : relue, la page ne l'attend pas, et n'a plus rien à
            // montrer.
            assert!(bench.reader.reads.0.lock().unwrap()["marees"].running.is_none());
            empty(&bench.refresh().await, "ce que ce poste gardait");
            assert!(bench.silent().await);
            assert!(bench.holds(KEY));
        }
        clear();
        assert!(bench.vault_is_empty() && bench.files().is_empty());
        empty(&bench.refresh().await, "aucune clé");
        assert!(bench.silent().await && bench.files().is_empty());
        asked(&server).await.exactly(2);
        // Déconnecté ensuite : rien ne revient.
        bench.chat(Chat::Nobody);
        assert!(bench.refresh().await["marees"].is_null());
    }
    // Dans l'app, la page est relue avant l'effacement, et après.
    let all = include_str!("../source.rs").split("fn clean_all(").nth(1).unwrap().split("\n}\n").next().unwrap();
    let (before, after) = all.split_once("        clear();").unwrap();
    assert!(before.contains("one.owner().hides()") && before.contains("refresh(app, integration.key);"));
    assert!(after.contains("refresh(&app, integration.key);"));
}

/// Une lecture finie juste avant l'effacement, pas encore donnée à la page : elle ne la reçoit
/// pas après.
#[test]
fn une_lecture_finie_ne_se_donne_pas_apres_l_effacement() {
    let bench = Bench::alone("poste-tard", "https://marees.exemple.fr");
    let given = |id| {
        let mut given = false;
        bench.reader.reads.give("marees", id, || given = true);
        given
    };
    bench.reader.reads.0.lock().unwrap().insert("marees", Progress { last: 7, ..Progress::default() });
    assert!(given(7));
    bench.reader.forget(true).unwrap();
    assert!(!given(7));
}

/// Garde 3, l'app quittée avant la fin : la clé du poste est marquée dans l'événement même. Elle
/// ne sert plus, même si aucun compte n'est ouvert au lancement suivant, et tout s'efface.
#[test]
fn quittee_avant_la_fin_la_cle_du_poste_ne_revient_pas() {
    let server = "https://marees.exemple.fr";
    let left = |bench: &Bench| (bench.files(), bench.holds(KEY));
    for after in [Chat::Nobody, Chat::Unsure, Chat::Open(US.into())] {
        let bench = Bench::alone("poste-quittee", server);
        // Aucun compte : le lancement n'y touche pas.
        clearing(vec![bench.reader.clone()], Turn::Opened)();
        assert_eq!(left(&bench), (vec!["trace-marees.json".to_owned()], true));
        bench.chat(Chat::Open(US.into()));
        // Quittée : l'effacement n'a pas lieu.
        drop(clearing(vec![bench.reader.clone()], Turn::Opened));
        assert_eq!(left(&bench), (vec!["trace-marees.effacer".to_owned()], true), "{after:?}");
        bench.chat(after.clone());
        assert_eq!(bench.reader.owner(), Owner::Stale);
        clearing(vec![bench.reader.clone()], Turn::Opened)();
        assert_eq!(left(&bench), (vec![], false), "{after:?}");
    }
    // Quittée avant même l'événement : le compte est ouvert au lancement suivant.
    let bench = Bench::alone("poste-quittee", server);
    bench.chat(Chat::Open(US.into()));
    follow(|_| {}, || Some(ready(US)), {
        let reader = bench.reader.clone();
        move |turn| clearing(vec![reader.clone()], turn)()
    });
    assert_eq!(left(&bench), (vec![], false));
}

/// La trace ne se lit pas quand un compte s'ouvre, le temps d'un antivirus. Relue, elle se marque,
/// même si la session s'est perdue entre-temps : la clé du poste ne revient pas. Tant qu'elle ne
/// se lit pas, rien ne s'efface : ce peut être celle de ce compte.
#[test]
fn une_trace_illisible_se_relit_quand_un_compte_s_ouvre() {
    let server = "https://marees.exemple.fr";
    let us = || Chat::Open(US.into());
    // La clé est au poste ou à ce compte ; la trace revient à la relecture `back` ; le chat en est
    // alors là. La clé reste-t-elle ?
    for (machine, back, then, stays) in [
        (true, 2, us(), false),
        (true, 2, Chat::Unsure, false),
        // Quittée exprès, la déconnexion a déjà tout marqué : ce qui est là est venu depuis.
        (true, 2, Chat::Nobody, true),
        (true, 9, us(), true),
        (false, 2, us(), true),
        (false, 9, us(), true),
    ] {
        let case = format!("poste {machine}, relecture {back}, {then:?}");
        let mut bench = if machine { Bench::alone("illisible", server) } else { Bench::new("illisible", server) };
        bench.reader.retries = &[Duration::ZERO; 4];
        let (trace, aside) = (bench.reader.trace(), bench.dir.join("a-cote"));
        std::fs::rename(&trace, &aside).unwrap();
        std::fs::create_dir(&trace).unwrap();
        bench.chat(us());
        assert_eq!(bench.reader.owner(), Owner::Unreadable, "{case}");

        // La session est demandée une fois par relecture : c'est là que la trace revient.
        let (asked, now, late) = (AtomicUsize::new(0), us(), then.clone());
        let mut reader = bench.reader.clone();
        reader.account = Arc::new(move || {
            // La première est celle de l'ouverture.
            let turn = asked.fetch_add(1, Ordering::SeqCst);
            if turn == back {
                std::fs::remove_dir(&trace).unwrap();
                std::fs::rename(&aside, &trace).unwrap();
            }
            if turn < back { now.clone() } else { late.clone() }
        });
        clearing(vec![reader], Turn::Opened)();
        assert_eq!(bench.holds(KEY), stays, "{case}");
        // L'app relancée sans compte : la clé du poste ne sert que si elle devait rester.
        bench.chat(Chat::Nobody);
        assert_eq!(bench.reader.owner() == Owner::Us, machine && stays && back < 9, "{case}");
        assert_eq!(bench.files().is_empty(), !stays, "{case}");
    }
}

/// Le dossier de l'app a été vidé, et pas le trousseau : la clé qui y reste est à on ne sait qui.
/// Elle part avant que la trace dise « au poste », ou nomme un compte : l'app arrêtée juste après
/// la trace ne la trouve plus.
#[test]
fn une_cle_sans_trace_ne_devient_celle_de_personne() {
    let server = "https://marees.exemple.fr";
    let orphan = |name: &str| {
        let bench = Bench::new(name, server);
        std::fs::remove_dir_all(&bench.reader.data).unwrap();
        bench.configure(server, ALONE);
        bench
    };
    for chat in [Chat::Nobody, Chat::Open("@autre:exemple.fr".into())] {
        // La trace ne peut pas s'écrire : la clé d'avant était déjà partie.
        let bench = orphan("orpheline");
        bench.chat(chat.clone());
        let inside = bench.reader.trace().with_extension("nouveau").join("dedans");
        std::fs::create_dir_all(&inside).unwrap();
        assert_eq!(bench.typed("autre-cle").unwrap_err(), Reader::NOT_KEPT, "{chat:?}");
        assert!(bench.vault_is_empty() && bench.reader.owner() == Owner::Nobody, "{chat:?}");
        std::fs::remove_dir_all(inside.parent().unwrap()).unwrap();
        // Puis elle s'écrit, et la nouvelle clé ne remplace rien.
        bench.keep("autre-cle");
        assert!(bench.holds("autre-cle") && bench.vault.replaced.lock().unwrap().is_none(), "{chat:?}");
    }
    // Le trousseau se tait : aucune trace, donc rien ne sert.
    let bench = orphan("orpheline-muette");
    bench.chat(Chat::Nobody);
    bench.vault.mute.store(true, Ordering::SeqCst);
    assert!(bench.typed("autre-cle").unwrap_err().starts_with("Le trousseau de ce poste a refusé la clé"));
    assert!(bench.files().is_empty() && bench.holds(KEY));
    // Rien n'allait être gardé : rien ne part.
    bench.vault.mute.store(false, Ordering::SeqCst);
    bench.chat(Chat::Unsure);
    assert!(bench.typed("autre-cle").is_err() && bench.holds(KEY));
}

// ------------------------------------------------------- la session du chat

/// Ces états du chat, dans l'ordre, tels que le moteur les envoie : combien de fois
/// faut-il effacer ?
fn erasures(states: &[SessionState]) -> usize {
    let mut session = Session::default();
    states.iter().filter(|state| session.turn(&serde_json::to_string(state).unwrap()) == Some(Turn::Left)).count()
}

/// Un état du chat où cette session est ouverte.
fn ready(account: &str) -> SessionState {
    SessionState::Ready {
        user_id: account.into(),
        display_name: "Fictif".into(),
        avatar: None,
        verified: true,
        keys_missing: false,
        other_server: false,
    }
}

fn logged_out(error: Option<&str>) -> SessionState {
    SessionState::LoggedOut { error: error.map(str::to_owned), kept: false, notice: None }
}

/// Le compte est celui d'une session ouverte, et d'aucun autre état du chat.
#[test]
fn le_compte_se_lit_dans_une_session_ouverte() {
    let user_id = || US.to_owned();
    let locked =
        SessionState::NeedsRecovery { user_id: user_id(), error: Some("Clé refusée.".into()), other_server: false };
    for state in [SessionState::Syncing { user_id: user_id() }, locked, ready(US)] {
        assert_eq!(opened_by(state).as_deref(), Some(US));
    }
    let entering = SessionState::LoggingIn { homeserver: "exemple.fr".into(), url: None };
    for state in [SessionState::Loading, SessionState::Rescue, entering, logged_out(None), logged_out(Some("Perdue."))]
    {
        assert_eq!(opened_by(state), None);
    }
}

/// Du lancement à la déconnexion, tel que l'app le suit : le chat ouvert, ses événements, et
/// ce qui s'efface à chaque pas.
#[test]
fn chaque_etat_du_chat_agit_sur_ce_qui_est_garde() {
    type Hear = Box<dyn Fn(&str) + Send + Sync>;
    // Ce poste lancé dans cet état du chat ; rend de quoi lui en envoyer d'autres.
    let launch = |bench: &Bench, state: SessionState| {
        let (reader, account) = (bench.reader.clone(), bench.account.clone());
        *account.lock().unwrap() = opened_by(state.clone());
        let mut heard: Option<Hear> = None;
        let chat = Arc::new(Mutex::new(state));
        let now = chat.clone();
        let now = move || Some(now.lock().unwrap().clone());
        follow(|hear| heard = Some(hear), now, move |turn| clearing(vec![reader.clone()], turn)());
        // L'état du chat change, puis l'événement part. `late` : il arrive après le suivant.
        move |state: SessionState, late: Option<SessionState>| {
            let now = late.unwrap_or_else(|| state.clone());
            *account.lock().unwrap() = opened_by(now.clone());
            *chat.lock().unwrap() = now;
            heard.as_ref().unwrap()(&serde_json::to_string(&state).unwrap());
        }
    };
    let gone = |bench: &Bench| bench.vault_is_empty() && bench.files().is_empty();
    let there = |bench: &Bench| bench.holds(KEY) && bench.files() == ["trace-marees.json"];
    let bench = || Bench::new("suivi", "https://marees.exemple.fr");

    // Un effacement interrompu reprend dès le lancement, avant toute session.
    let one = bench();
    one.reader.doom().unwrap();
    let _ = launch(&one, SessionState::Loading);
    assert!(gone(&one));
    drop(one);

    // Session déjà ouverte au lancement : rien ne bouge, puis la déconnexion efface.
    let one = bench();
    let say = launch(&one, ready(US));
    assert!(there(&one));
    say(ready(US), None);
    assert!(there(&one));
    say(logged_out(None), None);
    assert!(gone(&one));
    drop(one);

    // Perdue, puis reprise par le même compte : tout reste. Par un autre : tout s'efface.
    let one = bench();
    let say = launch(&one, SessionState::Loading);
    say(ready(US), None);
    say(logged_out(Some("Votre session a expiré.")), None);
    say(ready(US), None);
    assert!(there(&one));
    say(logged_out(Some("Votre session a expiré.")), None);
    assert!(there(&one));
    say(SessionState::Syncing { user_id: "@autre:exemple.fr".into() }, None);
    assert!(gone(&one));
    drop(one);

    // Le lancement qui suit une session perdue.
    let one = bench();
    launch(&one, logged_out(None))(logged_out(None), None);
    assert!(there(&one));
    drop(one);

    // Le serveur refuse la session pendant que la personne se déconnecte : tout s'efface.
    let one = bench();
    let say = launch(&one, ready(US));
    say(logged_out(Some("Votre session a expiré.")), None);
    say(logged_out(None), None);
    assert!(gone(&one));
    drop(one);

    // Des événements en retard sur l'état du chat. La session est de nouveau ouverte : rien ne
    // s'efface. Elle est fermée : une ouverture ancienne n'efface rien non plus.
    let one = bench();
    let say = launch(&one, ready(US));
    say(logged_out(None), Some(ready(US)));
    assert!(there(&one));
    say(ready(US), Some(logged_out(Some("Votre session a expiré."))));
    assert!(there(&one));
    drop(one);

    // Rouverte par un autre compte, dont l'ouverture est arrivée la première : tout s'efface.
    let one = bench();
    let say = launch(&one, ready(US));
    say(ready("@autre:exemple.fr"), None);
    assert!(there(&one));
    say(logged_out(None), Some(ready("@autre:exemple.fr")));
    assert!(gone(&one));
    drop(one);

    // Après une déconnexion en retard, la suivante compte encore.
    let one = bench();
    let say = launch(&one, ready(US));
    say(logged_out(None), Some(ready(US)));
    assert!(there(&one));
    say(logged_out(None), None);
    assert!(gone(&one));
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
    let left = || logged_out(None);
    let lost = || logged_out(Some("Votre session a expiré."));
    let syncing = || SessionState::Syncing { user_id: user_id() };
    let locked = || SessionState::NeedsRecovery { user_id: user_id(), error: None, other_server: false };
    let ready = || ready(US);
    let entering = || SessionState::LoggingIn { homeserver: "exemple.fr".into(), url: None };
    // Déconnexion voulue, d'où qu'elle parte.
    for open in [syncing(), locked(), ready()] {
        assert_eq!(erasures(&[SessionState::Loading, open, left()]), 1);
    }
    // Session expirée, puis le lancement suivant, sans session.
    assert_eq!(erasures(&[SessionState::Loading, syncing(), ready(), lost()]), 0);
    assert_eq!(erasures(&[SessionState::Loading, lost()]), 0);
    assert_eq!(erasures(&[SessionState::Loading, left()]), 0);
    // Perdue pendant ce lancement, puis quittée exprès : une fois, et une seule.
    assert_eq!(erasures(&[ready(), lost()]), 0);
    assert_eq!(erasures(&[ready(), lost(), left(), left()]), 1);
    let cancelled = || out(Some("Connexion annulée."), false, None);
    assert_eq!(erasures(&[ready(), lost(), entering(), cancelled()]), 0);
    assert_eq!(erasures(&[ready(), left(), entering(), cancelled(), left()]), 1);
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
    let mut session = Session { open: true, opened: true };
    for payload in ["", "pas du json", "\"loggedOut\"", r#"{"kind":"loggedOut"}"#] {
        assert_eq!(session.turn(payload), None, "{payload}");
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
        let settings = Settings::read(file.as_bytes());
        assert_eq!(may_keep(&settings, &registry, |_| false), followed, "{file}");
        // Sa trace est là : suivi, même si le fichier ne la nomme plus.
        assert!(may_keep(&settings, &registry, |integration| integration.key == "marees"), "{file}");
        // Seule une intégration à source laisse une trace.
        assert_eq!(may_keep(&settings, &registry, |integration| integration.key == "simple"), followed, "{file}");
    }
}

/// Un poste qui ne nomme aucune intégration, et n'en porte aucune trace : la session du chat
/// n'est pas écoutée, rien n'atteint le trousseau ni un fichier, et il n'y a aucune case. S'il
/// en nomme une qui a une source, elle est suivie, même éteinte. Les derniers chemins sont lus
/// dans le source : ils demandent l'app.
#[test]
fn sur_un_poste_qui_ne_nomme_rien_aucune_source_n_est_suivie() {
    let registry = registre::all();
    for file in ["", "{}", r#"{"marees":true,"notes":true}"#] {
        let settings = Settings::read(file.as_bytes());
        assert!(!may_keep(&settings, &registry, |_| false), "{file}");
        assert!(settings.boxes(registry.iter().map(|(integration, _)| *integration)).is_empty(), "{file}");
    }
    for (integration, _) in &registry {
        let named = Settings::read(json!({ integration.key: false }).to_string().as_bytes());
        assert_eq!(named.boxes(registry.iter().map(|(integration, _)| *integration)).len(), 1);
        assert_eq!(may_keep(&named, &registry, |_| false), integration.source.is_some(), "{}", integration.key);
    }
    let own = include_str!("../source.rs");
    let body = |name: &str| own.split(name).nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    // Sans rien à suivre, on sort avant d'écouter.
    let watch = body("pub fn watch(");
    let out = watch.find("if !may_keep(&reglage::current(app), &registre::all(), traced) {\n        return;").unwrap();
    assert!(out < watch.find("listen_any(").unwrap());
    // Le vrai trousseau et les dossiers de l'app n'ont qu'une porte, `reader`. Elle demande
    // une intégration : celles du registre, ou celle de l'onglet qui s'ouvre.
    assert_eq!(own.matches("&Keychain").count(), 1);
    assert_eq!(own.matches("app_local_data_dir()").count(), 1);
    assert!(body("fn reader(").contains("&Keychain") && body("fn reader(").contains("app_local_data_dir()"));
    assert_eq!(own.matches("reader(app, integration)").count(), 4);
    for name in ["fn clean_all(", "fn known("] {
        assert!(body(name).contains("registre::all().into_iter()"), "{name}");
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
    let server = service(fine()).await;
    let gate = Gate::before(&server).await;
    let mut bench = Bench::new("deconnexion", &gate.address);
    bench.refresh().await;
    gate.hold(&mut bench);
    bench.ask();
    until_asked(&server, 2).await;
    std::fs::remove_file(bench.dir.join("config/marees.txt")).unwrap();
    bench.reader.doom().unwrap();
    bench.signed_in(None);
    assert_eq!(bench.reader.clean(|_| true), Some(Ok(())));
    gate.release();
    assert!(bench.silent().await);
    assert!(bench.vault_is_empty() && bench.files().is_empty());
    // Rien à effacer n'est pas un échec.
    assert_eq!(bench.reader.clean(|_| true), None);
    bench.reader.doom().unwrap();
    assert_eq!(bench.reader.clean(|_| true), Some(Ok(())));
    bench.typed("").unwrap();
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
