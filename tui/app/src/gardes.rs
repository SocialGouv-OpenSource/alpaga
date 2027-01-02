//! Messages enregistrés et rappels (#944). « g » et « r » sur un message choisi
//! l'enregistrent ou le rappellent plus tard ; « g » depuis la liste montre les
//! deux. Les messages enregistrés suivent le compte. Les rappels restent dans la
//! base locale de la TUI : ils sonnent dans le terminal où ils ont été posés,
//! ou à son prochain lancement.

use chrono::{DateTime, Days, Local, NaiveTime, TimeDelta};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
};
use serde::{Deserialize, Serialize};

use crate::{
    etat::{Action, Appli, Resultat},
    messages,
    vue::{cadre, extrait, fenetre, groupes, nom_du_canal},
};

/// Les événements du moteur : les deux listes, et un rappel échu.
pub const ENREGISTRES: &str = "saved-messages";
pub const RAPPELS: &str = "reminders";
pub const ECHU: &str = "reminder-due";

/// Un message gardé, comme le moteur l'écrit (`SavedMessage`, `Reminder`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Garde {
    pub key: String,
    pub room_id: String,
    /// Le nom du canal, pour un rappel.
    pub room_name: String,
    pub thread_root: Option<String>,
    pub sender: String,
    pub sender_name: String,
    pub body: String,
    pub ts: u64,
    /// L'heure du rappel ; 0 pour un message enregistré.
    pub at: u64,
    /// Rappel échu (#2004) : il reste dans la liste jusqu'à ce qu'on l'ouvre.
    pub due: bool,
}

impl Garde {
    fn resultat(&self) -> Resultat {
        Resultat {
            event_id: Some(self.key.clone()),
            room_id: self.room_id.clone(),
            thread_root: self.thread_root.clone(),
            ..Default::default()
        }
    }
}

/// La vue « Enregistrés » : les rappels, échus d'abord, puis les messages enregistrés.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gardes {
    pub rappels: Vec<Garde>,
    /// Absents tant que le moteur n'a pas répondu.
    pub enregistres: Option<Vec<Garde>>,
    pub choisi: usize,
    pub erreur: bool,
}

impl Gardes {
    fn tous(&self) -> impl Iterator<Item = &Garde> {
        self.rappels.iter().chain(self.enregistres.iter().flatten())
    }

    fn recaler(&mut self) {
        self.choisi = self.choisi.min(self.tous().count().saturating_sub(1));
    }
}

/// « Me le rappeler » : le message, et le délai choisi.
#[derive(Clone, Debug, PartialEq)]
pub struct Rappel {
    pub message: Garde,
    pub choisi: usize,
}

/// Les délais du bureau (`REMIND_CHOICES`, `Dialogs.tsx`).
const DELAIS: [&str; 4] = ["Dans 30 minutes", "Dans 1 heure", "Dans 2 heures", "Demain à 9 h"];

/// L'heure du rappel, pour le délai `choisi`.
fn echeance(choisi: usize, maintenant: DateTime<Local>) -> u64 {
    let minutes = |n| maintenant + TimeDelta::minutes(n);
    let quand = match choisi {
        0 => minutes(30),
        1 => minutes(60),
        2 => minutes(120),
        _ => {
            let demain = maintenant.date_naive() + Days::new(1);
            let neuf_heures = demain.and_time(NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default());
            neuf_heures.and_local_timezone(Local).earliest().unwrap_or_else(|| minutes(24 * 60))
        }
    };
    u64::try_from(quand.timestamp_millis()).unwrap_or_default()
}

impl Appli {
    /// Le message choisi, s'il se garde : parti, lisible, pas supprimé.
    fn a_garder(&self) -> Option<Garde> {
        let message = self.en_main().filter(|m| m.gardable())?;
        let vue = self.vue_active()?;
        Some(Garde {
            key: message.event_id.clone()?,
            room_id: vue.room_id.clone(),
            room_name: nom_du_canal(self, &vue.room_id),
            thread_root: vue.thread_root.clone(),
            sender: message.sender.clone(),
            sender_name: message.sender_name.clone(),
            body: message.body.clone(),
            ts: message.ts,
            at: 0,
            due: false,
        })
    }

    pub(crate) fn garder_le_message(&self) -> Option<Action> {
        self.a_garder().map(Action::Garder)
    }

    pub(crate) fn proposer_un_rappel(&mut self) {
        self.rappel = self.a_garder().map(|message| Rappel { message, choisi: 0 });
    }

