//! Le rythme de la synthèse : quand une exécution est due, et le décalage de
//! l'heure locale du poste, lu par un appel du système.

use super::{DigestSchedule, Result};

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

/// Le décalage de l'heure locale du poste à l'instant `now` (ms depuis 1970), en minutes.
#[cfg(unix)]
pub(super) fn local_offset_minutes(now: i128) -> Result<i32> {
    use anyhow::Context as _;

    let seconds = std::ffi::c_long::try_from(now.div_euclid(1000)).with_context(|| {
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

/// Le décalage de l'heure locale du poste à l'instant `now` (ms depuis 1970), en
/// minutes : l'heure locale que le système donne de cet instant, moins l'instant.
#[cfg(windows)]
pub(super) fn local_offset_minutes(now: i128) -> Result<i32> {
    use anyhow::Context as _;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FileTimeToSystemTime(file_time: *const i64, time: *mut WallTime) -> i32;
        fn SystemTimeToTzSpecificLocalTime(
            zone: *const std::ffi::c_void,
            utc: *const WallTime,
            local: *mut WallTime,
        ) -> i32;
    }

    /// Les 100 ns, où `FILETIME` compte, que vaut une millisecondse.
    const TICKS_PER_MS: i128 = 10_000;
    /// Le 1er janvier 1970, en millisecondes depuis 1601, où `FILETIME` compte.
    const SINCE_1601_MS: i128 = 11_644_473_600_000;

    let file_time = i64::try_from((now + SINCE_1601_MS) * TICKS_PER_MS).with_context(|| {
        format!("heure locale illisible\u{a0}: le système ne compte pas jusqu'à l'instant {now} ms")
    })?;
    let (mut utc, mut local) = (WallTime::default(), WallTime::default());
    // SAFETY : chaque appel reçoit un `FILETIME` de 8 octets ou un `SYSTEMTIME` de 16
    // octets qui vivent pendant l'appel, et ne touche à rien d'autre. Un fuseau nul dit
    // celui du poste.
    let (dated, placed) = unsafe {
        let dated = FileTimeToSystemTime(&file_time, &mut utc);
        let placed = SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local);
        (dated, placed)
    };
    // Sans ce refus, l'écart se lirait entre deux lectures que le système n'a pas rendues.
    anyhow::ensure!(
        dated != 0 && placed != 0,
        "heure locale illisible\u{a0}: le système ne sait pas dater l'instant {now} ms"
    );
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

/// L'heure `local` moins l'heure `utc`, en minutes : sous Windows, l'heure locale
/// que le système donne d'un instant, et cet instant lu en UTC.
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
    // Un décalage tient dans un jour : les deux heures tombent le même jour de calendrier, ou à un jour d'écart.
    let days = match date(local).cmp(&date(utc)) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    };
    // Arrondi à la minute.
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
