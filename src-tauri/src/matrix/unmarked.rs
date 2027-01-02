//! Le texte d'un message sans ses marques de mise en forme : pour l'extrait
//! d'un message cité (#1130) et pour les notifications (#1145).
//!
//! La page a sa version, pour ce qu'elle abrège elle-même (`quotePreview`,
//! `src/lib/format.ts`). De chaque côté, un essai lit les mêmes exemples,
//! `src/lib/sans-marques.json`.

use matrix_sdk::ruma::{
    events::room::message::{FormattedBody, MessageType},
    html::{Children, Html, SanitizerConfig},
};

use super::{html_body, strip_reply_fallback};

/// Au-delà, le Markdown n'est pas lu : l'extrait n'en montre que le début.
const UNMARKED_CHARS: usize = 2_000;

/// Tient la place de « < » pendant la lecture du Markdown : « <nom> » passerait
/// sinon pour une balise, et disparaîtrait. Unicode réserve ce caractère à
/// l'usage interne des programmes : aucun message ne le porte.
const LESS_THAN: char = '\u{FDD0}';

/// Texte d'un message sans ses marques : celui de son HTML ou, sans HTML, de
/// son Markdown, que la page lit aussi. La citation de repli d'une réponse en
/// tête de son texte brut est ôtée (`strip_reply_fallback`).
pub(crate) fn unmarked(msgtype: &MessageType) -> String {
    let formatted = match msgtype {
        MessageType::Text(text) => text.formatted.as_ref(),
        MessageType::Notice(notice) => notice.formatted.as_ref(),
        MessageType::Emote(emote) => emote.formatted.as_ref(),
        _ => None,
    };
    let body: String = strip_reply_fallback(msgtype.body()).chars().take(UNMARKED_CHARS).collect();
    let Some(html) = formatted.and_then(html_body) else {
        let text = FormattedBody::markdown(body.replace('<', &LESS_THAN.to_string()))
            .map(|html| text_of(&html.body).replace(LESS_THAN, "<"))
            .unwrap_or_default();
        return if text.trim().is_empty() { body } else { text };
    };
    let text = text_of(&html);
    // Rien à montrer du HTML : le texte brut sert, sauf s'il dévoilait un
    // passage masqué par son auteur. Le HTML est cherché en entier : sa lecture
    // a pu s'arrêter avant ce passage.
    let hides = || html.to_ascii_lowercase().contains("data-mx-spoiler");
    if text.trim().is_empty() && !hides() { body } else { text }
}

/// Le texte d'un HTML reçu. Il vient d'un autre compte, et une notification
/// part du message brut, que le SDK n'a pas filtré : la lecture est bornée par
/// `src-tauri/ruma-html`, puis les éléments au-delà de la profondeur permise
/// par Matrix sont retirés.
fn text_of(html: &str) -> String {
    let html = Html::parse(html);
    html.sanitize_with(&SanitizerConfig::compat());
    let mut text = String::new();
    push_text(html.children(), None, &mut text);
    text
}

/// Ajoute le texte de ces éléments. `rank` : le numéro du premier, dans une
/// liste numérotée.
fn push_text(nodes: Children, mut rank: Option<u32>, text: &mut String) {
    for node in nodes {
        if let Some(words) = node.as_text() {
            text.push_str(&words.borrow());
            continue;
        }
        let Some(element) = node.as_element() else { continue };
        let attribute = |name: &str| {
            let attrs = element.attrs.borrow();
            attrs.iter().find(|attr| &*attr.name.local == name).map(|attr| attr.value.to_string())
        };
        match &*element.name.local {
            "mx-reply" => {}
            "br" | "hr" => text.push(' '),
            "img" => text.push_str(&attribute("alt").unwrap_or_default()),
            // Masqué par son auteur : ni la citation ni la notification ne le dévoilent.
            "span" if attribute("data-mx-spoiler").is_some() => text.push_str("Texte masqué"),
            "li" => {
                match &mut rank {
                    Some(n) => {
                        text.push_str(&format!(" {n}. "));
                        *n = n.saturating_add(1);
                    }
                    None => text.push_str(" • "),
                }
                push_text(node.children(), None, text);
            }
            "ol" => {
                let start = attribute("start").and_then(|start| start.parse().ok()).unwrap_or(1);
                push_text(node.children(), Some(start), text);
                text.push(' ');
            }
            "p" | "div" | "ul" | "blockquote" | "pre" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "tr" | "td"
            | "th" => {
                text.push(' ');
                push_text(node.children(), None, text);
                text.push(' ');
            }
            _ => push_text(node.children(), None, text),
        }
    }
}

