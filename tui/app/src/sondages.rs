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
