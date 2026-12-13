//! Sections personnelles de la barre latérale, au format d'Element web. Tchap
//! web, qui en dérive, montre les mêmes : une section créée d'un côté apparaît
//! de l'autre. Les applis mobiles Tchap, tirées d'Element X, ne les affichent
//! pas.
//!
//! - Chaque salon rangé porte l'étiquette `element.io.section.<uuid>` (`m.tag`).
//!   Un salon n'est que dans une section, Favoris et Basse priorité compris :
//!   le ranger quelque part le retire d'ailleurs.
//! - Noms et ordre sont dans la donnée de compte `im.vector.web.settings`, clés
//!   `RoomList.CustomSectionData` et `RoomList.OrderedCustomSections`. Elle
//!   contient aussi les autres réglages d'Element : seules ces deux clés
//!   changent.
//!
//! Référence : element-web, `apps/web/src/stores/room-list-v3/section.ts`.

use anyhow::{Result, anyhow};
use serde_json::{Map, Value, json};

use crate::model::Section;

/// Donnée de compte des réglages d'Element.
pub const SETTINGS_EVENT: &str = "im.vector.web.settings";
const DATA_KEY: &str = "RoomList.CustomSectionData";
const ORDER_KEY: &str = "RoomList.OrderedCustomSections";

/// Début de l'étiquette d'une section.
const TAG_PREFIX: &str = "element.io.section.";

/// Noms d'Element pour les sections « Salons » et « Personnes » dans l'ordre
/// enregistré, et leurs équivalents dans Causerie : « Canaux » et « Messages
/// directs ».
const CHATS: &str = "chats";
const PEOPLE: &str = "im.vector.fake.direct";
const CHANNELS: &str = "channels";
const DIRECTS: &str = "dms";

/// Accueil d'Element : l'espace noté pour une section créée hors de tout espace.
const HOME_SPACE: &str = "home-space";

/// Contenu de `im.vector.web.settings`.
pub type Settings = Map<String, Value>;

pub fn is_section_tag(tag: &str) -> bool {
    tag.len() > TAG_PREFIX.len() && tag.starts_with(TAG_PREFIX)
}

/// Sections et ordre, tels qu'Element les affiche.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// Sections personnelles, dans l'ordre.
    pub sections: Vec<Section>,
    /// Ordre des sections qu'on peut déplacer, avec les identifiants de
    /// Causerie : sections personnelles, `channels` et `dms`.
    pub order: Vec<String>,
}

impl Layout {
    pub fn read(settings: &Settings) -> Self {
        let data = settings.get(DATA_KEY).and_then(Value::as_object);
        let stored = settings.get(ORDER_KEY).and_then(Value::as_array);
        let mut layout = Layout::default();
        for entry in stored.into_iter().flatten().filter_map(Value::as_str) {
            let id = match entry {
                CHATS => CHANNELS,
                PEOPLE => DIRECTS,
                tag => tag,
            };
            if layout.order.iter().any(|known| known == id) {
                continue;
            }
            if id != CHANNELS && id != DIRECTS {
                // Comme Element : une section sans nom valide n'existe pas.
                let Some(section) = data.and_then(|data| section_from(data, id)) else { continue };
                layout.sections.push(section);
            }
            layout.order.push(id.to_owned());
        }
        if layout.order.is_empty() {
            // Rien d'enregistré : l'ordre habituel de Causerie. Element, lui, met
            // les personnes en tête ; dès qu'un ordre est enregistré, les deux
            // suivent le même.
            layout.order = vec![CHANNELS.to_owned(), DIRECTS.to_owned()];
        } else {
            // Comme Element : « Canaux » à la fin et « Messages directs » en tête
            // s'ils manquent.
            if !layout.order.iter().any(|id| id == CHANNELS) {
                layout.order.push(CHANNELS.to_owned());
            }
            if !layout.order.iter().any(|id| id == DIRECTS) {
                layout.order.insert(0, DIRECTS.to_owned());
            }
        }
        layout
    }

    /// Section d'un salon : la première, dans l'ordre, dont il porte l'étiquette.
    pub fn section_of(&self, has_tag: impl Fn(&str) -> bool) -> Option<String> {
        self.sections.iter().find(|section| has_tag(&section.id)).map(|section| section.id.clone())
    }
}

