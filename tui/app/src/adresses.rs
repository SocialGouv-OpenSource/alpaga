//! Ouvrir les liens d'un message dans le navigateur (#1765).
//!
//! L'agent voit toujours l'adresse avant qu'elle s'ouvre : celle qui est écrite
//! dans le message s'ouvre tout de suite si elle est seule. Un lien posé sur un
//! mot ne se voit pas à l'écran : son adresse se montre d'abord. De même celle
//! qui ne s'ouvrirait pas comme elle se lit.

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

/// Le serveur ouvert est celui qui est écrit : ni nom d'utilisateur devant, ni
/// signe que la lecture de l'adresse remplace.
fn meme_serveur(adresse: &str, url: &Url) -> bool {
    let ecrit = adresse.split_once("://").map_or("", |(_, suite)| suite);
    let ecrit = ecrit.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let ecrit = ecrit.split_once(':').map_or(ecrit, |(serveur, _)| serveur);
    url.host_str() == Some(ecrit.to_ascii_lowercase().as_str()) && url.username().is_empty() && url.password().is_none()
}

/// Les adresses écrites dans le texte, et si chacune s'ouvre telle qu'elle se lit.
fn ecrites(texte: &str) -> Vec<(Url, bool)> {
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
        // Coupée par un caractère que l'écran ne montre pas, elle se lit plus longue.
        let cache =
            |c: char| (c.is_control() && c != '\n' && c != '\t') || texte::is_format(c) || texte::is_line_separator(c);
        let coupee = reste.starts_with(cache) && !reste.starts_with("\r\n");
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
        liens.extend(du_web(adresse).map(|url| {
            let lue = !coupee && meme_serveur(adresse, &url);
            (url, lue)
        }));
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

/// Les liens d'un message, chacun une fois, et si « o » peut ouvrir sans rien
/// montrer : un seul lien, que l'agent vient de lire.
fn liens(message: &Message) -> (Vec<Url>, bool) {
    let mut liens: Vec<Url> = Vec::new();
    if !message.gardable() {
        return (liens, false);
    }
    // Dans le texte que l'écran montre : le texte brut donne aussi, entre parenthèses,
    // l'adresse d'un lien posé sur un mot, que l'agent ne voit pas (#1884).
    let ecrites = ecrites(&message.texte_lisible(true));
    let lues = !ecrites.is_empty() && ecrites.iter().all(|(_, lue)| *lue);
    let posees = posees(message.html.as_deref().unwrap_or_default());
    for url in ecrites.into_iter().map(|(url, _)| url).chain(posees) {
        if !liens.contains(&url) {
            liens.push(url);
        }
    }
    let directe = lues && liens.len() == 1;
    (liens, directe)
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
        let (liens, directe) = liens(self.en_main()?);
        match liens.as_slice() {
            [] => None,
            [seul] if directe => Some(self.suivre_le_lien(seul.clone())),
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
        recevoir(&mut appli, json!({"kind": "text", "body": corps, "html": html}));
        touche(&mut appli, KeyCode::Up);
        assert!(appli.en_main().is_some());
        appli
    }

    /// Le message du canal, avec ce contenu.
    fn recevoir(appli: &mut Appli, contenu: serde_json::Value) {
        let mut message =
            json!({"id": "1", "eventId": "$m", "sender": "@camille:serveur", "senderName": "Camille", "ts": 1});
        message.as_object_mut().unwrap().extend(contenu.as_object().unwrap().clone());
        appli.recevoir("timeline", &json!({"roomId": "!s:exemple.fr", "items": [message]}).to_string());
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
        let lues = |texte: &str| ecrites(texte).iter().map(|(url, _)| url.to_string()).collect::<Vec<_>>();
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

    /// « o » sur ce message : l'adresse ouverte tout de suite, qui était alors à
    /// l'écran ; sinon celles que la fenêtre montre.
    fn ouvrir(contenu: serde_json::Value) -> (Option<String>, Vec<String>) {
        let mut appli = choisi("Avant", None);
        recevoir(&mut appli, contenu.clone());
        let avant = ecran(&appli);
        let ouverte = match touche(&mut appli, KeyCode::Char('o')) {
            Some(Action::OuvrirLeLien(url)) => Some(url.to_string()),
            autre => {
                assert_eq!(autre, None);
                None
            }
        };
        if let Some(url) = &ouverte {
            assert!(avant.contains(url.trim_end_matches('/')), "{url} s'ouvre sans avoir été lue : {contenu}");
        }
        (ouverte, appli.adresses.map(|a| a.liens.iter().map(Url::to_string).collect()).unwrap_or_default())
    }

    fn directe(adresse: &str) -> (Option<String>, Vec<String>) {
        (Some(adresse.to_owned()), vec![])
    }

    fn montrees(adresses: &[&str]) -> (Option<String>, Vec<String>) {
        (None, adresses.iter().map(|a| (*a).to_owned()).collect())
    }

    /// L'écran montre le texte brut d'une légende, pas son HTML.
    #[test]
    fn la_legende_d_une_piece_jointe() {
        for kind in ["image", "file", "video", "audio"] {
            let legende = |corps: &str, html: &str| {
                ouvrir(json!({"kind": kind, "body": corps, "html": html, "attachment": {"name": "plan.bin"}}))
            };
            let ecrite = "<p>https://exemple.org/x</p>";
            assert_eq!(legende("Voir https://exemple.fr/a", ecrite), directe("https://exemple.fr/a"));
            assert_eq!(legende("Regarde", ecrite), montrees(&[]));
            let deux = ["https://exemple.fr/a", "https://exemple.fr/b"];
            assert_eq!(legende(&deux.join(" "), ecrite), montrees(&deux));
            let message =
                Message { kind: kind.into(), body: "Regarde".into(), html: Some(ecrite.into()), ..Default::default() };
            assert_eq!(message.texte_lisible(false), "Regarde", "cité, épinglé ou transféré, comme à l'écran");
            let posee = "<a href=\"https://exemple.org/x\">https://exemple.org/x</a>";
            assert_eq!(legende("Regarde", posee), montrees(&["https://exemple.org/x"]));
            assert_eq!(
                legende("Voir https://exemple.fr/a", posee),
                montrees(&["https://exemple.fr/a", "https://exemple.org/x"])
            );
        }
    }

    /// Un lien dont le texte est une autre adresse, une citation, un message modifié.
    #[test]
    fn ce_qui_s_ouvre_a_ete_lu() {
        let texte = |corps: &str, html: Option<&str>| ouvrir(json!({"kind": "text", "body": corps, "html": html}));
        let autre = "<a href=\"https://exemple.org/x\">https://exemple.fr/a</a>";
        for kind in ["text", "notice", "emote"] {
            let lu = ouvrir(json!({"kind": kind, "body": "https://exemple.fr/a", "html": autre}));
            assert_eq!(lu, montrees(&["https://exemple.fr/a", "https://exemple.org/x"]));
        }
        // Le texte brut dit autre chose que l'écran.
        assert_eq!(
            texte("https://exemple.org/x", Some("<p>https://exemple.fr/a</p>")),
            directe("https://exemple.fr/a")
        );

        let citee = "<blockquote><p>https://exemple.fr/a</p></blockquote><p>D'accord</p>";
        assert_eq!(texte("> https://exemple.org/x", Some(citee)), directe("https://exemple.fr/a"));
        let citee = format!("<blockquote>{autre}</blockquote>");
        assert_eq!(texte("", Some(&citee)), montrees(&["https://exemple.fr/a", "https://exemple.org/x"]));
        // Le message auquel il répond garde ses liens pour lui.
        let reponse = json!({"kind": "text", "body": "D'accord", "replyTo": {"excerpt": "https://exemple.org/x"}});
        assert_eq!(ouvrir(reponse), montrees(&[]));

        let mut appli = choisi("https://exemple.org/x", None);
        recevoir(
            &mut appli,
            json!({"kind": "text", "edited": true, "body": "https://exemple.org/x", "html": "<p>https://exemple.fr/a</p>"}),
        );
        let vu = ecran(&appli);
        assert!(vu.contains("https://exemple.fr/a") && !vu.contains("exemple.org"), "{vu}");
        assert_eq!(touche(&mut appli, KeyCode::Char('o')), vers("https://exemple.fr/a"));
    }

    /// Coupée par un caractère que l'écran ne montre pas, ou changée par la
    /// lecture de l'adresse, elle se montre avant de s'ouvrir.
    #[test]
    fn une_adresse_lue_autrement_se_montre() {
        let texte = |corps: &str| ouvrir(json!({"kind": "text", "body": corps}));
        for cache in ['\u{2060}', '\u{200b}', '\u{202e}', '\u{2028}', '\u{7}'] {
            let coupee = format!("https://exemple.org{cache}.exemple.fr/a");
            assert_eq!(texte(&coupee), montrees(&["https://exemple.org/"]), "{cache:?}");
        }
        assert_eq!(texte("https://ⓔxemple.org/a"), montrees(&["https://exemple.org/a"]));
        assert_eq!(texte("https://exempl\u{435}.org/a"), montrees(&["https://xn--exempl-8of.org/a"]));
        for (ecrite, ouverte) in [
            ("https://ex%65mple.org/a", "https://exemple.org/a"),
            ("https://0x7f.1/", "https://127.0.0.1/"),
            ("https://exemple.fr@exemple.org/a", "https://exemple.fr@exemple.org/a"),
            ("https://exemple.fr:443@exemple.org/a", "https://exemple.fr:443@exemple.org/a"),
            ("https://exemple.org:x@exemple.org/a", "https://exemple.org:x@exemple.org/a"),
        ] {
            assert_eq!(texte(ecrite), montrees(&[ouverte]));
        }
        // Une majuscule, un numéro de port ou un « @ » plus loin n'y changent rien.
        let port = ouvrir(json!({"kind": "text", "body": "https://exemple.fr:8443/@a"}));
        assert_eq!(port, directe("https://exemple.fr:8443/@a"));
        assert!(ecrites("https://Exemple.fr/a")[0].1);
        // Un retour à la ligne, une espace insécable : l'adresse finit là où on le voit.
        for suite in ["\nSuite", "\r\nSuite", "\tSuite"] {
            assert_eq!(texte(&format!("https://exemple.fr/a{suite}")), directe("https://exemple.fr/a"), "{suite:?}");
        }
        assert_eq!(texte("« https://exemple.fr/a\u{a0}»"), directe("https://exemple.fr/a"));
        assert_eq!(texte("Voir https://exemple.fr…"), directe("https://exemple.fr/"));
    }
}
