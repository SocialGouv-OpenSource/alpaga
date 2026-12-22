//! Le nettoyage du texte avant l'envoi : ce qui désigne une personne plus
//! précisément que son prénom est remplacé.
//!
//! - un identifiant Matrix (`@partie:serveur`, qui sur Tchap reprend l'adresse
//!   e-mail) devient le prénom de la personne si on la connaît, sinon « une
//!   personne » ;
//! - une adresse e-mail devient « [adresse] » ;
//! - un numéro de téléphone français devient « [téléphone] » ;
//! - le nom complet d'une personne connue de la conversation, dans un sens ou
//!   dans l'autre, ou son nom précédé d'une civilité, devient son prénom.
//!
//! Limite connue, à dire dans l'aperçu : le nom d'une personne que la
//! conversation ne connaît pas (un usager, un tiers) n'est pas reconnu, pas
//! plus qu'un nom de famille écrit seul.

use serde::Serialize;

/// Une personne connue de la conversation.
pub struct Personne<'a> {
    /// Clé du corpus ou identifiant Matrix.
    pub id: &'a str,
    /// Nom affiché, sans le service entre crochets.
    pub nom: &'a str,
    /// Comment elle est nommée dans l'envoi : « Julie », « Thomas G. ».
    pub etiquette: String,
}

/// Ce que le nettoyage a remplacé, en nombres : l'aperçu le dit à l'agent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Retraits {
    pub identifiants: usize,
    pub adresses: usize,
    pub telephones: usize,
    pub noms: usize,
}

const ADRESSE: &str = "[adresse]";
const TELEPHONE: &str = "[téléphone]";
const INCONNU: &str = "une personne";
const CIVILITES: [&str; 4] = ["M.", "Mme", "Monsieur", "Madame"];

fn mot(c: char) -> bool {
    c.is_alphanumeric()
}