fn section_from(data: &Map<String, Value>, tag: &str) -> Option<Section> {
    if !is_section_tag(tag) {
        return None;
    }
    let entry = data.get(tag)?.as_object()?;
    if entry.get("tag")?.as_str()? != tag {
        return None;
    }
    let name = entry.get("name")?.as_str()?.to_owned();
    // Un espace Tchap commence par « ! » ; le reste (accueil d'Element…) vaut
    // hors espace.
    let space_id = entry.get("spaceId").and_then(Value::as_str).filter(|id| id.starts_with('!')).map(str::to_owned);
    Some(Section { id: tag.to_owned(), name, space_id })
}

/// Écrit l'ordre, donné avec les identifiants de Causerie, au format d'Element.
fn store_order(settings: &mut Settings, order: &[String]) {
    let stored = order
        .iter()
        .map(|id| {
            Value::from(match id.as_str() {
                CHANNELS => CHATS,
                DIRECTS => PEOPLE,
                tag => tag,
            })
        })
        .collect();
    settings.insert(ORDER_KEY.to_owned(), Value::Array(stored));
}

fn data_mut(settings: &mut Settings) -> &mut Map<String, Value> {
    let entry = settings.entry(DATA_KEY).or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    entry.as_object_mut().expect("objet créé juste avant")
}

/// Nouvelle section, juste au-dessus de « Canaux » comme dans Element.
/// `space_id` : équipe où elle est créée (`None` : hors espace).
pub fn add(settings: &Settings, tag: &str, name: &str, space_id: Option<&str>) -> Settings {
    let mut order = Layout::read(settings).order;
    let at = order.iter().position(|id| id == CHANNELS).unwrap_or(order.len());
    order.insert(at, tag.to_owned());
    let mut next = settings.clone();
    let space_id = space_id.unwrap_or(HOME_SPACE);
    data_mut(&mut next).insert(tag.to_owned(), json!({ "tag": tag, "name": name, "spaceId": space_id }));
    store_order(&mut next, &order);
    next
}

pub fn rename(settings: &Settings, tag: &str, name: &str) -> Result<Settings> {
    let mut next = settings.clone();
    let entry = data_mut(&mut next)
        .get_mut(tag)
        .and_then(Value::as_object_mut)
        .ok_or_else(|| anyhow!("Cette section n’existe plus."))?;
    entry.insert("name".to_owned(), Value::from(name));
    Ok(next)
}

/// Section supprimée. Comme avec Element, ses salons gardent l'étiquette, qui
/// ne les range plus nulle part : ils retournent dans Canaux.
pub fn remove(settings: &Settings, tag: &str) -> Settings {
    let order: Vec<String> = Layout::read(settings).order.into_iter().filter(|id| id != tag).collect();
    let mut next = settings.clone();
    data_mut(&mut next).remove(tag);
    store_order(&mut next, &order);
    next
}

/// Nouvel ordre. Ce qu'il ne cite pas garde son ordre, à la fin ; ce qui
/// n'existe pas est ignoré.
pub fn reorder(settings: &Settings, wanted: &[String]) -> Settings {
    let current = Layout::read(settings).order;
    let mut order: Vec<String> = Vec::with_capacity(current.len());
    for id in wanted.iter().chain(current.iter()) {
        if current.contains(id) && !order.contains(id) {
            order.push(id.clone());
        }
    }
    let mut next = settings.clone();
    store_order(&mut next, &order);
    next
}

