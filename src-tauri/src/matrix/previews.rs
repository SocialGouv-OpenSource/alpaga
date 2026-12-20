//! Aperçus de liens joints par l'expéditeur (#16) : MSC4095, que Beeper et
//! d'autres clients écrivent dans le contenu du message, sous
//! `com.beeper.linkpreviews`. Le destinataire les affiche sans contacter le
//! site : titre, description et adresse, et la vignette, que le moteur ne
//! sert qu'après le feu vert de l'antivirus de Tchap (`antivirus.rs`).
//!
//! Le contenu vient d'un autre client, peut-être malveillant : un aperçu ne
//! vaut que pour un lien `http(s)` écrit dans le corps du message (sinon il
//! pourrait habiller une adresse que le message ne montre pas), ses textes sont
//! bornés, et trois aperçus au plus sont gardés.

use matrix_sdk::ruma::{OwnedMxcUri, events::room::EncryptedFile};
use serde_json::Value;

use super::MediaSource;
use crate::model::LinkPreview;

/// Champ du contenu du message (préfixe instable de MSC4095).
const FIELD: &str = "com.beeper.linkpreviews";
/// Aperçus gardés par message.
const MAX_PREVIEWS: usize = 3;
/// Longueurs gardées, en caractères.
const MAX_URL: usize = 2048;
const MAX_TITLE: usize = 200;
const MAX_DESCRIPTION: usize = 400;

/// Aperçus d'un message, d'après son contenu (`content`) et son corps.
pub(super) fn link_previews(content: &Value, body: &str) -> Vec<LinkPreview> {
    found(content, body).into_iter().map(|(preview, _)| preview).collect()
}

/// Vignettes des aperçus, dans l'ordre de `link_previews` : la `n`-ième sert
/// l'aperçu `n`, s'il en a une.
pub(super) fn preview_images(content: &Value, body: &str) -> Vec<Option<MediaSource>> {
    found(content, body).into_iter().map(|(_, image)| image).collect()
}

/// La vignette d'un aperçu : chiffrée (`beeper:image:encryption`, comme une
/// pièce jointe d'un salon chiffré), sinon en clair (`og:image`, `mxc://`).
fn image(item: &Value) -> Option<MediaSource> {
    if let Some(file) = item.get("beeper:image:encryption")
        && let Ok(file) = serde_json::from_value::<EncryptedFile>(file.clone())
    {
        return Some(MediaSource::Encrypted(Box::new(file)));
    }
    let uri = OwnedMxcUri::from(item.get("og:image")?.as_str()?);
    uri.validate().is_ok().then_some(MediaSource::Plain(uri))
}

/// Aperçu préparé par la zone de saisie (#16, lot 4), à joindre au message.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingPreview {
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
}

/// Le champ MSC4095 du contenu à envoyer : seuls les aperçus d'un lien web
/// écrit dans le message, aux textes bornés comme à la réception ; rien s'il
/// n'en reste aucun.
pub(super) fn outgoing(previews: &[OutgoingPreview], body: &str) -> Option<serde_json::Map<String, Value>> {
    let list: Vec<Value> = previews
        .iter()
        .filter(|p| (p.url.starts_with("https://") || p.url.starts_with("http://")) && p.url.len() <= MAX_URL)
        .filter(|p| body.contains(p.url.as_str()))
        .filter_map(|p| {
            let title = p.title.as_deref().and_then(|t| line(t, MAX_TITLE));
            let description = p.description.as_deref().and_then(|d| line(d, MAX_DESCRIPTION));
            if title.is_none() && description.is_none() {
                return None;
            }
            let mut item = serde_json::Map::new();
            item.insert("matched_url".into(), Value::from(p.url.clone()));
            if let Some(title) = title {
                item.insert("og:title".into(), Value::from(title));
            }
            if let Some(description) = description {
                item.insert("og:description".into(), Value::from(description));
            }
            Some(Value::Object(item))
        })
        .take(MAX_PREVIEWS)
        .collect();
    if list.is_empty() {
        return None;
    }
    let mut extra = serde_json::Map::new();
    extra.insert(FIELD.into(), Value::Array(list));
    Some(extra)
}

fn found(content: &Value, body: &str) -> Vec<(LinkPreview, Option<MediaSource>)> {
    let Some(list) = content.get(FIELD).and_then(Value::as_array) else { return Vec::new() };
    let mut previews: Vec<(LinkPreview, Option<MediaSource>)> = Vec::new();
    for item in list {
        let Some(url) = item.get("matched_url").and_then(Value::as_str).map(str::trim) else { continue };
        let web = url.starts_with("https://") || url.starts_with("http://");
        if !web || url.len() > MAX_URL || !body.contains(url) || previews.iter().any(|(p, _)| p.url == url) {
            continue;
        }
        let title = text(item, "og:title", MAX_TITLE);
        let description = text(item, "og:description", MAX_DESCRIPTION);
        if title.is_none() && description.is_none() {
            continue;
        }
        let image = image(item);
        previews.push((LinkPreview { url: url.to_owned(), title, description, image: image.is_some() }, image));
        if previews.len() == MAX_PREVIEWS {
            break;
        }
    }
    previews
}

/// Un texte de l'aperçu : une seule ligne, sans caractères de contrôle, coupé
/// à `max` caractères ; rien s'il est vide.
fn text(item: &Value, key: &str, max: usize) -> Option<String> {
    line(item.get(key)?.as_str()?, max)
}

