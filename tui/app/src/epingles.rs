//! Les messages épinglés d'un canal (#1602), comme « Messages épinglés » du
//! bureau (`PinsPanel`) : le moteur les envoie tant que le canal est ouvert, et
//! dit si l'on peut épingler. Rien n'y tient à la couleur, pour un lecteur
//! d'écran.

use std::collections::HashMap;

use chrono::Local;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
};
use serde::Deserialize;

use crate::{
    etat::{Action, Appli, Resultat, Vue},
    messages::{self, Message, couper, nom_visible, texte_visible},
    vue::{cadre, extrait, nom_du_canal, repliees},
};

/// L'événement du moteur : les épinglés d'un canal ouvert.
pub const EPINGLES: &str = "pins";
/// L'événement de la TUI : la réponse à [`Action::Epingler`].
pub const EPINGLE: &str = "tui:epingle";

/// Au-delà, le texte d'un épinglé est coupé : Entrée mène au message entier.
const EXTRAIT: usize = 300;

/// Les épinglés d'un canal, comme le moteur les écrit (`PinsUpdate`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Epingles {
    pub room_id: String,
    pub items: Vec<Message>,
    pub can_pin: bool,
}

/// La vue ouverte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VueEpingles {
    pub room_id: String,
    pub choisi: usize,
}

/// Ce que la TUI sait des épinglés, jusqu'à la déconnexion.
#[derive(Debug, Default)]
pub struct EpinglesConnus {
    canaux: HashMap<String, Epingles>,
    /// Un changement est en route. Le moteur envoie la liste entière : deux à la
    /// fois, et le second effacerait le premier.
    en_cours: bool,
}

#[derive(Deserialize)]
struct Reponse {
    epingle: bool,
    erreur: Option<String>,
}

impl EpinglesConnus {
    fn contient(&self, room_id: &str, event_id: Option<&String>) -> bool {
        event_id.is_some()
            && self.canaux.get(room_id).is_some_and(|c| c.items.iter().any(|m| m.event_id.as_ref() == event_id))
    }

    /// Marque les messages épinglés d'une conversation.
    pub(crate) fn marquer(&self, vue: &mut Vue) {
        for message in &mut vue.timeline.items {
            message.epingle = self.contient(&vue.room_id, message.event_id.as_ref());
        }
    }

    /// « 1 épinglé », « 3 épinglés » : dans le titre du canal, s'il y en a.
    pub(crate) fn compte(&self, room_id: &str) -> Option<String> {
        match self.canaux.get(room_id)?.items.len() {
            0 => None,
            1 => Some("1 épinglé".into()),
            n => Some(format!("{n} épinglés")),
        }
    }
}

/// Le contenu d'un épinglé, sur une ligne : son texte, ou ce qu'il est.
fn contenu(message: &Message) -> String {
    let texte = texte_visible(&message.body);
    match message.kind.as_str() {
        "utd" => "Message chiffré, pas encore lisible sur cette session".into(),
        "redacted" => "Message supprimé".into(),
        "image" | "file" | "video" | "audio" => {
            let nom = message.attachment.as_ref().map(|p| p.name.as_str()).unwrap_or_default();
            let piece = format!("[pièce jointe : {}]", nom_visible(nom));
            if message.body.is_empty() || message.body == nom { piece } else { format!("{piece} {texte}") }
        }
        "poll" => format!("Sondage : {}", message.poll.as_ref().map(|s| texte_visible(&s.question)).unwrap_or(texte)),
        _ => texte,
    }
}

impl Appli {
    pub(crate) fn epingles_recus(&mut self, json: &str) {
        let mut recus = match serde_json::from_str::<Epingles>(json) {
            Ok(recus) => recus,
            Err(e) => {
                tracing::warn!("messages épinglés illisibles : {e}");
                return;
            }
        };
        recus.items.sort_by_key(|m| std::cmp::Reverse(m.ts));
        if let Some(vue) = self.vue_epingles.as_mut().filter(|vue| vue.room_id == recus.room_id) {
            // Le même message reste choisi ; retiré, le suivant prend sa place.
            let avant = self.epingles.canaux.get(&vue.room_id).and_then(|c| c.items.get(vue.choisi));
            let place = avant.and_then(|m| recus.items.iter().position(|n| n.event_id == m.event_id));
            vue.choisi = place.unwrap_or(vue.choisi).min(recus.items.len().saturating_sub(1));
        }
        self.epingles.canaux.insert(recus.room_id.clone(), recus);
        for vue in [self.canal_ouvert.as_mut(), self.fil_ouvert.as_mut()].into_iter().flatten() {
            self.epingles.marquer(vue);
        }
    }

