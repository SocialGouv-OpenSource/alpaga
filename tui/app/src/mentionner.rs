//! Mentionner quelqu'un (#1118) : « @ » dans la saisie propose les membres du
//! canal, comme sur le bureau (`src/lib/mentions.ts`, `Mentions.tsx`). La
//! personne choisie rejoint les personnes citées du texte ([`Citee`]), que le
//! moteur prévient à l'envoi. La même liste propose les emojis, après
//! deux-points (`deux_points.rs`).

use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Paragraph},
};

use crate::{
    canaux::plier,
    citations::Citee,
    deux_points,
    etat::{Action, Appli, Personne, Session},
    membres::Membre,
    reactions,
};

/// Personnes proposées au plus, comme sur le bureau.
const PERSONNES: usize = 5;
/// Emojis proposés au plus : au-delà, mieux vaut préciser le nom.
const EMOJIS: usize = 6;

/// La mention ou l'emoji qui se tape : son « @ » ou ses deux-points, ce qui suit, et le choix dans la liste.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposition {
    /// Place du « @ » ou des deux-points dans la saisie, en octets.
    pub debut: usize,
    pub texte: String,
    pub choisi: usize,
    /// Fermée par Échap : elle ne revient qu'avec une autre mention.
    pub fermee: bool,
    pub emoji: bool,
}

/// Les membres du dernier canal lu, et le droit d'y prévenir tout le monde.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mentionnables {
    pub room_id: String,
    /// Comme dans Element : les membres entrés et les personnes invitées.
    pub personnes: Vec<Membre>,
    pub tout_le_canal: bool,
}

/// Une ligne de la liste.
#[derive(Clone, Debug, PartialEq)]
pub enum Choix {
    Personne {
        user_id: String,
        nom: String,
    },
    /// `@room`, et le nombre de membres.
    ToutLeCanal(usize),
    Emoji {
        signe: &'static str,
        nom: &'static str,
    },
}

/// La mention en cours à la fin de ce texte, celui d'avant le curseur : un
/// « @ » en début de mot, et ce qui le suit. Une espace finale, plus de trois
/// mots ou une ponctuation y mettent fin.
fn en_cours(texte: &str) -> Option<(usize, &str)> {
    let debut = texte.rfind('@')?;
    if texte[..debut].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '@')) {
        return None;
    }
    let suite = &texte[debut + 1..];
    let permis = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '\u{a0}' | '.' | '_' | '\'' | '’' | '-');
    let fini = suite.starts_with(char::is_whitespace) || suite.ends_with(char::is_whitespace);
    let trop_long = suite.chars().count() > 60 || suite.split_whitespace().count() > 3;
    (!fini && !trop_long && suite.chars().all(permis)).then_some((debut, suite))
}

/// Les mots d'un nom, sans accents ni majuscules.
fn mots(texte: &str) -> Vec<String> {
    plier(texte).split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()).map(str::to_owned).collect()
}

/// Chaque mot tapé commence un mot différent du nom, dans n'importe quel
/// ordre : « mar lef » comme « lef mar » trouvent Marie Lefèvre.
fn repond(tapes: &[String], nom: &str) -> bool {
    let mut libres = mots(nom);
    let mut tapes: Vec<&String> = tapes.iter().collect();
    // Les plus longs d'abord : dans « m mar », « mar » choisit avant « m ».
    tapes.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
    tapes.iter().all(|tape| {
        let place = libres.iter().position(|mot| mot.starts_with(tape.as_str()));
        place.map(|i| libres.remove(i)).is_some()
    })
}

/// La personne dans son identifiant : `@camille.martin-agence.fr:serveur` →
/// `camille.martin`, sans le domaine que Tchap y ajoute.
fn dans_l_identifiant(user_id: &str) -> &str {
    let local = user_id.trim_start_matches('@').split(':').next().unwrap_or_default();
    match local.rsplit_once('-') {
        Some((personne, domaine)) if !personne.is_empty() && domaine.contains('.') => personne,
        _ => local,
    }
}

