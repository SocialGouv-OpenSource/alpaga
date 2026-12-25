//! Validation de la sortie du modèle (#1021). iterion ne vérifie que deux
//! types et la présence de trois champs : le moteur revalide tout.
//!
//! Ce texte vient d'un service tiers, qui a lu des messages d'autres comptes.
//! Un point ne cite que des messages du lot ; une adresse web ou un lien de
//! messagerie (`mailto:`) que le lot ne contient pas est retiré ; aucun
//! caractère invisible ni de sens d'écriture ne reste dans ce qui sera
//! affiché, hors le sélecteur de présentation d'un émoji.
//!
//! Une sortie trop longue est coupée à ses bornes, pas refusée : un refus
//! garde les repères, et le même lot repartirait à chaque passage vers un
//! modèle qui déborde toujours.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use serde_json::Value;

use super::{
    DigestItem, DigestSource,
    model::{Batch, Invalid, Message, Summary},
};
use crate::texte;

/// Titre de la synthèse et d'un point, en caractères.
const TITLE_CHARS: usize = 200;
/// Résumé d'un point, en caractères.
const SUMMARY_CHARS: usize = 1000;
/// Points d'une synthèse.
const POINTS: usize = 20;
const IMPORTANCES: [&str; 3] = ["act", "important", "info"];
/// Extrait d'un message cité, en caractères.
const EXCERPT_CHARS: usize = 280;
/// Sources d'un point.
const SOURCES: usize = 10;
/// Le titre d'une synthèse dont le modèle n'a rien rendu de lisible.
pub(super) const NO_TITLE: &str = "Synthèse";
/// Débuts d'une adresse web ou d'un lien de messagerie, sans égard à la casse.
const URL_STARTS: [&str; 4] = ["https://", "http://", "www.", "mailto:"];
/// Ponctuation qui suit une adresse sans en faire partie.
const AFTER_URL: [char; 14] = ['.', ',', ';', ':', '!', '?', '\'', '"', ')', ']', '}', '»', '…', '’'];

/// Revalide la sortie du nœud contre le lot envoyé. Rien : `nothing` est
/// vrai, ou `points` est vide. Refusée en entier : ce n'est pas un objet,
/// `nothing` n'est pas un booléen, `title` n'est pas une chaîne, `points`
/// n'est pas un tableau, ou aucun des points rendus n'est valide. Au-delà de
/// leurs bornes, les points, les titres, les résumés et les sources d'un
/// point sont coupés. Un point mal formé, sans titre ni résumé lisible, ou
/// qui cite un message absent du lot, est rejeté seul ; les champs inconnus
/// sont ignorés. Une synthèse sans titre lisible reçoit un titre fixe.
///
/// `holds_key` dit si un texte du modèle porte la clé du service ; il juge
/// le texte tel que le modèle l'a écrit, avant toute coupe, qui pourrait
/// trancher la clé. Un point valide qui la porte, dans son titre ou son
/// résumé, est écarté, et un titre qui la porte devient le titre fixe ; si
/// seuls de tels points étaient valides, il n'y a rien à signaler.
pub(super) fn validated(
    output: &Value,
    batch: &Batch,
    holds_key: &dyn Fn(&str) -> bool,
) -> Result<Option<Summary>, Invalid> {
    let output = output.as_object().ok_or(Invalid::NotObject)?;
    let nothing = output.get("nothing").and_then(Value::as_bool).ok_or(Invalid::Nothing)?;
    // Rien à signaler : le reste de la sortie ne sert pas, il n'est pas jugé.
    if nothing {
        return Ok(None);
    }
    let title = output.get("title").and_then(Value::as_str).ok_or(Invalid::Title)?;
    let points = output.get("points").and_then(Value::as_array).ok_or(Invalid::Points)?;
    if points.len() > POINTS {
        tracing::warn!("synthèse : sortie coupée, {} points rendus, {POINTS} gardés", points.len());
    }
    let read = points.len().min(POINTS);
    let messages: HashMap<&str, &Message> =
        batch.messages.iter().map(|message| (message.id.as_str(), message)).collect();
    let valid: Vec<(&Value, DigestItem)> =
        points[..read].iter().filter_map(|point| Some((point, item(point, &messages, batch)?))).collect();
    if valid.len() < read {
        tracing::warn!("synthèse : {} points rejetés sur {read}", read - valid.len());
    }
    if read == 0 {
        return Ok(None);
    }
    // Des points rendus, tous rejetés : la sortie est inutilisable, pas « rien à signaler ».
    if valid.is_empty() {
        return Err(Invalid::NoValidPoint);
    }
    let raw = |point: &Value, field: &str| point.get(field).and_then(Value::as_str).is_some_and(holds_key);
    let before = valid.len();
    let items: Vec<DigestItem> = valid
        .into_iter()
        .filter(|(point, _)| !raw(point, "title") && !raw(point, "summary"))
        .map(|(_, item)| item)
        .collect();
    let title_holds = holds_key(title);
    if items.len() < before || title_holds {
        tracing::warn!(
            points = before - items.len(),
            title = title_holds,
            "synthèse : ce qui porte la clé du service est écarté"
        );
    }
    if items.is_empty() {
        return Ok(None);
    }
    let title = Some(shown(title, TITLE_CHARS, batch)).filter(|title| !title_holds && readable(title));
    Ok(Some(Summary { title: title.unwrap_or_else(|| NO_TITLE.to_owned()), items }))
}

