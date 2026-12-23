//! Quitter un canal (#1119), après une confirmation qui en dit les
//! conséquences, comme sur le bureau (`LeaveChannelDialog`).

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{Frame, style::Stylize, text::Line};

use crate::{
    etat::{Action, Appli, Session},
    membres::Membre,
    vue::{fenetre, groupes},
};

/// « Quitter ce canal ? », tant que la confirmation est affichée.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Depart {
    pub room_id: String,
    pub nom: String,
    /// Le genre du canal, comme dans la liste.
    pub kind: String,
    /// Vous en êtes le seul administrateur ; absent tant que ses membres ne
    /// sont pas lus : « o » attend, pour que l'avertissement soit vu.
    pub seul_admin: Option<bool>,
}

impl Depart {
    fn direct(&self) -> bool {
        matches!(self.kind.as_str(), "dm" | "group")
    }

    fn consequences(&self) -> String {
        let retour = match self.kind.as_str() {
            "team" => "Vous pourrez le rejoindre à nouveau avec « p », dans la liste des canaux.".into(),
            "forum" => "Ce canal est public : vous pourrez le rejoindre à nouveau.".into(),
            "dm" => {
                format!("{} la garde. Pour lui écrire à nouveau, « n » commencera une autre conversation.", self.nom)
            }
            "group" => "Les autres participants la gardent. « n » commencera une autre conversation.".into(),
            _ => "Ce canal est sur invitation : pour y revenir, il faudra qu’un de ses membres vous invite à nouveau."
                .to_owned(),
        };
        if self.direct() {
            format!("Vous ne recevrez plus ses messages, et elle sortira de votre liste. {retour}")
        } else {
            format!("Vous ne recevrez plus ses messages. {retour}")
        }
    }
}

impl Appli {
    pub(crate) fn proposer_le_depart(&mut self) -> Option<Action> {
        let canal = self.canal_choisi()?;
        let direct = canal.direct();
        let depart = Depart {
            room_id: canal.id.clone(),
            nom: canal.name.clone(),
            kind: canal.kind.clone(),
            // Une conversation n'a pas de réglages à garder.
            seul_admin: direct.then_some(false),
        };
        let room_id = depart.room_id.clone();
        self.depart = Some(depart);
        (!direct).then_some(Action::LireLesMembres(room_id))
    }

    /// Les membres du canal à quitter ; absents, dans le doute, pas
    /// d'avertissement : ce n'est qu'un conseil.
    pub(crate) fn membres_du_depart(&mut self, room_id: &str, membres: Option<&[Membre]>) {
        let Session::Ready { user_id, .. } = &self.session else { return };
        let Some(depart) = self.depart.as_mut().filter(|d| d.room_id == room_id && !d.direct()) else { return };
        let mut admins = membres.into_iter().flatten().filter(|m| m.role == "admin" && !m.invited).peekable();
        depart.seul_admin = Some(admins.peek().is_some() && admins.all(|m| m.user_id == *user_id));
    }

    /// « o » quitte, toute autre touche referme.
    pub(crate) fn touche_depart(&mut self, cle: KeyEvent) -> Option<Action> {
        let depart = self.depart.take()?;
        if !matches!(cle.code, KeyCode::Char('o' | 'O')) {
            return None;
        }
        if depart.seul_admin.is_none() {
            self.depart = Some(depart);
            return None;
        }
        Some(Action::Quitter { room_id: depart.room_id, nom: depart.nom })
    }
}

pub(crate) fn dessiner(frame: &mut Frame, depart: &Depart) {
    let mut lignes = vec![Line::from(depart.nom.clone().bold()), Line::from(depart.consequences())];
    if depart.seul_admin == Some(true) {
        lignes.push(Line::from(""));
        lignes.push(Line::from(
            "Vous êtes son seul administrateur : après votre départ, personne ne pourra plus changer ses réglages ni nommer d’administrateur. Avant de partir, donnez ce rôle à un autre membre, dans Alpaga sur ordinateur ou au téléphone."
                .yellow(),
        ));
    }
    let consigne = match depart.seul_admin {
        None => Line::from("Lecture des membres…".dim()),
        Some(_) => Line::from(groupes(&["o : quitter", "Une autre touche : annuler"]).bold()),
    };
    let titre = if depart.direct() { "Quitter cette conversation ?" } else { "Quitter ce canal ?" };
    fenetre(frame, titre, lignes, consigne);
}