/// Identifiants Matrix et adresses e-mail : tout tourne autour d'un « @ ».
fn sans_arobases(texte: &str, personnes: &[Personne<'_>], retraits: &mut Retraits) -> String {
    let c: Vec<char> = texte.chars().collect();
    let local_matrix = |x: char| x.is_ascii_alphanumeric() || "._=/+-".contains(x);
    let local_mail = |x: char| x.is_ascii_alphanumeric() || "._%+-".contains(x);
    let domaine = |x: char| x.is_ascii_alphanumeric() || ".-".contains(x);
    let mut sortie = String::with_capacity(texte.len());
    // Début de ce qui n'est pas encore recopié.
    let mut copie = 0;
    let mut i = 0;
    while i < c.len() {
        if c[i] != '@' {
            i += 1;
            continue;
        }
        // La suite du « @ » : des caractères de nom de domaine, sans la
        // ponctuation de la phrase à la fin.
        let apres = |depuis: usize| {
            let mut fin = depuis;
            while fin < c.len() && domaine(c[fin]) {
                fin += 1;
            }
            while fin > depuis && matches!(c[fin - 1], '.' | '-') {
                fin -= 1;
            }
            fin
        };
        // Adresse e-mail : une partie locale avant, un domaine à point après.
        let mut debut = i;
        while debut > copie && local_mail(c[debut - 1]) {
            debut -= 1;
        }
        let fin = apres(i + 1);
        let hote: String = c[i + 1..fin].iter().collect();
        let extension = hote.rsplit_once('.').is_some_and(|(avant, ext)| {
            !avant.is_empty() && ext.len() >= 2 && ext.chars().all(|x| x.is_ascii_alphabetic())
        });
        if debut < i && extension && c.get(fin) != Some(&':') {
            sortie.extend(&c[copie..debut]);
            sortie.push_str(ADRESSE);
            retraits.adresses += 1;
            copie = fin;
            i = fin;
            continue;
        }
        // Identifiant Matrix : « @ » en début de mot, partie locale, « : », serveur.
        let mut fin_locale = i + 1;
        while fin_locale < c.len() && local_matrix(c[fin_locale]) {
            fin_locale += 1;
        }
        let en_tete = i == 0 || !mot(c[i - 1]);
        if en_tete && fin_locale > i + 1 && c.get(fin_locale) == Some(&':') {
            let fin = apres(fin_locale + 1);
            if fin > fin_locale + 1 {
                let entier: String = c[i..fin].iter().collect();
                let local: String = c[i + 1..fin_locale].iter().collect();
                let connue = personnes.iter().find(|p| p.id == entier || p.id == local);
                sortie.extend(&c[copie..i]);
                sortie.push_str(connue.map_or(INCONNU, |p| p.etiquette.as_str()));
                retraits.identifiants += 1;
                copie = fin;
                i = fin;
                continue;
            }
        }
        i += 1;
    }
    sortie.extend(&c[copie..]);
    sortie
}

/// Numéros de téléphone français : dix chiffres qui commencent par 0, ou
/// l'indicatif +33 (ou 0033) et neuf chiffres, groupés ou non.
fn sans_telephones(texte: &str, retraits: &mut Retraits) -> String {
    let c: Vec<char> = texte.chars().collect();
    let separateur = |x: char| matches!(x, ' ' | '.' | '-' | '\u{a0}' | '\u{202f}');
    let mut sortie = String::with_capacity(texte.len());
    let mut i = 0;
    while i < c.len() {
        let debut_de_mot = i == 0 || !(mot(c[i - 1]) || c[i - 1] == '+');
        if !debut_de_mot || !(c[i].is_ascii_digit() || c[i] == '+') {
            sortie.push(c[i]);
            i += 1;
            continue;
        }
        // Combien de chiffres attendre, d'après le début.
        let suite: String = c[i..].iter().take(4).collect();
        let (attendus, depart) = if suite.starts_with("+33") {
            (11, i + 1)
        } else if suite.starts_with("0033") {
            (13, i)
        } else if c[i] == '0' && c.get(i + 1).is_some_and(|x| ('1'..='9').contains(x)) {
            (10, i)
        } else {
            sortie.push(c[i]);
            i += 1;
            continue;
        };
        let (mut j, mut chiffres) = (depart, 0);
        while j < c.len() && chiffres < attendus {
            if c[j].is_ascii_digit() {
                chiffres += 1;
                j += 1;
            } else if separateur(c[j]) && c.get(j + 1).is_some_and(|x| x.is_ascii_digit()) {
                j += 1;
            } else {
                break;
            }
        }
        // Rien qui prolonge le nombre : ni chiffre, ni groupe de chiffres, ni lettre.
        let prolonge =
            c.get(j).is_some_and(|&x| mot(x) || (separateur(x) && c.get(j + 1).is_some_and(|y| y.is_ascii_digit())));
        if chiffres == attendus && !prolonge {
            sortie.push_str(TELEPHONE);
            retraits.telephones += 1;
            i = j;
        } else {
            sortie.push(c[i]);
            i += 1;
        }
    }
    sortie
}

/// Où `motif` apparaît dans `texte` en mot entier, sans tenir compte de la
/// casse : rangs du premier caractère et de celui qui suit le dernier.
fn trouver(texte: &[char], motif: &[char], depuis: usize) -> Option<(usize, usize)> {
    if motif.is_empty() || texte.len() < motif.len() {
        return None;
    }
    let pareil = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    (depuis..=texte.len() - motif.len()).find_map(|i| {
        let fin = i + motif.len();
        let entier = (i == 0 || !mot(texte[i - 1])) && texte.get(fin).is_none_or(|&x| !mot(x));
        (entier && motif.iter().zip(&texte[i..fin]).all(|(&a, &b)| pareil(a, b))).then_some((i, fin))
    })
}

/// Les façons d'écrire le nom d'une personne qui la désignent sans doute :
/// « Julie Moreau », « Moreau Julie », « Mme Moreau ». Pas « Moreau » seul.
fn ecritures(nom: &str) -> Vec<Vec<char>> {
    let mut mots = nom.split_whitespace();
    let Some(prenom) = mots.next() else { return Vec::new() };
    let famille: Vec<&str> = mots.collect();
    if famille.is_empty() || famille.iter().all(|m| m.chars().count() < 2) {
        return Vec::new();
    }
    let famille = famille.join(" ");
    let mut formes = vec![format!("{prenom} {famille}"), format!("{famille} {prenom}")];
    formes.extend(CIVILITES.iter().map(|civilite| format!("{civilite} {famille}")));
    formes.into_iter().map(|forme| forme.chars().collect()).collect()
}

/// Le texte cite-t-il cette personne par son nom complet ?
pub fn cite(texte: &str, nom: &str) -> bool {
    let c: Vec<char> = texte.chars().collect();
    ecritures(nom).iter().any(|forme| trouver(&c, forme, 0).is_some())
}

/// Noms complets des personnes connues : remplacés par leur étiquette.
fn sans_noms(texte: &str, personnes: &[Personne<'_>], retraits: &mut Retraits) -> String {
    let mut c: Vec<char> = texte.chars().collect();
    for personne in personnes {
        let etiquette: Vec<char> = personne.etiquette.chars().collect();
        for forme in ecritures(personne.nom) {
            let mut depuis = 0;
            while let Some((debut, fin)) = trouver(&c, &forme, depuis) {
                c.splice(debut..fin, etiquette.iter().copied());
                retraits.noms += 1;
                depuis = debut + etiquette.len();
            }
        }
    }
    c.into_iter().collect()
}

/// Le texte d'un message, prêt à partir.
pub fn nettoyer(texte: &str, personnes: &[Personne<'_>], retraits: &mut Retraits) -> String {
    let texte = sans_arobases(texte, personnes, retraits);
    let texte = sans_telephones(&texte, retraits);
    sans_noms(&texte, personnes, retraits)
}
