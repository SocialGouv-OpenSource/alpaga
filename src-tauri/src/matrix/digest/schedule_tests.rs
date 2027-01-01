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

/// Une lecture du calendrier, comme Windows la rend : la date, puis l'heure à la milliseconde.
fn wall((year, month, day): (u16, u16, u16), (hour, minute, second, millisecond): (u16, u16, u16, u16)) -> WallTime {
    WallTime { year, month, day_of_week: 0, day, hour, minute, second, millisecond }
}

/// Le 21 décembre 2026.
const DATE: (u16, u16, u16) = (2026, 12, 21);

#[test]
fn l_ecart_de_deux_lectures_est_le_decalage_local() {
    let utc = wall(DATE, (12, 0, 0, 0));
    assert_eq!(offset_between(&utc, &wall(DATE, (13, 0, 0, 0))).unwrap(), 60);
    assert_eq!(offset_between(&utc, &wall(DATE, (7, 0, 0, 0))).unwrap(), -300);
    assert_eq!(offset_between(&utc, &wall(DATE, (17, 30, 0, 0))).unwrap(), 330);
    assert_eq!(offset_between(&utc, &wall(DATE, (12, 0, 0, 0))).unwrap(), 0);
}

#[test]
fn l_ecart_se_lit_quand_les_deux_lectures_ne_tombent_pas_le_meme_jour() {
    // L'heure locale a déjà passé le nouvel an.
    assert_eq!(offset_between(&wall((2026, 12, 31), (23, 30, 0, 0)), &wall((2027, 1, 1), (0, 30, 0, 0))).unwrap(), 60);
    // L'heure locale en est encore à la veille.
    assert_eq!(offset_between(&wall((2027, 1, 1), (2, 0, 0, 0)), &wall((2026, 12, 31), (21, 0, 0, 0))).unwrap(), -300);
    // Le mois change, pas l'année.
    assert_eq!(offset_between(&wall((2026, 2, 28), (20, 0, 0, 0)), &wall((2026, 3, 1), (1, 30, 0, 0))).unwrap(), 330);
}

#[test]
fn l_ecart_s_arrondit_a_la_minute() {
    // La seconde lecture vient 7 ms après la première.
    assert_eq!(offset_between(&wall(DATE, (12, 0, 0, 0)), &wall(DATE, (13, 0, 0, 7))).unwrap(), 60);
    // La minute change entre les deux lectures.
    assert_eq!(offset_between(&wall(DATE, (12, 0, 59, 999)), &wall(DATE, (13, 1, 0, 2))).unwrap(), 60);
    // L'horloge recule de 3 ms entre les deux lectures.
    assert_eq!(offset_between(&wall(DATE, (12, 0, 0, 5)), &wall(DATE, (13, 0, 0, 2))).unwrap(), 60);
}

#[test]
fn une_lecture_restee_vide_est_une_erreur_pas_un_decalage_nul() {
    let read = || wall(DATE, (12, 0, 0, 0));
    let empty = WallTime::default;
    for (utc, local) in [(empty(), empty()), (empty(), read()), (read(), empty())] {
        let error = offset_between(&utc, &local).expect_err("une lecture vide est refusée");
        assert!(error.to_string().contains("n'a pas rendu l'heure"), "{error:#}");
    }
}

#[test]
fn un_ecart_d_un_jour_est_une_erreur() {
    let error = offset_between(&wall(DATE, (12, 0, 0, 0)), &wall((2026, 12, 22), (12, 0, 0, 0)))
        .expect_err("aucun fuseau n'est à un jour de l'heure UTC");
    assert!(error.to_string().contains("1440 minutes d'écart"), "{error:#}");
    // Témoin : une minute de moins se lit.
    assert_eq!(offset_between(&wall(DATE, (0, 0, 0, 0)), &wall(DATE, (23, 59, 0, 0))).unwrap(), 1439);
}

