//! Mentions récentes (#629) : le journal des messages qui mentionnent
//! l'utilisateur, tous canaux confondus, comme le bouton « @ » de Mattermost.
//!
//! Le serveur ne sait pas les lister : dans un salon chiffré, il ne voit ni le
//! texte ni les personnes mentionnées (`GET /notifications?only=highlight` ne
//! rend que les salons en clair). Le SDK, lui, évalue les règles du compte sur
//! chaque message déchiffré, pour les bannières. Le moteur garde ici les
//! derniers messages qu'il a jugés « highlight » (mention, mot-clé, @room).
//!
//! Le journal reste sur l'appareil, chiffré comme les détails des messages
//! enregistrés (`saved.rs`), et disparaît avec la base à la déconnexion.
//!
//! L'historique d'avant le journal vient, une fois par session, des
//! notifications du serveur (`GET /notifications`, sans `only`) : les messages
//! qu'il a notifiés, chiffrés compris, déchiffrés ici et jugés avec les mêmes
//! règles. Le serveur ne notifie pas les messages chiffrés d'un salon réglé
//! sur « mentions seulement » ou coupé : ceux-là manquent à l'historique.

use matrix_sdk::{
    Room,
    deserialized_responses::RawAnySyncOrStrippedTimelineEvent,
    ruma::{
        UInt,
        api::client::push::get_notifications,
        events::{AnySyncMessageLikeEvent, AnySyncTimelineEvent, room::encrypted::OriginalSyncRoomEncryptedEvent},
        push::Action,
        serde::Raw,
    },
    sync::Notification,
};
use serde_json::Value;

use super::{Arc, MatrixService, Result, saved::SavedMessage, threads};

/// Le journal, chiffré dans la base du compte.
pub(super) const MENTIONS_KEY: &[u8] = b"alpaga.mentions";
/// Mentions gardées : les plus récentes.
pub(super) const KEPT: usize = 200;
/// Attente avant de relire les notifications du serveur, après l'ouverture de
/// la session.
#[cfg(not(test))]
const BACKFILL_DELAY: std::time::Duration = std::time::Duration::from_secs(5);
/// Dans les essais, la reprise se lance à la main (`backfill_once`).
#[cfg(test)]
const BACKFILL_DELAY: std::time::Duration = std::time::Duration::from_secs(3600);

/// Longueur gardée du texte d'une mention, en caractères.
const BODY_CHARS: usize = 500;
/// Événement de l'interface : le journal a changé.
const MENTIONS_CHANGED: &str = "recent-mentions";
/// L'historique des notifications du serveur a été repris dans le journal.
pub(super) const BACKFILLED_KEY: &[u8] = b"alpaga.mentions.backfilled";
/// Notifications du serveur relues, par page, et pages au plus.
const BACKFILL_PAGE: u32 = 50;
const BACKFILL_PAGES: usize = 2;

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn mentions_list(service: tauri::State<'_, Arc<MatrixService>>) -> Result<Vec<SavedMessage>, String> {
    service.inner().clone().mentions_list().await.map_err(crate::fail)
}

impl MatrixService {
    /// Le journal, des plus récentes aux plus anciennes.
    pub async fn mentions_list(self: Arc<Self>) -> Result<Vec<SavedMessage>> {
        self.saved_store().await?.read_value(MENTIONS_KEY).await
    }

    /// Notification calculée par le SDK : un message qui mentionne
    /// l'utilisateur rejoint le journal, et l'interface reçoit la liste.
    pub(super) async fn record_mention(self: Arc<Self>, notification: Notification, room: Room) {
        if !notification.actions.iter().any(Action::is_highlight) {
            return;
        }
        let RawAnySyncOrStrippedTimelineEvent::Sync(raw) = &notification.event else { return };
        let Some(mention) = self.mention_of(raw, &room).await else { return };
        self.wait_for_session().await;
        if let Err(e) = self.keep_mentions(vec![mention]).await {
            tracing::warn!("mention pas gardée dans le journal : {e:#}");
        }
    }

