//! Les sondages de Tchap et d'Element (#948) : la question, les réponses et les
//! votes sous le message, et le vote par « v » sur un sondage choisi, qu'on
//! peut changer jusqu'à la clôture. Comme le bureau (`Polls.tsx`).

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    style::Stylize,
    text::{Line, Span},
};
use serde::Deserialize;

use crate::{
    etat::{Action, Appli},
    vue::{fenetre, groupes},
};

/// Un sondage, comme le moteur l'écrit (`Poll`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Sondage {
    pub question: String,
    /// Votes visibles pendant le sondage ; sinon, à la clôture.
    pub disclosed: bool,
    pub max_selections: usize,
    pub answers: Vec<Reponse>,
    pub voters: usize,
    pub ended: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Reponse {
    pub id: String,
    pub text: String,
    pub votes: usize,
    pub mine: bool,
}

/// « Voter » : le sondage choisi, et les réponses cochées.
#[derive(Clone, Debug, PartialEq)]
pub struct Vote {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub event_id: String,
    pub sondage: Sondage,
    pub choisi: usize,
    pub coches: Vec<String>,
}

fn votes(n: usize) -> String {
    format!("{n} vote{}", if n > 1 { "s" } else { "" })
}

impl Sondage {
    fn multiple(&self) -> bool {
        self.max_selections > 1
    }

    /// Le bas du sondage : où il en est.
    fn pied(&self) -> String {
        let votes = votes(self.voters);
        if self.ended {
            format!("Sondage clos · {votes}")
        } else if self.disclosed {
            votes
        } else {
            format!("{votes} · résultats à la clôture")
        }
    }

    /// Les lignes sous la question. Les votes masqués le restent jusqu'à la clôture.
    pub fn lignes(&self) -> Vec<String> {
        let montrer = self.disclosed || self.ended;
        let reponse = |r: &Reponse| {
            let marque = if r.mine { "●" } else { "○" };
            let resultat = if montrer { format!("  {}", votes(r.votes)) } else { String::new() };
            format!("{marque} {}{resultat}", r.text)
        };
        self.answers.iter().map(reponse).chain([self.pied()]).collect()
    }
}

impl Appli {
    pub(crate) fn proposer_le_vote(&mut self) {
        self.vote = self.vote_a_faire();
    }

    /// Le sondage choisi, ses réponses déjà données cochées.
    fn vote_a_faire(&self) -> Option<Vote> {
        let message = self.en_main().filter(|m| m.votable())?;
        let sondage = message.poll.clone()?;
        let vue = self.vue_active()?;
        Some(Vote {
            room_id: vue.room_id.clone(),
            thread_root: vue.thread_root.clone(),
            event_id: message.event_id.clone()?,
            choisi: sondage.answers.iter().position(|r| r.mine).unwrap_or(0),
            coches: sondage.answers.iter().filter(|r| r.mine).map(|r| r.id.clone()).collect(),
            sondage,
        })
    }

    pub(crate) fn touche_vote(&mut self, cle: KeyEvent) -> Option<Action> {
        let vote = self.vote.as_mut()?;
        let reponse = vote.sondage.answers.get(vote.choisi)?.id.clone();
        match cle.code {
            KeyCode::Esc => self.vote = None,
            KeyCode::Up => vote.choisi = vote.choisi.saturating_sub(1),
            KeyCode::Down => vote.choisi = (vote.choisi + 1).min(vote.sondage.answers.len() - 1),
            KeyCode::Char(' ') if vote.sondage.multiple() => {
                if vote.coches.contains(&reponse) {
                    vote.coches.retain(|id| *id != reponse);
                } else if vote.coches.len() < vote.sondage.max_selections {
                    vote.coches.push(reponse);
                }
            }
            KeyCode::Enter => {
                let mut vote = self.vote.take()?;
                if !vote.sondage.multiple() {
                    vote.coches = vec![reponse];
                }
                let deja = vote.sondage.answers.iter().filter(|r| r.mine).map(|r| &r.id);
                // Le même vote ne repart pas.
                let inchange =
                    deja.clone().count() == vote.coches.len() && deja.clone().all(|id| vote.coches.contains(id));
                return (!inchange).then_some(Action::Voter(vote));
            }
            _ => {}
        }
        None
    }
}

