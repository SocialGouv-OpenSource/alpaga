//! Les messages d'un canal ou d'un fil, comme le moteur les envoie
//! (`TimelineUpdate`, événement `timeline`), et leur mise en lignes pour
//! l'écran.

use alpaga_moteur::texte;
use chrono::{DateTime, Local, TimeZone};
use ratatui::{
    style::Stylize,
    text::{Line, Span},
};
use serde::Deserialize;

use crate::{curseur::TABULATION, lecteurs::Lecteur, mise_en_forme, sondages::Sondage, trouve::Autour};

/// Les messages d'un canal (`thread_root` absent) ou d'un fil.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Timeline {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub items: Vec<Message>,
    /// Le début de l'historique est chargé.
    pub at_start: bool,
    /// Canal : le premier message non lu.
    pub read_marker: Option<String>,
    /// Canal ouvert autour d'un message (#1215) ; absent au direct.
    pub focus: Option<Autour>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Message {
    pub id: String,
    pub event_id: Option<String>,
    pub sender: String,
    pub sender_name: String,
    /// Millisecondes depuis 1970.
    pub ts: u64,
    pub body: String,
    /// Mise en forme : les liens des personnes citées, pour modifier le message.
    pub html: Option<String>,
    /// `text`, `notice`, `emote`, `image`, `file`, `video`, `audio`, `utd`,
    /// `redacted`, `membership` ou `other`.
    pub kind: String,
    pub attachment: Option<PieceJointe>,
    pub own: bool,
    /// Le message mentionne l'utilisateur.
    pub highlighted: bool,
    pub edited: bool,
    /// Épinglé au canal (#1602) : posé par la TUI, d'après les épinglés du moteur.
    #[serde(skip)]
    pub epingle: bool,
    pub reactions: Vec<Reaction>,
    pub thread: Option<Fil>,
    /// Des réponses pas encore lues dans son fil (#1886) : posé par la TUI, d'après la liste des canaux.
    #[serde(skip)]
    pub fil_non_lu: bool,
    /// `sending` ou `failed` tant que le message n'est pas parti.
    pub send_state: Option<String>,
    /// Qui s'est arrêté de lire à ce message (#1430) : les premiers, et combien en tout.
    pub readers: Vec<Lecteur>,
    pub readers_count: usize,
    pub reply_to: Option<Citation>,
    pub poll: Option<Sondage>,
    /// L'appareil qui a chiffré le message est à signaler (#1730) : voir [`Message::alerte_d_appareil`].
    pub device_warning: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PieceJointe {
    /// Tel que reçu : à afficher par [`nom_visible`].
    pub name: String,
    /// En octets.
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Reaction {
    pub key: String,
    pub count: usize,
    pub mine: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Fil {
    pub count: u32,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Citation {
    pub sender_name: Option<String>,
    pub excerpt: Option<String>,
}

impl Message {
    /// Un message qu'on peut lire : ni arrivée ni départ, ni autre événement du canal.
    pub fn est_un_message(&self) -> bool {
        !matches!(self.kind.as_str(), "membership" | "other")
    }

    /// Ce que l'appareil de l'auteur a d'anormal, avec les phrases du bureau
    /// (`DEVICE_WARNINGS`), et si c'est grave : l'auteur affiché n'est pas le bon.
    fn alerte_d_appareil(&self) -> Option<(&'static str, bool)> {
        match self.device_warning.as_deref()? {
            "unsignedDevice" => Some(("Chiffré par un appareil non vérifié par son propriétaire.", false)),
            "unknownDevice" => Some(("Chiffré par un appareil inconnu ou supprimé.", false)),
            "mismatchedSender" => {
                Some(("L’auteur affiché n’est pas le propriétaire de l’appareil qui a chiffré ce message.", true))
            }
            _ => None,
        }
    }

    /// Le HTML que l'écran montre. Une légende s'affiche en texte brut : le SDK ne
    /// nettoie pas le HTML d'une pièce jointe.
    fn html_montre(&self) -> Option<&str> {
        self.html.as_deref().filter(|_| matches!(self.kind.as_str(), "text" | "notice" | "emote"))
    }

    /// Le texte en lignes, avec sa mise en forme (#1884). Un passage masqué par
    /// son auteur ne se lit que sur le message choisi.
    fn corps(&self, largeur: usize, choisi: bool) -> Vec<Line<'static>> {
        let riche = self.html_montre().map(|html| mise_en_forme::lignes(html, largeur, choisi));
        riche
            .filter(|lignes| !lignes.is_empty())
            .unwrap_or_else(|| couper(&self.body, largeur).into_iter().map(Line::from).collect())
    }

    /// Le texte que l'écran montre, sans ses styles.
    pub(crate) fn texte_lisible(&self, choisi: bool) -> String {
        let riche = self.html_montre().map(|html| mise_en_forme::texte(html, choisi));
        riche.filter(|texte| !texte.is_empty()).unwrap_or_else(|| self.body.clone())
    }

    /// Un de ses messages déjà partis, pas encore supprimé (#932).
    pub fn supprimable(&self) -> bool {
        self.own
            && self.event_id.is_some()
            && self.send_state.is_none()
            && self.est_un_message()
            && self.kind != "redacted"
    }

    /// Un message que le serveur a refusé, encore sur cet appareil (#1997).
    pub fn en_echec(&self) -> bool {
        self.send_state.as_deref() == Some("failed")
    }

    /// Un sondage encore ouvert (#948).
    pub fn votable(&self) -> bool {
        self.event_id.is_some() && self.poll.as_ref().is_some_and(|s| !s.ended && !s.answers.is_empty())
    }

    /// Son propre sondage, encore ouvert (#1075).
    pub fn cloturable(&self) -> bool {
        self.own && self.votable()
    }

    /// Un message qui s'enregistre ou se rappelle (#944) : parti, lisible, pas supprimé.
    pub fn gardable(&self) -> bool {
        let lisible = self.est_un_message() && !matches!(self.kind.as_str(), "redacted" | "utd");
        lisible && self.event_id.is_some() && self.send_state.is_none()
    }

    /// Un message qui se transfère (#1404), comme au bureau (`canForward`).
    pub fn transferable(&self) -> bool {
        let genre = matches!(self.kind.as_str(), "text" | "notice" | "emote" | "image" | "file" | "video" | "audio");
        genre && self.event_id.is_some() && self.send_state.is_none()
    }

    /// Un message dont la pièce jointe s'enregistre (#937).
    pub fn enregistrable(&self) -> bool {
        self.attachment.is_some() && self.event_id.is_some() && self.send_state.is_none()
    }

    /// Un de ses messages texte déjà partis : les seuls qu'on peut modifier,
    /// comme le bureau (`canEdit`).
    pub fn modifiable(&self) -> bool {
        self.supprimable() && matches!(self.kind.as_str(), "text" | "emote")
    }
}

/// Le nom d'un fichier reçu, à l'affichage : un caractère de contrôle ou
/// invisible devient « _ », comme au bureau (`attachmentName`) et à
/// l'enregistrement (`antivirus::visible_name`, même règle et même liste). Un
/// nom ne peut pas se lire à l'envers.
pub(crate) fn nom_visible(nom: &str) -> String {
    let cache = |c: char| c.is_control() || texte::is_format(c) || texte::is_line_separator(c);
    nom.chars().map(|c| if cache(c) { '_' } else { c }).collect()
}

/// L'heure d'un message : « 14:05 », ou « 18/12 14:05 » s'il n'est pas d'aujourd'hui.
pub fn heure(ts: u64, maintenant: DateTime<Local>) -> String {
    let Some(quand) = i64::try_from(ts).ok().and_then(|ms| Local.timestamp_millis_opt(ms).single()) else {
        return String::new();
    };
    if quand.date_naive() == maintenant.date_naive() {
        quand.format("%H:%M").to_string()
    } else {
        quand.format("%d/%m %H:%M").to_string()
    }
}

/// Coupe un texte en lignes d'au plus `largeur` caractères, aux espaces si
/// possible. Les retours à la ligne du message sont gardés, et le retrait de
/// chaque ligne aussi, sur la moitié de la largeur au plus : ce qui suit une
/// coupe le reprend. ratatui n'affiche pas les tabulations (#1840).
pub fn couper(texte: &str, largeur: usize) -> Vec<String> {
    let largeur = largeur.max(8);
    let mut lignes = Vec::new();
    for paragraphe in texte.split('\n') {
        let paragraphe = paragraphe.replace('\t', TABULATION);
        let mots = paragraphe.trim_start_matches(' ');
        let retrait = " ".repeat((paragraphe.len() - mots.len()).min(largeur / 2));
        for ligne in couper_un_paragraphe(mots, largeur - retrait.len()) {
            lignes.push(if ligne.is_empty() { ligne } else { format!("{retrait}{ligne}") });
        }
    }
    lignes
}

fn couper_un_paragraphe(paragraphe: &str, largeur: usize) -> Vec<String> {
    let mut lignes = Vec::new();
    let mut ligne = String::new();
    for mot in paragraphe.split(' ') {
        let mut mot = mot.to_owned();
        // Un mot plus long que la ligne (un lien) est coupé où il faut.
        while mot.chars().count() > largeur {
            if !ligne.is_empty() {
                lignes.push(std::mem::take(&mut ligne));
            }
            let coupe: String = mot.chars().take(largeur).collect();
            mot = mot.chars().skip(largeur).collect();
            lignes.push(coupe);
        }
        let besoin =
            if ligne.is_empty() { mot.chars().count() } else { ligne.chars().count() + 1 + mot.chars().count() };
        if besoin > largeur && !ligne.is_empty() {
            lignes.push(std::mem::take(&mut ligne));
        }
        if !ligne.is_empty() {
            ligne.push(' ');
        }
        ligne.push_str(&mot);
    }
    lignes.push(ligne);
    lignes
}

fn decaler(retrait: &'static str, mut ligne: Line<'static>) -> Line<'static> {
    ligne.spans.insert(0, Span::raw(retrait));
    ligne
}

/// Les lignes d'un message à l'écran, sur `largeur` colonnes.
pub fn lignes(
    message: &Message,
    largeur: usize,
    maintenant: DateTime<Local>,
    dans_un_fil: bool,
    choisi: bool,
) -> Vec<Line<'static>> {
    let retrait = "  ";
    let texte_largeur = largeur.saturating_sub(retrait.len());
    let heure = heure(message.ts, maintenant);
    if !message.est_un_message() {
        return couper(&format!("{heure}  {}", message.body), largeur)
            .into_iter()
            .map(|l| Line::from(l.dim()))
            .collect();
    }
    let mut auteur = Span::raw(message.sender_name.clone()).bold();
    if message.own {
        auteur = auteur.cyan();
    }
    let mut tete = vec![Span::raw(format!("{heure}  ")).dim(), auteur];
    if message.highlighted {
        tete.push(Span::raw("  vous mentionne").yellow());
    }
    if message.edited {
        tete.push(Span::raw("  (modifié)").dim());
    }
    if message.epingle {
        tete.push(Span::raw("  épinglé").dim());
    }
    let mut tete = Line::from(tete);
    // Les lecteurs (#1430) ; l'en-tête abrégé, le message choisi les nomme tous.
    let mut abrege = false;
    if let Some(lu) = message.lu_par(largeur.saturating_sub(tete.width() + 2)) {
        abrege = lu.abrege;
        tete.push_span(Span::raw(format!("  {}", lu.texte)).dim());
    }
    let mut sortie = vec![tete];

    if let Some(citation) = &message.reply_to {
        let qui = citation.sender_name.clone().unwrap_or_default();
        let quoi = citation.excerpt.clone().unwrap_or_else(|| "…".to_owned());
        let cite = format!("↪ {qui} : {quoi}");
        sortie.push(Line::from(format!("{retrait}{}", couper(&cite, texte_largeur)[0]).dim()));
    }

    let corps: Vec<Line<'static>> = match message.kind.as_str() {
        "utd" => {
            vec![Line::from(format!("{retrait}Message chiffré, pas encore lisible sur cette session").italic().dim())]
        }
        "redacted" => vec![Line::from(format!("{retrait}Message supprimé").italic().dim())],
        "image" | "file" | "video" | "audio" => {
            let nom = message.attachment.as_ref().map(|p| p.name.clone()).unwrap_or_default();
            let mut l = vec![Line::from(format!("{retrait}[pièce jointe : {}]", nom_visible(&nom)).italic())];
            if !message.body.is_empty() && message.body != nom {
                l.extend(couper(&message.body, texte_largeur).into_iter().map(|t| Line::from(format!("{retrait}{t}"))));
            }
            l
        }
        "poll" => {
            let sondage = message.poll.clone().unwrap_or_default();
            let question = couper(&sondage.question, texte_largeur);
            let mut l: Vec<Line> = question.into_iter().map(|t| Line::from(format!("{retrait}{t}").bold())).collect();
            for reponse in sondage.lignes() {
                l.extend(couper(&reponse, texte_largeur).into_iter().map(|t| Line::from(format!("{retrait}{t}"))));
            }
            l
        }
        "emote" => couper(&format!("* {} {}", message.sender_name, message.texte_lisible(choisi)), texte_largeur)
            .into_iter()
            .map(|t| Line::from(format!("{retrait}{t}").italic()))
            .collect(),
        _ => message.corps(texte_largeur, choisi).into_iter().map(|l| decaler(retrait, l)).collect(),
    };
    sortie.extend(corps);

    // Sous le texte, comme au bureau ; coupé en lignes, jamais tronqué (#1883).
    if let Some((phrase, grave)) = message.alerte_d_appareil() {
        sortie.extend(couper(phrase, texte_largeur).into_iter().map(|t| {
            let ligne = format!("{retrait}{t}");
            Line::from(if grave { ligne.red().bold() } else { ligne.dim() })
        }));
    }

    // Les réactions ; la sienne en gras (#929).
    if !message.reactions.is_empty() {
        let mut spans = vec![Span::raw(retrait)];
        for (i, r) in message.reactions.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw("   "));
            }
            let texte = format!("{} {}", r.key, r.count);
            spans.push(if r.mine { texte.bold() } else { texte.dim() });
        }
        sortie.push(Line::from(spans));
    }
    if !dans_un_fil && let Some(fil) = message.thread.as_ref().filter(|f| f.count > 0) {
        let n = fil.count;
        let reponses = if n > 1 { "réponses" } else { "réponse" };
        let mut ligne = Line::from(format!("{retrait}↳ {n} {reponses} dans le fil").cyan());
        if message.fil_non_lu {
            ligne.push_span(Span::raw("  Nouvelles réponses").yellow().bold());
        }
        sortie.push(ligne);
    }
    match message.send_state.as_deref() {
        Some("failed") => sortie.push(Line::from(format!("{retrait}Échec de l’envoi").red())),
        Some("sending") => sortie.push(Line::from(format!("{retrait}Envoi…").dim())),
        _ => {}
    }
    if choisi && abrege {
        let tous = message.tous_les_lecteurs(texte_largeur);
        sortie.extend(tous.into_iter().map(|t| Line::from(format!("{retrait}{t}").dim())));
    }
    sortie
}

