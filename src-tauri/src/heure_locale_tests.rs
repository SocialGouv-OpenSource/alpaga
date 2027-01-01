//! Essais du décalage local : lu sur le poste, et entre deux lectures de Windows.

use super::*;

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
