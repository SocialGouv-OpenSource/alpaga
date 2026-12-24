//! Les personnes citées d'un message : écrit (#1118), ou modifié (#932).
//!
//! Dans la saisie, une mention est « @Prénom Nom ». Le message d'origine, lui,
//! la porte en lien `matrix.to` dans son HTML : sans ces liens, modifier une
//! faute de frappe retirerait les mentions. Comme le bureau
//! (`src/lib/mentions.ts`, `editableMentions` et `withMentions`).

use std::ops::Range;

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

/// Le texte hors du code, entre accents graves ou en bloc : une mention n'y est
/// que du texte.
fn hors_du_code(texte: &str) -> Vec<Range<usize>> {
    let mut parties = Vec::new();
    let (mut debut, mut ici) = (0, 0);
    while let Some(ouvre) = texte[ici..].find('`').map(|i| ici + i) {
        let suite = &texte[ouvre..];
        let longueur = if let Some(bloc) = suite.strip_prefix("```") {
            bloc.find("```").map_or(suite.len(), |i| i + 6)
        } else {
            match suite[1..].find(['`', '\n']) {
                Some(i) if suite[1 + i..].starts_with('`') => i + 2,
                // Un accent grave seul n'ouvre pas de code.
                _ => {
                    ici = ouvre + 1;
                    continue;
                }
            }
        };
        parties.push(debut..ouvre);
        ici = ouvre + longueur;
        debut = ici;
    }
    parties.push(debut..texte.len());
    parties
}

/// Les mentions du texte, dans l'ordre : leur place, et la personne ; aucune
/// pour `@room`. Une mention est un mot entier, hors du code.
fn reperer<'a>(texte: &str, citees: &'a [Citee]) -> Vec<(Range<usize>, Option<&'a Citee>)> {
    // Le nom le plus long d'abord : « @Camille Martin » avant « @Camille ». Du
    // même nom, la dernière choisie.
    let mut par_longueur: Vec<&Citee> = citees.iter().rev().collect();
    par_longueur.sort_by_key(|c| std::cmp::Reverse(c.label.len()));
    let mut trouvees = Vec::new();
    for partie in hors_du_code(texte) {
        let mut ici = partie.start;
        while let Some(debut) = texte[ici..partie.end].find('@').map(|i| ici + i) {
            ici = debut + 1;
            if texte[partie.start..debut].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '@')) {
                continue;
            }
            let reste = &texte[debut..partie.end];
            let entier = |longueur: usize| {
                !reste[longueur..].starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-'))
            };
            let citee = par_longueur.iter().find(|c| reste.starts_with(&c.label) && entier(c.label.len()));
            let tous = || reste.get(..5).is_some_and(|m| m.eq_ignore_ascii_case("@room")) && entier(5);
            let longueur = match citee {
                Some(c) => c.label.len(),
                None if tous() => 5,
                None => continue,
            };
            ici = debut + longueur;
            trouvees.push((debut..ici, citee.copied()));
        }
    }
    trouvees
}

/// La place des personnes citées, que la saisie montre en couleur.
pub fn places(texte: &str, citees: &[Citee]) -> Vec<Range<usize>> {
    reperer(texte, citees).into_iter().filter(|(_, citee)| citee.is_some()).map(|(place, _)| place).collect()
}

/// Les personnes encore citées dans ce texte.
pub fn presentes(texte: &str, citees: &[Citee]) -> Vec<Citee> {
    let mut presentes: Vec<Citee> = Vec::new();
    for citee in reperer(texte, citees).into_iter().filter_map(|(_, citee)| citee) {
        if !presentes.contains(citee) {
            presentes.push(citee.clone());
        }
    }
    presentes
}