    /// La synchronisation démarre juste avant que la session soit rangée : une
    /// mention reçue tout de suite attend qu'elle le soit, dix secondes au plus.
    async fn wait_for_session(&self) {
        for _ in 0..40 {
            if self.active.lock().await.is_some() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }

    /// Ajoute ces mentions au journal ; l'interface reçoit la liste si elle a changé.
    async fn keep_mentions(&self, mentions: Vec<SavedMessage>) -> Result<()> {
        let store = self.saved_store().await?;
        let mut list: Vec<SavedMessage> = store.read_value(MENTIONS_KEY).await?;
        let mut changed = false;
        for mention in mentions {
            if let Some(next) = add(list.clone(), mention) {
                list = next;
                changed = true;
            }
        }
        if changed {
            store.write_value(MENTIONS_KEY, &list).await?;
            let _ = self.app.emit(MENTIONS_CHANGED, list);
        }
        Ok(())
    }

    /// Reprend dans le journal, une fois par session, les mentions que le
    /// serveur a notifiées : les plus récentes, `BACKFILL_PAGES` pages au plus.
    pub(super) async fn backfill_mentions(self: Arc<Self>) {
        // Le temps que la première synchronisation fasse connaître les salons.
        tokio::time::sleep(BACKFILL_DELAY).await;
        match self.backfill_once().await {
            // Dans le journal du démarrage (#703).
            Ok(()) => super::startup::step("historique des mentions repris", ""),
            Err(e) => tracing::warn!("historique des mentions pas repris : {e:#}"),
        }
    }

    pub(super) async fn backfill_once(&self) -> Result<()> {
        let client = self.client().await?;
        let done = client.state_store().get_custom_value(BACKFILLED_KEY).await?;
        if done.is_some() {
            return Ok(());
        }
        let mut found = Vec::new();
        let mut from = None;
        for _ in 0..BACKFILL_PAGES {
            let mut request = get_notifications::v3::Request::new();
            request.from = from.take();
            request.limit = Some(UInt::from(BACKFILL_PAGE));
            // Facultative, et refusée par le pare-feu de certains serveurs (#735) :
            // deux essais au plus, et non la relance par défaut du SDK, qui
            // insiste 15 min sur une erreur 5xx. Elle reprendra au lancement suivant.
            let response = client.send(request).with_request_config(client.request_config().retry_limit(2)).await?;
            for notification in response.notifications {
                let Some(room) = client.get_room(&notification.room_id) else { continue };
                if let Some(mention) = self.notified_mention(&room, notification.event).await {
                    found.push(mention);
                }
            }
            match response.next_token {
                Some(next) => from = Some(next),
                None => break,
            }
        }
        tracing::info!("historique des mentions : {} repris", found.len());
        self.keep_mentions(found).await?;
        client.state_store().set_custom_value_no_read(BACKFILLED_KEY, vec![1]).await?;
        Ok(())
    }

    /// Un message notifié par le serveur, déchiffré s'il le faut, gardé s'il
    /// mentionne l'utilisateur selon les règles du compte, comme une bannière.
    async fn notified_mention(&self, room: &Room, raw: Raw<AnySyncTimelineEvent>) -> Option<SavedMessage> {
        let context = room.push_context().await.ok().flatten();
        let encrypted = raw.get_field::<String>("type").ok().flatten().as_deref() == Some("m.room.encrypted");
        let (raw, highlight) = if encrypted {
            let event = room
                .decrypt_event(raw.cast_ref_unchecked::<OriginalSyncRoomEncryptedEvent>(), context.as_ref())
                .await
                .ok()?;
            let highlight = event.push_actions().is_some_and(|actions| actions.iter().any(Action::is_highlight));
            (event.raw().clone(), highlight)
        } else {
            let highlight = match &context {
                Some(context) => context.for_event(&raw).await.iter().any(Action::is_highlight),
                None => false,
            };
            (raw, highlight)
        };
        if !highlight {
            return None;
        }
        self.mention_of(&raw, room).await
    }

    /// La mention telle que le panneau la montre : un message d'une autre
    /// personne, lisible, qui n'est pas une modification.
    async fn mention_of(&self, raw: &Raw<AnySyncTimelineEvent>, room: &Room) -> Option<SavedMessage> {
        let Ok(AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(event))) = raw.deserialize()
        else {
            return None;
        };
        if event.sender() == room.own_user_id() {
            return None;
        }
        let content = raw.get_field::<Value>("content").ok().flatten().unwrap_or_default();
        let relation = &content["m.relates_to"];
        // Une modification redit le message : il est déjà dans le journal, ou n'y entre pas.
        if relation["rel_type"] == "m.replace" {
            return None;
        }
        let thread_root =
            (relation["rel_type"] == "m.thread").then(|| relation["event_id"].as_str().map(str::to_owned)).flatten();
        let (kind, body) = threads::root_content(raw);
        if kind == "utd" || kind == "redacted" {
            return None;
        }
        let (sender_name, sender_avatar) = self.person(room, event.sender()).await;
        Some(SavedMessage {
            key: event.event_id().to_string(),
            room_id: room.room_id().to_string(),
            thread_root,
            sender: event.sender().to_string(),
            sender_name,
            sender_avatar,
            body: shortened(super::strip_reply_fallback(&body, relation["m.in_reply_to"].is_object())),
            ts: u64::from(event.origin_server_ts().0),
        })
    }
}

