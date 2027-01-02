//! Réagir avec n'importe quel emoji (#1889) : « + » sur le message choisi. Les
//! réactions déjà posées d'abord, pour s'y joindre ou retirer la sienne, puis une
//! recherche par nom en français. Même liste et même ordre que le sélecteur du
//! bureau (`src/lib/emoji.ts`).

use std::sync::LazyLock;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    style::Stylize,
    text::{Line, Span},
};

use crate::{
    canaux::plier,
    etat::{Action, Aller, Appli, REACTIONS},
    messages::{Message, Reaction},
    vue::{extrait, fenetre, groupes},
};

/// Un emoji de `emojis.txt`.
pub(crate) struct Emoji {
    pub(crate) signe: &'static str,
    pub(crate) nom: &'static str,
    version: f32,
    /// Les mots du nom, pliés.
    mots: Vec<String>,
    /// Mots-clés, pliés.
    cles: Vec<String>,
    /// Codes à la Mattermost (« +1 »), en minuscules.
    codes: Vec<&'static str>,
}

/// Lus à la première ouverture du choix.
static EMOJIS: LazyLock<Vec<Emoji>> = LazyLock::new(|| {
    let lignes = include_str!("emojis.txt").lines().filter(|ligne| !ligne.starts_with("# ") && *ligne != "#");
    lignes
        .filter_map(|ligne| {
            let mut champs = ligne.split('\t');
            let (signe, nom) = (champs.next()?, champs.next()?);
            let version = champs.next()?.parse().ok()?;
            let nom_plie = plier(nom);
            let mots = nom_plie.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty());
            let cles = champs.next()?.split(' ').filter(|c| !c.is_empty()).map(plier).collect();
            let codes = champs.next()?.split(' ').filter(|c| !c.is_empty()).collect();
            Some(Emoji { signe, nom, version, mots: mots.map(str::to_owned).collect(), cles, codes })
        })
        .collect()
});

/// Les plus courants dans une messagerie : à égalité, ils passent devant
/// (`COMMON_EMOJI`, `src/lib/emoji.ts`).
const COURANTS: [&str; 20] = [
    "👍", "❤️", "😂", "🙂", "😀", "😊", "😉", "😅", "🎉", "🙏", "👏", "😢", "🔥", "✅", "👀", "💯", "🤔", "😍", "👋",
    "🚀",
];

/// Au-delà, mieux vaut préciser le nom.
const TROUVES: usize = 100;

impl Emoji {
    /// 3 au début du nom, 2 au début d'un autre de ses mots, 1 au début d'un mot-clé ou d'un code.
    fn points(&self, mot: &str) -> Option<u32> {
        match self.mots.iter().position(|m| m.starts_with(mot)) {
            Some(0) => Some(3),
            Some(_) => Some(2),
            None => {
                let cle = self.cles.iter().any(|c| c.starts_with(mot));
                (cle || self.codes.iter().any(|c| c.starts_with(mot))).then_some(1)
            }
        }
    }
}

/// ❤ et ❤️ sont la même réaction : le sélecteur de variante ne compte pas.
fn meme(a: &str, b: &str) -> bool {
    let sans_variante = |c: &char| *c != '\u{fe0f}';
    a.chars().filter(sans_variante).eq(b.chars().filter(sans_variante))
}

/// La réaction telle qu'elle est déjà sous le message : une autre variante en
/// ferait une seconde, à côté de la première.
pub(crate) fn telle_que_posee(posees: &[Reaction], cle: &str) -> String {
    posees.iter().find(|r| meme(&r.key, cle)).map_or(cle, |r| &r.key).to_owned()
}

/// Ce qui se lit d'une réaction : celle d'un autre peut être un long texte.
fn lisible(cle: &str) -> String {
    extrait(cle, 24)
}

/// Le choix d'une réaction, et le message qui la reçoit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChoixDeReaction {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub event_id: String,
    pub extrait: String,
    /// Celles du message à l'ouverture : une réaction qui arrive ne déplace pas
    /// la ligne choisie.
    pub posees: Vec<Reaction>,
    pub aller: Aller,
}

/// Une ligne du choix.
struct Proposition<'a> {
    cle: &'a str,
    nom: &'static str,
    posee: Option<&'a Reaction>,
}

