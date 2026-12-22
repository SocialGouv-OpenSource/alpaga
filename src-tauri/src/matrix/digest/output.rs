//! Validation de la sortie du modèle (#1021). iterion ne vérifie que deux
//! types et la présence de trois champs : le moteur revalide tout.
//!
//! Ce texte vient d'un service tiers, qui a lu des messages d'autres comptes.
//! Un point ne cite que des messages du lot ; une adresse web que le lot ne
//! contient pas est retirée ; aucun caractère invisible ni de sens d'écriture
//! ne reste dans ce qui sera affiché.

// squelette #1021 : à retirer par le lot A, une fois les corps écrits
#![allow(unused_variables, dead_code)]

use serde_json::Value;

use super::{
    DigestSource,
    model::{Batch, Invalid, Message, Summary},
};

/// Titre de la synthèse et d'un point, en caractères.
const TITLE_CHARS: usize = 200;
/// Résumé d'un point, en caractères.
const SUMMARY_CHARS: usize = 1000;
/// Points d'une synthèse.
const POINTS: usize = 20;
const IMPORTANCES: [&str; 3] = ["act", "important", "info"];
/// Extrait d'un message cité, en caractères.
const EXCERPT_CHARS: usize = 280;

/// Revalide la sortie du nœud contre le lot envoyé. Rien : `nothing` est
/// vrai, ou aucun point n'est valide. Un point hors bornes, ou qui cite un
/// message absent du lot, est rejeté seul ; les champs inconnus sont ignorés.
// squelette #1021 : à retirer par le lot C
#[allow(dead_code)]
pub(super) fn validated(output: &Value, batch: &Batch) -> Result<Option<Summary>, Invalid> {
    todo!()
}

/// Ce qu'une synthèse garde d'un message cité : son extrait fait 280
/// caractères au plus, coupé entre deux caractères, sans caractère invisible
/// ni de sens d'écriture. Un message sans heure donne une source à l'heure
/// zéro.
fn source(message: &Message) -> DigestSource {
    todo!()
}

/// Le texte sans ses contrôles, ses caractères de mise en forme invisibles ni
/// ses contrôles du sens d'écriture ; les espaces restent.
fn visible(text: &str) -> String {
    todo!()
}

/// Les adresses web d'un texte, dans l'ordre : `http://`, `https://` et
/// `www.`, sans la ponctuation qui les suit.
fn urls(text: &str) -> Vec<&str> {
    todo!()
}

/// Le texte sans les adresses web qu'aucun message du lot ne contient.
fn without_foreign_urls(text: &str, batch: &Batch) -> String {
    todo!()
}

/// Sorties mal formées, sources inconnues, adresses étrangères, caractères
/// invisibles, extraits.
#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
