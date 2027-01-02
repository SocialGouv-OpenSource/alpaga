//! Les fichiers d'un canal (#1587), comme « Fichiers du canal » du bureau
//! (`FilesPanel`) : ceux que le moteur trouve en remontant l'historique sur
//! l'appareil, les plus récents d'abord. La vue dit jusqu'où il a cherché.
//!
//! L'antivirus de Tchap passe avant tout téléchargement : le moteur s'en charge
//! (`media_save`), la vue montre son verdict. Rien n'y tient à la couleur, pour
//! un lecteur d'écran.

use std::collections::{HashMap, HashSet};

use chrono::{Local, TimeZone};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
};
use serde::Deserialize;

use crate::{
    etat::{Action, Appli, Resultat},
    messages::{self, Message, couper, nom_visible},
    vue::{cadre, nom_du_canal, repliees},
};

/// Les événements de la TUI : les fichiers trouvés, et le verdict de
/// l'antivirus sur l'un d'eux.
pub const FICHIERS: &str = "tui:fichiers";
pub const VERDICT: &str = "tui:antivirus";

/// La vue ouverte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Partages {
    pub room_id: String,
    pub trouves: Trouves,
    pub choisi: usize,
    pub en_cours: bool,
    pub erreur: bool,
}

/// Les fichiers trouvés, comme le moteur les rend (`RoomFiles`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Trouves {
    pub files: Vec<Fichier>,
    /// Tout l'historique a été parcouru.
    pub at_start: bool,
    /// La date du plus ancien message parcouru.
    pub searched_since: Option<u64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Fichier {
    pub message: Message,
    pub thread_root: Option<String>,
}

/// Où en est l'antivirus ; un fichier absent n'a pas été demandé.
#[derive(Clone, Debug, PartialEq)]
pub enum Analyse {
    Attendue,
    Sain,
    Bloque,
    /// Sans feu vert, rien ne se télécharge.
    Impossible(String),
}

/// Ce que la TUI retient de ses recherches, jusqu'à la déconnexion.
#[derive(Debug, Default)]
pub struct Connus {
    /// Les canaux déjà parcourus : les rouvrir ne remonte pas plus loin.
    parcourus: HashSet<String>,
    analyses: HashMap<String, Analyse>,
}

/// La réponse à [`Action::LireLesFichiers`], écrite par `executer`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recus {
    room_id: String,
    /// `null` : le moteur n'a pas pu chercher.
    trouves: Option<Trouves>,
}

/// La réponse à [`Action::Analyser`], pour un fichier.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rendu {
    event_id: String,
    /// `clean` ou `blocked` ; absent si l'analyse a échoué.
    verdict: Option<String>,
    #[serde(default)]
    erreur: String,
}

/// « 512 octets », « 86 Ko », « 1,2 Mo », comme `formatSize` du bureau.
fn taille(octets: u64) -> String {
    if octets < 1024 {
        return format!("{octets} {}", if octets < 2 { "octet" } else { "octets" });
    }
    let mut valeur = octets as f64 / 1024.0;
    let mut unites = ["Ko", "Mo", "Go"].into_iter().peekable();
    let mut unite = unites.next().unwrap_or_default();
    while valeur >= 1024.0 && unites.peek().is_some() {
        valeur /= 1024.0;
        unite = unites.next().unwrap_or_default();
    }
    let nombre = if valeur < 10.0 { format!("{valeur:.1}") } else { format!("{valeur:.0}") };
    format!("{} {unite}", nombre.trim_end_matches(".0").replace('.', ","))
}

impl Partages {
    /// Combien de fichiers, et jusqu'où la recherche est allée.
    fn bilan(&self) -> String {
        let nombre = match self.trouves.files.len() {
            0 => "Aucun fichier trouvé.".to_owned(),
            1 => "1 fichier.".to_owned(),
            n => format!("{n} fichiers."),
        };
        let depuis = self.trouves.searched_since.and_then(|ts| i64::try_from(ts).ok());
        let depuis = depuis.and_then(|ms| Local.timestamp_millis_opt(ms).single());
        match depuis {
            _ if self.trouves.at_start => format!("{nombre} Tout l’historique du canal a été parcouru."),
            Some(jour) => format!("{nombre} Recherche faite jusqu’au {}.", jour.format("%d/%m/%Y")),
            None => nombre,
        }
    }

