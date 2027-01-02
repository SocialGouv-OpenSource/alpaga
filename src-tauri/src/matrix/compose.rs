//! Contenu des messages tapés dans Alpaga : du Markdown et, comme dans Element,
//! des mentions qui notifient les personnes citées.

use std::time::Duration;

use anyhow::{Context, anyhow};
use matrix_sdk::{
    Room,
    room::reply::{EnforceThread, Reply},
    ruma::{
        OwnedEventId, UserId,
        events::{
            Mentions,
            room::message::{
                AddMentions, EmoteMessageEventContent, FormattedBody, MessageType, RoomMessageEventContent,
                RoomMessageEventContentWithoutRelation, TextMessageEventContent,
            },
        },
    },
};
use serde::{Deserialize, Serialize};

use super::Result;

/// Mentions d'un message, choisies dans la liste de la zone de saisie.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingMentions {
    /// Texte brut du message, où chaque mention reste « @Prénom Nom ». Le
    /// Markdown envoyé à côté porte les liens matrix.to, qui deviennent le HTML.
    pub plain: String,
    /// Personnes citées : `m.mentions.user_ids`, qui déclenche leur notification.
    #[serde(default)]
    pub user_ids: Vec<String>,
    /// « @room » : tout le salon, si l'auteur en a le droit (le serveur vérifie).
    #[serde(default)]
    pub room: bool,
}

/// Contenu d'un message écrit en Markdown. Sans mention, le texte brut est le
/// Markdown tapé. Avec des mentions, comme Element : le texte brut garde
/// « @Nom », et le HTML a les liens vers les personnes.
///
/// `m.mentions` part toujours, vide quand personne n'est cité (#1843). Sans lui,
/// les anciennes règles de notification liraient le texte : « @room » dans du
/// code préviendrait tout le canal.
pub(crate) fn message_content(
    body: String,
    mentions: Option<OutgoingMentions>,
) -> Result<RoomMessageEventContentWithoutRelation> {
    let (plain, formatted, cited) = written(body, mentions)?;
    let mut text = TextMessageEventContent::plain(plain);
    text.formatted = formatted;
    Ok(RoomMessageEventContentWithoutRelation::new(MessageType::Text(text)).add_mentions(cited))
}

/// Contenu d'une action (« /me », #742), aux mêmes règles qu'un message.
pub(crate) fn emote_content(
    body: String,
    mentions: Option<OutgoingMentions>,
) -> Result<RoomMessageEventContentWithoutRelation> {
    let (plain, formatted, cited) = written(body, mentions)?;
    let mut emote = EmoteMessageEventContent::plain(plain);
    emote.formatted = formatted;
    Ok(RoomMessageEventContentWithoutRelation::new(MessageType::Emote(emote)).add_mentions(cited))
}

/// Le texte brut, le HTML et les personnes citées d'un texte en Markdown.
fn written(body: String, mentions: Option<OutgoingMentions>) -> Result<(String, Option<FormattedBody>, Mentions)> {
    let formatted = FormattedBody::markdown(&body);
    let Some(mentions) = mentions else { return Ok((body, formatted, Mentions::new())) };
    let mut user_ids = Vec::with_capacity(mentions.user_ids.len());
    for id in &mentions.user_ids {
        user_ids.push(UserId::parse(id)?);
    }
    let mut cited = Mentions::with_user_ids(user_ids);
    cited.room = mentions.room;
    Ok((mentions.plain, formatted, cited))
}

/// Au-delà, la réponse à un message que l'appareil n'a pas gardé est refusée (#1631) : le SDK
/// insiste un quart d'heure, et les messages suivants attendent leur tour.
const REPLY_PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 15 });