    /// Le serveur a accepté ou refusé.
    pub(crate) fn epingle_recue(&mut self, json: &str) {
        self.epingles.en_cours = false;
        self.info = None;
        match serde_json::from_str::<Reponse>(json) {
            Ok(Reponse { erreur: Some(erreur), .. }) => self.avis = Some(format!("Épinglés inchangés : {erreur}")),
            Ok(Reponse { epingle: true, .. }) => self.info = Some("Message épinglé.".into()),
            Ok(_) => self.info = Some("Retiré des épinglés. Le message reste dans le canal.".into()),
            Err(e) => tracing::warn!("épinglage illisible : {e}"),
        }
    }

    /// Ce que « p » ferait du message choisi : l'épingler (`true`), ou le
    /// retirer. Rien sans le droit de le faire, ni pour un message qui ne
    /// s'épingle pas : la lettre s'écrit alors.
    pub(crate) fn epinglage(&self) -> Option<bool> {
        let (vue, message) = (self.vue_active()?, self.en_main()?);
        let permis = self.epingles.canaux.get(&vue.room_id).is_some_and(|c| c.can_pin);
        (permis && message.transferable()).then_some(!message.epingle)
    }

    pub(crate) fn epingler(&mut self, room_id: String, event_id: String, epingle: bool) -> Option<Action> {
        if self.epingles.en_cours {
            self.avis = Some("Un changement des épinglés est en cours : réessayez dans un instant.".into());
            return None;
        }
        self.epingles.en_cours = true;
        self.info = Some(if epingle { "Épinglage…" } else { "Retrait des épinglés…" }.into());
        Some(Action::Epingler { room_id, event_id, epingle })
    }

    pub(crate) fn touche_epingles(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let vue = self.vue_epingles.as_mut()?;
        let canal = self.epingles.canaux.get(&vue.room_id);
        let messages = canal.map(|c| c.items.as_slice()).unwrap_or_default();
        let choisi = messages.get(vue.choisi).and_then(|m| m.event_id.clone());
        match cle.code {
            KeyCode::Esc => {
                self.vue_epingles = None;
                return self.lire_la_conversation();
            }
            KeyCode::Up => vue.choisi = vue.choisi.saturating_sub(1),
            KeyCode::Down if vue.choisi + 1 < messages.len() => vue.choisi += 1,
            KeyCode::Char('p') if !ctrl => {
                if !canal?.can_pin {
                    self.avis = Some("Vous n’avez pas le droit de changer les épinglés de ce canal.".into());
                    return None;
                }
                let room_id = vue.room_id.clone();
                return self.epingler(room_id, choisi?, false);
            }
            KeyCode::Enter => {
                let resultat = Resultat { event_id: Some(choisi?), room_id: vue.room_id.clone(), ..Default::default() };
                self.fermer_les_fenetres();
                return self.ouvrir_resultat(resultat).or_else(|| self.lire_la_conversation());
            }
            _ => {}
        }
        None
    }

    /// L'aide de la vue : retirer n'y est que pour qui le peut.
    pub(crate) fn aide_des_epingles(&self, vue: &VueEpingles) -> &'static str {
        if self.epingles.canaux.get(&vue.room_id).is_some_and(|c| c.can_pin && !c.items.is_empty()) {
            "Entrée : aller au message   p : retirer des épinglés   ↑ ↓ : choisir   Échap : fermer"
        } else {
            "Entrée : aller au message   ↑ ↓ : choisir   Échap : fermer"
        }
    }
}

