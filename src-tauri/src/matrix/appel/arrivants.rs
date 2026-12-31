//! Le filet des arrivants (#1161) : la page ignore la présence d'appel de quelqu'un qu'elle
//! ne sait pas membre du salon, et la synchronisation peut ne pas lui avoir porté son
//! adhésion (réponse tronquée). Pour une présence d'appel de ce salon dont le compte est dans
//! ce cas, le moteur remet son adhésion à la page, et rien d'autre.
//!
//! Il la prend dans la base, après au plus une relecture de la liste des membres : la base
//! l'apprend ainsi aussi, et les clés de ce compte sont jugées en la connaissant.

#[cfg(test)]
mod essais;

use std::{collections::BTreeSet, time::Duration};

use matrix_sdk::{
    Room,
    deserialized_responses::RawAnySyncOrStrippedState,
    ruma::{OwnedUserId, UserId, events::StateEventType},
};
use serde_json::{Value, json};

use super::CALL_MEMBER;

/// La demande par laquelle le moteur remet à la page l'adhésion d'un participant.
pub(crate) const ARRIVAL_REQUEST: &str = "alpaga-membre";

/// Les relectures de la liste des membres, en tout, pendant un appel : une présence laissée
/// par quelqu'un qui a quitté le salon en coûte une aussi.
const READS: usize = 16;

/// Le temps donné à une relecture : la liste d'un grand salon est longue.
const READ: Duration = Duration::from_secs(10);

pub(crate) struct Arrivals {
    room: Room,
    widget_id: String,
    /// Les comptes dont la page a reçu l'adhésion, pas de départ depuis.
    known: BTreeSet<OwnedUserId>,
    /// Les comptes pour qui la liste des membres a été relue.
    read: BTreeSet<OwnedUserId>,
}

impl Arrivals {
    pub(crate) fn new(room: Room, widget_id: String) -> Self {
        Self { room, widget_id, known: BTreeSet::new(), read: BTreeSet::new() }
    }

    /// Ce que le pilote porte à la page. Rend les adhésions à lui remettre ensuite.
    pub(crate) async fn follow(&mut self, message: &str) -> Vec<String> {
        let Ok(message) = serde_json::from_str::<Value>(message) else { return Vec::new() };
        let events = match message["action"].as_str() {
            _ if message["api"] != "toWidget" || message.get("response").is_some() => return Vec::new(),
            Some("send_event") => std::slice::from_ref(&message["data"]),
            Some("update_state") => message["data"]["state"].as_array().map_or(&[][..], Vec::as_slice),
            _ => return Vec::new(),
        };
        let salon = self.room.room_id().to_owned();
        let here: Vec<&Value> = events.iter().filter(|event| event["room_id"] == salon.as_str()).collect();
        // Les adhésions d'abord : une même réponse porte l'adhésion et la présence.
        for event in here.iter().filter(|event| event["type"] == "m.room.member") {
            let Some(Ok(user)) = event["state_key"].as_str().map(UserId::parse) else { continue };
            if event["content"]["membership"] == "join" {
                self.known.insert(user);
            } else {
                self.known.remove(&user);
            }
        }
        let present: BTreeSet<OwnedUserId> = here
            .iter()
            .filter(|event| event["type"] == CALL_MEMBER && holds(&event["content"]))
            .filter_map(|event| UserId::parse(event["sender"].as_str()?).ok())
            .filter(|user| user != self.room.own_user_id() && !self.known.contains(user))
            .collect();
        let mut said = Vec::new();
        for user in present {
            let Some(event) = self.membership(&user).await else { continue };
            tracing::info!("appel : adhésion d'un participant remise à la page");
            said.push(
                json!({
                    "api": "toWidget",
                    "widgetId": self.widget_id,
                    "requestId": ARRIVAL_REQUEST,
                    "action": "update_state",
                    "data": { "state": [event] },
                })
                .to_string(),
            );
            self.known.insert(user);
        }
        said
    }

    /// L'adhésion de ce compte, s'il est membre. La base d'abord ; sinon la liste des membres
    /// est relue, une fois par compte.
    async fn membership(&mut self, user: &UserId) -> Option<Value> {
        if let Some(event) = self.joined(user).await {
            return Some(event);
        }
        if self.read.len() >= READS || !self.read.insert(user.to_owned()) {
            return None;
        }
        self.room.mark_members_missing();
        if !matches!(tokio::time::timeout(READ, self.room.sync_members()).await, Ok(Ok(()))) {
            tracing::warn!("appel : membres du salon pas relus pour un participant");
        }
        self.joined(user).await
    }

    async fn joined(&self, user: &UserId) -> Option<Value> {
        let found = self.room.get_state_event(StateEventType::RoomMember, user.as_str()).await.ok()??;
        let RawAnySyncOrStrippedState::Sync(raw) = found else { return None };
        let mut event = raw.deserialize_as_unchecked::<Value>().ok()?;
        if event["content"]["membership"] != "join" {
            return None;
        }
        event["room_id"] = self.room.room_id().as_str().into();
        Some(event)
    }
}

/// Une présence tenue : son contenu dit autre chose que la raison d'un départ.
fn holds(content: &Value) -> bool {
    content.as_object().is_some_and(|content| content.keys().any(|field| field != "leave_reason"))
}
