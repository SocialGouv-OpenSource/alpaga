//! Le rythme de la synthèse : quand une exécution est due, et le décalage de
//! l'heure locale du poste, lu par un appel du système.

use super::{DigestSchedule, Result};

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: u64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;

/// Une exécution est due : une échéance du rythme est passée depuis `after`.
/// `after` : la dernière exécution, ou le démarrage de la tâche s'il n'y en a jamais eu.
/// `offset_minutes` : heure locale moins heure UTC, en minutes. Pure.
///
/// Une heure que `is_clock` refuse n'est jamais due. Le décalage donné vaut pour
/// toutes les échéances : la nuit d'un changement d'heure, celle de la veille se
/// lit avec une heure d'écart.
pub(super) fn due(schedule: &DigestSchedule, after: u64, now: u64, offset_minutes: i32) -> bool {
    // Horloge reculée : rien n'est dû tant que `now` n'a pas rattrapé `after`.
    let Some(elapsed) = now.checked_sub(after) else { return false };
    match schedule {
        DigestSchedule::Manual => false,
        DigestSchedule::Every { hours } => elapsed >= u64::from(*hours) * HOUR_MS,
        DigestSchedule::Daily { at } => {
            last_daily(at, now, offset_minutes).is_some_and(|deadline| i128::from(after) < deadline)
        }
    }
}

/// La plus récente échéance « `at` en heure locale » qui ne dépasse pas `now`,
/// en millisecondes UTC : celle du jour si l'heure locale a passé `at`, celle
/// de la veille sinon. Rien pour une heure que `is_clock` refuse.
fn last_daily(at: &str, now: u64, offset_minutes: i32) -> Option<i128> {
    let at = clock_ms(at)?;
    let (now, day) = (i128::from(now), i128::from(DAY_MS));
    let offset = i128::from(offset_minutes) * i128::from(MINUTE_MS);
    // Minuit du jour local de `now`, plus `at`, ramené en UTC.
    let today = (now + offset).div_euclid(day) * day + at - offset;
    Some(if today <= now { today } else { today - day })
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

/// Le décalage de l'heure locale du poste à l'instant `now` (ms), en minutes.
#[cfg(unix)]
pub(super) fn local_offset_minutes(now: u64) -> Result<i32> {
    use anyhow::Context as _;

    let seconds = std::ffi::c_long::try_from(now / 1000).with_context(|| {
        format!("heure locale illisible\u{a0}: le système ne compte pas jusqu'à l'instant {now} ms")
    })?;
    offset_at(seconds)
}

/// Le décalage de l'heure locale à `seconds` secondes de 1970, en minutes, lu
/// par la libc dans le fuseau du poste.
#[cfg(unix)]
fn offset_at(seconds: std::ffi::c_long) -> Result<i32> {
    use std::ffi::{c_char, c_int, c_long};

    use anyhow::Context as _;

    /// Le `struct tm` de la libc, le même sur Mac et sous Linux : neuf entiers,
    /// puis le décalage en secondes à l'est de UTC et le nom du fuseau.
    #[repr(C)]
    struct Tm {
        tm_sec: c_int,
        tm_min: c_int,
        tm_hour: c_int,
        tm_mday: c_int,
        tm_mon: c_int,
        tm_year: c_int,
        tm_wday: c_int,
        tm_yday: c_int,
        tm_isdst: c_int,
        tm_gmtoff: c_long,
        tm_zone: *const c_char,
    }

    unsafe extern "C" {
        fn tzset();
        fn localtime_r(time: *const c_long, result: *mut Tm) -> *mut Tm;
    }

    let mut tm = Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 0,
        tm_mon: 0,
        tm_year: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    // SAFETY : `seconds` et `tm` vivent pendant l'appel, et `tm` a la forme du
    // `struct tm` de la libc. `tzset` relit le fuseau du poste, que `localtime_r`
    // seule garde tel qu'à son premier appel sous Linux. Toutes deux lisent `TZ`
    // dans l'environnement, que le moteur ne change plus une fois ses fils lancés.
    let filled = unsafe {
        tzset();
        localtime_r(&seconds, &mut tm)
    };
    // Sans ce refus, le décalage se lirait dans une structure que la libc n'a pas remplie.
    anyhow::ensure!(
        !filled.is_null(),
        "heure locale illisible\u{a0}: le système ne sait pas dater l'instant {seconds} s"
    );
    // Arrondi à la minute : aucun fuseau en usage ne compte de secondes.
    i32::try_from((tm.tm_gmtoff + 30).div_euclid(60))
        .with_context(|| format!("heure locale illisible\u{a0}: décalage de {} s", tm.tm_gmtoff))
}

/// Le décalage de l'heure locale du poste, en minutes : l'écart entre l'heure
/// locale et l'heure UTC, lues à la suite. C'est celui de l'instant présent :
/// `_now` n'est pas lu.
#[cfg(windows)]
pub(super) fn local_offset_minutes(_now: u64) -> Result<i32> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTime(time: *mut WallTime);
        fn GetLocalTime(time: *mut WallTime);
    }

    let (mut utc, mut local) = (WallTime::default(), WallTime::default());
    // SAFETY : chaque appel remplit le `SYSTEMTIME` qu'il reçoit, 16 octets qui
    // vivent pendant l'appel, et ne touche à rien d'autre.
    unsafe {
        GetSystemTime(&mut utc);
        GetLocalTime(&mut local);
    }
    offset_between(&utc, &local)
}

/// Une heure de calendrier : la forme du `SYSTEMTIME` de Windows.
#[cfg(any(windows, test))]
#[derive(Default)]
#[repr(C)]
struct WallTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millisecond: u16,
}

#[cfg(any(windows, test))]
const _: () = assert!(size_of::<WallTime>() == 16);

/// L'heure `local` moins l'heure `utc`, lues à la suite, en minutes.
#[cfg(any(windows, test))]
fn offset_between(utc: &WallTime, local: &WallTime) -> Result<i32> {
    // Une lecture que le système n'a pas remplie garde son année nulle : sans ce
    // refus, deux lectures vides se liraient comme un décalage nul.
    for read in [utc, local] {
        anyhow::ensure!(read.year >= 1601, "heure locale illisible\u{a0}: le système n'a pas rendu l'heure");
    }
    let date = |read: &WallTime| (read.year, read.month, read.day);
    let in_day = |read: &WallTime| {
        ((i64::from(read.hour) * 60 + i64::from(read.minute)) * 60 + i64::from(read.second)) * 1000
            + i64::from(read.millisecond)
    };
    // Deux lectures à la suite tombent le même jour, ou à un jour d'écart : l'ordre des dates suffit.
    let days = match date(local).cmp(&date(utc)) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    };
    // Arrondi à la minute : les deux lectures ne sont pas du même instant.
    let minutes = (days * DAY_MS + in_day(local) - in_day(utc) + MINUTE_MS / 2).div_euclid(MINUTE_MS);
    // Aucun fuseau n'est à un jour de l'heure UTC : au-delà, l'horloge a sauté entre les deux lectures.
    match i32::try_from(minutes) {
        Ok(minutes) if minutes.abs() < 24 * 60 => Ok(minutes),
        _ => anyhow::bail!("heure locale illisible\u{a0}: {minutes} minutes d'écart avec l'heure UTC"),
    }
}

/// L'échéance de chaque rythme, et le décalage local lu sur le poste.
#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
