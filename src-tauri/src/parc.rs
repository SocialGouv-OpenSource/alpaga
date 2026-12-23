//! « Le PARC » : un mur de produits numériques, dans un onglet de la coque.
//!
//! La page (`parc/`) est du code de l'app, embarqué dans le binaire. Elle n'a
//! ni permission, ni réseau, ni donnée gardée, ni message à elle : elle lit un
//! seul fichier, `parc.json`, que le moteur écrit pour elle à l'ouverture. Elle
//! peut seulement demander à relire sa source, si le poste en a une. Avec la voix
//! (`voix.rs`, fonction Cargo éteinte par défaut), elle a le micro, sur demande.
//!
//! Les produits ne sont pas dans le dépôt, qui est public. Ils viennent d'un
//! fichier du poste, `parc.json`, dans le dossier de configuration de l'app. Le
//! moteur le lit, le vérifie et le réécrit : la page ne reçoit que des champs
//! connus et bornés. Sans fichier, ou s'il est refusé, elle montre un jeu
//! inventé (`parc/demonstration.json`), en entier, et le dit. Les deux ne se
//! mélangent jamais.
//!
//! Si le poste a une configuration Grist (`parc/grist.rs`), les produits viennent
//! de là : les derniers lus dès l'ouverture, puis ceux du moment. Le fichier ne sert
//! alors que tant que rien n'a été lu.

use std::{collections::BTreeSet, io::Read, path::Path, sync::Arc};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::coque::{
    self, Behaviour, EmptyState, Followup, OpenError, Opening, Pending,
    declaration::{Action, Embedded, Empty, Icon, Integration, OPEN_ACTION, Permission, Setting, Source},
    regles::{Generated, Message},
    source::{self, State},
};

mod grist;
#[cfg(feature = "voix")]
mod voix;

/// Avec la voix : une phrase, une seconde lecture, et l'état de l'écoute.
const PHRASE: &str = "phrase";
const AGAIN: &str = "relire";
const LISTEN: &str = "ecoute";

/// Le fichier des produits, sur le poste comme pour la page.
const DATA: &str = "parc.json";
const DEMO: &str = include_str!("parc/demonstration.json");

/// Ce que le PARC reçoit de la coque : ses fichiers, et les produits que le moteur
/// lit pour lui. Rien d'autre.
pub const PARC: Integration = {
    let mut parc = Integration::new("parc", "alpaga-parc");
    // La page est à nous, sans une ligne d'un tiers : elle peut s'ouvrir sans droit au micro.
    parc.own_code = true;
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
    parc.generated = &[DATA];
    parc.source = Some(Source { secret: "Clé d’accès à Grist", query: grist::query, shown });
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
    if VOICE {
        parc.permissions = &[Permission::Microphone];
        parc.listens = true;
        parc.messages = &[PHRASE, AGAIN, LISTEN];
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
    /// Les produits se relisent : la page montre « Actualiser ». Absent sans source.
    #[serde(skip_serializing_if = "Option::is_none")]
    lecture: Option<Reading>,
    /// La page montre le bouton du micro.
    voix: bool,
}

/// Où en est la lecture des produits.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct Reading {
    /// Quand les produits affichés ont été lus, en millisecondes depuis 1970. Rien si
    /// ceux-là n'ont pas été lus à la source.
    quand: Option<u64>,
    /// Lignes de la table non reprises.
    ignorees: usize,
    /// Pourquoi la dernière lecture n'a rien donné.
    erreur: Option<String>,
}

/// Ce que la source garde : les produits, et le nombre de lignes laissées de côté.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    parc: Park,
    ignorees: usize,
}

const VOICE: bool = cfg!(feature = "voix");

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
    if let Some(index) = park.produits.iter().position(|product| !valid(product)) {
        return Err(format!("produit n° {} non valide", index + 1));
    }
    let departments: BTreeSet<&str> = park.produits.iter().map(|product| product.departement.as_str()).collect();
    if departments.len() > MAX_DEPARTMENTS {
        return Err(format!("plus de {MAX_DEPARTMENTS} départements"));
    }
    Ok(())
}

