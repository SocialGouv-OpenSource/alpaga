//! « Nouveau canal » (#1808), ouvert par « N » dans la liste, avec les choix du
//! bureau (`CreateChannelDialog`, `src/components/Dialogs.tsx`) : le nom,
//! l'objet, qui peut le rejoindre, et les externes. Le moteur fait le reste :
//! chiffrement, historique, rangement dans l'équipe.

use std::sync::Arc;

use alpaga_moteur::{MatrixService, model::NewChannel, texte};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{Frame, style::Stylize, text::Line};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    etat::{Action, Appli, Attendu, Zone},
    hote::Evenement,
    vue::{extrait, fenetre, groupes},
};

/// L'événement de la TUI : le canal est créé, ou refusé.
pub const CREE: &str = "tui:canal-cree";

/// Comme le champ du bureau.
const NOM_MAX: usize = 100;

/// Ce qui est demandé au moteur.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Demande {
    /// La fenêtre d'où elle part : la réponse y revient, pas dans une autre
    /// ouverte depuis.
    pub numero: u64,
    /// L'équipe où ranger le canal ; `None` : hors équipe.
    pub equipe: Option<String>,
    pub nom: String,
    pub objet: String,
    /// Ouvert à toute l'équipe ; sinon, sur invitation.
    pub ouvert: bool,
    /// Ouvert aux externes : définitif.
    pub externes: bool,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Issue {
    numero: u64,
    nom: String,
    equipe: Option<String>,
    room_id: Option<String>,
    /// Il existe, mais l'équipe a refusé de le ranger (#1750).
    pas_range: bool,
    refus: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Champ {
    Nom,
    Objet,
    Acces,
    Externes,
    Creer,
}

/// La fenêtre ouverte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NouveauCanal {
    pub demande: Demande,
    /// Le nom de l'équipe où il sera rangé.
    nom_de_l_equipe: Option<String>,
    /// L'équipe affichée, si la personne n'a pas le droit d'y ajouter un canal.
    interdite: Option<String>,
    /// Les externes n'existent que sur Tchap.
    tchap: bool,
    champ: usize,
    pub en_cours: bool,
    pub erreur: Option<String>,
}

impl NouveauCanal {
    fn champs(&self) -> Vec<Champ> {
        let mut champs = vec![Champ::Nom, Champ::Objet];
        // Hors équipe, un canal est toujours sur invitation.
        if self.demande.equipe.is_some() {
            champs.push(Champ::Acces);
        }
        if self.tchap {
            champs.push(Champ::Externes);
        }
        champs.push(Champ::Creer);
        champs
    }

    fn ou(&self) -> Champ {
        self.champs().get(self.champ).copied().unwrap_or(Champ::Creer)
    }

    /// Écrit ou colle dans la ligne où l'on est.
    pub(crate) fn ecrire(&mut self, texte: &str) {
        let texte = texte.replace(['\n', '\r', '\t'], " ");
        match self.ou() {
            Champ::Nom => {
                let place = NOM_MAX.saturating_sub(self.demande.nom.chars().count());
                self.demande.nom.extend(texte.chars().take(place));
            }
            Champ::Objet => self.demande.objet.push_str(&texte),
            _ => {}
        }
    }

    fn effacer(&mut self) {
        match self.ou() {
            Champ::Nom => self.demande.nom.pop(),
            Champ::Objet => self.demande.objet.pop(),
            _ => None,
        };
    }

    fn basculer(&mut self) {
        match self.ou() {
            Champ::Acces => self.demande.ouvert = !self.demande.ouvert,
            Champ::Externes => self.demande.externes = !self.demande.externes,
            _ => {}
        }
    }
}

/// Un nom fait de blancs ou de signes qui ne s'affichent pas ne se voit pas
/// dans la liste (#381).
fn se_voit(nom: &str) -> bool {
    nom.chars().any(|c| !c.is_whitespace() && !c.is_control() && !texte::is_format(c))
}