#[cfg(test)]
mod tests {
    use alpaga_moteur::model;

    use super::*;

    /// La TUI lit les messages tels que le moteur les écrit : un champ renommé
    /// dans le modèle casse cet essai, ou sa compilation.
    #[test]
    fn messages_du_moteur() {
        let envoye = model::TimelineUpdate {
            room_id: "!salon".into(),
            thread_root: None,
            items: vec![model::Message {
                id: "id1".into(),
                event_id: Some("$evenement".into()),
                sender: "@autre:serveur".into(),
                sender_name: "Autre".into(),
                sender_avatar: None,
                ts: 1_766_000_000_000,
                body: "Bonjour".into(),
                html: Some("<b>Bonjour</b>".into()),
                kind: "text",
                attachment: None,
                link_previews: Vec::new(),
                own: false,
                highlighted: true,
                edited: true,
                reactions: vec![model::Reaction { key: "👍".into(), count: 2, mine: true, senders: Vec::new() }],
                thread: Some(model::ThreadInfo { count: 3, latest_ts: None, latest_sender: None }),
                send_state: Some("failed"),
                readers: vec![model::Reader { user_id: "@lu:serveur".into(), name: "Sacha".into(), avatar: None }],
                readers_count: 4,
                reply_to: Some(model::ReplyTo {
                    event_id: "$cite".into(),
                    sender: None,
                    sender_name: Some("Camille".into()),
                    excerpt: Some("La réunion".into()),
                    state: "ready",
                }),
                poll: None,
                location: None,
                device_warning: Some("unsignedDevice"),
            }],
            at_start: true,
            read_marker: Some("id1".into()),
            focus: None,
        };
        let lu: Timeline = serde_json::from_str(&serde_json::to_string(&envoye).unwrap()).unwrap();
        assert_eq!(lu.room_id, "!salon");
        assert!(lu.at_start);
        assert_eq!(lu.read_marker.as_deref(), Some("id1"));
        let m = &lu.items[0];
        assert_eq!(
            (m.id.as_str(), m.event_id.as_deref(), m.sender_name.as_str()),
            ("id1", Some("$evenement"), "Autre")
        );
        assert_eq!((m.kind.as_str(), m.body.as_str(), m.ts), ("text", "Bonjour", 1_766_000_000_000));
        assert_eq!(m.html.as_deref(), Some("<b>Bonjour</b>"));
        assert!(m.highlighted && m.edited && !m.own);
        assert_eq!(m.reactions, [Reaction { key: "👍".into(), count: 2, mine: true }]);
        assert_eq!(m.thread, Some(Fil { count: 3 }));
        assert_eq!(m.send_state.as_deref(), Some("failed"));
        assert_eq!(m.device_warning.as_deref(), Some("unsignedDevice"));
        assert_eq!((m.readers.as_slice(), m.readers_count), ([Lecteur { name: "Sacha".into() }].as_slice(), 4));
        assert_eq!(
            m.reply_to,
            Some(Citation { sender_name: Some("Camille".into()), excerpt: Some("La réunion".into()) })
        );
    }

