//! « Me prévenir seulement à ces heures » (#1813) : les jours et les deux
//! heures où l'appareil prévient, à l'heure locale. En dehors, ni bannière ni
//! son ; la page en dit la fin (`src/lib/notifyhours.ts`).

use serde::{Deserialize, Serialize};

use crate::heure_locale::local_offset_minutes;

const MINUTE_MS: u64 = 60_000;
/// Les minutes d'un jour de calendrier.
const DAY: i64 = 24 * 60;

/// Le réglage, tel que la page l'envoie et que le fichier le garde ([`Written`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Written", into = "Written")]
pub struct NotifyHours {
    enabled: bool,
    /// Un bit par jour où la plage commence, du lundi (bit 0) au dimanche (bit 6).
    days: u8,
    /// Début et fin, en minutes depuis minuit. Une fin avant le début, ou égale,
    /// est celle du lendemain.
    from: u16,
    to: u16,
}

#[derive(Serialize, Deserialize)]
struct Written {
    enabled: bool,
    /// Du lundi (1) au dimanche (7).
    days: Vec<u8>,
    /// « HH:MM ».
    from: String,
    to: String,
}

impl TryFrom<Written> for NotifyHours {
    type Error = &'static str;

    fn try_from(written: Written) -> Result<Self, Self::Error> {
        let mut days = 0;
        for day in written.days {
            if !(1..=7).contains(&day) {
                return Err("jour hors de la semaine");
            }
            days |= 1 << (day - 1);
        }
        let (Some(from), Some(to)) = (minutes(&written.from), minutes(&written.to)) else {
            return Err("heure illisible");
        };
        Ok(Self { enabled: written.enabled, days, from, to })
    }
}

impl From<NotifyHours> for Written {
    fn from(hours: NotifyHours) -> Self {
        let clock = |minutes: u16| format!("{:02}:{:02}", minutes / 60, minutes % 60);
        Self {
            enabled: hours.enabled,
            days: (1..=7).filter(|day| hours.days & (1 << (day - 1)) != 0).collect(),
            from: clock(hours.from),
            to: clock(hours.to),
        }
    }
}

