//! Lire les produits dans un document Grist. Lecture seule : rien n'y est écrit.
//!
//! Tout ce qui nomme le document vient du poste (`grist.json`, dans le dossier
//! de configuration de l'app) : le serveur, le document, la table, ses colonnes
//! et le sens de leurs valeurs. Sans ce fichier, rien ici ne sert, et rien ne
//! part au réseau.
//!
//! La clé est saisie dans les réglages et gardée au trousseau, avec le serveur
//! pour lequel elle a été saisie. Si la configuration change de serveur, elle
//! n'est pas envoyée. Ni l'interface ni le journal ne la revoient.
//!
//! La page ne sait rien de tout cela : elle reçoit les mêmes produits bornés que
//! ceux du fichier `parc.json`, avec leur date et, au besoin, une raison.

use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use matrix_sdk::reqwest;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use url::Url;

use super::{AUDIENCES, PHASES, Park, Product, check, load};
use crate::coque::SecretState;

const CONFIG: &str = "grist.json";
/// Les dernières données lues, pour les jours sans réseau.
const KEPT: &str = "grist-lu.json";
const DELAY: Duration = Duration::from_secs(10);
/// Une table porte d'autres colonnes que les nôtres : plus que `parc.json`.
const MAX_ANSWER: usize = 4 * 1024 * 1024;
const MAX_ROWS: usize = 5000;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Columns {
    nom: String,
    departement: String,
    phase: String,
    audience: String,
    /// Une colonne d'autres noms : une liste, ou un texte séparé par des « ; ».
    #[serde(default)]
    alias: Option<String>,
}

/// `grist.json`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    serveur: String,
    document: String,
    table: String,
    colonnes: Columns,
    /// Ce que valent les textes de la table : leur rang dans les listes de la page.
    phases: BTreeMap<String, u8>,
    audiences: BTreeMap<String, u8>,
    /// Un autre nom pour un département, ou le nom que cache un numéro.
    #[serde(default)]
    departements: BTreeMap<String, String>,
    /// D'autres noms, produit par produit, si la table n'en a pas.
    #[serde(default)]
    alias: BTreeMap<String, Vec<String>>,
    titre: String,
    #[serde(default)]
    entete: String,
    #[serde(default)]
    source: String,
}

impl Settings {
    /// La configuration du poste ; `None` s'il n'y en a pas.
    pub fn read(dir: &Path) -> Result<Option<Self>, String> {
        load(&dir.join(CONFIG))?.map(|bytes| Self::parse(&bytes)).transpose()
    }

    /// L'erreur dit où, jamais quoi.
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let settings: Self = serde_json::from_slice(bytes)
            .map_err(|error| format!("contenu inattendu, ligne {}, colonne {}", error.line(), error.column()))?;
        settings.server()?;
        let word = |text: &str| {
            (1..=100).contains(&text.len())
                && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '~'))
        };
        if !word(&settings.document) || !word(&settings.table) {
            return Err("document ou table non valide".into());
        }
        let columns = &settings.colonnes;
        let named = [&columns.nom, &columns.departement, &columns.phase, &columns.audience];
        if !named.into_iter().chain(&columns.alias).all(|column| word(column)) {
            return Err("nom de colonne non valide".into());
        }
        let ranks = |map: &BTreeMap<String, u8>, count| !map.is_empty() && map.values().all(|rank| *rank < count);
        if !ranks(&settings.phases, PHASES) || !ranks(&settings.audiences, AUDIENCES) {
            return Err("correspondance des phases ou des audiences non valide".into());
        }
        Ok(settings)
    }

    /// L'adresse du serveur : en https, sans compte ni paramètre. Les essais
    /// seuls joignent un serveur local en http.
    fn server(&self) -> Result<Url, String> {
        let url = Url::parse(&self.serveur).map_err(|_| "adresse du serveur non valide".to_owned())?;
        let local = cfg!(test) && url.scheme() == "http" && url.host_str() == Some("127.0.0.1");
        let bare = url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.host_str().is_some();
        if (url.scheme() == "https" || local) && bare {
            Ok(url)
        } else {
            Err("adresse du serveur non valide\u{a0}: https attendu, sans compte ni paramètre".into())
        }
    }

    /// Ce à quoi la clé est liée : schéma, nom et port du serveur.
    fn origin(&self) -> String {
        self.server().map(|url| url.origin().ascii_serialization()).unwrap_or_default()
    }

    /// Le nom du serveur, pour le champ de la clé dans les réglages.
    pub fn host(&self) -> String {
        self.server().ok().and_then(|url| url.host_str().map(str::to_owned)).unwrap_or_default()
    }

    fn records(&self) -> Option<Url> {
        let mut url = self.server().ok()?;
        url.path_segments_mut().ok()?.pop_if_empty().extend([
            "api",
            "docs",
            &self.document,
            "tables",
            &self.table,
            "records",
        ]);
        Some(url)
    }
}

