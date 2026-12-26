//! Ce que la synthèse donne à iterion (#1021) : le workflow (`digest.bot`, à
//! côté de ce fichier) et la recette d'un lot.
//!
//! iterion remplace `$NOM` et `${NOM}` par son environnement, clé du service
//! comprise, dans toute variable `string` et dans toute variable donnée en
//! chaîne. Le lot, la consigne et les titres déjà envoyés sont donc des
//! variables `json`, données en valeurs JSON natives : elles arrivent au
//! modèle telles quelles. La seule variable `string` est le nonce, tiré ici.

use anyhow::Result;
use serde_json::{Value, json};

use super::model::{Batch, Message};

/// Le nœud du workflow dont la sortie est la synthèse.
pub(super) const NODE: &str = "digest";

/// Le nom du workflow dans `digest.bot` : iterion refuse une recette qui en nomme un autre.
const WORKFLOW: &str = "alpaga_digest";

/// Le nom de la recette : iterion le redit sur sa sortie, rien ne le lit.
const RECIPE: &str = "alpaga_digest_run";

/// Dernier instant dont l'année s'écrit en quatre chiffres : le 31 décembre 9999 (ms).
const LAST_MS: u64 = 253_402_300_799_999;

/// La source du workflow, telle qu'iterion la lit : des variables `json`,
/// sauf le nonce, et rien qui se lise dans l'environnement (`${…}`).
pub(super) fn bot() -> &'static str {
    include_str!("digest.bot")
}

/// Un nonce neuf pour les clôtures du prompt : 32 chiffres hexadécimaux tirés
/// par le moteur.
pub(super) fn nonce() -> Result<String> {
    crate::storage::random_hex(16)
}

/// La recette d'un lot : le nom du workflow du `.bot`, puis `messages_json`,
/// `instruction_json`, `recent_json` et `nonce`. Pure. Un message y a six
/// champs, tous en chaînes : `id`, `channel`, `author`, `time` (vide sans
/// heure), `text`, et `mine`, « oui » pour un message de l'agent lui-même et
/// « non » pour les autres. Aucun identifiant Matrix du lot n'y entre.
pub(super) fn recipe(batch: &Batch, brief: &str, recent: &[String], nonce: &str) -> Value {
    let messages: Vec<Value> = batch.messages.iter().map(sent).collect();
    json!({
        "name": RECIPE,
        "workflow_ref": { "name": WORKFLOW },
        "preset_vars": {
            "messages_json": messages,
            "instruction_json": { "consigne": brief },
            "recent_json": recent,
            "nonce": nonce,
        },
        // Les bornes du workflow, redites.
        "budget": { "max_duration": "3m", "max_tokens": 200_000 },
    })
}

/// Ce que le modèle reçoit d'un message : son nom dans le lot, des noms à
/// afficher, une heure et un texte. Tout en chaînes : iterion arrondit les
/// grands nombres.
fn sent(message: &Message) -> Value {
    json!({
        "id": message.id,
        "channel": message.room_name,
        "author": message.sender_name,
        "time": message.ts.map(utc).unwrap_or_default(),
        "text": message.text,
        "mine": if message.own { "oui" } else { "non" },
    })
}

/// Ce qu'un message pèse dans la recette, en caractères : ses six champs
/// écrits en JSON, son nom dans le lot tel qu'il est posé, et la virgule qui
/// le suit. `<`, `>`, `&` et les séparateurs de ligne et de paragraphe
/// (U+2028, U+2029) y comptent pour six : iterion les écrit ainsi au modèle
/// (`\u003c`, `\u2028`).
pub(super) fn weight(message: &Message) -> usize {
    let escaped = |c: char| if matches!(c, '<' | '>' | '&' | '\u{2028}' | '\u{2029}') { 6 } else { 1 };
    sent(message).to_string().chars().map(escaped).sum::<usize>() + 1
}

fn leap(year: u64) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

/// L'instant `ms` (millisecondes depuis 1970) en heure UTC, à la seconde, au
/// format ISO 8601 : `2026-12-21T08:12:00Z`. Rien au-delà de l'an 9999 : une
/// telle heure, déclarée par un serveur, n'en est pas une.
fn utc(ms: u64) -> String {
    if ms > LAST_MS {
        return String::new();
    }
    let seconds = ms / 1000;
    let (mut days, clock) = (seconds / 86_400, seconds % 86_400);
    let mut year = 1970;
    loop {
        let length = if leap(year) { 366 } else { 365 };
        if days < length {
            break;
        }
        days -= length;
        year += 1;
    }
    let mut month = 1;
    for length in [31, if leap(year) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    format!("{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}Z", days + 1, clock / 3600, clock % 3600 / 60, clock % 60)
}

/// La recette produite : variables natives, nonce, aucun identifiant Matrix.
#[cfg(test)]
#[path = "recipe_tests.rs"]
mod tests;
