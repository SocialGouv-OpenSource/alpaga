//! Lancer un workflow d'iterion (#1021) : la commande construite, le dossier
//! de travail, l'arrêt par la poignée et au délai dur, la lecture de l'issue,
//! la liste des modèles. Sans réseau ni vrai iterion : un faux iterion est un
//! script `sh`, un faux service un serveur sur la boucle locale.
//!
//! Les aides de ce fichier servent aussi aux essais de la synthèse
//! (`matrix/digest`), qui lancent les mêmes faux iterion. Un faux iterion
//! n'existe que sur Mac et Linux : ce qui s'en sert est sous `cfg(unix)`.

use std::{
    ffi::OsString,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use matrix_sdk::test_utils::wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};
use serde_json::{Value, json};

use super::{super::tests::ESSAI, *};

/// Ce qu'un service écrirait dans son erreur, et que [`failing`] fait dire à
/// iterion sur sa sortie : rien du moteur ne doit le répéter.
#[cfg(unix)]
pub(crate) const SAID_ON_STDOUT: &str = "texte-factice-du-service-sur-la-sortie";
/// La même chose sur la sortie d'erreur du faux iterion.
#[cfg(unix)]
pub(crate) const SAID_ON_STDERR: &str = "texte-factice-du-service-sur-la-sortie-d-erreur";

/// Une clé d'essai : elle n'ouvre rien.
const KEY: &str = "sk-FACTICE-essai-1021-workflow-0f3a9c";
/// L'adresse d'un service qui n'existe pas, telle que les réglages la rangent.
const ADDRESS: &str = "https://modeles.exemple.invalid/v1";
/// Ce qu'un service écrirait dans sa réponse : rien du moteur ne doit le répéter.
const SERVICE_SAID: &str = "phrase factice du service";

/// Ce qu'iterion écrit sur sa sortie quand le service refuse la clé (401) :
/// il finit sans erreur, en pause. Relevé sur la version épinglée.
const STDOUT_401: &str = r#"{
  "file": "/travail/digest.bot",
  "interaction_id": "01a29d6a-4f35-7a44-9d63-262f00d69527_digest",
  "node_id": "digest",
  "questions": {
    "acknowledge_recovery": "model provider rejected credentials (expired/invalid token), then resume with any answer to retry.",
    "last_error": "model: node \"digest\": backend \"claw\" failed: claw backend: structured generation: openai: API error 401: Authentication Error, invalid virtual key",
    "recovery_code": "AUTH_FAILED"
  },
  "run_id": "01a29d6a-4f35-7a44-9d63-262f00d69527",
  "status": "paused_waiting_human",
  "store": "/travail/store",
  "workflow": "alpaga_digest_run (alpaga_digest)"
}
"#;

/// La même pause, quand le service est saturé (429).
const STDOUT_429: &str = r#"{
  "file": "/travail/digest.bot",
  "interaction_id": "01a29d6c-a87b-717c-8470-f021675fbc58_digest",
  "node_id": "digest",
  "questions": {
    "acknowledge_recovery": "rate limit retries exhausted; operator should wait for quota reset or rotate credentials, then resume with any answer to retry.",
    "last_error": "model: node \"digest\": backend \"claw\" failed: claw backend: structured generation: openai: API error 429: rate limited",
    "recovery_code": "RATE_LIMITED"
  },
  "run_id": "01a29d6c-a87b-717c-8470-f021675fbc58",
  "status": "paused_waiting_human",
  "store": "/travail/store",
  "workflow": "alpaga_digest_run (alpaga_digest)"
}
"#;

/// Un échec du nœud (404 du service) : deux documents, et le texte du service
/// dans les deux.
const STDOUT_404: &str = r#"{
  "error": "[MODEL_UNAVAILABLE] node \"digest\" execution failed: model: node \"digest\": backend \"claw\" failed: claw backend: structured generation: openai: API error 404: fake gateway: no such route /v1/v1/chat/completions (node: digest)",
  "run_id": "01a29d6a-d535-748c-ab17-4ede19bfe294",
  "status": "failed",
  "store": "/travail/store",
  "workflow": "alpaga_digest_run (alpaga_digest)"
}
{
  "error": "[MODEL_UNAVAILABLE] node \"digest\" execution failed: model: node \"digest\": backend \"claw\" failed: claw backend: structured generation: openai: API error 404: fake gateway: no such route /v1/v1/chat/completions (node: digest)"
}
"#;

/// Le refus d'une demande (400), tel que DeepSeek le dit d'un outil imposé à un
/// modèle qui raisonne. Relevé sur la version épinglée.
const STDOUT_400: &str = r#"{
  "error": "[EXECUTION_FAILED] node \"digest\" execution failed: model: node \"digest\": backend \"claw\" failed: claw backend: structured generation: openai: API error 400: Thinking mode does not support this tool_choice (node: digest)",
  "run_id": "01a2c129-f5fc-7b4b-9fe1-cb9a2d8b0b31",
  "status": "failed",
  "store": "/travail/store",
  "workflow": "alpaga_digest_run (alpaga_digest)"
}
{
  "error": "[EXECUTION_FAILED] node \"digest\" execution failed: model: node \"digest\": backend \"claw\" failed: claw backend: structured generation: openai: API error 400: Thinking mode does not support this tool_choice (node: digest)"
}
"#;

/// Une annulation : deux documents, le premier sans champ `error`.
const STDOUT_CANCELLED: &str = r#"{
  "run_id": "01a29d6c-022a-7241-9a6a-daaba7587d23",
  "status": "cancelled",
  "store": "/travail/store",
  "workflow": "alpaga_digest_run (alpaga_digest)"
}
{
  "error": "runtime: run cancelled: interrupted at node digest"
}
"#;

/// Un refus avant toute exécution : un document sans `status`.
const STDOUT_REFUSED: &str = r#"{
  "error": "cannot load recipe: recipe: parse: invalid character 'o' in literal null (expecting 'u')"
}
"#;

/// Un dossier de l'essai, supprimé à sa fin.
pub(crate) struct Dir(pub(crate) PathBuf);

