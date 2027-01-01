//! Essais du rythme de la synthèse : chaque échéance, des deux côtés de
//! l'instant où elle tombe, et le décalage local lu sur le poste. Les essais
//! qui gardent le sens du décalage écrivent leurs instants en UTC, à la main.

use super::*;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// Le 21 décembre 2026 à minuit UTC, en millisecondes : le jour J des essais.
const J: u64 = 1_797_811_200_000;

/// `hours` h `minutes` UTC, `day` jours après J.
fn utc(day: u64, hours: u64, minutes: u64) -> u64 {
    J + day * DAY + hours * HOUR + minutes * MINUTE
}

/// L'instant où il est `hours` h `minutes`, `day` jours après J, là où l'heure
/// locale avance de `offset` minutes sur l'heure UTC.
fn local(day: u64, hours: u64, minutes: u64, offset: i32) -> u64 {
    utc(day, hours, minutes).checked_add_signed(-i64::from(offset) * 60_000).unwrap()
}

fn every(hours: u8) -> DigestSchedule {
    DigestSchedule::Every { hours }
}

fn daily(at: &str) -> DigestSchedule {
    DigestSchedule::Daily { at: at.to_owned() }
}

/// [`super::due`] là où le décalage local ne change pas : ce qu'appellent les essais à
/// décalage fixe.
fn due(schedule: &DigestSchedule, after: u64, now: u64, offset: i32) -> bool {
    super::due(schedule, after, now, &|_| Ok(offset)).unwrap()
}

/// Un fuseau d'essai : l'heure locale y avance de `before` minutes sur l'heure UTC jusqu'à
/// l'instant `switch`, de `after` à compter de là, et n'en bouge plus.
fn zone(switch: u64, before: i32, after: i32) -> impl Fn(i128) -> Result<i32> {
    move |at| Ok(if at < i128::from(switch) { before } else { after })
}

/// Un décalage que rien ne dit.
fn unreadable(_: i128) -> Result<i32> {
    anyhow::bail!("fuseau illisible")
}

#[test]
fn a_la_main_rien_n_est_jamais_du() {
    let after = utc(0, 7, 0);
    for now in [after, after + 2 * HOUR, after + 4 * HOUR, after + 30 * DAY, u64::MAX] {
        for offset in [0, 60, -300] {
            assert!(!due(&DigestSchedule::Manual, after, now, offset), "à {now}, décalage {offset}");
        }
    }
}

#[test]
fn toutes_les_n_heures_l_echeance_tombe_n_heures_apres_la_derniere_execution() {
    let after = utc(0, 7, 13);
    for offset in [0, 60, -300, 330] {
        assert!(!due(&every(2), after, after + 2 * HOUR - 1, offset), "2 h moins 1 ms, décalage {offset}");
        assert!(due(&every(2), after, after + 2 * HOUR, offset), "2 h, décalage {offset}");
        assert!(!due(&every(4), after, after + 2 * HOUR, offset), "toutes les 4 h, à 2 h, décalage {offset}");
        assert!(!due(&every(4), after, after + 4 * HOUR - 1, offset), "4 h moins 1 ms, décalage {offset}");
        assert!(due(&every(4), after, after + 4 * HOUR, offset), "4 h, décalage {offset}");
    }
}

/// Là où l'heure locale avance d'une heure (décalage +60), 8 h 30 tombe à 7 h 30 UTC.
#[test]
fn chaque_jour_l_heure_se_lit_en_heure_locale() {
    let schedule = daily("08:30");
    // Dernière exécution à 7 h locales.
    let after = utc(0, 6, 0);
    assert!(!due(&schedule, after, utc(0, 7, 29), 60), "8 h 29 locales");
    assert!(!due(&schedule, after, utc(0, 7, 30) - 1, 60), "8 h 30 locales moins 1 ms");
    assert!(due(&schedule, after, utc(0, 7, 30), 60), "8 h 30 locales");
    // L'échéance du jour servie à 8 h 45 locales : 8 h 30 UTC n'en est pas une.
    assert!(!due(&schedule, utc(0, 7, 45), utc(0, 8, 30), 60), "8 h 30 UTC");
}

/// Là où l'heure locale retarde de cinq heures (décalage −300), 8 h 30 tombe à 13 h 30 UTC.
#[test]
fn un_decalage_negatif_repousse_l_echeance_en_utc() {
    let schedule = daily("08:30");
    // Dernière exécution à 7 h locales.
    let after = utc(0, 12, 0);
    assert!(!due(&schedule, after, utc(0, 13, 29), -300), "8 h 29 locales");
    assert!(!due(&schedule, after, utc(0, 13, 30) - 1, -300), "8 h 30 locales moins 1 ms");
    assert!(due(&schedule, after, utc(0, 13, 30), -300), "8 h 30 locales");
    // Dernière exécution à 21 h locales la veille : 3 h 30 UTC, cinq heures du mauvais côté, n'est pas une échéance.
    assert!(!due(&schedule, utc(0, 2, 0), utc(0, 3, 30), -300), "3 h 30 UTC");
}