/// Ce que le moteur attend à l'envoi : le Markdown, où chaque personne encore
/// citée est un lien, et ses mentions (`OutgoingMentions`), absentes si
/// personne n'est cité. `@room` prévient tout le canal : le serveur vérifie
/// que l'auteur en a le droit.
pub fn rendre(texte: &str, citees: &[Citee]) -> (String, Option<serde_json::Value>) {
    let mut markdown = String::with_capacity(texte.len());
    let mut presentes: Vec<&str> = Vec::new();
    let mut tous = false;
    let mut fait = 0;
    for (place, citee) in reperer(texte, citees) {
        let Some(p) = citee else {
            tous = true;
            continue;
        };
        markdown.push_str(&texte[fait..place.start]);
        markdown.push_str(&format!("[{}](<{LIEN}{}>)", echapper(&p.label[1..]), p.user_id.replace('/', "%2F")));
        fait = place.end;
        if !presentes.contains(&p.user_id.as_str()) {
            presentes.push(&p.user_id);
        }
    }
    markdown.push_str(&texte[fait..]);
    if presentes.is_empty() && !tous {
        return (markdown, None);
    }
    let mentions = serde_json::json!({ "plain": texte, "userIds": presentes, "room": tous });
    (markdown, Some(mentions))
}

/// Le brouillon en HTML, comme le bureau le garde (`draftHtml`) : chaque
/// personne citée y est un lien, que [`reprendre`] relit. Rien sans mention.
pub fn en_html(texte: &str, citees: &[Citee]) -> Option<String> {
    let neutre = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut html = String::new();
    let mut fait = 0;
    for (place, citee) in reperer(texte, citees) {
        let Some(p) = citee else { continue };
        html.push_str(&neutre(&texte[fait..place.start]));
        html.push_str(&format!("<a href=\"{}\">{}</a>", neutre(&format!("{LIEN}{}", p.user_id)), neutre(&p.label)));
        fait = place.end;
    }
    (fait > 0).then(|| html + neutre(&texte[fait..]).as_str())
}

/// Un nom dans le texte d'un lien Markdown.
fn echapper(nom: &str) -> String {
    let mut sortie = String::with_capacity(nom.len());
    for c in nom.chars() {
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '~' | '|' | '#' | '!' | '&') {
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
        // Un nom plus long n'est pas le sien ; un accent grave seul n'est pas du code.
        assert_eq!(rendre("@Camille-Rose", &citees).1, None);
        assert_eq!(rendre("l`@Camille\n```\n@Camille\n```", &citees).1.unwrap()["userIds"][0], "@camille:serveur");
        assert_eq!(rendre("```\n@Camille", &citees).1, None);
        // Deux personnes du même nom : la dernière choisie.
        let homonymes = [citee("@Alix", "@un:serveur"), citee("@Alix", "@deux:serveur")];
        assert_eq!(rendre("@Alix", &homonymes).1.unwrap()["userIds"], serde_json::json!(["@deux:serveur"]));
        // Tout le canal, sans lien ; pas dans du code ni dans un autre mot.
        let (markdown, mentions) = rendre("@room et @Camille", &citees);
        assert_eq!(markdown, "@room et [Camille](<https://matrix.to/#/@camille:serveur>)");
        assert_eq!(mentions.unwrap()["room"], true);
        assert_eq!(rendre("`@room` @roomba a@room", &[]).1, None);
    }

    /// Un brouillon et ses mentions reviennent de la base tels quels.
    #[test]
    fn mentions_d_un_brouillon() {
        let citees = [citee("@Camille D'Arc & co", "@camille:serveur")];
        let texte = "Voir <ici> @Camille D'Arc & co, puis @room";
        let html = en_html(texte, &citees).unwrap();
        assert_eq!(reprendre(texte, Some(&html)), (texte.to_owned(), citees.to_vec()));
        assert_eq!(en_html("Voir @room", &citees), None);
        assert_eq!(presentes("rien", &citees), []);
        let places = places(texte, &citees);
        assert_eq!(places.iter().map(|p| &texte[p.clone()]).collect::<Vec<_>>(), ["@Camille D'Arc & co"]);
    }
}
