//! Ouvrir les liens d'un message dans le navigateur (#1765).
//!
//! L'agent voit toujours l'adresse avant qu'elle s'ouvre : celle qui est écrite
//! dans le message s'ouvre tout de suite si elle est seule. Un lien posé sur un
//! mot ne se voit pas à l'écran : son adresse se montre d'abord.

use alpaga_moteur::texte;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{Frame, style::Stylize, text::Line};
use url::Url;

use crate::{
    etat::{Action, Appli},
    messages::Message,
    vue::{extrait, fenetre, groupes},
};

/// Liens montrés à la fois.
const VISIBLES: usize = 8;

/// Le choix d'un lien à ouvrir.
#[derive(Clone, Debug, PartialEq)]
pub struct Adresses {
    liens: Vec<Url>,
    choisi: usize,
}

/// Une adresse du web, et rien d'autre : ni fichier, ni autre programme.
fn du_web(adresse: &str) -> Option<Url> {
    let url = Url::parse(adresse).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.has_host()).then_some(url)
}

/// Les adresses écrites dans le texte.
fn ecrites(texte: &str) -> Vec<Url> {
    let mut liens = Vec::new();
    let mut reste = texte;
    while let Some(debut) = [reste.find("https://"), reste.find("http://")].into_iter().flatten().min() {
        reste = &reste[debut..];
        let separe = |c: char| {
            c.is_whitespace()
                || c.is_control()
                || texte::is_format(c)
                || matches!(c, '<' | '>' | '[' | ']' | '"' | '`' | '«' | '»')
        };
        let fin = reste.find(separe).unwrap_or(reste.len());
        let mut adresse = &reste[..fin];
        reste = &reste[fin..];
        // La ponctuation de la phrase n'en fait pas partie, ni la parenthèse qui l'entoure.
        loop {
            let sans = adresse.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '’', '*', '_', '…']);
            let seule = sans.ends_with(')') && sans.matches(')').count() > sans.matches('(').count();
            let sans = if seule { &sans[..sans.len() - 1] } else { sans };
            if sans.len() == adresse.len() {
                break;
            }
            adresse = sans;
        }
        liens.extend(du_web(adresse));
    }
    liens
}

/// Les adresses des liens posés sur des mots, sans les personnes citées.
fn posees(html: &str) -> Vec<Url> {
    let balises = html.split("<a ").skip(1).filter_map(|a| a.split_once('>'));
    let cibles = balises.filter_map(|(balise, _)| balise.split_once("href=\"")?.1.split('"').next());
    cibles
        .map(|cible| cible.replace("&#39;", "'").replace("&quot;", "\"").replace("&amp;", "&"))
        .filter(|cible| !["https://matrix.to/#/@", "https://matrix.to/#/%40"].iter().any(|m| cible.starts_with(m)))
        .filter_map(|cible| du_web(&cible))
        .collect()
}

/// Les liens d'un message, chacun une fois, et combien sont écrits dans son texte.
fn liens(message: &Message) -> (Vec<Url>, usize) {
    let mut liens: Vec<Url> = Vec::new();
    if !message.gardable() {
        return (liens, 0);
    }
    // Telles que l'écran les montre : le texte brut donne aussi, entre parenthèses,
    // l'adresse d'un lien posé sur un mot, que l'agent ne voit pas (#1884).
    for url in ecrites(&message.texte_lisible(true)) {
        if !liens.contains(&url) {
            liens.push(url);
        }
    }
    let ecrits = liens.len();
    for url in posees(message.html.as_deref().unwrap_or_default()) {
        if !liens.contains(&url) {
            liens.push(url);
        }
    }
    (liens, ecrits)
}

impl Message {
    /// Un message qui contient un lien à ouvrir.
    pub fn a_un_lien(&self) -> bool {
        !liens(self).0.is_empty()
    }
}