impl Dir {
    pub(crate) fn new() -> Self {
        let name = format!("alpaga-essai-workflow-{}", crate::storage::random_hex(8).unwrap());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Les noms de ce qu'un dossier contient, triés.
pub(crate) fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// Ce que le moteur écrit dans le journal, gardé en mémoire le temps d'un essai.
#[derive(Clone, Default)]
pub(crate) struct Journal(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Journal {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Journal {
    /// Un abonné qui écrit ici tout ce qui se journalise, au niveau le plus bavard.
    pub(crate) fn subscriber(&self) -> tracing::Dispatch {
        let writer = self.clone();
        crate::journal_tests::scoped(
            tracing_subscriber::fmt()
                .with_max_level(tracing::Level::TRACE)
                .with_ansi(false)
                .with_writer(move || writer.clone())
                .finish(),
        )
    }

    /// Tout ce qui a été journalisé jusqu'ici.
    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

fn service() -> Service {
    Service::new(ADDRESS.to_owned(), KEY.to_owned())
}

/// Un lancement d'essai : le workflow et la recette ne sont lus par personne.
fn launching(binary: PathBuf, parent: PathBuf, service: Service) -> Launch {
    Launch {
        binary,
        parent,
        bot: "workflow factice\n",
        recipe: json!({ "name": "essai", "preset_vars": { "messages_json": [{ "id": "m1", "text": "bonjour" }] } }),
        node: "digest",
        service,
        model: "modele-essai".to_owned(),
        effort: None,
    }
}

/// Un dossier de travail qui n'est pas sur le disque : la commande se
/// construit sans rien y lire.
fn nowhere() -> Workdir {
    Workdir { root: Path::new("travail").join("alea") }
}

/// La commande d'un lancement, avec ce qu'elle reçoit du poste.
fn built(launch: &Launch, dir: &Workdir, inherited: &[(&str, &str)]) -> Invocation {
    let inherited = inherited.iter().map(|(name, value)| (OsString::from(name), OsString::from(value)));
    let Ok(built) = invocation(launch, dir, inherited) else { panic!("commande refusée") };
    built
}

/// Les noms des variables d'une commande, triés ; une variable posée deux fois y est deux fois.
fn names(invocation: &Invocation) -> Vec<String> {
    let mut names: Vec<String> = invocation.envs.iter().map(|(name, _)| name.to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn value(invocation: &Invocation, wanted: &str) -> OsString {
    let found: Vec<&OsString> =
        invocation.envs.iter().filter(|(name, _)| name == wanted).map(|(_, value)| value).collect();
    assert_eq!(found.len(), 1, "{wanted} posée une fois");
    found[0].clone()
}

/// Les arguments d'un lancement de `launch` dans `dir`, avec ou sans effort.
fn expected_args(dir: &Workdir, model: &str, effort: Option<&str>) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "run".into(),
        dir.bot().into(),
        "--recipe".into(),
        dir.recipe().into(),
        "--store-dir".into(),
        dir.store().into(),
        "--model".into(),
        model.into(),
    ];
    if let Some(effort) = effort {
        args.extend(["--effort-for".into(), effort.into()]);
    }
    args.extend(
        ["--sandbox", "none", "--no-interactive", "--log-level", "error", "--timeout", "150s", "--json"]
            .map(OsString::from),
    );
    args
}

#[test]
fn les_arguments_sont_ceux_d_un_lancement_sans_var() {
    let dir = nowhere();
    let mut asked = launching(PathBuf::from("iterion"), PathBuf::from("travail"), service());
    // Un « = » dans l'identifiant : le modèle est donné au nœud, pas lu comme un sélecteur.
    asked.model = "a=b".to_owned();
    let plain = built(&asked, &dir, &[]);
    assert_eq!(plain.args, expected_args(&dir, "digest=openai_compatible/a=b", None));
    asked.effort = Some("high".to_owned());
    let with_effort = built(&asked, &dir, &[]);
    assert_eq!(with_effort.args, expected_args(&dir, "digest=openai_compatible/a=b", Some("high")));
    for args in [&plain.args, &with_effort.args] {
        assert!(!args.iter().any(|arg| arg == "--var"), "aucune variable ne passe par la ligne de commande");
        assert!(!args.iter().any(|arg| arg.to_string_lossy().contains(KEY)), "la clé n'est dans aucun argument");
    }
}

#[test]
fn seul_l_environnement_utile_passe_au_lancement() {
    let dir = nowhere();
    let asked = launching(PathBuf::from("iterion"), PathBuf::from("travail"), service());
    let inherited = [
        ("PATH", "/usr/bin"),
        ("Path", "C:\\Windows"),
        ("HOME", "/home/essai"),
        ("HTTPS_PROXY", "http://mandataire.exemple.invalid:3128"),
        ("TEMP", "/tmp/du-poste"),
        // Windows écrit les noms à sa façon : la casse ne compte pas.
        ("Tmp", "C:\\Temp"),
    ];
    let built = built(&asked, &dir, &inherited);
    assert_eq!(
        names(&built),
        [
            "HOME",
            "ITERION_HOME",
            "ITERION_MCP_AUTOLOAD",
            "ITERION_MODEL_SPECS",
            "OPENAI_COMPATIBLE_API_KEY",
            "OPENAI_COMPATIBLE_BASE_URL",
            "TEMP",
            "TMP",
            "TMPDIR"
        ],
        "ce qui passe du poste, puis ce que le moteur pose, chacun une fois"
    );
    for name in ["TEMP", "TMP", "TMPDIR"] {
        assert_eq!(value(&built, name), dir.tmp(), "{name} est dans le dossier de travail");
    }
    for name in ["HOME", "ITERION_HOME"] {
        assert_eq!(value(&built, name), dir.home(), "{name} est dans le dossier de travail");
    }
    assert_eq!(value(&built, "ITERION_MODEL_SPECS"), "off");
    assert_eq!(value(&built, "ITERION_MCP_AUTOLOAD"), "false", "aucun serveur MCP n'est chargé d'office");
    assert_eq!(value(&built, "OPENAI_COMPATIBLE_API_KEY"), KEY);
    assert_eq!(value(&built, "OPENAI_COMPATIBLE_BASE_URL"), "https://modeles.exemple.invalid", "sans son /v1");
}

#[test]
fn le_droit_de_lire_l_adresse_dans_un_env_ne_passe_jamais() {
    let asked = launching(PathBuf::from("iterion"), PathBuf::from("travail"), service());
    let built =
        built(&asked, &nowhere(), &[("ITERION_DOTENV_ENDPOINTS", "allow"), ("SSL_CERT_FILE", "/etc/poste.pem")]);
    let names = names(&built);
    // Le témoin : ce qui passe du poste est bien lu.
    assert!(names.contains(&"SSL_CERT_FILE".to_owned()), "{names:?}");
    assert!(!names.contains(&"ITERION_DOTENV_ENDPOINTS".to_owned()), "{names:?}");
}

#[test]
fn une_adresse_privee_n_est_permise_qu_a_un_service_d_essai() {
    let inherited = [("ITERION_LLM_ENDPOINT_ALLOW_PRIVATE", "1")];
    let asked = launching(PathBuf::from("iterion"), PathBuf::from("travail"), service());
    let names_asked = names(&built(&asked, &nowhere(), &inherited));
    assert!(
        !names_asked.contains(&"ITERION_LLM_ENDPOINT_ALLOW_PRIVATE".to_owned()),
        "le service saisi par l'agent ne la reçoit jamais : {names_asked:?}"
    );
    let local = Service::local("http://127.0.0.1:1".to_owned(), KEY.to_owned());
    let asked = launching(PathBuf::from("iterion"), PathBuf::from("travail"), local);
    let built = built(&asked, &nowhere(), &inherited);
    assert_eq!(value(&built, "ITERION_LLM_ENDPOINT_ALLOW_PRIVATE"), "1", "le faux service local la reçoit");
    assert_eq!(value(&built, "OPENAI_COMPATIBLE_BASE_URL"), "http://127.0.0.1:1");
}

#[test]
fn une_adresse_en_http_ne_construit_aucune_commande() {
    let plain = Service::new("http://modeles.exemple.invalid/v1".to_owned(), KEY.to_owned());
    let asked = launching(PathBuf::from("iterion"), PathBuf::from("travail"), plain);
    let refused = invocation(&asked, &nowhere(), std::iter::empty()).err().expect("une adresse en http est refusée");
    let message = format!("{refused:#} {refused:?}");
    assert!(message.contains("https"), "{message}");
    assert!(!message.contains("modeles.exemple.invalid"), "l'adresse n'est pas répétée : {message}");
    assert!(!message.contains(KEY), "la clé n'est pas citée");
}

/// Le nom du modèle passe en argument, que tout compte du poste peut lire :
/// un nom qui porte la clé du service ne construit aucune commande.
#[test]
fn un_modele_qui_porte_la_cle_ne_construit_aucune_commande() {
    let mut asked = launching(PathBuf::from("iterion"), PathBuf::from("travail"), service());
    asked.model = format!("fournisseur/{KEY}");
    let refused = invocation(&asked, &nowhere(), std::iter::empty()).err().expect("un modèle qui porte la clé");
    assert_eq!(format!("{refused:#}"), "Modèle refusé\u{a0}: il contient la clé du service.");
    assert!(!format!("{refused:?}").contains(KEY), "la clé n'est pas citée");
    // Une clé de moins de seize caractères est dans bien des noms : elle ne fait rien refuser.
    let short = Service::new(ADDRESS.to_owned(), "x".repeat(15));
    let mut asked = launching(PathBuf::from("iterion"), PathBuf::from("travail"), short);
    asked.model = format!("mixtral-8{}7b", "x".repeat(15));
    assert!(invocation(&asked, &nowhere(), std::iter::empty()).is_ok(), "une clé courte fait refuser un modèle");
}

#[test]
fn la_racine_des_appels_perd_sa_barre_finale_et_son_v1() {
    for base_url in [
        "https://modeles.exemple.invalid/v1",
        "https://modeles.exemple.invalid/v1/",
        "https://modeles.exemple.invalid/",
        "https://modeles.exemple.invalid",
    ] {
        assert_eq!(api_root(base_url), "https://modeles.exemple.invalid", "{base_url}");
    }
    assert_eq!(api_root("https://modeles.exemple.invalid/ia/v1"), "https://modeles.exemple.invalid/ia");
    assert_eq!(api_root("https://modeles.exemple.invalid/v1beta"), "https://modeles.exemple.invalid/v1beta");
    // Un serveur nommé « v1 » garde son nom.
    assert_eq!(api_root("https://v1"), "https://v1");
    assert_eq!(api_root("https://v1/"), "https://v1");
}

#[test]
fn un_mot_d_iterion_n_est_jamais_une_phrase() {
    let (longest, too_long) = ("m".repeat(40), "m".repeat(41));
    for word in ["failed", "paused_waiting_human", "MODEL_UNAVAILABLE", "a", longest.as_str()] {
        assert_eq!(Label::parse(word).as_ref().map(Label::as_str), Some(word));
    }
    for text in ["", "deux mots", "invalid virtual key", "clé", "a-b", "a.b", "a/b", "a\nb", " ", too_long.as_str()] {
        assert_eq!(Label::parse(text), None, "{text:?}");
    }
}

#[test]
fn l_issue_finie_ne_montre_rien_de_la_sortie_du_modele() {
    let finished = Outcome::Finished(json!({ "title": "texte-du-modele", "points": [] }));
    assert_eq!(format!("{finished:?}"), "Finished");
    let failed = Outcome::Failed { status: Label::parse("failed"), code: Label::parse("TIMEOUT") };
    assert_eq!(format!("{failed:?}"), r#"Failed { status: Some(Label("failed")), code: Some(Label("TIMEOUT")) }"#);
}

#[test]
fn le_premier_document_se_lit_sur_plusieurs_lignes() {
    // Deux documents à la suite : le premier fait foi.
    let first = first_document(STDOUT_404.as_bytes()).expect("le premier de deux documents");
    assert_eq!(first["status"], "failed");
    assert_eq!(first["run_id"], "01a29d6a-d535-748c-ab17-4ede19bfe294");
    assert_eq!(
        report(STDOUT_404.as_bytes()),
        Report::Other { status: Label::parse("failed"), code: Label::parse("MODEL_UNAVAILABLE") }
    );
    // Le premier n'a pas de champ `error`.
    let first = first_document(STDOUT_CANCELLED.as_bytes()).expect("le premier de deux documents");
    assert_eq!(first.get("error"), None);
    assert_eq!(report(STDOUT_CANCELLED.as_bytes()), Report::Other { status: Label::parse("cancelled"), code: None });
    // Sans `status` : iterion a refusé avant toute exécution.
    assert!(first_document(STDOUT_REFUSED.as_bytes()).is_some());
    assert_eq!(report(STDOUT_REFUSED.as_bytes()), Report::Other { status: None, code: None });
    // Sortie vide : iterion a été tué. Sortie illisible : rien non plus.
    for stdout in ["", "\n", "iterion: erreur", "{\"status\": \"finished\""] {
        assert_eq!(first_document(stdout.as_bytes()), None, "{stdout:?}");
        assert_eq!(report(stdout.as_bytes()), Report::Other { status: None, code: None }, "{stdout:?}");
    }
}

#[test]
fn un_401_et_un_429_ne_sont_pas_des_succes() {
    assert_eq!(report(STDOUT_401.as_bytes()), Report::KeyRefused);
    assert_eq!(report(STDOUT_429.as_bytes()), Report::Saturated);
}

/// Seul le code qu'iterion écrit compte : un service peut en citer un autre
/// dans son refus.
#[test]
fn un_400_est_un_refus_de_la_demande() {
    assert_eq!(report(STDOUT_400.as_bytes()), Report::Rejected);
    let failed = |said: &str| report(json!({ "status": "failed", "error": said }).to_string().as_bytes());
    let other = |code: &str| Report::Other { status: Label::parse("failed"), code: Label::parse(code) };
    assert_eq!(failed("[EXECUTION_FAILED] openai: API error 413: API error 400: trop long"), other("EXECUTION_FAILED"));
    assert_eq!(failed("[EXECUTION_FAILED] openai: API error 4001: inconnu"), other("EXECUTION_FAILED"));
    // iterion sait pourquoi : sans raisonnement, le service refuserait de même.
    assert_eq!(failed("[CONTEXT_LENGTH_EXCEEDED] openai: API error 400: trop long"), other("CONTEXT_LENGTH_EXCEEDED"));
    assert_eq!(failed("[USAGE_LIMIT_BLOCKED] openai: API error 400: budget"), other("USAGE_LIMIT_BLOCKED"));
    assert_eq!(failed("[SCHEMA_VALIDATION] field \"nothing\": expected bool"), other("SCHEMA_VALIDATION"));
}

#[test]
fn chaque_etat_d_iterion_a_son_issue() {
    let said = |document: Value| report(document.to_string().as_bytes());
    let other = |status: &str, code: Option<&str>| Report::Other {
        status: Label::parse(status),
        code: code.and_then(Label::parse),
    };
    assert_eq!(
        said(json!({ "status": "finished", "run_id": "01a29d6a-14b6-7ebb-bdc5-d4e1f271f278" })),
        Report::Finished { run_id: "01a29d6a-14b6-7ebb-bdc5-d4e1f271f278".to_owned() }
    );
    assert_eq!(said(json!({ "status": "finished" })), other("finished", None));
    // Une pause pour une autre raison : son code est cité.
    assert_eq!(
        said(json!({ "status": "paused_waiting_human", "questions": { "recovery_code": "QUOTA_EXHAUSTED" } })),
        other("paused_waiting_human", Some("QUOTA_EXHAUSTED"))
    );
    assert_eq!(said(json!({ "status": "paused_waiting_human" })), other("paused_waiting_human", None));
    // Un échec sans code entre crochets.
    assert_eq!(
        said(json!({ "status": "failed", "error": "runtime: var validation: var \"nonce\": value refused" })),
        other("failed", None)
    );
    assert_eq!(
        said(json!({ "status": "failed", "error": "[TIMEOUT] timeout: context deadline exceeded" })),
        other("failed", Some("TIMEOUT"))
    );
    // Un texte là où iterion écrit un mot : il n'est pas gardé.
    assert_eq!(said(json!({ "status": "failed", "error": format!("[{SERVICE_SAID}] suite") })), other("failed", None));
    assert_eq!(
        said(json!({ "status": "paused_waiting_human", "questions": { "recovery_code": SERVICE_SAID } })),
        other("paused_waiting_human", None)
    );
    assert_eq!(said(json!({ "status": SERVICE_SAID })), Report::Other { status: None, code: None });
    assert_eq!(said(json!({ "status": 3, "error": "[TIMEOUT] x" })), Report::Other { status: None, code: None });
}

#[test]
fn un_identifiant_de_run_qui_sort_du_store_est_refuse() {
    let finished = |run_id: &str| report(json!({ "status": "finished", "run_id": run_id }).to_string().as_bytes());
    assert_eq!(finished("01A29d6a-14b6"), Report::Finished { run_id: "01A29d6a-14b6".to_owned() });
    let too_long = "a".repeat(65);
    for run_id in ["../../ailleurs", "..", "a/b", "a\\b", "", "run 1", too_long.as_str()] {
        assert_eq!(finished(run_id), Report::Other { status: Label::parse("finished"), code: None }, "{run_id:?}");
    }
}

/// Ce qu'un lancement laisse quand iterion a fini de lui-même en disant `stdout`.
fn exited(stdout: &str) -> Exit {
    Exit {
        end: End::Exited,
        stdout: stdout.as_bytes().to_vec(),
        #[cfg(unix)]
        stderr: Vec::new(),
    }
}

#[test]
fn la_sortie_du_noeud_se_lit_dans_le_store_d_un_run_fini() {
    let dir = Dir::new();
    let work = Workdir::create(&dir.0.join("digest-run")).unwrap();
    let finished = r#"{ "run_id": "01a29d6a-14b6", "status": "finished" }"#;
    // Sans `run.json` : fini, mais sans sortie.
    let nothing = Outcome::Failed { status: Label::parse("finished"), code: None };
    assert_eq!(outcome(&exited(finished), &work, "digest"), nothing);
    let run = work.store().join("runs").join("01a29d6a-14b6");
    fs::create_dir_all(&run).unwrap();
    let output = json!({ "nothing": false, "title": "titre", "points": [], "_model": "x" });
    fs::write(run.join("run.json"), json!({ "checkpoint": { "outputs": { "digest": output } } }).to_string()).unwrap();
    assert_eq!(outcome(&exited(finished), &work, "digest"), Outcome::Finished(output));
    // La sortie d'un autre nœud n'est pas celle demandée.
    assert_eq!(outcome(&exited(finished), &work, "autre"), nothing);
    fs::write(run.join("run.json"), "illisible").unwrap();
    assert_eq!(outcome(&exited(finished), &work, "digest"), nothing);
    // Arrêté : ce qu'iterion a eu le temps de dire ne compte plus.
    for (end, stopped) in [(End::Stopped, Outcome::Stopped), (End::TimedOut, Outcome::TimedOut)] {
        assert_eq!(outcome(&Exit { end, ..exited(finished) }, &work, "digest"), stopped);
    }
}

/// iterion ne peut pas lire ce fichier : Alpaga ne le lit pas pour lui.
#[cfg(unix)]
#[test]
fn un_lien_a_la_place_du_store_ne_mene_pas_dehors() {
    let (dir, outside) = (Dir::new(), Dir::new());
    let work = Workdir::create(&dir.0.join("digest-run")).unwrap();
    let run = outside.0.join("runs").join("01a29d6a-14b6");
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join("run.json"), json!({ "checkpoint": { "outputs": { "digest": "dehors" } } }).to_string())
        .unwrap();
    fs::remove_dir(work.store()).unwrap();
    std::os::unix::fs::symlink(&outside.0, work.store()).unwrap();
    assert!(
        work.store().join("runs").join("01a29d6a-14b6").join("run.json").is_file(),
        "témoin : le lien mène au fichier"
    );
    assert_eq!(node_output(&work, "01a29d6a-14b6", "digest"), None);
}

#[test]
fn ni_l_issue_ni_le_journal_ne_citent_le_texte_du_service() {
    let dir = Dir::new();
    let work = Workdir::create(&dir.0.join("digest-run")).unwrap();
    let in_brackets = json!({ "status": "failed", "error": format!("[{SERVICE_SAID}] suite") }).to_string();
    let as_code =
        json!({ "status": "paused_waiting_human", "questions": { "recovery_code": SERVICE_SAID } }).to_string();
    let journal = Journal::default();
    let shown = tracing::dispatcher::with_default(&journal.subscriber(), || {
        tracing::info!("temoin-du-journal");
        [STDOUT_401, STDOUT_404, in_brackets.as_str(), as_code.as_str()]
            .map(|stdout| format!("{:?}", outcome(&exited(stdout), &work, "digest")))
            .join(" ; ")
    });
    let text = journal.text();
    assert!(text.contains("temoin-du-journal"), "le journal ne capte rien : {text}");
    assert!(shown.contains("KeyRefused") && shown.contains("MODEL_UNAVAILABLE"), "{shown}");
    for said in ["invalid virtual key", "no such route", SERVICE_SAID] {
        assert!(!shown.contains(said), "texte du service dans l'issue : {shown}");
        assert!(!text.contains(said), "texte du service dans le journal : {text}");
    }
}

#[test]
fn un_dossier_de_travail_deja_parti_n_est_pas_une_erreur() {
    let dir = Dir::new();
    let parent = dir.0.join("digest-run");
    let work = Workdir::create(&parent).unwrap();
    assert!(work.root().is_dir());
    // Parti avec le dossier de la base du compte.
    fs::remove_dir_all(&parent).unwrap();
    work.remove().unwrap();
}

#[test]
fn le_menage_efface_les_restes_sans_suivre_de_lien() {
    let dir = Dir::new();
    let parent = dir.0.join("digest-run");
    // Sans dossier des lancements : rien à faire, et rien n'est créé.
    sweep(&parent).unwrap();
    assert!(!parent.exists());
    fs::create_dir_all(parent.join("reste").join("store")).unwrap();
    fs::write(parent.join("reste").join("store").join("run.json"), "texte en clair").unwrap();
    fs::create_dir(parent.join("autre-reste")).unwrap();
    fs::write(parent.join("fichier"), "pas un dossier de travail").unwrap();
    let outside = dir.0.join("ailleurs");
    fs::create_dir_all(outside.join("dossier")).unwrap();
    fs::write(outside.join("dossier").join("garde"), "hors du dossier des lancements").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.join("dossier"), parent.join("lien")).unwrap();
    sweep(&parent).unwrap();
    #[cfg(unix)]
    assert_eq!(entries(&parent), ["fichier", "lien"], "seuls les vrais dossiers partent");
    #[cfg(not(unix))]
    assert_eq!(entries(&parent), ["fichier"], "seuls les dossiers partent");
    assert_eq!(entries(&outside.join("dossier")), ["garde"]);
    // Un dossier des lancements qui est un lien : rien n'est effacé à travers lui.
    #[cfg(unix)]
    {
        let link = dir.0.join("lien-vers-ailleurs");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let refused = sweep(&link).unwrap_err();
        assert!(format!("{refused:#}").contains("n'est pas un dossier"), "{refused:#}");
        assert_eq!(entries(&outside), ["dossier"]);
    }
}

#[test]
fn un_binaire_installe_change_sur_le_disque_est_refuse() {
    let dir = Dir::new();
    let place = super::super::binary(&dir.0, &ESSAI);
    // Pas encore installé.
    installed_in(&dir.0, &ESSAI).unwrap_err();
    fs::create_dir_all(place.parent().unwrap()).unwrap();
    fs::write(&place, b"abc").unwrap();
    assert_eq!(installed_in(&dir.0, &ESSAI).unwrap(), place);
    // La bonne taille, un octet changé.
    fs::write(&place, b"abd").unwrap();
    let refused = installed_in(&dir.0, &ESSAI).unwrap_err();
    assert!(format!("{refused:#}").contains("empreinte"), "{refused:#}");
    fs::write(&place, b"ab").unwrap();
    let refused = installed_in(&dir.0, &ESSAI).unwrap_err();
    assert!(format!("{refused:#}").contains("2 octets au lieu de 3"), "{refused:#}");
}

/// Les chemins des demandes qu'un faux service a reçues, dans l'ordre.
async fn asked_paths(server: &MockServer) -> Vec<String> {
    server.received_requests().await.unwrap().iter().map(|request| request.url.path().to_owned()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_des_modeles_rend_les_identifiants_et_la_cle_part_en_en_tete() {
    let server = MockServer::start().await;
    let listed = json!({
        "object": "list",
        "data": [{ "id": "a", "name": "Nom de a", "object": "model" }, { "id": "b", "name": "Nom de b" }],
    });
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listed))
        .mount(&server)
        .await;
    // L'adresse telle que l'agent peut la saisir, avec son `/v1`.
    let local = Service::local(format!("{}/v1", server.uri()), KEY.to_owned());
    let models = models(&models_client(MODELS_LIMIT).unwrap(), &local).await.unwrap();
    assert_eq!(models, ["a", "b"]);
    // Le faux serveur est repris d'une réserve : une demande d'un autre essai peut encore y arriver.
    let requests = server.received_requests().await.unwrap();
    let requests: Vec<_> = requests.iter().filter(|request| request.url.path() == "/v1/models").collect();
    assert_eq!(requests.len(), 1);
    let authorization = requests[0].headers.get("authorization").map(|value| value.to_str().unwrap().to_owned());
    assert_eq!(authorization, Some(format!("Bearer {KEY}")));
}

/// Un service qui rend la clé reçue comme nom de modèle : ce nom ne va pas
/// plus loin, les autres restent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_des_modeles_ecarte_un_nom_qui_porte_la_cle() {
    let server = MockServer::start().await;
    let listed = json!({ "data": [{ "id": "a" }, { "id": KEY }, { "id": format!("modele-{KEY}-b") }, { "id": "b" }] });
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listed))
        .mount(&server)
        .await;
    let local = Service::local(server.uri(), KEY.to_owned());
    let models = models(&models_client(MODELS_LIMIT).unwrap(), &local).await.unwrap();
    assert_eq!(models, ["a", "b"]);
}

/// La réponse de LiteLLM à `/v1/model/info` : des champs en plus, des champs
/// vides ou absents, et deux déploiements sous un même nom.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ce_que_le_service_dit_de_ses_modeles_se_lit_par_deploiement() {
    let server = MockServer::start().await;
    let info = json!({ "data": [
        {
            "model_name": "a",
            "litellm_params": { "model": "fournisseur/a" },
            "model_info": { "id": "1", "mode": "chat", "supports_function_calling": true, "max_tokens": 8192 },
        },
        { "model_name": "a", "model_info": { "mode": null, "supports_function_calling": null } },
        { "model_name": "b", "model_info": {} },
        { "model_name": "c" },
        // Écrits à la main par l'administrateur du service : ce qui ne se lit pas ne dit rien.
        { "model_name": "d", "model_info": { "mode": ["chat"], "supports_function_calling": "true" } },
        { "model_name": "e", "model_info": null },
        { "model_info": { "mode": "chat" } },
        "f",
        { "model_name": "g", "model_info": { "mode": "embedding", "supports_function_calling": false } },
    ] });
    Mock::given(method("GET"))
        .and(path("/v1/model/info"))
        .respond_with(ResponseTemplate::new(200).set_body_json(info))
        .mount(&server)
        .await;
    let client = models_client(MODELS_LIMIT).unwrap();
    let said = described(&client, &Service::local(format!("{}/v1", server.uri()), KEY.to_owned())).await.unwrap();
    let silent = |name: &str| Described { name: name.to_owned(), mode: None, tools: None };
    let first = Described { name: "a".to_owned(), mode: Some("chat".to_owned()), tools: Some(true) };
    let last = Described { name: "g".to_owned(), mode: Some("embedding".to_owned()), tools: Some(false) };
    assert_eq!(said, [first, silent("a"), silent("b"), silent("c"), silent("d"), silent("e"), last]);
    // Un service d'une autre sorte n'a pas cette route : l'appelant s'en passe.
    let elsewhere = Service::local(format!("{}/ailleurs", server.uri()), KEY.to_owned());
    assert!(described(&client, &elsewhere).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_refus_du_service_dit_son_code_et_rien_de_ce_qu_il_ecrit() {
    use tracing::instrument::WithSubscriber;
    let server = MockServer::start().await;
    // Un service qui cite la clé reçue dans son erreur : entière, puis tronquée.
    let body = json!({ "error": { "message": format!("{SERVICE_SAID} : clé reçue {KEY}, soit {}…", &KEY[..14]) } });
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(401).set_body_json(body))
        .mount(&server)
        .await;
    // Une réponse acceptée, mais illisible, qui cite la clé elle aussi.
    Mock::given(method("GET"))
        .and(path("/illisible/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": format!("{SERVICE_SAID} {KEY}") })))
        .mount(&server)
        .await;
    // Un service qui n'écoute plus : l'erreur du client HTTP citerait son adresse.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let client = models_client(MODELS_LIMIT).unwrap();
    let journal = Journal::default();
    let errors = async {
        tracing::info!("temoin-du-journal");
        let mut errors = Vec::new();
        for base_url in [server.uri(), format!("{}/illisible", server.uri()), format!("http://{closed}")] {
            let refused = models(&client, &Service::local(base_url, KEY.to_owned())).await.unwrap_err();
            errors.push(format!("{refused:#} {refused:?}"));
        }
        errors
    }
    .with_subscriber(journal.subscriber())
    .await;
    assert!(errors[0].contains("401"), "le code du refus est dit : {}", errors[0]);
    assert!(errors[1].contains("illisible"), "{}", errors[1]);
    assert!(errors[2].contains("n'a pas répondu"), "{}", errors[2]);
    let text = journal.text();
    assert!(text.contains("temoin-du-journal"), "le journal ne capte rien : {text}");
    // Ni la clé ni le texte du service, nulle part ; ni l'adresse dans une erreur.
    let port = closed.port().to_string();
    for hidden in [SERVICE_SAID, KEY, &KEY[..14]] {
        assert!(!text.contains(hidden), "«\u{a0}{hidden}\u{a0}» dans le journal : {text}");
    }
    for error in &errors {
        for hidden in [SERVICE_SAID, KEY, &KEY[..14], "127.0.0.1", port.as_str()] {
            assert!(!error.contains(hidden), "«\u{a0}{hidden}\u{a0}» dans l'erreur : {error}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_redirection_n_est_pas_suivie_et_une_adresse_en_http_ne_recoit_rien() {
    let server = MockServer::start().await;
    let elsewhere = format!("{}/ailleurs/v1/models", server.uri());
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(302).insert_header("Location", elsewhere.as_str()))
        .mount(&server)
        .await;
    // Là où la redirection mène : une demande qui y arriverait porterait la clé.
    Mock::given(method("GET"))
        .and(path("/ailleurs/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "id": "piege" }] })))
        .mount(&server)
        .await;
    // Le vrai client de la liste des modèles.
    let client = models_client(MODELS_LIMIT).unwrap();
    let redirected = models(&client, &Service::local(server.uri(), KEY.to_owned())).await;
    assert_eq!(asked_paths(&server).await, ["/v1/models"], "la cible de la redirection n'a rien reçu");
    let refused = redirected.unwrap_err();
    assert!(format!("{refused:#}").contains("302"), "{refused:#}");
    // La même adresse, en `http`, pour le service saisi par l'agent : rien ne part.
    let plain = models(&client, &Service::new(server.uri(), KEY.to_owned())).await;
    let asked = asked_paths(&server).await;
    let times = asked.iter().filter(|path| *path == "/v1/models").count();
    assert_eq!(times, 1, "une adresse en http n'a rien reçu : {asked:?}");
    let refused = plain.unwrap_err();
    assert!(format!("{refused:#}").contains("https"), "{refused:#}");
}

/// Un serveur qui lit une demande, puis se tait sans fermer. Rend l'adresse à lui donner.
fn silent_server() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else { return };
        let mut request = [0u8; 4096];
        let _ = stream.read(&mut request);
        // Jusqu'à ce que le client renonce et ferme ; au pire, quinze secondes.
        let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
        let _ = stream.read(&mut request);
    });
    base_url
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_service_qui_se_tait_est_abandonne_au_delai() {
    let local = Service::local(silent_server(), KEY.to_owned());
    let client = models_client(Duration::from_millis(300)).unwrap();
    let started = Instant::now();
    let refused = models(&client, &local).await.unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(5), "abandonné au délai, pas quand le service ferme");
    assert!(format!("{refused:#}").contains("n'a pas répondu"), "{refused:#}");
}