// ---------------------------------------------------------------- la clé

/// Là où la clé est gardée. Les essais ont le leur, en mémoire.
pub trait Vault: Send + Sync {
    /// `None` s'il n'y a rien.
    fn read(&self) -> Result<Option<String>, ()>;
    fn write(&self, content: &str) -> Result<(), ()>;
    fn erase(&self) -> Result<(), ()>;
}

/// Le trousseau du système, sous un nom à part de celui de la session.
pub struct Keychain;

impl Keychain {
    fn entry() -> Result<keyring::Entry, ()> {
        // Un essai qui arriverait ici écrirait dans le vrai trousseau.
        let service = if cfg!(feature = "essai-onglets") {
            "fr.gouv.social.alpaga.essai-onglets.parc"
        } else {
            "fr.gouv.social.alpaga.parc"
        };
        if cfg!(test) { Err(()) } else { keyring::Entry::new(service, "grist").map_err(drop) }
    }
}

impl Vault for Keychain {
    fn read(&self) -> Result<Option<String>, ()> {
        match Self::entry()?.get_password() {
            Ok(content) => Ok(Some(content)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(()),
        }
    }
    fn write(&self, content: &str) -> Result<(), ()> {
        Self::entry()?.set_password(content).map_err(drop)
    }
    fn erase(&self) -> Result<(), ()> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(()),
        }
    }
}

/// Ce que le trousseau garde : la clé et son serveur, ensemble. Pas de `Debug`.
#[derive(Serialize, Deserialize)]
struct Stored {
    serveur: String,
    cle: String,
}

fn stored(vault: &dyn Vault) -> Result<Option<Stored>, Failure> {
    let content = vault.read().map_err(|()| Failure::NoVault)?;
    Ok(content.and_then(|content| serde_json::from_str(&content).ok()))
}

/// La clé de ce serveur, et d'aucun autre.
fn key(settings: &Settings, vault: &dyn Vault) -> Result<String, Failure> {
    let stored = stored(vault)?.ok_or(Failure::NoKey)?;
    if stored.serveur == settings.origin() { Ok(stored.cle) } else { Err(Failure::OtherServer) }
}

/// Ce que les réglages en disent : une clé est enregistrée, ou non.
pub fn state(settings: &Settings, vault: &dyn Vault) -> SecretState {
    match key(settings, vault) {
        Ok(_) => SecretState::Kept,
        Err(Failure::OtherServer) => SecretState::Other,
        Err(Failure::NoVault) => SecretState::Unreadable,
        Err(_) => SecretState::Absent,
    }
}

/// Garde la clé saisie, pour le serveur de la configuration ; vide, l'efface.
pub fn keep(settings: &Settings, vault: &dyn Vault, typed: &str) -> Result<(), String> {
    let failed = |()| Failure::NoVault.to_string();
    let typed = typed.trim();
    if typed.is_empty() {
        return vault.erase().map_err(failed);
    }
    if typed.len() > 256 || !typed.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Cette clé n’a pas la forme attendue\u{a0}: des lettres et des chiffres, sans espace.".into());
    }
    let stored = Stored { serveur: settings.origin(), cle: typed.to_owned() };
    let content = serde_json::to_string(&stored).map_err(|_| Failure::NoVault.to_string())?;
    vault.write(&content).map_err(failed)
}