/// « Prénom Nom », sans le « [Organisation] » que Tchap ajoute au nom.
fn sans_organisation(nom: &str) -> &str {
    let nom = nom.trim();
    let court = nom.strip_suffix(']').and_then(|n| n.rsplit_once('[')).map_or(nom, |(court, _)| court.trim_end());
    if court.is_empty() { nom } else { court }
}

/// Le texte d'une mention : « @Prénom Nom ».
fn etiquette(nom: &str) -> String {
    format!("@{}", sans_organisation(nom))
}

/// Les personnes qui répondent au texte tapé, comme `filterPeople` du bureau :
/// d'abord celles dont le nom le contient ou commence par ses mots, puis celles
/// que l'organisation ou l'identifiant font trouver. L'ordre reçu est gardé
/// dans chaque groupe.
pub(crate) fn filtrer<'a>(personnes: &'a [Personne], texte: &str) -> Vec<&'a Personne> {
    let (texte, tapes) = (plier(texte.trim()), mots(texte));
    let mut par_le_nom = Vec::new();
    let mut par_le_reste = Vec::new();
    for personne in personnes {
        let court = sans_organisation(&personne.name);
        let id = personne.user_id.as_deref().unwrap_or_default();
        if plier(court).contains(&texte) || (!tapes.is_empty() && repond(&tapes, court)) {
            par_le_nom.push(personne);
        } else if (texte.starts_with('@') && id.to_lowercase().starts_with(&texte))
            || (!tapes.is_empty() && (repond(&tapes, &personne.name) || repond(&tapes, dans_l_identifiant(id))))
        {
            par_le_reste.push(personne);
        }
    }
    par_le_nom.append(&mut par_le_reste);
    par_le_nom
}

impl Appli {
    /// Après un geste : la mention ou l'emoji en cours suit la saisie, si elle a
    /// `change` au même endroit. Une nouvelle mention relit les membres du canal.
    pub(crate) fn suivre_la_mention(&mut self, change: bool, meme_saisie: bool) -> Option<Action> {
        if !meme_saisie {
            self.proposition = None;
        }
        if !meme_saisie || !change {
            return None;
        }
        // « /me » part sans mention : rien à proposer.
        let action = self.edition.is_none() && self.brouillon.trim_start().to_lowercase().starts_with("/me ");
        let tape = &self.brouillon[..self.curseur()];
        let code = deux_points::en_cours(tape);
        let emoji = code.is_some();
        let Some((debut, texte)) = code.or_else(|| en_cours(tape).filter(|_| !action)) else {
            self.proposition = None;
            return None;
        };
        let texte = texte.to_owned();
        if let Some(p) = self.proposition.as_mut().filter(|p| p.debut == debut && p.emoji == emoji) {
            p.choisi = 0;
            p.texte = texte;
            return None;
        }
        self.proposition = Some(Proposition { debut, texte, emoji, ..Default::default() });
        self.vue_active().filter(|_| !emoji).map(|vue| Action::LireLesMembres(vue.room_id.clone()))
    }

