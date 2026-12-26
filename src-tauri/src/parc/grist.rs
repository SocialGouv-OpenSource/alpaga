//! Les produits du PARC lus dans un document Grist, par la source de la coque
//! (`coque/source.rs`). Ici, ce qui est propre à Grist et au PARC : l'adresse à
//! demander, et le sens de la réponse. La clé, la demande et les données gardées
//! sont à la coque ; rien ici ne voit la clé.
//!
//! Tout ce qui nomme le document vient du poste (`grist.json`, dans le dossier de
//! configuration de l'app) : le serveur, le document, la table, ses colonnes et le
//! sens de leurs valeurs. Sans ce fichier, rien d'ici ne sert.

use std::{collections::BTreeMap, path::Path};

use serde::Deserialize;
use serde_json::{Map, Value, json};
use url::Url;

use super::{AUDIENCES, PHASES, Park, Product, checked, json_of, load, tidy, valid};
use crate::coque::source::{Configured, Query, Refusal, Rows};

const CONFIG: &str = "grist.json";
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

impl Columns {
    fn names(&self) -> impl Iterator<Item = &String> {
        [&self.nom, &self.departement, &self.phase, &self.audience].into_iter().chain(&self.alias)
    }
}

/// `grist.json`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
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
    /// Ce poste garde lui-même la clé, sans compte du chat.
    #[serde(default)]
    sans_compte: bool,
}

/// La demande que décrit ce poste ; rien s'il n'a pas de `grist.json`.
pub fn query(dir: &Path) -> Configured {
    let Some(bytes) = load(&dir.join(CONFIG)).map_err(|why| format!("{CONFIG}\u{a0}: {why}"))? else { return Ok(None) };
    let settings = Settings::parse(&bytes).map_err(|why| format!("{CONFIG}\u{a0}: {why}"))?;
    Ok(Some(Box::new(settings)))
}

impl Settings {
    /// L'erreur dit où, jamais quoi. L'adresse du serveur, c'est la coque qui la juge.
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut settings: Self = json_of(bytes)?;
        settings.phases = seen_keys(settings.phases, "phases")?;
        settings.audiences = seen_keys(settings.audiences, "audiences")?;
        settings.departements = seen_keys(settings.departements, "départements")?;
        settings.alias = seen_keys(settings.alias, "autres noms")?;
        let word = |text: &str| {
            (1..=100).contains(&text.len())
                && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '~'))
        };
        if !word(&settings.document) || !word(&settings.table) {
            return Err("document ou table non valide".into());
        }
        if !settings.colonnes.names().all(|column| word(column)) {
            return Err("nom de colonne non valide".into());
        }
        let ranks = |map: &BTreeMap<String, u8>, count| !map.is_empty() && map.values().all(|rank| *rank < count);
        if !ranks(&settings.phases, PHASES) || !ranks(&settings.audiences, AUDIENCES) {
            return Err("correspondance des phases ou des audiences non valide".into());
        }
        Ok(settings)
    }

    fn records(&self) -> Option<Url> {
        let mut url = Url::parse(&self.serveur).ok()?;
        let path = ["api", "docs", &self.document, "tables", &self.table, "records"];
        url.path_segments_mut().ok()?.pop_if_empty().extend(path);
        Some(url)
    }

    /// Les produits de la réponse, et le nombre de lignes laissées de côté : sans nom,
    /// d'une valeur que `grist.json` ne connaît pas, ou que la page ne saurait montrer.
    fn convert(&self, body: &[u8]) -> Result<(Park, usize), Refusal> {
        let Answer { records } = serde_json::from_slice(body).map_err(|_| {
            refusal("Forme", "la réponse n’a pas la forme attendue. Vérifiez l’adresse dans grist.json")
        })?;
        if records.len() > MAX_ROWS {
            return Err(refusal("TropDeLignes", format!("la table a plus de {MAX_ROWS} lignes, elle n’a pas été lue")));
        }
        // Chaque ligne porte toutes les colonnes : la première dit s'il en manque.
        if let Some(first) = records.first()
            && let Some(absent) = self.colonnes.names().find(|name| !first.fields.contains_key(*name))
        {
            let said = format!(
                "la colonne «\u{a0}{absent}\u{a0}» est absente de la table, ou cachée à cette clé. Vérifiez grist.json et les droits du compte"
            );
            return Err(refusal("Colonne", said));
        }
        let produits: Vec<Product> =
            records.iter().filter_map(|record| self.product(&record.fields)).filter(valid).collect();
        if produits.is_empty() {
            return Err(refusal(
                "AucuneLigne",
                "aucune ligne n’a pu être reprise. Vérifiez les phases et les audiences dans grist.json",
            ));
        }
        let ignored = records.len() - produits.len();
        let park = Park {
            titre: self.titre.clone(),
            entete: self.entete.clone(),
            source: self.source.clone(),
            date: String::new(),
            produits,
        };
        let park = checked(park).map_err(|why| refusal("Bornes", format!("les produits lus sont refusés ({why})")))?;
        Ok((park, ignored))
    }

    fn product(&self, fields: &Map<String, Value>) -> Option<Product> {
        let columns = &self.colonnes;
        let cell = |column: &str| fields.get(column).and_then(text);
        let (nom, departement) = (cell(&columns.nom)?, cell(&columns.departement)?);
        let mut alias = columns.alias.as_ref().map(|column| aliases(fields.get(column))).unwrap_or_default();
        alias.extend(self.alias.get(&nom).into_iter().flatten().cloned());
        Some(Product {
            departement: self.departements.get(&departement).cloned().unwrap_or(departement),
            phase: *self.phases.get(&cell(&columns.phase)?)?,
            audience: *self.audiences.get(&cell(&columns.audience)?)?,
            nom,
            alias,
        })
    }
}

