//! Inviter quelqu'un dans un canal (#1625), comme « Inviter des personnes » du
//! bureau. Les personnes sont dans le même ordre (`src/lib/people.ts`) : celles
//! des conversations privées, les plus récentes d'abord, puis les membres des
//! canaux de l'équipe ouverte, puis le reste de l'annuaire. Une invitation ne
//! part qu'après confirmation.

use std::collections::{HashMap, HashSet};

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    style::Stylize,
    text::{Line, Span},
};
use serde::Deserialize;

use crate::{
    canaux::{AUTRES, plier},
    etat::{Action, Appli, Personne},
    membres::Membre,
    mentionner::filtrer,
    vue::{fenetre, groupes, nom_du_canal},
};

/// Les événements de la TUI : les personnes connues, l'annuaire, et la réponse
/// à une invitation.
pub const CONNUES: &str = "tui:connues";
pub const ANNUAIRE: &str = "tui:annuaire";
pub const INVITE: &str = "tui:invite";

/// Personnes affichées au plus dans chaque groupe, comme au bureau.
const LIMITE: usize = 20;
/// En dessous, l'annuaire ne cherche pas.
const MINIMUM: usize = 2;
/// Personnes visibles à la fois dans la fenêtre.
const VISIBLES: usize = 5;

/// La fenêtre ouverte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inviter {
    pub room_id: String,
    pub texte: String,
    pub choisi: usize,
    /// Qui est déjà là, et ce que le canal permet ; absent tant que rien n'est lu.
    droits: Option<Droits>,
    droits_illisibles: bool,
    connues: Vec<Personne>,
    /// La dernière réponse de l'annuaire, et le texte cherché.
    annuaire: Option<(String, Vec<Personne>)>,
    recherche: bool,
    invitations: HashMap<String, Etat>,
    /// La personne à inviter, si l'on confirme.
    confirme: Option<Personne>,
    erreur: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Droits {
    pub membres: Vec<Membre>,
    pub inviter: bool,
    pub externes: bool,
}

/// Où en est une invitation.
#[derive(Clone, Debug, PartialEq)]
enum Etat {
    EnCours,
    Partie,
    Refusee(String),
}