pub(crate) fn dessiner(frame: &mut Frame, vote: &Vote) {
    let sondage = &vote.sondage;
    let mut lignes = vec![Line::from(sondage.question.clone().bold()), Line::from("")];
    for (i, reponse) in sondage.answers.iter().enumerate() {
        let choisie = i == vote.choisi;
        let coche = match (sondage.multiple(), vote.coches.contains(&reponse.id)) {
            (true, true) => "[x] ",
            (true, false) => "[ ] ",
            (false, _) if reponse.mine => "● ",
            (false, _) => "○ ",
        };
        let ligne = Line::from(vec![
            Span::raw(if choisie { "› " } else { "  " }),
            Span::raw(coche),
            Span::raw(reponse.text.clone()),
        ]);
        lignes.push(if choisie { ligne.reversed() } else { ligne });
    }
    lignes.push(Line::from(""));
    let consigne = if sondage.multiple() {
        lignes.push(Line::from(format!("Jusqu’à {} réponses", sondage.max_selections).dim()));
        groupes(&["Espace : cocher", "Entrée : voter", "Échap : annuler"])
    } else {
        lignes.push(Line::from("Une seule réponse".dim()));
        groupes(&["↑ ↓ : choisir", "Entrée : voter", "Échap : annuler"])
    };
    fenetre(frame, "Voter", lignes, Line::from(consigne.dim()));
}

/// L'événement de la TUI qui dit si le sondage est parti : vide, ou le refus.
pub const CREE: &str = "tui:sondage";

/// Un sondage a au plus vingt réponses.
const REPONSES_MAX: usize = 20;

/// « Créer un sondage » (Ctrl+P, #1075).
#[derive(Clone, Debug, PartialEq)]
pub struct Creation {
    pub room_id: String,
    pub question: String,
    /// La dernière est vide : une autre s'ajoute dès qu'on y écrit.
    pub reponses: Vec<String>,
    pub multiple: bool,
    /// Votes visibles tout de suite ; sinon, à la clôture.
    pub visibles: bool,
    /// La ligne où l'on est : la question, les réponses, les deux choix, « Envoyer ».
    pub champ: usize,
    pub en_cours: bool,
    pub erreur: Option<String>,
}

#[derive(Debug, PartialEq)]
enum Champ {
    Question,
    Reponse(usize),
    Multiple,
    Visibles,
    Envoyer,
}

impl Creation {
    pub fn new(room_id: String) -> Self {
        Self {
            room_id,
            question: String::new(),
            reponses: vec![String::new(); 2],
            multiple: false,
            visibles: true,
            champ: 0,
            en_cours: false,
            erreur: None,
        }
    }

    fn ou(&self) -> Champ {
        match self.champ {
            0 => Champ::Question,
            n if n <= self.reponses.len() => Champ::Reponse(n - 1),
            n => [Champ::Multiple, Champ::Visibles]
                .into_iter()
                .nth(n - self.reponses.len() - 1)
                .unwrap_or(Champ::Envoyer),
        }
    }

    fn derniere(&self) -> usize {
        self.reponses.len() + 3
    }

    fn remplies(&self) -> Vec<String> {
        self.reponses.iter().map(|r| r.trim().to_owned()).filter(|r| !r.is_empty()).collect()
    }

    /// Ce que le moteur attend : la question, les réponses, le nombre permis.
    pub fn a_envoyer(&self) -> (String, Vec<String>, u64) {
        let reponses = self.remplies();
        let max = if self.multiple { reponses.len() as u64 } else { 1 };
        (self.question.trim().to_owned(), reponses, max)
    }