// ------------------------------------------------------------- la lecture

/// Pourquoi rien n'a été lu. Dit à la personne ; au journal, son seul nom.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    NoKey,
    OtherServer,
    NoVault,
    KeyRefused,
    Forbidden,
    NoDocument,
    NoTable,
    NoColumn(String),
    Unreachable,
    TooSlow,
    Redirected,
    TooBig,
    Unexpected,
    Server(u16),
    Nothing,
    Refused(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoKey => f.write_str("aucune clé n’est enregistrée. Ajoutez-la dans les réglages d’Alpaga"),
            Self::OtherServer => f.write_str(
                "la clé enregistrée est celle d’un autre serveur, elle n’a pas été envoyée. Saisissez-la de nouveau dans les réglages d’Alpaga",
            ),
            Self::NoVault => f.write_str("le trousseau de ce poste n’a pas répondu"),
            Self::KeyRefused => f.write_str("la clé est refusée. Remplacez-la dans les réglages d’Alpaga"),
            Self::Forbidden => f.write_str("cette clé ne donne pas accès au document"),
            Self::NoDocument => f.write_str("le document est introuvable"),
            Self::NoTable => f.write_str("la table est introuvable dans le document"),
            Self::NoColumn(name) => write!(f, "la colonne «\u{a0}{name}\u{a0}» est absente de la table"),
            Self::Unreachable => f.write_str("le serveur est injoignable"),
            Self::TooSlow => f.write_str("le serveur n’a pas répondu à temps"),
            Self::Redirected => f.write_str("le serveur renvoie vers une autre adresse, qui n’a pas été suivie"),
            Self::TooBig => f.write_str("la réponse est trop grande"),
            Self::Unexpected => f.write_str("la réponse n’a pas la forme attendue"),
            Self::Server(status) => write!(f, "le serveur a répondu par une erreur ({status})"),
            Self::Nothing => f.write_str("aucune ligne ne correspond aux phases et aux audiences configurées"),
            Self::Refused(why) => write!(f, "les données sont refusées ({why})"),
        }
    }
}

impl Failure {
    /// Pour le journal : ni colonne, ni détail venu du document.
    fn word(&self) -> String {
        let text = format!("{self:?}");
        text.split('(').next().unwrap_or_default().to_owned()
    }
}

/// Des données lues, telles que le poste les garde.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// D'où elles viennent : une autre configuration ne les montre pas.
    origine: [String; 3],
    /// Quand, en millisecondes depuis 1970.
    pub quand: u64,
    /// Lignes de la table non reprises : sans nom, ou d'une valeur inconnue.
    pub ignorees: usize,
    pub parc: Park,
}

fn origin(settings: &Settings) -> [String; 3] {
    [settings.origin(), settings.document.clone(), settings.table.clone()]
}

/// Les dernières données lues avec cette configuration. Un fichier abîmé ou
/// d'ailleurs ne compte pas.
pub fn kept(dir: &Path, settings: &Settings) -> Option<Kept> {
    let bytes = load(&dir.join(KEPT)).ok()??;
    let kept: Kept = serde_json::from_slice(&bytes).ok()?;
    (kept.origine == origin(settings) && check(&kept.parc).is_ok()).then_some(kept)
}

fn save(dir: &Path, kept: &Kept) -> std::io::Result<()> {
    // Par un fichier voisin : une coupure n'abîme pas les données d'avant.
    let next = dir.join(format!("{KEPT}.nouveau"));
    std::fs::write(&next, serde_json::to_vec(kept)?)?;
    std::fs::rename(next, dir.join(KEPT))
}

