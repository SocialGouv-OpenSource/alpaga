//! Répondre en citant un message (#1216), comme au bureau (#603) et dans Tchap :
//! « a » sur le message choisi, le texte, puis Entrée. La personne citée est
//! prévenue. Une réponse commencée par canal et par fil : elle attend le retour,
//! comme son brouillon, mais ne survit pas à la fermeture de la TUI.

use serde::{Deserialize, Serialize};

use crate::{
    citations::Citee,
    etat::{Appli, Brouillon},
    messages::Message,
    vue::extrait,
};

/// Le message auquel on répond.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Cite {
    pub event_id: String,
    pub nom: String,
    pub extrait: String,
}

/// Une réponse à envoyer ; refusée, elle revient dans la saisie.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct ReponseCitee {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub texte: String,
    /// Les personnes que le texte mentionne (#1118).
    pub citees: Vec<Citee>,
    pub cite: Cite,
}

impl Appli {
    /// Le message auquel répond la zone de saisie affichée.
    pub fn cite(&self) -> Option<&Cite> {
        self.cites.get(&self.lieu()?)
    }

    /// « a » : la saisie répond au message choisi.
    pub(crate) fn citer(&mut self) {
        let Some(message) = self.en_main().filter(|m| Message::gardable(m)) else { return };
        let Some(event_id) = message.event_id.clone() else { return };
        let cite = Cite { event_id, nom: message.sender_name.clone(), extrait: extrait(&message.body, 60) };
        if let Some(lieu) = self.lieu() {
            self.cites.insert(lieu, cite);
        }
    }

    /// La citation part avec la réponse, ou Échap la retire ; le texte reste.
    pub(crate) fn ne_plus_citer(&mut self) -> Option<Cite> {
        self.cites.remove(&self.lieu()?)
    }

    /// La réponse n'est pas partie : elle revient, si rien d'autre ne s'écrit.
    pub(crate) fn reponse_refusee(&mut self, reponse: ReponseCitee) {
        let ReponseCitee { room_id, thread_root, texte, citees, cite } = reponse;
        let lieu = (room_id.clone(), thread_root.clone());
        if self.lieu().as_ref() == Some(&lieu) {
            if !self.brouillon.is_empty() || self.edition.is_some() {
                return;
            }
            self.brouillon = texte;
            self.citees = citees;
        } else {
            if self.brouillons.get(&lieu).is_some_and(|b| !b.texte.is_empty()) {
                return;
            }
            self.brouillons.insert(lieu.clone(), Brouillon { room_id, thread_root, texte, citees });
        }
        self.cites.entry(lieu).or_insert(cite);
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    use super::*;
    use crate::etat::{AVIS, Action, Session, Zone};

    fn ouverte() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = json!({
            "teams": [{ "id": "!e", "name": "Équipe" }],
            "channels": [{ "id": "!s", "teamIds": ["!e"], "name": "salon", "kind": "team" }],
        });
        appli.recevoir("rooms", &rooms.to_string());
        appli.touche(KeyCode::Enter.into());
        let message = |id: &str, nom: &str, corps: &str, kind: &str| json!({ "id": id, "eventId": id, "sender": "@x:s", "senderName": nom, "body": corps, "ts": 1u64, "kind": kind });
        let items = [
            message("$supprime", "Dominique", "", "redacted"),
            message("$question", "Camille", "On se voit à 14 h ?", "text"),
        ];
        appli.recevoir("timeline", &json!({ "roomId": "!s", "threadRoot": null, "items": items }).to_string());
        appli
    }

    fn touche(appli: &mut Appli, code: KeyCode) -> Option<Action> {
        appli.touche(code.into())
    }

    /// L'action, sans la fin du signal « écrit » qui peut la suivre.
    fn envoi(action: Option<Action>) -> Action {
        match action {
            Some(Action::Suite(suite)) => suite.into_iter().next().unwrap(),
            action => action.expect("rien d'envoyé"),
        }
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(110, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
    }

    fn reponse(texte: &str) -> ReponseCitee {
        let cite = Cite { event_id: "$question".into(), nom: "Camille".into(), extrait: "On se voit à 14 h ?".into() };
        ReponseCitee { room_id: "!s".into(), thread_root: None, texte: texte.into(), citees: vec![], cite }
    }

    #[test]
    fn repondre_au_message_choisi() {
        let mut appli = ouverte();
        // Sans message choisi, « a » s'écrit.
        touche(&mut appli, KeyCode::Char('a'));
        assert_eq!((appli.brouillon.as_str(), appli.cite()), ("a", None));
        touche(&mut appli, KeyCode::Backspace);

        touche(&mut appli, KeyCode::Up);
        assert!(ecran(&appli).contains("a : répondre"));
        touche(&mut appli, KeyCode::Char('a'));
        assert_eq!(appli.brouillon, "");
        let vu = ecran(&appli);
        assert!(vu.contains("Répondre à Camille : On se voit à 14 h ?"), "{vu}");
        // Une réponse vide n'ouvre pas le fil du message choisi.
        assert_eq!(touche(&mut appli, KeyCode::Enter), None);
        assert_eq!(appli.zone, Zone::Canal);
        // Les lettres s'écrivent : « 1 » et « e » n'agissent plus sur le message.
        for c in "1 er étage".chars() {
            touche(&mut appli, KeyCode::Char(c));
        }
        assert_eq!(envoi(touche(&mut appli, KeyCode::Enter)), Action::Repondre(reponse("1 er étage")));
        assert_eq!((appli.cite(), appli.message_choisi(), appli.brouillon.as_str()), (None, None, ""));
        // La suivante ne cite plus rien.
        appli.coller("ok");
        assert!(matches!(envoi(touche(&mut appli, KeyCode::Enter)), Action::Envoyer { .. }));
    }

    #[test]
    fn echap_retire_la_citation_et_garde_le_texte() {
        let mut appli = ouverte();
        touche(&mut appli, KeyCode::Up);
        touche(&mut appli, KeyCode::Char('a'));
        appli.coller("oui");
        touche(&mut appli, KeyCode::Esc);
        assert_eq!((appli.cite(), appli.brouillon.as_str(), appli.zone), (None, "oui", Zone::Canal));

        // Un message supprimé ne se cite pas.
        touche(&mut appli, KeyCode::Backspace);
        touche(&mut appli, KeyCode::Backspace);
        touche(&mut appli, KeyCode::Backspace);
        touche(&mut appli, KeyCode::Up);
        assert_eq!(appli.message_choisi().unwrap().kind, "redacted");
        touche(&mut appli, KeyCode::Char('a'));
        assert_eq!(appli.cite(), None);
    }

    /// Quitter le canal garde la réponse commencée ; un refus la rend.
    #[test]
    fn elle_attend_le_retour_et_revient_d_un_refus() {
        let mut appli = ouverte();
        touche(&mut appli, KeyCode::Up);
        touche(&mut appli, KeyCode::Char('a'));
        appli.coller("oui");
        appli.zone = Zone::Liste;
        assert_eq!(appli.cite(), None);
        appli.zone = Zone::Canal;
        assert_eq!(appli.cite(), Some(&reponse("").cite));

        assert_eq!(envoi(touche(&mut appli, KeyCode::Enter)), Action::Repondre(reponse("oui")));
        let refus = json!({ "avis": "Réponse non envoyée : réseau", "reponse": reponse("oui") });
        appli.recevoir(AVIS, &refus.to_string());
        assert_eq!((appli.brouillon.as_str(), appli.cite()), ("oui", Some(&reponse("").cite)));
        assert!(ecran(&appli).contains("Réponse non envoyée"));
    }
}
