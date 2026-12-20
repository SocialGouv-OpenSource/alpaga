//! Aperçus de liens joints par l'expéditeur (#16) : MSC4095, que Beeper et
//! d'autres clients écrivent dans le contenu du message, sous
//! `com.beeper.linkpreviews`. Le destinataire les affiche sans contacter le
//! site. Ici, la lecture seulement : titre, description et adresse ; la
//! vignette viendra après, derrière l'antivirus de Tchap.
//!
//! Le contenu vient d'un autre client, peut-être malveillant : un aperçu ne
//! vaut que pour un lien `http(s)` écrit dans le corps du message (sinon il
//! pourrait habiller une adresse que le message ne montre pas), ses textes sont
//! bornés, et trois aperçus au plus sont gardés.

use serde_json::Value;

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
    let Some(list) = content.get(FIELD).and_then(Value::as_array) else { return Vec::new() };
    let mut previews: Vec<LinkPreview> = Vec::new();
    for item in list {
        let Some(url) = item.get("matched_url").and_then(Value::as_str).map(str::trim) else { continue };
        let web = url.starts_with("https://") || url.starts_with("http://");
        if !web || url.len() > MAX_URL || !body.contains(url) || previews.iter().any(|p| p.url == url) {
            continue;
        }
        let title = text(item, "og:title", MAX_TITLE);
        let description = text(item, "og:description", MAX_DESCRIPTION);
        if title.is_none() && description.is_none() {
            continue;
        }
        previews.push(LinkPreview { url: url.to_owned(), title, description });
        if previews.len() == MAX_PREVIEWS {
            break;
        }
    }
    previews
}

/// Un texte de l'aperçu : une seule ligne, sans caractères de contrôle, coupé
/// à `max` caractères ; rien s'il est vide.
fn text(item: &Value, key: &str, max: usize) -> Option<String> {
    let raw = item.get(key)?.as_str()?;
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
            }]
        );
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