/// Ce contenu, en réponse à un message du salon.
pub(super) async fn replying(
    room: &Room,
    content: RoomMessageEventContentWithoutRelation,
    event_id: OwnedEventId,
    enforce_thread: EnforceThread,
) -> Result<RoomMessageEventContent> {
    let reply = Reply { event_id, enforce_thread, add_mentions: AddMentions::Yes };
    tokio::time::timeout(REPLY_PATIENCE, room.make_reply_event(content, reply))
        .await
        .map_err(|_| anyhow!("le serveur n'a pas donné à temps le message cité. Réessayez dans un moment."))?
        .context("réponse au message cité")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(content: &RoomMessageEventContentWithoutRelation) -> (&str, Option<&str>) {
        let MessageType::Text(text) = &content.msgtype else { panic!("message texte attendu") };
        (&text.body, text.formatted.as_ref().map(|f| f.body.as_str()))
    }

    #[test]
    fn without_mentions_the_body_stays_the_markdown() {
        let content = message_content("**Réunion** à 10 h".into(), None).unwrap();
        let (body, html) = text(&content);
        assert_eq!(body, "**Réunion** à 10 h");
        assert!(html.is_some_and(|html| html.contains("<strong>Réunion</strong>")));
        assert!(content.mentions.is_some_and(|cited| cited.user_ids.is_empty() && !cited.room));
    }

    /// Dans du code, la page ne compte pas « @room » comme une mention : le champ part vide, et les
    /// anciennes règles de notification ne lisent pas le texte (#1843).
    #[test]
    fn a_room_mention_in_code_notifies_nobody() {
        for content in [message_content("`@room`".into(), None), emote_content("explique `@room`".into(), None)] {
            let sent = serde_json::to_value(content.unwrap()).unwrap();
            assert_eq!(sent["m.mentions"], serde_json::json!({}), "{sent}");
        }
    }

    #[test]
    fn an_action_keeps_its_mentions() {
        let mentions = OutgoingMentions { plain: "prévient @room".into(), user_ids: vec![], room: true };
        let content = emote_content("prévient @room".into(), Some(mentions)).unwrap();
        let sent = serde_json::to_value(content).unwrap();
        assert_eq!((&sent["msgtype"], &sent["body"]), (&"m.emote".into(), &"prévient @room".into()), "{sent}");
        assert_eq!(sent["m.mentions"], serde_json::json!({ "room": true }), "{sent}");
    }

    #[test]
    fn a_mention_links_the_person_and_notifies_her() {
        let mentions = OutgoingMentions {
            plain: "@Alice Martin tu peux relire ?".into(),
            user_ids: vec!["@alice:example.org".into()],
            room: false,
        };
        let markdown = "[Alice Martin](<https://matrix.to/#/@alice:example.org>) tu peux relire ?";
        let content = message_content(markdown.into(), Some(mentions)).unwrap();
        let (body, html) = text(&content);
        assert_eq!(body, "@Alice Martin tu peux relire ?");
        assert!(
            html.is_some_and(
                |html| html.contains(r#"<a href="https://matrix.to/#/@alice:example.org">Alice Martin</a>"#)
            ),
            "{html:?}"
        );
        let cited = content.mentions.expect("m.mentions");
        assert_eq!(cited.user_ids.iter().map(|id| id.as_str()).collect::<Vec<_>>(), ["@alice:example.org"]);
        assert!(!cited.room);
    }

    #[test]
    fn room_mention_without_link_stays_plain_text() {
        let mentions = OutgoingMentions { plain: "@room réunion à 14 h".into(), user_ids: vec![], room: true };
        let content = message_content("@room réunion à 14 h".into(), Some(mentions)).unwrap();
        assert_eq!(text(&content), ("@room réunion à 14 h", None));
        let cited = content.mentions.expect("m.mentions");
        assert!(cited.room && cited.user_ids.is_empty());
    }

    #[test]
    fn a_malformed_user_id_is_refused() {
        let mentions = OutgoingMentions { plain: "@Alice".into(), user_ids: vec!["alice".into()], room: false };
        assert!(message_content("@Alice".into(), Some(mentions)).is_err());
    }
}