/// Un point de la synthèse, s'il est valide : un titre et un résumé lisibles,
/// une importance connue, et au moins une source, toutes dans le lot. Un
/// message cité deux fois ne donne qu'une source, et seules les `SOURCES`
/// premières se gardent.
fn item(point: &Value, messages: &HashMap<&str, &Message>, batch: &Batch) -> Option<DigestItem> {
    let title = shown(point.get("title")?.as_str()?, TITLE_CHARS, batch);
    let summary = shown(point.get("summary")?.as_str()?, SUMMARY_CHARS, batch);
    let importance = point.get("importance")?.as_str().filter(|importance| IMPORTANCES.contains(importance))?;
    let mut cited = HashSet::new();
    let mut sources = Vec::new();
    for id in point.get("sources")?.as_array()? {
        // Un message absent du lot : le point entier est rejeté.
        let message = messages.get(id.as_str()?)?;
        if cited.insert(message.id.as_str()) && sources.len() < SOURCES {
            sources.push(source(message));
        }
    }
    if cited.len() > SOURCES {
        tracing::warn!("synthèse : sources coupées, {} citées, {SOURCES} gardées", cited.len());
    }
    if sources.is_empty() || !readable(&title) || !readable(&summary) {
        return None;
    }
    Some(DigestItem { title, summary, importance: importance.to_owned(), sources })
}

/// Ce qu'une synthèse garde d'un message cité : son extrait fait 280
/// caractères au plus, coupé entre deux mots ([`cut`]), sans caractère invisible
/// ni de sens d'écriture. Un message sans heure donne une source à l'heure
/// zéro.
fn source(message: &Message) -> DigestSource {
    DigestSource {
        room_id: message.room_id.clone(),
        room_name: message.room_name.clone(),
        event_id: message.event_id.clone(),
        thread_root: message.thread_root.clone(),
        sender: message.sender.clone(),
        sender_name: message.sender_name.clone(),
        ts: message.ts.unwrap_or(0),
        excerpt: cut(visible(&message.text).trim(), EXCERPT_CHARS).to_owned(),
    }
}

/// Un texte du modèle tel qu'il s'affichera : sans caractère invisible, coupé
/// à `max` caractères, puis sans adresse web que le lot ne contient pas. Le
/// filtre des adresses passe après la coupe : une adresse coupée n'est plus
/// celle du lot.
fn shown(text: &str, max: usize, batch: &Batch) -> String {
    let text = visible(text);
    let text = text.trim();
    let kept = cut(text, max);
    if kept.len() < text.len() {
        tracing::warn!("synthèse : sortie coupée, un texte de {} caractères, {max} gardés", text.chars().count());
    }
    without_foreign_urls(kept, batch).trim().to_owned()
}

