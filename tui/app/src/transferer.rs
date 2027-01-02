//! Transférer un message (#1404), comme au bureau (#616) : « t » sur le message
//! choisi, le canal ou la conversation par son nom, puis une confirmation. Le
//! bureau n'en demande pas ; ici, un texte tapé par mégarde sur un message
//! choisi pourrait sinon l'envoyer ailleurs.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{Frame, style::Stylize, text::Line};

use crate::{
    canaux::Canal,
    etat::{Action, Aller, Appli},
    messages::Message,
    vue::{extrait, fenetre, groupes, liste_de_canaux},
};

/// Le message à transférer, et le choix de sa destination.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transfert {
    pub depuis: Depuis,
    pub nom: String,
    pub extrait: String,
    /// Un fichier d'un canal chiffré porte sa clé : il ne va que vers un canal chiffré.
    pub fichier_chiffre: bool,
    pub aller: Aller,
    /// La destination à confirmer. Elle ne change plus, même si la liste bouge.
    pub vers: Option<Destination>,
}

/// D'où part le message.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Depuis {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub event_id: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Destination {
    pub room_id: String,
    pub nom: String,
    pub direct: bool,
}

impl Destination {
    /// « à Camille », « dans Général ».
    pub fn ou(&self) -> String {
        format!("{} {}", if self.direct { "à" } else { "dans" }, self.nom)
    }
}

impl Transfert {
    /// Pourquoi ce canal ne peut pas recevoir le message.
    fn refus(&self, canal: &Canal) -> Option<&'static str> {
        (self.fichier_chiffre && !canal.encrypted).then_some("non chiffré")
    }
}

impl Appli {
    /// « t » : où transférer le message choisi ?
    pub(crate) fn proposer_le_transfert(&mut self) {
        let Some((room_id, thread_root)) = self.lieu() else { return };
        let Some(message) = self.en_main().filter(|m| Message::transferable(m)) else { return };
        let Some(event_id) = message.event_id.clone() else { return };
        // Un canal absent de la liste : dans le doute, chiffré.
        let chiffre = self.salons.channels.iter().find(|c| c.id == room_id).is_none_or(|c| c.encrypted);
        self.transfert = Some(Transfert {
            nom: message.sender_name.clone(),
            extrait: extrait(&message.texte_lisible(false), 60),
            fichier_chiffre: chiffre && message.attachment.is_some(),
            depuis: Depuis { room_id, thread_root, event_id },
            ..Default::default()
        });
    }

    /// Les destinations possibles : comme « Aller à », sans les canaux remplacés (#1150).
    fn destinations_du_transfert(&self, transfert: &Transfert) -> Vec<&Canal> {
        let mut canaux = self.canaux_nommes(&transfert.aller.texte);
        canaux.retain(|c| c.replaced_by.is_none());
        canaux
    }

    /// Le nom se tape, ↑ ↓ choisissent, Entrée demande confirmation, « o » transfère.
    pub(crate) fn touche_transfert(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let mut transfert = self.transfert.take()?;
        if let Some(vers) = transfert.vers.take() {
            if matches!(cle.code, KeyCode::Char('o' | 'O')) && !ctrl {
                self.info = Some(format!("Transfert {}…", vers.ou()));
                return Some(Action::Transferer { depuis: transfert.depuis, vers });
            }
            // Toute autre touche revient à la liste.
            self.transfert = Some(transfert);
            return None;
        }
        let destinations = self.destinations_du_transfert(&transfert);
        match cle.code {
            KeyCode::Esc => return None,
            KeyCode::Enter => {
                if let Some(canal) = destinations.get(transfert.aller.choisi)
                    && transfert.refus(canal).is_none()
                {
                    let (room_id, nom) = (canal.id.clone(), canal.name.clone());
                    transfert.vers = Some(Destination { room_id, nom, direct: canal.direct() });
                }
            }
            _ => {
                let nombre = destinations.len();
                transfert.aller.touche(cle, ctrl, nombre);
            }
        }
        self.transfert = Some(transfert);
        None
    }
}

