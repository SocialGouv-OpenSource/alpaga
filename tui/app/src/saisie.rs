//! Signaler aux autres qu'on écrit (#1076), comme le bureau (`noteTyping`,
//! `src/lib/store.ts`) : dans un canal, pas dans un fil ni en modifiant un
//! message.
//!
//! **Coupé par défaut.** Sur le bureau, « Signaler quand j'écris » est un
//! réglage de l'app, pas du compte : la TUI ne sait pas si on l'y a coupé, et ne
//! doit pas signaler dans ce cas. « t » depuis la liste l'active ici.

use std::time::{Duration, Instant};

/// Un signal toutes les 3 s au plus, comme le SDK.
const RAPPEL: Duration = Duration::from_secs(3);
/// Sans frappe pendant ce temps, on n'écrit plus.
const PAUSE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Default)]
pub struct Signal {
    pub actif: bool,
    en_cours: Option<EnCours>,
}

#[derive(Clone, Debug)]
struct EnCours {
    room_id: String,
    envoye: Instant,
    frappe: Instant,
}

impl Signal {
    /// Le texte du canal a changé. Vrai s'il faut le signaler.
    pub fn frappe(&mut self, room_id: &str, maintenant: Instant) -> bool {
        if !self.actif {
            return false;
        }
        match self.en_cours.as_mut().filter(|e| e.room_id == room_id) {
            Some(en_cours) => {
                en_cours.frappe = maintenant;
                let signaler = maintenant.duration_since(en_cours.envoye) > RAPPEL;
                if signaler {
                    en_cours.envoye = maintenant;
                }
                signaler
            }
            None => {
                self.en_cours = Some(EnCours { room_id: room_id.to_owned(), envoye: maintenant, frappe: maintenant });
                true
            }
        }
    }

    /// Message envoyé, texte vidé, canal quitté : le canal où le dire, si l'on
    /// y avait signalé quelque chose.
    pub fn fin(&mut self) -> Option<String> {
        self.en_cours.take().map(|e| e.room_id)
    }

    /// Quand la saisie en cours prendra fin d'elle-même.
    pub fn echeance(&self) -> Option<Instant> {
        self.en_cours.as_ref().map(|e| e.frappe + PAUSE)
    }

    /// La pause est écoulée : le canal où dire qu'on n'écrit plus.
    pub fn expirer(&mut self, maintenant: Instant) -> Option<String> {
        self.echeance().filter(|echeance| maintenant >= *echeance)?;
        self.fin()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_repete_puis_fini() {
        let debut = Instant::now();
        let a = |secondes| debut + Duration::from_secs(secondes);
        let mut signal = Signal::default();
        assert!(!signal.frappe("!s", debut), "coupé par défaut");
        assert_eq!((signal.echeance(), signal.fin()), (None, None));

        signal.actif = true;
        assert!(signal.frappe("!s", a(0)));
        assert!(!signal.frappe("!s", a(2)), "un seul toutes les 3 s");
        assert!(signal.frappe("!s", a(4)));
        assert_eq!(signal.expirer(a(8)), None);
        assert_eq!(signal.expirer(a(9)).as_deref(), Some("!s"));
        assert_eq!(signal.fin(), None, "dit une seule fois");
    }
}