#[cfg(test)]
mod tests {
    use alpaga_moteur::model;
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::{etat::Zone, membres::MEMBRES};

    fn sur(kind: &str) -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({"channels": [{"id": "!s", "name": "salon", "kind": kind}]});
        appli.recevoir("rooms", &rooms.to_string());
        appli
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        // Les lignes repliées : les bords et les blancs ne comptent pas.
        vu.replace(['\u{a0}', '│'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Les membres, tels que le moteur les écrit : `(identifiant, rôle, invité)`.
    fn membres(liste: &[(&str, &'static str, bool)]) -> String {
        let members: Vec<model::Member> = liste
            .iter()
            .map(|(id, role, invited)| model::Member {
                user_id: (*id).into(),
                name: (*id).into(),
                avatar: None,
                role,
                invited: *invited,
                external: false,
                can_change_role: false,
                can_remove: false,
            })
            .collect();
        serde_json::json!({"roomId": "!s", "members": members}).to_string()
    }

    #[test]
    fn quitter_apres_confirmation() {
        let mut appli = sur("invite");
        let (x, o) = (KeyEvent::from(KeyCode::Char('x')), KeyEvent::from(KeyCode::Char('o')));
        assert_eq!(appli.touche(x), Some(Action::LireLesMembres("!s".into())));
        // Tant que les membres ne sont pas lus, « o » attend.
        assert!(ecran(&appli).contains("Lecture des membres…"));
        assert_eq!(appli.touche(o), None);
        assert!(appli.depart.is_some());

        appli.recevoir(MEMBRES, &membres(&[("@agent:serveur", "member", false), ("@chef:serveur", "admin", false)]));
        let vu = ecran(&appli);
        assert!(vu.contains("il faudra qu’un de ses membres vous invite"), "{vu}");
        assert!(!vu.contains("seul administrateur"), "{vu}");
        // Toute autre touche annule, un collage aussi ne fait rien.
        assert_eq!(appli.coller("o"), None);
        assert_eq!(appli.touche(KeyCode::Esc.into()), None);
        assert!(appli.depart.is_none() && appli.zone == Zone::Liste);

        appli.touche(x);
        appli.recevoir(MEMBRES, &membres(&[]));
        assert_eq!(appli.touche(o), Some(Action::Quitter { room_id: "!s".into(), nom: "salon".into() }));
        assert!(appli.depart.is_none());
    }

    #[test]
    fn seul_administrateur_prevenu() {
        let moi = ("@agent:serveur", "admin", false);
        for (autres, attendu) in [
            (vec![], true),
            (vec![("@a:serveur", "moderator", false)], true),
            (vec![("@a:serveur", "admin", true)], true),
            (vec![("@a:serveur", "admin", false)], false),
        ] {
            let mut appli = sur("team");
            appli.touche(KeyCode::Char('x').into());
            appli.recevoir(MEMBRES, &membres(&[&[moi], autres.as_slice()].concat()));
            let vu = ecran(&appli);
            assert_eq!(vu.contains("Vous êtes son seul administrateur"), attendu, "{autres:?} : {vu}");
            assert!(vu.contains("rejoindre à nouveau avec « p »") && vu.contains("o : quitter"), "{vu}");
        }
        // Membres illisibles : on peut quand même partir.
        let mut appli = sur("team");
        appli.touche(KeyCode::Char('x').into());
        appli.recevoir(MEMBRES, r#"{"roomId": "!s", "members": null}"#);
        assert!(matches!(appli.touche(KeyCode::Char('o').into()), Some(Action::Quitter { .. })));
    }

    /// Une conversation : rien à lire ; une invitation ne se quitte pas, elle se refuse.
    #[test]
    fn conversation_et_invitation() {
        let mut appli = sur("dm");
        assert_eq!(appli.touche(KeyCode::Char('x').into()), None);
        let vu = ecran(&appli);
        assert!(vu.contains("Quitter cette conversation ?") && vu.contains("salon la garde."), "{vu}");
        assert!(matches!(appli.touche(KeyCode::Char('o').into()), Some(Action::Quitter { .. })));

        appli.recevoir("rooms", r#"{"channels": [{"id": "!i", "name": "x", "kind": "invite", "invited": true}]}"#);
        appli.touche(KeyCode::Char('x').into());
        assert!(appli.depart.is_none());
    }
}