/// Lit la table une fois, vérifie ce qui en vient et le garde.
pub async fn refresh(dir: &Path, settings: &Settings, vault: &'static dyn Vault) -> Result<Kept, Failure> {
    let started = std::time::Instant::now();
    let result = read(settings, vault).await;
    let took = started.elapsed().as_millis();
    match &result {
        Ok(kept) => {
            tracing::info!("grist : {} produits lus en {took} ms, {} ignorés", kept.parc.produits.len(), kept.ignorees);
            if save(dir, kept).is_err() {
                tracing::warn!("grist : données lues, mais non gardées sur le poste");
            }
        }
        Err(why) => tracing::warn!("grist : rien de lu en {took} ms ({})", why.word()),
    }
    result
}

async fn read(settings: &Settings, vault: &'static dyn Vault) -> Result<Kept, Failure> {
    let wanted = settings.clone();
    // Le trousseau peut attendre une réponse de la personne : pas sur ce fil.
    let key = tokio::task::spawn_blocking(move || key(&wanted, vault)).await.map_err(|_| Failure::NoVault)??;
    let answer = ask(settings, &key).await?;
    let (parc, ignorees) = convert(settings, &answer)?;
    let quand = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64);
    Ok(Kept { origine: origin(settings), quand, ignorees, parc })
}

/// Une seule demande : sans suivre de renvoi, bornée en temps et en taille.
async fn ask(settings: &Settings, key: &str) -> Result<Vec<u8>, Failure> {
    let failed = |error: reqwest::Error| if error.is_timeout() { Failure::TooSlow } else { Failure::Unreachable };
    let client = reqwest::Client::builder()
        .user_agent("Alpaga")
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .https_only(!cfg!(test))
        .timeout(DELAY)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(failed)?;
    let url = settings.records().ok_or(Failure::Unexpected)?;
    let mut answer = client.get(url).bearer_auth(key).send().await.map_err(failed)?;
    let status = answer.status().as_u16();
    let mut bytes = Vec::new();
    while let Some(piece) = answer.chunk().await.map_err(failed)? {
        if bytes.len() + piece.len() > MAX_ANSWER {
            return Err(Failure::TooBig);
        }
        bytes.extend_from_slice(&piece);
    }
    match status {
        200 => Ok(bytes),
        300..=399 => Err(Failure::Redirected),
        401 => Err(Failure::KeyRefused),
        403 => Err(Failure::Forbidden),
        // Grist répond 404 pour les deux ; seul son message les distingue.
        404 if String::from_utf8_lossy(&bytes).to_lowercase().contains("table not found") => Err(Failure::NoTable),
        404 => Err(Failure::NoDocument),
        other => Err(Failure::Server(other)),
    }
}

#[derive(Deserialize)]
struct Answer {
    records: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    fields: Map<String, Value>,
}

/// Une valeur de cellule, en texte. Une référence est un numéro ; une erreur ou
/// une valeur composée ne se lit pas.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_owned()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
    .filter(|text| !text.is_empty())
}

/// D'autres noms : une liste de Grist (`["L", …]`), ou un texte séparé.
fn aliases(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(list)) if list.first() == Some(&Value::from("L")) => {
            list[1..].iter().filter_map(text).collect()
        }
        Some(Value::String(list)) => {
            list.split(';').map(str::trim).filter(|one| !one.is_empty()).map(str::to_owned).collect()
        }
        _ => Vec::new(),
    }
}

