//! Les avis que le moteur donne après coup (#1949) : un message, une modification
//! ou une suppression que le serveur finit par refuser, peut-être dans un canal
//! qu'on a quitté. Tous les autres avis du moteur s'affichent ici aussi, comme, au
//! lancement, celui des messages restés en échec (`unsent.rs`). Le moteur écrit la
//! phrase, le bureau la montre en bandeau.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// L'événement du moteur : une phrase à dire.
pub const TARDIF: &str = "notice";

/// L'avis arrive pendant qu'on tape peut-être : une touche ne l'efface pas avant.
const LISIBLE: Duration = Duration::from_secs(5);

/// Les avis à lire, l'un après l'autre.
#[derive(Clone, Debug, Default)]
pub struct Tardifs {
    avis: VecDeque<String>,
    /// Depuis quand le premier est à l'écran.
    depuis: Option<Instant>,
}

impl Tardifs {
    /// Une phrase qui attend déjà n'est pas redite.
    pub fn recu(&mut self, json: &str, maintenant: Instant) {
        let Ok(avis) = serde_json::from_str::<String>(json) else {
            tracing::warn!("avis du moteur illisible");
            return;
        };
        if !self.avis.contains(&avis) {
            self.avis.push_back(avis);
            self.depuis.get_or_insert(maintenant);
        }
    }

    pub fn phrase(&self) -> Option<&str> {
        self.avis.front().map(String::as_str)
    }

    /// Une touche : l'avis a eu le temps d'être lu, le suivant prend sa place.
    pub fn touche(&mut self, maintenant: Instant) {
        if self.depuis.is_some_and(|depuis| maintenant.duration_since(depuis) >= LISIBLE) {
            self.avis.pop_front();
            self.depuis = (!self.avis.is_empty()).then_some(maintenant);
        }
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::etat::{Appli, Session};

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
    }

    #[test]
    fn l_avis_reste_le_temps_d_etre_lu() {
        let mut tardifs = Tardifs::default();
        let debut = Instant::now();
        let apres = |secondes| debut + Duration::from_secs(secondes);
        tardifs.touche(debut);
        tardifs.recu("\"un\"", debut);
        tardifs.recu("\"deux\"", apres(1));
        tardifs.recu("\"un\"", apres(2));
        tardifs.touche(apres(4));
        assert_eq!(tardifs.phrase(), Some("un"));
        tardifs.touche(apres(5));
        assert_eq!(tardifs.phrase(), Some("deux"));
        // Le deuxième a son temps à lui.
        tardifs.touche(apres(9));
        assert_eq!(tardifs.phrase(), Some("deux"));
        tardifs.touche(apres(10));
        assert_eq!(tardifs.phrase(), None);
        // Le même refus, plus tard, se redit.
        tardifs.recu("\"un\"", apres(20));
        assert_eq!(tardifs.phrase(), Some("un"));
    }

    /// Pendant qu'on écrit ailleurs : la phrase se voit, et la saisie continue.
    #[test]
    fn l_avis_ne_gene_pas_la_saisie() {
        let mut appli = Appli::new();
        let ouverte = Session::Ready {
            user_id: "@agent:exemple.fr".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.session = ouverte;
        appli.recevoir("rooms", r#"{"channels": [{"id": "!a", "name": "alpha", "kind": "team"}]}"#);
        appli.touche(KeyCode::Enter.into());
        let phrase = "Message non envoyé dans « bêta » : le serveur l’a refusé.";
        assert_eq!(appli.recevoir(TARDIF, &serde_json::json!(phrase).to_string()), None);
        for c in "oui".chars() {
            appli.touche(KeyCode::Char(c).into());
        }
        assert_eq!(appli.brouillon, "oui");
        let vu = ecran(&appli);
        assert!(vu.contains(phrase) && vu.contains("Entrée : envoyer"), "{vu}");

        // À la déconnexion, le nom du canal s'en va avec le reste.
        appli.recevoir("session", r#"{"kind": "loggedOut", "kept": false}"#);
        assert!(matches!(appli.session, Session::LoggedOut { .. }));
        assert_eq!(appli.tardifs.phrase(), None);
    }
}