pub(crate) fn dessiner(frame: &mut Frame, appli: &Appli, transfert: &Transfert) {
    let message = Line::from(format!("{} : {}", transfert.nom, transfert.extrait).dim());
    if let Some(vers) = &transfert.vers {
        let lignes = vec![message, Line::from(""), Line::from(format!("Il partira {}, de votre part.", vers.ou()))];
        let consigne = Line::from(groupes(&["o : transférer", "Une autre touche : revenir"]).bold());
        fenetre(frame, "Transférer ce message ?", lignes, consigne);
        return;
    }
    let mut lignes = vec![message];
    if transfert.fichier_chiffre {
        lignes.push(Line::from("Ce fichier est chiffré : il ne peut aller que vers un canal chiffré.".dim()));
    }
    lignes.push(Line::from(""));
    let destinations = appli.destinations_du_transfert(transfert);
    lignes.extend(liste_de_canaux(appli, &transfert.aller, &destinations, |c| transfert.refus(c)));
    let consigne = Line::from(groupes(&["Entrée : choisir", "↑ ↓ : se déplacer", "Échap : fermer"]).dim());
    fenetre(frame, "Transférer le message", lignes, consigne);
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    use super::*;
    use crate::etat::Session;

    fn canaux(ordre_de_b: u32) -> String {
        json!({
            "teams": [{ "id": "!e", "name": "Équipe" }],
            "channels": [
                { "id": "!a", "teamIds": ["!e"], "name": "Accueil", "kind": "team", "order": 1, "encrypted": true },
                { "id": "!b", "teamIds": ["!e"], "name": "Budget", "kind": "team", "order": ordre_de_b },
                { "id": "!c", "teamIds": [], "name": "Camille", "kind": "dm", "order": 3, "encrypted": true },
                { "id": "!v", "teamIds": ["!e"], "name": "Vieux", "kind": "team", "order": 0, "replacedBy": "!a" },
                { "id": "!i", "teamIds": ["!e"], "name": "Invitation", "kind": "team", "order": 0, "invited": true },
            ],
        })
        .to_string()
    }

    /// Le canal « Accueil » ouvert, sur trois messages.
    fn ouverte() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir("rooms", &canaux(2));
        appli.canal = Some("!a".into());
        appli.touche(KeyCode::Enter.into());
        let message = |id: &str, corps: &str, kind: &str, fichier: Option<&str>| {
            json!({
                "id": id, "eventId": id, "sender": "@x:s", "senderName": "Dominique", "body": corps, "ts": 1u64,
                "kind": kind, "attachment": fichier.map(|name| json!({ "name": name })),
            })
        };
        let items = [
            message("$sondage", "Quel jour ?", "poll", None),
            message("$fichier", "plan.pdf", "file", Some("plan.pdf")),
            message("$texte", "Réunion à 14 h", "text", None),
        ];
        appli.recevoir("timeline", &json!({ "roomId": "!a", "threadRoot": null, "items": items }).to_string());
        appli
    }

    fn taper(appli: &mut Appli, texte: &str) {
        for c in texte.chars() {
            assert_eq!(appli.touche(KeyCode::Char(c).into()), None);
        }
    }

    fn noms(appli: &Appli) -> Vec<String> {
        let transfert = appli.transfert.as_ref().expect("fenêtre fermée");
        appli.destinations_du_transfert(transfert).iter().map(|c| c.name.clone()).collect()
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(110, 30)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
    }

    #[test]
    fn transferer_le_message_choisi() {
        let mut appli = ouverte();
        // Sans message choisi, « t » s'écrit.
        taper(&mut appli, "t");
        assert_eq!((appli.brouillon.as_str(), &appli.transfert), ("t", &None));
        appli.touche(KeyCode::Backspace.into());

        appli.touche(KeyCode::Up.into());
        assert!(ecran(&appli).contains("t : transférer"));
        taper(&mut appli, "t");
        assert_eq!(noms(&appli), ["Accueil", "Budget", "Camille"], "ni invitation, ni canal remplacé");
        assert!(ecran(&appli).contains("Dominique : Réunion à 14 h"));
        taper(&mut appli, "bud");
        assert_eq!(noms(&appli), ["Budget"]);

        // Rien ne part sans la confirmation, qui nomme la destination.
        assert_eq!(appli.touche(KeyCode::Enter.into()), None);
        assert!(ecran(&appli).contains("Il partira dans Budget, de votre part."));
        assert_eq!(appli.touche(KeyCode::Enter.into()), None);
        assert_eq!(noms(&appli), ["Budget"], "Entrée ne confirme pas : retour à la liste");

        appli.touche(KeyCode::Enter.into());
        // La liste change pendant la confirmation : la destination reste.
        appli.recevoir("rooms", &canaux(9));
        let depuis = Depuis { room_id: "!a".into(), thread_root: None, event_id: "$texte".into() };
        let vers = Destination { room_id: "!b".into(), nom: "Budget".into(), direct: false };
        assert_eq!(appli.touche(KeyCode::Char('o').into()), Some(Action::Transferer { depuis, vers }));
        assert_eq!((&appli.transfert, appli.info.as_deref()), (&None, Some("Transfert dans Budget…")));
        assert!(appli.brouillon.is_empty());
    }

    /// Un fichier d'un canal chiffré porte sa clé : pas vers un canal en clair.
    #[test]
    fn fichier_chiffre_vers_un_canal_chiffre_seulement() {
        let mut appli = ouverte();
        appli.touche(KeyCode::Up.into());
        appli.touche(KeyCode::Up.into());
        taper(&mut appli, "t");
        assert!(ecran(&appli).contains("non chiffré"));
        taper(&mut appli, "budget");
        appli.touche(KeyCode::Enter.into());
        assert_eq!(appli.transfert.as_ref().unwrap().vers, None);
        for _ in 0..6 {
            appli.touche(KeyCode::Backspace.into());
        }
        appli.coller(" cam ");
        appli.touche(KeyCode::Enter.into());
        assert!(ecran(&appli).contains("Il partira à Camille"));
    }

    /// Ni sondage, ni message supprimé ; Échap referme sans rien envoyer.
    #[test]
    fn ce_qui_ne_se_transfere_pas() {
        let mut appli = ouverte();
        appli.touche(KeyCode::Up.into());
        taper(&mut appli, "t");
        assert_eq!(appli.touche(KeyCode::Esc.into()), None);
        assert_eq!(appli.transfert, None);
        assert_eq!(appli.message_choisi().unwrap().id, "$texte");
        appli.touche(KeyCode::Up.into());
        appli.touche(KeyCode::Up.into());
        assert_eq!(appli.message_choisi().unwrap().kind, "poll");
        assert!(!ecran(&appli).contains("t : transférer"));
        taper(&mut appli, "t");
        assert_eq!((appli.brouillon.as_str(), &appli.transfert), ("t", &None));
    }
}