/// Les produits de la réponse, et le nombre de lignes laissées de côté.
fn convert(settings: &Settings, answer: &[u8]) -> Result<(Park, usize), Failure> {
    let Answer { records } = serde_json::from_slice(answer).map_err(|_| Failure::Unexpected)?;
    if records.len() > MAX_ROWS {
        return Err(Failure::TooBig);
    }
    let columns = &settings.colonnes;
    // Chaque ligne porte toutes les colonnes : la première dit s'il en manque.
    if let Some(first) = records.first() {
        let named = [&columns.nom, &columns.departement, &columns.phase, &columns.audience];
        if let Some(absent) = named.into_iter().chain(&columns.alias).find(|name| !first.fields.contains_key(*name)) {
            return Err(Failure::NoColumn(absent.clone()));
        }
    }
    let total = records.len();
    let produits: Vec<Product> = records
        .iter()
        .filter_map(|Record { fields }| {
            let cell = |column: &str| fields.get(column).and_then(text);
            let nom = cell(&columns.nom)?;
            let departement = cell(&columns.departement)?;
            let mut alias = columns.alias.as_ref().map(|column| aliases(fields.get(column))).unwrap_or_default();
            alias.extend(settings.alias.get(&nom).into_iter().flatten().cloned());
            Some(Product {
                departement: settings.departements.get(&departement).cloned().unwrap_or(departement),
                phase: *settings.phases.get(&cell(&columns.phase)?)?,
                audience: *settings.audiences.get(&cell(&columns.audience)?)?,
                nom,
                alias,
            })
        })
        .collect();
    if produits.is_empty() {
        return Err(Failure::Nothing);
    }
    let ignored = total - produits.len();
    let park = Park {
        titre: settings.titre.clone(),
        entete: settings.entete.clone(),
        source: settings.source.clone(),
        date: String::new(),
        produits,
    };
    check(&park).map_err(Failure::Refused)?;
    Ok((park, ignored))
}

#[cfg(test)]
pub mod tests {
    use std::sync::Mutex;

    use matrix_sdk::test_utils::wiremock::{
        Mock, MockServer, Request, ResponseTemplate,
        matchers::{method, path},
    };
    use serde_json::json;

    use super::*;

    /// Un trousseau en mémoire : les essais n'écrivent pas dans le vrai.
    #[derive(Default)]
    pub struct Memory(Mutex<Option<String>>, bool);

    impl Vault for Memory {
        fn read(&self) -> Result<Option<String>, ()> {
            if self.1 { Err(()) } else { Ok(self.0.lock().unwrap().clone()) }
        }
        fn write(&self, content: &str) -> Result<(), ()> {
            *self.0.lock().unwrap() = Some(content.to_owned());
            Ok(())
        }
        fn erase(&self) -> Result<(), ()> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    const KEY: &str = "cle-fictive-pour-l-essai";
    const RECORDS: &str = "/api/docs/docFictif/tables/Produits/records";

    pub fn vault() -> &'static Memory {
        Box::leak(Box::default())
    }

    fn written(server: &str) -> Value {
        json!({
            "serveur": server, "document": "docFictif", "table": "Produits",
            "colonnes": { "nom": "Nom", "departement": "Equipe", "phase": "Etape", "audience": "Public" },
            "phases": { "Idée": 0, "En service": 4 }, "audiences": { "Peu": 1, "Beaucoup": 6 },
            "departements": { "3": "Rivière" }, "alias": { "Gué": ["Passage à pied"] },
            "titre": "Mur d'essai", "source": "Inventé",
        })
    }

    fn settings(server: &str) -> Settings {
        Settings::parse(&serde_json::to_vec(&written(server)).unwrap()).unwrap()
    }

    fn rows() -> Value {
        json!({ "records": [
            { "id": 1, "fields": { "Nom": "Phare", "Equipe": "Littoral", "Etape": "En service", "Public": "Beaucoup", "Autre": [1] } },
            { "id": 2, "fields": { "Nom": " Gué ", "Equipe": 3, "Etape": "Idée", "Public": "Peu", "Autre": null } },
            { "id": 3, "fields": { "Nom": "", "Equipe": "Littoral", "Etape": "Idée", "Public": "Peu", "Autre": null } },
            { "id": 4, "fields": { "Nom": "Digue", "Equipe": "Littoral", "Etape": "Inconnue", "Public": "Peu", "Autre": null } },
        ] })
    }

    async fn grist(answer: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET")).and(path(RECORDS)).respond_with(answer).mount(&server).await;
        server
    }

    async fn asked(server: &MockServer) -> Vec<Request> {
        let mut received = server.received_requests().await.unwrap();
        received.retain(|request| request.url.path().starts_with("/api/docs/"));
        received
    }

