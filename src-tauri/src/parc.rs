//! « Le PARC » : un mur de produits numériques, dans un onglet de la coque.
//!
//! La page (`parc/`) est du code de l'app, embarqué dans le binaire. Elle n'a
//! ni permission, ni réseau, ni donnée gardée : elle lit un seul fichier,
//! `parc.json`, que le moteur écrit pour elle à l'ouverture, et ne sait
//! demander qu'une chose, qu'il relise les produits.
//!
//! Les produits ne sont pas dans le dépôt, qui est public. Ils viennent d'un
//! fichier du poste, `parc.json`, dans le dossier de configuration de l'app. Le
//! moteur le lit, le vérifie et le réécrit : la page ne reçoit que des champs
//! connus et bornés. Sans fichier, ou s'il est refusé, elle montre un jeu
//! inventé (`parc/demonstration.json`), et le dit.
//!
//! Si le poste a une configuration Grist (`parc/grist.rs`), les produits
//! viennent de là : les derniers lus à l'ouverture, puis ceux du moment.

use std::{
    collections::BTreeSet,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::coque::{
    self, Behaviour, EmptyState, Followup, OpenError, Opening, Pending, Secret,
    declaration::{Action, Embedded, Empty, Icon, Integration, OPEN_ACTION, Permission, Setting},
    regles::{Generated, Message},
};

mod grist;
#[cfg(feature = "voix")]
mod voix;

/// Le genre de message de la page : relire les produits.
const REFRESH: &str = "actualiser";
/// Avec la voix seulement : une phrase, une seconde lecture, et l'état de l'écoute.
const PHRASE: &str = "phrase";
const AGAIN: &str = "relire";
const LISTEN: &str = "ecoute";

/// Le fichier des produits, sur le poste comme pour la page.
const DATA: &str = "parc.json";
const DEMO: &str = include_str!("parc/demonstration.json");

/// Ce que le PARC reçoit de la coque : ses fichiers, et rien d'autre.
pub const PARC: Integration = {
    let mut parc = Integration::new("parc", "alpaga-parc");
    parc.embedded = &[
        Embedded { path: "index.html", body: include_bytes!("parc/index.html") },
        Embedded { path: "parc.css", body: include_bytes!("parc/parc.css") },
        Embedded { path: "mur.js", body: include_bytes!("parc/mur.js") },
        Embedded { path: "commandes.js", body: include_bytes!("parc/commandes.js") },
        Embedded { path: "ecoute.js", body: include_bytes!("parc/ecoute.js") },
        Embedded { path: "oreille.js", body: include_bytes!("parc/oreille.js") },
        Embedded { path: "phrases.js", body: include_bytes!("parc/phrases.js") },
        Embedded { path: "capture.js", body: include_bytes!("parc/capture.js") },
    ];
    parc.generated =
        if cfg!(feature = "essai-onglets") { &[DATA, crate::essai::PAGE, crate::essai::WORKER] } else { &[DATA] };
    parc.title = "Le PARC";
    parc.icon = Icon::Grid;
    parc.setting = Setting {
        title: "Le PARC (essai)",
        description: "Un mur de produits numériques, à parcourir dans un onglet de la fenêtre\u{a0}: au clavier, à la souris ou au toucher. Fonction à l’essai\u{a0}: décochée, rien ne change.",
    };
    parc.reserved = true;
    parc.opens_alone = true;
    parc.pinnable = true;
    parc.fullscreen = true;
    parc.messages = &[REFRESH];
    if cfg!(feature = "voix") {
        parc.permissions = &[Permission::Microphone];
        parc.listens = true;
        parc.messages = &[REFRESH, PHRASE, AGAIN, LISTEN];
    }
    // Version d'essai : le micro est déclaré, mais rien ne sait écouter. La politique de la
    // page le laisse donc passer, et c'est le filtre des permissions qui doit le refuser.
    if cfg!(all(feature = "essai-onglets", not(feature = "voix"))) {
        parc.permissions = &[Permission::Microphone];
        parc.listens = true;
    }
    parc.empty = Empty {
        phrase: "Le mur des produits n’est pas ouvert.",
        actions: &[Action { id: OPEN_ACTION, label: "Ouvrir le PARC" }],
    };
    parc
};

// ------------------------------------------------------------ les données

/// Taille la plus grande lue du fichier, et ce qu'il peut porter.
const MAX_BYTES: u64 = 512 * 1024;
const MAX_PRODUCTS: usize = 600;
const MAX_DEPARTMENTS: usize = 12;
const MAX_NAME: usize = 80;
const MAX_ALIASES: usize = 32;
const MAX_DEPARTMENT: usize = 24;
const MAX_LINE: usize = 120;
/// Les phases et les audiences que la page sait nommer (`parc/commandes.js`).
const PHASES: u8 = 7;
const AUDIENCES: u8 = 7;

/// Un produit : son nom, son département, et deux rangs dans les listes de la page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Product {
    nom: String,
    departement: String,
    phase: u8,
    audience: u8,
    /// D'autres façons d'écrire son nom : un sigle développé, par exemple.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    alias: Vec<String>,
}