/// Une seule ligne, sans caractères de contrôle, coupée à `max` caractères ;
/// rien si elle est vide.
fn line(raw: &str, max: usize) -> Option<String> {
    let clean: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if clean.is_empty() {
        return None;
    }
    let mut cut: String = clean.chars().take(max).collect();
    if cut.len() < clean.len() {
        cut.push('…');
    }
    Some(cut)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const BODY: &str = "Le compte rendu : https://docs.exemple.fr/cr-jeudi et la suite.";

    fn preview(url: &str, title: &str) -> Value {
        json!({ "matched_url": url, "og:title": title, "og:description": "Réunion d'équipe", "og:image": "mxc://exemple.fr/x" })
    }

    #[test]
    fn un_apercu_pour_un_lien_du_message() {
        let content = json!({ FIELD: [preview("https://docs.exemple.fr/cr-jeudi", "Compte rendu de jeudi")] });
        assert_eq!(
            link_previews(&content, BODY),
            vec![LinkPreview {
                url: "https://docs.exemple.fr/cr-jeudi".into(),
                title: Some("Compte rendu de jeudi".into()),
                description: Some("Réunion d'équipe".into()),
                image: true,
            }]
        );
    }

    #[test]
    fn la_vignette_en_clair_ou_chiffree() {
        let plain = json!({ FIELD: [preview("https://docs.exemple.fr/cr-jeudi", "CR")] });
        assert!(matches!(preview_images(&plain, BODY).as_slice(), [Some(MediaSource::Plain(_))]));
        let mut encrypted = preview("https://docs.exemple.fr/cr-jeudi", "CR");
        encrypted["og:image"] = Value::Null;
        encrypted["beeper:image:encryption"] = json!({
            "url": "mxc://exemple.fr/chiffre", "v": "v2",
            "key": { "kty": "oct", "key_ops": ["encrypt", "decrypt"], "alg": "A256CTR", "k": "qcHVMSgYg-71CauWBezXI5qkaRb0LuIy-Wx5kIaHMIA", "ext": true },
            "iv": "X85+XgHN+HEAAAAAAAAAAA",
            "hashes": { "sha256": "5qG4fFnbbVdlAB1Q72JDKwCagV6Dbkx9uGd4zSE0Bko" },
        });
        let content = json!({ FIELD: [encrypted] });
        assert!(matches!(preview_images(&content, BODY).as_slice(), [Some(MediaSource::Encrypted(_))]));
        // Une adresse qui n'est pas un média Matrix : pas de vignette, l'aperçu reste.
        let mut odd = preview("https://docs.exemple.fr/cr-jeudi", "CR");
        odd["og:image"] = json!("https://pisteur.exemple/pixel.png");
        let content = json!({ FIELD: [odd] });
        assert!(matches!(preview_images(&content, BODY).as_slice(), [None]));
        assert!(!link_previews(&content, BODY)[0].image);
    }

    #[test]
    fn rien_pour_un_lien_absent_du_message_ou_qui_n_est_pas_web() {
        let content = json!({ FIELD: [
            preview("https://ailleurs.exemple/piege", "Page trompeuse"),
            preview("javascript:alert(1)", "Script"),
            { "matched_url": "https://docs.exemple.fr/cr-jeudi" },
        ] });
        assert!(link_previews(&content, BODY).is_empty());
        assert!(link_previews(&json!({}), BODY).is_empty());
        assert!(link_previews(&json!({ FIELD: "pas une liste" }), BODY).is_empty());
    }

    #[test]
    fn textes_sur_une_ligne_et_bornes() {
        let long = "x".repeat(MAX_TITLE + 50);
        let content = json!({ FIELD: [{ "matched_url": "https://docs.exemple.fr/cr-jeudi", "og:title": format!("Titre\n\tsur\u{7}deux lignes {long}") }] });
        let title = link_previews(&content, BODY).remove(0).title.unwrap();
        assert!(title.starts_with("Titre sur deux lignes x"), "{title}");
        assert_eq!(title.chars().count(), MAX_TITLE + 1, "coupé, avec « … »");
    }

    #[test]
    fn apercus_envoyes_relus_comme_a_la_reception() {
        let previews = [
            OutgoingPreview {
                url: "https://docs.exemple.fr/cr-jeudi".into(),
                title: Some("Compte rendu\nde jeudi".into()),
                description: None,
            },
            OutgoingPreview {
                url: "https://ailleurs.exemple/".into(),
                title: Some("Absent du message".into()),
                description: None,
            },
        ];
        let content = Value::Object(outgoing(&previews, BODY).expect("un aperçu"));
        assert_eq!(
            link_previews(&content, BODY),
            vec![LinkPreview {
                url: "https://docs.exemple.fr/cr-jeudi".into(),
                title: Some("Compte rendu de jeudi".into()),
                description: None,
                image: false,
            }]
        );
        assert!(outgoing(&previews[1..], BODY).is_none());
    }

    #[test]
    fn trois_apercus_au_plus_sans_doublon() {
        let body = "https://a.fr https://b.fr https://c.fr https://d.fr";
        let content = json!({ FIELD: [
            preview("https://a.fr", "A"), preview("https://a.fr", "A bis"),
            preview("https://b.fr", "B"), preview("https://c.fr", "C"), preview("https://d.fr", "D"),
        ] });
        let urls: Vec<_> = link_previews(&content, body).into_iter().map(|p| p.url).collect();
        assert_eq!(urls, ["https://a.fr", "https://b.fr", "https://c.fr"]);
    }
}