/// La vue, à droite de la liste des canaux.
pub(crate) fn dessiner(frame: &mut Frame, zone: Rect, appli: &Appli, vue: &VueEpingles) {
    let titre = format!("Messages épinglés : {}", nom_du_canal(appli, &vue.room_id));
    let bloc = cadre(&titre);
    let interieur = bloc.inner(zone);
    frame.render_widget(bloc, zone);
    let canal = appli.epingles.canaux.get(&vue.room_id);
    let messages = canal.map(|c| c.items.as_slice()).unwrap_or_default();
    let etat = Line::from(match (canal, messages.len()) {
        (None, _) => "Chargement des messages épinglés…".to_owned(),
        // Le moteur envoie d'abord une liste vide, le temps de les lire.
        (Some(c), 0) if c.can_pin => {
            "Aucun message épinglé pour l’instant. Pour en épingler un : dans le canal, ↑ le choisit, puis « p »."
                .into()
        }
        (Some(_), 0) => "Aucun message épinglé pour l’instant.".into(),
        (_, 1) => "1 message épinglé.".into(),
        (_, n) => format!("{n} messages épinglés."),
    });
    let hauteur = repliees(&etat, interieur.width) + 1;
    let [haut, bas] = Layout::vertical([Constraint::Length(hauteur), Constraint::Min(0)]).areas(interieur);
    frame.render_widget(Paragraph::new(etat).wrap(Wrap { trim: false }), haut);

    let largeur = usize::from(bas.width.saturating_sub(4)).max(10);
    let maintenant = Local::now();
    let elements: Vec<ListItem> = messages
        .iter()
        .map(|message| {
            let tete = vec![
                Span::raw(texte_visible(&message.sender_name)).bold(),
                Span::raw(format!(" · {}", messages::heure(message.ts, maintenant))),
            ];
            let corps = couper(&extrait(&contenu(message), EXTRAIT), largeur);
            let corps = corps.into_iter().map(|l| Line::from(format!("  {l}")));
            ListItem::new([Line::from(tete)].into_iter().chain(corps).collect::<Vec<_>>())
        })
        .collect();
    let liste =
        List::new(elements).highlight_symbol("› ").highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    let choisi = (!messages.is_empty()).then_some(vue.choisi);
    frame.render_stateful_widget(liste, bas, &mut ListState::default().with_selected(choisi));
}

#[cfg(test)]
mod tests {
    use alpaga_moteur::model;
    use crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::{Value, json};

    use super::*;
    use crate::etat::Session;

    /// Un canal ouvert, avec trois messages.
    fn ouverte() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir("rooms", r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team"}]}"#);
        appli.touche(KeyCode::Enter.into());
        conversation(&mut appli, &["$a", "$b", "$c"]);
        appli
    }

    fn message(id: &str, corps: &str) -> Value {
        let ts = 1_766_000_000_000u64 + u64::from(id.as_bytes()[1]);
        json!({ "id": id, "eventId": id, "sender": "@c:s", "senderName": "Camille", "ts": ts, "kind": "text",
                "body": corps })
    }

    fn conversation(appli: &mut Appli, ids: &[&str]) -> Option<Action> {
        let items: Vec<Value> = ids.iter().map(|id| message(id, &format!("texte {id}"))).collect();
        appli.recevoir("timeline", &json!({ "roomId": "!s", "threadRoot": null, "items": items }).to_string())
    }

    fn epingler(appli: &mut Appli, items: &[Value], droit: bool) {
        let json = json!({ "roomId": "!s", "items": items, "canPin": droit }).to_string();
        assert_eq!(appli.recevoir(EPINGLES, &json), None);
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
        terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
    }