    pub(crate) fn touche_rappel(&mut self, cle: KeyEvent) -> Option<Action> {
        let rappel = self.rappel.as_mut()?;
        match cle.code {
            KeyCode::Esc => self.rappel = None,
            KeyCode::Up => rappel.choisi = rappel.choisi.saturating_sub(1),
            KeyCode::Down => rappel.choisi = (rappel.choisi + 1).min(DELAIS.len() - 1),
            KeyCode::Enter => {
                let Rappel { message, choisi } = self.rappel.take()?;
                return Some(Action::Rappeler(Garde { at: echeance(choisi, Local::now()), ..message }));
            }
            _ => {}
        }
        None
    }

    pub(crate) fn touche_gardes(&mut self, cle: KeyEvent) -> Option<Action> {
        let gardes = self.gardes.as_mut()?;
        match cle.code {
            KeyCode::Esc => self.gardes = None,
            KeyCode::Up => gardes.choisi = gardes.choisi.saturating_sub(1),
            KeyCode::Down => {
                gardes.choisi += 1;
                gardes.recaler();
            }
            KeyCode::Delete => {
                let garde = gardes.tous().nth(gardes.choisi)?;
                let (cle, rappel) = (garde.key.clone(), garde.at > 0);
                return Some(if rappel { Action::OublierLeRappel(cle) } else { Action::NePlusGarder(cle) });
            }
            KeyCode::Enter => {
                let garde = gardes.tous().nth(gardes.choisi)?.clone();
                self.gardes = None;
                return self.ouvrir_le_garde(garde);
            }
            _ => {}
        }
        None
    }

    /// Les listes du moteur, tant que la vue est ouverte ; un rappel échu se
    /// montre dans l'en-tête, et sonne sauf en « Ne pas déranger ».
    pub(crate) fn gardes_recus(&mut self, nom: &str, json: &str) {
        if nom == ECHU {
            let Ok(echu) = serde_json::from_str::<Garde>(json) else { return };
            self.echus.push(echu);
            self.sonner |= !self.silence;
            return;
        }
        let liste = serde_json::from_str::<Vec<Garde>>(json);
        // Retiré ou reporté (#2004), un rappel échu quitte aussi l'en-tête.
        if let (RAPPELS, Ok(rappels)) = (nom, &liste) {
            self.echus.retain(|echu| rappels.iter().any(|r| r.due && r.key == echu.key));
        }
        let Some(gardes) = self.gardes.as_mut() else { return };
        gardes.erreur |= liste.is_err();
        let liste = liste.unwrap_or_default();
        if nom == RAPPELS {
            gardes.rappels = liste;
        } else {
            gardes.enregistres = Some(liste);
        }
        gardes.recaler();
    }

    /// Ctrl+R : ouvre le message du premier rappel échu.
    pub(crate) fn ouvrir_le_rappel(&mut self) -> Option<Action> {
        let echu = self.echus.remove(0);
        self.fermer_les_fenetres();
        self.ouvrir_le_garde(echu)
    }

    /// Ouvre un message gardé. Un rappel échu (#2004) a fini son travail : il quitte la
    /// liste et l'en-tête.
    fn ouvrir_le_garde(&mut self, garde: Garde) -> Option<Action> {
        let ouvrir = self.ouvrir_resultat(garde.resultat());
        if !garde.due {
            return ouvrir;
        }
        self.echus.retain(|echu| echu.key != garde.key);
        Some(Action::Suite(ouvrir.into_iter().chain([Action::OublierLeRappel(garde.key)]).collect()))
    }
}

/// Le rappel échu, pour l'en-tête de l'écran.
pub(crate) fn entete(appli: &Appli) -> Option<Span<'static>> {
    let echu = appli.echus.first()?;
    let autres = match appli.echus.len() - 1 {
        0 => String::new(),
        n => format!(" (+{n})"),
    };
    let texte = extrait(&echu.body, 40);
    Some(Span::raw(format!("   Rappel{autres} : {} : {texte}   Ctrl+R : ouvrir", echu.sender_name)).yellow().bold())
}

pub(crate) fn fenetre_rappel(frame: &mut Frame, rappel: &Rappel) {
    let mut lignes = vec![Line::from(extrait(&rappel.message.body, 120).italic()), Line::from("")];
    for (i, delai) in DELAIS.iter().enumerate() {
        let choisi = i == rappel.choisi;
        let ligne = Line::from(format!("{} {delai}", if choisi { "›" } else { " " }));
        lignes.push(if choisi { ligne.reversed() } else { ligne });
    }
    let consigne = Line::from(groupes(&["Entrée : me le rappeler", "↑ ↓ : choisir", "Échap : annuler"]).dim());
    fenetre(frame, "Me le rappeler", lignes, consigne);
}

