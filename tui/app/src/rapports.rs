//! Les rapports d'erreur dans le terminal (#1697). Le moteur relève, filtre et
//! envoie (`src-tauri/src/rapports.rs`) ; ici, le réglage (« r » depuis la
//! liste), l'information au premier lancement, et le terminal rendu avant le
//! rapport quand alpaga-tui plante.
//!
//! **Éteint** sans l'adresse du serveur à la construction : ni touche, ni ligne
//! d'aide, ni information.

use std::io::{self, Write};

use alpaga_moteur::rapports::{Status, choose, status};
use crossterm::{
    event::{DisableBracketedPaste, DisableFocusChange, KeyCode, KeyEvent},
    execute,
    style::Print,
};
use ratatui::{Frame, style::Stylize, text::Line};
use serde::Deserialize;

use crate::{
    etat::{Action, Appli, Session},
    vue::{fenetre, groupes},
};

/// L'événement de la TUI qui porte l'état des rapports.
pub const RAPPORTS: &str = "tui:rapports";

/// L'option qui les éteint pour un lancement.
pub const SANS_RAPPORTS: &str = "--sans-rapports";

/// Cette construction a une adresse où envoyer. Une adresse mal formée vaut pas
/// d'adresse pour le moteur : [`Etat::available`] fait foi une fois lancé.
pub const CONSTRUITS: bool = match option_env!("ALPAGA_RAPPORTS_ADRESSE") {
    Some(adresse) => !adresse.is_empty(),
    None => false,
};

/// L'état des rapports, comme le moteur l'écrit (`rapports::Status`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Etat {
    available: bool,
    /// Absent tant que l'agent n'a pas choisi.
    choice: Option<bool>,
    on: bool,
    /// Le dernier rapport parti, tel quel.
    last: Option<String>,
}

/// Ce que l'écran sait des rapports.
#[derive(Debug, Default)]
pub struct Rapports {
    etat: Etat,
    /// La fenêtre est ouverte.
    pub(crate) ouverte: bool,
    /// Elle montre le dernier rapport parti.
    voir: bool,
    /// L'information a été donnée, à ce lancement ou à un autre.
    pub annonces: bool,
}

impl Rapports {
    pub(crate) fn disponibles(&self) -> bool {
        self.etat.available
    }
}

/// L'état de maintenant, en JSON.
pub fn lire() -> String {
    en_json(&status())
}

/// Accepte ou coupe ; couper efface aussi les rapports du poste.
pub(crate) fn choisir(envoyer: bool) -> Result<String, String> {
    choose(envoyer).map(|etat| en_json(&etat)).map_err(|e| format!("Votre choix n’est pas enregistré : {e:#}"))
}

fn en_json(etat: &Status) -> String {
    serde_json::to_string(etat).unwrap_or_default()
}

/// Rend la fenêtre du terminal comme elle était : son titre, le focus, le collage.
pub fn rendre_la_fenetre(sortie: &mut impl Write) -> io::Result<()> {
    execute!(sortie, Print("\x1b[23;0t"), DisableFocusChange, DisableBracketedPaste)
}

/// À appeler après `rapports::start` du moteur et avant `ratatui::init`. Le
/// dernier crochet posé passe le premier : ratatui rend l'écran et le clavier,
/// celui-ci la fenêtre, puis le moteur écrit le rapport, et le message s'affiche.
pub fn rendre_la_fenetre_en_cas_de_panique() {
    let d_avant = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panique| {
        let _ = rendre_la_fenetre(&mut io::stdout());
        d_avant(panique);
    }));
}

impl Appli {
    pub fn rapports_recus(&mut self, json: &str) {
        match serde_json::from_str(json) {
            Ok(etat) => self.rapports.etat = etat,
            Err(e) => tracing::warn!("état des rapports illisible : {e}"),
        }
    }

    /// Au premier lancement d'une version qui peut envoyer, une ligne le dit, sans
    /// rien bloquer. Rien si l'agent a déjà choisi.
    pub fn annoncer_les_rapports(&mut self) {
        let Session::Ready { .. } = self.session else { return };
        let Etat { available, choice, on, .. } = &self.rapports.etat;
        if self.rapports.annonces || !available || choice.is_some() || self.avis.is_some() || self.info.is_some() {
            return;
        }
        self.rapports.annonces = true;
        let info = if *on {
            "Alpaga envoie des rapports d’erreur, sans nom ni message. « r » : détail et réglage."
        } else {
            "Alpaga peut envoyer des rapports d’erreur, si vous l’acceptez. « r » : détail et réglage."
        };
        self.info = Some(info.into());
    }