impl Query for Settings {
    fn server(&self) -> &str {
        &self.serveur
    }

    fn address(&self) -> String {
        self.records().map(String::from).unwrap_or_default()
    }

    fn without_account(&self) -> bool {
        self.sans_compte
    }

    fn read(&self, body: &[u8]) -> Result<Rows, Refusal> {
        let (parc, ignorees) = self.convert(body)?;
        Ok(Rows { count: parc.produits.len(), data: json!({ "parc": parc, "ignorees": ignorees }) })
    }

    fn refused(&self, status: u16, body: &[u8]) -> Option<Refusal> {
        match status {
            403 => Some(refusal(
                "Interdit",
                "cette clé ne donne pas accès au document. Partagez-le avec son compte, en lecture",
            )),
            // Grist répond 404 pour les deux ; seul son message les distingue.
            404 if String::from_utf8_lossy(body).to_lowercase().contains("table not found") => {
                Some(refusal("Table", "la table est introuvable dans le document. Vérifiez son nom dans grist.json"))
            }
            404 => Some(refusal("Document", "le document est introuvable. Vérifiez son identifiant dans grist.json")),
            _ => None,
        }
    }
}

fn refusal(word: &'static str, said: impl Into<String>) -> Refusal {
    Refusal { word, said: said.into() }
}

#[derive(Deserialize)]
struct Answer {
    records: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    fields: Map<String, Value>,
}

/// Un texte de la table tel qu'il se voit ([`tidy`]) ; rien s'il est vide.
fn seen(text: &str) -> Option<String> {
    let mut text = text.to_owned();
    tidy(&mut text);
    (!text.is_empty()).then_some(text)
}

/// Une correspondance dont les textes sont lus comme ceux de la table : recopiés d'elle, ils
/// s'y retrouvent. Deux textes d'apparence identique ne disent pas lequel croire.
fn seen_keys<T>(map: BTreeMap<String, T>, what: &str) -> Result<BTreeMap<String, T>, String> {
    let count = map.len();
    let map: BTreeMap<_, _> = map.into_iter().map(|(key, value)| (seen(&key).unwrap_or_default(), value)).collect();
    if map.len() < count {
        return Err(format!("deux textes d’apparence identique dans la correspondance des {what}"));
    }
    Ok(map)
}