/// La réponse à [`Action::LireLesConnues`].
#[derive(Default, Deserialize)]
#[serde(default)]
struct Connues {
    /// Les personnes des conversations privées, sans ordre.
    directs: Vec<Personne>,
    equipe: Vec<Personne>,
    ignorees: HashSet<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Annuaire {
    texte: String,
    /// `null` : la recherche a échoué.
    personnes: Option<Vec<Personne>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reponse {
    room_id: String,
    personne: Personne,
    erreur: Option<String>,
}

/// L'identifiant, ou l'adresse e-mail de qui n'a pas de compte.
fn cle(personne: &Personne) -> String {
    personne.user_id.clone().or_else(|| personne.email.clone()).unwrap_or_default()
}

/// Un seul passage par personne : le premier compte.
fn une_fois(personnes: impl IntoIterator<Item = Personne>) -> Vec<Personne> {
    let mut vues = HashSet::new();
    personnes.into_iter().filter(|p| vues.insert(cle(p))).collect()
}

impl Inviter {
    /// Les personnes proposées : les connues, puis le reste de l'annuaire. Sans
    /// rien taper, les connues qui peuvent entrer dans le canal.
    fn proposees(&self) -> (Vec<Personne>, Vec<Personne>) {
        let texte = self.texte.trim();
        if texte.is_empty() {
            // Une personne qu'on vient d'inviter reste à sa place, avec la réponse de Tchap.
            let ici = |p: &Personne| self.empechement(p).is_none() || self.invitations.contains_key(&cle(p));
            let permis = self.droits.as_ref().is_some_and(|d| d.inviter);
            return (self.connues.iter().filter(|p| permis && ici(p)).take(LIMITE).cloned().collect(), Vec::new());
        }
        let connues: Vec<Personne> = filtrer(&self.connues, texte).into_iter().take(LIMITE).cloned().collect();
        let deja: HashSet<String> = connues.iter().map(cle).collect();
        let annuaire = self.annuaire.iter().filter(|(cherche, _)| cherche == texte).flat_map(|(_, p)| p);
        let reste = une_fois(annuaire.filter(|p| !deja.contains(&cle(p))).cloned()).into_iter().take(LIMITE).collect();
        (connues, reste)
    }

    fn choisie(&self) -> Option<Personne> {
        let (connues, reste) = self.proposees();
        connues.into_iter().chain(reste).nth(self.choisi)
    }

    /// Pourquoi cette personne ne peut pas être invitée ici ; rien si elle le peut.
    fn empechement(&self, personne: &Personne) -> Option<&'static str> {
        let droits = self.droits.as_ref()?;
        let la = droits.membres.iter().find(|m| Some(&m.user_id) == personne.user_id.as_ref());
        match la {
            Some(membre) if membre.invited => Some("déjà invité"),
            Some(_) => Some("déjà membre"),
            None if personne.external && !droits.externes => Some("canal fermé aux externes"),
            None => None,
        }
    }

    /// Cherche le texte tapé dans l'annuaire, s'il ne vient pas de l'être.
    fn chercher(&mut self) -> Option<Action> {
        let texte = self.texte.trim().to_owned();
        if texte.chars().count() < MINIMUM {
            self.erreur = Some("Tapez au moins deux lettres pour chercher dans l’annuaire.".into());
            return None;
        }
        if self.recherche || self.annuaire.as_ref().is_some_and(|(cherche, _)| *cherche == texte) {
            return None;
        }
        self.recherche = true;
        Some(Action::ChercherAInviter(texte))
    }

    /// Entrée : la personne choisie passe à la confirmation. Sans personne à
    /// choisir, l'annuaire est cherché.
    fn entree(&mut self) -> Option<Action> {
        let Some(personne) = self.choisie() else {
            return if self.texte.trim().is_empty() { None } else { self.chercher() };
        };
        let refus = match &self.droits {
            None => Some("Les droits de ce canal ne sont pas encore lus.".to_owned()),
            // Déjà écrit en haut de la fenêtre.
            Some(droits) if !droits.inviter => return None,
            Some(_) => self.empechement(&personne).map(|raison| format!("{} : {raison}.", personne.name)),
        };
        if refus.is_some() {
            self.erreur = refus;
        } else if !matches!(self.invitations.get(&cle(&personne)), Some(Etat::EnCours | Etat::Partie)) {
            self.confirme = Some(personne);
        }
        None
    }

    /// Le même choix quand une réponse change la liste.
    fn en_gardant_le_choix(&mut self, change: impl FnOnce(&mut Self)) {
        let avant = self.choisie().map(|p| cle(&p));
        change(self);
        let (connues, reste) = self.proposees();
        let place = avant.and_then(|avant| connues.iter().chain(&reste).position(|p| cle(p) == avant));
        self.choisi = place.unwrap_or(0);
    }
}

impl Appli {
    pub(crate) fn ouvrir_l_invitation(&mut self, room_id: String) -> Option<Action> {
        if self.salons.canal(&room_id).is_some_and(|c| c.kind == "dm") {
            self.avis = Some("Une conversation privée reste à deux : on n’y invite personne.".into());
            return None;
        }
        self.inviter = Some(Inviter { room_id: room_id.clone(), ..Default::default() });
        let canaux = || self.salons.channels.iter().filter(|c| !c.invited);
        let dans_l_equipe = |equipes: &[String]| match self.equipe.as_deref() {
            None | Some(AUTRES) => equipes.is_empty(),
            Some(equipe) => equipes.iter().any(|e| e == equipe),
        };
        let directs = canaux().filter(|c| c.kind == "dm").map(|c| c.id.clone()).collect();
        let equipe = canaux().filter(|c| !c.direct() && dans_l_equipe(&c.team_ids)).map(|c| c.id.clone()).collect();
        Some(Action::Suite(vec![Action::LireLesMembres(room_id), Action::LireLesConnues { directs, equipe }]))
    }

