//! Le rythme de la synthèse : quand une exécution est due.
// squelette #1021 : à retirer une fois les corps écrits
#![allow(unused_variables)]

use super::{DigestSchedule, Result};

/// Une exécution est due : une échéance du rythme est passée depuis `after`.
/// `after` : la dernière exécution, ou le démarrage de la tâche s'il n'y en a jamais eu.
/// `offset_minutes` : heure locale moins heure UTC, en minutes. Pure.
pub(super) fn due(schedule: &DigestSchedule, after: u64, now: u64, offset_minutes: i32) -> bool {
    todo!()
}

/// Le décalage de l'heure locale du poste à l'instant `now` (ms), en minutes.
pub(super) fn local_offset_minutes(now: u64) -> Result<i32> {
    todo!()
}

/// L'échéance de chaque rythme, et le décalage local lu sur le poste.
#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
