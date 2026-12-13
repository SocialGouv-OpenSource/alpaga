//! Modifier et supprimer des messages, selon les droits du salon.
//!
//! Les deux passent par la timeline du SDK : elle montre le changement aussitôt
//! (écho local), puis l'envoie par la file d'envoi du salon.

use matrix_sdk::room::edit::EditedContent;
use serde::Serialize;

use super::{
    Arc, Context, EventId, MatrixService, Result, RoomId, TimelineEventItemId,
    compose::{OutgoingMentions, message_content},
    room_levels,
};

/// Ce que l'utilisateur peut supprimer dans un salon, d'après ses niveaux de pouvoir.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomRights {
    /// Ses propres messages : presque partout, sauf dans un salon en lecture seule.
    pub can_redact_own: bool,
    /// Les messages des autres : les modérateurs et les administrateurs.
    pub can_redact_others: bool,
}

#[tauri::command]
pub async fn message_edit(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    thread_root: Option<String>,
    event_id: String,
    body: String,
    mentions: Option<OutgoingMentions>,
) -> Result<(), String> {
    service.inner().clone().edit_message(room_id, thread_root, event_id, body, mentions).await.map_err(crate::fail)
}

#[tauri::command]
pub async fn message_redact(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    thread_root: Option<String>,
    event_id: String,
) -> Result<(), String> {
    service.inner().clone().redact_message(room_id, thread_root, event_id).await.map_err(crate::fail)
}

#[tauri::command]
pub async fn room_rights(service: tauri::State<'_, Arc<MatrixService>>, room_id: String) -> Result<RoomRights, String> {
    service.inner().clone().room_rights(room_id).await.map_err(crate::fail)
}

impl MatrixService {
    /// Remplace le texte d'un de ses messages, en Markdown et avec ses mentions
    /// comme à l'envoi. Le message est cherché dans la timeline où il est
    /// affiché : le canal, ou le fil (`thread_root`). Le SDK ne notifie que les
    /// personnes ajoutées par la modification.
    pub async fn edit_message(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        event_id: String,
        body: String,
        mentions: Option<OutgoingMentions>,
    ) -> Result<()> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        let item = TimelineEventItemId::EventId(EventId::parse(&event_id)?);
        let content = EditedContent::RoomMessage(message_content(body, mentions)?);
        timeline.edit(&item, content).await.context("modification du message")?;
        Ok(())
    }

    /// Supprime un message pour tout le monde (rédaction Matrix) : le sien ou,
    /// pour un modérateur, celui d'un autre.
    pub async fn redact_message(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        event_id: String,
    ) -> Result<()> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        let item = TimelineEventItemId::EventId(EventId::parse(&event_id)?);
        timeline.redact(&item, None).await.context("suppression du message")?;
        Ok(())
    }

    /// Droits illisibles : on laisse supprimer ses propres messages, le serveur
    /// tranchera ; pas ceux des autres.
    pub async fn room_rights(self: Arc<Self>, room_id: String) -> Result<RoomRights> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("canal inconnu")?;
        let own = room.own_user_id();
        let levels = room_levels(&room).await;
        Ok(RoomRights {
            can_redact_own: levels.as_ref().is_none_or(|levels| levels.user_can_redact_own_event(own)),
            can_redact_others: levels.as_ref().is_some_and(|levels| levels.user_can_redact_event_of_other(own)),
        })
    }
}