    /// Les phrases au-dessus de la liste.
    fn etat(&self) -> Vec<String> {
        if self.en_cours {
            return vec!["Recherche des fichiers…".into()];
        }
        if self.erreur {
            return vec!["Les fichiers n’ont pas pu être cherchés. « p » pour réessayer.".into()];
        }
        let suite = (!self.trouves.at_start).then(|| "« p » pour chercher plus loin dans le passé.".to_owned());
        [self.bilan()].into_iter().chain(suite).collect()
    }
}

impl Appli {
    pub(crate) fn ouvrir_les_fichiers(&mut self, room_id: String) -> Option<Action> {
        self.partages = Some(Partages { room_id, ..Default::default() });
        self.chercher_des_fichiers(false)
    }

    /// Une page d'historique de plus la première fois, ou à la demande ; sinon
    /// la liste déjà trouvée, avec ce qui est arrivé depuis.
    fn chercher_des_fichiers(&mut self, plus_loin: bool) -> Option<Action> {
        let partages = self.partages.as_mut().filter(|p| !p.en_cours)?;
        partages.en_cours = true;
        let room_id = partages.room_id.clone();
        let plus_loin = plus_loin || !self.fichiers_connus.parcourus.contains(&room_id);
        Some(Action::LireLesFichiers { room_id, plus_loin })
    }

    /// Les fichiers trouvés ; ceux que l'antivirus n'a pas vus lui sont demandés.
    pub(crate) fn fichiers_recus(&mut self, json: &str) -> Option<Action> {
        let recus = match serde_json::from_str::<Recus>(json) {
            Ok(recus) => recus,
            Err(e) => {
                tracing::warn!("fichiers illisibles : {e}");
                return None;
            }
        };
        if recus.trouves.is_some() {
            self.fichiers_connus.parcourus.insert(recus.room_id.clone());
        }
        let partages = self.partages.as_mut().filter(|p| p.room_id == recus.room_id)?;
        partages.en_cours = false;
        partages.erreur = recus.trouves.is_none();
        let trouves = recus.trouves?;
        // Le même fichier reste choisi, même si d'autres sont arrivés.
        let avant = partages.trouves.files.get(partages.choisi).map(|f| f.message.id.clone());
        let place = avant.and_then(|id| trouves.files.iter().position(|f| f.message.id == id));
        partages.choisi = place.unwrap_or(0);
        partages.trouves = trouves;
        let analyses = &mut self.fichiers_connus.analyses;
        let mut nouveaux = Vec::new();
        for id in partages.trouves.files.iter().filter_map(|f| f.message.event_id.as_ref()) {
            if !analyses.contains_key(id) {
                analyses.insert(id.clone(), Analyse::Attendue);
                nouveaux.push(id.clone());
            }
        }
        (!nouveaux.is_empty()).then_some(Action::Analyser(nouveaux))
    }

    pub(crate) fn verdict_recu(&mut self, json: &str) {
        let Ok(rendu) = serde_json::from_str::<Rendu>(json) else { return };
        let analyse = match rendu.verdict.as_deref() {
            Some("clean") => Analyse::Sain,
            Some("blocked") => Analyse::Bloque,
            _ => Analyse::Impossible(rendu.erreur),
        };
        self.fichiers_connus.analyses.insert(rendu.event_id, analyse);
    }

    pub(crate) fn touche_partages(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let partages = self.partages.as_mut()?;
        match cle.code {
            KeyCode::Esc => {
                self.partages = None;
                return self.lire_la_conversation();
            }
            KeyCode::Up => partages.choisi = partages.choisi.saturating_sub(1),
            KeyCode::Down if partages.choisi + 1 < partages.trouves.files.len() => partages.choisi += 1,
            KeyCode::Char('p') if !ctrl && !partages.trouves.at_start => return self.chercher_des_fichiers(true),
            KeyCode::Char('s') if !ctrl => return self.telecharger_le_fichier(Action::Enregistrer),
            KeyCode::Char('f') if !ctrl => return self.telecharger_le_fichier(Action::OuvrirLeFichier),
            KeyCode::Enter => {
                let fichier = partages.trouves.files.get(partages.choisi)?;
                let resultat = Resultat {
                    event_id: Some(fichier.message.event_id.clone()?),
                    room_id: partages.room_id.clone(),
                    thread_root: fichier.thread_root.clone(),
                    ..Default::default()
                };
                self.fermer_les_fenetres();
                return self.ouvrir_resultat(resultat).or_else(|| self.lire_la_conversation());
            }
            _ => {}
        }
        None
    }

