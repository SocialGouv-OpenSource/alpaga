//! Textes des notifications : titre et corps d'une bannière, à partir d'un
//! message ou d'une invitation. Partagé entre les bannières de l'app
//! (`notifications.rs`) et l'extension de notification de l'iPhone
//! (`notifications/src/lib.rs`, qui inclut ce fichier) : une notification dit la
//! même chose, qu'elle vienne de l'app ou d'un push.

use matrix_sdk::ruma::events::{
    AnySyncMessageLikeEvent, AnySyncTimelineEvent, SyncMessageLikeEvent,
    room::message::{MessageType, Relation},
};

/// Ce que dit un message, pour sa bannière.
pub enum What {
    Says(String),
    /// « a envoyé une image », ou le texte d'un /me.
    Does(String),
    /// Contenu illisible : message chiffré dont la clé manque encore.
    Hidden,
}

/// `None` : rien à annoncer (modification d'un message, réaction…).
pub fn describe(event: &AnySyncTimelineEvent) -> Option<What> {
    let AnySyncTimelineEvent::MessageLike(event) = event else { return None };
    let what = match event {
        AnySyncMessageLikeEvent::RoomMessage(SyncMessageLikeEvent::Original(message)) => {
            // Modification d'un message déjà signalé.
            if matches!(message.content.relates_to, Some(Relation::Replacement(_))) {
                return None;
            }
            match &message.content.msgtype {
                MessageType::Image(_) => What::Does("a envoyé une image".to_owned()),
                MessageType::Video(_) => What::Does("a envoyé une vidéo".to_owned()),
                MessageType::Audio(_) => What::Does("a envoyé un message audio".to_owned()),
                MessageType::File(_) => What::Does("a envoyé un fichier".to_owned()),
                MessageType::Location(_) => What::Does("a partagé une position".to_owned()),
                MessageType::Emote(emote) => What::Does(clean(&emote.body)),
                other => What::Says(clean(other.body())),
            }
        }
        AnySyncMessageLikeEvent::Sticker(_) => What::Does("a envoyé un autocollant".to_owned()),
        AnySyncMessageLikeEvent::RoomEncrypted(_) => What::Hidden,
        _ => return None,
    };
    Some(match what {
        What::Says(text) | What::Does(text) if text.is_empty() => What::Hidden,
        what => what,
    })
}

/// Texte sur une ligne, sans la citation d'une réponse, coupé s'il est long.
fn clean(body: &str) -> String {
    let body = match body.split_once("\n\n") {
        Some((quote, reply)) if quote.starts_with("> <") && quote.lines().all(|line| line.starts_with('>')) => reply,
        _ => body,
    };
    let text = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > 200 { format!("{}…", text.chars().take(199).collect::<String>()) } else { text }
}

/// Titre et texte de la bannière d'un message.
pub fn compose(
    what: What,
    sender: &str,
    room: &str,
    one_to_one: bool,
    highlight: bool,
    preview: bool,
) -> (String, String) {
    let title = if one_to_one { sender } else { room };
    let body = match what {
        What::Says(text) if preview && one_to_one => text,
        What::Says(text) if preview => format!("{sender}\u{a0}: {text}"),
        What::Does(action) if preview => format!("{sender} {action}"),
        _ if one_to_one => "Nouveau message".to_owned(),
        _ if highlight => format!("{sender} vous mentionne"),
        _ => format!("Nouveau message de {sender}"),
    };
    (title.to_owned(), body)
}

/// Titre et texte de la bannière d'une invitation.
pub fn invitation(inviter: &str, room: &str, direct: bool, space: bool) -> (String, String) {
    if direct {
        (inviter.to_owned(), "Vous invite à une conversation privée".to_owned())
    } else {
        let place = if space { "cette équipe" } else { "ce canal" };
        (room.to_owned(), format!("{inviter} vous invite à rejoindre {place}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_quote_is_dropped() {
        assert_eq!(clean("> <@julie:agent.tchap.gouv.fr> On se voit ?\n\nOui, à 14 h"), "Oui, à 14 h");
        assert_eq!(clean("> une vraie citation\n\nma réponse"), "> une vraie citation ma réponse");
        assert_eq!(clean("  plusieurs\n lignes  "), "plusieurs lignes");
        assert_eq!(clean(&"a".repeat(300)).chars().count(), 200);
    }

    #[test]
    fn banner_texts() {
        let says = || What::Says("On se voit ?".to_owned());
        assert_eq!(compose(says(), "Julie", "DNU", true, false, true), ("Julie".into(), "On se voit ?".into()));
        assert_eq!(
            compose(says(), "Julie", "DNU", false, true, true),
            ("DNU".into(), "Julie\u{a0}: On se voit ?".into())
        );
        assert_eq!(compose(says(), "Julie", "DNU", false, true, false), ("DNU".into(), "Julie vous mentionne".into()));
        assert_eq!(compose(says(), "Julie", "DNU", true, false, false), ("Julie".into(), "Nouveau message".into()));
        assert_eq!(
            compose(What::Does("a envoyé une image".into()), "Julie", "DNU", false, false, true),
            ("DNU".into(), "Julie a envoyé une image".into())
        );
        assert_eq!(
            compose(What::Hidden, "Julie", "DNU", false, false, true),
            ("DNU".into(), "Nouveau message de Julie".into())
        );
    }

    #[test]
    fn invitation_texts() {
        assert_eq!(
            invitation("Julie", "Julie", true, false),
            ("Julie".into(), "Vous invite à une conversation privée".into())
        );
        assert_eq!(
            invitation("Julie", "DNU", false, false),
            ("DNU".into(), "Julie vous invite à rejoindre ce canal".into())
        );
        assert_eq!(
            invitation("Julie", "DNUM", false, true),
            ("DNUM".into(), "Julie vous invite à rejoindre cette équipe".into())
        );
    }
}