/// Un produit que la page sait montrer.
fn valid(product: &Product) -> bool {
    plain(&product.nom, MAX_NAME, true)
        && plain(&product.departement, MAX_DEPARTMENT, true)
        && product.phase < PHASES
        && product.audience < AUDIENCES
        && product.alias.len() <= MAX_ALIASES
        && product.alias.iter().all(|alias| plain(alias, MAX_NAME, true))
}

/// Un fichier de configuration du poste, lu borné ; `None` s'il n'y en a pas.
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

/// Les produits du poste ; `None` s'il n'y a pas de fichier.
fn read(path: &Path) -> Result<Option<Park>, String> {
    load(path)?.map(|bytes| parse(&bytes)).transpose()
}

/// Ce que la page affiche : tous les produits du poste, sinon tout le jeu inventé.
fn served(read: Result<Option<Park>, String>) -> Served {
    let why = match read {
        Ok(Some(park)) => return Served { park, demonstration: None, lecture: None, voix: VOICE },
        Ok(None) => format!("aucun fichier {DATA} sur ce poste"),
        Err(why) => format!("le fichier {DATA} de ce poste est refusé ({why})"),
    };
    let park = parse(DEMO.as_bytes()).expect("jeu de démonstration valide (essai)");
    Served { park, demonstration: Some(why), lecture: None, voix: VOICE }
}

/// Ce que la page affiche, source comprise : les derniers produits lus, avec leur date ;
/// à défaut, ceux du fichier, ou le jeu inventé. Jamais un mélange. Sans source sur ce
/// poste, seul le fichier compte.
fn current(dir: &Path, state: &State) -> Served {
    let file = || served(read(&dir.join(DATA)));
    if !state.configured {
        return file();
    }
    // Gardés par une autre version de l'app, ils passent les mêmes règles.
    let kept = state.kept.as_ref().and_then(|kept| {
        let Kept { parc, ignorees } = serde_json::from_value(kept.donnees.clone()).ok()?;
        check(&parc).is_ok().then_some((parc, ignorees, kept.quand))
    });
    let mut reading = Reading { erreur: state.failed.clone(), ..Reading::default() };
    let mut shown = match kept {
        Some((park, ignorees, quand)) => {
            (reading.quand, reading.ignorees) = (Some(quand), ignorees);
            Served { park, demonstration: None, lecture: None, voix: VOICE }
        }
        None => match read(&dir.join(DATA)) {
            Ok(None) => Served {
                demonstration: Some("les produits de ce poste n’ont pas encore été lus".into()),
                ..served(Ok(None))
            },
            read => served(read),
        },
    };
    shown.lecture = Some(reading);
    shown
}

fn shown(dir: &Path, state: &State) -> Value {
    serde_json::to_value(current(dir, state)).unwrap_or_default()
}

// ----------------------------------------------------- ce que fait l'onglet

struct Parc;

/// Les produits que la page montre, dans l'ordre du fichier : elle les désigne par leur rang.
#[cfg(feature = "voix")]
static SHOWN: std::sync::Mutex<Vec<Product>> = std::sync::Mutex::new(Vec::new());

pub fn behaviour() -> Arc<dyn Behaviour> {
    Arc::new(Parc)
}

