//! Les personnes citées d'un message qu'on modifie (#932).
//!
//! Dans la saisie, une mention est « @Prénom Nom ». Le message d'origine, lui,
//! la porte en lien `matrix.to` dans son HTML : sans ces liens, modifier une
//! faute de frappe retirerait les mentions. Comme le bureau
//! (`src/lib/mentions.ts`, `editableMentions` et `withMentions`).

use serde::{Deserialize, Serialize};

/// Une personne citée : « @Nom » dans le texte, et son identifiant.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Citee {
    pub label: String,
    pub user_id: String,
}

const LIEN: &str = "https://matrix.to/#/";

/// Le texte à modifier et ses personnes citées, d'après le HTML du message.
/// Element écrit « Nom » sans « @ » : il est ajouté.
pub fn reprendre(corps: &str, html: Option<&str>) -> (String, Vec<Citee>) {
    let mut texte = corps.to_owned();
    let mut citees = Vec::new();
    let mut depuis = 0;
    let mut reste = html.unwrap_or_default();
    while let Some(debut) = reste.find("<a ") {
        reste = &reste[debut..];
        let Some(fin) = reste.find("</a>") else { break };
        let lien = &reste[..fin];
        reste = &reste[fin + "</a>".len()..];
        let Some((user_id, nom)) = personne(lien) else { continue };
        let label = format!("@{nom}");
        // Le premier après la mention précédente.
        let place = if let Some(i) = texte[depuis..].find(&label) {
            depuis + i
        } else if let Some(i) = texte[depuis..].find(&nom) {
            texte.insert(depuis + i, '@');
            depuis + i
        } else {
            continue;
        };
        depuis = place + label.len();
        citees.push(Citee { label, user_id });
    }
    (texte, citees)
}

/// `<a href="https://matrix.to/#/@qui:serveur">Nom` → l'identifiant et le nom.
fn personne(lien: &str) -> Option<(String, String)> {
    let (balise, contenu) = lien.split_once('>')?;
    let href = balise.split_once("href=\"")?.1.split('"').next()?;
    let cible = href.strip_prefix(LIEN)?.split(['/', '?']).next()?;
    let user_id = decoder(cible);
    if !user_id.starts_with('@') || !user_id.contains(':') {
        return None;
    }
    let mut nom = String::new();
    let mut dans_une_balise = false;
    for c in contenu.chars() {
        match c {
            '<' => dans_une_balise = true,
            '>' if dans_une_balise => dans_une_balise = false,
            c if !dans_une_balise => nom.push(c),
            _ => {}
        }
    }
    let nom = nom
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", "\u{a0}")
        .replace("&amp;", "&");
    let nom = nom.trim().trim_start_matches('@').to_owned();
    (!nom.is_empty()).then_some((user_id, nom))
}