    /// Les membres du canal : qui est déjà là, et le droit d'inviter.
    pub(crate) fn droits_d_inviter(&mut self, room_id: &str, droits: Option<Droits>) {
        let Some(inviter) = self.inviter.as_mut().filter(|i| i.room_id == room_id) else { return };
        // Une relecture qui échoue garde ce qu'on savait.
        inviter.droits_illisibles = droits.is_none() && inviter.droits.is_none();
        if droits.is_some() {
            inviter.en_gardant_le_choix(|i| i.droits = droits);
        }
    }

    /// Les personnes connues, rangées comme au bureau.
    pub(crate) fn connues_recues(&mut self, json: &str) {
        let mut recues = serde_json::from_str::<Connues>(json).unwrap_or_else(|e| {
            tracing::warn!("personnes connues illisibles : {e}");
            Connues::default()
        });
        let mut directs: Vec<_> =
            self.salons.channels.iter().filter(|c| c.kind == "dm" && !c.invited && c.peer.is_some()).collect();
        directs.sort_by_key(|c| c.order);
        let directs = directs.into_iter().map(|c| Personne {
            user_id: c.peer.clone(),
            name: c.name.clone(),
            external: recues.directs.iter().any(|p| p.user_id == c.peer && p.external),
            email: None,
        });
        recues.equipe.sort_by_cached_key(|p| (plier(&p.name), cle(p)));
        let ignorees = &recues.ignorees;
        let connues = une_fois(directs.chain(recues.equipe).filter(|p| !ignorees.contains(&cle(p))));
        if let Some(inviter) = self.inviter.as_mut() {
            inviter.en_gardant_le_choix(|i| i.connues = connues);
        }
    }

    pub(crate) fn annuaire_recu(&mut self, json: &str) {
        let Some(inviter) = self.inviter.as_mut() else { return };
        inviter.recherche = false;
        match serde_json::from_str::<Annuaire>(json) {
            Ok(Annuaire { texte, personnes: Some(personnes) }) => {
                inviter.en_gardant_le_choix(|i| i.annuaire = Some((texte, personnes)));
            }
            _ => inviter.erreur = Some("La recherche dans l’annuaire a échoué. Tab pour réessayer.".into()),
        }
    }

    /// Tchap a pris ou refusé l'invitation ; les membres sont relus.
    pub(crate) fn invitation_recue(&mut self, json: &str) -> Option<Action> {
        let reponse = serde_json::from_str::<Reponse>(json).ok()?;
        let nom = &reponse.personne.name;
        match &reponse.erreur {
            None => self.info = Some(format!("Invitation envoyée à {nom}.")),
            Some(erreur) => self.avis = Some(format!("{nom} n’est pas invité : {erreur}")),
        }
        let inviter = self.inviter.as_mut().filter(|i| i.room_id == reponse.room_id)?;
        let partie = reponse.erreur.is_none();
        let etat = reponse.erreur.map_or(Etat::Partie, Etat::Refusee);
        inviter.en_gardant_le_choix(|i| {
            i.invitations.insert(cle(&reponse.personne), etat);
        });
        partie.then_some(Action::LireLesMembres(reponse.room_id))
    }

    pub(crate) fn touche_inviter(&mut self, cle_tapee: KeyEvent, ctrl: bool) -> Option<Action> {
        let inviter = self.inviter.as_mut()?;
        inviter.erreur = None;
        if let Some(personne) = inviter.confirme.take() {
            if !matches!(cle_tapee.code, KeyCode::Char('o' | 'O')) {
                return None;
            }
            inviter.invitations.insert(cle(&personne), Etat::EnCours);
            return Some(Action::Inviter { room_id: inviter.room_id.clone(), personne });
        }
        match cle_tapee.code {
            KeyCode::Esc => self.inviter = None,
            KeyCode::Up => inviter.choisi = inviter.choisi.saturating_sub(1),
            KeyCode::Down => {
                let (connues, reste) = inviter.proposees();
                if inviter.choisi + 1 < connues.len() + reste.len() {
                    inviter.choisi += 1;
                }
            }
            KeyCode::Tab => return inviter.chercher(),
            KeyCode::Enter => return inviter.entree(),
            KeyCode::Backspace => {
                inviter.texte.pop();
                inviter.choisi = 0;
            }
            KeyCode::Char(c) if !ctrl => {
                inviter.texte.push(c);
                inviter.choisi = 0;
            }
            _ => {}
        }
        None
    }