/// La vue, à droite de la liste des canaux.
pub(crate) fn dessiner(frame: &mut Frame, zone: Rect, appli: &Appli, gardes: &Gardes) {
    let titre = "Rappels et messages enregistrés";
    let vide = gardes.tous().next().is_none();
    let etat = if gardes.erreur {
        Some("Les messages enregistrés n’ont pas pu être lus.")
    } else if gardes.enregistres.is_none() {
        Some("Lecture des messages enregistrés…")
    } else if vide {
        Some(
            "Aucun message. Dans un canal, choisissez un message avec ↑, puis « g » pour l’enregistrer ou « r » pour qu’Alpaga vous le rappelle.",
        )
    } else {
        None
    };
    if let Some(etat) = etat.filter(|_| vide) {
        let texte = Paragraph::new(Line::from(etat.dim())).wrap(Wrap { trim: false });
        return frame.render_widget(texte.block(cadre(titre)), zone);
    }
    let largeur = usize::from(zone.width.saturating_sub(6)).max(10);
    let maintenant = Local::now();
    let elements: Vec<ListItem> = gardes
        .tous()
        .map(|g| {
            let quand = if g.at > 0 {
                let echu = if g.due { "échu " } else { "" };
                Span::raw(format!("Rappel {echu}{}", messages::heure(g.at, maintenant))).yellow()
            } else {
                Span::raw(messages::heure(g.ts, maintenant)).dim()
            };
            let fil = if g.thread_root.is_some() { " · fil" } else { "" };
            let lieu = Span::raw(format!("  {}{fil}", nom_du_canal(appli, &g.room_id))).dim();
            // Enregistré sur un autre appareil et pas encore lu ici : sans détails.
            let corps = if g.body.is_empty() { "Message à ouvrir dans son canal".to_owned() } else { g.body.clone() };
            ListItem::new(vec![
                Line::from(vec![quand, Span::raw("  "), Span::raw(g.sender_name.clone()).bold(), lieu]),
                Line::from(format!("  {}", extrait(&corps, largeur))),
            ])
        })
        .collect();
    let liste = List::new(elements)
        .block(cadre(titre))
        .highlight_symbol("› ")
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(liste, zone, &mut ListState::default().with_selected(Some(gardes.choisi)));
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Timelike};
    use crossterm::event::KeyModifiers;

    use super::*;
    use crate::etat::{Session, Zone};

    fn dans_un_canal() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir("rooms", r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team"}]}"#);
        appli.touche(KeyCode::Enter.into());
        let timeline = r#"{"roomId": "!s", "items": [{"id": "s", "eventId": "$s", "kind": "redacted"},
            {"id": "m", "eventId": "$m", "kind": "text", "sender": "@camille:serveur", "senderName": "Camille",
             "body": "À relire", "ts": 5}]}"#;
        appli.recevoir("timeline", timeline);
        appli.touche(KeyCode::Up.into());
        appli
    }

    fn garde(at: u64) -> Garde {
        Garde {
            key: "$m".into(),
            room_id: "!s".into(),
            room_name: "salon".into(),
            thread_root: None,
            sender: "@camille:serveur".into(),
            sender_name: "Camille".into(),
            body: "À relire".into(),
            ts: 5,
            at,
            due: false,
        }
    }

    #[test]
    fn echeances() {
        let maintenant = Local.with_ymd_and_hms(2026, 12, 23, 17, 5, 0).unwrap();
        let dans = |choisi| (echeance(choisi, maintenant) - maintenant.timestamp_millis() as u64) / 60_000;
        assert_eq!([dans(0), dans(1), dans(2)], [30, 60, 120]);
        let demain = Local.timestamp_millis_opt(echeance(3, maintenant) as i64).unwrap();
        assert_eq!((demain.date_naive() - maintenant.date_naive(), demain.hour()), (TimeDelta::days(1), 9));
    }

    /// « g » et « r » sur un message ; ni l'un ni l'autre sur un message supprimé.
    #[test]
    fn garder_et_rappeler() {
        let mut appli = dans_un_canal();
        assert_eq!(appli.touche(KeyCode::Char('g').into()), Some(Action::Garder(garde(0))));
        assert_eq!(appli.touche(KeyCode::Char('r').into()), None);
        appli.touche(KeyCode::Down.into());
        let Some(Action::Rappeler(rappel)) = appli.touche(KeyCode::Enter.into()) else { panic!("rappel attendu") };
        assert!(rappel.at > 0 && Garde { at: 0, ..rappel } == garde(0));
        assert_eq!(appli.rappel, None);
        appli.touche(KeyCode::Up.into());
        assert_eq!(appli.touche(KeyCode::Char('g').into()), None);
        assert_eq!(appli.brouillon, "g");
    }

    /// La vue : les rappels d'abord ; Suppr retire l'un ou l'autre, Entrée ouvre.
    #[test]
    fn liste_des_gardes() {
        let mut appli = dans_un_canal();
        appli.touche(KeyCode::Esc.into());
        appli.touche(KeyCode::Esc.into());
        assert_eq!(appli.touche(KeyCode::Char('g').into()), Some(Action::LireLesGardes));
        let liste = |at| serde_json::to_string(&[garde(at)]).unwrap();
        appli.recevoir(RAPPELS, &liste(1_800_000_000_000));
        appli.recevoir(ENREGISTRES, &liste(0));
        assert_eq!(appli.touche(KeyCode::Delete.into()), Some(Action::OublierLeRappel("$m".into())));
        for _ in 0..3 {
            appli.touche(KeyCode::Down.into());
        }
        assert_eq!(appli.touche(KeyCode::Delete.into()), Some(Action::NePlusGarder("$m".into())));
        appli.recevoir(ENREGISTRES, "[]");
        assert_eq!(appli.gardes.as_ref().unwrap().choisi, 0);
        assert!(matches!(appli.touche(KeyCode::Enter.into()), Some(Action::Ouvrir { .. })));
        assert_eq!((appli.gardes.is_none(), appli.zone), (true, Zone::Canal));
        appli.touche(KeyCode::Esc.into());
        appli.touche(KeyCode::Char('g').into());
        appli.recevoir(ENREGISTRES, "null");
        assert!(appli.gardes.as_ref().unwrap().erreur);
    }

    /// Ce que la TUI écrit se lit comme `SavedMessage` et `Reminder` du moteur :
    /// la demande va jusqu'à lui, qui refuse faute de session.
    #[tokio::test]
    async fn gardes_lus_par_le_moteur() {
        use std::sync::Arc;
        let (hote, mut recus) = crate::hote::Hote::essai(std::env::temp_dir());
        let retour = hote.emetteur();
        let service = Arc::new(alpaga_moteur::MatrixService::with_host(Box::new(hote), None));
        for action in [Action::Garder(garde(0)), Action::Rappeler(garde(7))] {
            crate::etat::executer(&service, &retour, action);
            let refus = recus.recv().await.unwrap();
            assert_eq!(refus.nom, crate::etat::AVIS);
            assert!(refus.json.contains("connecté"), "{}", refus.json);
        }
    }

    /// Un rappel échu reste dans l'en-tête, sans prendre les touches, jusqu'à Ctrl+R.
    #[test]
    fn rappel_echu() {
        let mut appli = dans_un_canal();
        appli.touche(KeyCode::Esc.into());
        let echu = Garde { due: true, ..garde(1) };
        appli.recevoir(ECHU, &serde_json::to_string(&echu).unwrap());
        appli.recevoir(RAPPELS, &serde_json::to_string(&[&echu]).unwrap());
        assert!(appli.sonner());
        assert!(entete(&appli).unwrap().content.contains("Camille : À relire"));
        appli.touche(KeyCode::Char('o').into());
        assert_eq!(appli.brouillon, "o");
        appli.touche(KeyCode::Backspace.into());
        appli.touche(KeyCode::Esc.into());
        let ctrl_r = KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL);
        // Ouvert, il quitte la liste (#2004).
        let Some(Action::Suite(suite)) = appli.touche(ctrl_r) else { panic!("ouvrir, puis oublier") };
        assert!(matches!(suite.first(), Some(Action::Ouvrir { .. })));
        assert_eq!(suite.last(), Some(&Action::OublierLeRappel("$m".into())));
        assert!(entete(&appli).is_none());
        appli.silence = true;
        appli.recevoir(ECHU, &serde_json::to_string(&echu).unwrap());
        assert!(!appli.sonner());
        // Retiré ou reporté ailleurs, il quitte l'en-tête.
        appli.recevoir(RAPPELS, &serde_json::to_string(&[garde(2)]).unwrap());
        assert!(entete(&appli).is_none());
    }
}
