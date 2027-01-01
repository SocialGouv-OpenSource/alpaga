//! Dire que la synchronisation est coupée (#1764), comme le bureau (`panne.ts`,
//! et `onSyncStatus` dans `src/lib/store.ts`) : mêmes délais, mêmes phrases.

use std::{
    net::UdpSocket,
    time::{Duration, Instant},
};

use crate::etat::Session;

/// Les événements du moteur : la synchronisation marche ou non, et sa relance
/// après une veille ou un changement de réseau.
pub const STATUT: &str = "sync-status";
pub const REPRISE: &str = "sync-resuming";

/// Une coupure plus courte ne se dit pas : la synchronisation repart seule.
const DELAI: Duration = Duration::from_secs(15);
/// Une reprise plus courte non plus : le serveur répond souvent avant.
const DELAI_REPRISE: Duration = Duration::from_secs(1);

/// Les adresses sondées par le moteur (`wake.rs`), réservées à la documentation.
/// Rien ne leur est envoyé : le système dit seulement s'il connaît une route.
const SONDES: [(&str, &str); 2] = [("0.0.0.0:0", "203.0.113.1:9"), ("[::]:0", "[2001:db8::1]:9")];

/// Le système ne connaît aucun réseau. L'inverse ne prouve rien : c'est alors le
/// serveur qui ne répond pas.
pub fn sans_reseau() -> bool {
    !SONDES.iter().any(|(ici, la)| UdpSocket::bind(ici).is_ok_and(|prise| prise.connect(la).is_ok()))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cause {
    Reseau,
    Serveur,
}

#[derive(Clone, Debug, Default)]
pub struct Panne {
    /// Ce qui est à l'écran.
    dite: Option<Cause>,
    /// Quand la dire, ou revoir sa cause si elle est déjà dite.
    echeance: Option<Instant>,
    reprise: Option<Reprise>,
}

#[derive(Clone, Debug)]
struct Reprise {
    raison: &'static str,
    /// Absente une fois la reprise à l'écran.
    echeance: Option<Instant>,
}

impl Panne {
    /// La synchronisation marche, ou tombe. Une panne redite ne repousse pas
    /// l'échéance.
    pub fn statut(&mut self, json: &str, maintenant: Instant) {
        match json {
            "true" => (self.dite, self.echeance) = (None, None),
            "false" => {
                self.echeance.get_or_insert(maintenant + DELAI);
            }
            _ => tracing::warn!("état de la synchronisation illisible"),
        }
    }

    /// Le moteur relance la synchronisation (`"veille"`, `"reseau"`), ou a fini (`null`).
    pub fn reprise(&mut self, json: &str, maintenant: Instant) {
        let raison = match json {
            "\"veille\"" => Some("Sortie de veille"),
            "\"reseau\"" => Some("Nouveau réseau"),
            _ => None,
        };
        self.reprise = raison.map(|raison| Reprise { raison, echeance: Some(maintenant + DELAI_REPRISE) });
    }

    /// Quand l'écran aura autre chose à dire, sans autre événement.
    pub fn echeance(&self) -> Option<Instant> {
        self.echeance.into_iter().chain(self.reprise.as_ref().and_then(|r| r.echeance)).min()
    }

    /// L'heure a passé : la panne se dit, et sa cause se revoit tant qu'elle dure.
    pub fn avancer(&mut self, maintenant: Instant, sans_reseau: impl Fn() -> bool) {
        if self.echeance.is_some_and(|echeance| maintenant >= echeance) {
            self.dite = Some(if sans_reseau() { Cause::Reseau } else { Cause::Serveur });
            self.echeance = Some(maintenant + DELAI);
        }
        if let Some(reprise) = self.reprise.as_mut().filter(|r| r.echeance.is_some_and(|e| maintenant >= e)) {
            reprise.echeance = None;
        }
    }

    /// La phrase à afficher, dans une session ouverte ou qui s'ouvre.
    pub fn phrase(&self, session: &Session) -> Option<String> {
        let ouverte = match session {
            Session::Ready { .. } => true,
            Session::Syncing { .. } => false,
            _ => return None,
        };
        let Some(cause) = self.dite else {
            let reprise = self.reprise.as_ref().filter(|r| ouverte && r.echeance.is_none())?;
            return Some(format!("{}\u{a0}: mise à jour des messages…", reprise.raison));
        };
        let phrase = match (cause, ouverte) {
            (Cause::Reseau, true) => {
                "Pas de réseau\u{a0}: les nouveaux messages n’arrivent plus. Vérifiez la connexion de votre appareil, Alpaga reprendra de lui-même."
            }
            (Cause::Serveur, true) => {
                "Connexion au serveur Tchap perdue\u{a0}: les nouveaux messages n’arrivent plus. Alpaga réessaie de lui-même."
            }
            (Cause::Reseau, false) => {
                "Pas de réseau. Vérifiez la connexion de votre appareil\u{a0}: Alpaga s’ouvrira à son retour."
            }
            (Cause::Serveur, false) => {
                "Le serveur Tchap ne répond pas. Alpaga réessaie de lui-même et s’ouvrira à son retour."
            }
        };
        Some(phrase.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    use super::*;
    use crate::etat::Appli;

    fn ouverte() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli
    }

    /// Le temps passe jusqu'à l'échéance annoncée.
    fn attendre(appli: &mut Appli, sans_reseau: bool) -> Instant {
        let echeance = appli.panne.echeance().expect("une échéance");
        appli.panne.avancer(echeance, || sans_reseau);
        echeance
    }

    fn ecran(appli: &Appli, largeur: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(largeur, 12)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        let ecran: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        ecran.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Dite au bout de quinze secondes, même redite entre-temps, jusqu'au retour.
    #[test]
    fn une_panne_se_dit_puis_s_efface() {
        let mut appli = ouverte();
        let debut = Instant::now();
        appli.recevoir(STATUT, "false");
        appli.panne.avancer(debut + Duration::from_secs(14), || false);
        appli.panne.statut("false", debut + Duration::from_secs(14));
        assert!(!ecran(&appli, 200).contains("perdue"), "trop tôt");

        let dite = attendre(&mut appli, false);
        assert!(dite < debut + Duration::from_secs(16), "l'échéance a reculé");
        let vu = ecran(&appli, 200);
        assert!(vu.contains("Connexion au serveur Tchap perdue") && vu.contains("q : quitter"), "{vu}");
        // Sur un écran étroit, la phrase se lit en entier.
        assert!(ecran(&appli, 60).contains("Alpaga réessaie de lui-même."));

        // La cause se revoit tant que la panne dure.
        attendre(&mut appli, true);
        assert!(ecran(&appli, 200).contains("Pas de réseau"));
        // Un avis ne la cache pas.
        appli.recevoir(crate::etat::AVIS, &json!({"avis": "Message non envoyé"}).to_string());
        let vu = ecran(&appli, 200);
        assert!(vu.contains("Pas de réseau") && vu.contains("Message non envoyé"), "{vu}");

        appli.recevoir(STATUT, "true");
        assert_eq!((appli.panne.phrase(&appli.session), appli.panne.echeance()), (None, None));
    }

    #[test]
    fn une_courte_coupure_ne_se_dit_pas() {
        let mut appli = ouverte();
        appli.recevoir(STATUT, "false");
        appli.recevoir(STATUT, "true");
        appli.recevoir(REPRISE, "\"veille\"");
        appli.recevoir(REPRISE, "null");
        assert_eq!((appli.panne.phrase(&appli.session), appli.panne.echeance()), (None, None));
    }

    /// Une reprise qui dure se dit, sauf pendant une panne.
    #[test]
    fn une_reprise_se_dit() {
        let mut appli = ouverte();
        appli.recevoir(REPRISE, "\"reseau\"");
        assert_eq!(appli.panne.phrase(&appli.session), None);
        attendre(&mut appli, false);
        assert!(ecran(&appli, 200).contains("Nouveau réseau : mise à jour des messages…"));
        assert_eq!(appli.panne.echeance(), None);
        appli.recevoir(STATUT, "false");
        attendre(&mut appli, false);
        assert!(ecran(&appli, 200).contains("Connexion au serveur Tchap perdue"));
    }

    /// Au lancement, l'attente a sa phrase ; un compte fermé emporte sa panne.
    #[test]
    fn elle_suit_la_session() {
        let mut appli = Appli::new();
        appli.recevoir("session", r#"{"kind": "syncing", "userId": "@agent:serveur"}"#);
        appli.recevoir(STATUT, "false");
        attendre(&mut appli, false);
        assert!(ecran(&appli, 200).contains("Le serveur Tchap ne répond pas."), "{}", ecran(&appli, 200));
        appli.recevoir("session", r#"{"kind": "loggedOut"}"#);
        assert!(!ecran(&appli, 200).contains("ne répond pas"));
        appli.session = ouverte().session;
        assert_eq!((appli.panne.phrase(&appli.session), appli.panne.echeance()), (None, None));
    }
}
