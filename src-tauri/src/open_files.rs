//! Mac et Linux : la limite des fichiers ouverts, relevée au lancement (#858).
//!
//! Un processus a deux limites : la douce, qui s'applique, et la dure, jusqu'à
//! laquelle il peut relever la douce sans droit particulier. Une app lancée
//! depuis le Finder reçoit une limite douce de 256 fichiers ouverts à la fois,
//! connexions au réseau comprises. À la première connexion d'un compte chargé,
//! c'est trop peu, et le système répond « Too many open files » :
//!
//! - la base locale : le SDK ouvre jusqu'à quatre connexions par cœur pour
//!   chacune de ses bases SQLite (état, chiffrement, événements, médias),
//!   chacune avec son journal, et les garde pour la séance ;
//! - l'index de recherche : il ne garde aucun fichier ouvert (chaque segment
//!   est lu en entier puis refermé), mais l'écriture d'un segment en ouvre une
//!   dizaine le temps de l'écrire ;
//! - les requêtes en cours, une connexion chacune.
//!
//! L'app relève donc la limite douce une fois, avant d'ouvrir quoi que ce
//! soit. Windows n'a pas cette limite : ce module n'est compilé que pour Mac
//! et Linux (`lib.rs`).
//!
//! Sans la crate `libc`, comme `storage.rs` : deux fonctions du système.

use std::ffi::c_int;

/// Ce que [`raise`] a fait, pour le journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// La limite douce est passée de `from` à `to`.
    Raised { from: u64, to: u64 },
    /// Elle suffisait déjà, ou la limite dure ne permet pas mieux.
    Kept(u64),
    /// Le système a refusé : la limite reste à `soft`.
    Refused { soft: u64, error: i32 },
}

impl Outcome {
    /// La ligne du journal. Un refus n'empêche pas l'app de marcher : il
    /// explique d'avance des erreurs « Too many open files ».
    pub fn log(self) {
        match self {
            Self::Raised { from, to } => tracing::info!("fichiers ouverts : limite relevée de {from} à {to}"),
            Self::Kept(soft) => tracing::info!("fichiers ouverts : limite laissée à {soft}"),
            Self::Refused { soft, error } => {
                tracing::warn!("fichiers ouverts : limite impossible à relever, elle reste à {soft} (erreur {error})")
            }
        }
    }
}

/// La limite douce visée. C'est `OPEN_MAX` de macOS, qui refuse plus haut
/// (`man setrlimit`) ; sous Linux, la limite dure dépasse souvent le million,
/// et des programmes parcourent tous les numéros possibles : même plafond.
/// Quarante fois la limite du Finder, et loin au-dessus de ce qu'un compte
/// chargé demande.
const WANTED: u64 = 10_240;

/// La nouvelle limite douce, ou `None` s'il n'y a rien à relever : jamais
/// au-delà de la limite dure, et jamais vers le bas.
fn target(soft: u64, hard: u64) -> Option<u64> {
    let wanted = WANTED.min(hard);
    (wanted > soft).then_some(wanted)
}

/// `struct rlimit` : deux `rlim_t`, des entiers de 64 bits sans signe sur
/// macOS comme sous Linux 64 bits.
#[repr(C)]
struct RLimit {
    soft: u64,
    hard: u64,
}

// Un Linux 32 bits a un `rlim_t` de 32 bits : la structure serait fausse.
const _: () = assert!(size_of::<std::ffi::c_ulong>() == 8, "open_files.rs attend un rlim_t de 64 bits");

/// Le nombre de fichiers ouverts, dans `<sys/resource.h>`.
#[cfg(target_os = "macos")]
const RLIMIT_NOFILE: c_int = 8;
#[cfg(target_os = "linux")]
const RLIMIT_NOFILE: c_int = 7;

unsafe extern "C" {
    fn getrlimit(resource: c_int, limit: *mut RLimit) -> c_int;
    fn setrlimit(resource: c_int, limit: *const RLimit) -> c_int;
}