fn open(app: &AppHandle) -> Result<(), String> {
    let dir = app.path().app_config_dir().map_err(|_| "dossier de configuration introuvable")?;
    let served = current(&dir, &source::opening(app, &PARC));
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
        generated: vec![Generated { path: DATA, body }],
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
    /// Sans la voix, sa déclaration n'annonce aucun genre : la coque n'en laisse passer aucun.
    /// Relire les produits, c'est elle qui s'en charge.
    #[cfg(not(feature = "voix"))]
    fn message(&self, _app: &AppHandle, _message: Message) {}

    #[cfg(feature = "voix")]
    fn message(&self, app: &AppHandle, message: Message) {
        match message.genre {
            PHRASE => voix::phrase(app, message.rang, &message.contenu),
            AGAIN => voix::again(message.rang, &message.contenu, &SHOWN.lock().unwrap()),
            LISTEN => voix::listen(app, message.rang, &message.contenu),
            _ => {}
        }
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
        source::essais::Bench,
    };
    use matrix_sdk::test_utils::wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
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

    /// La déclaration est complète, et n'a droit qu'à ses fichiers.
    #[test]
    fn le_parc_n_a_droit_qu_a_ses_fichiers() {
        let parc = PARC;
        assert_eq!(parc.faults(), Vec::<String>::new());
        // La voix, si elle est compilée, ouvre le micro et trois genres ; rien d'autre.
        assert_eq!(parc.permissions, if VOICE { &[Permission::Microphone][..] } else { &[] });
        assert_eq!(
            (parc.messages.len(), parc.listens, parc.own_code),
            if VOICE { (3, true, true) } else { (0, false, true) }
        );
        assert_eq!((parc.network, parc.profile, parc.folder), (Network::None, None, None));
        assert!(parc.source.is_some());
        assert!(!parc.page.wasm && !parc.page.inline_styles && !parc.page.local_data);
        assert!(parc.reserved && parc.opens_alone && parc.pinnable && parc.single && parc.fullscreen);
        let rules = rules();
        for asked in [Asked::Microphone, Asked::Camera, Asked::Other] {
            assert_eq!(rules.permission(asked), VOICE && asked == Asked::Microphone, "{asked:?}");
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
    /// Il ne laisse d'ailleurs passer que ceux de la coque : le focus et le plein écran.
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

    /// Jamais de mélange : tout le fichier du poste, sans rien d'inventé ; ou, dès qu'un seul
    /// produit est refusé, tout le jeu inventé, sans rien du poste. La raison ne dit ni le
    /// dossier ni ce que le fichier portait.
    #[test]
    fn les_produits_du_poste_et_le_jeu_invente_ne_se_melangent_pas() {
        let dir = std::env::temp_dir().join(format!("alpaga-parc-melange-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(DATA);
        let show = |bytes: Vec<u8>| {
            std::fs::write(&path, bytes).unwrap();
            serde_json::to_value(served(read(&path))).unwrap()
        };
        let demo = serde_json::to_value(served(Ok(None))).unwrap();
        // Bon : ses deux produits, et eux seuls, sans bandeau.
        let own = show(file(|value| value["produits"][0]["nom"] = json!("Produit du poste")));
        assert_eq!(own["produits"].as_array().unwrap().len(), 2);
        assert_eq!((&own["produits"][0]["nom"], &own["demonstration"]), (&json!("Produit du poste"), &Value::Null));
        // Un produit sur deux est mauvais : rien du bon ne reste.
        let refused = show(file(|value| {
            value["produits"][0]["nom"] = json!("Produit du poste");
            value["produits"][1]["phase"] = json!(99);
        }));
        for field in ["titre", "entete", "source", "date", "produits"] {
            assert_eq!(refused[field], demo[field], "{field}");
        }
        assert_eq!(refused["demonstration"], "le fichier parc.json de ce poste est refusé (produit n° 2 non valide)");
        let sent = refused.to_string();
        assert!(!sent.contains("Produit du poste") && !sent.contains(dir.to_str().unwrap()), "{sent}");
        let _ = std::fs::remove_dir_all(dir);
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

    /// Un faux Grist : la table d'essai, puis une panne.
    async fn grist() -> MockServer {
        let server = MockServer::start().await;
        let records = || Mock::given(method("GET")).and(path("/api/docs/docFictif/tables/Produits/records"));
        let table = ResponseTemplate::new(200).set_body_json(grist::tests::rows());
        records().respond_with(table).up_to_n_times(1).mount(&server).await;
        records().respond_with(ResponseTemplate::new(500).set_body_string("SECRET")).mount(&server).await;
        server
    }

    /// Avec `grist.json` : le jeu inventé et son bandeau tant que rien n'a été lu, puis les
    /// produits de la table, gardés pour l'ouverture suivante, et laissés là par un échec.
    #[tokio::test]
    async fn les_produits_viennent_de_grist_s_il_est_configure() {
        let server = grist().await;
        let mut bench = Bench::of(&PARC, "parc");
        std::fs::write(bench.config().join("grist.json"), grist::tests::written(&server.uri()).to_string()).unwrap();
        bench.keep("cle-fictive");
        let first = bench.opened();
        assert_eq!(first["demonstration"], "les produits de ce poste n’ont pas encore été lus");
        assert_eq!(first["lecture"], json!({ "quand": null, "ignorees": 0, "erreur": null }));

        let read = bench.refresh().await;
        assert_eq!((&read["demonstration"], &read["titre"]), (&Value::Null, &json!("Mur d'essai")));
        let names: Vec<_> =
            read["produits"].as_array().unwrap().iter().map(|one| one["nom"].as_str().unwrap()).collect();
        assert_eq!(names, ["Phare", "Gué"]);
        assert_eq!((&read["lecture"]["ignorees"], &read["lecture"]["erreur"]), (&json!(3), &Value::Null));
        assert!(read["lecture"]["quand"].is_u64());
        assert_eq!(bench.opened(), read);

        let failed = bench.refresh().await;
        assert!(failed["lecture"]["erreur"].as_str().unwrap().starts_with("le serveur a répondu par une erreur (500)"));
        assert_eq!((&failed["produits"], &failed["lecture"]["quand"]), (&read["produits"], &read["lecture"]["quand"]));
        for hidden in ["SECRET", "127.0.0.1", "docFictif", "cle-fictive"] {
            assert!(!failed.to_string().contains(hidden) && !read.to_string().contains(hidden), "{hidden}");
        }
        assert_eq!(server.received_requests().await.unwrap().len(), 2);

        // La clé effacée : plus un produit de la table, et le bandeau revient avec les inventés.
        bench.keep("");
        let demo = parse(DEMO.as_bytes()).unwrap();
        assert_eq!(bench.opened()["produits"], serde_json::to_value(&demo.produits).unwrap());
        assert!(bench.opened()["demonstration"].is_string());
    }

    /// Sans `grist.json` : la page reçoit ce qu'elle recevait avant, au champ près, et aucune
    /// demande ne part, même si elle le demandait.
    #[tokio::test]
    async fn sans_grist_rien_ne_change() {
        let mut bench = Bench::of(&PARC, "sans-grist");
        for content in [None, Some(file(|_| {})), Some(b"pas du json".to_vec())] {
            if let Some(content) = content {
                std::fs::write(bench.config().join(DATA), content).unwrap();
            }
            let expected = serde_json::to_value(served(read(&bench.config().join(DATA)))).unwrap();
            let fields: Vec<_> = expected.as_object().unwrap().keys().map(String::as_str).collect();
            assert_eq!(fields.len(), 7, "{fields:?}");
            assert!(!fields.contains(&"lecture"));
            assert_eq!(bench.opened(), expected);
            assert_eq!(bench.refresh().await, expected);
        }
    }

    /// Tant que rien n'a été lu, le fichier du poste sert encore, sans bandeau. Une
    /// configuration refusée se dit et n'en prive pas ; des données gardées que la page ne
    /// saurait montrer ne comptent pas.
    #[test]
    fn a_defaut_de_grist_le_fichier_du_poste() {
        let dir = std::env::temp_dir().join(format!("alpaga-parc-defaut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(DATA), file(|_| {})).unwrap();
        std::fs::write(dir.join("grist.json"), b"{}").unwrap();
        let why = grist::query(&dir).err().unwrap();
        assert!(why.starts_with("grist.json\u{a0}: contenu inattendu, ligne 1"), "{why}");
        let state = State { configured: true, failed: Some(why.clone()), ..State::default() };
        let page = current(&dir, &state);
        assert_eq!((page.park.titre.as_str(), page.demonstration), ("Mur d'essai", None));
        assert_eq!(page.lecture, Some(Reading { erreur: Some(why), ..Reading::default() }));
        let bad: source::Kept = serde_json::from_value(json!({
            "adresse": "x", "quand": 5, "donnees": { "ignorees": 0, "parc": { "titre": "Autre", "produits": [] } },
        }))
        .unwrap();
        let page = current(&dir, &State { configured: true, kept: Some(bad), failed: None });
        assert_eq!((page.park.titre.as_str(), page.lecture.unwrap().quand), ("Mur d'essai", None));
        let _ = std::fs::remove_dir_all(dir);
    }
}