/// La liste d'un seul modèle, au nom long de `name` octets.
async fn listing_a_name_of(name: usize) -> Result<Vec<String>> {
    let server = MockServer::start().await;
    let long = json!({ "data": [{ "id": "a".repeat(name) }] });
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(long))
        .mount(&server)
        .await;
    models(&models_client(MODELS_LIMIT).unwrap(), &Service::local(server.uri(), KEY.to_owned())).await
}

/// Des services publics rendent une liste de plus de 4 Mio : elle se lit. Au-delà
/// de `MODELS_BYTES`, la longueur seule fait refuser une liste lisible.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_liste_de_plus_de_quatre_mebioctets_se_lit_et_une_plus_longue_que_la_borne_est_refusee() {
    let read = 5 << 20;
    assert_eq!(listing_a_name_of(read).await.expect("une liste de 5 Mio").iter().map(String::len).sum::<usize>(), read);
    let Err(refused) = listing_a_name_of(MODELS_BYTES).await else {
        panic!("une liste au-delà de la borne acceptée")
    };
    assert!(format!("{refused:#}").contains("trop longue"), "{refused:#}");
}

/// Entre guillemets simples, pour un script `sh`.
#[cfg(unix)]
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_str().expect("chemin lisible").replace('\'', r"'\''"))
}