    /// Un dossier de configuration jetable.
    pub fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("alpaga-grist-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Une lecture réussie : une seule demande, une lecture, la clé dans son
    /// seul en-tête ; les produits, bornés et gardés.
    #[tokio::test]
    async fn les_produits_sont_lus_et_gardes() {
        let server = grist(ResponseTemplate::new(200).set_body_json(rows())).await;
        let (settings, vault, dir) = (settings(&server.uri()), vault(), folder("lus"));
        keep(&settings, vault, &format!("  {KEY}\n")).unwrap();
        assert!(kept(&dir, &settings).is_none());

        let read = refresh(&dir, &settings, vault).await.unwrap();
        let names: Vec<_> = read.parc.produits.iter().map(|p| (p.nom.as_str(), p.departement.as_str())).collect();
        assert_eq!(names, [("Phare", "Littoral"), ("Gué", "Rivière")]);
        assert_eq!((read.parc.produits[0].phase, read.parc.produits[0].audience, read.ignorees), (4, 6, 2));
        assert_eq!(read.parc.produits[1].alias, ["Passage à pied"]);

        let requests = asked(&server).await;
        assert_eq!(requests.len(), 1);
        assert_eq!((requests[0].method.as_str(), requests[0].url.query()), ("GET", None));
        assert_eq!(requests[0].headers["authorization"], format!("Bearer {KEY}"));
        assert!(requests[0].body.is_empty() && !requests[0].headers.contains_key("cookie"));

        // Gardées pour cette configuration, et elle seule. La clé n'y est pas.
        assert_eq!(kept(&dir, &settings), Some(read));
        let mut other = settings.clone();
        other.document = "autreDoc".into();
        assert!(kept(&dir, &other).is_none());
        assert!(!std::fs::read_to_string(dir.join(KEPT)).unwrap().contains(KEY));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Chaque échec a sa phrase, et laisse les données d'avant.
    #[tokio::test]
    async fn chaque_echec_se_dit_a_part() {
        let missing =
            json!({ "records": [{ "id": 1, "fields": { "Nom": "Phare", "Equipe": "Littoral", "Etape": "Idée" } }] });
        let unknown = json!({ "records": [{ "id": 1, "fields": { "Nom": "Phare", "Equipe": "L", "Etape": "?", "Public": "?" } }] });
        let error = |status: u16, text: &str| ResponseTemplate::new(status).set_body_json(json!({ "error": text }));
        let cases = [
            (error(401, "invalid API key"), Failure::KeyRefused),
            (error(403, "No view access"), Failure::Forbidden),
            (error(404, "document not found"), Failure::NoDocument),
            (error(404, "Table not found \"Produits\""), Failure::NoTable),
            (error(500, "oups"), Failure::Server(500)),
            (ResponseTemplate::new(302).insert_header("location", "/ailleurs"), Failure::Redirected),
            (ResponseTemplate::new(200).set_body_json(missing), Failure::NoColumn("Public".into())),
            (ResponseTemplate::new(200).set_body_json(unknown), Failure::Nothing),
            (ResponseTemplate::new(200).set_body_string("<html>"), Failure::Unexpected),
            (ResponseTemplate::new(200).set_body_bytes(vec![b' '; MAX_ANSWER + 1]), Failure::TooBig),
        ];
        let (vault, dir) = (vault(), folder("echecs"));
        let mut said = std::collections::BTreeSet::new();
        for (answer, expected) in cases {
            let server = grist(answer).await;
            let settings = settings(&server.uri());
            keep(&settings, vault, KEY).unwrap();
            let before = Kept {
                origine: origin(&settings),
                quand: 1,
                ignorees: 0,
                parc: convert(&settings, rows().to_string().as_bytes()).unwrap().0,
            };
            save(&dir, &before).unwrap();
            let failure = refresh(&dir, &settings, vault).await.unwrap_err();
            assert_eq!(failure, expected);
            assert_eq!(kept(&dir, &settings), Some(before), "les données d'avant restent");
            assert_eq!(asked(&server).await.len(), 1, "aucun renvoi suivi, aucune relance");
            let text = failure.to_string();
            assert!(!text.contains(KEY) && !text.contains("127.0.0.1"), "{text}");
            assert!(said.insert(text));
        }
        // Un nom avec un chevron : refusé comme dans `parc.json`.
        let mut bad = rows();
        bad["records"][0]["fields"]["Nom"] = json!("<b>");
        let refused = convert(&settings("https://grist.exemple.fr"), bad.to_string().as_bytes());
        assert!(matches!(refused, Err(Failure::Refused(_))));
        assert_eq!(Failure::NoColumn("Secrète".into()).word(), "NoColumn");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// La clé ne part qu'au serveur pour lequel elle a été saisie.
    #[tokio::test]
    async fn la_cle_est_liee_a_son_serveur() {
        let server = grist(ResponseTemplate::new(200).set_body_json(rows())).await;
        let (here, elsewhere) = (settings(&server.uri()), settings("https://grist.exemple.fr"));
        let (vault, dir) = (vault(), folder("cle"));
        assert_eq!(state(&here, vault), SecretState::Absent);
        assert_eq!(refresh(&dir, &here, vault).await, Err(Failure::NoKey));

        keep(&elsewhere, vault, KEY).unwrap();
        assert_eq!((state(&elsewhere, vault), state(&here, vault)), (SecretState::Kept, SecretState::Other));
        assert_eq!(refresh(&dir, &here, vault).await, Err(Failure::OtherServer));
        assert!(asked(&server).await.is_empty(), "rien n'est parti");

        // Remplacée, puis supprimée.
        keep(&here, vault, "autre-cle").unwrap();
        assert_eq!((state(&here, vault), state(&elsewhere, vault)), (SecretState::Kept, SecretState::Other));
        for refused in ["deux mots", "secrète-é", &"a".repeat(257)] {
            let said = keep(&here, vault, refused).unwrap_err();
            assert!(!said.contains(refused), "{said}");
        }
        assert_eq!(state(&here, vault), SecretState::Kept);
        keep(&here, vault, "").unwrap();
        assert_eq!(state(&here, vault), SecretState::Absent);
        // Un trousseau qui ne répond pas n'est pas une clé absente.
        assert_eq!(state(&here, &Memory(Mutex::default(), true)), SecretState::Unreadable);
        // Et le vrai trousseau est hors d'atteinte des essais.
        assert!(Keychain.read().is_err() && Keychain.write("x").is_err() && Keychain.erase().is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// La configuration : https, un document, des colonnes ; rien de plus.
    #[test]
    fn la_configuration_est_verifiee() {
        let fine = settings("https://grist.exemple.fr/o/equipe/");
        assert_eq!(fine.records().unwrap().as_str(), format!("https://grist.exemple.fr/o/equipe{RECORDS}"));
        assert_eq!((fine.origin().as_str(), fine.host().as_str()), ("https://grist.exemple.fr", "grist.exemple.fr"));
        for server in [
            "http://grist.exemple.fr",
            "http://localhost",
            "https://moi:secret@grist.exemple.fr",
            "https://grist.exemple.fr/?cle=x",
            "file:///etc",
            "grist",
        ] {
            assert!(Settings::parse(&serde_json::to_vec(&written(server)).unwrap()).is_err(), "{server}");
        }
        let changes: [fn(&mut Value); 6] = [
            |v| v["document"] = json!("../autre"),
            |v| v["table"] = json!(""),
            |v| v["colonnes"]["nom"] = json!("a b"),
            |v| v["phases"] = json!({}),
            |v| v["audiences"]["Peu"] = json!(AUDIENCES),
            |v| v["cle"] = json!("jamais ici"),
        ];
        for change in changes {
            let mut value = written("https://grist.exemple.fr");
            change(&mut value);
            let said = Settings::parse(&serde_json::to_vec(&value).unwrap()).unwrap_err();
            assert!(!said.contains("jamais ici"), "{said}");
        }
        assert_eq!(aliases(Some(&json!(["L", "a", "b"]))), ["a", "b"]);
        assert_eq!(aliases(Some(&json!("a ; b;"))), ["a", "b"]);
    }
}
