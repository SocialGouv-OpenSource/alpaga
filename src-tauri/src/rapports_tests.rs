//! Essais de `rapports.rs` (#1693). Les valeurs reconnaissables sont inventées.

use serde_json::{Value, json};

use super::*;

/// Un dossier de données propre à l'essai, effacé à la fin.
pub(super) struct Bench(pub(super) PathBuf);

impl Bench {
    pub(super) fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("alpaga-rapports-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }

    /// L'agent a accepté.
    pub(super) fn accepted(name: &str) -> (Self, Reports) {
        let bench = Self::new(name);
        write_choice(&bench.0, true).unwrap();
        let reports = Reports::open(&bench.0);
        (bench, reports)
    }

    /// Le texte de chaque rapport en attente.
    pub(super) fn waiting(&self) -> Vec<String> {
        Reports::open(&self.0).waiting().iter().map(|path| fs::read_to_string(path).unwrap()).collect()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn place(line: u32) -> Option<Place> {
    let file = SourceFile::try_from("src-tauri/src/matrix.rs".to_owned()).unwrap();
    Some(Place { file, line, column: 1 })
}

fn page_error(error: Value) -> Result<PageError, serde_json::Error> {
    serde_json::from_value(error)
}

const CHILD: &str = "ALPAGA_ESSAI_RAPPORTS";
/// Un message de panique comme il en arrive : un nom, un salon, un chemin, un jeton.
pub(super) const SECRET: &str = "@camille:exemple.fr !salon:exemple.fr /Users/camille/note.odt jeton-abc123";

/// Une adresse où rien n'écoute.
pub(super) const CLOSED: &str = "http://cle@127.0.0.1:9/1";

/// Dans un processus lancé par [`launch`] pour ce rôle : son dossier et son adresse.
pub(super) fn child(role: &str) -> Option<(PathBuf, Option<String>)> {
    if std::env::var(CHILD).ok()? != role {
        return None;
    }
    let data = std::env::var_os("ALPAGA_ESSAI_DOSSIER")?.into();
    Some((data, std::env::var("ALPAGA_ESSAI_ADRESSE").ok()))
}

/// Un lancement dans un processus à part : l'essai `test`, seul, dans ce rôle.
pub(super) fn launch(test: &str, role: &str, data: &Path, address: Option<&str>) -> std::process::Output {
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child.args(["--exact", test, "--nocapture"]).env(CHILD, role).env("ALPAGA_ESSAI_DOSSIER", data);
    if let Some(address) = address {
        child.env("ALPAGA_ESSAI_ADRESSE", address);
    }
    child.output().unwrap()
}

/// Le processus que lance l'essai suivant : seul, il ne fait rien.
#[test]
fn processus_qui_panique() {
    let Some((data, address)) = child("panique") else { return };
    install(address.as_deref(), &data);
    for _ in 0..2 {
        // Deux fois la même : un seul rapport.
        let _ = std::thread::spawn(|| panic!("{SECRET}")).join();
    }
    // Comme l'app livrée (`panic = "abort"`) : rien d'autre ne tourne après le crochet.
    std::process::abort();
}

pub(super) fn panic_in_child(data: &Path, address: Option<&str>) {
    let output = launch("rapports::tests::processus_qui_panique", "panique", data, address);
    assert!(!output.status.success());
    // Le message reste où il était, sur la sortie d'erreur : la panique a bien eu lieu.
    assert!(String::from_utf8_lossy(&output.stderr).contains(SECRET));
}

#[test]
fn une_panique_laisse_un_rapport_sans_son_message() {
    let bench = Bench::new("panique");
    write_choice(&bench.0, true).unwrap();
    panic_in_child(&bench.0, Some(CLOSED));

    let waiting = bench.waiting();
    let [text] = &waiting[..] else { panic!("un seul rapport attendu : {waiting:?}") };
    for part in SECRET.split([' ', ':', '/', '@', '!']).filter(|part| !part.is_empty()) {
        assert!(!text.contains(part), "« {part} » dans {text}");
    }
    let report: Report = serde_json::from_str(text).unwrap();
    assert_eq!(report.kind, Kind::Panic);
    assert_eq!(report.place.unwrap().file.0, "src-tauri/src/rapports_tests.rs");
    assert_eq!(report.version, numbers(env!("CARGO_PKG_VERSION")).unwrap());
}

#[test]
fn sans_adresse_aucun_fichier() {
    for address in [None, Some(""), Some(" "), Some("rapports.exemple.fr"), Some("http://cle@rapports.exemple.fr/1")] {
        let bench = Bench::new("sans-adresse");
        panic_in_child(&bench.0, address);
        assert!(!bench.0.exists());
    }
    // Cette compilation n'a pas d'adresse : rien à montrer, et le choix ne s'écrit pas.
    assert_eq!(ADDRESS, None);
    assert_eq!(status(), Status::default());
    assert_eq!(choose(true).unwrap(), Status::default());
}

/// La liste fermée de #1690. Un champ de plus se décide là-bas, pas ici.
#[test]
fn un_rapport_n_a_que_les_champs_permis() {
    let (bench, reports) = Bench::accepted("champs");
    assert!(reports.record(Kind::RoomList, place(7)));
    let report: Value = serde_json::from_str(&bench.waiting()[0]).unwrap();
    let keys = |value: &Value| value.as_object().unwrap().keys().cloned().collect::<HashSet<_>>();
    let allowed = ["id", "kind", "place", "version", "system", "systemVersion", "arch", "at"];
    assert_eq!(keys(&report), allowed.map(str::to_owned).into());
    assert_eq!(keys(&report["place"]), ["file", "line", "column"].map(str::to_owned).into());
    assert_eq!(report["kind"], "roomList");
    // L'heure seule : ni minutes, ni secondes.
    let at = report["at"].as_u64().unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    assert_eq!(at % 3600, 0);
    assert!((now - 2 * 3600..=now).contains(&at), "{at}");
}

#[test]
fn un_rapport_retouche_ne_se_relit_pas() {
    let (bench, reports) = Bench::accepted("retouche");
    assert!(reports.record(Kind::RoomList, place(7)));
    let report: Value = serde_json::from_str(&bench.waiting()[0]).unwrap();
    assert!(serde_json::from_value::<Report>(report.clone()).is_ok());
    for (key, value) in [("message", json!("bonjour")), ("kind", json!("bonjour")), ("system", json!("bonjour"))] {
        let mut changed = report.clone();
        changed[key] = value;
        assert!(serde_json::from_value::<Report>(changed).is_err(), "{key}");
    }
    for file in ["/Users/camille/note.rs", "src-tauri/../../camille.rs", "page/note de camille.js", "page/note.odt"] {
        let mut changed = report.clone();
        changed["place"]["file"] = json!(file);
        assert!(serde_json::from_value::<Report>(changed).is_err(), "{file}");
    }
}

#[test]
fn un_chemin_est_reduit_a_sa_partie_dans_le_code() {
    let reduced = |path: &str| SourceFile::built(path).map(|file| file.0);
    let crate_file = "/Users/camille/.cargo/registry/src/index.crates.io-1949cf8c/matrix-sdk-0.20.1/src/client/mod.rs";
    for (path, expected) in [
        ("/Users/camille/alpaga/src-tauri/src/matrix/sso.rs", "src-tauri/src/matrix/sso.rs"),
        (r"C:\Users\camille\alpaga\src-tauri\src\matrix.rs", "src-tauri/src/matrix.rs"),
        ("app/src/main.rs", "tui/app/src/main.rs"),
        (crate_file, "dependance/matrix-sdk-0.20.1/src/client/mod.rs"),
        (
            "/home/camille/.cargo/git/checkouts/alpaga-1a2b/f251cb0/src-tauri/ruma-html/src/lib.rs",
            "src-tauri/ruma-html/src/lib.rs",
        ),
        ("/rustc/abc123/library/core/src/option.rs", "rust/library/core/src/option.rs"),
        ("/rust/deps/hashbrown-0.16.0/src/raw.rs", "dependance/hashbrown-0.16.0/src/raw.rs"),
    ] {
        assert_eq!(reduced(path).as_deref(), Some(expected), "{path}");
    }
    #[cfg(not(sans_tauri))]
    assert_eq!(reduced(r"src\matrix.rs").as_deref(), Some("src-tauri/src/matrix.rs"));
    // Inconnu : pas de place, plutôt qu'un chemin du poste.
    assert_eq!(reduced("/Users/camille/ailleurs/secret.rs"), None);
}

#[test]
fn la_page_ne_donne_ni_message_ni_nom_libre() {
    let (bench, reports) = Bench::accepted("page");
    let embedded = |name: &str| name == "index-Dk3f.js";
    let error = json!({ "origin": "render", "name": "TypeError", "file": "index-Dk3f.js", "line": 1, "column": 42 });
    assert!(reports.record_page(page_error(error.clone()).unwrap(), embedded));
    let report: Report = serde_json::from_str(&bench.waiting()[0]).unwrap();
    assert_eq!(report.kind, Kind::Page { origin: PageOrigin::Render, name: PageErrorName::TypeError });
    assert_eq!(report.place.unwrap().file.0, "page/index-Dk3f.js");

    // Un message en plus : tout est refusé.
    let mut with_message = error.clone();
    with_message["message"] = json!(SECRET);
    assert!(page_error(with_message).is_err());

    // Un nom d'erreur ou un fichier inventés : le rapport part sans eux.
    let odd = json!({ "origin": "rejection", "name": "camille", "file": "camille.js", "line": 3 });
    assert!(reports.record_page(page_error(odd).unwrap(), embedded));
    assert_eq!(bench.waiting().len(), 2);
    assert!(bench.waiting().iter().all(|text| !text.contains("camille")));
    assert!(bench.waiting().iter().any(|text| text.contains(r#""name":"Other""#)));
}

#[test]
fn une_meme_erreur_une_fois_et_vingt_rapports_au_plus() {
    let (bench, reports) = Bench::accepted("plafond");
    assert!(reports.record(Kind::RoomList, place(0)));
    assert!(!reports.record(Kind::RoomList, place(0)));
    for line in 1..30 {
        assert_eq!(reports.record(Kind::RoomList, place(line)), line < 20, "{line}");
    }
    assert_eq!(bench.waiting().len(), LIMIT);
    // Au lancement suivant, le plafond compte ceux qui attendent.
    assert!(!Reports::open(&bench.0).record(Kind::LocalStore, place(1)));
}

#[test]
fn rien_sans_l_accord_de_l_agent() {
    let bench = Bench::new("choix");
    let reports = Reports::open(&bench.0);
    assert_eq!(reports.status(), Status { available: true, choice: None, on: false, last: None });
    assert!(!reports.record(Kind::RoomList, place(1)));
    assert!(!bench.0.exists());

    reports.choose(true).unwrap();
    assert!(reports.record(Kind::RoomList, place(1)));
    assert_eq!(Reports::open(&bench.0).status(), Status { available: true, choice: Some(true), on: true, last: None });

    // Couper efface ce qui attend, et vaut au lancement suivant.
    reports.choose(false).unwrap();
    assert!(!bench.0.join(DIR).exists());
    assert!(!reports.record(Kind::RoomList, place(2)));
    assert_eq!(
        Reports::open(&bench.0).status(),
        Status { available: true, choice: Some(false), on: false, last: None }
    );

    // Un choix abîmé vaut un refus.
    fs::write(bench.0.join(CHOICE), "ou").unwrap();
    assert!(!Reports::open(&bench.0).record(Kind::RoomList, place(3)));
}

#[test]
fn une_panique_n_attend_pas_un_verrou_pris() {
    let (bench, reports) = Bench::accepted("verrou");
    let held = reports.seen.lock().unwrap();
    assert!(!reports.record(Kind::Panic, place(1)));
    drop(held);
    assert!(reports.record(Kind::Panic, place(1)));
    assert_eq!(bench.waiting().len(), 1);
}

#[cfg(unix)]
#[test]
fn seule_la_session_de_l_agent_lit_les_rapports() {
    use std::os::unix::fs::PermissionsExt;
    let (bench, reports) = Bench::accepted("droits");
    assert!(reports.record(Kind::RoomList, place(1)));
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let dir = bench.0.join(DIR);
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path()), 0o600);
}

#[test]
fn les_numeros_de_version_se_lisent() {
    assert_eq!(numbers("26.2"), Some([26, 2, 0]));
    assert_eq!(numbers("24.04"), Some([24, 4, 0]));
    assert_eq!(numbers("0.4.31-essai"), Some([0, 4, 31]));
    assert_eq!(numbers("essai"), None);
    // Le système de cet essai rend un numéro plausible. Une distribution Linux peut n'en avoir aucun.
    if !cfg!(target_os = "linux") {
        assert!(system_version().unwrap()[0] > 0);
    }
}