/// Le décalage lu sur le poste, comparé à celui que donne la commande `date`.
#[cfg(unix)]
mod poste {
    use std::{
        process::Command,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::super::local_offset_minutes;

    /// Posée sur l'essai quand il se relance sous un autre fuseau : les instants à lire.
    const RELAUNCHED: &str = "ALPAGA_ESSAI_DECALAGE_LOCAL";
    /// Posée sur l'essai relancé qui change de fuseau en route : le fuseau d'arrivée.
    const MOVED: &str = "ALPAGA_ESSAI_FUSEAU_D_ARRIVEE";
    /// Ce que l'essai relancé écrit devant les décalages qu'il a lus.
    const SAID: &str = "decalages-lus=";
    /// Le 15 janvier et le 15 juillet 2026 à midi UTC : là où l'heure d'été existe, leurs décalages diffèrent.
    const WINTER: i128 = 1_768_478_400_000;
    const SUMMER: i128 = 1_784_116_800_000;
    /// La veille de 1970 : un instant avant l'origine du compteur se lit comme un autre.
    const BEFORE_1970: i128 = -86_400_000;
    /// Deux fuseaux qui ne sont pas celui de la CI, avec leurs décalages à ces deux instants :
    /// l'un retarde sur l'heure UTC et passe à l'heure d'été, l'autre avance de cinq heures et demie.
    const ZONES: [(&str, [i32; 2]); 2] = [("America/New_York", [-300, -240]), ("Asia/Kolkata", [330, 330])];

    /// Le décalage que `date` donne à `instant`, sous le fuseau `zone`, ou sous celui du poste.
    fn said_by_date(instant: i128, zone: Option<&str>) -> i32 {
        let seconds = instant.div_euclid(1000).to_string();
        let mut date = Command::new("date");
        #[cfg(target_os = "linux")]
        date.arg("-d").arg(format!("@{seconds}"));
        #[cfg(not(target_os = "linux"))]
        date.arg("-r").arg(&seconds);
        date.arg("+%z");
        if let Some(zone) = zone {
            date.env("TZ", zone);
        }
        let output = date.output().expect("la commande date se lance");
        assert!(output.status.success(), "date a échoué : {}", String::from_utf8_lossy(&output.stderr));
        let text = String::from_utf8(output.stdout).expect("date écrit du texte");
        let (sign, digits) = match text.trim().split_at_checked(1) {
            Some(("+", digits)) => (1, digits),
            Some(("-", digits)) => (-1, digits),
            _ => panic!("date a écrit «\u{a0}{text}\u{a0}»"),
        };
        assert!(
            digits.len() == 4 && digits.bytes().all(|digit| digit.is_ascii_digit()),
            "date a écrit «\u{a0}{text}\u{a0}»"
        );
        sign * (digits[..2].parse::<i32>().unwrap() * 60 + digits[2..].parse::<i32>().unwrap())
    }

    /// Les décalages lus par l'essai `test` de ce module, relancé seul sous le fuseau `zone`
    /// avec la variable `mark` : un processus neuf, parce que le fuseau d'un processus se
    /// lit dans son environnement.
    fn relaunched(test: &str, zone: &str, (mark, value): (&str, &str)) -> Vec<i32> {
        let name = format!("{}::{test}", module_path!());
        let (_, name) = name.split_once("::").expect("le chemin du module commence par la crate");
        // Sous Linux, le lien du noyau vers le programme en cours : il vaut encore quand une
        // autre compilation a remplacé le fichier de l'exécutable d'essai.
        #[cfg(target_os = "linux")]
        let binary = std::path::PathBuf::from("/proc/self/exe");
        #[cfg(not(target_os = "linux"))]
        let binary = std::env::current_exe().expect("le chemin de l'exécutable d'essai");
        let output = Command::new(binary)
            .args([name, "--exact", "--nocapture"])
            .env("TZ", zone)
            .env(mark, value)
            .output()
            .expect("l'exécutable d'essai se relance");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let Some((_, said)) = stdout.split_once(SAID) else {
            panic!("l'essai relancé sous {zone} n'a rien lu : {stdout}{}", String::from_utf8_lossy(&output.stderr));
        };
        said.lines().next().unwrap_or_default().split(',').map(|read| read.parse().expect("un décalage")).collect()
    }

    #[test]
    fn le_decalage_local_est_celui_que_donne_date() {
        if let Ok(instants) = std::env::var(RELAUNCHED) {
            // L'essai relancé : il lit et le dit, la comparaison se fait dans le processus qui l'a lancé.
            let read: Vec<String> = instants
                .split(',')
                .map(|instant| {
                    local_offset_minutes(instant.parse().expect("un instant")).expect("le décalage").to_string()
                })
                .collect();
            println!("{SAID}{}", read.join(","));
            return;
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("une horloge après 1970").as_millis();
        let instants = [i128::try_from(now).expect("des millisecondes sur 128 bits"), WINTER, SUMMER, BEFORE_1970];
        // Sous le fuseau du poste : en UTC, celui de la CI, tout vaut zéro.
        let read: Vec<i32> =
            instants.iter().map(|&instant| local_offset_minutes(instant).expect("le décalage")).collect();
        let said: Vec<i32> = instants.iter().map(|&instant| said_by_date(instant, None)).collect();
        assert_eq!(read, said, "sous le fuseau du poste");
        // Sous deux fuseaux fixes, où un décalage nul ou de signe inversé se voit.
        for (zone, known) in ZONES {
            let said: Vec<i32> = instants.iter().map(|&instant| said_by_date(instant, Some(zone))).collect();
            assert_eq!(said[1..3], known, "témoin : date connaît le fuseau {zone}");
            let given: Vec<String> = instants.iter().map(i128::to_string).collect();
            let read = relaunched("le_decalage_local_est_celui_que_donne_date", zone, (RELAUNCHED, &given.join(",")));
            assert_eq!(read, said, "sous le fuseau {zone}");
        }
    }

    /// Le poste change de fuseau pendant que l'app tourne : le décalage lu ensuite est le nouveau.
    #[test]
    fn le_decalage_suit_un_changement_de_fuseau_sans_relance() {
        if let Ok(to) = std::env::var(MOVED) {
            // L'essai relancé : une première lecture sous le fuseau de départ, puis une sous celui d'arrivée.
            let before = local_offset_minutes(WINTER).expect("le décalage");
            // SAFETY : ce processus ne fait tourner que cet essai, et aucun autre fil n'y lit l'environnement.
            unsafe { std::env::set_var("TZ", to) };
            let after = local_offset_minutes(WINTER).expect("le décalage");
            println!("{SAID}{before},{after}");
            return;
        }
        let [(from, _), (to, _)] = ZONES;
        let said = [said_by_date(WINTER, Some(from)), said_by_date(WINTER, Some(to))];
        assert_ne!(said[0], said[1], "témoin : les deux fuseaux n'ont pas le même décalage");
        let read = relaunched("le_decalage_suit_un_changement_de_fuseau_sans_relance", from, (MOVED, to));
        assert_eq!(read, said, "de {from} à {to}");
    }

    /// Un instant que la libc refuse : l'année ne tient plus dans son calendrier.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn un_instant_que_le_systeme_ne_sait_pas_dater_est_une_erreur() {
        let error =
            super::super::offset_at(std::ffi::c_long::MAX).expect_err("un instant hors du calendrier est refusé");
        assert!(error.to_string().contains("ne sait pas dater"), "{error:#}");
        // Témoin : l'instant le plus lointain que `local_offset_minutes` peut donner se date.
        local_offset_minutes(i128::from(u64::MAX)).expect("le dernier instant du compteur se date");
    }
}
