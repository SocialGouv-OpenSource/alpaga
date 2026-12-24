//! Ouvrir un canal sur un message trouvé (#1215), comme le bureau (#614) : un
//! résultat de recherche, une mention, un message enregistré, un rappel. Déjà
//! chargé, il est choisi sans rien changer. Sinon, le moteur remplace les
//! messages du canal par ceux qui l'entourent : les nouveaux n'y arrivent pas,
//! et Ctrl+D ramène aux derniers messages. Un fil, lui, se charge en entier.

use ratatui::{style::Stylize, text::Line};
use serde::Deserialize;

use crate::{
    etat::{Action, Appli, Vue},
    vue::groupes,
};

/// Le canal est ouvert autour d'un message, comme le moteur le dit (`Focus`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Autour {
    pub event_id: String,
    /// La suite est chargée jusqu'au dernier message.
    pub at_end: bool,
}

/// Le message à montrer, tant qu'il n'est pas là.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Vise {
    event_id: String,
    /// Le moteur va ouvrir le canal autour de lui.
    demande: bool,
}

impl Vue {
    pub(crate) fn viser(&mut self, event_id: String) -> Option<Action> {
        self.vise = Some(Vise { event_id, demande: false });
        self.chercher_le_vise()
    }

    /// Choisit le message visé s'il est chargé ; sinon, dans un canal, le
    /// demande au moteur, une seule fois.
    pub(crate) fn chercher_le_vise(&mut self) -> Option<Action> {
        let vise = self.vise.as_mut()?;
        // Demandé : les derniers messages, qui arrivent encore, ne comptent plus.
        if vise.demande && self.timeline.focus.is_none() {
            return None;
        }
        if let Some(message) = self.timeline.items.iter().find(|m| m.event_id.as_ref() == Some(&vise.event_id)) {
            self.choisi = Some(message.id.clone());
            self.vise = None;
            self.quitter_la_page();
            return None;
        }
        if vise.demande || self.thread_root.is_some() || self.timeline.items.is_empty() {
            return None;
        }
        vise.demande = true;
        Some(Action::Viser { room_id: self.room_id.clone(), event_id: vise.event_id.clone() })
    }

    /// Il reste des messages à charger sous ceux du canal ouvert autour d'un message.
    pub(crate) fn a_une_suite(&self) -> bool {
        self.timeline.focus.as_ref().is_some_and(|f| !f.at_end)
    }

    fn sur_le_dernier(&self) -> bool {
        let dernier = self.timeline.items.iter().rev().find(|m| m.est_un_message());
        self.choisi.is_some() && dernier.map(|m| &m.id) == self.choisi.as_ref()
    }
}

