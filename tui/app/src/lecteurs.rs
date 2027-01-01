//! Qui a lu un message (#1430), comme les avatars du bureau (`Readers`) :
//! chacun figure sur le dernier message qu'il a lu. Les noms se placent sur la
//! ligne de l'auteur, pour que la conversation ne bouge pas à chaque lecture ;
//! le message choisi les donne tous.

use ratatui::text::Line;
use serde::Deserialize;

use crate::messages::{Message, couper};

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Lecteur {
    pub name: String,
}

/// Les noms donnés sur la ligne de l'auteur ; les autres sont comptés.
const NOMMES: usize = 3;

/// Les lecteurs en peu de place, et s'il a fallu en taire.
pub(crate) struct LuPar {
    pub(crate) texte: String,
    pub(crate) abrege: bool,
}

/// « Camille, Dominique et Sacha ».
fn enumerer(noms: &[String]) -> String {
    match noms {
        [debut @ .., dernier] if !debut.is_empty() => format!("{} et {dernier}", debut.join(", ")),
        _ => noms.concat(),
    }
}

impl Message {
    fn noms_des_lecteurs(&self) -> Vec<String> {
        self.readers.iter().map(|l| l.name.clone()).collect()
    }

    /// Les lecteurs en `place` colonnes : « lu par Camille et Sacha », « lu par
    /// Camille +4 », ou leur nombre si aucun nom ne tient.
    pub(crate) fn lu_par(&self, place: usize) -> Option<LuPar> {
        let total = self.readers_count;
        if total == 0 {
            return None;
        }
        let noms = self.noms_des_lecteurs();
        let nommes = (1..=noms.len().min(NOMMES)).rev().map(|n| match total.saturating_sub(n) {
            0 => LuPar { texte: format!("lu par {}", enumerer(&noms[..n])), abrege: false },
            autres => LuPar { texte: format!("lu par {} +{autres}", noms[..n].join(", ")), abrege: true },
        });
        let nombre = LuPar { texte: format!("lu par {total}"), abrege: true };
        Some(nommes.into_iter().find(|lu| Line::from(lu.texte.as_str()).width() <= place).unwrap_or(nombre))
    }

    /// Tous les lecteurs, sur `largeur` colonnes. Le moteur en nomme douze au
    /// plus et compte les autres.
    pub(crate) fn tous_les_lecteurs(&self, largeur: usize) -> Vec<String> {
        let mut noms = self.noms_des_lecteurs();
        match self.readers_count.saturating_sub(noms.len()) {
            0 => {}
            1 => noms.push("1 autre personne".into()),
            n => noms.push(format!("{n} autres personnes")),
        }
        couper(&format!("Lu par {}", enumerer(&noms)), largeur)
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::json;

    use super::*;
    use crate::etat::{Appli, Session, Vue, Zone};

    fn lu(noms: &[&str], total: usize) -> Message {
        let readers = noms.iter().map(|n| Lecteur { name: (*n).into() }).collect();
        Message { readers, readers_count: total, ..Default::default() }
    }

    #[test]
    fn autant_de_noms_que_la_place_le_permet() {
        let texte = |m: Message, place| m.lu_par(place).map(|l| l.texte);
        assert_eq!(texte(lu(&[], 0), 80), None);
        assert_eq!(texte(lu(&["Camille"], 1), 80).as_deref(), Some("lu par Camille"));
        let trois = lu(&["Camille", "Dominique", "Sacha"], 3);
        let vu = |place| texte(trois.clone(), place).unwrap();
        assert_eq!(vu(80), "lu par Camille, Dominique et Sacha");
        assert_eq!(vu(33), "lu par Camille, Dominique +1");
        assert_eq!(vu(20), "lu par Camille +2");
        assert_eq!(vu(10), "lu par 3");
        assert_eq!(texte(lu(&["A", "B", "C", "D"], 6), 80).as_deref(), Some("lu par A, B, C +3"));
        assert_eq!(lu(&["A", "B"], 3).tous_les_lecteurs(80), ["Lu par A, B et 1 autre personne"]);
        assert_eq!(lu(&["A", "B"], 14).tous_les_lecteurs(80), ["Lu par A, B et 12 autres personnes"]);
    }

    /// À l'écran : les noms sur la ligne de l'auteur ; la liste entière sur le message
    /// choisi, seulement si l'en-tête l'abrège.
    #[test]
    fn lecteurs_a_l_ecran() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.canal_ouvert = Some(Vue::new("!s".into(), None));
        appli.zone = Zone::Canal;
        let message = |id: &str, noms: &[&str]| {
            let lecteurs: Vec<_> = noms.iter().map(|n| json!({ "userId": n, "name": n, "avatar": null })).collect();
            json!({ "id": id, "eventId": id, "sender": "@x:s", "senderName": "Agent", "own": true, "body": id,
                    "ts": 1u64, "kind": "text", "readers": lecteurs, "readersCount": noms.len() })
        };
        let items = [message("$un", &["Alix", "Camille", "Dominique", "Sacha", "Zoé"]), message("$deux", &["Lou"])];
        appli.recevoir("timeline", &json!({ "roomId": "!s", "threadRoot": null, "items": items }).to_string());
        let ecran = |appli: &Appli| -> String {
            let mut terminal = Terminal::new(TestBackend::new(110, 24)).unwrap();
            terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
            terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
        };
        let vu = ecran(&appli);
        assert!(vu.contains("lu par Alix, Camille, Dominique +2") && vu.contains("lu par Lou"), "{vu}");
        assert!(!vu.contains("Zoé"));
        appli.touche(KeyCode::Up.into());
        assert!(!ecran(&appli).contains("Lu par"), "l'en-tête dit déjà tout");
        appli.touche(KeyCode::Up.into());
        assert!(ecran(&appli).contains("Lu par Alix, Camille, Dominique, Sacha et Zoé"));
    }
}