    /// Le moteur redemande toujours le feu vert de l'antivirus avant de
    /// télécharger ; un fichier déjà refusé ne lui est pas même demandé.
    fn telecharger_le_fichier(&mut self, action: fn(String) -> Action) -> Option<Action> {
        let partages = self.partages.as_ref()?;
        let message = &partages.trouves.files.get(partages.choisi)?.message;
        let event_id = message.event_id.clone().filter(|_| message.enregistrable())?;
        let enregistrer = action(event_id.clone());
        match self.fichiers_connus.analyses.get(&event_id) {
            Some(Analyse::Bloque) => {
                self.avis = Some("Ce fichier est bloqué par l’antivirus de Tchap : il ne se télécharge pas.".into());
                None
            }
            Some(Analyse::Sain) => {
                self.info = Some("Téléchargement…".into());
                Some(enregistrer)
            }
            Some(Analyse::Impossible(_)) => {
                self.info = Some("Nouvelle analyse antivirus, puis téléchargement si le fichier est sain…".into());
                self.fichiers_connus.analyses.insert(event_id.clone(), Analyse::Attendue);
                Some(Action::Suite(vec![Action::Analyser(vec![event_id]), enregistrer]))
            }
            Some(Analyse::Attendue) | None => {
                self.info = Some("Analyse antivirus, puis téléchargement si le fichier est sain…".into());
                Some(enregistrer)
            }
        }
    }

    /// Ce que l'antivirus en dit, en toutes lettres ; rien s'il est sain.
    fn analyse(&self, message: &Message) -> Option<String> {
        match self.fichiers_connus.analyses.get(message.event_id.as_ref()?) {
            Some(Analyse::Sain) => None,
            Some(Analyse::Bloque) => Some("bloqué par l’antivirus de Tchap".into()),
            Some(Analyse::Impossible(erreur)) => Some(format!("analyse antivirus impossible : {erreur}")),
            Some(Analyse::Attendue) | None => Some("pas encore analysé par l’antivirus".into()),
        }
    }
}

/// La vue, à droite de la liste des canaux.
pub(crate) fn dessiner(frame: &mut Frame, zone: Rect, appli: &Appli, partages: &Partages) {
    let titre = format!("Fichiers : {}", nom_du_canal(appli, &partages.room_id));
    let bloc = cadre(&titre);
    let interieur = bloc.inner(zone);
    frame.render_widget(bloc, zone);
    let etat: Vec<Line> = partages.etat().into_iter().map(Line::from).collect();
    let hauteur = etat.iter().map(|ligne| repliees(ligne, interieur.width)).sum::<u16>() + 1;
    let [haut, bas] = Layout::vertical([Constraint::Length(hauteur), Constraint::Min(0)]).areas(interieur);
    frame.render_widget(Paragraph::new(etat).wrap(Wrap { trim: false }), haut);

    let largeur = usize::from(bas.width.saturating_sub(4)).max(10);
    let maintenant = Local::now();
    let elements: Vec<ListItem> = partages
        .trouves
        .files
        .iter()
        .map(|Fichier { message, thread_root }| {
            let piece = message.attachment.clone().unwrap_or_default();
            // Le nom en entier (#1485), sur plusieurs lignes s'il le faut.
            let nom = couper(&nom_visible(&piece.name), largeur);
            let details = [
                piece.size.map(taille),
                Some(message.sender_name.clone()),
                Some(messages::heure(message.ts, maintenant)),
                thread_root.is_some().then(|| "dans un fil".to_owned()),
            ];
            let details = details.into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let mut lignes: Vec<Line> = nom.into_iter().map(|l| Line::from(Span::raw(l).bold())).collect();
            // Le verdict sur sa ligne : il ne se perd pas au milieu des détails.
            for texte in [Some(details), appli.analyse(message)].into_iter().flatten() {
                lignes.extend(couper(&texte, largeur).into_iter().map(|l| Line::from(format!("  {l}"))));
            }
            ListItem::new(lignes)
        })
        .collect();
    let liste =
        List::new(elements).highlight_symbol("› ").highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    let choisi = (!partages.trouves.files.is_empty()).then_some(partages.choisi);
    frame.render_stateful_widget(liste, bas, &mut ListState::default().with_selected(choisi));
}

#[cfg(test)]
mod tests {
    use alpaga_moteur::model;
    use crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::{Value, json};

    use super::*;
    use crate::etat::{INFO, Session};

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

    fn message(id: &str, nom: &str) -> Value {
        json!({ "id": id, "eventId": id, "sender": "@c:s", "senderName": "Camille", "ts": 1_766_000_000_000u64,
                "kind": "file", "body": nom, "attachment": { "name": nom, "size": 1_300_000 } })
    }

