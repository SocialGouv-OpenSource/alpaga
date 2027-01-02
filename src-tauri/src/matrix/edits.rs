//! Modifier et supprimer des messages, selon les droits du salon.
//!
//! Les deux partent par la file d'envoi du salon, et la timeline du SDK montre
//! le changement aussitôt (écho local). Pour un message déjà sur le serveur, le
//! moteur suit ensuite la requête jusqu'à sa réponse (#158). S'il la refuse
//! (droits retirés, salon en lecture seule…), la requête est annulée : le
//! message s'affiche de nouveau tel qu'il était, et l'interface reçoit une
//! erreur. Une requête refusée bloque toute la file du salon : l'annuler la
//! débloque aussi.

use std::time::Duration;

use futures_util::{StreamExt, pin_mut};
use matrix_sdk::{
    room::edit::EditedContent,
    ruma::events::room::message::MessageType,
    send_queue::{LocalEcho, LocalEchoContent, RoomSendQueue, RoomSendQueueUpdate, SendHandle},
};
use matrix_sdk_ui::timeline::{EventTimelineItem, Timeline};
use serde::Serialize;
use tokio::sync::broadcast::{Receiver, error::RecvError};

use super::{
    Arc, Context, EventId, MatrixService, OwnedEventId, Result, RoomId, TimelineEventItemId, anyhow,
    compose::{OutgoingMentions, emote_content, message_content},
    room_levels,
};

/// Temps laissé au serveur pour répondre avant de rendre la main à l'interface.
/// Au-delà (file en pause, requête qui attend son tour), le suivi continue en
/// arrière-plan, et un refus s'affiche dans un bandeau.
const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// Temps laissé à la timeline pour retirer un changement annulé.
const RESTORE_WAIT: Duration = Duration::from_secs(2);

/// Changement apporté à un message déjà sur le serveur.
#[derive(Clone, Copy)]
enum Change {
    Edit,
    Redaction,
}

impl Change {
    /// Erreur rendue à l'interface quand le serveur refuse pendant qu'elle
    /// attend. Pour une modification, elle la préfixe de « Modification non
    /// enregistrée : ».
    fn refused(self) -> &'static str {
        match self {
            Change::Edit => "le serveur l'a refusée.",
            Change::Redaction => "Le serveur a refusé la suppression. Le message reste affiché.",
        }
    }

    /// Bandeau quand le refus arrive plus tard.
    fn refused_later(self) -> &'static str {
        match self {
            Change::Edit => "Le serveur a refusé la modification\u{a0}: le message est rétabli.",
            Change::Redaction => "Le serveur a refusé la suppression\u{a0}: le message est rétabli.",
        }
    }
}

/// Ce que l'utilisateur peut supprimer dans un salon, d'après ses niveaux de pouvoir.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomRights {
    /// Ses propres messages : presque partout, sauf dans un salon en lecture seule.
    pub can_redact_own: bool,
    /// Les messages des autres : les modérateurs et les administrateurs.
    pub can_redact_others: bool,
}