/// Le fichier du poste. Il porte aussi ce qui nomme l'organisation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Park {
    titre: String,
    #[serde(default)]
    entete: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    date: String,
    produits: Vec<Product>,
}

/// Ce que la page reçoit.
#[derive(Serialize)]
struct Served {
    #[serde(flatten)]
    park: Park,
    /// Les produits sont inventés : la page l'affiche, avec la raison.
    demonstration: Option<String>,
    /// La page montre le bouton du micro.
    voix: bool,
    /// Les produits se relisent dans Grist : la page montre « Actualiser ».
    lecture: Option<Reading>,
}

/// Où en est la lecture de Grist.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct Reading {
    /// Quand les produits affichés ont été lus, en millisecondes depuis 1970.
    /// Rien si ce ne sont pas ceux de Grist.
    quand: Option<u64>,
    /// Lignes de la table non reprises.
    ignorees: usize,
    /// Pourquoi la dernière lecture a échoué.
    erreur: Option<String>,
}

/// Un texte affichable : ni vide s'il est obligatoire, ni trop long, sans
/// caractère de contrôle ni chevron. La page ne l'écrit que comme du texte ;
/// un chevron n'a rien à faire dans un nom, et trahit un fichier trafiqué.
fn plain(text: &str, max: usize, required: bool) -> bool {
    !(required && text.trim().is_empty())
        && text.chars().count() <= max
        && !text.chars().any(|c| c.is_control() || matches!(c, '<' | '>'))
}

/// Vérifie le contenu du fichier. L'erreur dit où, jamais quoi : elle va au
/// journal et à l'écran.
fn parse(bytes: &[u8]) -> Result<Park, String> {
    let park: Park = serde_json::from_slice(bytes)
        .map_err(|error| format!("contenu inattendu, ligne {}, colonne {}", error.line(), error.column()))?;
    check(&park)?;
    Ok(park)
}

/// Ce que des produits doivent respecter, d'où qu'ils viennent.
fn check(park: &Park) -> Result<(), String> {
    let lines = [(&park.titre, true), (&park.entete, false), (&park.source, false), (&park.date, false)];
    if !lines.iter().all(|(text, required)| plain(text, MAX_LINE, *required)) {
        return Err("titre, en-tête, source ou date non valide".into());
    }
    if park.produits.is_empty() || park.produits.len() > MAX_PRODUCTS {
        return Err(format!("entre 1 et {MAX_PRODUCTS} produits attendus"));
    }
    for (index, product) in park.produits.iter().enumerate() {
        let valid = plain(&product.nom, MAX_NAME, true)
            && plain(&product.departement, MAX_DEPARTMENT, true)
            && product.phase < PHASES
            && product.audience < AUDIENCES
            && product.alias.len() <= MAX_ALIASES
            && product.alias.iter().all(|alias| plain(alias, MAX_NAME, true));
        if !valid {
            return Err(format!("produit n° {} non valide", index + 1));
        }
    }
    let departments: BTreeSet<&str> = park.produits.iter().map(|product| product.departement.as_str()).collect();
    if departments.len() > MAX_DEPARTMENTS {
        return Err(format!("plus de {MAX_DEPARTMENTS} départements"));
    }
    Ok(())
}

/// Un fichier de configuration du poste, borné ; `None` s'il n'y en a pas.
fn load(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("fichier illisible".into()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|_| "fichier illisible".to_owned())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("fichier de plus de {} Ko", MAX_BYTES / 1024));
    }
    Ok(Some(bytes))
}