/// `text` coupé à `max` caractères au plus, entre deux mots : le mot que la
/// borne traverse sort entier, tant qu'il reste au moins la moitié de la
/// borne. Sinon (texte sans blanc, très long mot), la coupe tombe entre deux
/// caractères. Une clé collée dans un message, confirmée après coup, ne
/// laisse ainsi pas son début, sauf si elle dépasse la moitié de la borne.
fn cut(text: &str, max: usize) -> &str {
    let Some((end, _)) = text.char_indices().nth(max) else { return text };
    let kept = &text[..end];
    if text[end..].starts_with(char::is_whitespace) {
        return kept.trim_end();
    }
    match kept.rfind(char::is_whitespace).map(|space| kept[..space].trim_end()) {
        Some(words) if words.chars().count() >= max / 2 => words,
        _ => kept,
    }
}

/// Le texte montre quelque chose : au moins un caractère qui s'affiche.
fn readable(text: &str) -> bool {
    text.chars().any(|c| !texte::invisible(c))
}

/// Le texte sans ses caractères qui ne s'affichent pas (`texte::invisible`) ni
/// ses caractères de mise en forme : contrôles, sens d'écriture, espaces sans
/// chasse, remplissages, sélecteurs de variante. Les espaces restent, et un
/// saut de ligne ou une tabulation devient une espace. Un sélecteur de
/// présentation (U+FE0E, U+FE0F) reste s'il suit le caractère qu'il présente :
/// un émoji le porte.
fn visible(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    // Le dernier caractère gardé s'affiche, et n'a pas encore de sélecteur.
    let mut presentable = false;
    for c in text.chars() {
        if c.is_whitespace() {
            shown.push(if c.is_control() || texte::is_line_separator(c) { ' ' } else { c });
            presentable = false;
        } else if matches!(c, '\u{fe0e}' | '\u{fe0f}') {
            if presentable {
                shown.push(c);
            }
            presentable = false;
        } else if texte::invisible(c) || texte::is_format(c) {
            presentable = false;
        } else {
            shown.push(c);
            presentable = true;
        }
    }
    shown
}

/// Où sont les adresses de `text` (web, ou lien de messagerie), dans l'ordre.
/// Une adresse va jusqu'au premier blanc, chevron ou guillemet droit, sans la
/// ponctuation qui la suit.
fn url_spans(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &bytes[at..];
        let start = URL_STARTS
            .iter()
            .find(|start| rest.len() >= start.len() && rest[..start.len()].eq_ignore_ascii_case(start.as_bytes()));
        // Un début d'adresse commence par une lettre ASCII : `at` est entre deux caractères.
        let found = start.and_then(|start| {
            let ends = |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"');
            let end = text[at..].find(ends).map_or(text.len(), |length| at + length);
            let url = text[at..end].trim_end_matches(AFTER_URL);
            (url.len() > start.len()).then_some((at + url.len(), end))
        });
        match found {
            Some((url_end, end)) => {
                spans.push(at..url_end);
                at = end;
            }
            None => at += 1,
        }
    }
    spans
}

/// Les adresses d'un texte, dans l'ordre : `http://`, `https://`, `www.` et
/// `mailto:`, sans la ponctuation qui les suit.
fn urls(text: &str) -> Vec<&str> {
    url_spans(text).into_iter().map(|span| &text[span]).collect()
}

/// Le texte sans les adresses qu'aucun message du lot ne contient. Une
/// adresse du lot reste telle qu'un message l'écrit, à la lettre près.
fn without_foreign_urls(text: &str, batch: &Batch) -> String {
    let known: HashSet<&str> = batch.messages.iter().flat_map(|message| urls(&message.text)).collect();
    let mut text = text.to_owned();
    // Une adresse retirée peut en rapprocher deux morceaux : jusqu'à n'en plus trouver.
    while let Some(foreign) = url_spans(&text).into_iter().find(|span| !known.contains(&text[span.clone()])) {
        // L'espace qui la précédait part avec elle, si rien ne suit ou si un
        // blanc ou une ponctuation suit.
        let after = text[foreign.end..].chars().next();
        let alone = after.is_none_or(|c| c.is_whitespace() || AFTER_URL.contains(&c));
        let start = if alone && text[..foreign.start].ends_with(' ') { foreign.start - 1 } else { foreign.start };
        text.replace_range(start..foreign.end, "");
    }
    text
}

/// Sorties mal formées, sources inconnues, adresses étrangères, caractères
/// invisibles, extraits.
#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