    /// Ce que la liste propose ; vide, elle n'est pas affichée. Ceux qui ont
    /// écrit le plus récemment d'abord, et eux seuls tant que les membres ne
    /// sont pas lus.
    pub fn propositions(&self) -> Vec<Choix> {
        let (Some(p), Some(vue)) = (self.proposition.as_ref().filter(|p| !p.fermee), self.vue_active()) else {
            return Vec::new();
        };
        if p.emoji {
            let trouves = reactions::trouver(&p.texte).into_iter().take(EMOJIS);
            return trouves.map(|e| Choix::Emoji { signe: e.signe, nom: e.nom }).collect();
        }
        let moi = match &self.session {
            Session::Ready { user_id, .. } => user_id.as_str(),
            _ => return Vec::new(),
        };
        let mut ont_ecrit: HashMap<&str, (u64, &str)> = HashMap::new();
        let vues = self.canal_ouvert.iter().chain(&self.fil_ouvert).filter(|v| v.room_id == vue.room_id);
        for m in vues.flat_map(|v| &v.timeline.items).filter(|m| !m.sender.is_empty() && m.kind != "membership") {
            let dernier = ont_ecrit.entry(&m.sender).or_insert((m.ts, &m.sender_name));
            if m.ts >= dernier.0 {
                *dernier = (m.ts, &m.sender_name);
            }
        }
        let lus = self.mentionnables.as_ref().filter(|m| m.room_id == vue.room_id);
        let personnes: Vec<(&str, &str, bool)> = match lus {
            Some(m) => m.personnes.iter().map(|m| (m.user_id.as_str(), m.name.as_str(), m.invited)).collect(),
            None => ont_ecrit.iter().map(|(id, (_, nom))| (*id, *nom, false)).collect(),
        };
        let tapes = mots(&p.texte);
        let mut trouvees: Vec<(&str, &str, bool)> = personnes
            .into_iter()
            .filter(|(id, nom, _)| *id != moi && (repond(&tapes, nom) || repond(&tapes, dans_l_identifiant(id))))
            .collect();
        let quand = |id: &str| ont_ecrit.get(id).map_or(0, |(ts, _)| *ts);
        // Les plus actifs d'abord, puis, comme dans Element, les membres entrés avant les invités.
        trouvees.sort_by_cached_key(|(id, nom, invite)| {
            (std::cmp::Reverse(quand(id)), *invite, plier(nom), (*id).to_owned())
        });
        let mut choix: Vec<Choix> = trouvees
            .into_iter()
            .take(PERSONNES)
            .map(|(id, nom, _)| Choix::Personne { user_id: id.to_owned(), nom: nom.to_owned() })
            .collect();
        // `@room` : dans un canal seulement, avec le droit de prévenir tout le monde.
        let canal = self.salons.canal(&vue.room_id);
        let direct = canal.is_some_and(|c| matches!(c.kind.as_str(), "dm" | "group"));
        let mots_du_canal = ["room", "channel", "all", "here", "tous", "tout", "canal"];
        let demande = match tapes.as_slice() {
            [] => true,
            [mot] => mots_du_canal.iter().any(|m| m.starts_with(mot.as_str())),
            _ => false,
        };
        // `@room` ne prévient que les membres entrés : un invité ne reçoit rien du canal avant d'y entrer.
        let entres = lus.map_or(0, |m| m.personnes.iter().filter(|m| !m.invited).count());
        if lus.is_some_and(|m| m.tout_le_canal) && entres > 2 && !direct && demande {
            choix.push(Choix::ToutLeCanal(entres));
        }
        choix
    }

    /// Les touches de la liste affichée ; faux si la touche n'est pas pour elle.
    pub(crate) fn touche_mention(&mut self, cle: KeyEvent) -> bool {
        let choix = self.propositions();
        let Some(p) = self.proposition.as_mut().filter(|_| !choix.is_empty()) else { return false };
        // La liste a pu raccourcir, une fois les membres lus.
        p.choisi = p.choisi.min(choix.len() - 1);
        match cle.code {
            KeyCode::Up => p.choisi = p.choisi.checked_sub(1).unwrap_or(choix.len() - 1),
            KeyCode::Down => p.choisi = (p.choisi + 1) % choix.len(),
            KeyCode::Esc => p.fermee = true,
            KeyCode::Enter | KeyCode::Tab => {
                let (debut, choisi) = (p.debut, choix[p.choisi].clone());
                self.inserer(debut, choisi);
            }
            _ => return false,
        }
        true
    }

    /// Remplace ce qui est tapé, de « @ » ou des deux-points au curseur, par le
    /// choix suivi d'une espace ; le curseur se place après elle.
    fn inserer(&mut self, debut: usize, choix: Choix) {
        let curseur = self.curseur().max(debut);
        let (user_id, nom) = match choix {
            Choix::Personne { user_id, nom } => (user_id, nom),
            Choix::ToutLeCanal(_) => {
                self.retirer(debut..curseur);
                self.ecrire_au_curseur("@room");
                return self.espacer();
            }
            Choix::Emoji { signe, .. } => {
                // Le curseur était au milieu du code : sa fin part aussi.
                self.retirer(debut..curseur + deux_points::fin_du_code(&self.brouillon[curseur..]));
                self.ecrire_au_curseur(signe);
                return self.espacer();
            }
        };
        self.retirer(debut..curseur);
        let citee = Citee { label: etiquette(&nom), user_id };
        self.ecrire_au_curseur(&citee.label);
        self.espacer();
        let citees = match self.edition.as_mut() {
            Some(edition) => {
                edition.mention_ajoutee |= !edition.citees.contains(&citee);
                &mut edition.citees
            }
            None => &mut self.citees,
        };
        // Deux personnes du même nom : la dernière choisie l'emporte.
        citees.retain(|c| c.label != citee.label);
        citees.push(citee);
    }