/// Là où l'heure locale avance de cinq heures et demie (décalage +330), 8 h 30 tombe à 3 h UTC.
#[test]
fn un_decalage_a_la_demi_heure_compte_a_la_minute() {
    let schedule = daily("08:30");
    // Dernière exécution à 7 h locales.
    let after = utc(0, 1, 30);
    assert!(!due(&schedule, after, utc(0, 3, 0) - 1, 330), "8 h 30 locales moins 1 ms");
    assert!(due(&schedule, after, utc(0, 3, 0), 330), "8 h 30 locales");
}

#[test]
fn de_part_et_d_autre_de_minuit_l_echeance_est_celle_du_jour_local() {
    for offset in [0, 60, -300, 330] {
        // Dernière exécution à 23 h 55 le jour J : l'échéance de 23 h 50 est servie.
        let after = local(0, 23, 55, offset);
        let late = daily("23:50");
        assert!(!due(&late, after, local(1, 0, 10, offset), offset), "0 h 10 le lendemain, décalage {offset}");
        assert!(!due(&late, after, local(1, 23, 49, offset), offset), "23 h 49 le lendemain, décalage {offset}");
        assert!(due(&late, after, local(1, 23, 50, offset), offset), "23 h 50 le lendemain, décalage {offset}");
        // Celle de 0 h 10 tombe quinze minutes après, le lendemain.
        let early = daily("00:10");
        assert!(due(&early, after, local(1, 0, 10, offset), offset), "0 h 10, décalage {offset}");
        assert!(!due(&early, after, local(1, 0, 10, offset) - 1, offset), "0 h 10 moins 1 ms, décalage {offset}");
        // Avant minuit, l'heure du jour a passé 23 h 50, mais rien n'est échu depuis 23 h 55.
        assert!(!due(&late, after, local(0, 23, 58, offset), offset), "23 h 58 le jour même, décalage {offset}");
    }
}

/// 8 h 30 locales (décalage +60) tombe à 7 h 30 UTC.
#[test]
fn une_echeance_servie_n_est_plus_due_avant_la_suivante() {
    let schedule = daily("08:30");
    let deadline = utc(0, 7, 30);
    for after in [deadline, deadline + 1, deadline + 3 * MINUTE] {
        // Dont 23 h UTC, minuit à l'heure locale.
        for now in [after, deadline + 4 * HOUR, utc(0, 23, 0) - 1, utc(0, 23, 0), deadline + DAY - 1] {
            assert!(!due(&schedule, after, now, 60), "dernière exécution à {after}, il est {now}");
        }
        assert!(due(&schedule, after, deadline + DAY, 60), "dernière exécution à {after}, le lendemain");
    }
}

#[test]
fn une_echeance_manquee_se_rattrape_aussitot() {
    let schedule = daily("08:30");
    // Il est 7 h locales (décalage +60) : l'échéance du jour n'est pas encore tombée.
    let now = local(2, 7, 0, 60);
    assert!(due(&schedule, local(0, 12, 0, 60), now, 60), "dernière exécution l'avant-veille à midi");
    assert!(due(&schedule, local(1, 8, 30, 60) - 1, now, 60), "dernière exécution juste avant l'échéance de la veille");
    // Témoin : l'échéance de la veille servie, rien n'est dû.
    assert!(!due(&schedule, local(1, 8, 31, 60), now, 60), "dernière exécution la veille à 8 h 31");
}

#[test]
fn une_horloge_reculee_ne_rend_rien_du() {
    let after = utc(1, 9, 0);
    for now in [after - 1, after - 3 * HOUR, after - 2 * DAY, 0] {
        for schedule in [DigestSchedule::Manual, every(2), every(4), daily("08:30"), daily("00:00")] {
            assert!(!due(&schedule, after, now, 60), "{schedule:?}, il est {now}");
        }
    }
    assert!(!due(&every(2), u64::MAX, 0, 0), "dernière exécution à la borne du compteur");
}

/// Au changement d'heure, à la reprise de 4 h locales : chaque échéance se lit avec le
/// décalage de son instant, pas avec celui de la reprise (#1601). Les jours 1 et 2 sont la
/// veille et le jour du changement, qui tombe à 1 h UTC — comme en Europe.
#[test]
fn au_passage_a_l_heure_d_ete_l_echeance_de_la_veille_manquee_est_due() {
    // 29 mars : samedi 8 h 30, lue avec l'heure d'été, paraissait déjà passée à la reprise.
    let summer = zone(utc(2, 1, 0), 60, 120);
    assert!(super::due(&daily("08:30"), local(1, 8, 29, 60), local(2, 4, 0, 120), &summer).unwrap());
}

