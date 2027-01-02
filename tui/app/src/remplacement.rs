//! Un canal remplacé par une nouvelle version (#1150), comme sur le bureau
//! (`ReplacedBanner`) : un bandeau le dit, et Ctrl+N mène à la nouvelle. Le
//! moteur sort l'ancien de la liste quand elle est rejointe ; Alpaga ne le
//! quitte jamais à la place de l'agent.

use ratatui::{style::Stylize, text::Line};

use crate::{
    etat::{Action, Appli, Attendu, Resultat, Vue, Zone},
    vue::groupes,
};

impl Appli {
    /// Le bandeau d'un canal ouvert ; rien s'il n'a pas été remplacé.
    pub(crate) fn bandeau(&self, vue: &Vue) -> Option<Line<'static>> {
        if vue.thread_root.is_some() {
            return None;
        }
        let canal = self.salons.canal(&vue.room_id)?;
        let suite = canal.replaced_by.as_ref()?;
        if self.attendu.as_ref().is_some_and(|a| &a.room_id == suite) {
            return Some(Line::from("Entrée dans la nouvelle version…".yellow()));
        }
        let quoi = if canal.direct() { "Cette conversation a été remplacée" } else { "Ce canal a été remplacé" };
        Some(Line::from(format!("{quoi} par une nouvelle version. {}", groupes(&["Ctrl+N : y aller"])).yellow()))
    }

    /// Ctrl+N : ouvre la nouvelle version, ou la rejoint d'abord. Le moteur sait
    /// par quels serveurs passer : ceux de l'ancien canal.
    pub(crate) fn aller_au_nouveau(&mut self, room_id: &str) -> Option<Action> {
        let suite = self.salons.canal(room_id)?.replaced_by.clone()?;
        if self.salons.canal(&suite).is_some_and(|c| !c.invited) {
            return self.ouvrir_resultat(Resultat { room_id: suite, ..Default::default() });
        }
        // Une demande à la fois.
        if self.on_rejoint() {
            return None;
        }
        self.attendu =
            Some(Attendu { room_id: suite.clone(), entre: false, depuis: Some(room_id.to_owned()), dans: None });
        Some(Action::Rejoindre { room_id: suite, via: Vec::new() })
    }

    /// Ce canal est toujours sous les yeux, sans rien d'ouvert par-dessus : la
    /// nouvelle version peut prendre sa place.
    pub(crate) fn lit_encore(&self, room_id: &str) -> bool {
        self.zone != Zone::Liste
            && self.canal_ouvert.as_ref().is_some_and(|vue| vue.room_id == room_id)
            && self.edition.is_none()
            && self.suppression.is_none()
            && self.jointe.is_none()
            && self.partages.is_none()
            && self.vue_epingles.is_none()
            && self.inviter.is_none()
            && self.position.is_none()
            && self.rappel.is_none()
            && self.vote.is_none()
            && self.adresses.is_none()
            && self.creation.is_none()
            && self.cloture.is_none()
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::{Value, json};

    use super::*;
    use crate::etat::{REJOINT, RESULTATS, Session};

    fn liste(channels: Value, replaced: Value) -> String {
        json!({ "teams": [{ "id": "!e", "name": "Équipe" }], "channels": channels, "replaced": replaced }).to_string()
    }

    fn autre() -> Value {
        json!({ "id": "!autre", "teamIds": ["!e"], "name": "accueil", "kind": "team" })
    }

    fn ancien() -> Value {
        json!({ "id": "!ancien", "name": "projet", "kind": "team", "replacedBy": "!nouveau" })
    }

    fn nouveau() -> Value {
        json!({ "id": "!nouveau", "name": "projet", "kind": "team" })
    }

    fn appli(rooms: &str) -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir("rooms", rooms);
        appli
    }

    /// La nouvelle version pas encore rejointe, l'ancien canal ouvert.
    fn sur_l_ancien() -> Appli {
        let mut appli = appli(&liste(json!([autre(), ancien()]), json!([])));
        appli.ouvrir_resultat(Resultat { room_id: "!ancien".into(), ..Default::default() });
        assert_eq!(appli.zone, Zone::Canal);
        appli
    }

    fn ctrl_n(appli: &mut Appli) -> Option<Action> {
        appli.touche(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL))
    }

    fn ecran(appli: &Appli, largeur: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(largeur, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        let cases: Vec<&str> = terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        cases.chunks(largeur.into()).map(|l| l.concat()).collect::<Vec<_>>().join("\n").replace('\u{a0}', " ")
    }

    fn ouvert(appli: &Appli) -> Option<&str> {
        appli.canal_ouvert.as_ref().map(|vue| vue.room_id.as_str())
    }

    /// Le bandeau, la demande, puis l'ouverture une fois la nouvelle version
    /// dans la liste ; l'ancien n'est pas quitté.
    #[test]
    fn rejoindre_la_nouvelle_version() {
        let mut appli = sur_l_ancien();
        for largeur in [120, 80, 62] {
            let ecran = ecran(&appli, largeur);
            assert!(ecran.contains("Ce canal a été"), "{largeur} : {ecran}");
            assert!(ecran.contains("Ctrl+N : y aller"), "coupé à {largeur} : {ecran}");
        }
        let demande = Action::Rejoindre { room_id: "!nouveau".into(), via: vec![] };
        assert_eq!(ctrl_n(&mut appli), Some(demande.clone()));
        assert!(ecran(&appli, 120).contains("Entrée dans la nouvelle version…"));
        assert_eq!(ctrl_n(&mut appli), None, "une demande à la fois");

        // Refusée : le bandeau revient, et l'on peut réessayer.
        appli.recevoir(crate::etat::AVIS, r#"{"avis": "Canal non rejoint"}"#);
        assert!(ecran(&appli, 120).contains("Ctrl+N : y aller"));
        assert_eq!(ctrl_n(&mut appli), Some(demande));
        assert_eq!(appli.recevoir(REJOINT, "!nouveau"), None, "pas encore dans la liste");
        assert_eq!(
            appli.recevoir("rooms", &liste(json!([autre(), nouveau()]), json!([ancien()]))),
            Some(Action::Ouvrir {
                room_id: "!nouveau".into(),
                thread_root: None,
                fermer: vec![("!ancien".into(), None)]
            })
        );
        assert_eq!((ouvert(&appli), appli.canal.as_deref()), (Some("!nouveau"), Some("!nouveau")));
        assert!(!ecran(&appli, 120).contains("remplacé"));
    }

    /// Passé à autre chose entre-temps : rien ne s'ouvre à la place.
    #[test]
    fn ne_prend_pas_la_place_d_autre_chose() {
        let rejointe = liste(json!([autre(), nouveau()]), json!([ancien()]));
        let mut ailleurs = sur_l_ancien();
        ctrl_n(&mut ailleurs);
        ailleurs.ouvrir_resultat(Resultat { room_id: "!autre".into(), ..Default::default() });
        ailleurs.recevoir(REJOINT, "!nouveau");
        assert_eq!(ailleurs.recevoir("rooms", &rejointe), None);
        assert_eq!(ouvert(&ailleurs), Some("!autre"));

        let mut occupe = sur_l_ancien();
        ctrl_n(&mut occupe);
        occupe.touche(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
        occupe.recevoir(REJOINT, "!nouveau");
        assert_eq!(occupe.recevoir("rooms", &rejointe), None);
        assert!(occupe.jointe.is_some());
        // Toujours là, et la nouvelle version s'ouvre alors tout de suite.
        occupe.touche(KeyCode::Esc.into());
        assert_eq!(ouvert(&occupe), Some("!ancien"));
        assert!(matches!(ctrl_n(&mut occupe), Some(Action::Ouvrir { .. })));
        assert_eq!(ouvert(&occupe), Some("!nouveau"));
    }

    /// Un message d'un canal remplacé et sorti de la liste s'ouvre dans ce canal,
    /// qui garde son nom ; la liste montre sa nouvelle version.
    #[test]
    fn ouvrir_un_message_d_un_canal_sorti_de_la_liste() {
        let mut appli = appli(&liste(json!([autre(), nouveau()]), json!([ancien()])));
        assert_eq!(appli.canal.as_deref(), Some("!autre"));
        for touche in [KeyCode::Char('/'), KeyCode::Char('b'), KeyCode::Enter] {
            appli.touche(touche.into());
        }
        let trouve = json!({ "roomId": "!ancien", "senderName": "Camille", "body": "budget", "ts": 1 });
        appli.recevoir(RESULTATS, &json!({ "texte": "b", "resultats": [trouve] }).to_string());
        let resultats = ecran(&appli, 120);
        assert!(resultats.contains("Camille  projet"), "{resultats}");
        assert_eq!(
            appli.touche(KeyCode::Enter.into()),
            Some(Action::Ouvrir { room_id: "!ancien".into(), thread_root: None, fermer: vec![] })
        );
        let canal = ecran(&appli, 120);
        assert!(canal.contains(" projet ") && canal.contains("Ctrl+N : y aller"), "{canal}");
        // De retour dans la liste, puis à la liste suivante : le curseur est sur la suite.
        appli.touche(KeyCode::Esc.into());
        assert_eq!(appli.canal.as_deref(), Some("!nouveau"));
        assert!(!ecran(&appli, 120).contains("Aucun canal"));
        appli.recevoir("rooms", &liste(json!([autre(), nouveau()]), json!([ancien()])));
        assert_eq!(appli.canal.as_deref(), Some("!nouveau"));
    }

    /// Le canal choisi sort de la liste : le curseur suit sa nouvelle version, dans
    /// une autre équipe s'il le faut.
    #[test]
    fn le_curseur_suit_la_nouvelle_version() {
        let mut appli = sur_l_ancien();
        appli.touche(KeyCode::Esc.into());
        assert_eq!((appli.equipe.as_deref(), appli.canal.as_deref()), (Some(crate::canaux::AUTRES), Some("!ancien")));
        let mut suite = nouveau();
        suite["teamIds"] = json!(["!e"]);
        appli.recevoir("rooms", &liste(json!([autre(), suite]), json!([ancien()])));
        assert_eq!((appli.equipe.as_deref(), appli.canal.as_deref()), (Some("!e"), Some("!nouveau")));
    }

    /// Un canal ordinaire n'a ni bandeau, ni effet de Ctrl+N.
    #[test]
    fn canal_ordinaire() {
        let mut appli = appli(&liste(json!([autre()]), json!([])));
        appli.ouvrir_resultat(Resultat { room_id: "!autre".into(), ..Default::default() });
        assert!(!ecran(&appli, 120).contains("remplacé"));
        assert_eq!(ctrl_n(&mut appli), None);
        assert_eq!((ouvert(&appli), appli.brouillon.as_str()), (Some("!autre"), ""));
    }
}
