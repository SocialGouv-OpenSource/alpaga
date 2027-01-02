//! Un envoi refusé ne bloque plus les suivants du salon (#1940).
//!
//! La file d'envoi du SDK (matrix-sdk 0.20.1) garde l'ordre : elle n'envoie que sa première
//! demande. Refusée, celle-ci reste en tête, et rien de ce qui suit ne part plus. Le moteur la
//! dégage donc :
//! - un **message** refusé passe derrière ceux qui attendent. Il garde son identifiant : sa ligne
//!   reste dans le canal, avec « Échec de l'envoi », et l'agent le renvoie ou le supprime ;
//! - une **réaction**, un **vote** ou une **clôture** refusés sortent de la file, et un bandeau le
//!   dit : rien ne les montrerait dans le canal ;
//! - une **modification** et une **suppression** ont leur suivi (`edits.rs`), qui les retire. Il
//!   s'arrête avec l'app : au lancement, ce qu'il a laissé est retiré ici.
//!
//! Au lancement, ce qu'une ancienne version retenait derrière un refus part s'il a moins d'un jour.
//! Plus ancien, un message passe en échec : il pourrait ne plus avoir de sens, l'agent décide.
//!
//! Le SDK ne sait pas déplacer une demande. Le moteur la retire de la base et l'y remet, la file en
//! pause. Une copie, dans la même base, la rend si l'app s'arrête entre les deux. Elle porte le
//! texte du message, et le SDK ne chiffre pas ces valeurs-là : elle l'est ici, comme dans `saved.rs`.

use std::{collections::HashMap, time::Duration};

use matrix_sdk::{
    Client, QueueWedgeError, Room,
    ruma::{MilliSecondsSinceUnixEpoch, OwnedRoomId, OwnedTransactionId, RoomId},
    send_queue::{LocalEcho, LocalEchoContent, SendHandle},
    store::QueuedRequestKind,
};
use matrix_sdk_store_encryption::StoreCipher;
use matrix_sdk_ui::timeline::EventSendState;
use serde::{Deserialize, Serialize};
#[cfg(test)]
use tokio::sync::Notify;

use super::{Arc, Context, MatrixService, Result, anyhow, reminders::now_ms, saved::LocalBase, sending};

/// Retenu plus longtemps, un message ne part plus sans l'agent.
const OLD: Duration = Duration::from_secs(24 * 3600);

/// La demande en cours de déplacement.
const MOVING_KEY: &[u8] = b"alpaga.envoi.deplace";

#[derive(Serialize, Deserialize)]
struct Moving {
    room_id: OwnedRoomId,
    transaction_id: OwnedTransactionId,
    created_at: MilliSecondsSinceUnixEpoch,
    kind: QueuedRequestKind,
    priority: usize,
    error: QueueWedgeError,
}

/// Ce que l'agent doit savoir du lancement. Dit en une fois, plus tard : la page n'écoute pas encore.
#[derive(Default)]
struct Held {
    /// Salons où d'anciens messages sont passés en échec.
    old: Vec<String>,
    dropped: Vec<String>,
}

impl Held {
    fn told(mut self) -> Option<String> {
        if let Some(first) = self.old.first() {
            let others = match self.old.len() - 1 {
                0 => String::new(),
                1 => " et un autre canal".to_owned(),
                n => format!(" et {n}\u{a0}autres canaux"),
            };
            self.dropped.push(format!(
                "Des messages de plus d’un jour ne sont pas partis dans «\u{a0}{first}\u{a0}»{others}\u{a0}: renvoyez-les ou supprimez-les."
            ));
        }
        (!self.dropped.is_empty()).then(|| self.dropped.join(" "))
    }
}