impl Appli {
    /// « N » : dans l'équipe affichée, ou hors équipe si elle n'est pas à la
    /// personne d'en décider. La fenêtre le dit avant qu'elle écrive.
    pub(crate) fn proposer_un_canal(&mut self) {
        let affichee = self.salons.teams.iter().find(|e| Some(&e.id) == self.equipe.as_ref());
        let permise = affichee.filter(|e| e.can_add_channels != Some(false));
        self.fenetres_de_canal += 1;
        self.nouveau_canal = Some(NouveauCanal {
            demande: Demande {
                numero: self.fenetres_de_canal,
                equipe: permise.map(|e| e.id.clone()),
                ouvert: permise.is_some(),
                ..Default::default()
            },
            nom_de_l_equipe: permise.map(|e| e.name.clone()),
            interdite: affichee.filter(|_| permise.is_none()).map(|e| e.name.clone()),
            tchap: !self.autre_serveur,
            ..Default::default()
        });
        self.attendu = None;
    }

    pub(crate) fn touche_nouveau_canal(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let nouveau = self.nouveau_canal.as_mut()?;
        // Parti : la fenêtre attend la réponse, Échap la referme.
        if nouveau.en_cours && cle.code != KeyCode::Esc {
            return None;
        }
        nouveau.erreur = None;
        let choix = matches!(nouveau.ou(), Champ::Acces | Champ::Externes);
        match cle.code {
            KeyCode::Esc => self.nouveau_canal = None,
            KeyCode::Up | KeyCode::BackTab => nouveau.champ = nouveau.champ.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => nouveau.champ = (nouveau.champ + 1).min(nouveau.champs().len() - 1),
            KeyCode::Backspace => nouveau.effacer(),
            KeyCode::Char(' ') | KeyCode::Enter if choix => nouveau.basculer(),
            KeyCode::Char(c) if !ctrl => nouveau.ecrire(c.encode_utf8(&mut [0; 4])),
            KeyCode::Enter if nouveau.ou() == Champ::Creer => {
                if !se_voit(&nouveau.demande.nom) {
                    nouveau.erreur = Some("Donnez un nom au canal.".into());
                    nouveau.champ = 0;
                    return None;
                }
                nouveau.en_cours = true;
                return Some(Action::CreerUnCanal(nouveau.demande.clone()));
            }
            KeyCode::Enter => nouveau.champ += 1,
            _ => {}
        }
        None
    }

    /// Créé : il s'ouvre dès que la liste le montre, si l'on attend encore
    /// devant la fenêtre. Refusé : elle garde ce qui est écrit.
    pub(crate) fn canal_cree(&mut self, json: &str) -> Option<Action> {
        let Ok(issue) = serde_json::from_str::<Issue>(json) else { return None };
        let attendue = self.nouveau_canal.as_mut().filter(|n| n.en_cours && n.demande.numero == issue.numero);
        let nom = extrait(&issue.nom, 40);
        if let Some(refus) = issue.refus {
            match attendue {
                Some(nouveau) => {
                    nouveau.en_cours = false;
                    nouveau.erreur = Some(refus);
                }
                None => self.avis = Some(format!("Canal « {nom} » : {refus}")),
            }
            return None;
        }
        if issue.pas_range {
            self.avis = Some(format!("Le canal « {nom} » a été créé, mais n’a pas pu être rangé dans l’équipe."));
        } else if attendue.is_some() {
            self.info = Some(format!("Canal « {nom} » créé. Ctrl+L, puis Tab : y inviter quelqu’un."));
        } else {
            self.info = Some(format!("Canal « {nom} » créé."));
        }
        // La fenêtre se ferme aussi sur un canal pas rangé : recommencer en créerait un second.
        attendue?;
        self.nouveau_canal = None;
        if self.zone != Zone::Liste {
            return None;
        }
        self.attendu = Some(Attendu { room_id: issue.room_id?, entre: true, depuis: None, dans: issue.equipe });
        self.ouvrir_l_attendu()
    }
}

