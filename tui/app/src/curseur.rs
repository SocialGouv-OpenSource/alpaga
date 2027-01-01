//! La saisie d'un message et son curseur (#1763). Les déplacements et les
//! corrections vont par signe entier : une lettre accentuée, un emoji composé ou
//! un drapeau comptent pour un.

use std::ops::Range;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{style::Style, text::Span};

use crate::etat::Appli;

/// La place de chaque signe du texte, en octets. Un caractère de contrôle, comme
/// un retour à la ligne, en est un.
fn signes(texte: &str) -> Vec<Range<usize>> {
    let mut places: Vec<Range<usize>> = Vec::new();
    for morceau in texte.split_inclusive(char::is_control) {
        let corps = morceau.strip_suffix(char::is_control).unwrap_or(morceau);
        let controle = &morceau[corps.len()..];
        let corps = Span::raw(corps);
        let longueurs = corps.styled_graphemes(Style::default()).map(|signe| signe.symbol.len());
        for longueur in longueurs.chain((!controle.is_empty()).then_some(controle.len())) {
            let debut = places.last().map_or(0, |place| place.end);
            places.push(debut..debut + longueur);
        }
    }
    places
}

/// Un signe, tel qu'il s'affiche sur la seule ligne de la saisie.
fn affiche(signe: &str) -> &str {
    if signe == "\n" { "⏎" } else { signe }
}

/// La partie du texte que montre une saisie de `largeur` colonnes, et la colonne
/// du curseur : le texte défile pour le garder à l'écran, avec un peu de ce qui suit.
pub(crate) fn fenetre(texte: &str, curseur: usize, largeur: usize) -> (Vec<(usize, &str)>, usize) {
    let signes: Vec<(usize, &str, usize)> = signes(texte)
        .into_iter()
        .map(|place| {
            let signe = affiche(&texte[place.clone()]);
            (place.start, signe, Span::raw(signe).width())
        })
        .collect();
    let rang = signes.partition_point(|(debut, ..)| *debut < curseur);
    // La dernière colonne reste au curseur.
    let place = largeur.saturating_sub(1).max(1);
    let apres: usize = signes[rang..].iter().map(|(.., l)| l).sum();
    let (mut premier, mut colonne) = (rang, 0);
    while premier > 0 && colonne + signes[premier - 1].2 <= place - apres.min(place / 3) {
        premier -= 1;
        colonne += signes[premier].2;
    }
    (signes[premier..].iter().map(|(debut, signe, _)| (*debut, *signe)).collect(), colonne)
}

impl Appli {
    /// La place du curseur dans la saisie, en octets. Seul est gardé ce qui reste
    /// derrière lui : un texte remplacé l'a donc à la fin.
    pub fn curseur(&self) -> usize {
        let place = self.brouillon.len().saturating_sub(self.derriere);
        if self.brouillon.is_char_boundary(place) { place } else { self.brouillon.len() }
    }

    pub(crate) fn placer_le_curseur(&mut self, place: usize) {
        self.derriere = self.brouillon.len().saturating_sub(place);
    }

    /// Écrit au curseur, qui avance d'autant.
    pub(crate) fn ecrire_au_curseur(&mut self, texte: &str) {
        let curseur = self.curseur();
        self.brouillon.insert_str(curseur, texte);
        self.placer_le_curseur(curseur + texte.len());
    }

    /// Retire cette partie du texte ; le curseur va où elle commençait.
    pub(crate) fn retirer(&mut self, partie: Range<usize>) {
        let debut = partie.start;
        self.brouillon.replace_range(partie, "");
        self.placer_le_curseur(debut);
    }