    fn texte(lignes: &[Line]) -> Vec<String> {
        lignes.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect()
    }

    #[test]
    fn mise_en_lignes() {
        let message = Message {
            sender_name: "Camille".into(),
            body: "Un message assez long pour être coupé".into(),
            kind: "text".into(),
            reactions: vec![Reaction { key: "👍".into(), count: 2, mine: false }],
            thread: Some(Fil { count: 2 }),
            ..Default::default()
        };
        let maintenant = Local::now();
        let vu = texte(&lignes(&message, 24, maintenant, false, false));
        assert!(vu[0].ends_with("Camille"), "{vu:?}");
        assert_eq!(&vu[1..4], ["  Un message assez long", "  pour être coupé", "  👍 2"]);
        assert_eq!(vu[4], "  ↳ 2 réponses dans le fil");
        // Dans le fil, pas de renvoi vers lui-même.
        assert_eq!(texte(&lignes(&message, 24, maintenant, true, false)).len(), 4);
    }

    /// L'appareil à signaler se dit sous le texte, en entier ; en rouge quand
    /// l'auteur affiché n'est pas le bon (#1883).
    #[test]
    fn appareil_a_signaler() {
        use ratatui::style::Color;
        let vu = |marque: Option<&str>, largeur: usize| {
            let message = Message {
                body: "Bonjour".into(),
                kind: "text".into(),
                device_warning: marque.map(Into::into),
                ..Default::default()
            };
            lignes(&message, largeur, Local::now(), false, false)
        };
        assert_eq!(texte(&vu(None, 120)).len(), 2);
        assert_eq!(texte(&vu(Some("autre"), 120)).len(), 2);
        for (marque, phrase, couleur) in [
            ("unsignedDevice", "Chiffré par un appareil non vérifié par son propriétaire.", None),
            ("unknownDevice", "Chiffré par un appareil inconnu ou supprimé.", None),
            (
                "mismatchedSender",
                "L’auteur affiché n’est pas le propriétaire de l’appareil qui a chiffré ce message.",
                Some(Color::Red),
            ),
        ] {
            let large = vu(Some(marque), 120);
            assert_eq!(texte(&large)[1..], ["  Bonjour".to_owned(), format!("  {phrase}")]);
            let etroit = vu(Some(marque), 30);
            let mots: Vec<String> = texte(&etroit)[2..].iter().map(|l| l.trim().to_owned()).collect();
            assert!(mots.len() > 1 && mots.join(" ") == phrase, "{mots:?}");
            for ligne in large[2..].iter().chain(&etroit[2..]) {
                assert_eq!(ligne.spans[0].style.fg.or(ligne.style.fg), couleur, "{marque}");
            }
        }
    }

