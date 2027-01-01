//! La vue « Fils » d'une équipe (#1650), avec les règles du bureau (#1643) : les
//! fils de l'équipe ouverte et des conversations privées. Une ligne nomme les
//! autres équipes où un fil attend.

use alpaga_moteur::model::NotifyMode;
use crossterm::event::{KeyCode, KeyEvent};

use crate::{
    canaux::{AUTRES, Canal, Equipe},
    etat::{Action, Appli, FilSuivi, Resultat},
};

impl Appli {
    /// Le canal qui dit de quelle équipe est un fil : un canal remplacé suit sa
    /// nouvelle version (#1139).
    fn canal_du_fil(&self, fil: &FilSuivi) -> Option<&Canal> {
        self.salons.canal(self.salons.a_sa_place(&fil.room_id)).or_else(|| self.salons.canal(&fil.room_id))
    }

    /// Ce fil se voit-il depuis l'équipe ouverte ? Celui qui n'est dans aucune
    /// équipe affichée se voit de partout : il ne se verrait plus nulle part.
    fn fil_d_ici(&self, fil: &FilSuivi, equipes: &[Equipe]) -> bool {
        let (Some(ici), Some(canal)) = (&self.equipe, self.canal_du_fil(fil)) else { return true };
        canal.dans(ici) || !equipes.iter().any(|e| canal.dans(&e.id))
    }

    /// Les fils que la vue montre, non lus d'abord.
    pub(crate) fn fils_affiches(&self) -> Vec<&FilSuivi> {
        let equipes = self.salons.equipes();
        let tous = self.fils.iter().flat_map(|liste| &liste.fils);
        tous.filter(|fil| self.fil_d_ici(fil, &equipes)).collect()
    }

    /// Les autres équipes où un fil attend. Un canal en sourdine n'y compte pas (#378).
    pub(crate) fn equipes_aux_fils_non_lus(&self) -> Vec<String> {
        let equipes = self.salons.equipes();
        let tous = self.fils.iter().flat_map(|liste| &liste.fils);
        let ailleurs: Vec<&Canal> = tous
            .filter(|fil| fil.unread && !self.fil_d_ici(fil, &equipes))
            .filter_map(|fil| self.canal_du_fil(fil))
            .filter(|canal| !matches!(canal.notify, Some(NotifyMode::Mute)))
            .collect();
        equipes.into_iter().filter(|e| ailleurs.iter().any(|canal| canal.dans(&e.id))).map(|e| e.name).collect()
    }

    /// L'équipe à nommer dans la vue ; aucune quand il n'y en a qu'une.
    pub(crate) fn equipe_des_fils(&self) -> Option<Equipe> {
        let equipes = self.salons.equipes();
        if equipes.len() < 2 {
            return None;
        }
        equipes.into_iter().find(|e| Some(&e.id) == self.equipe.as_ref())
    }

    /// Ce que dit la vue sans fil à montrer.
    pub(crate) fn aucun_fil(&self) -> String {
        let Some(equipe) = self.equipe_des_fils() else {
            return "Aucun fil : vous n’avez répondu dans aucun fil, et aucun de vos messages n’en a.".to_owned();
        };
        let ou = if equipe.id == AUTRES {
            "vos canaux hors équipe".to_owned()
        } else {
            format!("l’équipe {}", equipe.name)
        };
        format!(
            "Aucun fil où vous participez dans {ou}, ni dans vos conversations privées. Tab : voir une autre équipe."
        )
    }

    /// ↑ ↓ choisissent, Tab passe à l'équipe suivante, Entrée ouvre le fil dans
    /// son canal.
    pub(crate) fn touche_fils(&mut self, cle: KeyEvent) -> Option<Action> {
        let affiches = self.fils_affiches();
        let dernier = affiches.len().saturating_sub(1);
        let choisi = self.fils.as_ref()?.choisi.min(dernier);
        let choisi = match cle.code {
            KeyCode::Esc => {
                self.fils = None;
                return None;
            }
            KeyCode::Up => choisi.saturating_sub(1),
            KeyCode::Down => (choisi + 1).min(dernier),
            KeyCode::Tab | KeyCode::BackTab => {
                self.changer_d_equipe(if cle.code == KeyCode::Tab { 1 } else { -1 });
                0
            }
            KeyCode::Enter => {
                let fil = affiches.get(choisi)?;
                let resultat = Resultat {
                    room_id: fil.room_id.clone(),
                    thread_root: Some(fil.root.event_id.clone()?),
                    ..Default::default()
                };
                self.fils = None;
                return self.ouvrir_resultat(resultat);
            }
            _ => return None,
        };
        self.fils.as_mut()?.choisi = choisi;
        None
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::{Value, json};

    use super::*;
    use crate::etat::{FILS, Session};

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(120, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
    }

    fn touche(appli: &mut Appli, code: KeyCode) -> Option<Action> {
        appli.touche(KeyEvent::from(code))
    }

    /// La vue « Fils » ouverte ; un fil par canal, son texte est l'identifiant du canal.
    fn ouverte(rooms: Value, fils: &[(&str, bool)]) -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir("rooms", &rooms.to_string());
        touche(&mut appli, KeyCode::Char('f'));
        let items: Vec<Value> = fils
            .iter()
            .map(|(id, unread)| {
                json!({"roomId": id, "unread": unread, "root": {
                    "id": id, "eventId": format!("${id}"), "senderName": "Camille", "body": id,
                    "kind": "text", "ts": 1_766_000_000_000u64, "thread": {"count": 2}}})
            })
            .collect();
        appli.recevoir(FILS, &json!({"items": items, "loading": false}).to_string());
        appli
    }

