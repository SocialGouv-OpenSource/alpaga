//! Répondre en citant un message (#1216), comme au bureau (#603) et dans Tchap :
//! « a » sur le message choisi, le texte, puis Entrée. La personne citée est
//! prévenue. Une réponse commencée par canal et par fil : elle attend le retour,
//! comme son brouillon, mais ne survit pas à la fermeture de la TUI.

use serde::{Deserialize, Serialize};

use crate::{
    citations::Citee,
    etat::{Action, Appli, Brouillon},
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
        let cite =
            Cite { event_id, nom: message.sender_name.clone(), extrait: extrait(&message.texte_lisible(false), 60) };
        if let Some(lieu) = self.lieu() {
            self.cites.insert(lieu, cite);
        }
    }

    /// La citation part avec la réponse, ou Échap la retire ; le texte reste.
    pub(crate) fn ne_plus_citer(&mut self) -> Option<Cite> {
        self.cites.remove(&self.lieu()?)
    }

    /// La réponse n'est pas partie : elle revient, et sa citation aussi, sauf si
    /// la saisie en a une autre.
    pub(crate) fn reponse_refusee(&mut self, reponse: ReponseCitee) -> Option<Action> {
        let ReponseCitee { room_id, thread_root, texte, citees, cite } = reponse;
        self.cites.entry((room_id.clone(), thread_root.clone())).or_insert(cite);
        self.rendre_le_texte(Brouillon { room_id, thread_root, texte, citees })
    }

    /// Remet dans sa saisie un texte qui n'est pas parti, comme au bureau : devant
    /// ce qui s'y est tapé depuis, et derrière les textes déjà revenus. Rend le
    /// brouillon à garder, si sa saisie n'est pas à l'écran.
    pub(crate) fn rendre_le_texte(&mut self, message: Brouillon) -> Option<Action> {
        let Brouillon { room_id, thread_root, texte, citees } = message;
        let lieu = (room_id.clone(), thread_root.clone());
        let ici = self.lieu().as_ref() == Some(&lieu) && self.edition.is_none();
        let curseur = self.curseur();
        let (tape, mut toutes) = if ici {
            (std::mem::take(&mut self.brouillon), std::mem::take(&mut self.citees))
        } else {
            self.brouillons.get(&lieu).map(|b| (b.texte.clone(), b.citees.clone())).unwrap_or_default()
        };
        // Retouché ou envoyé depuis, un texte revenu ne compte plus : il est à l'agent.
        let revenu = self.revenus.get(&lieu).filter(|r| {
            tape.strip_prefix(r.as_str()).is_some_and(|suite| suite.is_empty() || suite.starts_with("\n\n"))
        });
        let (tete, depuis) = match revenu {
            Some(revenu) => (format!("{revenu}\n\n{texte}"), tape[revenu.len()..].trim_start_matches('\n')),
            None => (texte, tape.as_str()),
        };
        let depuis_vide = depuis.trim().is_empty();
        let entier = if depuis_vide { tete.clone() } else { format!("{tete}\n\n{depuis}") };
        toutes.extend(citees);
        self.revenus.insert(lieu.clone(), tete);
        if ici {
            // La liste des mentions sait où commence le nom tapé : il a reculé. Dans un
            // texte déjà revenu, elle se ferme : choisir effacerait ce qui vient d'arriver.
            let recule = tape.len() - depuis.len();
            self.proposition = self.proposition.take().filter(|p| p.debut >= recule);
            if let Some(proposition) = self.proposition.as_mut() {
                proposition.debut = (proposition.debut + entier.len()).saturating_sub(tape.len());
            }
            // Le curseur reste où l'agent écrit : dans un texte déjà revenu, qui n'a pas
            // bougé, ou aussi loin de la fin.
            let fin = entier.len();
            self.brouillon = entier;
            if curseur < recule {
                self.placer_le_curseur(curseur);
            } else if depuis_vide {
                self.placer_le_curseur(fin);
            }
            self.citees = toutes;
            return None;
        }
        let brouillon = Brouillon { room_id, thread_root, texte: entier, citees: toutes };
        self.brouillons.insert(lieu, brouillon.clone());
        Some(Action::GarderBrouillon(brouillon))
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    use super::*;
    use crate::etat::{AVIS, Session, Zone};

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
        let refus =
            json!({ "avis": "Réponse non envoyée : réseau", "reponse": reponse("oui"), "auteur": "@agent:serveur" });
        appli.recevoir(AVIS, &refus.to_string());
        assert_eq!((appli.brouillon.as_str(), appli.cite()), ("oui", Some(&reponse("").cite)));
        assert!(ecran(&appli).contains("Réponse non envoyée"));
    }

    /// Un refus peut venir des secondes après : rien de ce qui s'est tapé ne se
    /// perd, et des refus de suite reviennent dans l'ordre des messages.
    #[test]
    fn un_texte_refuse_revient_devant() {
        let refuser = |appli: &mut Appli, fil: Option<&str>, texte: &str, auteur: &str| {
            let message = Brouillon {
                room_id: "!s".into(),
                thread_root: fil.map(Into::into),
                texte: texte.into(),
                citees: vec![],
            };
            let refus = json!({ "avis": "Message non envoyé : réseau", "message": message, "auteur": auteur });
            appli.recevoir(AVIS, &refus.to_string())
        };
        let moi = "@agent:serveur";
        let mut appli = ouverte();
        appli.coller("trois");
        assert_eq!(refuser(&mut appli, None, "un", moi), None);
        refuser(&mut appli, None, "deux", moi);
        assert_eq!(appli.brouillon, "un\n\ndeux\n\ntrois");
        // Le texte revenu, continué à la suite, est à l'agent : il ne se coupe pas.
        touche(&mut appli, KeyCode::Enter);
        refuser(&mut appli, None, "oui", moi);
        appli.coller(", merci");
        refuser(&mut appli, None, "bonjour", moi);
        assert_eq!(appli.brouillon, "bonjour\n\noui, merci");

        // Une autre saisie : son texte attend, gardé pour le lancement suivant.
        let Some(Action::GarderBrouillon(garde)) = refuser(&mut appli, Some("$fil"), "plus tard", moi) else {
            panic!("à garder")
        };
        assert_eq!(
            (garde.texte.as_str(), &garde),
            ("plus tard", &appli.brouillons[&("!s".into(), Some("$fil".into()))])
        );

        // Écrit sous un autre compte, il n'arrive pas chez celui-ci.
        refuser(&mut appli, None, "ailleurs", "@autre:serveur");
        assert_eq!(appli.brouillon, "bonjour\n\noui, merci");
        assert!(appli.avis.is_some());
    }

    /// Pendant une modification, il attend qu'elle finisse.
    #[test]
    fn un_texte_refuse_attend_la_fin_d_une_modification() {
        let mut appli = ouverte();
        appli.edition = Some(Default::default());
        appli.brouillon = "corrigé".into();
        let refus = json!({
            "avis": "Message non envoyé : réseau", "auteur": "@agent:serveur",
            "message": { "room_id": "!s", "thread_root": null, "texte": "bonjour", "citees": [] },
        });
        assert!(appli.recevoir(AVIS, &refus.to_string()).is_some());
        assert_eq!(appli.brouillon, "corrigé");
        touche(&mut appli, KeyCode::Esc);
        assert_eq!((appli.brouillon.as_str(), appli.edition.is_none()), ("bonjour", true));
    }

    /// La liste des mentions suit le nom, que le texte revenu a fait reculer.
    #[test]
    fn un_texte_refuse_recule_la_mention() {
        let mut appli = ouverte();
        appli.brouillon = "voir @cam".into();
        appli.proposition = Some(crate::mentionner::Proposition { debut: 5, ..Default::default() });
        appli.rendre_le_texte(Brouillon { room_id: "!s".into(), texte: "été".into(), ..Default::default() });
        let debut = appli.proposition.as_ref().unwrap().debut;
        assert_eq!(&appli.brouillon[debut..], "@cam");

        // Dans un texte déjà revenu, elle se ferme : choisir un nom effacerait le suivant.
        let mut appli = ouverte();
        appli.rendre_le_texte(Brouillon { room_id: "!s".into(), texte: "voir @cam".into(), ..Default::default() });
        appli.proposition = Some(crate::mentionner::Proposition { debut: 5, ..Default::default() });
        appli.rendre_le_texte(Brouillon { room_id: "!s".into(), texte: "à l'été 27".into(), ..Default::default() });
        assert_eq!((appli.brouillon.as_str(), appli.proposition), ("voir @cam\n\nà l'été 27", None));
    }
}
