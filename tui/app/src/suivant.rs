//! Faire le tour de ses non-lus au clavier (#1885), comme au bureau avec
//! Alt+Maj+↓ : Ctrl+G ouvre le prochain canal non lu, Ctrl+T celui d'avant.
//! Alt n'arrive pas toujours au Terminal du Mac (#1835) ; Ctrl, si.

use crossterm::event::{KeyCode, KeyEvent};

use crate::{
    canaux::Place,
    etat::{Action, Appli, Resultat},
};

#[derive(Debug, Default)]
pub(crate) struct Tour {
    /// Les canaux non lus déjà ouverts par Ctrl+G, et toujours non lus : ils
    /// passent après les autres, sinon deux canaux se renverraient l'un à l'autre.
    passes: Vec<String>,
    /// Le dernier canal ouvert, et celui d'avant.
    dernier: Option<String>,
    avant: Option<String>,
}

impl Tour {
    pub(crate) fn ouvert(&mut self, room_id: &str) {
        if self.dernier.as_deref() != Some(room_id) {
            self.avant = self.dernier.replace(room_id.to_owned());
        }
    }
}

impl Appli {
    /// Ctrl+G et Ctrl+T, de partout sauf d'une fenêtre où un texte se perdrait.
    /// Rien si ce n'est pas une de ces touches.
    pub(crate) fn touche_du_tour(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Option<Action>> {
        let suivant = match cle.code {
            KeyCode::Char('g') if ctrl => true,
            KeyCode::Char('t') if ctrl => false,
            _ => return None,
        };
        if self.direct.is_some() {
            return None;
        }
        if self.edition.is_some() {
            self.avis = Some("Enregistrez d’abord votre modification avec Entrée, ou annulez-la avec Échap.".into());
            return Some(None);
        }
        let Some(room_id) = (if suivant { self.non_lu_suivant() } else { self.canal_d_avant() }) else {
            self.info = Some(if !suivant {
                "Aucun autre canal ouvert avant.".into()
            } else if self.canal_ouvert.is_some() {
                "Aucun autre canal non lu.".into()
            } else {
                "Aucun canal non lu.".into()
            });
            return Some(None);
        };
        self.fermer_les_fenetres();
        Some(self.ouvrir_resultat(Resultat { room_id, ..Default::default() }))
    }

    /// Ceux qui ont une mention d'abord, puis ceux de l'équipe affichée, puis
    /// les plus récents. Les mêmes que la section « Non lus ».
    fn non_lu_suivant(&mut self) -> Option<String> {
        let equipe = self.equipe.as_deref().unwrap_or_default();
        let mut non_lus: Vec<_> =
            self.salons.channels.iter().filter(|c| !c.invited && Place::de(c) != Place::Section).collect();
        non_lus.sort_by_key(|c| (c.mentions == 0, !c.dans(equipe), c.order));
        self.tour.passes.retain(|id| non_lus.iter().any(|c| &c.id == id));
        let ici = self.canal_ouvert.as_ref().map(|vue| vue.room_id.as_str());
        non_lus.retain(|c| Some(c.id.as_str()) != ici);
        let passes = &self.tour.passes;
        let choisi = match non_lus.iter().find(|c| !passes.contains(&c.id)) {
            Some(canal) => canal.id.clone(),
            None => {
                // Le tour est fait : il recommence.
                let premier = non_lus.first()?.id.clone();
                self.tour.passes.clear();
                premier
            }
        };
        self.tour.passes.push(choisi.clone());
        Some(choisi)
    }

    /// Depuis la liste, le dernier canal ouvert ; depuis un canal, celui d'avant.
    fn canal_d_avant(&self) -> Option<String> {
        let id = if self.canal_ouvert.is_some() { &self.tour.avant } else { &self.tour.dernier };
        // Plus dans ce canal : il ne se rouvre pas.
        id.clone().filter(|id| self.salons.canal(id).is_some_and(|c| !c.invited))
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;
    use serde_json::json;

    use super::*;
    use crate::etat::Zone;

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    /// Alpha est lu ; les autres, non lus : `gamma` a une mention, dans une autre équipe.
    fn salons(non_lus: &[&str]) -> String {
        let canal = |id: &str, equipe: &str, ordre: u32| {
            let non_lu = non_lus.contains(&id);
            json!({"id": id, "teamIds": [equipe], "name": id, "kind": "team", "order": ordre,
                   "unread": non_lu, "mentions": u8::from(non_lu && id == "!gamma")})
        };
        json!({
            "teams": [{"id": "!e1", "name": "Équipe 1"}, {"id": "!e2", "name": "Équipe 2"}],
            "channels": [canal("!alpha", "!e1", 9), canal("!beta", "!e1", 5), canal("!gamma", "!e2", 7),
                         canal("!delta", "!e2", 1),
                         {"id": "!i", "teamIds": ["!e1"], "name": "invitation", "kind": "team", "invited": true, "unread": true}],
        })
        .to_string()
    }

    fn appli(non_lus: &[&str]) -> Appli {
        let mut appli = Appli::new();
        appli.recevoir("session", r#"{"kind": "ready", "userId": "@agent:exemple.fr", "displayName": "Agent"}"#);
        appli.recevoir("rooms", &salons(non_lus));
        appli
    }

    fn ouvert(appli: &Appli) -> Option<&str> {
        appli.canal_ouvert.as_ref().map(|vue| vue.room_id.as_str())
    }

    /// Le tour : la mention d'abord, puis l'équipe affichée, puis le reste ;
    /// chacun passe même si aucun n'est encore marqué lu.
    #[test]
    fn le_tour_des_non_lus() {
        let mut appli = appli(&["!beta", "!gamma", "!delta"]);
        appli.touche(ctrl('g'));
        assert_eq!(ouvert(&appli), Some("!gamma"), "depuis la liste, la mention d'abord");
        assert_eq!((appli.equipe.as_deref(), appli.zone), (Some("!e2"), Zone::Canal));
        appli.touche(ctrl('g'));
        assert_eq!(ouvert(&appli), Some("!delta"), "l'équipe affichée avant les autres");
        appli.touche(ctrl('g'));
        assert_eq!(ouvert(&appli), Some("!beta"));
        appli.touche(ctrl('g'));
        assert_eq!(ouvert(&appli), Some("!gamma"), "le tour recommence");

        // Tout est lu : une phrase, et le canal reste ouvert.
        appli.recevoir("rooms", &salons(&["!gamma"]));
        assert_eq!(appli.touche(ctrl('g')), None);
        assert_eq!((ouvert(&appli), appli.info.as_deref()), (Some("!gamma"), Some("Aucun autre canal non lu.")));
        appli.touche(KeyCode::Esc.into());
        appli.recevoir("rooms", &salons(&[]));
        assert_eq!(appli.touche(ctrl('g')), None);
        assert_eq!(appli.info.as_deref(), Some("Aucun canal non lu."), "une invitation n'en est pas un");
    }

    /// Le canal d'avant, et le message commencé qui reste dans le sien.
    #[test]
    fn le_canal_d_avant() {
        let mut appli = appli(&["!beta"]);
        assert_eq!(appli.touche(ctrl('t')), None);
        assert_eq!(appli.info.as_deref(), Some("Aucun autre canal ouvert avant."));
        appli.montrer("!alpha".into());
        appli.touche(KeyCode::Enter.into());
        appli.coller("à finir");
        appli.touche(ctrl('g'));
        assert_eq!((ouvert(&appli), appli.brouillon.as_str()), (Some("!beta"), ""));
        appli.touche(ctrl('t'));
        assert_eq!((ouvert(&appli), appli.brouillon.as_str()), (Some("!alpha"), "à finir"));
        appli.touche(ctrl('t'));
        assert_eq!(ouvert(&appli), Some("!beta"), "de l'un à l'autre");
        appli.touche(KeyCode::Esc.into());
        appli.touche(ctrl('t'));
        assert_eq!(ouvert(&appli), Some("!beta"), "depuis la liste, le dernier ouvert");
    }

    /// « Se déconnecter ? » se referme quand un canal s'ouvre, par Ctrl+G comme
    /// par Ctrl+K : le « o » qui suit s'écrit dans le message.
    #[test]
    fn la_question_de_deconnexion_se_referme() {
        for par_son_nom in [false, true] {
            let mut appli = appli(&["!beta"]);
            appli.touche(KeyCode::Char('d').into());
            assert!(appli.confirmer_deconnexion);
            if par_son_nom {
                appli.touche(ctrl('k'));
                appli.coller("beta");
                appli.touche(KeyCode::Enter.into());
            } else {
                appli.touche(ctrl('g'));
            }
            assert_eq!(ouvert(&appli), Some("!beta"));
            assert_ne!(appli.touche(KeyCode::Char('o').into()), Some(Action::Deconnexion));
            assert_eq!(appli.brouillon, "o");
        }
    }

    /// Une modification commencée ne se perd pas sur une touche.
    #[test]
    fn une_modification_en_cours() {
        let mut appli = appli(&["!beta"]);
        appli.montrer("!alpha".into());
        appli.touche(KeyCode::Enter.into());
        let message = r#"{"roomId": "!alpha", "items": [{"id": "m", "eventId": "$m", "kind": "text", "body": "x", "own": true}]}"#;
        appli.recevoir("timeline", message);
        appli.touche(KeyCode::Up.into());
        appli.touche(KeyCode::Char('e').into());
        assert!(appli.edition.is_some());
        assert_eq!(appli.touche(ctrl('g')), None);
        assert!(appli.edition.is_some() && appli.avis.is_some());
        assert_eq!(ouvert(&appli), Some("!alpha"));
    }
}