impl Appli {
    /// Le bandeau d'un canal ouvert autour d'un ancien message.
    pub(crate) fn bandeau_autour(&self, vue: &Vue) -> Option<Line<'static>> {
        vue.timeline.focus.as_ref()?;
        let touches: &[&str] = if vue.a_une_suite() {
            &["PgSuiv : la suite", "Ctrl+D : derniers messages"]
        } else {
            &["Ctrl+D : derniers messages"]
        };
        Some(Line::from(format!("Vous lisez d’anciens messages. {}", groupes(touches)).yellow()))
    }

    /// ↓ sur le dernier message chargé : les messages suivants.
    pub(crate) fn avancer(&self) -> Option<Action> {
        let vue = self.vue_active().filter(|vue| vue.a_une_suite() && vue.sur_le_dernier())?;
        Some(Action::Avancer { room_id: vue.room_id.clone() })
    }

    /// Ctrl+D : les derniers messages du canal.
    pub(crate) fn au_direct(&mut self) -> Option<Action> {
        let vue = self.canal_ouvert.as_mut().filter(|vue| vue.timeline.focus.is_some())?;
        vue.timeline.focus = None;
        vue.choisi = None;
        vue.vise = None;
        vue.quitter_la_page();
        Some(Action::AuDirect { room_id: vue.room_id.clone(), puis: Vec::new() })
    }

    /// Ce qu'on envoie depuis d'anciens messages se verrait mal : le canal
    /// revient d'abord aux derniers. Lu par pages, il revient en bas (#1236).
    pub(crate) fn envoyer_au_direct(&mut self, action: Action) -> Action {
        let (vers, fil) = match &action {
            Action::Envoyer { room_id, thread_root, .. } | Action::EnvoyerUneAction { room_id, thread_root, .. } => {
                (room_id, thread_root)
            }
            Action::Repondre(reponse) => (&reponse.room_id, &reponse.thread_root),
            Action::Joindre(envoi) => (&envoi.room_id, &envoi.thread_root),
            Action::CreerUnSondage(creation) => (&creation.room_id, &None),
            _ => return action,
        };
        let vues = [self.canal_ouvert.as_mut(), self.fil_ouvert.as_mut()];
        let Some(vue) = vues.into_iter().flatten().find(|vue| &vue.room_id == vers && &vue.thread_root == fil) else {
            return action;
        };
        vue.quitter_la_page();
        if fil.is_some() {
            return action;
        }
        match self.au_direct() {
            Some(Action::AuDirect { room_id, .. }) => Action::AuDirect { room_id, puis: vec![action] },
            _ => action,
        }
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::{Value, json};

    use super::*;
    use crate::etat::{MENTIONS, Session, Zone};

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
        appli
    }

    fn touche(appli: &mut Appli, code: KeyCode) -> Option<Action> {
        appli.touche(code.into())
    }

    fn ctrl_d(appli: &mut Appli) -> Option<Action> {
        appli.touche(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL))
    }

    /// Les messages `ids` ; leur identifiant à l'écran change avec chaque
    /// chargement (`prefixe`), comme dans le moteur.
    fn messages(appli: &mut Appli, prefixe: &str, ids: &[&str], fil: Option<&str>, focus: Value) -> Option<Action> {
        let items: Vec<Value> = ids
            .iter()
            .map(|id| {
                json!({ "id": format!("{prefixe}{id}"), "eventId": id, "sender": "@x:s", "senderName": "Camille",
                        "body": format!("texte {id}"), "ts": 1_766_000_000_000u64, "kind": "text" })
            })
            .collect();
        let timeline = json!({ "roomId": "!s", "threadRoot": fil, "items": items, "focus": focus });
        appli.recevoir("timeline", &timeline.to_string())
    }

    /// Ouvre la mention du message `id`.
    fn ouvrir(appli: &mut Appli, id: &str, fil: Option<&str>) -> Option<Action> {
        appli.zone = Zone::Liste;
        touche(appli, KeyCode::Char('m'));
        let mention = json!([{ "key": id, "roomId": "!s", "threadRoot": fil, "sender": "@x:s", "senderName": "Camille",
                               "body": "trouvé", "ts": 1u64 }]);
        appli.recevoir(MENTIONS, &mention.to_string());
        touche(appli, KeyCode::Enter)
    }

    fn choisi(appli: &Appli) -> Option<&str> {
        appli.message_choisi().and_then(|m| m.event_id.as_deref())
    }

    fn viser(id: &str) -> Option<Action> {
        Some(Action::Viser { room_id: "!s".into(), event_id: id.into() })
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(110, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
    }

    #[test]
    fn deja_charge_il_est_choisi_au_direct() {
        let mut appli = ouverte();
        let action = ouvrir(&mut appli, "$b", None);
        assert_eq!(action, Some(Action::Ouvrir { room_id: "!s".into(), thread_root: None, fermer: vec![] }));
        // Rien n'est encore chargé : rien à demander.
        assert_eq!(messages(&mut appli, "1", &[], None, Value::Null), None);
        messages(&mut appli, "1", &["$a", "$b", "$c"], None, Value::Null);
        assert_eq!(choisi(&appli), Some("$b"));
        // Un message de plus ne ramène pas au message trouvé.
        touche(&mut appli, KeyCode::Up);
        messages(&mut appli, "1", &["$a", "$b", "$c", "$d"], None, Value::Null);
        assert_eq!(choisi(&appli), Some("$a"));
        // Une autre mention du canal déjà ouvert.
        assert_eq!(ouvrir(&mut appli, "$c", None), None);
        assert_eq!(choisi(&appli), Some("$c"));
        assert!(!ecran(&appli).contains("anciens messages"));
    }

    #[test]
    fn ancien_il_s_ouvre_au_milieu_des_siens() {
        let mut appli = ouverte();
        ouvrir(&mut appli, "$vieux", None);
        assert_eq!(messages(&mut appli, "1", &["$y", "$z"], None, Value::Null), viser("$vieux"));
        // Demandé une fois ; le direct qui arrive encore n'y change rien.
        assert_ne!(messages(&mut appli, "1", &["$vieux", "$y", "$z"], None, Value::Null), viser("$vieux"));
        assert_eq!(choisi(&appli), None);

        let autour = |fin: bool| json!({ "eventId": "$vieux", "atEnd": fin });
        // Lire d'anciens messages ne lit pas les derniers.
        assert_eq!(messages(&mut appli, "2", &["$u", "$vieux", "$v"], None, autour(false)), None);
        assert_eq!(choisi(&appli), Some("$vieux"));
        let vu = ecran(&appli);
        assert!(vu.contains("Vous lisez d’anciens messages.") && vu.contains("PgSuiv"), "{vu}");

        // La suite : par PgSuiv, ou par ↓ sur le dernier.
        let suite = Some(Action::Avancer { room_id: "!s".into() });
        assert_eq!(touche(&mut appli, KeyCode::PageDown), suite);
        assert_eq!(touche(&mut appli, KeyCode::Down), None);
        assert_eq!(choisi(&appli), Some("$v"));
        assert_eq!(touche(&mut appli, KeyCode::Down), suite);
        assert_eq!(choisi(&appli), Some("$v"), "il reste choisi");
        let lu = Some(Action::Lu { room_id: "!s".into(), thread_root: None });
        assert_eq!(messages(&mut appli, "2", &["$u", "$vieux", "$v", "$fin"], None, autour(true)), lu);
        assert_eq!(touche(&mut appli, KeyCode::PageDown), None);
        assert!(!ecran(&appli).contains("PgSuiv"));

        // Les derniers messages.
        let direct = Some(Action::AuDirect { room_id: "!s".into(), puis: vec![] });
        assert_eq!(ctrl_d(&mut appli), direct);
        messages(&mut appli, "3", &["$y", "$z"], None, Value::Null);
        assert_eq!(choisi(&appli), None);
        assert_eq!(ctrl_d(&mut appli), None, "déjà aux derniers messages");
    }

    #[test]
    fn un_message_envoye_ramene_au_direct() {
        let mut appli = ouverte();
        ouvrir(&mut appli, "$vieux", None);
        messages(&mut appli, "1", &["$z"], None, Value::Null);
        messages(&mut appli, "2", &["$vieux"], None, json!({ "eventId": "$vieux", "atEnd": false }));
        appli.coller("bonjour");
        let Some(action) = touche(&mut appli, KeyCode::Enter) else { panic!("rien d'envoyé") };
        // La fin du signal « écrit » peut suivre.
        let action = match action {
            Action::Suite(suite) => suite.into_iter().next().unwrap(),
            action => action,
        };
        let Action::AuDirect { room_id, puis } = action else { panic!("{action:?}") };
        assert_eq!(room_id, "!s");
        assert!(matches!(&puis[..], [Action::Envoyer { texte, .. }] if texte == "bonjour"), "{puis:?}");
        // Le suivant part comme d'habitude.
        assert_eq!(appli.canal_ouvert.as_ref().unwrap().timeline.focus, None);
    }

    /// Un fil se charge en entier : le message y est choisi quand il arrive.
    #[test]
    fn dans_un_fil() {
        let mut appli = ouverte();
        ouvrir(&mut appli, "$r1", Some("$racine"));
        assert_eq!(appli.zone, Zone::Fil);
        assert_ne!(messages(&mut appli, "f", &["$r8", "$r9"], Some("$racine"), Value::Null), viser("$r1"));
        assert_eq!(choisi(&appli), None);
        messages(&mut appli, "f", &["$racine", "$r1", "$r8", "$r9"], Some("$racine"), Value::Null);
        assert_eq!(choisi(&appli), Some("$r1"));
    }
}