#[cfg(not(sans_tauri))]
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

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn message_redact(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    thread_root: Option<String>,
    event_id: String,
) -> Result<(), String> {
    service.inner().clone().redact_message(room_id, thread_root, event_id).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn room_rights(service: tauri::State<'_, Arc<MatrixService>>, room_id: String) -> Result<RoomRights, String> {
    service.inner().clone().room_rights(room_id).await.map_err(crate::fail)
}

impl MatrixService {
    /// Remplace le texte d'un de ses messages, en Markdown et avec ses mentions
    /// comme à l'envoi. Le message est cherché dans la timeline où il est
    /// affiché : le canal, ou le fil (`thread_root`). Une action (« /me ») en
    /// reste une (#1915). Le SDK ne notifie que les personnes ajoutées par la
    /// modification.
    pub async fn edit_message(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        event_id: String,
        body: String,
        mentions: Option<OutgoingMentions>,
    ) -> Result<()> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        let event_id = EventId::parse(&event_id)?;
        let item = timeline.item_by_event_id(&event_id).await;
        let content = match item.as_ref().and_then(|item| item.content().as_message()).map(|message| message.msgtype())
        {
            Some(MessageType::Emote(_)) => emote_content(body, mentions)?,
            _ => message_content(body, mentions)?,
        };
        let content = EditedContent::RoomMessage(content);
        let Some(item) = item.filter(on_server) else {
            // Pas encore parti : le SDK modifie la requête en file.
            timeline.edit(&TimelineEventItemId::EventId(event_id), content).await.context("modification du message")?;
            return Ok(());
        };
        let room = timeline.room();
        let (_, updates) = room.send_queue().subscribe().await.context("modification du message")?;
        let edit = room.make_edit_event(&event_id, content).await.context("modification du message")?;
        let handle = timeline.send(edit).await.context("modification du message")?;
        self.follow(timeline, &item, event_id, handle, updates, Change::Edit).await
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
        let event_id = EventId::parse(&event_id)?;
        let Some(item) = timeline.item_by_event_id(&event_id).await.filter(on_server) else {
            // Pas encore parti : le SDK annule son envoi.
            timeline.redact(&TimelineEventItemId::EventId(event_id), None).await.context("suppression du message")?;
            return Ok(());
        };
        let queue = timeline.room().send_queue();
        let (_, updates) = queue.subscribe().await.context("suppression du message")?;
        let handle = queue.redact(event_id.clone(), None).await.context("suppression du message")?;
        self.follow(timeline, &item, event_id, handle, updates, Change::Redaction).await
    }

    /// Suit la requête jusqu'à la réponse du serveur : voir le haut du module.
    async fn follow(
        self: Arc<Self>,
        timeline: Arc<Timeline>,
        item: &EventTimelineItem,
        event_id: OwnedEventId,
        handle: SendHandle,
        mut updates: Receiver<RoomSendQueueUpdate>,
        change: Change,
    ) -> Result<()> {
        let before = shown(item);
        let queue = timeline.room().send_queue();
        match tokio::time::timeout(ANSWER_WAIT, refused(&queue, &handle, &mut updates)).await {
            Ok(false) => Ok(()),
            Ok(true) => {
                restore(&timeline, &handle, &event_id, &before).await;
                Err(anyhow!(change.refused()))
            }
            Err(_) => {
                let service = self.clone();
                let task = tauri::async_runtime::spawn(async move {
                    if refused(&queue, &handle, &mut updates).await {
                        restore(&timeline, &handle, &event_id, &before).await;
                        service.notice(change.refused_later());
                    }
                });
                // Arrêté à la déconnexion, avec les autres tâches de la session.
                match self.active.lock().await.as_mut() {
                    Some(active) => active.tasks.push(task),
                    None => task.abort(),
                }
                Ok(())
            }
        }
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

/// Le message est déjà sur le serveur. Sinon, c'est un écho local (pas encore
/// parti), et le SDK s'en charge, comme d'un message absent de la timeline.
fn on_server(item: &EventTimelineItem) -> bool {
    !item.is_local_echo()
}

/// Texte affiché du message ; `None` s'il est supprimé.
fn shown(item: &EventTimelineItem) -> Option<String> {
    item.content().as_message().map(|message| message.body().to_owned())
}

/// Attend la réponse du serveur à la requête : `true` s'il la refuse. Une
/// erreur passagère (réseau, serveur indisponible) laisse la requête en file :
/// le suivi continue jusqu'au nouvel essai.
async fn refused(queue: &RoomSendQueue, handle: &SendHandle, updates: &mut Receiver<RoomSendQueueUpdate>) -> bool {
    let ours = handle.transaction_id();
    loop {
        match updates.recv().await {
            Ok(
                RoomSendQueueUpdate::SentEvent { transaction_id, .. }
                | RoomSendQueueUpdate::CancelledLocalEvent { transaction_id },
            ) if transaction_id == ours => return false,
            Ok(RoomSendQueueUpdate::SendError { transaction_id, is_recoverable: false, .. })
                if transaction_id == ours =>
            {
                return true;
            }
            Ok(_) => {}
            // Des nouvelles perdues : l'état de la requête se lit dans la file.
            Err(RecvError::Lagged(_)) => match queue.subscribe().await {
                Ok((echoes, _)) => match echoes.iter().find(|echo| echo.transaction_id == ours) {
                    // Plus en file : envoyée ou annulée.
                    None => return false,
                    Some(echo) if wedged(echo) => return true,
                    Some(_) => {}
                },
                Err(_) => return false,
            },
            Err(RecvError::Closed) => return false,
        }
    }
}

/// Requête refusée par le serveur, restée en file.
fn wedged(echo: &LocalEcho) -> bool {
    matches!(
        &echo.content,
        LocalEchoContent::Event { send_error: Some(_), .. } | LocalEchoContent::Redaction { send_error: Some(_), .. }
    )
}

/// Annule la requête refusée, puis attend (2 s au plus) que la timeline
/// affiche de nouveau le message tel qu'il était.
async fn restore(timeline: &Timeline, handle: &SendHandle, event_id: &EventId, before: &Option<String>) {
    let (_, changes) = timeline.subscribe().await;
    pin_mut!(changes);
    match handle.abort().await {
        Ok(true) => {}
        Ok(false) => return,
        Err(e) => {
            tracing::warn!("requête refusée impossible à retirer de la file : {e}");
            return;
        }
    }
    let restored = async {
        while timeline.item_by_event_id(event_id).await.map(|item| shown(&item)).as_ref() != Some(before) {
            if changes.next().await.is_none() {
                break;
            }
        }
    };
    let _ = tokio::time::timeout(RESTORE_WAIT, restored).await;
}