/// Étiquette d'une nouvelle section : préfixe d'Element et UUID aléatoire
/// (version 4), comme `crypto.randomUUID()` chez Element.
pub fn new_tag() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow!("aléa indisponible : {e}"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{TAG_PREFIX}{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "element.io.section.aaaa";
    const B: &str = "element.io.section.bbbb";

    fn settings(value: Value) -> Settings {
        value.as_object().cloned().unwrap()
    }

    fn element_settings() -> Settings {
        settings(json!({
            "theme": "dark",
            DATA_KEY: {
                A: { "tag": A, "name": "Projets", "spaceId": "!espace:agent.social.tchap.gouv.fr" },
                B: { "tag": B, "name": "Veille", "spaceId": "home-space" },
            },
            ORDER_KEY: [PEOPLE, A, CHATS, B],
        }))
    }

    fn ids(order: &[&str]) -> Vec<String> {
        order.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn nothing_stored_keeps_the_causerie_order() {
        let layout = Layout::read(&Settings::new());
        assert!(layout.sections.is_empty());
        assert_eq!(layout.order, ids(&[CHANNELS, DIRECTS]));
    }

    #[test]
    fn reads_the_sections_of_element() {
        let layout = Layout::read(&element_settings());
        assert_eq!(layout.order, ids(&[DIRECTS, A, CHANNELS, B]));
        assert_eq!(
            layout.sections,
            vec![
                Section {
                    id: A.into(),
                    name: "Projets".into(),
                    space_id: Some("!espace:agent.social.tchap.gouv.fr".into())
                },
                Section { id: B.into(), name: "Veille".into(), space_id: None },
            ]
        );
    }

    #[test]
    fn ignores_what_element_would_not_show() {
        let layout = Layout::read(&settings(json!({
            DATA_KEY: {
                A: { "tag": A, "name": "Projets" },
                B: { "tag": "element.io.section.autre", "name": "Mal rangée" },
            },
            ORDER_KEY: [A, A, B, "element.io.section.inconnue", "m.favourite", 42],
        })));
        assert_eq!(layout.sections.len(), 1);
        // « Canaux » ajouté à la fin, « Messages directs » en tête, comme Element.
        assert_eq!(layout.order, ids(&[DIRECTS, A, CHANNELS]));
    }

    #[test]
    fn a_new_section_goes_above_channels_and_keeps_other_settings() {
        let first = add(&settings(json!({ "theme": "dark" })), A, "Projets", None);
        assert_eq!(first["theme"], "dark");
        assert_eq!(first[ORDER_KEY], json!([A, CHATS, PEOPLE]));
        assert_eq!(first[DATA_KEY][A], json!({ "tag": A, "name": "Projets", "spaceId": "home-space" }));

        let second = add(&element_settings(), "element.io.section.cccc", "Agents", Some("!equipe:serveur"));
        assert_eq!(second[ORDER_KEY], json!([PEOPLE, A, "element.io.section.cccc", CHATS, B]));
        assert_eq!(second[DATA_KEY][A]["name"], "Projets");
    }

    #[test]
    fn renames_removes_and_reorders() {
        let renamed = rename(&element_settings(), A, "Chantiers").unwrap();
        assert_eq!(renamed[DATA_KEY][A]["name"], "Chantiers");
        assert_eq!(renamed[DATA_KEY][A]["spaceId"], "!espace:agent.social.tchap.gouv.fr");
        assert!(rename(&element_settings(), "element.io.section.inconnue", "X").is_err());

        let removed = remove(&element_settings(), A);
        assert_eq!(removed[ORDER_KEY], json!([PEOPLE, CHATS, B]));
        assert!(removed[DATA_KEY].get(A).is_none());

        // Ce qui n'est pas cité garde son ordre, à la fin ; l'inconnu est ignoré.
        let moved = reorder(&element_settings(), &ids(&[B, "inconnue", CHANNELS]));
        assert_eq!(moved[ORDER_KEY], json!([B, CHATS, PEOPLE, A]));
        assert_eq!(moved["theme"], "dark");
    }

    #[test]
    fn a_room_belongs_to_the_first_section_in_order() {
        let layout = Layout::read(&element_settings());
        assert_eq!(layout.section_of(|tag| tag == B || tag == A), Some(A.to_owned()));
        assert_eq!(layout.section_of(|tag| tag == "element.io.section.supprimee"), None);
    }

    #[test]
    fn new_tags_look_like_element_ones() {
        let tag = new_tag().unwrap();
        let uuid = tag.strip_prefix(TAG_PREFIX).unwrap();
        assert_eq!(uuid.len(), 36);
        assert_eq!(&uuid[14..15], "4");
        assert!("89ab".contains(&uuid[19..20]));
        assert_ne!(new_tag().unwrap(), tag);
    }
}