/// Le texte, coupé après `BODY_CHARS` caractères : le panneau n'en montre que le début.
fn shortened(body: &str) -> String {
    match body.char_indices().nth(BODY_CHARS) {
        Some((end, _)) => format!("{}…", body[..end].trim_end()),
        None => body.to_owned(),
    }
}

/// Le journal avec cette mention, du plus récent au plus ancien, `KEPT` au
/// plus. Rien s'il l'avait déjà (la synchronisation peut redonner un message).
fn add(mut list: Vec<SavedMessage>, mention: SavedMessage) -> Option<Vec<SavedMessage>> {
    if list.iter().any(|kept| kept.key == mention.key) {
        return None;
    }
    let at = list.iter().position(|kept| kept.ts < mention.ts).unwrap_or(list.len());
    list.insert(at, mention);
    list.truncate(KEPT);
    Some(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mention(key: &str, ts: u64) -> SavedMessage {
        SavedMessage {
            key: key.to_owned(),
            room_id: "!salon:exemple.fr".to_owned(),
            thread_root: None,
            sender: "@camille:exemple.fr".to_owned(),
            sender_name: "Camille".to_owned(),
            sender_avatar: None,
            body: format!("@moi {key}"),
            ts,
        }
    }

    #[test]
    fn le_journal_va_du_plus_recent_au_plus_ancien_sans_doublon() {
        let list = add(Vec::new(), mention("$b", 20)).unwrap();
        let list = add(list, mention("$c", 30)).unwrap();
        // Arrivée en retard (rattrapage après une coupure) : à sa place.
        let list = add(list, mention("$a", 10)).unwrap();
        let keys: Vec<&str> = list.iter().map(|m| m.key.as_str()).collect();
        assert_eq!(keys, ["$c", "$b", "$a"]);
        assert!(add(list, mention("$b", 20)).is_none(), "un message redonné n'est pas ajouté deux fois");
    }

    #[test]
    fn le_journal_garde_les_plus_recentes() {
        let mut list = Vec::new();
        for i in 0..(KEPT as u64 + 5) {
            list = add(list, mention(&format!("${i}"), i)).unwrap();
        }
        assert_eq!(list.len(), KEPT);
        assert_eq!(list[0].key, format!("${}", KEPT + 4));
        assert_eq!(list[KEPT - 1].key, "$5");
    }

    #[test]
    fn un_long_message_est_coupe() {
        assert_eq!(shortened("court"), "court");
        let long = "é".repeat(BODY_CHARS + 10);
        assert_eq!(shortened(&long), format!("{}…", "é".repeat(BODY_CHARS)));
    }
}