    /// Écrit ou colle dans la ligne où l'on est.
    pub fn ecrire(&mut self, texte: &str) {
        let texte = texte.replace(['\n', '\r'], " ");
        match self.ou() {
            Champ::Question => self.question.push_str(&texte),
            Champ::Reponse(i) => {
                self.reponses[i].push_str(&texte);
                if i + 1 == self.reponses.len() && self.reponses.len() < REPONSES_MAX {
                    self.reponses.push(String::new());
                }
            }
            _ => {}
        }
    }

    fn effacer(&mut self) {
        match self.ou() {
            Champ::Question => {
                self.question.pop();
            }
            Champ::Reponse(i) => {
                self.reponses[i].pop();
            }
            _ => {}
        }
    }

    fn basculer(&mut self) {
        match self.ou() {
            Champ::Multiple => self.multiple = !self.multiple,
            Champ::Visibles => self.visibles = !self.visibles,
            _ => {}
        }
    }
}

/// « Clore ce sondage ? » : la clôture est définitive (#1075).
#[derive(Clone, Debug, PartialEq)]
pub struct Cloture {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub event_id: String,
    pub question: String,
}

impl Appli {
    pub(crate) fn proposer_la_cloture(&mut self) {
        let choisi = self.en_main().filter(|m| m.cloturable()).cloned();
        let vue = self.vue_active().map(|v| (v.room_id.clone(), v.thread_root.clone()));
        if let (Some(message), Some((room_id, thread_root))) = (choisi, vue) {
            let question = message.poll.map(|p| p.question).unwrap_or_default();
            let event_id = message.event_id.unwrap_or_default();
            self.cloture = Some(Cloture { room_id, thread_root, event_id, question });
        }
    }

    pub(crate) fn sondage_cree(&mut self, refus: &str) {
        let Some(creation) = self.creation.as_mut() else { return };
        creation.en_cours = false;
        if refus.is_empty() {
            self.creation = None;
            self.info = Some("Sondage envoyé.".into());
        } else {
            creation.erreur = Some(refus.to_owned());
        }
    }

    pub(crate) fn touche_creation(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let creation = self.creation.as_mut()?;
        // Parti : la fenêtre attend la réponse, Échap la referme.
        if creation.en_cours && cle.code != KeyCode::Esc {
            return None;
        }
        creation.erreur = None;
        match cle.code {
            KeyCode::Esc => self.creation = None,
            KeyCode::Up | KeyCode::BackTab => creation.champ = creation.champ.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => creation.champ = (creation.champ + 1).min(creation.derniere()),
            KeyCode::Backspace => creation.effacer(),
            KeyCode::Char(' ') if matches!(creation.ou(), Champ::Multiple | Champ::Visibles) => creation.basculer(),
            KeyCode::Char(c) if !ctrl => creation.ecrire(c.encode_utf8(&mut [0; 4])),
            KeyCode::Enter => match creation.ou() {
                Champ::Multiple | Champ::Visibles => creation.basculer(),
                Champ::Envoyer => {
                    let (question, reponses, _) = creation.a_envoyer();
                    if question.is_empty() {
                        creation.erreur = Some("Écrivez la question.".into());
                    } else if reponses.len() < 2 {
                        creation.erreur = Some("Il faut au moins deux réponses.".into());
                    } else {
                        creation.en_cours = true;
                        return Some(Action::CreerUnSondage(creation.clone()));
                    }
                }
                _ => creation.champ += 1,
            },
            _ => {}
        }
        None
    }
}