/// Ce que devient une demande refusée.
#[derive(Debug, PartialEq)]
enum Refused {
    /// Gardé en échec, derrière les autres.
    Message,
    /// Suivie par `edits.rs`. Le bandeau, si elle date d'avant le lancement.
    Change(&'static str),
    /// Retirée, avec ce bandeau.
    Dropped(&'static str),
}

fn refused(kind: &str, content: &str) -> Refused {
    if sending::new_message(kind, content) {
        return Refused::Message;
    }
    match kind {
        "m.room.message" => Refused::Change("Une modification n’a pas pu être envoyée"),
        "m.reaction" => Refused::Dropped("Réaction non envoyée"),
        "m.poll.response" | "org.matrix.msc3381.poll.response" => Refused::Dropped("Vote non envoyé"),
        "m.poll.end" | "org.matrix.msc3381.poll.end" => Refused::Dropped("Clôture du sondage non envoyée"),
        // Jamais bloquant ni muet, même pour une sorte que l'app enverrait un jour.
        _ => Refused::Dropped("Envoi refusé"),
    }
}

/// Cette demande est refusée : ce qu'elle devient, et de quoi la retirer.
fn refusal(echo: LocalEcho) -> Option<(OwnedTransactionId, Refused, SendHandle)> {
    let (sort, error, handle) = match echo.content {
        LocalEchoContent::Event { serialized_event, send_handle, send_error } => {
            let (content, kind) = serialized_event.raw();
            (refused(kind, content.json().get()), send_error, send_handle)
        }
        LocalEchoContent::Redaction { send_handle, send_error, .. } => {
            (Refused::Change("Une suppression n’a pas pu être envoyée"), send_error, send_handle)
        }
        LocalEchoContent::React { .. } => return None,
    };
    match error? {
        // La session se ferme : ce n'est pas un refus de ce message.
        QueueWedgeError::ExpiredAccessToken => None,
        _ => Some((echo.transaction_id, sort, handle)),
    }
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn message_resend(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    thread_root: Option<String>,
    id: String,
) -> Result<(), String> {
    service.resend_message(&room_id, thread_root.as_deref(), &id).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn message_discard(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    thread_root: Option<String>,
    id: String,
) -> Result<(), String> {
    service.discard_message(&room_id, thread_root.as_deref(), &id).await.map_err(crate::fail)
}

impl MatrixService {
    /// Renvoie un message refusé. `id` : celui de sa ligne, dans le canal ou le fil.
    pub async fn resend_message(self: &Arc<Self>, room_id: &str, thread_root: Option<&str>, id: &str) -> Result<()> {
        let _one = self.unsent_moves.lock().await;
        let (room, handle) = self.failed(room_id, thread_root, id).await?;
        handle.unwedge().await.context("renvoi du message")?;
        self.wake(&room).await;
        Ok(())
    }

    /// Supprime un message refusé : il n'a jamais quitté l'appareil.
    pub async fn discard_message(self: &Arc<Self>, room_id: &str, thread_root: Option<&str>, id: &str) -> Result<()> {
        let _one = self.unsent_moves.lock().await;
        let (_, handle) = self.failed(room_id, thread_root, id).await?;
        anyhow::ensure!(handle.abort().await.context("suppression du message")?, "ce message vient de partir.");
        Ok(())
    }

    async fn failed(
        self: &Arc<Self>,
        room_id: &str,
        thread_root: Option<&str>,
        id: &str,
    ) -> Result<(Room, SendHandle)> {
        let timeline = self.timeline(room_id, thread_root).await?;
        let items = timeline.items().await;
        let handle = items
            .iter()
            .filter(|item| item.unique_id().0 == id)
            .filter_map(|item| item.as_event())
            .filter(|event| matches!(event.send_state(), Some(EventSendState::SendingFailed { .. })))
            .find_map(|event| event.local_echo_send_handle())
            .ok_or_else(|| anyhow!("ce message n’est plus en échec."))?;
        Ok((timeline.room().clone(), handle))
    }

    /// Au lancement, avant que la page puisse ouvrir un canal. Rend ce qu'il faudra dire à l'agent.
    pub(super) async fn unblock_at_start(&self, base: &LocalBase) -> Option<String> {
        if let Err(e) = self.put_back(base).await {
            tracing::warn!("message refusé pas remis dans la file : {e:#}");
        }
        let mut held = Held::default();
        for room_id in waiting_rooms(&base.client).await {
            self.unblock_room(base, &room_id, Some(&mut held)).await;
        }
        held.told()
    }

    /// Tous les salons qui ont quelque chose à envoyer.
    pub(super) async fn unblock_all(self: Arc<Self>, base: LocalBase) {
        for room_id in waiting_rooms(&base.client).await {
            self.unblock(&base, &room_id).await;
        }
    }

    /// Dégage les envois refusés qui en bloquent d'autres dans ce salon. Voir le haut du module.
    pub(super) async fn unblock(&self, base: &LocalBase, room_id: &RoomId) {
        self.unblock_room(base, room_id, None).await;
    }

    async fn unblock_room(&self, base: &LocalBase, room_id: &RoomId, starting: Option<&mut Held>) {
        let _one = self.unsent_moves.lock().await;
        let Some(room) = base.client.get_room(room_id) else { return };
        if let Err(e) = self.clear_way(base, &room, starting).await {
            tracing::warn!("envoi refusé toujours en tête de la file : {e:#}");
        }
    }

    async fn clear_way(&self, base: &LocalBase, room: &Room, mut starting: Option<&mut Held>) -> Result<()> {
        let client = &base.client;
        // Avant de dégager quoi que ce soit : ce qui est trop vieux ne doit pas partir.
        if let Some(held) = starting.as_deref_mut()
            && hold_old(client, room.room_id()).await?
        {
            held.old.push(sending::named(room));
        }
        let (echoes, _) = room.send_queue().subscribe().await?;
        let mut messages = HashMap::new();
        for (transaction_id, sort, handle) in echoes.into_iter().filter_map(refusal) {
            match sort {
                Refused::Message => {
                    messages.insert(transaction_id, handle);
                }
                Refused::Change(_) if starting.is_none() => {}
                Refused::Change(what) | Refused::Dropped(what) => {
                    if !handle.abort().await? {
                        continue;
                    }
                    let said = format!("{what} dans «\u{a0}{}\u{a0}».", sending::named(room));
                    match starting.as_deref_mut() {
                        Some(held) => held.dropped.push(said),
                        None => self.notice(&said),
                    }
                }
            }
        }
        if messages.is_empty() {
            return Ok(());
        }

        let store = client.state_store();
        let requests = store.load_send_queue_requests(room.room_id()).await?;
        // Ce qui précède le dernier envoi en attente. Un refusé n'y est pas toujours en tête : devant
        // lui, un envoi peut être en cours, et rien ne le dégagerait une fois celui-ci parti (#2038).
        let ahead = requests.iter().rposition(|request| request.error.is_none()).unwrap_or(0);
        if requests.iter().take(ahead).all(|request| request.error.is_none()) {
            return Ok(());
        }
        // Avant la pause : l'ouverture de la clé est lente.
        let cipher = self.device_cipher(base).await?;
        // Personne ne relance la file avant la fin : reposé, un refusé n'est marqué refusé qu'ensuite.
        let _still = self.queue_pause.lock().await;
        let queue = room.send_queue();
        let enabled = queue.is_enabled();
        queue.set_enabled(false);
        let mut moved = Ok(());
        for request in requests.into_iter().take(ahead) {
            if !messages.contains_key(&request.transaction_id) {
                continue;
            }
            let Some(error) = request.error else { continue };
            let moving = Moving {
                room_id: room.room_id().to_owned(),
                transaction_id: request.transaction_id,
                created_at: request.created_at,
                kind: request.kind,
                priority: request.priority,
                error,
            };
            moved = move_behind(client, &cipher, moving).await;
            if moved.is_err() {
                break;
            }
        }
        if enabled {
            queue.set_enabled(true);
        }
        moved
    }

    /// L'app s'est arrêtée pendant un déplacement : la demande retrouve la file.
    async fn put_back(&self, base: &LocalBase) -> Result<()> {
        let _one = self.unsent_moves.lock().await;
        let client = &base.client;
        let store = client.state_store();
        let Some(kept) = store.get_custom_value(MOVING_KEY).await? else { return Ok(()) };
        let moving: Moving = self.device_cipher(base).await?.decrypt_value(&kept).context("déchiffrement")?;
        let requests = store.load_send_queue_requests(&moving.room_id).await?;
        match requests.iter().find(|request| request.transaction_id == moving.transaction_id) {
            None => insert(client, &moving).await?,
            // Reposée, pas encore marquée : sans cela, elle repartirait sans l'agent (#2020).
            Some(request) if request.error.is_none() => {
                let refused = Some(moving.error);
                store.update_send_queue_request_status(&moving.room_id, &moving.transaction_id, refused).await?;
            }
            Some(_) => {}
        }
        store.remove_custom_value(MOVING_KEY).await?;
        Ok(())
    }
}

async fn waiting_rooms(client: &Client) -> Vec<OwnedRoomId> {
    client.state_store().load_rooms_with_unsent_requests().await.unwrap_or_else(|e| {
        tracing::warn!("salons avec un envoi en attente illisibles : {e}");
        Vec::new()
    })
}

/// Passe en échec les messages trop vieux qu'un refus retenait. Vrai s'il y en a. Une file sans
/// refus n'est pas concernée : un message écrit hors ligne part au retour du réseau, même tard.
async fn hold_old(client: &Client, room_id: &RoomId) -> Result<bool> {
    let store = client.state_store();
    let requests = store.load_send_queue_requests(room_id).await?;
    match requests.first().and_then(|first| first.error.as_ref()) {
        None | Some(QueueWedgeError::ExpiredAccessToken) => return Ok(false),
        Some(_) => {}
    }
    let limit = now_ms().saturating_sub(OLD.as_millis() as u64);
    let mut held = false;
    for request in requests.iter().filter(|request| request.error.is_none()) {
        let is_message = request.as_event().is_some_and(|content| {
            let (content, kind) = content.raw();
            sending::new_message(kind, content.json().get())
        });
        if is_message && u64::from(request.created_at.0) < limit {
            let error = QueueWedgeError::GenericApiError { msg: "retenu plus d'un jour derrière un refus".into() };
            store.update_send_queue_request_status(room_id, &request.transaction_id, Some(error)).await?;
            held = true;
        }
    }
    Ok(held)
}

/// Remet cette demande refusée en fin de file.
async fn move_behind(client: &Client, cipher: &StoreCipher, moving: Moving) -> Result<()> {
    let store = client.state_store();
    store.set_custom_value_no_read(MOVING_KEY, cipher.encrypt_value(&moving)?).await?;
    store.remove_send_queue_request(&moving.room_id, &moving.transaction_id).await?;
    insert(client, &moving).await?;
    store.remove_custom_value(MOVING_KEY).await?;
    Ok(())
}

async fn insert(client: &Client, moving: &Moving) -> Result<()> {
    let Moving { room_id, transaction_id, created_at, kind, priority, error } = moving;
    let store = client.state_store();
    store.save_send_queue_request(room_id, transaction_id.clone(), *created_at, kind.clone(), *priority).await?;
    #[cfg(test)]
    stopped_between_writes(transaction_id).await;
    store.update_send_queue_request_status(room_id, transaction_id, Some(error.clone())).await?;
    Ok(())
}

/// Arrête le prochain déplacement de cette demande entre ses deux écritures : reposée dans la file,
/// pas encore marquée refusée. Le premier signal dit qu'il y est, le second le laisse finir.
#[cfg(test)]
pub(super) fn stop_between_writes(id: OwnedTransactionId) -> (Arc<Notify>, Arc<Notify>) {
    let signals = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    BETWEEN_WRITES.lock().unwrap().insert(id, signals.clone());
    signals
}

#[cfg(test)]
static BETWEEN_WRITES: std::sync::LazyLock<Stops> = std::sync::LazyLock::new(Stops::default);

#[cfg(test)]
type Stops = std::sync::Mutex<HashMap<OwnedTransactionId, (Arc<Notify>, Arc<Notify>)>>;

#[cfg(test)]
async fn stopped_between_writes(id: &OwnedTransactionId) {
    let signals = BETWEEN_WRITES.lock().unwrap().remove(id);
    if let Some((reached, resume)) = signals {
        reached.notify_one();
        resume.notified().await;
    }
}

/// L'app s'arrête juste après avoir retiré la première demande du salon. `put_back` : juste après
/// l'avoir reposée, pas encore marquée refusée.
#[cfg(test)]
pub(super) async fn stop_while_moving(service: &MatrixService, base: &LocalBase, room_id: &RoomId, put_back: bool) {
    let store = base.client.state_store();
    let request = store.load_send_queue_requests(room_id).await.unwrap().remove(0);
    let moving = Moving {
        room_id: room_id.to_owned(),
        transaction_id: request.transaction_id,
        created_at: request.created_at,
        kind: request.kind,
        priority: request.priority,
        error: request.error.unwrap(),
    };
    let copy = service.device_cipher(base).await.unwrap().encrypt_value(&moving).unwrap();
    store.set_custom_value_no_read(MOVING_KEY, copy).await.unwrap();
    store.remove_send_queue_request(room_id, &moving.transaction_id).await.unwrap();
    if put_back {
        let Moving { transaction_id, created_at, kind, priority, .. } = moving;
        store.save_send_queue_request(room_id, transaction_id, created_at, kind, priority).await.unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_becomes_of_a_refused_request() {
        let edit = r#"{"m.relates_to":{"rel_type":"m.replace","event_id":"$a"}}"#;
        assert_eq!(refused("m.room.message", "{}"), Refused::Message);
        assert_eq!(refused("org.matrix.msc3381.poll.start", "{}"), Refused::Message);
        assert!(matches!(refused("m.room.message", edit), Refused::Change(_)));
        assert!(matches!(refused("m.reaction", "{}"), Refused::Dropped(_)));
        assert!(matches!(refused("org.matrix.msc3381.poll.response", "{}"), Refused::Dropped(_)));
    }
}
