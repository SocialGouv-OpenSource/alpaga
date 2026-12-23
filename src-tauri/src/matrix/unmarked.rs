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

/// Balises lues au plus, ouvrantes et fermantes : un extrait de 200 caractères
/// n'en demande jamais autant. Au-delà, le texte brut du message sert.
const MAX_TAGS: usize = 2_000;

/// Tient la place de « < » pendant la lecture du Markdown : « <nom> » passerait
/// sinon pour une balise, et disparaîtrait. Unicode réserve ce caractère à
/// l'usage interne des programmes : aucun message ne le porte.
const LESS_THAN: char = '\u{FDD0}';

/// Texte d'un message sans ses marques : celui de son HTML ou, sans HTML, de
/// son Markdown, que la page lit aussi.
pub(crate) fn unmarked(msgtype: &MessageType) -> String {
    let formatted = match msgtype {
        MessageType::Text(text) => text.formatted.as_ref(),
        MessageType::Notice(notice) => notice.formatted.as_ref(),
        MessageType::Emote(emote) => emote.formatted.as_ref(),
        _ => None,
    };
    let body: String = strip_reply_fallback(msgtype.body()).chars().take(UNMARKED_CHARS).collect();
    let text = match formatted.and_then(html_body) {
        Some(html) => text_of(&html),
        None => FormattedBody::markdown(body.replace('<', &LESS_THAN.to_string()))
            .map(|html| text_of(&html.body).replace(LESS_THAN, "<"))
            .unwrap_or_default(),
    };
    if text.trim().is_empty() { body } else { text }
}

/// Le texte d'un HTML reçu, vide s'il a trop de balises. Un message fait de
/// balises imbriquées par milliers déborderait la pile, ce qui fermerait
/// l'app. Deux limites, car une notification part du message brut, que le SDK
/// n'a pas filtré :
///
/// - `MAX_TAGS` avant la lecture : l'arbre se libère lui-même niveau par
///   niveau, filtré ou non ;
/// - 100 niveaux, la limite de Matrix, avant `push_text`, qui s'appelle à
///   chaque niveau.
fn text_of(html: &str) -> String {
    if html.matches('<').count() > MAX_TAGS {
        return String::new();
    }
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

    /// Le texte montré, sur une ligne.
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

    /// Un message fait de milliers de balises imbriquées ne ferme pas l'app,
    /// même sur un fil à petite pile (512 Kio, contre 2 Mio d'ordinaire).
    #[test]
    fn balises_trop_imbriquees() {
        let read = || {
            let nested = |tag: &str, levels: usize| format!("début {}fond", tag.repeat(levels));
            assert_eq!(html("x", &nested("<b>", 50)), "début fond");
            // Au-delà de 100 niveaux : ignoré.
            assert_eq!(html("x", &nested("<b>", 150)), "début");
            // Au-delà de `MAX_TAGS` : le texte brut. 21 000 : un message de 64 Kio.
            for (tag, levels) in [("<b>", 21_000), ("<ul><li>", 8_000), ("<div>", 13_000)] {
                assert_eq!(html("texte brut", &nested(tag, levels)), "texte brut", "{tag}");
            }
            // En Markdown aussi.
            let quotes = format!("{}fond", "> ".repeat(900));
            assert_eq!(shown(TextMessageEventContent::plain(quotes.clone())), quotes);
        };
        std::thread::Builder::new().stack_size(512 << 10).spawn(read).unwrap().join().unwrap();
    }
}