    /// Les touches du curseur et des corrections ; faux si la touche n'en est pas une.
    pub(crate) fn touche_du_curseur(&mut self, cle: KeyEvent, ctrl: bool) -> bool {
        let curseur = self.curseur();
        let signes = signes(&self.brouillon);
        let avant = signes.iter().rfind(|s| s.start < curseur).map_or(0, |s| s.start);
        let apres = signes.iter().find(|s| s.end > curseur).map_or(curseur, |s| s.end);
        match cle.code {
            KeyCode::Left => self.placer_le_curseur(avant),
            KeyCode::Right => self.placer_le_curseur(apres),
            KeyCode::Home => self.placer_le_curseur(0),
            KeyCode::Char('a') if ctrl => self.placer_le_curseur(0),
            KeyCode::End => self.placer_le_curseur(self.brouillon.len()),
            KeyCode::Backspace => self.retirer(avant..curseur),
            // Saisie vide, Suppr agit sur le message choisi.
            KeyCode::Delete if !self.brouillon.is_empty() => self.retirer(curseur..apres),
            KeyCode::Char('w') if ctrl => {
                let mots = self.brouillon[..curseur].trim_end();
                let debut = mots.char_indices().rfind(|(_, c)| c.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8());
                self.retirer(debut..curseur);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    use super::*;
    use crate::{
        citations::Citee,
        etat::{Action, Brouillon, Session, Vue, Zone},
        membres::Membre,
        mentionner::Mentionnables,
    };

    fn ouverte() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir(
            "rooms",
            &json!({"teams": [], "channels": [{"id": "!s", "teamIds": [], "name": "suivi", "kind": "team"}]})
                .to_string(),
        );
        appli.canal_ouvert = Some(Vue::new("!s".into(), None));
        appli.zone = Zone::Canal;
        appli
    }

    fn touche(appli: &mut Appli, code: KeyCode) -> Option<Action> {
        appli.touche(KeyEvent::from(code))
    }

    fn ctrl(appli: &mut Appli, c: char) {
        appli.touche(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
    }

    fn taper(appli: &mut Appli, texte: &str) {
        for c in texte.chars() {
            touche(appli, KeyCode::Char(c));
        }
    }

    /// L'envoi, sorti de la suite qui dit aussi qu'on n'écrit plus.
    fn envoye(action: Option<Action>) -> (String, Vec<Citee>) {
        let actions = match action.expect("un envoi") {
            Action::Suite(actions) => actions,
            action => vec![action],
        };
        let envoi = actions.into_iter().find_map(|action| match action {
            Action::Envoyer { texte, citees, .. } => Some((texte, citees)),
            _ => None,
        });
        envoi.expect("un message")
    }

    /// Un mot corrigé au milieu, puis une mention insérée : le reste ne bouge pas.
    #[test]
    fn corriger_au_milieu() {
        let mut appli = ouverte();
        taper(&mut appli, "la reunion de mardi");
        for _ in 0.." de mardi".len() {
            touche(&mut appli, KeyCode::Left);
        }
        ctrl(&mut appli, 'w');
        taper(&mut appli, "réunion");
        assert_eq!(appli.brouillon, "la réunion de mardi");

        appli.mentionnables = Some(Mentionnables {
            room_id: "!s".into(),
            personnes: vec![Membre {
                user_id: "@camille:serveur".into(),
                name: "Camille Martin".into(),
                ..Default::default()
            }],
            tout_le_canal: false,
        });
        taper(&mut appli, " @cam");
        assert_eq!(appli.propositions().len(), 1);
        touche(&mut appli, KeyCode::Tab);
        // L'espace déjà là sert à la mention, et le curseur la passe.
        taper(&mut appli, "et ");
        assert_eq!(appli.brouillon, "la réunion @Camille Martin et de mardi");

        touche(&mut appli, KeyCode::Home);
        touche(&mut appli, KeyCode::Delete);
        appli.coller("L");
        touche(&mut appli, KeyCode::End);
        taper(&mut appli, ".");
        let (texte, citees) = envoye(touche(&mut appli, KeyCode::Enter));
        assert_eq!(texte, "La réunion @Camille Martin et de mardi.");
        assert_eq!(citees.len(), 1);
        // Le message suivant se tape dans l'ordre.
        taper(&mut appli, "oui");
        assert_eq!(appli.brouillon, "oui");
    }

    /// Le curseur quitte le nom : la liste se ferme, et Entrée envoie.
    #[test]
    fn un_deplacement_ferme_la_liste() {
        let mut appli = ouverte();
        appli.mentionnables = Some(Mentionnables {
            room_id: "!s".into(),
            personnes: vec![Membre {
                user_id: "@camille:serveur".into(),
                name: "Camille".into(),
                ..Default::default()
            }],
            tout_le_canal: false,
        });
        taper(&mut appli, "@cam");
        touche(&mut appli, KeyCode::Home);
        assert_eq!(appli.proposition, None);
        assert_eq!(envoye(touche(&mut appli, KeyCode::Enter)).0, "@cam");
    }

    #[test]
    fn un_signe_compose_compte_pour_un() {
        let mut appli = ouverte();
        appli.coller("e\u{301}👍🏽🇫🇷\na");
        for reste in ["e\u{301}👍🏽🇫🇷\n", "e\u{301}👍🏽🇫🇷", "e\u{301}👍🏽", "e\u{301}", ""] {
            touche(&mut appli, KeyCode::Left);
            assert_eq!(&appli.brouillon[..appli.curseur()], reste);
        }
        touche(&mut appli, KeyCode::Left);
        touche(&mut appli, KeyCode::Right);
        touche(&mut appli, KeyCode::Right);
        touche(&mut appli, KeyCode::Backspace);
        assert_eq!(appli.brouillon, "e\u{301}🇫🇷\na");
        touche(&mut appli, KeyCode::Delete);
        assert_eq!(appli.brouillon, "e\u{301}\na");
    }

    /// Un texte refusé revient devant : le curseur reste où l'agent écrivait.
    #[test]
    fn un_texte_refuse_garde_le_curseur() {
        let refus = |texte: &str| Brouillon { room_id: "!s".into(), texte: texte.into(), ..Default::default() };
        let mut appli = ouverte();
        taper(&mut appli, "trois");
        touche(&mut appli, KeyCode::Left);
        appli.rendre_le_texte(refus("été"));
        assert_eq!(&appli.brouillon[appli.curseur()..], "s");
        touche(&mut appli, KeyCode::Home);
        appli.rendre_le_texte(refus("deux"));
        assert_eq!((appli.brouillon.as_str(), appli.curseur()), ("été\n\ndeux\n\ntrois", 0));
    }

    /// Chaque saisie a le curseur à la fin, quel que soit celui qu'on quitte.
    #[test]
    fn une_autre_saisie_a_le_curseur_a_la_fin() {
        let mut appli = ouverte();
        taper(&mut appli, "bonjour");
        touche(&mut appli, KeyCode::Home);
        touche(&mut appli, KeyCode::Esc);
        touche(&mut appli, KeyCode::Enter);
        assert_eq!((appli.brouillon.as_str(), appli.curseur()), ("bonjour", 7));
    }

    #[test]
    fn la_saisie_defile_avec_le_curseur() {
        let vu = |curseur: usize| {
            let (signes, colonne) = fenetre("0123456789abcdefghij", curseur, 10);
            (signes.iter().map(|(_, s)| *s).collect::<String>().chars().take(10).collect::<String>(), colonne)
        };
        assert_eq!(vu(20), ("bcdefghij".into(), 9));
        assert_eq!(vu(0), ("0123456789".into(), 0));
        assert_eq!(vu(10), ("456789abcd".into(), 6));
        // Un signe large prend deux colonnes, et un retour à la ligne se montre.
        assert_eq!(fenetre("👍🏽\nb", 9, 10), (vec![(0, "👍🏽"), (8, "⏎"), (9, "b")], 3));

        let mut appli = ouverte();
        taper(&mut appli, &"mot ".repeat(60));
        touche(&mut appli, KeyCode::Home);
        taper(&mut appli, "Début ");
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, &appli)).unwrap();
        let ecran: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        assert!(ecran.contains("Début mot mot"), "{ecran}");
    }
}