/// `%40qui%3Aserveur` → `@qui:serveur`.
fn decoder(texte: &str) -> String {
    let octets = texte.as_bytes();
    let mut sortie = Vec::with_capacity(octets.len());
    let mut i = 0;
    while i < octets.len() {
        let code = (octets[i] == b'%').then(|| texte.get(i + 1..i + 3)).flatten();
        if let Some(octet) = code.and_then(|c| u8::from_str_radix(c, 16).ok()) {
            sortie.push(octet);
            i += 3;
        } else {
            sortie.push(octets[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&sortie).into_owned()
}

/// Ce que le moteur attend à l'envoi : le Markdown, où chaque personne encore
/// citée est un lien, et ses mentions (`OutgoingMentions`), absentes si plus
/// personne n'est cité. Le code entre accents graves n'est pas touché.
pub fn rendre(texte: &str, citees: &[Citee]) -> (String, Option<serde_json::Value>) {
    // Le nom le plus long d'abord : « @Camille Martin » avant « @Camille ».
    let mut citees: Vec<&Citee> = citees.iter().collect();
    citees.sort_by_key(|c| std::cmp::Reverse(c.label.len()));
    let mut markdown = String::with_capacity(texte.len());
    let mut presentes: Vec<&str> = Vec::new();
    let mut dans_du_code = false;
    let mut avant: Option<char> = None;
    let mut reste = texte;
    while let Some(c) = reste.chars().next() {
        if c == '`' {
            dans_du_code = !dans_du_code;
        }
        let libre = c == '@' && !dans_du_code && !avant.is_some_and(char::is_alphanumeric);
        let citee = citees.iter().find(|p| {
            libre
                && reste
                    .strip_prefix(p.label.as_str())
                    .is_some_and(|suite| !suite.starts_with(|c: char| c.is_alphanumeric()))
        });
        if let Some(p) = citee {
            markdown.push_str(&format!("[{}](<{LIEN}{}>)", echapper(&p.label[1..]), p.user_id.replace('/', "%2F")));
            if !presentes.contains(&p.user_id.as_str()) {
                presentes.push(&p.user_id);
            }
            avant = p.label.chars().last();
            reste = &reste[p.label.len()..];
        } else {
            markdown.push(c);
            avant = Some(c);
            reste = &reste[c.len_utf8()..];
        }
    }
    if presentes.is_empty() {
        return (texte.to_owned(), None);
    }
    let mentions = serde_json::json!({ "plain": texte, "userIds": presentes, "room": false });
    (markdown, Some(mentions))
}

/// Un nom dans le texte d'un lien Markdown.
fn echapper(nom: &str) -> String {
    let mut sortie = String::with_capacity(nom.len());
    for c in nom.chars() {
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>') {
            sortie.push('\\');
        }
        sortie.push(c);
    }
    sortie
}

#[cfg(test)]
mod tests {
    use super::*;

    fn citee(label: &str, user_id: &str) -> Citee {
        Citee { label: label.into(), user_id: user_id.into() }
    }

    #[test]
    fn mentions_reprises_du_html() {
        // Alpaga : « @Nom » dans le texte.
        let html = r#"<a href="https://matrix.to/#/@camille:serveur">Camille D'Arc</a> peux-tu relire ?"#;
        let (texte, citees) = reprendre("@Camille D'Arc peux-tu relire ?", Some(html));
        assert_eq!(texte, "@Camille D'Arc peux-tu relire ?");
        assert_eq!(citees, [citee("@Camille D'Arc", "@camille:serveur")]);
        // Element : « Nom » seul, lien encodé ; un lien ordinaire n'est pas une mention.
        let html = r#"Voir <a href="https://exemple.fr">Alix</a> et <a href="https://matrix.to/#/%40alix%3Aserveur">Alix &amp; co</a>"#;
        let (texte, citees) = reprendre("Voir Alix et Alix & co", Some(html));
        assert_eq!(texte, "Voir Alix et @Alix & co");
        assert_eq!(citees, [citee("@Alix & co", "@alix:serveur")]);
        assert_eq!(reprendre("Bonjour", None), ("Bonjour".into(), vec![]));
        // Du HTML coupé ne bloque pas.
        assert_eq!(reprendre("a", Some("<a href=")).1, []);
    }

    #[test]
    fn mentions_rendues_au_moteur() {
        let citees = [citee("@Camille", "@camille:serveur"), citee("@Camille Martin", "@martin:serveur")];
        let (markdown, mentions) = rendre("@Camille Martin et @Camille, `@Camille` x@Camille @Camillette", &citees);
        assert_eq!(
            markdown,
            "[Camille Martin](<https://matrix.to/#/@martin:serveur>) et [Camille](<https://matrix.to/#/@camille:serveur>), `@Camille` x@Camille @Camillette"
        );
        let mentions = mentions.unwrap();
        assert_eq!(mentions["userIds"], serde_json::json!(["@martin:serveur", "@camille:serveur"]));
        assert_eq!(mentions["plain"], "@Camille Martin et @Camille, `@Camille` x@Camille @Camillette");
        // Plus personne de cité : un texte ordinaire.
        assert_eq!(rendre("Bonjour", &citees), ("Bonjour".into(), None));
    }
}