#[cfg(test)]
mod tests {
    use matrix_sdk::ruma::events::room::message::TextMessageEventContent;

    use super::*;

    /// Le texte montré d'un message, sur une ligne.
    fn shown(text: TextMessageEventContent) -> String {
        unmarked(&MessageType::Text(text)).split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn html(body: &str, html: &str) -> String {
        shown(TextMessageEventContent::html(body, html))
    }

    /// Les exemples communs avec la page (`format.test.ts`), écrits sans HTML
    /// puis avec celui qu'Alpaga y joint.
    #[test]
    fn exemples_communs_avec_la_page() {
        let json: serde_json::Value = serde_json::from_str(include_str!("../../../src/lib/sans-marques.json")).unwrap();
        let examples = json["exemples"].as_array().unwrap();
        assert!(examples.len() > 10);
        for example in examples {
            let (body, expected) = (example[0].as_str().unwrap(), example[1].as_str().unwrap());
            assert_eq!(shown(TextMessageEventContent::plain(body)), expected, "{body}");
            if !body.contains('<') {
                assert_eq!(shown(TextMessageEventContent::markdown(body)), expected, "avec son HTML : {body}");
            }
        }
    }

    /// Un collage mis en forme (#1775) : la page en écrit le Markdown, éprouvé de son côté par
    /// `richPaste.test.ts`, et le moteur en fait le HTML envoyé, avec d'autres règles. Le texte et
    /// les adresses des liens restent ceux du collage.
    #[test]
    fn un_collage_mis_en_forme_s_envoie_tel_quel() {
        let json: serde_json::Value = serde_json::from_str(include_str!("../../../src/lib/collages.json")).unwrap();
        let examples = json["exemples"].as_array().unwrap();
        assert!(examples.len() > 8);
        for example in examples {
            let case = example["cas"].as_str().unwrap();
            let content = TextMessageEventContent::markdown(example["markdown"].as_str().unwrap());
            let html = content.formatted.as_ref().map(|html| html.body.clone()).unwrap_or_default();
            let links: Vec<_> = html.split("href=\"").skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
            let expected: Vec<_> = example["liens"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
            assert_eq!(links, expected, "{case} : {html}");
            assert_eq!(shown(content), example["texte"].as_str().unwrap(), "{case} : {html}");
        }
    }

    #[test]
    fn texte_d_un_html_recu() {
        // Dans un bloc de code, une étoile est une étoile.
        assert_eq!(html("x", "<pre><code>a ** b</code></pre>"), "a ** b");
        assert_eq!(html("x", "<p>un</p><p>deux<br>trois</p>"), "un deux trois");
        assert_eq!(html("x", "Le code : <span data-mx-spoiler=\"\">1234</span>"), "Le code : Texte masqué");
        assert_eq!(html("x", "<mx-reply>avant</mx-reply>après <img alt=\":chat:\" src=\"mxc://a/b\">"), "après :chat:");
        // Un HTML sans texte : le texte brut.
        assert_eq!(html("Bonjour", "<p></p>"), "Bonjour");
    }

    /// Un passage masqué par son auteur ne ressort pas par le texte brut quand
    /// le HTML n'a rien donné : pas lu jusque-là, ou retiré par le filtre.
    #[test]
    fn texte_masque_jamais_devoile() {
        let spoiler = "<span data-mx-spoiler>1234</span>";
        let long = "<br>".repeat(30_000);
        assert_eq!(html("1234", &format!("{long}{spoiler}")), "");
        assert_eq!(html("1234", &format!("Le code : {long}{spoiler}")), "Le code :");
        assert_eq!(html("1234", &format!("{}{}", "<b>".repeat(150), spoiler.to_uppercase())), "");
        assert_eq!(html("1234", &format!("{}{spoiler}", "<br>".repeat(500))), "Texte masqué");
    }
}