    /// Une espace après une mention, sauf s'il y en a déjà une : le curseur la passe.
    fn espacer(&mut self) {
        let curseur = self.curseur();
        if self.brouillon[curseur..].starts_with(' ') {
            self.placer_le_curseur(curseur + 1);
        } else {
            self.ecrire_au_curseur(" ");
        }
    }
}

/// La liste, juste au-dessus de la saisie : sur le bas de `zone`, les messages.
pub(crate) fn dessiner(frame: &mut Frame, zone: Rect, appli: &Appli) {
    let choix = appli.propositions();
    let Some(p) = appli.proposition.as_ref().filter(|_| !choix.is_empty()) else { return };
    let choisi = p.choisi.min(choix.len() - 1);
    let lignes: Vec<Line<'static>> = choix
        .iter()
        .enumerate()
        .map(|(i, choix)| {
            let (nom, detail) = match choix {
                Choix::Personne { user_id, nom } => (nom.clone(), user_id.clone()),
                Choix::ToutLeCanal(membres) => ("@room".to_owned(), format!("prévenir les {membres} membres du canal")),
                Choix::Emoji { signe, nom } => ((*signe).to_owned(), (*nom).to_owned()),
            };
            let nom = Span::raw(format!("{} {nom}", if i == choisi { "›" } else { " " }));
            let ligne = Line::from(vec![nom, Span::raw(format!("  {detail}")).dim()]);
            if i == choisi { ligne.reversed() } else { ligne }
        })
        .collect();
    let hauteur = u16::try_from(lignes.len() + 1).unwrap_or(u16::MAX).min(zone.height);
    let place = Rect { y: zone.bottom() - hauteur, height: hauteur, ..zone };
    // Trop peu de place : le choix reste visible.
    let depart = (choisi + 2).saturating_sub(usize::from(hauteur));
    let lignes: Vec<Line<'static>> = lignes.into_iter().skip(depart).collect();
    frame.render_widget(Clear, place);
    let cadre = Block::default().borders(Borders::TOP).title(if p.emoji { " Emoji " } else { " Mentionner " });
    frame.render_widget(Paragraph::new(Text::from(lignes)).block(cadre), place);
}

#[cfg(test)]
mod tests {
    use alpaga_moteur::model;
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::{
        etat::{BROUILLON, Brouillon},
        membres::MEMBRES,
    };

