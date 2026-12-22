//! Ce que la synthèse donne à iterion (#1021) : le workflow (`digest.bot`, à
//! côté de ce fichier) et la recette d'un lot.
//!
//! iterion remplace `$NOM` et `${NOM}` par son environnement, clé du service
//! comprise, dans toute variable `string` et dans toute variable donnée en
//! chaîne. Le lot, la consigne et les titres déjà envoyés sont donc des
//! variables `json`, données en valeurs JSON natives : elles arrivent au
//! modèle telles quelles. La seule variable `string` est le nonce, tiré ici.

// squelette #1021 : à retirer par le lot A, une fois les corps écrits
#![allow(unused_variables, dead_code)]

use anyhow::Result;
use serde_json::Value;

use super::model::Batch;

/// Le nœud du workflow dont la sortie est la synthèse.
// squelette #1021 : à retirer par le lot C
#[allow(dead_code)]
pub(super) const NODE: &str = "digest";

/// La source du workflow, telle qu'iterion la lit : des variables `json`,
/// sauf le nonce, et rien qui se lise dans l'environnement (`${…}`).
// squelette #1021 : à retirer par le lot C
#[allow(dead_code)]
pub(super) fn bot() -> &'static str {
    todo!()
}

/// Un nonce neuf pour les clôtures du prompt : 32 chiffres hexadécimaux tirés
/// par le moteur.
// squelette #1021 : à retirer par le lot C
#[allow(dead_code)]
pub(super) fn nonce() -> Result<String> {
    todo!()
}

/// La recette d'un lot : le nom du workflow du `.bot`, puis `messages_json`,
/// `instruction_json`, `recent_json` et `nonce`. Pure. Un message y a six
/// champs, tous en chaînes : `id`, `channel`, `author`, `time` (vide sans
/// heure), `text`, et `mine`, « oui » pour un message de l'agent lui-même et
/// « non » pour les autres. Aucun identifiant Matrix du lot n'y entre.
// squelette #1021 : à retirer par le lot C
#[allow(dead_code)]
pub(super) fn recipe(batch: &Batch, brief: &str, recent: &[String], nonce: &str) -> Value {
    todo!()
}

/// La recette produite : variables natives, nonce, aucun identifiant Matrix.
#[cfg(test)]
#[path = "recipe_tests.rs"]
mod tests;