pub(crate) fn dessiner_la_creation(frame: &mut Frame, creation: &Creation) {
    let ou = creation.ou();
    let mut lignes = Vec::new();
    let ligne = |ici: bool, texte: String| {
        let ligne = Line::from(format!("{} {texte}", if ici { "›" } else { " " }));
        if ici { ligne.reversed() } else { ligne }
    };
    let curseur = |ici: bool| if ici { "▏" } else { "" };
    let ici = ou == Champ::Question;
    lignes.push(ligne(ici, format!("Question : {}{}", creation.question, curseur(ici))));
    // Huit réponses au plus à l'écran, autour de celle où l'on écrit.
    let courante = if let Champ::Reponse(i) = ou { i } else { creation.reponses.len() - 1 };
    let debut = courante.saturating_sub(7);
    for (i, reponse) in creation.reponses.iter().enumerate().skip(debut).take(8) {
        let ici = ou == Champ::Reponse(i);
        lignes.push(ligne(ici, format!("Réponse {} : {reponse}{}", i + 1, curseur(ici))));
    }
    lignes.push(Line::from(""));
    let coche = if creation.multiple { "[x]" } else { "[ ]" };
    lignes.push(ligne(ou == Champ::Multiple, format!("{coche} Plusieurs réponses possibles")));
    let votes = if creation.visibles { "tout de suite" } else { "à la clôture" };
    lignes.push(ligne(ou == Champ::Visibles, format!("Votes visibles : {votes}")));
    lignes.push(ligne(ou == Champ::Envoyer, "Envoyer le sondage".into()));
    if creation.en_cours {
        lignes.push(Line::from("Envoi…".dim()));
    }
    if let Some(erreur) = &creation.erreur {
        lignes.push(Line::from(erreur.clone().red()));
    }
    let consigne = groupes(&["↑ ↓ : ligne", "Entrée : suite, changer ou envoyer", "Échap : annuler"]);
    fenetre(frame, "Créer un sondage", lignes, Line::from(consigne.dim()));
}

pub(crate) fn dessiner_la_cloture(frame: &mut Frame, cloture: &Cloture) {
    let lignes = vec![
        Line::from(cloture.question.clone().bold()),
        Line::from("Plus personne ne pourra voter, et c’est définitif."),
    ];
    let consigne = groupes(&["o : clore", "Une autre touche : annuler"]).bold();
    fenetre(frame, "Clore ce sondage ?", lignes, Line::from(consigne));
}

/// Ce que devient un texte envoyé (#948), comme sur le bureau (`parseCommand`).
#[derive(Debug, PartialEq)]
pub enum Commande {
    Texte(String),
    /// `/me` : une action à la troisième personne.
    Emote(String),
    /// Rien ne part : ce qu'il faut dire.
    Refusee(String),
}

/// Une commande est un mot de lettres après « / », suivi d'un blanc ou de la
/// fin : « /home/moi » reste du texte. « //me » envoie « /me » tel quel.
pub fn commande(texte: &str) -> Commande {
    let texte = texte.trim();
    let Some(suite) = texte.strip_prefix('/') else { return Commande::Texte(texte.to_owned()) };
    if suite.strip_prefix('/').is_some_and(|s| s.starts_with(|c: char| c.is_ascii_alphabetic())) {
        return Commande::Texte(suite.to_owned());
    }
    let (mot, reste) = suite.split_once(char::is_whitespace).unwrap_or((suite, ""));
    if mot.is_empty() || !mot.chars().all(|c| c.is_ascii_alphabetic()) {
        return Commande::Texte(texte.to_owned());
    }
    match (mot.to_lowercase().as_str(), reste.trim()) {
        ("me", "") => {
            Commande::Refusee("Écrivez l’action après /me, par exemple « /me arrive dans 5 minutes ».".into())
        }
        ("me", action) => Commande::Emote(action.to_owned()),
        _ => Commande::Refusee(format!("/{mot} n’est pas une commande ici. Pour l’envoyer tel quel : //{mot}")),
    }
}

#[cfg(test)]
mod tests {
    use alpaga_moteur::model;

    use super::*;
    use crate::etat::Session;

    #[test]
    fn commandes() {
        let texte = |t: &str| Commande::Texte(t.into());
        assert_eq!(commande(" bonjour "), texte("bonjour"));
        assert_eq!(commande("/me arrive\ndans 5 minutes"), Commande::Emote("arrive\ndans 5 minutes".into()));
        assert_eq!(commande("//me"), texte("/me"));
        for t in ["/home/moi", "/", "// commentaire", "/2 fois"] {
            assert_eq!(commande(t), texte(t));
        }
        assert!(matches!(commande("/me"), Commande::Refusee(_)));
        assert!(matches!(commande("/join #x"), Commande::Refusee(avis) if avis.contains("//join")));
    }