    /// « r » : rien ne s'ouvre dans une version qui n'envoie rien.
    pub(crate) fn ouvrir_les_rapports(&mut self) -> Option<Action> {
        if !self.rapports.disponibles() {
            return None;
        }
        self.rapports.ouverte = true;
        self.rapports.voir = false;
        // Le dernier rapport a pu partir depuis.
        Some(Action::LireLesRapports)
    }

    pub(crate) fn touche_rapports(&mut self, cle: KeyEvent) -> Option<Action> {
        let rapports = &mut self.rapports;
        match cle.code {
            KeyCode::Esc if rapports.voir => rapports.voir = false,
            KeyCode::Esc => rapports.ouverte = false,
            KeyCode::Char('v') => rapports.voir = !rapports.voir,
            KeyCode::Enter if !rapports.voir => return Some(Action::EnvoyerLesRapports(!rapports.etat.on)),
            _ => {}
        }
        None
    }
}

pub(crate) fn dessiner(frame: &mut Frame, rapports: &Rapports) {
    if rapports.voir {
        let dernier = rapports.etat.last.as_deref().unwrap_or("Aucun rapport n’est parti de ce poste.");
        let lignes = dernier.lines().map(|ligne| Line::from(ligne.to_owned())).collect();
        let consigne = Line::from(groupes(&["Échap : revenir"]).dim());
        return fenetre(frame, "Le dernier rapport envoyé, tel quel", lignes, consigne);
    }
    let marque = if rapports.etat.on { "●" } else { "○" };
    let lignes = vec![
        Line::from(format!("› {marque} Envoyer les rapports d’erreur")).reversed(),
        Line::from(""),
        Line::from("Quand Alpaga plante ou échoue, un rapport le dit à l’équipe qui le développe."),
        Line::from(""),
        Line::from(vec![
            "Ce qui part : ".bold(),
            "le type de l’erreur, sa place dans le code, la version d’Alpaga, le système et sa version, \
             l’architecture, la date et l’heure sans les minutes."
                .into(),
        ]),
        Line::from(vec![
            "Jamais : ".bold(),
            "vos messages, un nom, une adresse, un identifiant, un nom de salon ou de fichier.".into(),
        ]),
        Line::from(""),
        Line::from("Les rapports vont sur un serveur des ministères sociaux. Couper l’envoi les efface de ce poste."),
    ];
    let entree = if rapports.etat.on { "Entrée : couper l’envoi" } else { "Entrée : accepter l’envoi" };
    let consigne = Line::from(groupes(&[entree, "v : voir le dernier envoyé", "Échap : fermer"]).dim());
    fenetre(frame, "Rapports d’erreur", lignes, consigne);
}

