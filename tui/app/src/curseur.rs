//! La saisie d'un message et son curseur (#1763). Les déplacements et les
//! corrections vont par signe entier : une lettre accentuée, un emoji composé ou
//! un drapeau comptent pour un. Ctrl+J et Alt+Entrée passent à la ligne (#1766).

use std::ops::Range;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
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

/// Une tabulation à l'écran. Le texte, lui, la garde.
pub(crate) const TABULATION: &str = "    ";

/// Un signe du texte : sa place en octets, ce que l'écran en montre, et ses
/// colonnes.
type Signe<'a> = (usize, &'a str, usize);

fn mesurer(texte: &str) -> Vec<Signe<'_>> {
    let mesure = |place: Range<usize>| {
        // ratatui n'affiche aucun caractère de contrôle, mais lui compte une colonne (#1836).
        let signe = match &texte[place.clone()] {
            "\t" => TABULATION,
            "\n" => return (place.start, "\n", 0),
            controle if controle.chars().all(char::is_control) => "",
            signe => signe,
        };
        (place.start, signe, Span::raw(signe).width())
    };
    signes(texte).into_iter().map(mesure).collect()
}

/// Les rangées du texte sur `largeur` colonnes, la dernière réservée au curseur :
/// coupées aux retours à la ligne (#1766), sinon après une espace, sinon où il faut.
fn couper(signes: &[Signe], largeur: usize) -> Vec<Range<usize>> {
    let place = largeur.saturating_sub(1).max(1);
    let (mut rangees, mut debut, mut colonne, mut espace) = (Vec::new(), 0, 0, None);
    for (i, (_, signe, large)) in signes.iter().enumerate() {
        if *signe == "\n" {
            rangees.push(debut..i);
            (debut, colonne, espace) = (i + 1, 0, None);
            continue;
        }
        if colonne + large > place && i > debut {
            let coupe = espace.take().unwrap_or(i);
            rangees.push(debut..coupe);
            (debut, colonne) = (coupe, signes[coupe..i].iter().map(|(.., l)| l).sum());
        }
        colonne += large;
        if signe.ends_with(' ') {
            espace = Some(i + 1);
        }
    }
    rangees.push(debut..signes.len());
    rangees
}

/// La rangée et la colonne du curseur.
fn situer(signes: &[Signe], rangees: &[Range<usize>], curseur: usize) -> (usize, usize) {
    let rang = signes.partition_point(|(debut, ..)| *debut < curseur);
    let rangee = rangees.iter().rposition(|r| r.start <= rang).unwrap_or(0);
    (rangee, signes[rangees[rangee].start..rang].iter().map(|(.., l)| l).sum())
}

/// Ce que montre la saisie : ses rangées, et la place du curseur parmi elles.
#[derive(Debug, PartialEq)]
pub(crate) struct Saisie<'a> {
    pub(crate) rangees: Vec<Vec<(usize, &'a str)>>,
    pub(crate) rangee: usize,
    pub(crate) colonne: usize,
}