    /// Un sondage tel que le moteur l'écrit, dans un canal ouvert et choisi.
    fn choisi(max_selections: u64, disclosed: bool, ended: bool) -> Appli {
        let reponse =
            |id: &str, text: &str, votes, mine| model::PollAnswer { id: id.into(), text: text.into(), votes, mine };
        let poll = model::Poll {
            question: "Quel jour ?".into(),
            disclosed,
            max_selections,
            answers: vec![
                reponse("l", "Lundi", 2, true),
                reponse("m", "Mardi", 1, false),
                reponse("j", "Jeudi", 0, false),
            ],
            voters: 3,
            ended,
        };
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir("rooms", r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team"}]}"#);
        appli.touche(KeyCode::Enter.into());
        let items =
            serde_json::json!([{"id": "p", "eventId": "$p", "kind": "poll", "body": "Quel jour ?", "poll": poll}]);
        appli.recevoir("timeline", &serde_json::json!({"roomId": "!s", "items": items}).to_string());
        appli.touche(KeyCode::Up.into());
        appli
    }

    fn sondage(appli: &Appli) -> Vec<String> {
        appli.message_choisi().unwrap().poll.as_ref().unwrap().lignes()
    }

    #[test]
    fn votes_visibles_ou_masques() {
        assert_eq!(
            sondage(&choisi(1, true, false)),
            ["● Lundi  2 votes", "○ Mardi  1 vote", "○ Jeudi  0 vote", "3 votes"]
        );
        let masques = sondage(&choisi(1, false, false));
        assert_eq!((masques[0].as_str(), masques[3].as_str()), ("● Lundi", "3 votes · résultats à la clôture"));
        let clos = sondage(&choisi(1, false, true));
        assert_eq!((clos[0].as_str(), clos[3].as_str()), ("● Lundi  2 votes", "Sondage clos · 3 votes"));
    }

    fn coches(action: Option<Action>) -> Option<Vec<String>> {
        match action {
            Some(Action::Voter(vote)) => Some(vote.coches),
            _ => None,
        }
    }

    #[test]
    fn voter() {
        // Une seule réponse : celle de la ligne ; la même ne repart pas.
        let mut appli = choisi(1, true, false);
        appli.touche(KeyCode::Char('v').into());
        assert_eq!(coches(appli.touche(KeyCode::Enter.into())), None);
        assert_eq!(appli.vote, None);
        appli.touche(KeyCode::Char('v').into());
        appli.touche(KeyCode::Down.into());
        assert_eq!(coches(appli.touche(KeyCode::Enter.into())), Some(vec!["m".into()]));

        // Plusieurs : Espace coche, sans dépasser le nombre permis.
        let mut appli = choisi(2, true, false);
        appli.touche(KeyCode::Char('v').into());
        for _ in 0..2 {
            appli.touche(KeyCode::Down.into());
            appli.touche(KeyCode::Char(' ').into());
        }
        assert_eq!(appli.vote.as_ref().unwrap().coches, ["l", "m"]);
        for _ in 0..2 {
            appli.touche(KeyCode::Up.into());
        }
        appli.touche(KeyCode::Char(' ').into());
        assert_eq!(coches(appli.touche(KeyCode::Enter.into())), Some(vec!["m".into()]));

        // Clos : « v » s'écrit.
        let mut appli = choisi(1, true, true);
        appli.touche(KeyCode::Char('v').into());
        assert_eq!((appli.vote.is_none(), appli.brouillon.as_str()), (true, "v"));
    }

    /// Créer (#1075) : une réponse s'ajoute dès qu'on écrit la dernière ; un
    /// sondage incomplet ne part pas ; un refus garde tout ce qui est écrit.
    #[test]
    fn creer_un_sondage() {
        let mut appli = choisi(1, true, true);
        appli.touche(KeyCode::Esc.into());
        let ctrl_p = KeyEvent::new(KeyCode::Char('p'), crossterm::event::KeyModifiers::CONTROL);
        appli.touche(ctrl_p);
        appli.coller("Quel\njour ?");
        // Jusqu'à « Envoyer » : il manque les réponses.
        for _ in 0..9 {
            appli.touche(KeyCode::Down.into());
        }
        assert_eq!(appli.touche(KeyCode::Enter.into()), None);
        assert!(appli.creation.as_ref().unwrap().erreur.as_ref().unwrap().contains("deux réponses"));
        for _ in 0..4 {
            appli.touche(KeyCode::Up.into());
        }
        for reponse in ["Lundi", "Mardi", "Jeudi"] {
            for c in reponse.chars() {
                appli.touche(KeyCode::Char(c).into());
            }
            appli.touche(KeyCode::Enter.into());
        }
        // La quatrième, vide, puis « Plusieurs réponses » et « Votes visibles ».
        appli.touche(KeyCode::Down.into());
        appli.touche(KeyCode::Char(' ').into());
        appli.touche(KeyCode::Down.into());
        appli.touche(KeyCode::Enter.into());
        appli.touche(KeyCode::Down.into());
        let Some(Action::CreerUnSondage(creation)) = appli.touche(KeyCode::Enter.into()) else {
            panic!("sondage attendu : {:?}", appli.creation)
        };
        let reponses = ["Lundi", "Mardi", "Jeudi"].map(String::from).to_vec();
        assert_eq!(creation.a_envoyer(), ("Quel jour ?".into(), reponses, 3));
        assert!(!creation.visibles);
        assert_eq!(appli.touche(KeyCode::Enter.into()), None, "un seul envoi");
        appli.recevoir(CREE, "Refusé");
        assert_eq!(appli.creation.as_ref().unwrap().erreur.as_deref(), Some("Refusé"));
        appli.recevoir(CREE, "");
        assert_eq!(appli.creation, None);
    }

    /// Clore (#1075) : le sien seulement, après confirmation.
    #[test]
    fn clore_son_sondage() {
        let mut appli = choisi(1, true, false);
        appli.touche(KeyCode::Char('c').into());
        assert_eq!((appli.cloture.is_none(), appli.brouillon.as_str()), (true, "c"), "celui d'un autre");
        appli.touche(KeyCode::Backspace.into());
        appli.canal_ouvert.as_mut().unwrap().timeline.items[0].own = true;
        appli.touche(KeyCode::Char('c').into());
        assert_eq!(appli.touche(KeyCode::Esc.into()), None);
        assert_eq!(appli.cloture, None);
        appli.touche(KeyCode::Char('c').into());
        let Some(Action::Clore(cloture)) = appli.touche(KeyCode::Char('o').into()) else { panic!("clôture attendue") };
        assert_eq!((cloture.event_id.as_str(), cloture.question.as_str()), ("$p", "Quel jour ?"));
    }

    #[test]
    fn creation_a_l_ecran() {
        use ratatui::{Terminal, backend::TestBackend};
        let mut appli = choisi(1, true, true);
        let mut creation = Creation::new("!s".into());
        creation.reponses = (1..=20).map(|i| format!("Choix {i}")).collect();
        creation.champ = 20;
        appli.creation = Some(creation);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, &appli)).unwrap();
        let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        for attendu in ["Réponse 20 : Choix 20▏", "Réponse 13", "Votes visibles : tout de suite", "Envoyer le sondage"]
        {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }
        assert!(!vu.contains("Réponse 12 "));
    }

    /// `/me` part en action ; une commande inconnue ne part pas, et reste dans la saisie.
    #[test]
    fn me_et_commande_inconnue() {
        let mut appli = choisi(1, true, false);
        appli.touche(KeyCode::Esc.into());
        appli.coller("/me arrive");
        let emote = Action::EnvoyerUneAction { room_id: "!s".into(), thread_root: None, texte: "arrive".into() };
        assert_eq!(appli.touche(KeyCode::Enter.into()), Some(emote));
        assert!(appli.brouillon.is_empty());
        appli.coller("/join #x");
        assert_eq!(appli.touche(KeyCode::Enter.into()), None);
        assert_eq!((appli.brouillon.as_str(), appli.avis.is_some()), ("/join #x", true));
    }
}