impl ChoixDeReaction {
    /// Rien de tapé : les réactions du message, puis les six de tous les jours.
    /// Sinon les emojis trouvés, ceux du message d'abord.
    fn propositions(&self) -> Vec<Proposition<'_>> {
        let proposer = |cle: &'static str, nom| match self.posees.iter().find(|r| meme(&r.key, cle)) {
            Some(posee) => Proposition { cle: &posee.key, nom, posee: Some(posee) },
            None => Proposition { cle, nom, posee: None },
        };
        if self.aller.texte.trim().is_empty() {
            let nom = |cle: &str| EMOJIS.iter().find(|e| meme(e.signe, cle)).map_or("", |e| e.nom);
            // On ne se joint pas à un texte qui ne se lit pas en entier ; la sienne se retire.
            let posees = self.posees.iter().filter(|r| r.mine || lisible(&r.key) == r.key);
            let posees = posees.map(|r| Proposition { cle: &r.key, nom: nom(&r.key), posee: Some(r) });
            let autres = REACTIONS.iter().map(|cle| proposer(cle, nom(cle))).filter(|p| p.posee.is_none());
            return posees.chain(autres).collect();
        }
        let mut trouves: Vec<_> = trouver(&self.aller.texte).into_iter().map(|e| proposer(e.signe, e.nom)).collect();
        trouves.sort_by_key(|p| p.posee.is_none());
        trouves
    }
}

/// Les emojis dont chaque mot cherché commence un mot du nom, un mot-clé ou un
/// code, les meilleurs d'abord. Un emoji tapé ou collé se trouve lui-même.
pub(crate) fn trouver(texte: &str) -> Vec<&'static Emoji> {
    let texte = texte.trim();
    if let Some(emoji) = EMOJIS.iter().find(|e| meme(e.signe, texte)) {
        return vec![emoji];
    }
    // « :+1: » se cherche comme « +1 », et « l'œil » comme « l œil ».
    let plie = plier(texte);
    let coupe = |c: char| c.is_whitespace() || matches!(c, ':' | '\'' | '’');
    let mots: Vec<_> = plie.split(coupe).filter(|m| !m.is_empty()).collect();
    if mots.is_empty() {
        return Vec::new();
    }
    let mut trouves: Vec<_> =
        EMOJIS.iter().filter_map(|e| Some((mots.iter().map(|mot| e.points(mot)).sum::<Option<u32>>()?, e))).collect();
    let rang = |e: &Emoji| COURANTS.iter().position(|c| *c == e.signe).unwrap_or(COURANTS.len());
    // À égalité, les plus anciens, souvent les plus connus. Le tri garde l'ordre d'Unicode.
    trouves.sort_by(|(a, x), (b, y)| b.cmp(a).then(rang(x).cmp(&rang(y))).then(x.version.total_cmp(&y.version)));
    trouves.into_iter().take(TROUVES).map(|(_, e)| e).collect()
}

/// L'emoji de ce code, écrit en entier : « +1 », « thumbsup ».
pub(crate) fn du_code(code: &str) -> Option<&'static str> {
    let code = code.to_lowercase();
    EMOJIS.iter().find(|e| e.codes.contains(&code.as_str())).map(|e| e.signe)
}

impl Appli {
    /// « + » : avec quoi réagir au message choisi ?
    pub(crate) fn proposer_une_reaction(&mut self) {
        let Some((room_id, thread_root)) = self.lieu() else { return };
        let Some(message) = self.en_main().filter(|m| Message::gardable(m)) else { return };
        let Some(event_id) = message.event_id.clone() else { return };
        self.reaction = Some(ChoixDeReaction {
            extrait: format!("{} : {}", message.sender_name, extrait(&message.texte_lisible(false), 60)),
            posees: message.reactions.clone(),
            room_id,
            thread_root,
            event_id,
            aller: Aller::default(),
        });
    }

    /// Le nom se tape, ↑ ↓ choisissent, Entrée pose la réaction ou retire la sienne.
    pub(crate) fn touche_reaction(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let mut choix = self.reaction.take()?;
        let propositions = choix.propositions();
        match cle.code {
            KeyCode::Esc => return None,
            KeyCode::Enter => {
                if let Some(choisie) = propositions.get(choix.aller.choisi).map(|p| p.cle.to_owned()) {
                    let ChoixDeReaction { room_id, thread_root, event_id, .. } = choix;
                    return Some(Action::Reagir { room_id, thread_root, event_id, cle: choisie });
                }
            }
            _ => {
                let nombre = propositions.len();
                choix.aller.touche(cle, ctrl, nombre);
            }
        }
        self.reaction = Some(choix);
        None
    }
}