/// Le texte sur `largeur` colonnes. Au-delà de `hauteur` rangées, il défile pour
/// garder le curseur à l'écran, avec un peu de ce qui l'entoure.
pub(crate) fn saisie(texte: &str, curseur: usize, largeur: usize, hauteur: usize) -> Saisie<'_> {
    let signes = mesurer(texte);
    let rangees = couper(&signes, largeur);
    let (rangee, colonne) = situer(&signes, &rangees, curseur);
    let hauteur = hauteur.max(1);
    let premiere = rangee.saturating_sub(hauteur / 2).min(rangees.len().saturating_sub(hauteur));
    let montrer = |r: &Range<usize>| signes[r.clone()].iter().map(|(debut, signe, _)| (*debut, *signe)).collect();
    Saisie {
        rangees: rangees.iter().skip(premiere).take(hauteur).map(montrer).collect(),
        rangee: rangee - premiere,
        colonne,
    }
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

    /// Ctrl+J, partout. Alt+Entrée, sauf dans le Terminal du Mac sans réglage, où
    /// elle vaut Entrée (#1835) ; Maj+Entrée dans les rares terminaux qui la
    /// distinguent d'Entrée.
    pub(crate) fn touche_a_la_ligne(&mut self, cle: KeyEvent, ctrl: bool) -> bool {
        let oui = match cle.code {
            KeyCode::Enter => cle.modifiers.intersects(KeyModifiers::ALT | KeyModifiers::SHIFT),
            KeyCode::Char('j') => ctrl,
            _ => false,
        };
        if oui {
            self.ecrire_au_curseur("\n");
        }
        oui
    }

    /// ↑ et ↓ dans un texte de plusieurs rangées, telles que l'écran les montre ;
    /// depuis la première ou la dernière, le curseur va au bout du texte. Faux sur
    /// une seule rangée : ces touches choisissent alors un message.
    fn changer_de_rangee(&mut self, haut: bool) -> bool {
        let signes = mesurer(&self.brouillon);
        let rangees = couper(&signes, self.largeur_de_saisie.get());
        if rangees.len() < 2 {
            return false;
        }
        let (rangee, colonne) = situer(&signes, &rangees, self.curseur());
        let vers = if haut { rangee.checked_sub(1) } else { Some(rangee + 1) };
        let place = match vers.and_then(|r| Some((r, rangees.get(r)?))) {
            None if haut => 0,
            None => self.brouillon.len(),
            Some((r, cible)) => {
                // Le bout d'une rangée coupée sans retour à la ligne est le début de la suivante.
                let coupee = rangees.get(r + 1).is_some_and(|suivante| suivante.start == cible.end);
                let fin = if coupee { cible.end - 1 } else { cible.end };
                let (mut i, mut passees) = (cible.start, 0);
                while i < fin && passees + signes[i].2 <= colonne {
                    passees += signes[i].2;
                    i += 1;
                }
                signes.get(i).map_or(self.brouillon.len(), |(debut, ..)| *debut)
            }
        };
        self.placer_le_curseur(place);
        true
    }

    /// Les touches du curseur et des corrections ; faux si la touche n'en est pas une.
    pub(crate) fn touche_du_curseur(&mut self, cle: KeyEvent, ctrl: bool) -> bool {
        let curseur = self.curseur();
        let signes = signes(&self.brouillon);
        let avant = signes.iter().rfind(|s| s.start < curseur).map_or(0, |s| s.start);
        let apres = signes.iter().find(|s| s.end > curseur).map_or(curseur, |s| s.end);
        // Début et Fin vont aux bouts de la ligne ; avec Ctrl, à ceux du texte.
        let debut = self.brouillon[..curseur].rfind('\n').map_or(0, |i| i + 1);
        let fin = self.brouillon[curseur..].find('\n').map_or(self.brouillon.len(), |i| curseur + i);
        match cle.code {
            KeyCode::Up | KeyCode::Down => return self.changer_de_rangee(cle.code == KeyCode::Up),
            KeyCode::Left => self.placer_le_curseur(avant),
            KeyCode::Right => self.placer_le_curseur(apres),
            KeyCode::Home if ctrl => self.placer_le_curseur(0),
            KeyCode::End if ctrl => self.placer_le_curseur(self.brouillon.len()),
            KeyCode::Home => self.placer_le_curseur(debut),
            KeyCode::Char('a') if ctrl => self.placer_le_curseur(debut),
            KeyCode::End => self.placer_le_curseur(fin),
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
        appli.touche(KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL));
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

    fn alt_entree(appli: &mut Appli) -> Option<Action> {
        appli.touche(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT))
    }

    fn ecran(appli: &Appli) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        let cases: Vec<&str> = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        cases.chunks(80).map(|ligne| ligne.concat()).collect()
    }

    /// Trois lignes, la première corrigée, puis l'envoi (#1766).
    #[test]
    fn trois_lignes() {
        let mut appli = ouverte();
        taper(&mut appli, "A apporter :");
        assert_eq!(alt_entree(&mut appli), None);
        taper(&mut appli, "- le badge");
        ctrl(&mut appli, 'j');
        taper(&mut appli, "- le dossier");
        let vu = ecran(&appli);
        let debut = vu.iter().position(|l| l.contains("A apporter :")).expect("la première ligne");
        assert!(vu[debut + 1].contains("- le badge") && vu[debut + 2].contains("- le dossier"), "{vu:#?}");

        touche(&mut appli, KeyCode::Up);
        touche(&mut appli, KeyCode::Up);
        touche(&mut appli, KeyCode::Home);
        touche(&mut appli, KeyCode::Delete);
        taper(&mut appli, "À");
        touche(&mut appli, KeyCode::End);
        assert_eq!(&appli.brouillon[..appli.curseur()], "À apporter :");
        let (texte, _) = envoye(touche(&mut appli, KeyCode::Enter));
        assert_eq!(texte, "À apporter :\n- le badge\n- le dossier");
    }

    /// ↑ et ↓ gardent la colonne, vont aux bouts du texte, et choisissent encore un
    /// message quand il n'y a qu'une ligne.
    #[test]
    fn monter_et_descendre() {
        let mut appli = ouverte();
        appli.coller("bonjour\r\nà\rtous");
        assert_eq!(appli.brouillon, "bonjour\nà\ntous", "les retours d'un terminal");
        ecran(&appli);
        let devant = |appli: &Appli| appli.brouillon[..appli.curseur()].to_owned();
        touche(&mut appli, KeyCode::Up);
        assert_eq!(devant(&appli), "bonjour\nà");
        touche(&mut appli, KeyCode::Up);
        assert_eq!(devant(&appli), "b");
        touche(&mut appli, KeyCode::Up);
        assert_eq!(devant(&appli), "");
        for _ in 0..3 {
            touche(&mut appli, KeyCode::Down);
        }
        assert_eq!(devant(&appli), "bonjour\nà\ntous");

        ctrl(&mut appli, 'u');
        let message = json!({"id": "m", "eventId": "$m", "kind": "text", "senderName": "Camille", "body": "Bonjour"});
        appli.recevoir("timeline", &json!({"roomId": "!s", "items": [message]}).to_string());
        touche(&mut appli, KeyCode::Up);
        assert_eq!(appli.canal_ouvert.as_ref().unwrap().choisi.as_deref(), Some("m"));
    }

    #[test]
    fn les_rangees() {
        let vu = |texte: &'static str, curseur: usize, hauteur: usize| {
            let Saisie { rangees, rangee, colonne } = saisie(texte, curseur, 10, hauteur);
            let rangees: Vec<String> = rangees.iter().map(|r| r.iter().map(|(_, s)| *s).collect()).collect();
            (rangees.join("|"), rangee, colonne)
        };
        assert_eq!(vu("", 0, 3), (String::new(), 0, 0));
        // Un mot ne se coupe que s'il est plus long que la rangée.
        assert_eq!(vu("un mot entier", 13, 3), ("un mot |entier".into(), 1, 6));
        assert_eq!(vu("0123456789ab", 9, 3), ("012345678|9ab".into(), 1, 0));
        assert_eq!(vu("a\n\nb\n", 2, 9), ("a||b|".into(), 1, 0));
        // Un signe large prend deux colonnes.
        assert_eq!(vu("👍🏽a", 8, 3), ("👍🏽a".into(), 0, 2));
        // Au-delà de la hauteur, le curseur reste à l'écran.
        assert_eq!(vu("1\n2\n3\n4\n5", 9, 3), ("3|4|5".into(), 2, 1));
        assert_eq!(vu("1\n2\n3\n4\n5", 4, 3), ("2|3|4".into(), 1, 0));
        assert_eq!(vu("1\n2\n3\n4\n5", 0, 3), ("1|2|3".into(), 0, 0));
    }

    /// La saisie prend un tiers de l'écran au plus, puis défile.
    #[test]
    fn un_texte_plus_haut_que_la_saisie() {
        let mut appli = ouverte();
        appli.coller(&(1..=20).map(|i| format!("ligne {i:02}")).collect::<Vec<_>>().join("\n"));
        let lignes = |appli: &Appli| -> Vec<String> {
            let mots = ecran(appli).into_iter().filter_map(|l| Some(l.split("ligne ").nth(1)?[..2].to_owned()));
            mots.filter(|n: &String| n.parse::<u8>().is_ok()).collect()
        };
        assert_eq!(lignes(&appli), ["14", "15", "16", "17", "18", "19", "20"]);
        for _ in 0..20 {
            touche(&mut appli, KeyCode::Up);
        }
        assert_eq!(lignes(&appli), ["01", "02", "03", "04", "05", "06", "07"]);
    }

    /// Du code collé garde son retrait à l'écran, avec le curseur à sa place ; un
    /// caractère de contrôle ne décale rien. Le texte envoyé n'y change rien (#1836).
    #[test]
    fn tabulation_collee() {
        let mut appli = ouverte();
        let code = "si vrai\n\t\tfin\u{7}";
        appli.coller(code);

        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, &appli)).unwrap();
        let curseur = terminal.get_cursor_position().unwrap();
        let ecran = terminal.backend().buffer();
        let avant: String = (curseur.x - 12..=curseur.x).map(|x| ecran[(x, curseur.y)].symbol()).collect();
        assert_eq!(avant, "│        fin ", "huit colonnes de retrait, et le curseur juste après « fin »");

        // ← passe la cloche, le mot, puis une tabulation à la fois.
        for _ in 0..5 {
            appli.touche(KeyCode::Left.into());
        }
        assert_eq!(saisie(code, appli.curseur(), 40, 5).colonne, 4);
        let Some(Action::Envoyer { texte, .. }) = appli.touche(KeyCode::Enter.into()) else { panic!("envoi attendu") };
        assert_eq!(texte, code);
    }
}