    /// La mise en forme remplace le texte brut, et un passage masqué ne se lit
    /// que sur le message choisi (#1884).
    #[test]
    fn mise_en_forme_du_message() {
        let mut message = Message {
            sender_name: "Camille".into(),
            body: "**Vu** : - a ||secret||".into(),
            html: Some("<p><strong>Vu</strong> :</p><ul><li>a <span data-mx-spoiler>secret</span></li></ul>".into()),
            kind: "text".into(),
            ..Default::default()
        };
        let vu = |message: &Message, choisi| texte(&lignes(message, 60, Local::now(), false, choisi))[1..].to_vec();
        assert_eq!(vu(&message, false), ["  Vu :", "  • a [masqué]"]);
        assert_eq!(vu(&message, true), ["  Vu :", "  • a secret"]);
        message.kind = "emote".into();
        assert_eq!(vu(&message, false), ["  * Camille Vu :", "  • a [masqué]"]);
        // Rien à montrer du HTML, ou pas de HTML : le texte brut, comme avant.
        message.kind = "text".into();
        message.html = Some("<p></p>".into());
        assert_eq!(vu(&message, false), ["  **Vu** : - a ||secret||"]);
        message.html = None;
        assert_eq!(vu(&message, false), ["  **Vu** : - a ||secret||"]);
    }

