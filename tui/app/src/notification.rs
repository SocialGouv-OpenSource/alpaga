//! Une mention se montre dans une notification du système (#1888) : qui écrit,
//! et dans quel canal, jamais le texte du message.
//!
//! Le terminal l'affiche lui-même, à la séquence OSC 9. Elle ne part qu'aux
//! terminaux dont la documentation la décrit : ailleurs, elle pourrait laisser
//! une trace à l'écran, ou vouloir dire autre chose.

use alpaga_moteur::model::NotifyMode;

use crate::{
    etat::{Appli, Resultat},
    vue::commande_de_sens,
};

/// De quoi couvrir un nom et un canal ; au-delà, le système coupe de toute façon.
const LONGUEUR: usize = 200;

/// Ce terminal affiche-t-il une notification ? D'après les variables qu'il pose.
pub fn prise_en_charge(variable: impl Fn(&str) -> Option<String>) -> bool {
    // tmux et screen gardent la séquence pour eux.
    if ["TMUX", "STY"].iter().any(|nom| variable(nom).is_some()) {
        return false;
    }
    let vaut = |nom: &str, connus: &[&str]| variable(nom).is_some_and(|v| connus.contains(&v.as_str()));
    // `TERM` et `LC_TERMINAL` passent souvent à travers SSH, `TERM_PROGRAM` non.
    vaut("TERM_PROGRAM", &["iTerm.app", "WezTerm", "ghostty"])
        || vaut("LC_TERMINAL", &["iTerm2"])
        || vaut("TERM", &["xterm-ghostty", "xterm-kitty", "wezterm", "foot", "foot-extra"])
}

/// La séquence. Le nom vient d'un autre compte : sans ses caractères de
/// contrôle, il ne peut ni la fermer, ni en ouvrir une autre ; sans commande de
/// sens d'écriture, il ne brouille pas l'ordre des mots. Le début fixe évite aussi « 4;… », qui règle une barre de progression.
pub fn sequence(texte: &str) -> String {
    let texte: String = texte.chars().filter(|c| !c.is_control() && !commande_de_sens(*c)).take(LONGUEUR).collect();
    format!("\x1b]9;Alpaga : {texte}\x07")
}

impl Appli {
    /// Un canal en sourdine ne prévient pas, même d'une mention.
    pub(crate) fn en_sourdine(&self, room_id: &str) -> bool {
        self.salons.canal(room_id).is_some_and(|c| c.notify == Some(NotifyMode::Mute))
    }

    /// Ce que dit la notification de ces mentions, la plus récente d'abord.
    pub(crate) fn notification(&self, mentions: &[&Resultat]) -> Option<String> {
        let derniere = mentions.iter().max_by_key(|m| m.ts)?;
        let lieu = match self.salons.canal(&derniere.room_id) {
            Some(canal) if canal.direct() => ", en message direct".to_owned(),
            Some(canal) => format!(" dans « {} »", canal.name),
            None => String::new(),
        };
        let autres = match mentions.len() - 1 {
            0 => String::new(),
            1 => ", et une autre".to_owned(),
            n => format!(", et {n} autres"),
        };
        Some(format!("mention de {}{lieu}{autres}", derniere.sender_name))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::etat::MENTIONS;

    fn avec(variables: &[(&str, &str)]) -> bool {
        prise_en_charge(|nom| variables.iter().find(|(n, _)| *n == nom).map(|(_, v)| (*v).to_owned()))
    }

    #[test]
    fn terminaux() {
        assert!(avec(&[("TERM_PROGRAM", "iTerm.app"), ("TERM", "xterm-256color")]));
        assert!(avec(&[("LC_TERMINAL", "iTerm2"), ("TERM", "xterm-256color")]), "iTerm2 à travers SSH");
        assert!(avec(&[("TERM", "xterm-kitty")]));
        assert!(avec(&[("TERM", "foot")]));
        assert!(!avec(&[("TERM_PROGRAM", "Apple_Terminal"), ("TERM", "xterm-256color")]));
        assert!(!avec(&[("TERM", "xterm-256color")]), "inconnu : rien ne part");
        assert!(!avec(&[("TERM_PROGRAM", "ghostty"), ("TMUX", "/tmp/tmux")]));
        assert!(!avec(&[]));
    }

    /// Un nom piégé ne commande rien au terminal.
    #[test]
    fn un_nom_ne_sort_pas_de_la_sequence() {
        let vu = sequence("mention de Ca\x07mi\x1b]52;c;eA==\x1b\\lle\u{9c}\n");
        assert_eq!(vu, "\x1b]9;Alpaga : mention de Cami]52;c;eA==\\lle\x07");
        assert_eq!(sequence("Ca\u{202e}mille dans « \u{2066}x »"), "\x1b]9;Alpaga : Camille dans « x »\x07");
        assert_eq!(sequence(&"é".repeat(500)).chars().filter(|c| *c == 'é').count(), LONGUEUR);
    }

    /// L'auteur et le canal, jamais le texte ; rien en « Ne pas déranger », en
    /// sourdine, ni pour ce qu'on a sous les yeux.
    #[test]
    fn a_une_mention() {
        let mut appli = Appli::new();
        appli.recevoir("session", r#"{"kind": "ready", "userId": "@agent:exemple.fr", "displayName": "Agent"}"#);
        let salons = json!({"channels": [
            {"id": "!s", "name": "Projet Atlas", "kind": "team"},
            {"id": "!d", "name": "Camille", "kind": "dm"},
            {"id": "!m", "name": "Bruit", "kind": "team", "notify": "mute"},
        ]});
        appli.recevoir("rooms", &salons.to_string());
        let demain = u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap() + 86_400_000;
        let mut heure = demain;
        let mut recevoir = |appli: &mut Appli, salons: &[&str]| {
            let liste: Vec<_> = salons
                .iter()
                .map(|s| {
                    heure += 1;
                    json!({"roomId": s, "senderName": "Camille", "body": "très secret", "ts": heure})
                })
                .collect();
            appli.recevoir(MENTIONS, &json!(liste).to_string());
            (appli.sonner(), appli.a_notifier.take())
        };
        assert_eq!(recevoir(&mut appli, &["!s"]), (true, Some("mention de Camille dans « Projet Atlas »".into())));
        assert_eq!(recevoir(&mut appli, &["!d"]), (true, Some("mention de Camille, en message direct".into())));
        let plusieurs = recevoir(&mut appli, &["!d", "!m", "!s"]);
        assert_eq!(plusieurs, (true, Some("mention de Camille dans « Projet Atlas », et une autre".into())));
        assert_eq!(recevoir(&mut appli, &["!m"]), (false, None), "en sourdine");
        appli.silence = true;
        assert_eq!(recevoir(&mut appli, &["!s"]), (false, None), "ne pas déranger");
        appli.silence = false;
        appli.montrer("!s".into());
        appli.ouvrir_canal();
        appli.au_premier_plan = true;
        assert_eq!(recevoir(&mut appli, &["!s"]), (false, None), "sous les yeux");
    }
}