impl Appli {
    /// « o » : ouvre le lien du message choisi, ou montre les adresses.
    pub(crate) fn ouvrir_un_lien(&mut self) -> Option<Action> {
        let (liens, ecrits) = liens(self.en_main()?);
        match liens.as_slice() {
            [] => None,
            [seul] if ecrits == 1 => Some(self.suivre_le_lien(seul.clone())),
            _ => {
                self.adresses = Some(Adresses { liens, choisi: 0 });
                None
            }
        }
    }

    fn suivre_le_lien(&mut self, url: Url) -> Action {
        self.info = Some(format!("Ouverture dans le navigateur : {}", url.host_str().unwrap_or_default()));
        Action::OuvrirLeLien(url)
    }

    pub(crate) fn touche_adresses(&mut self, cle: KeyEvent) -> Option<Action> {
        let adresses = self.adresses.as_mut()?;
        match cle.code {
            KeyCode::Esc => self.adresses = None,
            KeyCode::Up => adresses.choisi = adresses.choisi.saturating_sub(1),
            KeyCode::Down => adresses.choisi = (adresses.choisi + 1).min(adresses.liens.len() - 1),
            KeyCode::Enter => {
                let Adresses { mut liens, choisi } = self.adresses.take()?;
                return Some(self.suivre_le_lien(liens.swap_remove(choisi)));
            }
            _ => {}
        }
        None
    }
}

/// Les liens, et l'adresse entière de celui qui est choisi.
pub(crate) fn dessiner(frame: &mut Frame, adresses: &Adresses) {
    let premier = adresses.choisi.saturating_sub(VISIBLES - 1);
    let mut lignes: Vec<Line> = Vec::new();
    for (i, url) in adresses.liens.iter().enumerate().skip(premier).take(VISIBLES) {
        let choisi = i == adresses.choisi;
        let ligne = format!("{} {}", if choisi { "›" } else { " " }, extrait(url.as_str(), 60));
        lignes.push(Line::from(if choisi { ligne.reversed() } else { ligne.into() }));
    }
    if adresses.liens.len() > VISIBLES {
        lignes.push(Line::from(format!("  {} sur {}", adresses.choisi + 1, adresses.liens.len()).dim()));
    }
    lignes.push(Line::from(""));
    lignes.push(Line::from(format!("Adresse : {}", adresses.liens[adresses.choisi])));
    let consigne = groupes(&["Entrée : ouvrir dans le navigateur", "↑ ↓ : choisir", "Échap : fermer"]).bold();
    fenetre(frame, "Ouvrir un lien", lignes, Line::from(consigne));
}

#[cfg(test)]
pub(crate) mod tests {
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    use super::*;
    use crate::etat::{Session, Vue, Zone};