    /// Sa propre réaction est en gras, les autres en gris (#929).
    #[test]
    fn sa_reaction_en_gras() {
        use ratatui::style::Modifier;
        let message = Message {
            body: "Bonjour".into(),
            kind: "text".into(),
            reactions: vec![
                Reaction { key: "👍".into(), count: 2, mine: true },
                Reaction { key: "🎉".into(), count: 1, mine: false },
            ],
            ..Default::default()
        };
        let vu = lignes(&message, 40, Local::now(), false, false);
        let ligne = vu.iter().find(|l| texte(std::slice::from_ref(l))[0].contains("👍")).unwrap();
        assert_eq!(texte(std::slice::from_ref(ligne))[0], "  👍 2   🎉 1");
        let style = |cle: &str| ligne.spans.iter().find(|s| s.content.contains(cle)).unwrap().style;
        assert!(style("👍").add_modifier.contains(Modifier::BOLD));
        assert!(style("🎉").add_modifier.contains(Modifier::DIM));
    }

    #[test]
    fn coupure() {
        assert_eq!(couper("a b c", 80), ["a b c"]);
        assert_eq!(couper("deux\nlignes", 80), ["deux", "lignes"]);
        // Le retrait d'un extrait de code, en espaces ou en tabulations (#1840).
        assert_eq!(couper("si\n\tun\tdeux\n  fin\n   ", 80), ["si", "    un    deux", "  fin", ""]);
        assert_eq!(couper("    un deux trois", 12), ["    un deux", "    trois"]);
        assert_eq!(couper("\t\t\tfin", 8), ["    fin"], "la moitié de la largeur, au plus");
        assert_eq!(
            couper("https://exemple.fr/un/lien/tres/long", 10),
            ["https://ex", "emple.fr/u", "n/lien/tre", "s/long"]
        );
    }
}