    fn vus(appli: &Appli) -> Vec<&str> {
        appli.fils_affiches().iter().map(|f| f.room_id.as_str()).collect()
    }

    #[test]
    fn les_fils_de_l_equipe_ouverte() {
        let rooms = json!({
            "teams": [{"id": "!e1", "name": "Projets"}, {"id": "!e2", "name": "Réseau"}, {"id": "!e3", "name": "Calme"}],
            "channels": [
                {"id": "!suivi", "teamIds": ["!e1"], "name": "suivi", "kind": "team"},
                {"id": "!cables", "teamIds": ["!e2"], "name": "câbles", "kind": "team"},
                {"id": "!sourd", "teamIds": ["!e3"], "name": "sourd", "kind": "team", "notify": "mute"},
                {"id": "!neuf", "teamIds": ["!e2"], "name": "neuf", "kind": "team"},
                {"id": "!seul", "teamIds": [], "name": "seul", "kind": "team"},
                {"id": "!bob", "teamIds": [], "name": "Bob", "kind": "dm"}
            ],
            "replaced": [{"id": "!vieux", "teamIds": [], "name": "vieux", "kind": "team", "replacedBy": "!neuf"}],
        });
        let fils = [
            ("!suivi", false),
            ("!cables", true),
            ("!sourd", true),
            ("!vieux", false),
            ("!seul", true),
            ("!bob", false),
        ];
        let mut appli = ouverte(rooms, &fils);

        assert_eq!((appli.equipe.as_deref(), vus(&appli)), (Some("!e1"), vec!["!suivi", "!bob"]));
        let vu = ecran(&appli);
        assert!(vu.contains("Fils : Projets"), "{vu}");
        // Le canal en sourdine ne signale pas son équipe.
        assert!(vu.contains("● Non lus aussi : Autres canaux, Réseau "), "{vu}");

        touche(&mut appli, KeyCode::Down);
        touche(&mut appli, KeyCode::Down);
        assert_eq!(appli.fils.as_ref().unwrap().choisi, 1, "deux fils affichés");
        touche(&mut appli, KeyCode::Tab);
        assert_eq!((vus(&appli), appli.fils.as_ref().unwrap().choisi), (vec!["!cables", "!vieux", "!bob"], 0));
        assert!(ecran(&appli).contains("● Non lus aussi : Autres canaux "));
        touche(&mut appli, KeyCode::Tab);
        assert_eq!(vus(&appli), ["!sourd", "!bob"]);
        touche(&mut appli, KeyCode::Tab);
        assert_eq!((appli.equipe.as_deref(), vus(&appli)), (Some(AUTRES), vec!["!seul", "!bob"]));
        touche(&mut appli, KeyCode::BackTab);
        touche(&mut appli, KeyCode::BackTab);

        // Entrée ouvre le fil affiché, pas celui du même rang dans toute la liste.
        touche(&mut appli, KeyCode::Down);
        let Some(Action::Suite(suite)) = touche(&mut appli, KeyCode::Enter) else { panic!("fil à ouvrir") };
        assert!(suite.contains(&Action::Ouvrir {
            room_id: "!vieux".into(),
            thread_root: Some("$!vieux".into()),
            fermer: vec![],
        }));
        assert_eq!(appli.fils, None);
    }

    #[test]
    fn une_equipe_sans_fil_le_dit() {
        let rooms = json!({
            "teams": [{"id": "!e1", "name": "Projets"}, {"id": "!e2", "name": "Réseau"}],
            "channels": [{"id": "!cables", "teamIds": ["!e2"], "name": "câbles", "kind": "team"}],
        });
        let mut appli = ouverte(rooms, &[("!cables", true)]);
        let vu = ecran(&appli);
        assert!(vu.contains("dans l’équipe Projets"), "{vu}");
        assert!(vu.contains("● Non lus aussi : Réseau "), "{vu}");
        assert_eq!(touche(&mut appli, KeyCode::Enter), None);
    }

    /// Une seule équipe : l'écran d'avant. Un fil sans équipe connue reste visible.
    #[test]
    fn une_seule_equipe_ne_change_rien() {
        let rooms = json!({
            "teams": [{"id": "!e1", "name": "Projets"}],
            "channels": [{"id": "!suivi", "teamIds": ["!e1"], "name": "suivi", "kind": "team"}],
            "replaced": [{"id": "!vieux", "teamIds": [], "name": "vieux", "kind": "team", "replacedBy": "!parti"}],
        });
        let appli = ouverte(rooms, &[("!vieux", true), ("!inconnu", true), ("!suivi", false)]);
        assert_eq!(vus(&appli), ["!vieux", "!inconnu", "!suivi"]);
        let vu = ecran(&appli);
        assert!(vu.contains(" Fils ") && !vu.contains("Fils :") && !vu.contains("Non lus aussi"), "{vu}");
    }
}
