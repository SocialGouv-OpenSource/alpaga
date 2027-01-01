//! Les membres d'un canal, et qui y écrit en ce moment (#947).

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    style::Stylize,
    text::{Line, Span},
};
use serde::Deserialize;

use crate::{
    canaux::plier,
    etat::{Action, Appli, Direct, Personne, Session},
    inviter::Droits,
    mentionner::Mentionnables,
    vue::{fenetre, groupes, nom_du_canal},
};

/// L'événement de la TUI qui porte les membres d'un canal.
pub const MEMBRES: &str = "tui:membres";
/// L'événement du moteur : qui écrit dans un canal ouvert.
pub const ECRIVENT: &str = "typing";

/// La fenêtre des membres : le nom tapé filtre.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Membres {
    pub room_id: String,
    pub texte: String,
    /// Absents tant que le moteur n'a pas répondu ; dans son ordre, les
    /// administrateurs d'abord, les personnes invitées en dernier.
    pub liste: Option<Vec<Membre>>,
    pub choisi: usize,
    pub erreur: bool,
}

/// Un membre, comme le moteur le rend (`Member`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Membre {
    pub user_id: String,
    pub name: String,
    /// `admin`, `moderator` ou `member`.
    pub role: String,
    pub invited: bool,
    pub external: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recus {
    room_id: String,
    /// `null` : le moteur n'a pas pu les lire.
    members: Option<Vec<Membre>>,
    /// Droit de prévenir tout le canal par `@room`.
    #[serde(default)]
    can_mention_room: bool,
    /// Droit d'inviter, et canal ouvert aux externes (#1625).
    #[serde(default)]
    can_invite: bool,
    #[serde(default)]
    external_allowed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ecrivent {
    room_id: String,
    names: Vec<String>,
}

impl Membres {
    pub fn visibles(&self) -> Vec<&Membre> {
        let texte = plier(self.texte.trim());
        self.liste.iter().flatten().filter(|m| plier(&m.name).contains(&texte)).collect()
    }
}

impl Appli {
    pub(crate) fn ouvrir_les_membres(&mut self, room_id: String) -> Option<Action> {
        self.membres = Some(Membres { room_id: room_id.clone(), ..Default::default() });
        Some(Action::LireLesMembres(room_id))
    }

    pub(crate) fn membres_recus(&mut self, json: &str) {
        let Ok(recus) = serde_json::from_str::<Recus>(json) else { return };
        if let Some(membres) = &recus.members {
            self.mentionnables = Some(Mentionnables {
                room_id: recus.room_id.clone(),
                personnes: membres.clone(),
                tout_le_canal: recus.can_mention_room,
            });
        }
        let droits = recus.members.clone().map(|membres| Droits {
            membres,
            inviter: recus.can_invite,
            externes: recus.external_allowed,
        });
        self.droits_d_inviter(&recus.room_id, droits);
        self.membres_du_depart(&recus.room_id, recus.members.as_deref());
        let Some(membres) = self.membres.as_mut().filter(|m| m.room_id == recus.room_id) else { return };
        membres.erreur = recus.members.is_none();
        membres.liste = Some(recus.members.unwrap_or_default());
    }

    pub(crate) fn ecrivent_recus(&mut self, json: &str) {
        if let Ok(Ecrivent { room_id, names }) = serde_json::from_str(json) {
            self.ecrivent = (room_id, names);
        }
    }

    pub(crate) fn touche_membres(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let membres = self.membres.as_mut()?;
        match cle.code {
            KeyCode::Esc => self.membres = None,
            KeyCode::Up => membres.choisi = membres.choisi.saturating_sub(1),
            KeyCode::Down => {
                if membres.choisi + 1 < membres.visibles().len() {
                    membres.choisi += 1;
                }
            }
            KeyCode::Backspace => {
                membres.texte.pop();
                membres.choisi = 0;
            }
            KeyCode::Char(c) if !ctrl => {
                membres.texte.push(c);
                membres.choisi = 0;
            }
            KeyCode::Tab => {
                let room_id = self.membres.take()?.room_id;
                return self.ouvrir_l_invitation(room_id);
            }
            // Écrire à cette personne : la conversation directe (#934).
            KeyCode::Enter => {
                let membre = (*membres.visibles().get(membres.choisi)?).clone();
                if matches!(&self.session, Session::Ready { user_id, .. } if *user_id == membre.user_id) {
                    return None;
                }
                self.membres = None;
                let user_id = membre.user_id.clone();
                let personne = Personne {
                    user_id: Some(membre.user_id),
                    name: membre.name.clone(),
                    external: membre.external,
                    email: None,
                };
                self.direct = Some(Direct {
                    texte: membre.name.clone(),
                    cherche: Some(membre.name),
                    personnes: vec![personne],
                    en_cours: true,
                    ..Default::default()
                });
                return Some(Action::TrouverDirect(user_id));
            }
            _ => {}
        }
        None
    }

    /// « Camille et Alix écrivent… », dans ce canal.
    pub fn qui_ecrit(&self, room_id: &str) -> Option<String> {
        let (canal, noms) = &self.ecrivent;
        if canal != room_id {
            return None;
        }
        match noms.as_slice() {
            [] => None,
            [seul] => Some(format!("{seul} écrit…")),
            [debut @ .., dernier] if noms.len() <= 3 => Some(format!("{} et {dernier} écrivent…", debut.join(", "))),
            _ => Some("Plusieurs personnes écrivent…".to_owned()),
        }
    }
}

pub(crate) fn dessiner(frame: &mut Frame, appli: &Appli, membres: &Membres) {
    let mut lignes =
        vec![Line::from(vec![Span::raw("› "), Span::raw(membres.texte.clone()), Span::raw("▏")]), Line::from("")];
    let visibles = membres.visibles();
    let etat = match &membres.liste {
        _ if membres.erreur => Some("Les membres n’ont pas pu être lus."),
        None => Some("Lecture des membres…"),
        Some(_) if visibles.is_empty() => Some("Personne ne porte ce nom ici."),
        Some(_) => None,
    };
    lignes.extend(etat.map(|etat| Line::from(etat.dim())));
    let debut = membres.choisi.saturating_sub(9);
    for (i, membre) in visibles.iter().enumerate().skip(debut).take(10) {
        let choisi = i == membres.choisi;
        let mut details = Vec::new();
        match membre.role.as_str() {
            "admin" => details.push("administration"),
            "moderator" => details.push("modération"),
            _ => {}
        }
        if membre.external {
            details.push("externe");
        }
        if membre.invited {
            details.push("invitation en attente");
        }
        let nom = Span::raw(format!("{} {}", if choisi { "›" } else { " " }, membre.name));
        let ligne = Line::from(vec![nom, Span::raw(format!("  {}", details.join(", "))).dim()]);
        lignes.push(if choisi { ligne.reversed() } else { ligne });
    }
    let titre = match membres.liste.as_ref().filter(|_| !membres.erreur) {
        Some(liste) => format!("Membres : {} ({})", nom_du_canal(appli, &membres.room_id), liste.len()),
        None => format!("Membres : {}", nom_du_canal(appli, &membres.room_id)),
    };
    let consigne = Line::from(
        groupes(&["Entrée : lui écrire", "Tab : inviter quelqu’un", "↑ ↓ : choisir", "Échap : fermer"]).dim(),
    );
    fenetre(frame, &titre, lignes, consigne);
}

#[cfg(test)]
mod tests {
    use alpaga_moteur::model;
    use crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    fn ouverte() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir("rooms", r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team"}]}"#);
        appli
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        vu.replace('\u{a0}', " ")
    }

    /// Les membres tels que le moteur les écrit ; Entrée écrit à la personne, pas à soi.
    #[test]
    fn membres_d_un_canal() {
        let mut appli = ouverte();
        appli.touche(KeyCode::Enter.into());
        let ctrl_l = KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL);
        assert_eq!(appli.touche(ctrl_l), Some(Action::LireLesMembres("!s".into())));
        let membre = |id: &str, name: &str, role, invited| model::Member {
            user_id: id.into(),
            name: name.into(),
            avatar: None,
            role,
            invited,
            external: invited,
            can_change_role: false,
            can_remove: false,
        };
        let members =
            [membre("@agent:serveur", "Agent", "admin", false), membre("@elodie:externe", "Élodie", "member", true)];
        appli.recevoir(MEMBRES, &serde_json::json!({"roomId": "!s", "members": members}).to_string());
        let vu = ecran(&appli);
        for attendu in ["Membres : salon (2)", "Agent  administration", "Élodie  externe, invitation en attente"] {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }
        assert_eq!(appli.touche(KeyCode::Enter.into()), None, "pas à soi-même");
        appli.coller("elo");
        assert_eq!(appli.touche(KeyCode::Enter.into()), Some(Action::TrouverDirect("@elodie:externe".into())));
        // Pas de conversation avec elle : le premier message s'écrit.
        appli.recevoir(crate::etat::DIRECT, r#"{"userId": "@elodie:externe", "roomId": null}"#);
        assert_eq!(appli.direct.as_ref().unwrap().a.as_ref().unwrap().name, "Élodie");
        assert!(appli.membres.is_none());

        // Depuis la liste aussi ; une lecture en échec est dite.
        let mut appli = ouverte();
        assert_eq!(appli.touche(KeyCode::Char('l').into()), Some(Action::LireLesMembres("!s".into())));
        appli.recevoir(MEMBRES, r#"{"roomId": "!s", "members": null}"#);
        assert!(ecran(&appli).contains("n’ont pas pu être lus"));
    }

    #[test]
    fn qui_ecrit_en_ce_moment() {
        let mut appli = ouverte();
        appli.touche(KeyCode::Enter.into());
        let mut ecrivent = |noms: &[&str]| {
            let typing = model::Typing { room_id: "!s".into(), names: noms.iter().map(|n| (*n).to_owned()).collect() };
            appli.recevoir(ECRIVENT, &serde_json::to_string(&typing).unwrap());
            (appli.qui_ecrit("!s").unwrap_or_default(), ecran(&appli))
        };
        let (texte, vu) = ecrivent(&["Camille"]);
        assert_eq!(texte, "Camille écrit…");
        assert!(vu.contains("Camille écrit…"), "{vu}");
        assert_eq!(ecrivent(&["A", "B", "C"]).0, "A, B et C écrivent…");
        assert_eq!(ecrivent(&["A", "B", "C", "D"]).0, "Plusieurs personnes écrivent…");
        assert_eq!(ecrivent(&[]).0, "");
        assert_eq!(appli.qui_ecrit("!autre"), None);
    }
}