    fn ctrl_e(appli: &mut Appli) -> Option<Action> {
        appli.touche(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL))
    }

    fn changer(event_id: &str, epingle: bool) -> Option<Action> {
        Some(Action::Epingler { room_id: "!s".into(), event_id: event_id.into(), epingle })
    }

    /// Ce que le moteur écrit se lit : un champ renommé casse cet essai.
    #[test]
    fn epingles_du_moteur() {
        let envoye = model::PinsUpdate { room_id: "!s".into(), items: Vec::new(), can_pin: true };
        let lu: Epingles = serde_json::from_value(serde_json::to_value(&envoye).unwrap()).unwrap();
        assert_eq!(lu, Epingles { room_id: "!s".into(), items: Vec::new(), can_pin: true });
    }

    #[test]
    fn voir_et_aller_au_message() {
        let mut appli = ouverte();
        assert_eq!(ctrl_e(&mut appli), None);
        assert!(ecran(&appli).contains("Chargement des messages épinglés…"));
        epingler(&mut appli, &[], false);
        assert!(ecran(&appli).contains("Aucun message épinglé pour l’instant. "));

        // Les plus récents d'abord ; le choisi le reste quand il en arrive un.
        epingler(&mut appli, &[message("$a", "ordre du jour"), message("$b", "compte-rendu")], false);
        let vu = ecran(&appli);
        for attendu in ["Messages épinglés : salon", "2 messages épinglés.", "› Camille · ", "ordre du jour"] {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }
        assert!(vu.find("compte-rendu") < vu.find("ordre du jour"), "{vu}");
        assert!(!vu.contains("p : retirer"), "sans le droit, rien ne le propose : {vu}");
        epingler(&mut appli, &[message("$b", "b"), message("$c", "c")], false);
        assert_eq!(appli.vue_epingles.as_ref().unwrap().choisi, 1);
        assert_eq!(appli.touche(KeyCode::Char('p').into()), None);
        assert!(appli.avis.as_deref().unwrap().contains("pas le droit"));

        assert_eq!(appli.touche(KeyCode::Enter.into()), None, "déjà chargé");
        assert_eq!(appli.vue_epingles, None);
        assert_eq!(appli.message_choisi().and_then(|m| m.event_id.as_deref()), Some("$b"));
        // Dans la conversation : le nombre, et la marque.
        let vu = ecran(&appli);
        assert!(vu.contains("salon · 2 épinglés"), "{vu}");
        assert_eq!(vu.matches("  épinglé").count(), 2, "{vu}");
    }

    #[test]
    fn epingler_et_retirer() {
        let mut appli = ouverte();
        appli.touche(KeyCode::Up.into());
        // Sans le droit, ou avant de le savoir, « p » s'écrit.
        assert_eq!(appli.touche(KeyCode::Char('p').into()), None);
        assert_eq!(appli.brouillon, "p");
        appli.touche(KeyCode::Backspace.into());

        epingler(&mut appli, &[], true);
        assert!(ecran(&appli).contains("p : épingler"));
        assert_eq!(appli.touche(KeyCode::Char('p').into()), changer("$c", true));
        // Un seul changement à la fois.
        assert_eq!(appli.touche(KeyCode::Char('p').into()), None);
        assert!(appli.avis.as_deref().unwrap().contains("en cours"));
        appli.recevoir(EPINGLE, r#"{"epingle": true, "erreur": null}"#);
        assert_eq!(appli.info.as_deref(), Some("Message épinglé."));
        epingler(&mut appli, &[message("$c", "c")], true);
        // La marque tient quand la conversation change.
        conversation(&mut appli, &["$a", "$b", "$c"]);
        appli.touche(KeyCode::Down.into());
        appli.touche(KeyCode::Up.into());
        assert!(ecran(&appli).contains("p : retirer des épinglés"));

        // Refusé par le serveur : cela se lit, et on peut recommencer, ici ou dans la vue.
        assert_eq!(appli.touche(KeyCode::Char('p').into()), changer("$c", false));
        appli.recevoir(EPINGLE, r#"{"epingle": false, "erreur": "désépinglage impossible"}"#);
        assert_eq!(appli.avis.as_deref(), Some("Épinglés inchangés : désépinglage impossible"));
        ctrl_e(&mut appli);
        assert_eq!(appli.touche(KeyCode::Char('p').into()), changer("$c", false));
        appli.recevoir(EPINGLE, r#"{"epingle": false, "erreur": null}"#);
        epingler(&mut appli, &[], true);
        let vu = ecran(&appli);
        assert!(vu.contains("Aucun message épinglé pour l’instant. Pour en épingler un"), "{vu}");
        assert_eq!(appli.touche(KeyCode::Char('p').into()), None);
        assert_eq!(appli.touche(KeyCode::Enter.into()), None);
        assert!(appli.vue_epingles.is_some());
    }

    /// Un nom ou un texte reçu ne commande pas le terminal et ne se lit pas à
    /// l'envers ; ce qui n'a pas de texte dit ce que c'est.
    #[test]
    fn textes_recus() {
        assert_eq!(texte_visible("a\u{1b}[31m\u{202e}b\u{2028}c\u{200b}\nd"), "a [31mb c d");
        assert_eq!(texte_visible("famille 👨‍👩‍👧 été"), "famille 👨‍👩‍👧 été");
        let lire = |json: Value| contenu(&serde_json::from_value::<Message>(json).unwrap());
        let piece =
            |corps: &str| json!({ "kind": "file", "body": corps, "attachment": { "name": "facture\u{202e}fdp.exe" } });
        assert_eq!(lire(piece("facture\u{202e}fdp.exe")), "[pièce jointe : facture_fdp.exe]");
        assert_eq!(lire(piece("à signer")), "[pièce jointe : facture_fdp.exe] à signer");
        assert_eq!(lire(json!({ "kind": "redacted" })), "Message supprimé");
        assert_eq!(lire(json!({ "kind": "poll", "poll": { "question": "Quel jour ?" } })), "Sondage : Quel jour ?");
    }

    /// La vue cache la conversation : ce qui y arrive n'est lu qu'au retour.
    #[test]
    fn rien_n_est_lu_derriere_la_vue() {
        let mut appli = ouverte();
        ctrl_e(&mut appli);
        assert_eq!(conversation(&mut appli, &["$a", "$b", "$c", "$d"]), None);
        appli.coller("perdu");
        let lu = Some(Action::Lu { room_id: "!s".into(), thread_root: None });
        assert_eq!(appli.touche(KeyCode::Esc.into()), lu);
        assert_eq!((appli.vue_epingles.is_none(), appli.brouillon.as_str()), (true, ""));
    }
}