/// Confie la création au moteur, et rend son issue à l'écran.
pub(crate) fn creer(service: Arc<MatrixService>, retour: UnboundedSender<Evenement>, demande: Demande) {
    tokio::spawn(async move {
        let canal = NewChannel {
            team_id: demande.equipe.clone(),
            name: demande.nom.clone(),
            topic: demande.objet,
            access: if demande.ouvert { "team" } else { "invite" }.to_owned(),
            external: demande.externes,
        };
        let mut issue = Issue { numero: demande.numero, nom: demande.nom, ..Default::default() };
        match service.create_channel(canal).await {
            Ok(cree) => {
                issue.room_id = Some(cree.id);
                issue.pas_range = !cree.filed;
                // Pas rangé, il s'ouvre sans attendre d'être dans l'équipe.
                issue.equipe = demande.equipe.filter(|_| cree.filed);
            }
            Err(e) => {
                tracing::warn!("création d'un canal : {e:#}");
                issue.refus = Some(e.to_string());
            }
        }
        let json = serde_json::to_string(&issue).unwrap_or_default();
        let _ = retour.send(Evenement { nom: CREE.to_owned(), json });
    });
}

pub(crate) fn dessiner(frame: &mut Frame, nouveau: &NouveauCanal) {
    let ou = nouveau.ou();
    let demande = &nouveau.demande;
    let ligne = |champ: Champ, texte: String| {
        let ici = ou == champ;
        let ligne = Line::from(format!("{} {texte}", if ici { "›" } else { " " }));
        if ici { ligne.reversed() } else { ligne }
    };
    let curseur = |champ: Champ| if ou == champ { "▏" } else { "" };
    let mut lignes = Vec::new();
    if let Some(equipe) = &nouveau.interdite {
        let refus = format!(
            "Seuls les administrateurs de l’équipe {} peuvent y ajouter un canal. Celui-ci sera hors équipe.",
            extrait(equipe, 40)
        );
        lignes.extend([Line::from(refus.yellow()), Line::from("")]);
    }
    lignes.push(ligne(Champ::Nom, format!("Nom : {}{}", demande.nom, curseur(Champ::Nom))));
    lignes.push(ligne(Champ::Objet, format!("Objet (facultatif) : {}{}", demande.objet, curseur(Champ::Objet))));
    lignes.push(Line::from(""));
    if demande.equipe.is_some() {
        let qui = if demande.ouvert { "toute l’équipe, sans invitation" } else { "sur invitation seulement" };
        lignes.push(ligne(Champ::Acces, format!("Qui peut le rejoindre : {qui}")));
    } else {
        lignes.push(Line::from("  Hors équipe, un canal est toujours sur invitation.".dim()));
    }
    if nouveau.tchap {
        let coche = if demande.externes { "[x]" } else { "[ ]" };
        lignes.push(ligne(Champ::Externes, format!("{coche} Autoriser les invités externes")));
        lignes.push(Line::from("    Définitif : Tchap ne permet pas de le refermer ensuite.".dim()));
    }
    lignes.push(ligne(Champ::Creer, "Créer le canal".into()));
    lignes.push(Line::from(""));
    lignes.push(Line::from("Chiffré de bout en bout. Chacun lit les messages à partir de son arrivée.".dim()));
    if nouveau.en_cours {
        lignes.push(Line::from("Création…".dim()));
    }
    if let Some(erreur) = &nouveau.erreur {
        lignes.push(Line::from(erreur.clone().red()));
    }
    let titre = match &nouveau.nom_de_l_equipe {
        Some(equipe) => format!("Nouveau canal : {}", extrait(equipe, 40)),
        None => "Nouveau canal hors équipe".to_owned(),
    };
    let consigne = groupes(&["↑ ↓ : ligne", "Entrée : suite, changer ou créer", "Échap : annuler"]);
    fenetre(frame, &titre, lignes, Line::from(consigne.dim()));
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    const PRET: &str = r#"{"kind": "ready", "userId": "@agent:exemple.fr", "displayName": "Agent", "verified": true, "keysMissing": false}"#;

    /// La liste, sur l'équipe « Atelier », où la personne peut ou non ajouter un canal.
    fn liste(permis: bool) -> Appli {
        let mut appli = Appli::new();
        appli.recevoir("session", PRET);
        assert!(matches!(appli.session, crate::etat::Session::Ready { .. }), "{:?}", appli.session);
        appli.recevoir("rooms", &salons(permis, ""));
        assert_eq!(appli.equipe.as_deref(), Some("!e"));
        appli
    }

    fn salons(permis: bool, canaux: &str) -> String {
        format!(
            r#"{{"teams": [{{"id": "!e", "name": "Atelier", "canAddChannels": {permis}}}], "channels": [{canaux}]}}"#
        )
    }

    fn touches(appli: &mut Appli, codes: &[KeyCode]) -> Option<Action> {
        codes.iter().fold(None, |_, code| appli.touche((*code).into()))
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
    }

    /// Du nom à l'ouverture : il attend d'être rangé dans l'équipe.
    #[test]
    fn creer_dans_l_equipe() {
        let mut appli = liste(true);
        appli.touche(KeyCode::Char('N').into());
        assert_eq!(
            touches(&mut appli, &[KeyCode::Up, KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Down]),
            None
        );
        assert_eq!(appli.touche(KeyCode::Enter.into()), None, "sans nom, rien ne part");
        assert!(ecran(&appli).contains("Donnez un nom au canal."));
        appli.coller("Projet\nAtlas");
        appli.touche(KeyCode::Enter.into());
        appli.coller("Le suivi");
        let vu = ecran(&appli);
        for attendu in ["Nouveau canal : Atelier", "Nom : Projet Atlas", "Le suivi▏", "toute l’équipe", "[ ] Autoriser"]
        {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }
        let mut demande = Demande {
            numero: 1,
            equipe: Some("!e".into()),
            nom: "Projet Atlas".into(),
            objet: "Le suivi".into(),
            ouvert: true,
            externes: false,
        };
        let partir = [KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Enter];
        assert_eq!(touches(&mut appli, &partir), Some(Action::CreerUnCanal(demande.clone())));
        assert_eq!(appli.touche(KeyCode::Enter.into()), None, "un seul départ");

        // Refusé : rien n'est perdu, et l'on recommence, sur invitation cette fois.
        assert_eq!(
            appli.recevoir(CREE, r#"{"numero": 1, "nom": "Projet Atlas", "refus": "le serveur a refusé"}"#),
            None
        );
        assert!(ecran(&appli).contains("le serveur a refusé") && ecran(&appli).contains("Nom : Projet Atlas"));
        demande.ouvert = false;
        let changer = [KeyCode::Up, KeyCode::Up, KeyCode::Char(' '), KeyCode::Down, KeyCode::Down, KeyCode::Enter];
        assert_eq!(touches(&mut appli, &changer), Some(Action::CreerUnCanal(demande)));

        assert_eq!(
            appli.recevoir(CREE, r#"{"numero": 1, "nom": "Projet Atlas", "equipe": "!e", "room_id": "!c"}"#),
            None
        );
        assert!(appli.nouveau_canal.is_none() && appli.info.as_ref().unwrap().contains("Projet Atlas"));
        let canal = |equipes: &str| {
            salons(true, &format!(r#"{{"id": "!c", "name": "Projet Atlas", "kind": "team", "teamIds": [{equipes}]}}"#))
        };
        assert_eq!(appli.recevoir("rooms", &canal("")), None, "pas encore rangé dans l'équipe");
        assert!(appli.recevoir("rooms", &canal(r#""!e""#)).is_some());
        assert_eq!((appli.zone, appli.equipe.as_deref()), (Zone::Canal, Some("!e")));
        assert_eq!(appli.canal_ouvert.as_ref().unwrap().room_id, "!c");
    }

    /// Créé, mais pas rangé dans l'équipe (#1750) : il s'ouvre quand même, et
    /// la fenêtre se ferme, pour qu'un second essai n'en crée pas un autre.
    #[test]
    fn cree_mais_pas_range() {
        let mut appli = liste(true);
        appli.touche(KeyCode::Char('N').into());
        appli.coller("Projet");
        let partir = [KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Enter];
        assert!(matches!(touches(&mut appli, &partir), Some(Action::CreerUnCanal(_))));
        appli.recevoir(CREE, r#"{"numero": 1, "nom": "Projet", "room_id": "!c", "pas_range": true}"#);
        assert!(appli.nouveau_canal.is_none());
        assert!(ecran(&appli).contains("n’a pas pu être rangé dans l’équipe"), "{}", ecran(&appli));
        let canal = r#"{"id": "!c", "name": "Projet", "kind": "invite", "teamIds": []}"#;
        assert!(appli.recevoir("rooms", &salons(true, canal)).is_some());
        assert_eq!(appli.canal_ouvert.as_ref().unwrap().room_id, "!c");
    }

    /// Sans le droit d'ajouter un canal à l'équipe, la fenêtre le dit d'abord.
    #[test]
    fn creer_hors_equipe() {
        let mut appli = liste(false);
        appli.touche(KeyCode::Char('N').into());
        let vu = ecran(&appli);
        for attendu in ["Seuls les administrateurs de l’équipe Atelier", "hors équipe", "toujours sur invitation"] {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }
        appli.coller("Entraide");
        // Le choix des externes se fait, et son caractère définitif se lit.
        assert!(ecran(&appli).contains("Définitif"));
        let partir = [KeyCode::Down, KeyCode::Down, KeyCode::Enter, KeyCode::Down, KeyCode::Enter];
        let demande = Demande { numero: 1, nom: "Entraide".into(), externes: true, ..Default::default() };
        assert_eq!(touches(&mut appli, &partir), Some(Action::CreerUnCanal(demande)));

        // Fenêtre fermée avant la réponse : le canal créé se dit, sans s'ouvrir.
        appli.touche(KeyCode::Esc.into());
        appli.recevoir(CREE, r#"{"numero": 1, "nom": "Entraide", "room_id": "!c"}"#);
        assert!(appli.info.as_ref().unwrap().contains("Entraide") && appli.attendu.is_none());
    }

    /// La fenêtre fermée pendant une création, puis une autre : la réponse de la
    /// première ne se prend pas pour celle de la seconde.
    #[test]
    fn deux_creations_qui_se_suivent() {
        let mut appli = liste(true);
        let partir = [KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Enter];
        for (numero, nom) in [(1, "Premier"), (2, "Second")] {
            appli.touche(KeyCode::Char('N').into());
            appli.coller(nom);
            let Some(Action::CreerUnCanal(demande)) = touches(&mut appli, &partir) else { panic!("{nom}") };
            assert_eq!(demande.numero, numero);
            if numero == 1 {
                appli.touche(KeyCode::Esc.into());
            }
        }
        appli.recevoir(CREE, r#"{"numero": 1, "nom": "Premier", "refus": "le serveur a refusé"}"#);
        let fenetre = appli.nouveau_canal.as_ref().unwrap();
        assert!(fenetre.en_cours && fenetre.erreur.is_none(), "le second attend toujours");
        assert!(ecran(&appli).contains("Canal « Premier » : le serveur a refusé"));
        appli.recevoir(CREE, r#"{"numero": 1, "nom": "Premier", "equipe": "!e", "room_id": "!a"}"#);
        assert!(appli.nouveau_canal.is_some() && appli.attendu.is_none());

        appli.recevoir(CREE, r#"{"numero": 2, "nom": "Second", "equipe": "!e", "room_id": "!b"}"#);
        assert!(appli.nouveau_canal.is_none());
        assert_eq!(appli.attendu.as_ref().unwrap().room_id, "!b");
    }

    /// Hors de Tchap, pas de règle des externes ; un nom invisible ne part pas.
    #[test]
    fn autre_serveur_et_nom_invisible() {
        let mut appli = liste(true);
        appli.recevoir("session", &PRET.replace('}', r#", "otherServer": true}"#));
        appli.touche(KeyCode::Char('N').into());
        assert!(!ecran(&appli).contains("externes"));
        appli.coller("\u{200b} \u{2060}");
        let partir = [KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Enter];
        assert_eq!(touches(&mut appli, &partir), None);
        assert!(appli.nouveau_canal.as_ref().unwrap().erreur.is_some());
        appli.coller(&"a".repeat(200));
        assert_eq!(appli.nouveau_canal.as_ref().unwrap().demande.nom.chars().count(), NOM_MAX);
    }
}