    /// Un nom ou une adresse collés ; pas pendant la confirmation.
    pub(crate) fn coller_dans_l_invitation(&mut self, texte: &str) {
        if let Some(inviter) = self.inviter.as_mut().filter(|i| i.confirme.is_none()) {
            inviter.texte.push_str(texte.trim());
            inviter.choisi = 0;
        }
    }
}

/// La fenêtre « Inviter ».
pub(crate) fn dessiner(frame: &mut Frame, appli: &Appli, inviter: &Inviter) {
    let canal = nom_du_canal(appli, &inviter.room_id);
    if let Some(personne) = &inviter.confirme {
        let mut lignes = vec![Line::from(vec![Span::raw("Inviter "), Span::raw(personne.name.clone()).bold()])];
        // Deux personnes peuvent porter le même nom.
        lignes.push(Line::from(cle(personne)));
        lignes.push(Line::from(""));
        lignes.push(Line::from(format!("dans « {canal} » ?")));
        if personne.user_id.is_none() {
            lignes.push(Line::from("Pas encore de compte Tchap : l’invitation part par e-mail."));
        }
        let consigne = groupes(&["o : inviter", "Une autre touche : annuler"]).bold();
        fenetre(frame, "Inviter cette personne ?", lignes, Line::from(consigne));
        return;
    }
    let mut lignes =
        vec![Line::from(vec![Span::raw("› "), Span::raw(inviter.texte.clone()), Span::raw("▏")]), Line::from("")];
    let droit = match &inviter.droits {
        None if inviter.droits_illisibles => Some("Les droits de ce canal n’ont pas pu être lus."),
        Some(d) if !d.inviter => {
            Some("Seuls les modérateurs et les administrateurs de ce canal peuvent y inviter des personnes.")
        }
        _ => None,
    };
    lignes.extend(droit.map(Line::from));
    let (connues, reste) = inviter.proposees();
    let total = connues.len() + reste.len();
    let texte = inviter.texte.trim();
    let cherche = inviter.annuaire.as_ref().is_some_and(|(cherche, _)| cherche == texte);
    let etat = if inviter.recherche {
        Some("Recherche dans l’annuaire…")
    } else if texte.is_empty() {
        Some("Tapez le nom ou l’adresse e-mail de la personne.")
    } else if total == 0 && cherche {
        Some("Aucune personne trouvée. Essayez l’adresse e-mail.")
    } else if total == 0 {
        Some("Aucune personne connue de ce nom. Entrée : chercher dans l’annuaire.")
    } else {
        None
    };
    lignes.extend(etat.map(Line::from));
    let rien_de_plus = cherche && total > 0 && reste.is_empty();
    let debut = inviter.choisi.saturating_sub(VISIBLES - 1);
    let nombre_connues = connues.len();
    for (i, personne) in connues.into_iter().chain(reste).enumerate().skip(debut).take(VISIBLES) {
        // Le titre de chaque groupe, sur sa première personne visible.
        if i == debut || i == nombre_connues {
            let titre = if i < nombre_connues { "Personnes que vous connaissez" } else { "Annuaire Tchap" };
            lignes.push(Line::from(titre.bold()));
        }
        let invitation = inviter.invitations.get(&cle(&personne));
        let suite = match invitation {
            Some(Etat::EnCours) => Some("invitation en cours…".to_owned()),
            Some(Etat::Partie) => Some("invitation envoyée".to_owned()),
            Some(Etat::Refusee(erreur)) => Some(format!("refusée : {erreur}")),
            None => inviter.empechement(&personne).map(str::to_owned),
        };
        let genre = match &personne.user_id {
            None => Some("pas de compte Tchap, invitation par e-mail"),
            Some(_) if personne.external => Some("externe"),
            Some(_) => None,
        };
        let adresse = Some(cle(&personne)).filter(|a| *a != personne.name);
        let details: Vec<String> = [adresse, genre.map(str::to_owned), suite].into_iter().flatten().collect();
        let choisie = i == inviter.choisi;
        let nom = format!("{} {}", if choisie { "›" } else { " " }, personne.name);
        let ligne = Line::from(format!("{nom}  {}", details.join(" · ")).trim_end().to_owned());
        lignes.push(if choisie { ligne.reversed() } else { ligne });
    }
    if rien_de_plus {
        lignes.push(Line::from("L’annuaire n’a trouvé personne d’autre."));
    }
    if let Some(erreur) = &inviter.erreur {
        lignes.push(Line::from(""));
        lignes.push(Line::from(erreur.clone().red()));
    }
    let consigne = groupes(&["Entrée : inviter", "Tab : chercher dans l’annuaire", "↑ ↓ : choisir", "Échap : fermer"]);
    fenetre(frame, &format!("Inviter dans {canal}"), lignes, Line::from(consigne.dim()));
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::{Value, json};

    use super::*;
    use crate::{etat::Session, membres::MEMBRES};

    fn touche(appli: &mut Appli, code: KeyCode) -> Option<Action> {
        appli.touche(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn taper(appli: &mut Appli, texte: &str) {
        for c in texte.chars() {
            assert_eq!(touche(appli, KeyCode::Char(c)), None);
        }
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        let tampon = terminal.backend().buffer();
        let lignes = tampon.content().chunks(80).map(|l| l.iter().map(|c| c.symbol()).collect::<String>());
        lignes.collect::<Vec<_>>().join("\n").replace('\u{a0}', " ")
    }

    fn personne(id: &str, nom: &str) -> Value {
        json!({"userId": format!("@{id}:exemple.fr"), "name": nom, "external": id.starts_with("ext")})
    }

    /// Deux conversations privées, l'équipe « e » et une autre, l'invitation ouverte.
    fn ouverte() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:exemple.fr".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let salons = json!({"teams": [{"id": "e", "name": "Équipe"}, {"id": "f", "name": "Autre"}], "channels": [
            {"id": "!c", "name": "salon", "kind": "team", "teamIds": ["e"], "order": 0},
            {"id": "!v", "name": "voisin", "kind": "team", "teamIds": ["e"], "order": 1},
            {"id": "!w", "name": "ailleurs", "kind": "team", "teamIds": ["f"], "order": 2},
            {"id": "!i", "name": "en attente", "kind": "team", "teamIds": ["e"], "invited": true, "order": 3},
            {"id": "!ancien", "name": "Zoé Martin", "kind": "dm", "peer": "@zoe:exemple.fr", "order": 9},
            {"id": "!recent", "name": "Yanis Martin", "kind": "dm", "peer": "@yanis:exemple.fr", "order": 4},
            {"id": "!ignore", "name": "Ignoré Martin", "kind": "dm", "peer": "@ignore:exemple.fr", "order": 5},
        ]});
        appli.recevoir("rooms", &salons.to_string());
        appli.canal = Some("!c".into());
        let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            touche(&mut appli, KeyCode::Char('i')),
            Some(Action::Suite(vec![
                Action::LireLesMembres("!c".into()),
                Action::LireLesConnues { directs: ids(&["!ancien", "!recent", "!ignore"]), equipe: ids(&["!c", "!v"]) },
            ]))
        );
        appli
    }

    fn droits(appli: &mut Appli, inviter: bool, externes: bool) {
        let membres = json!([
            {"userId": "@agent:exemple.fr", "name": "Agent", "role": "admin"},
            {"userId": "@bea:exemple.fr", "name": "Béa Martin", "role": "member"},
            {"userId": "@carl:exemple.fr", "name": "Carl Martin", "role": "member", "invited": true},
        ]);
        let recus = json!({"roomId": "!c", "members": membres, "canInvite": inviter, "externalAllowed": externes});
        appli.recevoir(MEMBRES, &recus.to_string());
    }

    fn connues(appli: &mut Appli) {
        let recues = json!({
            "directs": [personne("zoe", "Zoé Martin"), personne("yanis", "Yanis Martin")],
            "equipe": [
                personne("zoe", "Zoé Martin"), personne("carl", "Carl Martin"), personne("ext", "Éric Martin"),
                personne("bea", "Béa Martin"), personne("ignore", "Ignoré Martin"), personne("dan", "Dan Durand"),
            ],
            "ignorees": ["@ignore:exemple.fr"],
        });
        appli.recevoir(CONNUES, &recues.to_string());
    }

    fn noms(appli: &Appli) -> Vec<String> {
        let (connues, reste) = appli.inviter.as_ref().unwrap().proposees();
        connues.into_iter().chain(reste).map(|p| p.name).collect()
    }

    #[test]
    fn les_personnes_connues_d_abord() {
        let mut appli = ouverte();
        connues(&mut appli);
        assert!(noms(&appli).is_empty(), "rien avant de savoir qui est déjà là");
        droits(&mut appli, true, false);
        // Les conversations privées par date, puis l'équipe par nom ; ni les
        // membres, ni les invités, ni l'externe d'un canal fermé.
        assert_eq!(noms(&appli), ["Yanis Martin", "Zoé Martin", "Dan Durand"]);
        assert!(ecran(&appli).contains("Personnes que vous connaissez"));

        // Un nom tapé montre aussi ceux qu'on ne peut pas inviter, et dit pourquoi.
        taper(&mut appli, "mar");
        assert_eq!(noms(&appli), ["Yanis Martin", "Zoé Martin", "Béa Martin", "Carl Martin", "Éric Martin"]);
        let vu = ecran(&appli);
        for texte in ["déjà membre", "déjà invité", "externe · canal fermé aux externes"] {
            assert!(vu.contains(texte), "{texte} : {vu}");
        }
        for _ in 0..2 {
            touche(&mut appli, KeyCode::Down);
        }
        assert_eq!(touche(&mut appli, KeyCode::Enter), None);
        assert!(ecran(&appli).contains("Béa Martin : déjà membre."));

        // L'annuaire vient dessous, sans répéter personne ; le choix ne bouge pas.
        assert_eq!(touche(&mut appli, KeyCode::Tab), Some(Action::ChercherAInviter("mar".into())));
        assert!(ecran(&appli).contains("Recherche dans l’annuaire…"));
        let trouvees =
            json!({"texte": "mar", "personnes": [personne("marc", "Marc Petit"), personne("zoe", "Zoé Martin")]});
        appli.recevoir(ANNUAIRE, &trouvees.to_string());
        assert_eq!(noms(&appli)[4..], ["Éric Martin", "Marc Petit"]);
        assert_eq!(appli.inviter.as_ref().unwrap().choisi, 2);
        assert_eq!(touche(&mut appli, KeyCode::Tab), None, "déjà cherché");
        for _ in 0..9 {
            touche(&mut appli, KeyCode::Down);
        }
        let vu = ecran(&appli);
        assert!(vu.contains("Annuaire Tchap") && vu.contains("› Marc Petit"), "{vu}");
        // La réponse à un autre texte ne se montre pas.
        taper(&mut appli, "t");
        assert!(!noms(&appli).contains(&"Marc Petit".to_owned()));
    }

    #[test]
    fn une_invitation_se_confirme() {
        let mut appli = ouverte();
        droits(&mut appli, true, false);
        connues(&mut appli);
        touche(&mut appli, KeyCode::Down);
        touche(&mut appli, KeyCode::Enter);
        let vu = ecran(&appli);
        for texte in ["Inviter Zoé Martin", "@zoe:exemple.fr", "dans « salon » ?", "o : inviter"] {
            assert!(vu.contains(texte), "{texte} : {vu}");
        }
        // Toute autre touche annule, et la fenêtre reste.
        assert_eq!(touche(&mut appli, KeyCode::Enter), None);
        assert!(ecran(&appli).contains("› Zoé Martin"));
        touche(&mut appli, KeyCode::Enter);
        // Un texte collé ne répond pas à la question.
        assert_eq!(appli.coller("o"), None);
        let zoe: Personne = serde_json::from_value(personne("zoe", "Zoé Martin")).unwrap();
        let demande = Action::Inviter { room_id: "!c".into(), personne: zoe.clone() };
        assert_eq!(touche(&mut appli, KeyCode::Char('o')), Some(demande.clone()));
        assert!(ecran(&appli).contains("invitation en cours…"));
        assert_eq!(touche(&mut appli, KeyCode::Enter), None);
        assert!(appli.inviter.as_ref().unwrap().confirme.is_none(), "pas deux fois la même");

        // Refusée : la raison se lit, et l'on peut recommencer.
        let refus = json!({"roomId": "!c", "personne": zoe, "erreur": "Tchap a refusé l'invitation"});
        assert_eq!(appli.recevoir(INVITE, &refus.to_string()), None);
        let vu = ecran(&appli);
        assert!(vu.contains("Zoé Martin n’est pas invité : Tchap a refusé l'invitation"), "{vu}");
        assert!(vu.contains("refusée : "), "{vu}");
        touche(&mut appli, KeyCode::Enter);
        assert_eq!(touche(&mut appli, KeyCode::Char('o')), Some(demande));
        let partie = json!({"roomId": "!c", "personne": zoe, "erreur": null});
        assert_eq!(appli.recevoir(INVITE, &partie.to_string()), Some(Action::LireLesMembres("!c".into())));
        let vu = ecran(&appli);
        assert!(vu.contains("Invitation envoyée à Zoé Martin.") && vu.contains("invitation envoyée"), "{vu}");
        touche(&mut appli, KeyCode::Esc);
        assert!(appli.inviter.is_none());
    }

    #[test]
    fn par_e_mail_ou_sans_droit() {
        let mut appli = ouverte();
        connues(&mut appli);
        droits(&mut appli, true, false);
        appli.coller(" agent@exemple.fr\n");
        assert!(ecran(&appli).contains("Aucune personne connue de ce nom."));
        assert_eq!(touche(&mut appli, KeyCode::Enter), Some(Action::ChercherAInviter("agent@exemple.fr".into())));
        appli.recevoir(ANNUAIRE, r#"{"texte": "agent@exemple.fr", "personnes": null}"#);
        assert!(ecran(&appli).contains("La recherche dans l’annuaire a échoué."));
        assert!(touche(&mut appli, KeyCode::Tab).is_some(), "on peut réessayer");
        let adresse = json!({"userId": null, "name": "agent@exemple.fr", "email": "agent@exemple.fr"});
        let trouvee = json!({"texte": "agent@exemple.fr", "personnes": [adresse]});
        appli.recevoir(ANNUAIRE, &trouvee.to_string());
        assert!(ecran(&appli).contains("pas de compte Tchap, invitation par e-mail"));
        touche(&mut appli, KeyCode::Enter);
        assert!(ecran(&appli).contains("l’invitation part par e-mail"));
        let Some(Action::Inviter { personne, .. }) = touche(&mut appli, KeyCode::Char('o')) else { panic!("invitée") };
        assert_eq!((personne.user_id, personne.email.as_deref()), (None, Some("agent@exemple.fr")));

        // Sans le droit d'inviter : c'est écrit, et rien ne part.
        let mut appli = ouverte();
        connues(&mut appli);
        droits(&mut appli, false, true);
        assert!(noms(&appli).is_empty());
        taper(&mut appli, "zoe");
        assert_eq!(touche(&mut appli, KeyCode::Enter), None);
        assert!(appli.inviter.as_ref().unwrap().confirme.is_none());
        assert!(ecran(&appli).contains("Seuls les modérateurs et les administrateurs"));

        // Une conversation privée reste à deux.
        touche(&mut appli, KeyCode::Esc);
        appli.canal = Some("!recent".into());
        assert_eq!(touche(&mut appli, KeyCode::Char('i')), None);
        assert!(appli.inviter.is_none() && ecran(&appli).contains("reste à deux"));
    }

    #[test]
    fn depuis_les_membres() {
        let mut appli = ouverte();
        touche(&mut appli, KeyCode::Esc);
        touche(&mut appli, KeyCode::Char('l'));
        droits(&mut appli, true, false);
        assert!(ecran(&appli).contains("Tab : inviter quelqu’un"));
        assert!(matches!(touche(&mut appli, KeyCode::Tab), Some(Action::Suite(_))));
        assert!(appli.membres.is_none() && appli.inviter.is_some());
    }
}