/// Les limites du processus : (douce, dure).
fn limits() -> std::io::Result<(u64, u64)> {
    let mut limit = RLimit { soft: 0, hard: 0 };
    // SAFETY : `limit` est une `struct rlimit` valide, que l'appel remplit.
    if unsafe { getrlimit(RLIMIT_NOFILE, &mut limit) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok((limit.soft, limit.hard))
}

/// Relève la limite douce des fichiers ouverts. À appeler une fois, au tout
/// début du lancement ; le résultat part au journal quand celui-ci est prêt
/// ([`Outcome::log`]).
pub fn raise() -> Outcome {
    let errno = |e: std::io::Error| e.raw_os_error().unwrap_or(0);
    let (soft, hard) = match limits() {
        Ok(limits) => limits,
        Err(e) => return Outcome::Refused { soft: 0, error: errno(e) },
    };
    let Some(wanted) = target(soft, hard) else {
        return Outcome::Kept(soft);
    };
    let limit = RLimit { soft: wanted, hard };
    // SAFETY : `limit` est une `struct rlimit` valide, que l'appel ne fait que lire.
    if unsafe { setrlimit(RLIMIT_NOFILE, &limit) } != 0 {
        return Outcome::Refused { soft, error: errno(std::io::Error::last_os_error()) };
    }
    Outcome::Raised { from: soft, to: wanted }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_limite_visee_ne_depasse_pas_la_dure_et_ne_baisse_jamais() {
        // Le Finder : 256, sans limite dure (macOS l'écrit 2⁶³ − 1, Linux 2⁶⁴ − 1).
        assert_eq!(target(256, (1 << 63) - 1), Some(WANTED));
        assert_eq!(target(1024, u64::MAX), Some(WANTED));
        // Une limite dure basse : on s'y arrête.
        assert_eq!(target(256, 4096), Some(4096));
        // Déjà assez, ou plus : rien ne bouge.
        assert_eq!(target(WANTED, u64::MAX), None);
        assert_eq!(target(1_048_576, u64::MAX), None);
        assert_eq!(target(256, 256), None);
    }

    /// La variable qui fait jouer [`enfant_au_dela_de_256_fichiers`].
    const CHILD: &str = "ALPAGA_ESSAI_FICHIERS_OUVERTS";

    /// Ouvre `count` fichiers à la fois, ou dit à combien le système a refusé.
    fn open_many(count: usize) -> Result<Vec<std::fs::File>, (usize, std::io::Error)> {
        let exe = std::env::current_exe().expect("chemin de l'essai");
        (0..count).map(|i| std::fs::File::open(&exe).map_err(|e| (i, e))).collect()
    }

    /// Comme une app lancée depuis le Finder : 256 fichiers, puis le
    /// relèvement, puis plus de 256 fichiers ouverts à la fois.
    ///
    /// Dans un processus à part, lancé par l'essai suivant : abaisser la
    /// limite ici ferait échouer les essais qui tournent en même temps. Sans
    /// la variable, l'essai ne fait rien, même avec `--ignored`.
    #[test]
    #[ignore = "joué dans un processus à part par au_dela_de_256_fichiers_apres_le_relevement"]
    fn enfant_au_dela_de_256_fichiers() {
        if std::env::var_os(CHILD).is_none() {
            return;
        }
        let (_, hard) = limits().expect("limites lues");
        let finder = RLimit { soft: 256, hard };
        // SAFETY : une `struct rlimit` valide, que l'appel ne fait que lire.
        assert_eq!(unsafe { setrlimit(RLIMIT_NOFILE, &finder) }, 0, "limite abaissée à 256");

        // Sans le relèvement, c'est l'erreur du ticket.
        let (opened, error) = open_many(300).expect_err("300 fichiers refusés à 256");
        assert!(opened < 256, "{opened} fichiers ouverts malgré la limite");
        assert!(error.to_string().contains("Too many open files"), "{error}");

        let wanted = WANTED.min(hard);
        assert_eq!(raise(), Outcome::Raised { from: 256, to: wanted });
        assert_eq!(limits().expect("limites lues"), (wanted, hard));
        // Un second appel ne change rien.
        assert_eq!(raise(), Outcome::Kept(wanted));

        let files = open_many(300).unwrap_or_else(|(opened, e)| panic!("refus au fichier {opened} : {e}"));
        assert_eq!(files.len(), 300);
    }

    #[test]
    fn au_dela_de_256_fichiers_apres_le_relevement() {
        let child = std::process::Command::new(std::env::current_exe().expect("chemin de l'essai"))
            .args(["--exact", "open_files::tests::enfant_au_dela_de_256_fichiers", "--ignored", "--test-threads=1"])
            .env(CHILD, "1")
            .output()
            .expect("essai enfant lancé");
        let stdout = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&child.stderr)
        );
    }
}