/// Les produits du poste ; `None` s'il n'y en a pas.
fn read(path: &Path) -> Result<Option<Park>, String> {
    load(path)?.map(|bytes| parse(&bytes)).transpose()
}

const VOICE: bool = cfg!(feature = "voix");

/// Ce que la page affiche : les produits du poste, sinon le jeu inventé.
fn served(read: Result<Option<Park>, String>) -> Served {
    let demo = || parse(DEMO.as_bytes()).expect("jeu de démonstration valide (essai)");
    match read {
        Ok(Some(park)) => Served { park, demonstration: None, voix: VOICE, lecture: None },
        Ok(None) => Served {
            park: demo(),
            demonstration: Some(format!("aucun fichier {DATA} sur ce poste")),
            voix: VOICE,
            lecture: None,
        },
        Err(why) => Served {
            park: demo(),
            demonstration: Some(format!("le fichier {DATA} de ce poste est refusé ({why})")),
            voix: VOICE,
            lecture: None,
        },
    }
}

/// Les produits de ce poste. S'il lit Grist : les derniers lus, avec leur date ;
/// à défaut, ceux du fichier. `failed` : pourquoi la lecture vient d'échouer.
fn current(dir: &Path, failed: Option<String>) -> Served {
    // Le parcours automatique enregistre des images : jamais les produits du poste.
    if crate::essai::automatic() {
        let voix = VOICE || crate::essai::SPEAKS.load(std::sync::atomic::Ordering::Relaxed);
        return Served { demonstration: Some("parcours automatique".into()), voix, ..served(Ok(None)) };
    }
    let settings = grist::Settings::read(dir);
    let kept = settings.as_ref().ok().and_then(|settings| grist::kept(dir, settings.as_ref()?));
    let erreur = match &settings {
        Ok(None) => return served(read(&dir.join(DATA))),
        Ok(Some(_)) => failed,
        Err(why) => Some(format!("la configuration de ce poste est refusée ({why})")),
    };
    let mut reading = Reading { erreur, ..Reading::default() };
    let mut shown = match kept {
        Some(kept) => {
            (reading.quand, reading.ignorees) = (Some(kept.quand), kept.ignorees);
            served(Ok(Some(kept.parc)))
        }
        None => served(read(&dir.join(DATA))),
    };
    shown.lecture = Some(reading);
    shown
}

/// Relit Grist, s'il est configuré, et rend ce que la page doit montrer ensuite.
async fn refreshed(dir: &Path, vault: &'static dyn grist::Vault) -> Served {
    let failed = match grist::Settings::read(dir) {
        Ok(Some(settings)) => grist::refresh(dir, &settings, vault).await.err(),
        _ => None,
    };
    current(dir, failed.map(|why| why.to_string()))
}

// ----------------------------------------------------- ce que fait l'onglet

struct Parc;

/// Les produits que la page montre, dans l'ordre du fichier : elle les désigne
/// par leur rang.
#[cfg(feature = "voix")]
static SHOWN: std::sync::Mutex<Vec<Product>> = std::sync::Mutex::new(Vec::new());

pub fn behaviour() -> Arc<dyn Behaviour> {
    Arc::new(Parc)
}

/// Une lecture à la fois.
static READING: AtomicBool = AtomicBool::new(false);

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|_| "dossier de configuration introuvable".to_owned())
}

/// Relit les produits à la demande de la page, et les lui donne.
fn refresh(app: &AppHandle) {
    let Ok(dir) = dir(app) else { return };
    if READING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let served = refreshed(&dir, &grist::Keychain).await;
        READING.store(false, Ordering::SeqCst);
        let Ok(detail) = serde_json::to_string(&served) else { return };
        #[cfg(feature = "voix")]
        SHOWN.lock().unwrap().clone_from(&served.park.produits);
        coque::eval(
            &app,
            PARC.key,
            format!("window.dispatchEvent(new CustomEvent('alpaga-parc', {{ detail: {detail} }}))"),
        );
    });
}