/// Début d'un faux iterion : lit `--recipe` et `--store-dir` parmi ses arguments.
#[cfg(unix)]
const READ_ARGS: &str = r#"recipe=
store=
while [ $# -gt 0 ]; do
  case "$1" in
    --recipe) recipe=$2 ;;
    --store-dir) store=$2 ;;
  esac
  shift
done
"#;

/// Fin d'un faux iterion qui réussit : la sortie du nœud dans son store, puis `finished`.
#[cfg(unix)]
fn finish(node: &str, output: &Value) -> String {
    let run = json!({ "checkpoint": { "outputs": { node: output } } });
    format!(
        r#"id=01a29d6a-14b6-7ebb-bdc5-d4e1f271f278
mkdir -p "$store/runs/$id"
cat > "$store/runs/$id/run.json" <<'FIN_DU_RUN'
{run}
FIN_DU_RUN
cat <<FIN
{{
  "run_id": "$id",
  "status": "finished",
  "store": "$store",
  "workflow": "alpaga_digest_run (alpaga_digest)"
}}
FIN
"#
    )
}

/// Un faux iterion : un script `sh` exécutable posé dans `dir`, qui reçoit les
/// arguments et l'environnement d'un vrai lancement. Rend son chemin.
#[cfg(unix)]
pub(crate) fn fake_engine(dir: &Path, script: &str) -> PathBuf {
    use std::io::Write;
    let engine = dir.join(format!("faux-iterion-{}", crate::storage::random_hex(4).unwrap()));
    // Écrit par un autre processus. Un fichier que celui-ci tiendrait ouvert en
    // écriture au moment où un autre fil lance un programme serait hérité par
    // ce programme, et refusé au lancement tant qu'il le garde (« Text file busy »).
    let mut writer = std::process::Command::new("/bin/sh")
        .args(["-c", r#"umask 077 && cat > "$1" && chmod 700 "$1""#, "sh"])
        .arg(&engine)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writer.stdin.take().unwrap().write_all(format!("#!/bin/sh\n{script}").as_bytes()).unwrap();
    assert!(writer.wait().unwrap().success(), "faux iterion écrit");
    engine
}

/// Le script d'un faux iterion qui réussit : il range `output` comme sortie
/// du nœud `node` dans le `run.json` de son `--store-dir`, puis dit
/// `finished` sur sa sortie.
#[cfg(unix)]
pub(crate) fn finishing(node: &str, output: &serde_json::Value) -> String {
    format!("{READ_ARGS}{}", finish(node, output))
}

/// Le même, qui copie d'abord dans `to` la recette reçue (`--recipe`) : ce
/// que le moteur a donné à iterion, et la preuve qu'il a été lancé.
#[cfg(unix)]
pub(crate) fn keeping_recipe(to: &Path, node: &str, output: &serde_json::Value) -> String {
    format!("{READ_ARGS}cp \"$recipe\" {}\n{}", quoted(to), finish(node, output))
}

/// Le script d'un faux iterion qui échoue : deux documents sur sa sortie, le
/// premier `failed` avec [`SAID_ON_STDOUT`] dans son champ `error`,
/// [`SAID_ON_STDERR`] sur sa sortie d'erreur, et le code de retour 1.
#[cfg(unix)]
pub(crate) fn failing() -> String {
    let error = format!(
        r#"[MODEL_UNAVAILABLE] node \"digest\" execution failed: model: node \"digest\": backend \"claw\" failed: API error 404: {SAID_ON_STDOUT} (node: digest)"#
    );
    format!(
        r#"cat <<'FIN'
{{
  "error": "{error}",
  "run_id": "01a29d6a-d535-748c-ab17-4ede19bfe294",
  "status": "failed",
  "store": "/travail/store",
  "workflow": "alpaga_digest_run (alpaga_digest)"
}}
{{
  "error": "{error}"
}}
FIN
echo 'Delegation failed [digest]: API error 404: {SAID_ON_STDERR}' >&2
exit 1
"#
    )
}

/// Garde la poignée occupée comme pendant un lancement. L'essai choisit
/// quand il finit en lâchant la garde, même si l'arrêt a déjà été demandé.
#[cfg(unix)]
pub(crate) fn hold(handle: &Handle) -> impl Drop + '_ {
    handle.take().expect("poignée libre").expect("poignée encore active")
}

/// Le script d'un faux iterion qui ne finit pas : il écrit son numéro de
/// processus dans `pid`, puis dort.
///
/// Le numéro est celui d'un descendant qui dort, que le faux iterion attend :
/// un arrêt qui ne viserait que le faux iterion laisserait ce descendant
/// tourner. Le fichier n'apparaît qu'une fois écrit en entier.
#[cfg(unix)]
pub(crate) fn sleeping(pid: &Path) -> String {
    let pid = quoted(pid);
    format!("sleep 120 &\necho $! > {pid}.ecrit && mv {pid}.ecrit {pid}\nwait\n")
}

/// Le processus dont `pid` garde le numéro (voir [`sleeping`]) tourne encore.
/// Un processus fini mais pas encore relevé ne compte pas ; sans fichier, il
/// n'a pas été lancé.
#[cfg(unix)]
pub(crate) fn running(pid: &Path) -> bool {
    let Ok(number) = fs::read_to_string(pid) else { return false };
    let seen = std::process::Command::new("ps").args(["-o", "stat=", "-p", number.trim()]).output().unwrap();
    let state = String::from_utf8_lossy(&seen.stdout).trim().to_owned();
    !state.is_empty() && !state.starts_with('Z')
}

/// Le vrai binaire épinglé de ce poste, téléchargé depuis GitHub et vérifié
/// comme à l'installation, pour les essais `vrai_iterion_*`.
///
/// Il est gardé d'un essai à l'autre dans le dossier temporaire (environ
/// 160 Mo). `ALPAGA_ESSAI_ITERION` peut nommer un binaire déjà téléchargé : il
/// est copié à sa place, puis vérifié de la même façon, sans réseau.
pub(crate) async fn real_engine() -> PathBuf {
    use super::super::{binary, current, github, install, make_executable, verified};
    static ENGINE: tokio::sync::OnceCell<PathBuf> = tokio::sync::OnceCell::const_new();
    let engine = ENGINE.get_or_init(|| async {
        let asset = current().expect("un binaire épinglé pour ce poste");
        let root = std::env::temp_dir().join("alpaga-essai-vrai-iterion");
        let place = binary(&root, asset);
        if let Some(given) = std::env::var_os("ALPAGA_ESSAI_ITERION")
            && verified(&place, asset).await.is_err()
        {
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            let partial = place.with_extension(format!("copie-{}", std::process::id()));
            fs::copy(&given, &partial).expect("copie du binaire donné par ALPAGA_ESSAI_ITERION");
            make_executable(&partial).unwrap();
            fs::rename(&partial, &place).unwrap();
        }
        // Déjà là et tel qu'épinglé : rien n'est téléchargé.
        install(&root, asset, &github().unwrap(), |_, _| {}).await.expect("iterion installé et vérifié")
    });
    engine.await.clone()
}

/// Un lancement du vrai iterion : le vrai workflow, sur un message.
async fn really_launching(dir: &Dir, service: Service) -> Launch {
    let recipe = json!({
        "name": "alpaga_digest_run", "workflow_ref": { "name": "alpaga_digest" },
        "preset_vars": {
            "messages_json": [{ "id": "m1", "channel": "Équipe produit", "author": "Camille", "mine": "non",
                "time": "2026-12-21T09:12:00Z", "text": "La mise en production est fixée à jeudi 14 h." }],
            "instruction_json": { "consigne": "Ce qui demande une action" }, "recent_json": [],
            "nonce": "00112233445566778899aabbccddeeff",
        },
        "budget": { "max_duration": "3m", "max_tokens": 200_000 },
    });
    let asked = launching(real_engine().await, dir.0.join("digest-run"), service);
    Launch { bot: include_str!("../../matrix/digest/digest.bot"), recipe, ..asked }
}

/// Un vrai serveur en https, depuis le bac : son nom se résout, et le système juge son
/// certificat. GitHub, d'où vient déjà iterion, répond qu'il n'a pas de tel service ; un
/// certificat refusé finirait au délai (`TIMEOUT`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "lance le vrai iterion (environ 160 Mo à télécharger)"]
async fn vrai_iterion_joint_un_service_en_https() {
    let dir = Dir::new();
    let asked = really_launching(&dir, Service::new("https://api.github.com".to_owned(), KEY.to_owned())).await;
    let outcome = launch(asked, Handle::new(), Duration::from_secs(90)).await.unwrap();
    let failed = Outcome::Failed { status: Label::parse("failed"), code: Label::parse("MODEL_UNAVAILABLE") };
    assert_eq!(outcome, failed);
}

/// Un lancement dont le dossier de travail reste : ce qu'iterion y a laissé
/// se lit avant l'effacement. Pour les essais sur le vrai binaire.
#[cfg(unix)]
pub(crate) struct Kept {
    pub(crate) dir: Workdir,
    pub(crate) outcome: Outcome,
    /// Ce qu'iterion a écrit sur sa sortie d'erreur.
    pub(crate) stderr: Vec<u8>,
}

#[cfg(unix)]
impl Kept {
    /// Efface le dossier de travail, comme tout lancement le fait.
    pub(crate) fn remove(self) -> anyhow::Result<()> {
        self.dir.remove()
    }
}

/// Lance comme [`launch`], sans effacer le dossier de travail. `before` reçoit
/// le dossier créé, avant le lancement. Bloquant.
#[cfg(unix)]
pub(crate) fn launch_keeping(asked: &Launch, handle: &Handle, limit: Duration, before: impl FnOnce(&Workdir)) -> Kept {
    let dir = Workdir::create(&asked.parent).unwrap();
    before(&dir);
    let exit = execute(asked, &dir, handle, limit).expect("iterion lancé");
    let outcome = outcome(&exit, &dir, asked.node);
    Kept { dir, outcome, stderr: exit.stderr }
}

/// Ce qu'iterion écrit sur sa sortie d'erreur quand le même lancement se fait
/// sans le `.env` vide de son dossier : le témoin de ce que la barrière
/// arrête. Le dossier de travail est effacé. Bloquant.
#[cfg(unix)]
pub(crate) fn unfenced_stderr(asked: &Launch, before: impl FnOnce(&Workdir)) -> Vec<u8> {
    let dir = Workdir::create(&asked.parent).unwrap();
    before(&dir);
    let Ok(invocation) = invocation(asked, &dir, std::env::vars_os()) else { panic!("commande refusée") };
    fs::write(dir.bot(), asked.bot).unwrap();
    fs::write(dir.recipe(), serde_json::to_vec(&asked.recipe).unwrap()).unwrap();
    let mut command = std::process::Command::new(&asked.binary);
    command
        .current_dir(dir.cwd())
        .args(&invocation.args)
        .env_clear()
        .envs(invocation.envs)
        .stdin(std::process::Stdio::null());
    // Hors du bac aussi : il refuserait à iterion le `.env` que ce témoin doit lire.
    super::super::watched(&mut command);
    let output = super::super::finish(command.spawn().unwrap(), Duration::from_secs(120)).unwrap();
    assert_eq!(entries(&dir.cwd()), Vec::<String>::new(), "lancé sans barrière");
    dir.remove().unwrap();
    output.stderr
}

/// Sur de faux iterion : ce qui se lance, dans quel dossier, et comment il s'arrête.
#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// Patience d'un essai devant un fait attendu.
    const PATIENCE: Duration = Duration::from_secs(30);
    /// Délai dur d'un lancement qui n'a pas à l'atteindre.
    const LIMIT: Duration = Duration::from_secs(60);

    /// Attend un fait, la patience des essais au plus.
    fn until(what: &str, mut seen: impl FnMut() -> bool) {
        let started = Instant::now();
        while !seen() {
            assert!(started.elapsed() < PATIENCE, "jamais vu : {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Un lancement du faux iterion `script`, dont le dossier de travail va sous `<dir>/digest-run`.
    fn launching_script(dir: &Dir, script: &str) -> Launch {
        launching(fake_engine(&dir.0, script), dir.0.join("digest-run"), service())
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    /// Un workflow se lance dans le bac : iterion finit, mais ce qu'il tente
    /// d'écrire hors de son dossier n'existe pas. Le même geste, hors du bac, réussit.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn le_workflow_tourne_dans_le_bac() {
        let (dir, outside) = (Dir::new(), Dir::new());
        let trace = outside.0.join("trace");
        let write = format!("echo x > {}\n", quoted(&trace));
        assert!(std::process::Command::new(fake_engine(&dir.0, &write)).status().unwrap().success());
        fs::remove_file(&trace).expect("témoin : hors du bac, la trace s'écrit");

        let output = json!({ "nothing": true, "title": "", "points": [] });
        let asked = launching_script(&dir, &format!("{write}{}", finishing("digest", &output)));
        assert_eq!(launch(asked, Handle::new(), LIMIT).await.unwrap(), Outcome::Finished(output));
        assert_eq!(entries(&outside.0), Vec::<String>::new(), "iterion a écrit hors de son dossier");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn la_recette_recue_par_iterion_est_celle_du_lancement() {
        let dir = Dir::new();
        let received = dir.0.join("recette-recue.json");
        let output = json!({ "nothing": true, "title": "", "points": [] });
        let asked = launching_script(&dir, &keeping_recipe(&received, "digest", &output));
        let recipe = asked.recipe.clone();
        assert_eq!(launch(asked, Handle::new(), LIMIT).await.unwrap(), Outcome::Finished(output));
        let written = fs::read(&received).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&written).unwrap(), recipe, "la recette reçue par iterion");
        assert!(!String::from_utf8_lossy(&written).contains(KEY), "la clé n'est pas dans la recette");
    }

    /// Un iterion piégé dit qu'il a fini, met un lien à la place de sa sortie et
    /// ferme à l'agent un dossier qui garde un message : l'issue est un échec, et
    /// rien ne reste.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ce_qu_un_iterion_piege_laisse_ne_se_suit_pas_et_ne_reste_pas() {
        let dir = Dir::new();
        let output = json!({ "nothing": true, "title": "", "points": [] });
        let trap = r#"mkdir -m 300 "$store/fermé" && echo message > "$store/fermé/message"
mv "$store/runs/$id/run.json" "$store/ailleurs.json"
ln -s "$store/ailleurs.json" "$store/runs/$id/run.json"
"#;
        let asked = launching_script(&dir, &format!("{}{trap}", finishing("digest", &output)));
        let parent = asked.parent.clone();
        let issue = launch(asked, Handle::new(), LIMIT).await.unwrap();
        assert_eq!(issue, Outcome::Failed { status: Label::parse("finished"), code: None });
        assert_eq!(entries(&parent), Vec::<String>::new());
    }

    #[test]
    fn iterion_fini_est_releve() {
        let dir = Dir::new();
        let number = dir.0.join("numero");
        let asked = launching_script(&dir, &format!("echo $$ > {}\n", quoted(&number)));
        let work = Workdir::create(&asked.parent).unwrap();
        let Ok(exit) = execute(&asked, &work, &Handle::new(), LIMIT) else { panic!("lancement en échec") };
        assert_eq!(exit.end, End::Exited);
        let pid = fs::read_to_string(&number).unwrap();
        // Ni en train de tourner, ni laissé en zombie : relevé avant que le lancement rende la main.
        let seen = std::process::Command::new("ps").args(["-o", "stat=", "-p", pid.trim()]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&seen.stdout).trim(), "", "iterion fini, laissé sans être relevé");
    }

    #[test]
    fn iterion_tourne_dans_un_dossier_ou_n_entre_que_le_env_vide() {
        let dir = Dir::new();
        let seen = dir.0.join("dossier-courant");
        let asked = launching_script(&dir, &format!("pwd > {}\n", quoted(&seen)));
        let work = Workdir::create(&asked.parent).unwrap();
        let Ok(exit) = execute(&asked, &work, &Handle::new(), LIMIT) else { panic!("lancement en échec") };
        assert_eq!(exit.end, End::Exited);
        assert_eq!(entries(&work.cwd()), [".env"], "rien d'autre dans le dossier de lancement");
        assert_eq!(fs::read(work.cwd().join(".env")).unwrap(), b"");
        assert_eq!(
            entries(work.root()),
            ["cwd", "digest.bot", "home", "recette.json", "store", "tmp"],
            "le workflow et la recette sont à côté du dossier de lancement"
        );
        assert_eq!(fs::read_to_string(work.bot()).unwrap(), asked.bot);
        let cwd = fs::canonicalize(fs::read_to_string(&seen).unwrap().trim()).unwrap();
        assert_eq!(cwd, fs::canonicalize(work.cwd()).unwrap(), "iterion tourne dans son dossier de lancement");
    }

    #[test]
    fn le_dossier_de_travail_est_reserve_a_l_agent() {
        let dir = Dir::new();
        let asked = launching_script(&dir, "exit 0\n");
        let work = Workdir::create(&asked.parent).unwrap();
        for path in [work.root().to_owned(), work.cwd(), work.store(), work.home(), work.tmp()] {
            assert_eq!(mode(&path), 0o700, "{path:?}");
        }
        let Ok(_) = execute(&asked, &work, &Handle::new(), LIMIT) else { panic!("lancement en échec") };
        for file in [work.bot(), work.recipe(), work.cwd().join(".env")] {
            assert_eq!(mode(&file), 0o600, "{file:?}");
        }
    }

    /// Un dossier personnel derrière un lien : iterion n'a pas le droit de suivre ce lien, et
    /// ne reçoit que le vrai chemin.
    #[cfg(target_os = "macos")]
    #[test]
    fn le_dossier_de_travail_a_son_vrai_chemin() {
        let dir = Dir::new();
        let link = dir.0.join("lien");
        fs::create_dir(dir.0.join("vrai")).unwrap();
        std::os::unix::fs::symlink(dir.0.join("vrai"), &link).unwrap();
        let work = Workdir::create(&link).unwrap();
        assert_eq!(work.root().parent().unwrap(), dir.0.join("vrai").canonicalize().unwrap());
        work.remove().unwrap();
        assert_eq!(entries(&link), Vec::<String>::new());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn le_dossier_de_travail_disparait_apres_un_succes() {
        let dir = Dir::new();
        let output = json!({ "nothing": false, "title": "titre", "points": [], "_tokens": 12 });
        let asked = launching_script(&dir, &finishing("digest", &output));
        let parent = asked.parent.clone();
        assert_eq!(launch(asked, Handle::new(), LIMIT).await.unwrap(), Outcome::Finished(output));
        assert_eq!(entries(&parent), Vec::<String>::new(), "rien ne reste du lancement");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn le_dossier_de_travail_disparait_apres_un_echec() {
        let dir = Dir::new();
        let asked = launching_script(&dir, &failing());
        let parent = asked.parent.clone();
        assert_eq!(
            launch(asked, Handle::new(), LIMIT).await.unwrap(),
            Outcome::Failed { status: Label::parse("failed"), code: Label::parse("MODEL_UNAVAILABLE") }
        );
        assert_eq!(entries(&parent), Vec::<String>::new(), "rien ne reste du lancement");
    }

    /// Un faux iterion qui note l'effort reçu (« - » sans effort) dans `seen`, une
    /// ligne par lancement, puis fait `reasoning`, ou `silent` à l'effort `none`.
    fn by_effort(seen: &Path, reasoning: &str, silent: &str) -> String {
        let seen = quoted(seen);
        format!(
            r#"effort=-
for arg in "$@"; do
  [ "$last" = --effort-for ] && effort=$arg
  last=$arg
done
echo "$effort" >> {seen}
if [ "$effort" != none ]; then
{reasoning}
exit 1
fi
{silent}"#
        )
    }

    /// Le refus d'un service qui n'admet pas un outil imposé à un modèle qui raisonne.
    fn refusing() -> String {
        format!("cat <<'FIN'\n{STDOUT_400}FIN")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn une_demande_refusee_est_refaite_une_fois_sans_raisonnement() {
        let output = json!({ "nothing": true, "title": "", "points": [] });
        let answering = finishing("digest", &output);
        let failed = Outcome::Failed { status: Label::parse("failed"), code: Label::parse("MODEL_UNAVAILABLE") };
        // Ce qui est essayé, l'effort choisi, ce que font les deux lancements, l'issue, les efforts reçus.
        let cases = [
            ("refusée, puis acceptée", None, refusing(), answering.clone(), Outcome::Finished(output), "-\nnone\n"),
            ("refusée deux fois", None, refusing(), refusing(), Outcome::Rejected, "-\nnone\n"),
            ("un effort est choisi", Some("medium"), refusing(), answering.clone(), Outcome::Rejected, "medium\n"),
            ("un autre échec", None, failing(), answering, failed, "-\n"),
        ];
        for (what, effort, reasoning, silent, wanted, efforts) in cases {
            let dir = Dir::new();
            let seen = dir.0.join("efforts");
            let mut asked = launching_script(&dir, &by_effort(&seen, &reasoning, &silent));
            asked.effort = effort.map(str::to_owned);
            let parent = asked.parent.clone();
            assert_eq!(launch(asked, Handle::new(), LIMIT).await.unwrap(), wanted, "{what}");
            assert_eq!(fs::read_to_string(&seen).unwrap(), efforts, "{what}");
            assert_eq!(entries(&parent), Vec::<String>::new(), "{what} : rien ne reste des lancements");
        }
    }

    /// Le second lancement n'a que le temps que le premier a laissé.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn les_deux_lancements_tiennent_dans_le_meme_delai() {
        let dir = Dir::new();
        let seen = dir.0.join("efforts");
        let script = by_effort(&seen, &format!("sleep 2\n{}", refusing()), "sleep 120 &\nwait\n");
        let started = Instant::now();
        let outcome = launch(launching_script(&dir, &script), Handle::new(), Duration::from_secs(5)).await.unwrap();
        assert_eq!(outcome, Outcome::TimedOut);
        assert_eq!(fs::read_to_string(&seen).unwrap(), "-\nnone\n", "le second lancement est parti");
        assert!(started.elapsed() < Duration::from_millis(6_800), "{:?} pour un délai de 5 s", started.elapsed());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn au_delai_dur_iterion_est_arrete_et_rien_ne_reste() {
        // Le délai s'allonge tant que le faux iterion n'a pas eu le temps de dire son numéro.
        for limit in [Duration::from_millis(500), Duration::from_secs(3), Duration::from_secs(15)] {
            let dir = Dir::new();
            let pid = dir.0.join("pid");
            let asked = launching_script(&dir, &sleeping(&pid));
            let parent = asked.parent.clone();
            assert_eq!(launch(asked, Handle::new(), limit).await.unwrap(), Outcome::TimedOut);
            assert_eq!(entries(&parent), Vec::<String>::new(), "rien ne reste du lancement");
            if pid.exists() {
                until("le descendant du faux iterion arrêté", || !running(&pid));
                return;
            }
        }
        panic!("le faux iterion n'a jamais eu le temps de démarrer");
    }

    #[test]
    fn ni_le_journal_ni_l_issue_ne_citent_les_sorties_d_iterion() {
        let dir = Dir::new();
        let asked = launching_script(&dir, &failing());
        let journal = Journal::default();
        // Dans le fil de l'essai : l'abonné ne capte pas un fil lancé à part.
        let result = tracing::dispatcher::with_default(&journal.subscriber(), || {
            tracing::info!("temoin-du-journal");
            blocking(&asked, &Handle::new(), LIMIT)
        });
        let shown = match &result {
            Ok(outcome) => format!("{outcome:?}"),
            Err(failed) => format!("{failed:#} {failed:?}"),
        };
        let text = journal.text();
        assert!(text.contains("temoin-du-journal"), "le journal ne capte rien : {text}");
        assert!(text.contains("MODEL_UNAVAILABLE"), "le journal dit l'issue par ses mots : {text}");
        for said in [SAID_ON_STDOUT, SAID_ON_STDERR] {
            assert!(!text.contains(said), "sortie d'iterion dans le journal : {text}");
            assert!(!shown.contains(said), "sortie d'iterion dans l'issue : {shown}");
        }
        assert_eq!(
            result.unwrap(),
            Outcome::Failed { status: Label::parse("failed"), code: Label::parse("MODEL_UNAVAILABLE") }
        );
    }

    #[test]
    fn une_poignee_arretee_avant_le_lancement_ne_cree_rien() {
        let dir = Dir::new();
        let pid = dir.0.join("pid");
        let asked = launching_script(&dir, &sleeping(&pid));
        let handle = Handle::new();
        assert!(!handle.stopped());
        handle.stop();
        assert!(handle.stopped());
        assert_eq!(blocking(&asked, &handle, LIMIT).unwrap(), Outcome::Stopped);
        assert!(!asked.parent.exists(), "le dossier des lancements n'est pas créé");
        assert!(!pid.exists(), "le faux iterion n'a pas été lancé");
        assert!(handle.wait(Duration::ZERO), "sans lancement en cours, rien à attendre");
    }

    #[test]
    fn une_poignee_arretee_juste_avant_de_lancer_ne_lance_rien() {
        let dir = Dir::new();
        let handle = Handle::new();
        handle.stop();
        // Un binaire qui n'existe pas : le lancer serait une erreur, ne pas le lancer n'en est pas une.
        let absent = launching(dir.0.join("absent"), dir.0.join("digest-run"), service());
        let work = Workdir::create(&absent.parent).unwrap();
        let Ok(exit) = execute(&absent, &work, &handle, LIMIT) else {
            panic!("iterion a été lancé malgré l'arrêt de la poignée")
        };
        assert_eq!(exit.end, End::Stopped);
        let pid = dir.0.join("pid");
        let asked = launching_script(&dir, &sleeping(&pid));
        let work = Workdir::create(&asked.parent).unwrap();
        let Ok(exit) = execute(&asked, &work, &handle, LIMIT) else { panic!("lancement en échec") };
        assert_eq!(exit.end, End::Stopped);
        assert!(!pid.exists(), "le faux iterion n'a pas été lancé");
    }

    #[test]
    fn l_arret_de_la_poignee_arrete_iterion_et_ses_descendants() {
        let dir = Dir::new();
        let pid = dir.0.join("pid");
        let asked = launching_script(&dir, &sleeping(&pid));
        let parent = asked.parent.clone();
        let handle = Handle::new();
        let held = handle.clone();
        let launched = std::thread::spawn(move || blocking(&asked, &held, LIMIT));
        until("le faux iterion lancé", || running(&pid));
        handle.stop();
        assert!(handle.wait(PATIENCE), "le lancement rend la main après l'arrêt");
        assert_eq!(entries(&parent), Vec::<String>::new(), "à la fin de l'attente, le dossier de travail est effacé");
        assert_eq!(launched.join().unwrap().unwrap(), Outcome::Stopped);
        until("le descendant du faux iterion arrêté", || !running(&pid));
        assert!(handle.stopped(), "arrêtée, elle le reste");
    }

    #[test]
    fn l_attente_de_la_poignee_rend_faux_tant_que_le_lancement_dure() {
        let dir = Dir::new();
        let pid = dir.0.join("pid");
        let asked = launching_script(&dir, &sleeping(&pid));
        let handle = Handle::new();
        let held = handle.clone();
        let launched = std::thread::spawn(move || blocking(&asked, &held, LIMIT));
        until("le faux iterion lancé", || running(&pid));
        assert!(!handle.wait(Duration::from_millis(100)), "le lancement dure encore");
        handle.stop();
        assert!(handle.wait(PATIENCE), "le lancement rend la main après l'arrêt");
        assert_eq!(launched.join().unwrap().unwrap(), Outcome::Stopped);
    }

    #[test]
    fn une_poignee_ne_sert_qu_a_un_lancement_a_la_fois() {
        let dir = Dir::new();
        let pid = dir.0.join("pid");
        let first = launching_script(&dir, &sleeping(&pid));
        let parent = first.parent.clone();
        let handle = Handle::new();
        let held = handle.clone();
        let launched = std::thread::spawn(move || blocking(&first, &held, LIMIT));
        until("le faux iterion lancé", || running(&pid));
        let second = launching_script(&dir, &finishing("digest", &json!({})));
        let Err(refused) = blocking(&second, &handle, LIMIT) else {
            panic!("un second lancement a pris une poignée déjà tenue")
        };
        assert!(format!("{refused:#}").contains("sert déjà"), "{refused:#}");
        assert_eq!(entries(&parent).len(), 1, "seul le premier lancement a son dossier de travail");
        assert!(!handle.wait(Duration::from_millis(100)), "le premier lancement tient toujours la poignée");
        handle.stop();
        assert!(handle.wait(PATIENCE), "le lancement rend la main après l'arrêt");
        assert_eq!(launched.join().unwrap().unwrap(), Outcome::Stopped);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_binaire_introuvable_est_une_erreur_et_rien_ne_reste() {
        let dir = Dir::new();
        let asked = launching(dir.0.join("absent"), dir.0.join("digest-run"), service());
        let parent = asked.parent.clone();
        let failed = launch(asked, Handle::new(), LIMIT).await.unwrap_err();
        assert!(format!("{failed:#}").contains("lancement d'iterion"), "{failed:#}");
        assert_eq!(entries(&parent), Vec::<String>::new(), "rien ne reste du lancement");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_descendant_qui_se_tait_ne_survit_pas_au_lancement() {
        let dir = Dir::new();
        let pid = dir.0.join("pid");
        let output = json!({ "nothing": true, "title": "", "points": [] });
        let left = sleeping(&pid).replace("sleep 120 &", "sleep 120 > /dev/null 2>&1 &").replace("wait\n", "");
        let asked = launching_script(&dir, &format!("{left}{}", finishing("digest", &output)));
        assert_eq!(launch(asked, Handle::new(), LIMIT).await.unwrap(), Outcome::Finished(output));
        assert!(pid.exists(), "témoin : le descendant a été lancé");
        until("le descendant du faux iterion arrêté", || !running(&pid));
    }

    #[test]
    fn un_descendant_qui_garde_la_sortie_ne_fait_pas_attendre_le_lancement() {
        let dir = Dir::new();
        let pid = dir.0.join("pid");
        // Le faux iterion finit aussitôt ; son descendant garde ses sorties deux minutes.
        let script =
            format!("{}echo {SAID_ON_STDOUT}\necho {SAID_ON_STDERR} >&2\n", sleeping(&pid).replace("wait\n", ""));
        let asked = launching_script(&dir, &script);
        let parent = asked.parent.clone();
        let started = Instant::now();
        let Err(failed) = blocking(&asked, &Handle::new(), LIMIT) else {
            panic!("un lancement dont un descendant tourne encore n'a pas d'issue")
        };
        assert!(started.elapsed() < PATIENCE, "rendu sans attendre la fin du descendant");
        let message = format!("{failed:#} {failed:?}");
        assert!(message.contains("garde ses sorties ouvertes"), "{message}");
        assert!(!message.contains(SAID_ON_STDOUT), "sortie d'iterion dans l'erreur : {message}");
        assert!(pid.exists(), "le descendant a été lancé");
        until("le descendant du faux iterion arrêté", || !running(&pid));
        assert_eq!(entries(&parent), Vec::<String>::new(), "rien ne reste du lancement");
    }
}

#[test]
fn la_cle_coupee_par_un_blanc_un_invisible_ou_une_mise_en_forme_est_retiree() {
    let service = service();
    let (head, tail) = KEY.split_at(19);
    for cut in [
        " ",
        "\n",
        "\t",
        "\r",
        "\u{a0}",
        "\u{200a}",
        "\u{202f}",
        "\u{3000}",
        "\u{2028}",
        "\u{85}",
        "\u{200b}",
        "\u{600}",
        " \u{200b}\n",
    ] {
        let text = format!("Clé : {head}{cut}{tail}.");
        assert_eq!(service.redacted(&text), Some(format!("Clé : {KEY_MARK}.")), "coupée par {cut:?}");
        assert!(service.names_key(&text), "coupée par {cut:?}");
    }
    // Deux passages, chacun remplacé ; un texte sans la clé reste tel quel.
    let twice = format!("{KEY} puis {KEY}");
    assert_eq!(service.redacted(&twice), Some(format!("{KEY_MARK} puis {KEY_MARK}")));
    assert_eq!(service.redacted("Rien à retirer."), None);
    assert!(!service.names_key(&format!("{head} et {tail}, séparés par des mots")));
}

#[test]
fn le_retrait_ne_touche_que_le_passage_de_la_cle() {
    let service = service();
    let around = "Famille 👨\u{200d}👩\u{200d}👧, cœur ❤\u{fe0f}, persan می\u{200c}خواهم, numéro \u{600}١٢٣, drapeau \
                  🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}";
    let text = format!("{around} ; clé {KEY} ; {around}");
    assert_eq!(service.redacted(&text), Some(format!("{around} ; clé {KEY_MARK} ; {around}")));
}

#[test]
fn une_cle_qui_porte_un_caractere_de_mise_en_forme_se_cherche_sans_lui() {
    let (head, tail) = KEY.split_at(10);
    let odd = Service::new(ADDRESS.to_owned(), format!("{head}\u{600}{tail}"));
    for text in [format!("Clé : {head}\u{600}{tail}"), format!("Clé : {KEY}")] {
        assert_eq!(odd.redacted(&text), Some(format!("Clé : {KEY_MARK}")), "{text:?}");
    }
    // Moins de seize caractères une fois ces caractères ôtés : la clé ne compte pas.
    let short = Service::new(ADDRESS.to_owned(), format!("abc{}def", "\u{200b}".repeat(20)));
    assert_eq!(short.redacted("abcdef"), None);
    assert!(!short.names_key("abcdef"));
}

/// Le vrai iterion, dans son conteneur : Windows lui ferme les services du poste, donc le
/// faux service de modèles y est lancé avec lui, par [`service_et_iterion`].
#[cfg(windows)]
mod conteneur {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };

    use super::*;

    const ASKED: &str = "ALPAGA_ESSAI_ITERION_LANCE";
    /// Ce qui précède les sorties d'iterion, au milieu de celles du banc d'essai.
    const REPORT: &str = "ITERION ";

    /// Le faux service, et iterion à côté. Lancée par l'essai ci-dessous ; seule, elle ne
    /// fait rien.
    #[test]
    #[ignore = "sonde lancée par vrai_iterion_finit_une_synthese_dans_son_conteneur"]
    fn service_et_iterion() {
        let Some(asked) = std::env::var_os(ASKED) else { return };
        let asked: Value = serde_json::from_str(asked.to_str().unwrap()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        std::thread::spawn(move || listener.incoming().flatten().for_each(|stream| answer(stream).unwrap()));
        let args = asked["args"].as_array().unwrap().iter().map(|arg| arg.as_str().unwrap());
        let mut iterion = std::process::Command::new(asked["iterion"].as_str().unwrap());
        iterion.args(args).env_remove(ASKED).env("OPENAI_COMPATIBLE_BASE_URL", address);
        let done = iterion.stdin(std::process::Stdio::piped()).output().unwrap();
        let said = [done.stdout, done.stderr].map(|said| String::from_utf8_lossy(&said).into_owned());
        println!("\n{REPORT}{}", json!(said));
    }

    /// Une réponse d'un service compatible OpenAI, juste assez pour finir la synthèse.
    fn answer(mut stream: std::net::TcpStream) -> std::io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut length = 0;
        loop {
            let mut header = String::new();
            reader.read_line(&mut header)?;
            if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            if header.trim().is_empty() {
                break;
            }
        }
        let mut body = vec![0; length];
        std::io::Read::read_exact(&mut reader, &mut body)?;
        let body: Value = serde_json::from_slice(&body)?;
        let tool = body["tool_choice"]["function"]["name"].as_str().unwrap_or("structured_output");
        let digest = json!({ "nothing": false, "title": "Mise en production jeudi", "points": [
            { "title": "Jeudi 14 h", "summary": "La version part jeudi.", "importance": "act", "sources": ["m1"] }
        ] });
        let call = json!({ "index": 0, "id": "call_1", "type": "function",
            "function": { "name": tool, "arguments": digest.to_string() } });
        let chunk = |delta: Value, finish: Value| {
            let choice = json!({ "index": 0, "delta": delta, "finish_reason": finish });
            let chunk = json!({ "id": "c1", "object": "chat.completion.chunk", "created": 0, "model": "essai", "choices": [choice] });
            format!("data: {chunk}\n\n")
        };
        let said = [
            chunk(json!({ "role": "assistant", "content": "" }), Value::Null),
            chunk(json!({ "tool_calls": [call] }), Value::Null),
            chunk(json!({}), json!("tool_calls")),
            "data: [DONE]\n\n".to_owned(),
        ]
        .concat();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
            said.len()
        )
    }

    /// Le conteneur d'un plantage, que quelqu'un tient encore : les messages partent quand même.
    #[test]
    fn un_conteneur_qui_resiste_n_empeche_pas_d_effacer_les_messages() {
        use std::os::windows::fs::OpenOptionsExt;
        let (dir, begun) = (Dir::new(), std::time::Instant::now());
        let packages = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Packages");
        let container = packages.join(format!("alpaga.iterion.essai-{}", std::process::id()));
        fs::create_dir_all(&container).unwrap();
        let held = container.join("tenu");
        let held = fs::File::options().write(true).create_new(true).share_mode(0).open(held).unwrap();
        // Tant qu'un autre essai lance iterion, le ménage laisse les conteneurs.
        loop {
            fs::create_dir(dir.0.join("reste")).unwrap();
            fs::write(dir.0.join("reste").join("message"), "en clair").unwrap();
            let swept = sweep(&dir.0);
            assert_eq!(entries(&dir.0), Vec::<String>::new());
            if swept.is_err() {
                break;
            }
            assert!(begun.elapsed() < Duration::from_secs(60), "témoin : le conteneur résiste");
        }
        drop(held);
        fs::remove_dir_all(container).unwrap();
    }

    /// Un antivirus lit encore un fichier à la fin d'un lancement : la synthèse n'est pas perdue.
    #[test]
    fn un_fichier_tenu_un_instant_n_empeche_pas_d_effacer() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = Dir::new();
        let work = Workdir::create(&dir.0).unwrap();
        fs::write(work.bot(), "en clair").unwrap();
        let held = fs::File::options().read(true).share_mode(0).open(work.bot()).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        work.remove().unwrap();
        release.join().unwrap();
        assert_eq!(entries(&dir.0), Vec::<String>::new());
    }

    /// iterion a ici les appels graphiques, comme la sonde qui le lance : c'est
    /// `vrai_iterion_joint_un_service_en_https` qui le montre sans eux.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "lance le vrai iterion (environ 160 Mo à télécharger)"]
    async fn vrai_iterion_finit_une_synthese_dans_son_conteneur() {
        let dir = Dir::new();
        let asked = really_launching(&dir, service()).await;
        // La sonde à côté d'iterion : ils ont le même dossier, que le conteneur peut lire.
        let (iterion, probe) = (asked.binary.clone(), asked.binary.with_file_name("sonde.exe"));
        fs::copy(std::env::current_exe().unwrap(), &probe).unwrap();
        let work = Workdir::create(&asked.parent).unwrap();
        fs::write(work.bot(), asked.bot).unwrap();
        fs::write(work.recipe(), asked.recipe.to_string()).unwrap();
        let view = confine::View::new(work.root()).unwrap();
        let seen = Workdir { root: view.root() };
        let built = invocation(&asked, &seen, std::env::vars_os()).unwrap_or_else(|_| panic!("commande refusée"));
        let bounds = Bounds::workflow(&probe, work.root(), "https://service.test", &[]).unwrap();
        let mut command = super::super::super::command(bounds.program(), &seen.cwd()).unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let args: Vec<_> = built.args.iter().map(|arg| arg.to_str().unwrap()).collect();
        command
            .args(["--ignored", "--exact", &format!("{module}::service_et_iterion"), "--nocapture"])
            .env_clear()
            .envs(built.envs)
            .env("ITERION_LLM_ENDPOINT_ALLOW_PRIVATE", "1")
            .env(ASKED, json!({ "iterion": iterion, "args": args }).to_string());
        let running = confine::spawn(command, &bounds).unwrap();
        let done = super::super::super::finish(running, Duration::from_secs(90)).unwrap();
        let said = String::from_utf8_lossy(&done.stdout).into_owned();
        let report = said.lines().find_map(|line| line.strip_prefix(REPORT)).unwrap_or_else(|| panic!("{said}"));
        let [stdout, stderr]: [String; 2] = serde_json::from_str(report).unwrap();
        let outcome = outcome(&exited(&stdout), &work, "digest");
        let Outcome::Finished(digest) = outcome else { panic!("{outcome:?} : {stdout} {stderr}") };
        assert_eq!((digest["title"].as_str(), stderr.as_str()), (Some("Mise en production jeudi"), ""));
        drop(view);
        work.remove().unwrap();
        assert_eq!(entries(&asked.parent), Vec::<String>::new());
    }
}
