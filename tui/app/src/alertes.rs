//! La fenêtre « Notifications » (#933), par « a » depuis la liste : ce qui
//! notifie dans le canal choisi, et les mots-clés du compte. Ces réglages sont
//! dans les règles du compte : ils valent aussi dans Alpaga et sur le téléphone.

use alpaga_moteur::model::NotifyMode;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    style::Stylize,
    text::{Line, Span},
};

use crate::{
    canaux::Canal,
    etat::{Action, Appli},
    vue::{fenetre, groupes},
};

/// L'événement de la TUI qui porte les mots-clés du compte.
pub const MOTS: &str = "tui:mots-cles";

/// Le niveau est enregistré, mais « ignorer @room », réglé dans l'app, n'a pas
/// pu être remis (#1194). Ce réglage n'est pas proposé ici : l'avis y renvoie.
pub const ROOM_PERDU: &str =
    "Le niveau est enregistré, mais Tchap n’a pas gardé le réglage qui ignore @room. Vérifiez-le dans l’app Alpaga.";

/// Les quatre niveaux du bureau (`notifyLevels`), dans le même ordre.
const NIVEAUX: [(Option<NotifyMode>, &str); 4] = [
    (None, "Par défaut"),
    (Some(NotifyMode::All), "Tous les messages"),
    (Some(NotifyMode::Mentions), "Mentions et mots-clés"),
    (Some(NotifyMode::Mute), "Aucune (sourdine)"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Alertes {
    /// Le canal réglé ; absent sur une invitation, ou sans canal.
    pub room_id: Option<String>,
    /// La ligne choisie : les niveaux, les mots-clés, puis « Ajouter ».
    pub choisi: usize,
    /// Le mot-clé à ajouter.
    pub texte: String,
    /// Absents tant que le moteur n'a pas répondu.
    pub mots: Option<Vec<String>>,
}

/// Ce que désigne la ligne choisie.
#[derive(Debug, PartialEq)]
enum Ligne<'a> {
    Niveau(Option<NotifyMode>),
    Mot(&'a str),
    Ajouter,
}

impl Alertes {
    fn niveaux(&self) -> usize {
        if self.room_id.is_some() { NIVEAUX.len() } else { 0 }
    }

    /// La dernière ligne, « Ajouter ».
    fn derniere(&self) -> usize {
        self.niveaux() + self.mots.as_ref().map_or(0, Vec::len)
    }

    fn ligne(&self) -> Ligne<'_> {
        if self.choisi < self.niveaux() {
            return Ligne::Niveau(NIVEAUX[self.choisi].0);
        }
        let mot = self.mots.as_ref().and_then(|mots| mots.get(self.choisi - self.niveaux()));
        mot.map_or(Ligne::Ajouter, |mot| Ligne::Mot(mot))
    }
}

impl Appli {
    /// Le canal choisi dans la liste, s'il se règle.
    fn canal_a_regler(&self) -> Option<&Canal> {
        let id = self.canal.as_ref()?;
        self.salons.channels.iter().find(|c| &c.id == id && !c.invited)
    }

    pub(crate) fn ouvrir_les_alertes(&mut self) -> Option<Action> {
        let canal = self.canal_a_regler();
        // Le curseur part du niveau en vigueur.
        let choisi = canal.and_then(|c| NIVEAUX.iter().position(|(mode, _)| *mode == c.notify)).unwrap_or(0);
        self.alertes = Some(Alertes { room_id: canal.map(|c| c.id.clone()), choisi, ..Default::default() });
        Some(Action::LireLesMots)
    }

    pub(crate) fn mots_recus(&mut self, json: &str) {
        let (Some(alertes), Ok(mots)) = (self.alertes.as_mut(), serde_json::from_str::<Vec<String>>(json)) else {
            return;
        };
        let sur_ajouter = alertes.choisi == alertes.derniere();
        alertes.mots = Some(mots);
        alertes.choisi = if sur_ajouter { alertes.derniere() } else { alertes.choisi.min(alertes.derniere()) };
    }

    pub(crate) fn touche_alertes(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let alertes = self.alertes.as_mut()?;
        match cle.code {
            KeyCode::Esc => self.alertes = None,
            KeyCode::Up => alertes.choisi = alertes.choisi.saturating_sub(1),
            KeyCode::Down => alertes.choisi = (alertes.choisi + 1).min(alertes.derniere()),
            KeyCode::Backspace => {
                alertes.texte.pop();
            }
            // Ce qui se tape est un mot-clé à ajouter.
            KeyCode::Char(c) if !ctrl => {
                alertes.texte.push(c);
                alertes.choisi = alertes.derniere();
            }
            KeyCode::Delete => {
                if let Ligne::Mot(mot) = alertes.ligne() {
                    return Some(Action::RetirerUnMot(mot.to_owned()));
                }
            }
            KeyCode::Enter => match alertes.ligne() {
                Ligne::Niveau(mode) => {
                    return Some(Action::Notifier { room_id: alertes.room_id.clone()?, mode });
                }
                Ligne::Ajouter if !alertes.texte.trim().is_empty() => {
                    let mot = std::mem::take(&mut alertes.texte);
                    return Some(Action::AjouterUnMot(mot.trim().to_owned()));
                }
                _ => {}
            },
            _ => {}
        }
        None
    }
}

pub(crate) fn dessiner(frame: &mut Frame, appli: &Appli, alertes: &Alertes) {
    let mut lignes = Vec::new();
    let montrer = |i: usize, texte: String| {
        let choisie = i == alertes.choisi;
        let ligne = Line::from(format!("{} {texte}", if choisie { "›" } else { " " }));
        if choisie { ligne.reversed() } else { ligne }
    };
    let canal = appli.salons.channels.iter().find(|c| Some(&c.id) == alertes.room_id.as_ref());
    if let Some(canal) = canal {
        lignes.push(Line::from(vec![Span::raw("Notifier dans "), Span::raw(canal.name.clone()).bold()]));
        for (i, (mode, nom)) in NIVEAUX.iter().enumerate() {
            let marque = if canal.notify == *mode { "●" } else { "○" };
            let defaut = match mode {
                None if canal.direct() => " : tous les messages",
                None => " : mentions et mots-clés",
                Some(_) => "",
            };
            lignes.push(montrer(i, format!("{marque} {nom}{defaut}")));
        }
        lignes.push(Line::from(""));
    }
    lignes.push(Line::from("Vos mots-clés, dans tous les canaux"));
    match &alertes.mots {
        None => lignes.push(Line::from("  Lecture…".dim())),
        Some(mots) => {
            for (i, mot) in mots.iter().enumerate() {
                lignes.push(montrer(alertes.niveaux() + i, mot.clone()));
            }
        }
    }
    lignes.push(montrer(alertes.derniere(), format!("Ajouter : {}▏", alertes.texte)));
    let suppr = if cfg!(target_os = "macos") { "fn+⌫ : retirer le mot-clé" } else { "Suppr : retirer le mot-clé" };
    let consigne = Line::from(groupes(&["Entrée : choisir ou ajouter", suppr, "Échap : fermer"]).dim());
    fenetre(frame, "Notifications", lignes, consigne);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::etat::Session;

    fn ouverte() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli
    }

    fn touche(appli: &mut Appli, code: KeyCode) -> Option<Action> {
        appli.touche(code.into())
    }

    /// Le niveau du canal et les mots-clés du compte ; ce qui se tape va au
    /// mot-clé à ajouter.
    #[test]
    fn niveau_et_mots_cles() {
        let mut appli = ouverte();
        let rooms = r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team", "notify": "mentions"}]}"#;
        appli.recevoir("rooms", rooms);
        assert_eq!(touche(&mut appli, KeyCode::Char('a')), Some(Action::LireLesMots));
        assert_eq!(appli.alertes.as_ref().unwrap().choisi, 2, "le niveau en vigueur");
        touche(&mut appli, KeyCode::Down);
        let sourdine = Action::Notifier { room_id: "!s".into(), mode: Some(NotifyMode::Mute) };
        assert_eq!(touche(&mut appli, KeyCode::Enter), Some(sourdine));

        appli.recevoir(MOTS, r#"["astreinte", "budget"]"#);
        for _ in 0..2 {
            touche(&mut appli, KeyCode::Down);
        }
        assert_eq!(touche(&mut appli, KeyCode::Delete), Some(Action::RetirerUnMot("budget".into())));
        appli.recevoir(MOTS, r#"["astreinte"]"#);
        for c in "paie ".chars() {
            assert_eq!(touche(&mut appli, KeyCode::Char(c)), None);
        }
        assert_eq!(touche(&mut appli, KeyCode::Enter), Some(Action::AjouterUnMot("paie".into())));
        // Rien à ajouter ni à retirer : rien ne part.
        assert_eq!(touche(&mut appli, KeyCode::Enter), None);
        assert_eq!(touche(&mut appli, KeyCode::Delete), None);
        touche(&mut appli, KeyCode::Esc);
        assert_eq!(appli.alertes, None);
    }

    /// Sur une invitation, seulement les mots-clés.
    #[test]
    fn sans_canal_a_regler() {
        let mut appli = ouverte();
        appli.recevoir("rooms", r#"{"channels": [{"id": "!i", "name": "x", "kind": "team", "invited": true}]}"#);
        touche(&mut appli, KeyCode::Char('a'));
        appli.recevoir(MOTS, r#"["paie"]"#);
        assert_eq!(touche(&mut appli, KeyCode::Enter), None);
        touche(&mut appli, KeyCode::Up);
        assert_eq!(touche(&mut appli, KeyCode::Delete), Some(Action::RetirerUnMot("paie".into())));
    }

    #[test]
    fn a_l_ecran() {
        use ratatui::{Terminal, backend::TestBackend};
        let mut appli = ouverte();
        appli.recevoir("rooms", r#"{"channels": [{"id": "!s", "name": "salon", "kind": "dm", "notify": "mute"}]}"#);
        touche(&mut appli, KeyCode::Char('a'));
        appli.recevoir(MOTS, r#"["astreinte"]"#);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, &appli)).unwrap();
        let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        for attendu in ["○ Par défaut : tous les messages", "› ● Aucune (sourdine)", "astreinte", "Ajouter : "] {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }
    }
}