fn open(app: &AppHandle) -> Result<(), String> {
    let served = current(&dir(app)?, None);
    match &served.demonstration {
        None => tracing::info!("parc : {} produits lus", served.park.produits.len()),
        Some(why) => tracing::warn!("parc : données de démonstration, {why}"),
    }
    #[cfg(feature = "voix")]
    SHOWN.lock().unwrap().clone_from(&served.park.produits);
    let body = serde_json::to_vec(&served).map_err(|error| error.to_string())?;
    let opening = Opening {
        integration: &PARC,
        url: format!("{}/index.html", PARC.origin()),
        bridge: "",
        hosts: Vec::new(),
        root: None,
        generated: [vec![Generated { path: DATA, body }], crate::essai::extra()].concat(),
        behaviour: behaviour(),
    };
    match coque::open(app, opening) {
        Ok(()) => Ok(()),
        Err(OpenError::AlreadyOpen) => {
            coque::activate(app, PARC.key);
            Ok(())
        }
        Err(error) => Err(format!("Le PARC ne s’est pas ouvert\u{a0}: {error}")),
    }
}

impl Behaviour for Parc {
    /// Relire les produits ; avec la voix, une phrase, une seconde lecture,
    /// l'état de l'écoute. La coque n'en laisse passer aucun autre.
    fn message(&self, app: &AppHandle, message: Message) {
        match message.genre {
            REFRESH => refresh(app),
            #[cfg(feature = "voix")]
            PHRASE => voix::phrase(app, message.rang, &message.contenu),
            #[cfg(feature = "voix")]
            AGAIN => voix::again(message.rang, &message.contenu, &SHOWN.lock().unwrap()),
            #[cfg(feature = "voix")]
            LISTEN => voix::listen(app, &message.contenu),
            _ => {}
        }
    }

    /// La clé de Grist, si ce poste le lit. Bloquant : le trousseau.
    fn secret(&self, app: &AppHandle) -> Option<Secret> {
        let settings = grist::Settings::read(&dir(app).ok()?).ok()??;
        Some(Secret {
            libelle: "Clé d’accès à Grist",
            pour: settings.host(),
            etat: grist::state(&settings, &grist::Keychain),
        })
    }

    fn keep_secret(&self, app: &AppHandle, typed: &str) -> Result<(), String> {
        let settings = grist::Settings::read(&dir(app)?)?.ok_or("Grist n’est pas configuré sur ce poste.")?;
        grist::keep(&settings, &grist::Keychain, typed)
    }

    #[cfg(feature = "voix")]
    fn silenced(&self, app: &AppHandle, why: &str) {
        voix::silenced(app, why);
    }

    /// Rien à finir : la vue se ferme tout de suite.
    fn closing(&self, app: &AppHandle, _why: &str) {
        coque::close(app, PARC.key);
    }

    fn closed(&self, _app: &AppHandle) {
        #[cfg(feature = "voix")]
        voix::release();
    }

    fn exit(&self, _app: &AppHandle) {}

    /// L'état vide de sa déclaration.
    fn empty(&self, _app: &AppHandle) -> Pending<EmptyState> {
        Box::pin(async { EmptyState::default() })
    }

