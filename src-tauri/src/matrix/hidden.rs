//! Conversations privées masquées de la liste, sans les quitter (#1825).
//!
//! Le choix est une donnée du compte propre à la conversation : il vaut sur
//! tous les appareils, et deux conversations masquées en même temps sur deux
//! appareils ne s'effacent pas l'une l'autre. Il porte la date du dernier
//! message connu quand l'agent a masqué. Un message plus récent fait donc
//! revenir la conversation, même reçu pendant qu'Alpaga était fermé : rien
//! n'est à écrire à ce moment-là.

use anyhow::{Context, Result};
use matrix_sdk::{
    Room,
    ruma::{MilliSecondsSinceUnixEpoch, RoomId, serde::Raw},
};
use serde_json::{Value, json};

use super::{MatrixService, SETTLE_PAUSE, SETTLE_STEPS};

/// Donnée du compte, par salon : `{ "until": <date en millisecondes> }`, ou
/// `{}` quand la conversation est de nouveau dans la liste (Matrix ne sait pas
/// supprimer une donnée du compte).
pub(super) const HIDDEN_EVENT: &str = "fr.gouv.social.alpaga.hidden";

/// La date gardée dans cette donnée, telle que la base la rend : l'événement
/// entier, avec son `content`.
fn until_in(event: &str) -> Option<u64> {
    serde_json::from_str::<Value>(event).ok()?.get("content")?.get("until")?.as_u64()
}

/// Jusqu'à quelle date la conversation est masquée ; `None` : elle ne l'est pas.
async fn hidden_until(room: &Room) -> Option<u64> {
    let raw = room.account_data(HIDDEN_EVENT.into()).await.ok().flatten()?;
    until_in(raw.json().get())
}

/// La conversation est-elle masquée ? Jamais en favori ni non lue (`waiting`) :
/// l'agent ne doit pas chercher où est passé ce qui l'attend.
pub(super) async fn is_hidden(room: &Room, waiting: bool) -> bool {
    if waiting || room.is_favourite() {
        return false;
    }
    let Some(until) = hidden_until(room).await else { return false };
    room.latest_event_timestamp().is_none_or(|latest| u64::from(latest.0) <= until)
}

impl MatrixService {
    /// Masque une conversation privée de la liste, ou l'y remet.
    pub async fn set_conversation_hidden(&self, room_id: String, hidden: bool) -> Result<()> {
        let client = self.client().await?;
        let room = RoomId::parse(&room_id).ok().and_then(|id| client.get_room(&id)).context("conversation inconnue")?;
        anyhow::ensure!(!hidden || !room.direct_targets().is_empty(), "seule une conversation privée se masque");
        // La date du dernier message, et non l'heure du poste : une horloge en
        // avance cacherait les messages suivants.
        let until =
            hidden.then(|| u64::from(room.latest_event_timestamp().unwrap_or_else(MilliSecondsSinceUnixEpoch::now).0));
        let content = until.map_or_else(|| json!({}), |until| json!({ "until": until }));
        room.set_account_data_raw(HIDDEN_EVENT.into(), Raw::new(&content)?.cast_unchecked())
            .await
            .context("Tchap a refusé le changement")?;
        for _ in 0..SETTLE_STEPS {
            if hidden_until(&room).await == until {
                break;
            }
            tokio::time::sleep(SETTLE_PAUSE).await;
        }
        self.rooms_refresh.room(&room_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::until_in;

    #[test]
    fn date_gardee_ou_absente() {
        assert_eq!(until_in(r#"{"type":"t","content":{"until":12}}"#), Some(12));
        for event in
            [r#"{"type":"t","content":{}}"#, r#"{"content":{"until":"12"}}"#, r#"{"content":{"until":-1}}"#, "x"]
        {
            assert_eq!(until_in(event), None, "{event}");
        }
    }
}