    /// La réponse du moteur : des fichiers, du plus récent au plus ancien.
    fn trouver(appli: &mut Appli, fichiers: &[(&str, &str, Option<&str>)], au_debut: bool) -> Option<Action> {
        let files: Vec<Value> =
            fichiers.iter().map(|(id, nom, fil)| json!({ "message": message(id, nom), "threadRoot": fil })).collect();
        let trouves = json!({ "files": files, "atStart": au_debut, "searchedSince": 1_764_763_200_000u64 });
        appli.recevoir(FICHIERS, &json!({ "roomId": "!s", "trouves": trouves }).to_string())
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
    }

    fn lire(plus_loin: bool) -> Option<Action> {
        Some(Action::LireLesFichiers { room_id: "!s".into(), plus_loin })
    }

    /// Ce que le moteur écrit se lit : un champ renommé casse cet essai.
    #[test]
    fn fichiers_du_moteur() {
        let envoye =
            model::RoomFiles { room_id: "!s".into(), files: Vec::new(), at_start: true, searched_since: Some(5) };
        let lu: Trouves = serde_json::from_value(serde_json::to_value(&envoye).unwrap()).unwrap();
        assert_eq!(lu, Trouves { files: Vec::new(), at_start: true, searched_since: Some(5) });
        let piece =
            model::Attachment { name: "a.pdf".into(), size: Some(3), mimetype: None, width: None, height: None };
        let lue: messages::PieceJointe = serde_json::from_value(serde_json::to_value(&piece).unwrap()).unwrap();
        assert_eq!((lue.name.as_str(), lue.size), ("a.pdf", Some(3)));
    }

    #[test]
    fn chercher_et_aller_au_message() {
        let mut appli = ouverte();
        assert_eq!(appli.touche(KeyCode::Char('o').into()), lire(true));
        assert!(ecran(&appli).contains("Recherche des fichiers…"));
        assert_eq!(appli.touche(KeyCode::Char('p').into()), None, "une recherche à la fois");
        let analyser = trouver(&mut appli, &[("$b", "plan.pdf", None), ("$a", "budget.ods", Some("$fil"))], false);
        assert_eq!(analyser, Some(Action::Analyser(vec!["$b".into(), "$a".into()])));
        let vu = ecran(&appli);
        for attendu in [
            "Fichiers : salon",
            "2 fichiers. Recherche faite jusqu’au 03/12/2025.",
            "« p » pour chercher plus loin dans le passé.",
            "› plan.pdf",
            "1,2 Mo · Camille",
            "dans un fil",
            "pas encore analysé par l’antivirus",
        ] {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }

        // Plus loin : le fichier choisi le reste, seul le nouveau est analysé.
        appli.touche(KeyCode::Down.into());
        assert_eq!(appli.touche(KeyCode::Char('p').into()), lire(true));
        let tous = [("$c", "neuf.txt", None), ("$b", "plan.pdf", None), ("$a", "budget.ods", Some("$fil"))];
        assert_eq!(trouver(&mut appli, &tous, true), Some(Action::Analyser(vec!["$c".into()])));
        assert_eq!(appli.partages.as_ref().unwrap().choisi, 2);
        let vu = ecran(&appli);
        assert!(vu.contains("3 fichiers. Tout l’historique du canal a été parcouru."), "{vu}");
        assert!(!vu.contains("« p » pour"), "{vu}");
        assert_eq!(appli.touche(KeyCode::Char('p').into()), None);

        // Entrée ouvre le fil du fichier.
        let Some(Action::Suite(suite)) = appli.touche(KeyCode::Enter.into()) else { panic!("canal et fil") };
        let fil = Action::Ouvrir { room_id: "!s".into(), thread_root: Some("$fil".into()), fermer: vec![] };
        assert_eq!(suite.last(), Some(&fil));
        assert_eq!(appli.partages, None);

        // Rouvert : la liste déjà trouvée, sans remonter plus loin.
        let ctrl_o = KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL);
        assert_eq!(appli.touche(ctrl_o), lire(false));
        appli.recevoir(FICHIERS, r#"{"roomId": "!s", "trouves": null}"#);
        assert!(ecran(&appli).contains("n’ont pas pu être cherchés. « p » pour réessayer."));
    }