    fn act(&self, app: &AppHandle, action: String, _dark: bool) -> Pending<Result<Followup, String>> {
        let app = app.clone();
        Box::pin(async move {
            if action != OPEN_ACTION {
                return Err("Action inconnue.".into());
            }
            open(&app).map(|()| Followup::default())
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tauri::http::{StatusCode, header};

    use super::*;
    use crate::coque::{
        commandes,
        declaration::Network,
        fichiers,
        regles::{Asked, Rules},
    };

    fn rules() -> Rules {
        let body = serde_json::to_vec(&served(Ok(None))).unwrap();
        Rules::new(&PARC, Vec::new(), None, vec![Generated { path: DATA, body }]).unwrap()
    }

    fn file(change: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut value = json!({
            "titre": "Mur d'essai", "entete": "Service fictif", "source": "Inventé", "date": "hier",
            "produits": [
                { "nom": "Phare", "departement": "Littoral", "phase": 0, "audience": 3 },
                { "nom": "Gué", "departement": "Rivière", "phase": 6, "audience": 6 },
            ],
        });
        change(&mut value);
        serde_json::to_vec(&value).unwrap()
    }

    /// À l'ouverture, les produits gardés ; puis ceux que la lecture rend. Sans
    /// configuration Grist, rien ne change et rien ne part.
    #[tokio::test]
    async fn les_produits_viennent_de_grist_s_il_est_configure() {
        let (dir, vault) = (grist::tests::folder("parc"), grist::tests::vault());
        std::fs::write(dir.join(DATA), file(|_| {})).unwrap();
        assert_eq!(refreshed(&dir, vault).await.lecture, None);
        // Une configuration refusée se dit, et ne prive pas du fichier.
        std::fs::write(dir.join("grist.json"), b"{}").unwrap();
        let shown = refreshed(&dir, vault).await;
        assert!(shown.lecture.unwrap().erreur.unwrap().starts_with("la configuration de ce poste est refusée"));
        assert_eq!((shown.park.titre.as_str(), shown.demonstration), ("Mur d'essai", None));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// La déclaration est complète, et n'a droit qu'à ses fichiers.
    #[test]
    fn le_parc_n_a_droit_qu_a_ses_fichiers() {
        let parc = PARC;
        assert_eq!(parc.faults(), Vec::<String>::new());
        // La voix, si elle est compilée, ouvre le micro et trois genres ; rien d'autre.
        let voice = cfg!(feature = "voix");
        let listens = voice || cfg!(feature = "essai-onglets");
        assert_eq!(parc.permissions, if listens { &[Permission::Microphone][..] } else { &[] });
        assert_eq!(
            (parc.messages.len(), parc.listens),
            if voice { (4, true) } else { (1, cfg!(feature = "essai-onglets")) }
        );
        assert_eq!((parc.network, parc.profile, parc.folder), (Network::None, None, None));
        assert!(!parc.page.wasm && !parc.page.inline_styles && !parc.page.local_data);
        assert!(parc.reserved && parc.opens_alone && parc.pinnable && parc.single && parc.fullscreen);
        let rules = rules();
        for asked in [Asked::Microphone, Asked::Camera, Asked::Other] {
            assert_eq!(rules.permission(asked), listens && asked == Asked::Microphone, "{asked:?}");
        }
        let policy = rules.csp(Some("abc"));
        assert!(policy.contains("connect-src 'self';") && policy.contains("style-src 'self';"), "{policy}");
        assert!(!policy.contains("unsafe") && !policy.contains("http") && !policy.contains("blob:"), "{policy}");
        assert!(!rules.navigation("https://exemple.org/") && !rules.navigation("alpaga-studio://localhost/"));
    }

    /// Ses fichiers viennent du binaire, avec leur type ; la page porte sa
    /// politique de contenu, et ne nomme aucun fichier qui n'existe pas.
    #[test]
    fn la_page_est_embarquee() {
        let rules = rules();
        let get = |path: &str| fichiers::serve(&rules, path, Ok("abc".into()));
        let page = get("/index.html");
        assert_eq!(page.status(), StatusCode::OK);
        assert!(page.headers().contains_key(header::CONTENT_SECURITY_POLICY));
        let html = String::from_utf8(page.body().clone()).unwrap();
        for path in ["parc.css", "mur.js"] {
            assert!(html.contains(&format!("\"{path}\"")), "{path}");
        }
        assert!(!html.contains("<script>") && !html.contains("style=") && !html.contains("onclick"));
        for (path, kind) in [
            ("/parc.css", "text/css; charset=utf-8"),
            ("/mur.js", "text/javascript; charset=utf-8"),
            ("/commandes.js", "text/javascript; charset=utf-8"),
            ("/parc.json", "application/json"),
        ] {
            let response = get(path);
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(response.headers()[header::CONTENT_TYPE], kind, "{path}");
        }
        for path in ["/demonstration.json", "/../parc.json", "/absent.js", "/integrations.json"] {
            assert_eq!(get(path).status(), StatusCode::NOT_FOUND, "{path}");
        }
    }

    /// Toutes les commandes du moteur, présentées à son canal : zéro acceptée.
    /// Il n'accepte d'ailleurs aucun message, sauf rendre le focus.
    #[test]
    fn aucune_commande_du_moteur_ne_passe_par_le_canal_du_parc() {
        let commands = commandes::commands(include_str!("lib.rs"));
        assert!(commands.len() >= 100, "{} commandes lues dans lib.rs", commands.len());
        let rules = rules();
        for name in commands.iter().copied().chain(["fiche", "journal", "refus", "commande"]) {
            let wrapped = json!({ "cmd": name, "callback": 1, "error": 2, "payload": {} });
            for body in [
                json!({ "genre": name, "rang": 0, "contenu": "{}" }),
                json!({ "genre": "commande", "rang": 0, "contenu": name }),
                json!({ "genre": "coque", "rang": 0, "contenu": name }),
                json!({ "genre": "fiche", "rang": 0, "contenu": wrapped.to_string() }),
                wrapped.clone(),
                json!([name]),
                json!(name),
            ] {
                assert_eq!(rules.message(&format!("{}/index.html", PARC.origin()), &body.to_string()), None, "{body}");
            }
        }
    }

    /// Le jeu de démonstration passe les mêmes règles que le fichier du poste.
    #[test]
    fn le_jeu_de_demonstration_est_valide() {
        let demo = parse(DEMO.as_bytes()).unwrap();
        assert!((25..=40).contains(&demo.produits.len()));
        let departments: BTreeSet<&str> = demo.produits.iter().map(|product| product.departement.as_str()).collect();
        assert!((4..=5).contains(&departments.len()));
    }

    /// Un fichier bien formé est servi tel quel, sans rien de plus.
    #[test]
    fn un_fichier_bien_forme_est_servi() {
        let dir = std::env::temp_dir().join(format!("alpaga-parc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(DATA);
        assert_eq!(read(&path), Ok(None));
        std::fs::write(&path, file(|_| {})).unwrap();
        let value = serde_json::to_value(served(read(&path))).unwrap();
        assert_eq!((&value["titre"], &value["demonstration"]), (&json!("Mur d'essai"), &Value::Null));
        assert_eq!(value["produits"][1], json!({ "nom": "Gué", "departement": "Rivière", "phase": 6, "audience": 6 }));
        // Trop gros : refusé sans être lu en entier.
        std::fs::write(&path, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert_eq!(read(&path), Err("fichier de plus de 512 Ko".into()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Absent ou refusé : le jeu inventé, et la raison, jamais une erreur muette.
    #[test]
    fn sans_fichier_valide_le_jeu_de_demonstration_et_la_raison() {
        let demo = parse(DEMO.as_bytes()).unwrap();
        let absent = served(Ok(None));
        assert_eq!(absent.park, demo);
        assert_eq!(absent.demonstration.as_deref(), Some("aucun fichier parc.json sur ce poste"));
        let refused = served(parse(b"pas du json").map(Some));
        assert_eq!(refused.park, demo);
        assert!(refused.demonstration.unwrap().contains("refusé (contenu inattendu, ligne 1, colonne "));
    }

    /// Ce qui est refusé, sans que l'erreur répète ce que le fichier portait.
    #[test]
    fn un_fichier_mal_forme_est_refuse() {
        let product = |field: &'static str, to: Value| file(move |value| value["produits"][1][field] = to);
        let refused = [
            b"".to_vec(),
            b"[]".to_vec(),
            b"const PRODUITS = [];".to_vec(),
            file(|value| value["script"] = json!("SECRET")),
            file(|value| value["produits"] = json!([])),
            file(|value| value["titre"] = json!(" ")),
            file(|value| value["entete"] = json!("SECRET".repeat(40))),
            product("nom", json!("<script>SECRET</script>")),
            product("nom", json!("<img src=x onerror=SECRET>")),
            product("nom", json!("SECRET\u{0}")),
            product("nom", json!("")),
            product("nom", json!("SECRET".repeat(20))),
            product("nom", json!({ "SECRET": 1 })),
            product("departement", json!("SECRET".repeat(6))),
            product("phase", json!(7)),
            product("phase", json!(-1)),
            product("audience", json!("SECRET")),
            product("alias", json!("SECRET")),
            product("alias", json!([""])),
            product("alias", json!(["<b>SECRET</b>"])),
            product("alias", json!(vec!["SECRET"; MAX_ALIASES + 1])),
            product("url", json!("https://SECRET.example")),
            file(|value| {
                value["produits"] = (0..=MAX_PRODUCTS).map(|_| value["produits"][0].clone()).collect();
            }),
            file(|value| {
                let one = |i| json!({ "nom": "Phare", "departement": format!("D{i}"), "phase": 0, "audience": 0 });
                value["produits"] = (0..=MAX_DEPARTMENTS).map(one).collect();
            }),
        ];
        for (index, bytes) in refused.iter().enumerate() {
            let error = parse(bytes).expect_err(&format!("cas {index}"));
            assert!(!error.contains("SECRET") && error.len() < 120, "cas {index} : {error}");
        }
    }
}