#[test]
fn au_passage_a_l_heure_d_ete_l_echeance_du_jour_manquee_est_due() {
    // Dimanche 1 h 30 : lue avec l'heure d'été, elle paraissait passée dans la nuit.
    let summer = zone(utc(2, 1, 0), 60, 120);
    assert!(super::due(&daily("01:30"), local(2, 1, 29, 60), local(2, 4, 0, 120), &summer).unwrap());
}

#[test]
fn au_retour_a_l_heure_d_hiver_l_echeance_de_la_veille_servie_n_est_pas_due() {
    // 25 octobre : samedi 8 h 30, lue avec l'heure d'hiver, paraissait encore à venir.
    let winter = zone(utc(2, 1, 0), 120, 60);
    assert!(!super::due(&daily("08:30"), local(1, 8, 31, 120), local(2, 4, 0, 60), &winter).unwrap());
}

#[test]
fn au_retour_a_l_heure_d_hiver_l_echeance_du_jour_servie_n_est_pas_due() {
    // Dimanche 1 h 30 : lue avec l'heure d'hiver, elle paraissait repoussée d'une heure.
    let winter = zone(utc(2, 1, 0), 120, 60);
    assert!(!super::due(&daily("01:30"), local(2, 1, 31, 120), local(2, 4, 0, 60), &winter).unwrap());
}

#[test]
fn au_passage_a_l_heure_d_ete_l_echeance_rattrapee_attend_celle_du_jour() {
    let summer = zone(utc(2, 1, 0), 60, 120);
    // Rattrapée à 4 h 01 : plus rien avant 8 h 30, à l'heure d'été.
    let after = local(2, 4, 1, 120);
    assert!(!super::due(&daily("08:30"), after, local(2, 8, 29, 120), &summer).unwrap());
    assert!(super::due(&daily("08:30"), after, local(2, 8, 30, 120), &summer).unwrap());
}

/// Une heure locale qui n'existe pas tombe à l'instant du changement : servie là, elle attend.
#[test]
fn une_heure_sans_existence_tombe_a_l_instant_du_changement() {
    let summer = zone(utc(2, 1, 0), 60, 120);
    // 2 h 30 n'existe pas le 29 mars : à 2 h, il est 3 h.
    let change = utc(2, 1, 0);
    assert!(super::due(&daily("02:30"), change - 1, change, &summer).unwrap());
    assert!(!super::due(&daily("02:30"), change, change, &summer).unwrap());
}

/// Une heure locale qui existe deux fois tombe à sa première fois.
#[test]
fn une_heure_qui_existe_deux_fois_tombe_a_sa_premiere_fois() {
    let winter = zone(utc(2, 1, 0), 120, 60);
    // 25 octobre, 2 h 30 : la première fois à 0 h 30 UTC, la seconde à 1 h 30.
    assert!(super::due(&daily("02:30"), utc(2, 0, 29), utc(2, 0, 30), &winter).unwrap());
    assert!(!super::due(&daily("02:30"), utc(2, 0, 30), utc(2, 1, 30), &winter).unwrap());
}

#[test]
fn un_decalage_illisible_est_une_erreur_hors_du_rythme_quotidien() {
    let (after, now) = (utc(0, 7, 0), utc(0, 9, 0));
    assert!(super::due(&daily("08:30"), after, now, &unreadable).is_err());
    // Ni à la main, ni aux heures écoulées, ni pour une heure refusée : le décalage ne se lit pas.
    assert!(!super::due(&DigestSchedule::Manual, after, now, &unreadable).unwrap());
    assert!(super::due(&every(2), after, now, &unreadable).unwrap());
    assert!(!super::due(&daily("8h30"), after, now, &unreadable).unwrap());
}

#[test]
fn une_heure_illisible_n_est_jamais_due() {
    // Deux jours sans exécution : toute heure lisible a une échéance manquée.
    let (after, now) = (utc(0, 12, 0), utc(2, 12, 0));
    assert!(due(&daily("08:30"), after, now, 0), "témoin : une heure lisible est due");
    assert!(due(&daily("00:00"), after, now, 0), "témoin : minuit est une heure lisible");
    for at in ["", "8h30", "8:30", "0830", "08:30 ", "24:00", "12:60", "-8:30", "é8:30", "é:30"] {
        assert!(!due(&daily(at), after, now, 0), "«\u{a0}{at}\u{a0}»");
    }
}
