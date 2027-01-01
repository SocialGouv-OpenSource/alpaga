//! Le rythme de la synthèse : quand une exécution est due, à l'heure locale du
//! poste (`heure_locale.rs`).

use super::{DigestSchedule, Result};
pub(super) use crate::heure_locale::local_offset_minutes;

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: u64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;

/// Ce qui dit le décalage de l'heure locale, en minutes, à un instant donné (en
/// millisecondes depuis 1970) : le fuseau du poste, ou celui d'un essai.
pub(super) type Offset<'a> = &'a dyn Fn(i128) -> Result<i32>;

/// Une exécution est due : une échéance du rythme est passée depuis `after`.
/// `after` : le plus récent de la dernière exécution et des derniers réglages rangés.
/// `offset` : le décalage de l'heure locale, lu à l'instant de chaque échéance.
/// Pure, hors `offset`.
///
/// Une heure que `is_clock` refuse n'est jamais due. La nuit d'un changement
/// d'heure, l'échéance de la veille se lit avec l'heure de la veille, pas avec
/// celle du jour (#1601).
pub(super) fn due(schedule: &DigestSchedule, after: u64, now: u64, offset: Offset<'_>) -> Result<bool> {
    // Horloge reculée : rien n'est dû tant que `now` n'a pas rattrapé `after`.
    let Some(elapsed) = now.checked_sub(after) else { return Ok(false) };
    Ok(match schedule {
        DigestSchedule::Manual => false,
        DigestSchedule::Every { hours } => elapsed >= u64::from(*hours) * HOUR_MS,
        DigestSchedule::Daily { at } => {
            last_daily(at, now, offset)?.is_some_and(|deadline| i128::from(after) < deadline)
        }
    })
}

/// La plus récente échéance « `at` en heure locale » qui ne dépasse pas `now`,
/// en millisecondes UTC : celle du jour si l'heure locale a passé `at`, celle
/// de la veille sinon. Rien pour une heure que `is_clock` refuse.
fn last_daily(at: &str, now: u64, offset: Offset<'_>) -> Result<Option<i128>> {
    let Some(at) = clock_ms(at) else { return Ok(None) };
    let (now, day) = (i128::from(now), i128::from(DAY_MS));
    // Minuit du jour local de `now`.
    let midnight = local_time(now, offset)?.div_euclid(day) * day;
    let today = local_instant(midnight + at, offset)?;
    Ok(Some(if today <= now { today } else { local_instant(midnight + at - day, offset)? }))
}

/// L'instant d'une heure locale : le premier, en millisecondes UTC, où l'heure
/// locale vaut `wall` (en millisecondes depuis le minuit d'un jour du calendrier
/// local) ou le dépasse. À un changement d'heure, une heure locale qui n'existe pas
/// tombe à l'instant du changement ; une heure qui existe deux fois, à sa première fois.
fn local_instant(wall: i128, offset: Offset<'_>) -> Result<i128> {
    let (hour, day) = (i128::from(HOUR_MS), i128::from(DAY_MS));
    // Lue comme un instant UTC, la veille de `wall` est encore avant dans l'heure locale,
    // et le lendemain après : aucun fuseau en usage n'est à un jour de l'heure UTC.
    anyhow::ensure!(
        local_time(wall - day, offset)? < wall,
        "heure locale illisible\u{a0}: un décalage d'un jour ou plus"
    );
    anyhow::ensure!(
        local_time(wall + day, offset)? >= wall,
        "heure locale illisible\u{a0}: un décalage d'un jour ou plus"
    );
    // D'heure en heure, jusqu'à celle où l'heure locale atteint `wall`…
    let mut low = wall - day;
    while local_time(low + hour, offset)? < wall {
        low += hour;
    }
    let mut high = low + hour;
    // … puis à la milliseconde. Dans cette heure, l'heure locale ne recule pas : il y
    // faudrait deux changements d'heure à la suite.
    while high - low > 1 {
        let mid = (low + high).div_euclid(2);
        if local_time(mid, offset)? < wall {
            low = mid;
        } else {
            high = mid;
        }
    }
    Ok(high)
}

/// L'heure locale de l'instant `at` (ms UTC), lue au calendrier local, en millisecondes.
fn local_time(at: i128, offset: Offset<'_>) -> Result<i128> {
    Ok(at + i128::from(offset(at)?) * i128::from(MINUTE_MS))
}

/// Les millisecondes écoulées depuis minuit à une heure « HH:MM ».
fn clock_ms(at: &str) -> Option<i128> {
    if !super::is_clock(at) {
        return None;
    }
    let hours: i128 = at[..2].parse().ok()?;
    let minutes: i128 = at[3..].parse().ok()?;
    Some((hours * 60 + minutes) * i128::from(MINUTE_MS))
}

/// L'échéance de chaque rythme.
#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
