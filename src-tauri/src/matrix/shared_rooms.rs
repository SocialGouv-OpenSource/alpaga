//! Canaux en commun avec une personne (#1815), pour sa fiche.
//!
//! La réponse vient d'abord de la base locale, sans aucune requête : la fiche
//! s'ouvre aussi vite qu'avant. La base ne connaît tous les membres que de
//! certains canaux (voir `known_people`) : pour les autres, elle ne sait pas
//! dire qu'une personne en est absente. Ils sont rendus à part, et l'interface
//! le dit. Leurs membres ne se demandent au serveur que sur un clic : une
//! requête par canal, et certains comptes en ont des centaines.

use anyhow::Result;
use futures_util::{StreamExt, stream};
use matrix_sdk::{
    Room, RoomState,
    ruma::{
        RoomId, UserId,
        events::room::member::{MembershipState, RoomMemberEventContent},
    },
};

use super::MatrixService;
use crate::model::SharedRooms;

/// Canaux lus à la fois, sur l'appareil comme auprès du serveur.
const PARALLEL: usize = 4;

impl MatrixService {
    /// Parmi ces canaux, ceux où la personne est présente, et ceux dont on ne
    /// sait pas le dire. `ask` demande au serveur les membres de ces derniers ;
    /// un canal qui ne répond pas reste incertain.
    pub async fn shared_rooms(&self, user_id: String, room_ids: Vec<String>, ask: bool) -> Result<SharedRooms> {
        let client = self.client().await?;
        let user_id = UserId::parse(&user_id)?;
        let rooms: Vec<Room> = room_ids
            .iter()
            .filter_map(|id| client.get_room(&RoomId::parse(id).ok()?))
            .filter(|room| room.state() == RoomState::Joined)
            .collect();
        let found: Vec<(Room, Option<bool>)> = stream::iter(rooms)
            .map(|room| {
                let user_id = &user_id;
                async move {
                    let here = presence(&room, user_id, ask).await.unwrap_or_else(|error| {
                        tracing::warn!("canaux en commun, membres d'un canal : {error}");
                        None
                    });
                    (room, here)
                }
            })
            .buffered(PARALLEL)
            .collect()
            .await;
        let ids = |wanted: Option<bool>| {
            found.iter().filter(|(_, here)| *here == wanted).map(|(room, _)| room.room_id().to_string()).collect()
        };
        Ok(SharedRooms { room_ids: ids(Some(true)), unsure: ids(None) })
    }
}

/// La personne est-elle dans ce canal ? `None` si l'appareil ne sait pas le dire.
async fn presence(room: &Room, user_id: &UserId, ask: bool) -> Result<Option<bool>> {
    if joined(room, user_id).await? {
        return Ok(Some(true));
    }
    if !room.are_members_synced() {
        if !ask {
            return Ok(None);
        }
        room.sync_members().await?;
        if !room.are_members_synced() {
            return Ok(None);
        }
        return joined(room, user_id).await.map(Some);
    }
    Ok(Some(false))
}

/// D'après la base locale seulement.
async fn joined(room: &Room, user_id: &UserId) -> Result<bool> {
    let Some(event) = room.get_state_event_static_for_key::<RoomMemberEventContent, _>(user_id).await? else {
        return Ok(false);
    };
    Ok(*event.deserialize()?.membership() == MembershipState::Join)
}