    /// L'antivirus : rien ne part pour un fichier refusé, et chaque état se lit.
    #[test]
    fn l_antivirus_avant_le_telechargement() {
        let mut appli = ouverte();
        appli.touche(KeyCode::Char('o').into());
        trouver(&mut appli, &[("$b", "plan.pdf", None)], true);
        let enregistrer = || Action::Enregistrer("$b".into());
        // Pas encore analysé : le moteur attend le verdict avant de télécharger.
        assert_eq!(appli.touche(KeyCode::Char('s').into()), Some(enregistrer()));
        assert!(appli.info.as_deref().unwrap().starts_with("Analyse antivirus, puis"));

        appli.recevoir(VERDICT, r#"{"eventId": "$b", "verdict": "blocked"}"#);
        assert!(ecran(&appli).contains("bloqué par l’antivirus de Tchap"));
        assert_eq!(appli.touche(KeyCode::Char('s').into()), None);
        assert!(appli.avis.as_deref().unwrap().contains("ne se télécharge pas"));
        assert_eq!(appli.touche(KeyCode::Char('f').into()), None, "ni ne s'ouvre");
        assert!(appli.avis.as_deref().unwrap().contains("bloqué par l’antivirus"));

        appli.recevoir(VERDICT, r#"{"eventId": "$b", "erreur": "antivirus injoignable"}"#);
        assert!(ecran(&appli).contains("analyse antivirus impossible : antivirus injoignable"));
        let refaire = Action::Suite(vec![Action::Analyser(vec!["$b".into()]), enregistrer()]);
        assert_eq!(appli.touche(KeyCode::Char('s').into()), Some(refaire));
        assert!(ecran(&appli).contains("pas encore analysé"));

        appli.recevoir(VERDICT, r#"{"eventId": "$b", "verdict": "clean"}"#);
        assert!(!ecran(&appli).contains("par l’antivirus"));
        assert_eq!(appli.touche(KeyCode::Char('f').into()), Some(Action::OuvrirLeFichier("$b".into())));
        assert_eq!(appli.touche(KeyCode::Char('s').into()), Some(enregistrer()));
        appli.recevoir(INFO, "Enregistré dans Téléchargements : plan (1).pdf");
        assert!(ecran(&appli).contains("plan (1).pdf"));
    }

    /// Un nom reçu ne peut ni commander le terminal, ni se lire à l'envers ; un
    /// nom long se lit en entier.
    #[test]
    fn noms_recus() {
        assert_eq!(nom_visible("facture\u{202e}fdp.exe"), "facture_fdp.exe");
        assert_eq!(nom_visible("a\u{1b}[31m\nb\u{200b}\u{2028}.txt"), "a_[31m_b__.txt");
        assert_eq!(nom_visible("été 🚀.pdf"), "été 🚀.pdf");
        // Les exemples du moteur (`antivirus::visible_name`) : le nom affiché est
        // celui qui sera enregistré.
        assert_eq!(nom_visible("photo\u{2067}gpj.\u{2069}app"), "photo_gpj._app");
        assert_eq!(nom_visible("note\u{200F}\u{200B}\u{FEFF}.txt"), "note___.txt");
        assert_eq!(nom_visible("ligne\nsuivante\u{2028}.txt"), "ligne_suivante_.txt");
        assert_eq!(nom_visible("سلمى.pdf"), "سلمى.pdf");
        let mut appli = ouverte();
        appli.touche(KeyCode::Char('o').into());
        let long = format!("{}-fin.pdf", "compte-rendu".repeat(9));
        trouver(&mut appli, &[("$b", "facture\u{202e}fdp.exe", None), ("$a", &long, None)], true);
        let vu = ecran(&appli);
        assert!(vu.contains("facture_fdp.exe") && vu.contains("-fin.pdf"), "{vu}");
    }

    /// La vue cache la conversation : ce qui y arrive n'est lu qu'au retour.
    #[test]
    fn rien_n_est_lu_derriere_la_vue() {
        let mut appli = ouverte();
        appli.touche(KeyCode::Enter.into());
        let timeline = |ids: &[&str]| {
            let items: Vec<Value> = ids.iter().map(|id| message(id, "x")).collect();
            json!({ "roomId": "!s", "threadRoot": null, "items": items }).to_string()
        };
        let lu = Some(Action::Lu { room_id: "!s".into(), thread_root: None });
        assert_eq!(appli.recevoir("timeline", &timeline(&["$1"])), lu);
        appli.touche(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert_eq!(appli.recevoir("timeline", &timeline(&["$1", "$2"])), None);
        appli.coller("perdu");
        assert_eq!(appli.touche(KeyCode::Esc.into()), lu);
        assert_eq!((appli.partages.is_none(), appli.brouillon.as_str()), (true, ""));
    }

    #[test]
    fn tailles_a_la_francaise() {
        let vues = [1, 512, 88_000, 1_300_000, 5 * 1024 * 1024 * 1024].map(taille);
        assert_eq!(vues, ["1 octet", "512 octets", "86 Ko", "1,2 Mo", "5 Go"]);
    }
}