/// « 3 personnes, dont vous ».
fn par_qui(reaction: &Reaction) -> String {
    match (reaction.count, reaction.mine) {
        (0 | 1, true) => "vous".to_owned(),
        (n, mine) => {
            format!("{n} personne{}{}", if n > 1 { "s" } else { "" }, if mine { ", dont vous" } else { "" })
        }
    }
}

pub(crate) fn dessiner(frame: &mut Frame, choix: &ChoixDeReaction) {
    let mut lignes = vec![
        Line::from(choix.extrait.clone().dim()),
        Line::from(""),
        Line::from(vec![Span::raw("› "), Span::raw(choix.aller.texte.clone()), Span::raw("▏")]),
        Line::from(""),
    ];
    let propositions = choix.propositions();
    if propositions.is_empty() {
        lignes.push(Line::from("Aucun emoji ne porte ce nom.".dim()));
    }
    let choisi = choix.aller.choisi;
    for (i, p) in propositions.iter().enumerate().skip(choisi.saturating_sub(9)).take(10) {
        let debut = format!("{} {}", if i == choisi { "›" } else { " " }, lisible(p.cle));
        let mut ligne = Line::from(vec![Span::raw(debut), Span::raw(format!("  {}", p.nom))]);
        if let Some(posee) = p.posee {
            ligne.push_span(Span::raw(format!("  {}", par_qui(posee))).dim());
        }
        lignes.push(if i == choisi { ligne.reversed() } else { ligne });
    }
    let sienne = propositions.get(choisi).and_then(|p| p.posee).is_some_and(|r| r.mine);
    let entree = if sienne { "Entrée : retirer la vôtre" } else { "Entrée : réagir" };
    let consigne = Line::from(groupes(&[entree, "↑ ↓ : choisir", "Échap : fermer"]).dim());
    fenetre(frame, "Réagir : tapez un nom", lignes, consigne);
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    use super::*;
    use crate::etat::Session;

    /// Un canal ouvert, le dernier message choisi : « 🦄 » de deux autres, « ❤ »
    /// de l'agent, sans sélecteur de variante.
    fn choisi(kind: &str) -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let canal = json!({ "id": "!a", "teamIds": ["!e"], "name": "Accueil", "kind": "team" });
        appli.recevoir(
            "rooms",
            &json!({ "teams": [{ "id": "!e", "name": "Équipe" }], "channels": [canal] }).to_string(),
        );
        appli.canal = Some("!a".into());
        appli.touche(KeyCode::Enter.into());
        recevoir(&mut appli, kind, json!([{ "key": "🦄", "count": 2 }, { "key": "❤", "count": 1, "mine": true }]));
        appli.touche(KeyCode::Up.into());
        appli
    }

    fn recevoir(appli: &mut Appli, kind: &str, reactions: serde_json::Value) {
        let message = json!({
            "id": "m", "eventId": "$m", "sender": "@x:s", "senderName": "Dominique", "body": "Réunion à 14 h",
            "ts": 1u64, "kind": kind, "reactions": reactions,
        });
        appli.recevoir("timeline", &json!({ "roomId": "!a", "threadRoot": null, "items": [message] }).to_string());
    }

    fn taper(appli: &mut Appli, texte: &str) {
        for c in texte.chars() {
            assert_eq!(appli.touche(KeyCode::Char(c).into()), None);
        }
    }

    fn reagir(cle: &str) -> Option<Action> {
        Some(Action::Reagir { room_id: "!a".into(), thread_root: None, event_id: "$m".into(), cle: cle.into() })
    }

    fn proposees(appli: &Appli) -> Vec<String> {
        appli.reaction.as_ref().expect("choix fermé").propositions().iter().map(|p| p.cle.to_owned()).collect()
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(110, 30)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        // Les touches d'une consigne sont écrites avec des espaces insécables.
        vu.replace('\u{a0}', " ")
    }

    #[test]
    fn se_joindre_ou_retirer_la_sienne() {
        let mut appli = choisi("text");
        taper(&mut appli, "+");
        assert_eq!(proposees(&appli), ["🦄", "❤", "👍", "😂", "🎉", "👀", "✅"], "❤️ n'y est pas deux fois");
        let vu = ecran(&appli);
        assert!(vu.contains("Dominique : Réunion à 14 h") && vu.contains("licorne  2 personnes"), "{vu}");
        assert!(vu.contains("Entrée : réagir"));

        appli.touche(KeyCode::Down.into());
        // Une réaction arrive : la ligne choisie ne bouge pas.
        recevoir(&mut appli, "text", json!([{ "key": "🚀", "count": 1 }]));
        assert!(ecran(&appli).contains("Entrée : retirer la vôtre"));
        assert_eq!(appli.touche(KeyCode::Enter.into()), reagir("❤"));
        assert_eq!(appli.reaction, None);
        assert!(appli.brouillon.is_empty());
    }

    #[test]
    fn chercher_par_nom() {
        let mut appli = choisi("text");
        taper(&mut appli, "+pouce");
        assert_eq!(proposees(&appli)[0], "👍");
        assert_eq!(appli.touche(KeyCode::Enter.into()), reagir("👍"));

        // Accents et « œ » indifférents ; celle du message d'abord, telle qu'elle y est.
        taper(&mut appli, "+coeur");
        assert_eq!(proposees(&appli)[0], "❤");
        assert!(!proposees(&appli).contains(&"❤️".to_owned()));
        assert_eq!(appli.touche(KeyCode::Esc.into()), None);

        taper(&mut appli, "+introuvable");
        assert!(ecran(&appli).contains("Aucun emoji ne porte ce nom."));
        assert_eq!(appli.touche(KeyCode::Enter.into()), None);
        assert!(appli.reaction.is_some(), "rien à poser : le choix reste ouvert");
        appli.touche(KeyCode::Esc.into());

        // Un code, puis un emoji collé.
        taper(&mut appli, "+:+1:");
        assert_eq!(proposees(&appli)[0], "👍");
        appli.touche(KeyCode::Esc.into());
        taper(&mut appli, "+");
        appli.coller(" 🚀 ");
        assert_eq!(appli.touche(KeyCode::Enter.into()), reagir("🚀"));
    }

    /// Se joindre à une réaction, c'est l'envoyer : elle s'est lue en entier.
    #[test]
    fn une_reaction_trop_longue_ne_se_rejoint_pas() {
        let longue = "d'accord avec tout ce qui précède";
        let mut appli = choisi("text");
        recevoir(&mut appli, "text", json!([{ "key": longue, "count": 2 }, { "key": "vu", "count": 1 }]));
        taper(&mut appli, "+");
        assert_eq!(proposees(&appli)[..2], ["vu", "👍"]);
        appli.touche(KeyCode::Esc.into());
        recevoir(&mut appli, "text", json!([{ "key": longue, "count": 2, "mine": true }]));
        taper(&mut appli, "+");
        assert!(ecran(&appli).contains("Entrée : retirer la vôtre"));
        assert_eq!(appli.touche(KeyCode::Enter.into()), reagir(longue));
    }

    #[test]
    fn sans_message_a_qui_reagir() {
        let mut appli = choisi("redacted");
        assert!(!ecran(&appli).contains("+ : autre réaction"));
        taper(&mut appli, "+");
        assert_eq!((appli.brouillon.as_str(), &appli.reaction), ("+", &None));

        let mut appli = choisi("text");
        taper(&mut appli, "+");
        assert_eq!(appli.touche(KeyCode::Esc.into()), None);
        assert_eq!((&appli.reaction, appli.message_choisi().is_some()), (&None, true));
        // Sans message choisi, « + » s'écrit.
        appli.touche(KeyCode::Esc.into());
        taper(&mut appli, "+");
        assert_eq!((appli.brouillon.as_str(), &appli.reaction), ("+", &None));
    }

    /// « 2 » sur un message qui a déjà « ❤ » s'y joint, sans en poser une seconde.
    #[test]
    fn la_touche_rapide_reprend_la_variante_posee() {
        let mut appli = choisi("text");
        assert_eq!(appli.touche(KeyCode::Char('2').into()), reagir("❤"));
        assert_eq!(appli.touche(KeyCode::Char('1').into()), reagir("👍"));
    }

    #[test]
    fn la_liste_est_entiere() {
        let lignes = include_str!("emojis.txt").lines().filter(|l| l.contains('\t')).count();
        assert_eq!(EMOJIS.len(), lignes, "une ligne ne se lit pas");
        assert!(EMOJIS.iter().all(|e| !e.signe.is_empty() && !e.mots.is_empty()));
        for cle in REACTIONS.iter().chain(&COURANTS) {
            assert!(EMOJIS.iter().any(|e| e.signe == *cle), "{cle}");
        }
    }
}