    fn ouvert(kind: &str) -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({"channels": [{"id": "!s", "name": "salon", "kind": kind}]});
        appli.recevoir("rooms", &rooms.to_string());
        appli.touche(KeyCode::Enter.into());
        appli
    }

    fn taper(appli: &mut Appli, texte: &str) -> Vec<Action> {
        texte.chars().filter_map(|c| appli.touche(KeyCode::Char(c).into())).collect()
    }

    /// Les membres, tels que le moteur les écrit.
    fn membres(tout_le_canal: bool) -> String {
        let membre = |id: &str, name: &str, invited| model::Member {
            user_id: id.into(),
            name: name.into(),
            avatar: None,
            role: "member",
            invited,
            external: false,
            can_change_role: false,
            can_remove: false,
        };
        let members = vec![
            membre("@agent:serveur", "Agent", false),
            membre("@marie.lefevre-agence.fr:serveur", "Marie Lefèvre [Agence]", false),
            membre("@martin:serveur", "Alix Martin", false),
            membre("@marc:serveur", "Marc Invité", true),
        ];
        serde_json::json!({"roomId": "!s", "members": members, "canMentionRoom": tout_le_canal}).to_string()
    }

    fn noms(appli: &Appli) -> Vec<String> {
        let nom = |c| match c {
            Choix::Personne { nom, .. } => nom,
            Choix::ToutLeCanal(n) => format!("@room {n}"),
            Choix::Emoji { signe, .. } => signe.to_owned(),
        };
        appli.propositions().into_iter().map(nom).collect()
    }

    #[test]
    fn mention_en_cours_a_la_fin_de_la_saisie() {
        assert_eq!(en_cours("Bonjour @mar lef"), Some((8, "mar lef")));
        assert_eq!(en_cours("(@"), Some((1, "")));
        for texte in ["", "bonjour", "moi@exemple", "@@x", "@ mar", "@Marie ", "@Marie Dupont ?", "@a b c d", "@a\nb"] {
            assert_eq!(en_cours(texte), None, "{texte:?}");
        }
    }

    #[test]
    fn noms_trouves() {
        let repond = |tapes: &str, nom: &str| repond(&mots(tapes), nom);
        assert!(repond("mar lef", "Marie Lefèvre") && repond("LEF m", "Marie Lefèvre") && repond("", "Marie"));
        assert!(repond("m mar", "Martin Moreau"), "« mar » prend Martin");
        assert!(!repond("arie", "Marie") && !repond("mar mar", "Marie Lefèvre"));
        assert_eq!(dans_l_identifiant("@marie.lefevre-agence.fr:serveur"), "marie.lefevre");
        assert_eq!(dans_l_identifiant("@jean-luc:serveur"), "jean-luc");
        assert_eq!(etiquette("Marie Lefèvre [Agence]"), "@Marie Lefèvre");
        assert_eq!(etiquette("[Agence]"), "@[Agence]");
    }

    #[test]
    fn mention_choisie_puis_envoyee() {
        let mut appli = ouvert("team");
        let lire = Action::LireLesMembres("!s".into());
        assert_eq!(taper(&mut appli, "Bonjour @"), [lire], "une seule lecture");
        assert!(noms(&appli).is_empty(), "membres pas encore lus, personne n’a écrit");
        appli.recevoir(MEMBRES, &membres(true));
        assert!(appli.membres.is_none(), "la fenêtre des membres reste fermée");
        // Pas soi. La personne invitée vient après les membres entrés, et « @room » ne la compte pas.
        assert_eq!(noms(&appli), ["Alix Martin", "Marie Lefèvre [Agence]", "Marc Invité", "@room 3"]);
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, &appli)).unwrap();
        let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        for attendu in ["› Alix Martin  @martin:serveur", "prévenir les 3 membres", "Échap : fermer la liste"] {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }

        // « m » trouve les trois noms ; ↓ et Entrée choisissent, sans envoyer.
        taper(&mut appli, "m");
        assert_eq!(noms(&appli), ["Alix Martin", "Marie Lefèvre [Agence]", "Marc Invité"]);
        appli.touche(KeyCode::Down.into());
        assert_eq!(appli.touche(KeyCode::Enter.into()), None);
        assert_eq!(appli.brouillon, "Bonjour @Marie Lefèvre ");
        assert!(appli.propositions().is_empty());
        taper(&mut appli, "tu relis ?");
        let marie = Citee { label: "@Marie Lefèvre".into(), user_id: "@marie.lefevre-agence.fr:serveur".into() };
        let envoi = Action::Envoyer {
            room_id: "!s".into(),
            thread_root: None,
            texte: "Bonjour @Marie Lefèvre tu relis ?".into(),
            citees: vec![marie],
        };
        assert_eq!(appli.touche(KeyCode::Enter.into()), Some(envoi));
        assert!(appli.citees.is_empty());

        // Échap ferme la liste, pas le canal ; Entrée envoie alors le texte tel quel.
        taper(&mut appli, "@mar");
        assert_eq!(appli.touche(KeyCode::Esc.into()), None);
        assert!(appli.propositions().is_empty() && appli.canal_ouvert.is_some());
        taper(&mut appli, "t");
        assert!(appli.propositions().is_empty(), "fermée jusqu’à la mention suivante");
        assert!(
            matches!(appli.touche(KeyCode::Enter.into()), Some(Action::Envoyer { citees, .. }) if citees.is_empty())
        );

        // « /me » ne prévient personne : rien n'est proposé.
        assert_eq!(taper(&mut appli, "/me salue @mar"), []);
        assert!(appli.propositions().is_empty());
    }

    #[test]
    fn tout_le_canal_seulement_avec_le_droit() {
        for (kind, droit, attendu) in [("team", true, true), ("team", false, false), ("group", true, false)] {
            let mut appli = ouvert(kind);
            taper(&mut appli, "@roo");
            appli.recevoir(MEMBRES, &membres(droit));
            assert_eq!(!noms(&appli).is_empty(), attendu, "{kind}, droit : {droit}");
            if attendu {
                appli.touche(KeyCode::Tab.into());
                assert_eq!(appli.brouillon, "@room ");
            }
        }
    }

    /// Sans les membres (lecture en cours ou en échec), ceux qui ont écrit.
    #[test]
    fn ceux_qui_ont_ecrit() {
        let mut appli = ouvert("team");
        let message = |id: &str, nom: &str, ts: u64| serde_json::json!({"id": format!("{id}{ts}"), "sender": id, "senderName": nom, "ts": ts, "kind": "text", "body": "x"});
        let items = [message("@a:s", "Alix", 1), message("@b:s", "Bao", 2), message("@agent:serveur", "Agent", 3)];
        appli.recevoir("timeline", &serde_json::json!({"roomId": "!s", "items": items}).to_string());
        taper(&mut appli, "@");
        assert_eq!(noms(&appli), ["Bao", "Alix"], "le plus récent d’abord");
        appli.recevoir(MEMBRES, r#"{"roomId": "!s", "members": null}"#);
        assert_eq!(noms(&appli), ["Bao", "Alix"]);
    }

    /// Le brouillon garde ses mentions, au retour dans le canal et d'un
    /// lancement à l'autre ; une modification aussi, même si seul le choix change.
    #[test]
    fn mentions_du_brouillon_et_d_une_modification() {
        let mut appli = ouvert("team");
        appli.recevoir(MEMBRES, &membres(false));
        taper(&mut appli, "@alix");
        appli.touche(KeyCode::Tab.into());
        let alix = Citee { label: "@Alix Martin".into(), user_id: "@martin:serveur".into() };
        let Some(Action::Suite(suite)) = appli.touche(KeyCode::Esc.into()) else { panic!("brouillon à garder") };
        let Action::GarderBrouillon(garde) = &suite[0] else { panic!("{suite:?}") };
        assert_eq!(garde.citees, std::slice::from_ref(&alix));
        assert!(appli.citees.is_empty());
        appli.touche(KeyCode::Enter.into());
        assert_eq!((appli.brouillon.as_str(), appli.citees.as_slice()), ("@Alix Martin ", &[alix.clone()][..]));
        assert!(appli.propositions().is_empty(), "un brouillon rendu n’ouvre pas la liste");
        let mut autre = ouvert("team");
        autre.recevoir(BROUILLON, &serde_json::to_string::<Brouillon>(garde).unwrap());
        assert_eq!(autre.citees, std::slice::from_ref(&alix));

        // Un message parti sans mention : la choisir suffit à l'enregistrer.
        let mut appli = ouvert("team");
        let message =
            serde_json::json!({"id": "m", "eventId": "$m", "own": true, "kind": "text", "body": "@Alix Martin"});
        appli.recevoir("timeline", &serde_json::json!({"roomId": "!s", "items": [message]}).to_string());
        appli.recevoir(MEMBRES, &membres(false));
        appli.touche(KeyCode::Up.into());
        appli.touche(KeyCode::Char('e').into());
        assert!(appli.propositions().is_empty(), "« e » n’ouvre pas la liste");
        appli.touche(KeyCode::Backspace.into());
        appli.touche(KeyCode::Tab.into());
        let Some(Action::Modifier { edition, texte }) = appli.touche(KeyCode::Enter.into()) else { panic!() };
        assert_eq!((texte.as_str(), edition.citees), ("@Alix Martin", vec![alix]));
    }
}
