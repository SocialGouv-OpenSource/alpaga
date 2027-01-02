//! « Lu par » (#2010) : toutes les personnes dont la lecture s'arrête à un message.
//!
//! Chaque message n'envoie à l'interface que ses premiers lecteurs et leur nombre
//! (`READERS_SHOWN`) : dans un grand canal, la liste entière pèserait sur chaque mise à jour.
//! Elle se demande ici, à l'ouverture de la fenêtre. Elle vient de la timeline, sans requête.

use anyhow::{Context, Result};
use matrix_sdk::ruma::{EventId, UserId, events::receipt::Receipt};
use matrix_sdk_ui::timeline::EventTimelineItem;
use serde::Serialize;

use super::{Arc, MatrixService, fallback_name};
use crate::notifications;

/// Une personne dont la lecture s'arrête au message.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MessageReader {
    pub user_id: String,
    pub name: String,
    pub avatar: Option<String>,
    /// Heure de lecture, en millisecondes ; absente si le serveur ne l'a pas dite.
    pub ts: Option<u64>,
}

/// Lecteurs arrêtés à ce message, les plus récents d'abord. L'auteur a forcément lu son
/// message : il n'y est pas, ni soi-même. Le SDK ne range déjà pas notre propre lecture sur les
/// messages : l'écarter ici aussi garde la règle s'il changeait.
pub(super) fn readers_of<'a>(event: &'a EventTimelineItem, own: &UserId) -> Vec<(&'a UserId, &'a Receipt)> {
    let mut readers: Vec<_> = event
        .read_receipts()
        .iter()
        .map(|(user, receipt)| (&**user, receipt))
        .filter(|(user, _)| *user != own && *user != event.sender())
        .collect();
    readers.sort_by_key(|(_, receipt)| std::cmp::Reverse(receipt.ts));
    readers
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn message_readers(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    thread_root: Option<String>,
    event_id: String,
) -> Result<Vec<MessageReader>, String> {
    service.message_readers(&room_id, thread_root.as_deref(), &event_id).await.map_err(crate::fail)
}

impl MatrixService {
    /// Toutes les personnes dont la lecture s'arrête à ce message, la plus récente d'abord.
    pub async fn message_readers(
        self: &Arc<Self>,
        room_id: &str,
        thread_root: Option<&str>,
        event_id: &str,
    ) -> Result<Vec<MessageReader>> {
        let event_id = EventId::parse(event_id).context("message inconnu")?;
        let timeline = self.timeline(room_id, thread_root).await?;
        let event = timeline.item_by_event_id(&event_id).await.context("message introuvable")?;
        let room = timeline.room();
        let mut readers = Vec::new();
        for (user, receipt) in readers_of(&event, room.own_user_id()) {
            let mut name = self.names.lock().unwrap().get(user.as_str()).cloned();
            let mut avatar = self.avatars.lock().unwrap().get(user.as_str()).cloned();
            // Dans un grand canal, qui n'a rien écrit n'est pas encore nommé : la base locale
            // le connaît souvent.
            if name.is_none()
                && let Ok(Some(member)) = room.get_member_no_sync(user).await
            {
                name = member.display_name().filter(|name| notifications::readable(name)).map(str::to_owned);
                avatar = avatar.or_else(|| member.avatar_url().map(|url| url.to_string()));
            }
            readers.push(MessageReader {
                user_id: user.to_string(),
                name: name.unwrap_or_else(|| fallback_name(user.as_str())),
                avatar,
                ts: receipt.ts.map(|ts| u64::from(ts.0)),
            });
        }
        Ok(readers)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::{
        READERS_SHOWN,
        session_tests::{mock_server, user_id},
        unread_tests::{message, open_session, room, state, sync, timeline_with},
    };

    const ROOM: &str = "!canal:localhost";
    const AUTHOR: &str = "@autre:localhost";

    fn reader(n: u64) -> String {
        format!("@lecteur{n:02}:localhost")
    }

    /// Vingt personnes arrêtées au premier message, une au second : plus que ce qu'un message
    /// porte. L'auteur et vous avez lu aussi, et n'y êtes pas : l'auteur par `readers_of`, vous
    /// déjà par le SDK.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn tous_les_lecteurs_du_plus_recent_au_plus_ancien() {
        let server = mock_server().await;
        let bench = open_session(&server).await;
        let mut first: serde_json::Map<String, Value> =
            (1..=20).map(|n| (reader(n), json!({ "ts": 1_000 + n }))).collect();
        first.insert(AUTHOR.into(), json!({ "ts": 5_000 }));
        first.insert(user_id(), json!({ "ts": 6_000 }));
        let receipts = json!({ "type": "m.receipt", "content": {
            "$un": { "m.read": first },
            "$deux": { "m.read": { reader(21): { "ts": 2_000 } } },
        } });
        let mut canal = room(
            vec![message(AUTHOR, "$un", 2, "Bonjour"), message(AUTHOR, "$deux", 3, "La suite")],
            0,
            vec![receipts],
            vec![],
        );
        for n in 1..=21 {
            let who = reader(n);
            let here = json!({ "membership": "join", "displayname": format!("Lecteur {n}") });
            let arrived = state("m.room.member", &who, &who, &format!("$arrivee-{n}"), here);
            canal["state"]["events"].as_array_mut().unwrap().push(arrived);
        }
        sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: canal } } })).await;
        bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
        timeline_with(&bench, ROOM, None, 2).await;

        // Le message, lui, ne porte que les premiers, et le nombre.
        let shown = bench
            .until_emitted(|| {
                let updates = bench.emitted("timeline");
                let first = updates.last().map(|update| update["items"][0].clone()).unwrap_or_default();
                if first["readersCount"] == 20 { Ok(first) } else { Err(format!("{first:#}")) }
            })
            .await;
        assert_eq!(shown["readers"].as_array().unwrap().len(), READERS_SHOWN);

        let readers = bench.service.message_readers(ROOM, None, "$un").await.unwrap();
        let expected: Vec<(String, Option<u64>)> = (1..=20).rev().map(|n| (reader(n), Some(1_000 + n))).collect();
        let found: Vec<(String, Option<u64>)> = readers.iter().map(|r| (r.user_id.clone(), r.ts)).collect();
        assert_eq!(found, expected);
        assert_eq!(readers[0].name, "Lecteur 20");

        let next = bench.service.message_readers(ROOM, None, "$deux").await.unwrap();
        assert_eq!(next.iter().map(|r| r.user_id.clone()).collect::<Vec<_>>(), [reader(21)]);
        assert!(bench.service.message_readers(ROOM, None, "$absent").await.is_err());
    }
}