#[cfg(test)]
mod preuve;

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    const ETEINT: &str = r#"{"available":true,"choice":null,"on":false,"last":null}"#;
    const ALLUME: &str = r#"{"available":true,"choice":true,"on":true,"last":"{\"event_id\":\"abc\"}\n{}"}"#;

    fn ouverte(etat: &str) -> Appli {
        let mut appli = Appli::new();
        appli.rapports_recus(etat);
        appli.recevoir("session", r#"{"kind":"ready","userId":"@agent:exemple.fr","displayName":"Agent"}"#);
        appli
    }

    fn touche(appli: &mut Appli, code: KeyCode) -> Option<Action> {
        appli.touche(code.into())
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        let cases: Vec<&str> = terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        cases.concat().replace('\u{a0}', " ")
    }

    /// Sans adresse : ni touche, ni aide, ni information.
    #[test]
    fn rien_sans_adresse() {
        // L'état du moteur dans cette compilation : il n'est pas lancé.
        let mut appli = ouverte(&lire());
        assert_eq!(appli.rapports.etat, Etat::default());
        appli.annoncer_les_rapports();
        assert_eq!((appli.info.as_deref(), appli.rapports.annonces), (None, false));
        assert_eq!(touche(&mut appli, KeyCode::Char('r')), None);
        assert!(!appli.rapports.ouverte);
        touche(&mut appli, KeyCode::Char('?'));
        assert!(!ecran(&appli).contains("rapports d’erreur"));
    }

    #[test]
    fn accepter_voir_et_couper() {
        let mut appli = ouverte(ETEINT);
        touche(&mut appli, KeyCode::Char('?'));
        assert!(ecran(&appli).contains("rapports d’erreur"));
        touche(&mut appli, KeyCode::Esc);

        assert_eq!(touche(&mut appli, KeyCode::Char('r')), Some(Action::LireLesRapports));
        let vu = ecran(&appli);
        for attendu in ["○ Envoyer", "Ce qui part", "Jamais : vos messages", "Entrée : accepter", "Échap : fermer"]
        {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }
        touche(&mut appli, KeyCode::Char('v'));
        assert!(ecran(&appli).contains("Aucun rapport n’est parti"));
        assert_eq!(touche(&mut appli, KeyCode::Enter), None, "pas de choix depuis cette page");
        touche(&mut appli, KeyCode::Esc);
        assert_eq!(touche(&mut appli, KeyCode::Enter), Some(Action::EnvoyerLesRapports(true)));

        appli.recevoir(RAPPORTS, ALLUME);
        assert!(ecran(&appli).contains("● Envoyer"));
        touche(&mut appli, KeyCode::Char('v'));
        assert!(ecran(&appli).contains(r#"{"event_id":"abc"}"#));
        touche(&mut appli, KeyCode::Esc);
        assert_eq!(touche(&mut appli, KeyCode::Enter), Some(Action::EnvoyerLesRapports(false)));
        touche(&mut appli, KeyCode::Esc);
        assert!(!appli.rapports.ouverte);
    }

    /// Une fois, session ouverte, et jamais après un choix.
    #[test]
    fn information_au_premier_lancement() {
        let mut appli = Appli::new();
        appli.rapports_recus(ETEINT);
        appli.annoncer_les_rapports();
        assert_eq!(appli.info, None, "pas avant la session");
        let mut appli = ouverte(ETEINT);
        appli.annoncer_les_rapports();
        assert!(appli.info.as_ref().is_some_and(|info| info.contains("si vous l’acceptez")));
        touche(&mut appli, KeyCode::Down);
        appli.annoncer_les_rapports();
        assert_eq!(appli.info, None);

        let mut appli = ouverte(ALLUME);
        appli.annoncer_les_rapports();
        assert_eq!(appli.info, None);
    }

    /// Le message d'une panique, comme il en arrive.
    const SECRET: &str = "@camille:exemple.fr jeton-abc123";
    const DOSSIER: &str = "ALPAGA_TUI_ESSAI_PANIQUE";

    /// Le processus que lance l'essai suivant : seul, il ne fait rien.
    #[test]
    fn processus_qui_panique() {
        let Some(dossier) = std::env::var_os(DOSSIER) else { return };
        let _tokio = tokio::runtime::Runtime::new().unwrap();
        let _ici = _tokio.enter();
        alpaga_moteur::rapports::start(dossier.as_ref());
        rendre_la_fenetre_en_cas_de_panique();
        let _ = std::thread::spawn(|| panic!("{SECRET}")).join();
        // Comme le binaire livré (`panic = "abort"`).
        std::process::abort();
    }

    /// Le terminal est rendu, et le rapport n'a rien du message. Sans adresse à la
    /// compilation, comme sur la CI, aucun fichier ; pour éprouver le rapport lui-même :
    /// `ALPAGA_RAPPORTS_ADRESSE=http://cle@127.0.0.1:9/1`.
    #[test]
    fn une_panique_rend_le_terminal_puis_ecrit_le_rapport() {
        let dossier = std::env::temp_dir().join(format!("alpaga-tui-panique-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        std::fs::write(dossier.join("rapports-choix.txt"), "oui\n").unwrap();
        let sortie = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "rapports::tests::processus_qui_panique", "--nocapture"])
            .env(DOSSIER, &dossier)
            .output()
            .unwrap();
        assert!(!sortie.status.success());
        assert!(String::from_utf8_lossy(&sortie.stderr).contains(SECRET), "la panique a eu lieu");
        let rendu = String::from_utf8_lossy(&sortie.stdout);
        for sequence in ["\x1b[23;0t", "\x1b[?1004l", "\x1b[?2004l"] {
            assert!(rendu.contains(sequence), "{sequence:?} absente : {rendu:?}");
        }
        let fichiers = std::fs::read_dir(dossier.join("rapports")).into_iter().flatten().flatten();
        let rapports: Vec<String> = fichiers
            .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
            .map(|f| std::fs::read_to_string(f.path()).unwrap())
            .collect();
        std::fs::remove_dir_all(&dossier).unwrap();
        if !CONSTRUITS {
            assert_eq!(rapports, Vec::<String>::new());
            return;
        }
        let [rapport] = &rapports[..] else { panic!("un seul rapport attendu : {rapports:?}") };
        assert!(rapport.contains(r#""file":"tui/app/src/rapports.rs""#), "{rapport}");
        for mot in ["camille", "exemple", "jeton", "abc123"] {
            assert!(!rapport.contains(mot), "« {mot} » dans {rapport}");
        }
    }
}