    /// Un canal ouvert sur un seul message, choisi.
    pub(crate) fn choisi(corps: &str, html: Option<&str>) -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.canal_ouvert = Some(Vue::new("!s:exemple.fr".into(), None));
        appli.zone = Zone::Canal;
        let message = json!({"id": "1", "eventId": "$m", "sender": "@camille:serveur", "senderName": "Camille",
            "kind": "text", "ts": 1, "body": corps, "html": html});
        appli.recevoir("timeline", &json!({"roomId": "!s:exemple.fr", "items": [message]}).to_string());
        touche(&mut appli, KeyCode::Up);
        assert!(appli.en_main().is_some());
        appli
    }

    pub(crate) fn touche(appli: &mut Appli, code: KeyCode) -> Option<Action> {
        appli.touche(KeyEvent::from(code))
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
    }

    fn vers(adresse: &str) -> Option<Action> {
        Some(Action::OuvrirLeLien(Url::parse(adresse).unwrap()))
    }

    #[test]
    fn les_adresses_d_un_texte() {
        let lues = |texte: &str| ecrites(texte).iter().map(Url::to_string).collect::<Vec<_>>();
        assert_eq!(
            lues(
                "Voir https://exemple.fr/a_(b), (http://exemple.org/c?d=1&e=2). Et «\u{a0}https://exemple.fr/f\u{a0}»\u{a0}!"
            ),
            ["https://exemple.fr/a_(b)", "http://exemple.org/c?d=1&e=2", "https://exemple.fr/f"]
        );
        assert_eq!(lues("[le plan](https://exemple.fr/plan) <https://exemple.fr/g>.").len(), 2);
        assert_eq!(lues("[https://exemple.fr/h](https://exemple.fr/h)").len(), 2);
        // Ni autre programme, ni fichier, ni adresse vide, ni caractère invisible avalé.
        assert!(lues("file:///etc/passwd javascript:alert(1) ssh://exemple.fr https:// http://").is_empty());
        assert_eq!(lues("https://exemple.fr/\u{202e}gpj.exe"), ["https://exemple.fr/"]);
    }

    #[test]
    fn un_seul_lien_s_ouvre() {
        let mut appli = choisi(
            "Voir https://exemple.fr/a.",
            Some("Voir <a href=\"https://exemple.fr/a\">https://exemple.fr/a</a>."),
        );
        assert!(ecran(&appli).contains("o : ouvrir le lien"));
        assert_eq!(touche(&mut appli, KeyCode::Char('o')), vers("https://exemple.fr/a"));
        assert!(appli.brouillon.is_empty() && appli.adresses.is_none());
    }

    /// Sans lien, la lettre s'écrit. Une personne citée n'en est pas un.
    #[test]
    fn sans_lien_la_lettre_s_ecrit() {
        let mut appli = choisi("Camille", Some("<a href=\"https://matrix.to/#/@camille:serveur\">Camille</a>"));
        assert!(!ecran(&appli).contains("o : ouvrir"));
        touche(&mut appli, KeyCode::Char('o'));
        assert_eq!(appli.brouillon, "o");
    }

    #[test]
    fn plusieurs_liens_se_choisissent() {
        let mut appli = choisi("https://exemple.fr/a https://exemple.fr/b https://exemple.fr/a", None);
        assert_eq!(touche(&mut appli, KeyCode::Char('o')), None);
        for _ in 0..3 {
            touche(&mut appli, KeyCode::Down);
        }
        assert!(ecran(&appli).contains("Adresse : https://exemple.fr/b"));
        assert_eq!(touche(&mut appli, KeyCode::Enter), vers("https://exemple.fr/b"));
        assert_eq!(appli.adresses, None);
        touche(&mut appli, KeyCode::Char('o'));
        touche(&mut appli, KeyCode::Esc);
        assert_eq!(appli.adresses, None);
    }

    /// Un lien posé sur un mot, ou sur une autre adresse, montre où il mène.
    #[test]
    fn une_adresse_cachee_se_montre() {
        let mut appli = choisi("le plan", Some("<a href=\"https://exemple.org/x?a=1&amp;b=2\">le plan</a>"));
        assert_eq!(touche(&mut appli, KeyCode::Char('o')), None);
        assert!(ecran(&appli).contains("Adresse : https://exemple.org/x?a=1&b=2"));
        assert_eq!(touche(&mut appli, KeyCode::Enter), vers("https://exemple.org/x?a=1&b=2"));

        // Le texte brut la porte, mais l'écran montre le lien mis en forme (#1884).
        let html = "<p>Voir <a href=\"https://exemple.org/x\">le plan</a></p>";
        let mut appli = choisi("Voir [le plan](https://exemple.org/x)", Some(html));
        assert!(!ecran(&appli).contains("exemple.org"));
        assert_eq!(touche(&mut appli, KeyCode::Char('o')), None);
        assert!(ecran(&appli).contains("Adresse : https://exemple.org/x"));

        let mut appli = choisi("https://exemple.fr", Some("<a href=\"https://exemple.org\">https://exemple.fr</a>"));
        assert_eq!(touche(&mut appli, KeyCode::Char('o')), None);
        assert_eq!(appli.adresses.as_ref().unwrap().liens.len(), 2);
    }
}