/// Une valeur de cellule, en texte. Une référence est un numéro ; une erreur ou
/// une valeur composée ne se lit pas.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => seen(text),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// D'autres noms : une liste de Grist (`["L", …]`), ou un texte séparé.
fn aliases(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(list)) if list.first() == Some(&Value::from("L")) => {
            list[1..].iter().filter_map(text).collect()
        }
        Some(Value::String(list)) => list.split(';').filter_map(seen).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn written(server: &str) -> Value {
        json!({
            "serveur": server, "document": "docFictif", "table": "Produits",
            "colonnes": { "nom": "Nom", "departement": "Equipe", "phase": "Etape", "audience": "Public" },
            "phases": { "Idée": 0, "En service": 4 }, "audiences": { "Peu": 1, "Beaucoup": 6 },
            "departements": { "3": "Rivière" }, "alias": { "Gué": ["Passage à pied"] },
            "titre": "Mur d'essai", "source": "Inventé",
        })
    }

    fn settings(server: &str) -> Settings {
        Settings::parse(written(server).to_string().as_bytes()).unwrap()
    }

    pub fn rows() -> Value {
        json!({ "records": [
            { "id": 1, "fields": { "Nom": "Bigorneau", "Equipe": "Littoral", "Etape": "En service", "Public": "Beaucoup", "Autre": [1] } },
            { "id": 2, "fields": { "Nom": " Gué ", "Equipe": 3, "Etape": "Idée", "Public": "Peu", "Autre": "SECRET" } },
            { "id": 3, "fields": { "Nom": "", "Equipe": "Littoral", "Etape": "Idée", "Public": "Peu", "Autre": null } },
            { "id": 4, "fields": { "Nom": "Digue", "Equipe": "Littoral", "Etape": "Inconnue", "Public": "Peu", "Autre": null } },
            { "id": 5, "fields": { "Nom": "<b>", "Equipe": "Littoral", "Etape": "Idée", "Public": "Peu", "Autre": null } },
        ] })
    }

    /// L'adresse, tirée de la configuration ; elle reste sur son serveur.
    #[test]
    fn l_adresse_vient_de_la_configuration() {
        let fine = settings("https://grist.exemple.fr/o/equipe/");
        assert_eq!(fine.address(), "https://grist.exemple.fr/o/equipe/api/docs/docFictif/tables/Produits/records");
        assert_eq!(fine.server(), "https://grist.exemple.fr/o/equipe/");
        assert_eq!(settings("grist").address(), "");
    }

    /// Les lignes reprises, dans l'ordre ; les autres sont comptées. Les colonnes que le
    /// PARC ne demande pas ne vont pas plus loin.
    #[test]
    fn les_produits_sont_lus_et_les_autres_lignes_comptees() {
        let read = settings("https://grist.exemple.fr").read(rows().to_string().as_bytes()).unwrap();
        assert_eq!((read.count, &read.data["ignorees"]), (2, &json!(3)));
        assert_eq!(
            read.data["parc"]["produits"],
            json!([
                { "nom": "Bigorneau", "departement": "Littoral", "phase": 4, "audience": 6 },
                { "nom": "Gué", "departement": "Rivière", "phase": 0, "audience": 1, "alias": ["Passage à pied"] },
            ])
        );
        assert!(!read.data.to_string().contains("SECRET"));
        assert_eq!(aliases(Some(&json!(["L", "a", "b"]))), ["a", "b"]);
        assert_eq!(aliases(Some(&json!("a ; b;"))), ["a", "b"]);
    }

    /// Ce qui ne se voit pas dans la table ne change ni un nom, ni ce que `grist.json` en dit,
    /// et ne fait pas un second département. Une ligne sans rien à voir n'est pas reprise.
    #[test]
    fn les_textes_de_la_table_sont_lus_tels_qu_ils_se_voient() {
        let mut value = rows();
        let mut set = |row: usize, column: &str, text: &str| value["records"][row]["fields"][column] = text.into();
        set(0, "Equipe", "\u{feff}Rivière\u{a0}");
        set(0, "Etape", "En\u{ad} service\u{200b}");
        set(1, "Nom", "\u{202e}Gué\u{3000}");
        set(2, "Nom", "\u{200b}\u{2800}");
        let read = settings("https://grist.exemple.fr").read(value.to_string().as_bytes()).unwrap();
        assert_eq!(
            read.data["parc"]["produits"],
            json!([
                { "nom": "Bigorneau", "departement": "Rivière", "phase": 4, "audience": 6 },
                { "nom": "Gué", "departement": "Rivière", "phase": 0, "audience": 1, "alias": ["Passage à pied"] },
            ])
        );
        assert_eq!(read.data["ignorees"], 3);
        assert_eq!(aliases(Some(&json!("a\u{200b} ;\u{200b}; b"))), ["a", "b"]);
    }

    /// Un caractère qui ne se voit pas, recopié de la table dans `grist.json`, ou d'un seul des
    /// deux côtés, ne fait perdre aucune ligne.
    #[test]
    fn les_correspondances_sont_lues_comme_la_table() {
        let hidden = |text: &str| format!("\u{feff}{text}\u{a0}");
        for (in_table, in_file) in [(true, true), (true, false), (false, true), (false, false)] {
            let of = |hide: bool, text: &str| if hide { hidden(text) } else { text.to_owned() };
            let mut table = rows();
            let fields = &mut table["records"][1]["fields"];
            for (column, text) in [("Nom", "Gué"), ("Equipe", "Amont"), ("Etape", "Idée"), ("Public", "Peu")] {
                fields[column] = of(in_table, text).into();
            }
            let mut file = written("https://grist.exemple.fr");
            file["phases"] = json!({ of(in_file, "Idée"): 0, "En service": 4 });
            file["audiences"] = json!({ of(in_file, "Peu"): 1, "Beaucoup": 6 });
            file["departements"] = json!({ of(in_file, "Amont"): "Rivière" });
            file["alias"] = json!({ of(in_file, "Gué"): ["Passage à pied"] });
            let read =
                Settings::parse(file.to_string().as_bytes()).unwrap().read(table.to_string().as_bytes()).unwrap();
            assert_eq!(
                read.data["parc"]["produits"][1],
                json!({ "nom": "Gué", "departement": "Rivière", "phase": 0, "audience": 1, "alias": ["Passage à pied"] }),
                "table {in_table}, fichier {in_file}"
            );
        }
    }

    /// Deux textes qui n'en font qu'un à l'écran : le fichier est refusé, sans dire lesquels.
    #[test]
    fn deux_correspondances_d_apparence_identique_sont_refusees() {
        for (map, value) in [
            ("phases", json!(1)),
            ("audiences", json!(2)),
            ("departements", json!("Autre")),
            ("alias", json!(["Autre"])),
        ] {
            let mut file = written("https://grist.exemple.fr");
            file[map]["SECRET"] = value.clone();
            assert!(Settings::parse(file.to_string().as_bytes()).is_ok(), "{map}");
            file[map]["SECRET\u{200b}"] = value;
            let said = Settings::parse(file.to_string().as_bytes()).unwrap_err();
            assert!(said.starts_with("deux textes d’apparence identique") && !said.contains("SECRET"), "{said}");
        }
    }

    /// `grist.json` se lit aussi avec la marque que PowerShell 5 met au début.
    #[test]
    fn la_configuration_se_lit_avec_sa_marque() {
        let written = written("https://grist.exemple.fr").to_string().into_bytes();
        assert_eq!(
            Settings::parse(&[b"\xEF\xBB\xBF".as_slice(), &written].concat()).unwrap().address(),
            Settings::parse(&written).unwrap().address()
        );
    }

    /// Ce que Grist refuse, et une réponse qui n'est pas la bonne : chacun sa phrase, sans
    /// un mot du serveur, et un nom de journal qui ne dit rien de la table.
    #[test]
    fn chaque_echec_de_grist_se_dit_a_part() {
        let grist = settings("https://grist.exemple.fr");
        let refused = |status, text: &str| grist.refused(status, json!({ "error": text }).to_string().as_bytes());
        let read = |change: fn(&mut Value)| {
            let mut value = rows();
            change(&mut value);
            grist.read(value.to_string().as_bytes()).err().unwrap()
        };
        let failures = [
            refused(403, "SECRET").unwrap(),
            refused(404, "document not found: SECRET").unwrap(),
            refused(404, "Table not found \"SECRET\"").unwrap(),
            read(|value| *value = json!({ "SECRET": 1 })),
            read(|value| {
                value["records"][0]["fields"].as_object_mut().unwrap().remove("Public");
            }),
            read(|value| value["records"].as_array_mut().unwrap().clear()),
            read(|value| {
                value["records"] = (0..=MAX_ROWS).map(|_| value["records"][0].clone()).collect();
            }),
            read(|value| {
                let one = |i| json!({ "fields": { "Nom": "Bigorneau", "Equipe": format!("D{i}"), "Etape": "Idée", "Public": "Peu" } });
                value["records"] = (0..20).map(one).collect();
            }),
        ];
        let said: std::collections::BTreeSet<_> = failures.iter().map(|one| one.said.as_str()).collect();
        let words: std::collections::BTreeSet<_> = failures.iter().map(|one| one.word).collect();
        assert_eq!((said.len(), words.len()), (failures.len(), failures.len()));
        assert!(said.iter().all(|text| !text.contains("SECRET") && !text.contains("exemple.fr")), "{said:?}");
        assert!(!words.iter().any(|word| word.contains("Public")), "{words:?}");
        assert_eq!((refused(500, "SECRET"), refused(401, "SECRET")), (None, None));
    }

    /// Garder la clé sans compte se demande en toutes lettres : absent, c'est non.
    #[test]
    fn la_cle_sans_compte_se_demande() {
        let read = |change: fn(&mut Value)| {
            let mut value = written("https://grist.exemple.fr");
            change(&mut value);
            Settings::parse(value.to_string().as_bytes()).map(|settings| settings.without_account())
        };
        assert_eq!(read(|_| {}), Ok(false));
        assert_eq!(read(|v| v["sans_compte"] = json!(false)), Ok(false));
        assert_eq!(read(|v| v["sans_compte"] = json!(true)), Ok(true));
        assert!(
            read(|v| v["sans_compte"] = json!("oui")).is_err() && read(|v| v["sans_compte"] = Value::Null).is_err()
        );
    }

    /// `grist.json` : un document, des colonnes, des rangs connus ; rien de plus, et
    /// surtout pas de clé. L'erreur ne répète pas ce qu'il portait.
    #[test]
    fn la_configuration_est_verifiee() {
        let changes: [fn(&mut Value); 8] = [
            |v| v["document"] = json!("../SECRET"),
            |v| v["table"] = json!(""),
            |v| v["colonnes"]["nom"] = json!("SECRET b"),
            |v| v["phases"] = json!({}),
            |v| v["phases"]["SECRET"] = json!(PHASES),
            |v| v["audiences"]["Peu"] = json!(AUDIENCES),
            |v| v["cle"] = json!("SECRET"),
            |v| v["serveur"] = json!(["SECRET"]),
        ];
        for change in changes {
            let mut value = written("https://grist.exemple.fr");
            change(&mut value);
            let said = Settings::parse(value.to_string().as_bytes()).unwrap_err();
            assert!(!said.contains("SECRET"), "{said}");
        }
    }
}