/// Les minutes depuis minuit d'une heure « HH:MM ».
fn minutes(at: &str) -> Option<u16> {
    let two = |digits: &str| -> Option<u16> {
        (digits.len() == 2 && digits.bytes().all(|digit| digit.is_ascii_digit())).then(|| digits.parse().ok())?
    };
    let (hours, minutes) = at.split_once(':')?;
    let (hours, minutes) = (two(hours)?, two(minutes)?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// Le réglage lu dans le fichier ou reçu de la page. Illisible, il est oublié,
/// avec une trace : il ne fait pas perdre les autres réglages, et les
/// notifications reviennent.
pub fn readable<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<NotifyHours>, D::Error> {
    let Some(written) = Option::<serde_json::Value>::deserialize(deserializer)? else { return Ok(None) };
    Ok(serde_json::from_value(written)
        .inspect_err(|e| tracing::warn!("heures des notifications illisibles, oubliées : {e}"))
        .ok())
}

impl NotifyHours {
    /// Hors des heures choisies à l'instant `at` (ms depuis 1970), à l'heure
    /// locale de cet instant. Heure locale illisible : l'appareil prévient.
    pub fn silent_at(&self, at: u64) -> bool {
        if !self.enabled {
            return false;
        }
        match local_offset_minutes(at.into()) {
            Ok(offset) => !self.open_at(at, offset),
            Err(e) => {
                tracing::warn!("heures des notifications ignorées : {e:#}");
                false
            }
        }
    }

    /// `at` est dans une plage choisie, là où l'heure locale avance de `offset`
    /// minutes sur l'heure UTC. Aucun jour choisi : toujours, plutôt que de se
    /// taire sans fin.
    fn open_at(&self, at: u64, offset: i32) -> bool {
        if self.days == 0 {
            return true;
        }
        // Les minutes de l'horloge locale depuis 1970.
        let wall = (at / MINUTE_MS) as i64 + i64::from(offset);
        let (day, minute) = (wall.div_euclid(DAY), wall.rem_euclid(DAY));
        // Le 1er janvier 1970 est un jeudi.
        let chosen = |day: i64| self.days & (1 << (day + 3).rem_euclid(7)) != 0;
        let (from, to) = (i64::from(self.from), i64::from(self.to));
        if from < to {
            chosen(day) && (from..to).contains(&minute)
        } else {
            (chosen(day) && minute >= from) || (chosen(day - 1) && minute < to)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Le lundi 4 janvier 2027 à minuit UTC, en millisecondes.
    const MONDAY: u64 = 1_799_020_800_000;

    fn hours(days: &[u8], from: &str, to: &str) -> NotifyHours {
        serde_json::from_value(json!({ "enabled": true, "days": days, "from": from, "to": to })).unwrap()
    }

    /// `hours` h `minutes` UTC, `day` jours après ce lundi.
    fn utc(day: u64, hours: u64, minutes: u64) -> u64 {
        MONDAY + ((day * 24 + hours) * 60 + minutes) * MINUTE_MS
    }

    #[test]
    fn du_lundi_au_vendredi_de_9_h_a_18_h() {
        let office = hours(&[1, 2, 3, 4, 5], "09:00", "18:00");
        assert!(!office.open_at(utc(0, 8, 59), 0));
        assert!(office.open_at(utc(0, 9, 0), 0));
        assert!(office.open_at(utc(4, 17, 59), 0));
        assert!(!office.open_at(utc(4, 18, 0), 0));
        // Le week-end.
        assert!(!office.open_at(utc(5, 12, 0), 0));
        assert!(!office.open_at(utc(6, 12, 0), 0));
    }

    /// Une plage qui passe minuit est celle du jour où elle commence.
    #[test]
    fn une_plage_qui_passe_minuit() {
        let night = hours(&[5], "22:00", "06:00");
        assert!(!night.open_at(utc(4, 3, 0), 0), "la nuit du jeudi n'est pas choisie");
        assert!(!night.open_at(utc(4, 21, 59), 0));
        assert!(night.open_at(utc(4, 22, 0), 0));
        assert!(night.open_at(utc(5, 5, 59), 0));
        assert!(!night.open_at(utc(5, 6, 0), 0));
        assert!(!night.open_at(utc(5, 22, 0), 0));
        // La même heure deux fois : le jour entier, du dimanche au lundi aussi.
        let sunday = hours(&[7], "08:00", "08:00");
        assert!(sunday.open_at(utc(6, 8, 0), 0));
        assert!(sunday.open_at(utc(7, 7, 59), 0));
        assert!(!sunday.open_at(utc(7, 8, 0), 0));
    }

    /// Le jour et l'heure sont ceux de l'appareil : à un changement d'heure, le
    /// même instant UTC n'est plus à la même heure.
    #[test]
    fn a_l_heure_de_l_appareil() {
        let office = hours(&[1], "09:00", "18:00");
        assert!(!office.open_at(utc(0, 7, 30), 60), "8 h 30 en hiver");
        assert!(office.open_at(utc(0, 7, 30), 120), "9 h 30 en été");
        // Encore dimanche à Londres, déjà lundi à Tokyo ; l'inverse à New York.
        let whole = hours(&[1], "00:00", "00:00");
        assert!(whole.open_at(utc(0, 0, 0) - 9 * 60 * MINUTE_MS, 540));
        assert!(!whole.open_at(utc(0, 4, 0), -300));
    }

    #[test]
    fn eteint_ou_sans_jour_l_appareil_previent() {
        let off: NotifyHours =
            serde_json::from_value(json!({ "enabled": false, "days": [1], "from": "09:00", "to": "09:01" })).unwrap();
        assert!((0..14).all(|half| !off.silent_at(utc(0, half * 12, 0))));
        assert!(hours(&[], "09:00", "18:00").open_at(utc(0, 3, 0), 0));
    }

    /// Relu tel qu'il a été écrit ; illisible, il est refusé.
    #[test]
    fn le_reglage_se_relit() {
        let written = json!({ "enabled": true, "days": [1, 7], "from": "09:05", "to": "00:00" });
        let read: NotifyHours = serde_json::from_value(written.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), written);
        for (days, from) in [(json!([0]), "09:00"), (json!([8]), "09:00"), (json!([1]), "9:00"), (json!([1]), "24:00")]
        {
            let bad = json!({ "enabled": true, "days": days, "from": from, "to": "18:00" });
            assert!(serde_json::from_value::<NotifyHours>(bad).is_err(), "{days} {from}");
        }
    }
}
