//! Fils suivis sans y avoir écrit, et fils que l'on ne suit plus (#1773).
//!
//! Sans choix, un fil est à l'utilisateur quand il y a participé (`threads.rs`).
//! Le choix l'emporte, dans les deux sens. Il suit le compte dans ses données
//! (account data), sous un type propre à Alpaga, comme les messages enregistrés :
//! sur tous ses appareils, sans rien montrer aux autres membres. Ces données ne
//! sont pas chiffrées sur le serveur : elles ne portent que des références
//! (salon, racine du fil), jamais de texte.
//!
//! Matrix prépare des abonnements aux fils (MSC4306), que le SDK connaît déjà,
//! mais un serveur doit les activer. Les données du compte marchent partout.

use matrix_sdk::{
    Client,
    ruma::{EventId, serde::Raw},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Arc, Context, MatrixService, Result, RoomId, SETTLE_PAUSE, SETTLE_STEPS};

/// Les choix, dans les données du compte.
pub(super) const FOLLOWS_EVENT: &str = "fr.gouv.social.alpaga.followed_threads";
/// Événement de l'interface : les choix ont changé, ici ou sur un autre appareil.
const FOLLOWS_CHANGED: &str = "thread-follows";

/// Le choix fait pour un fil, tel que l'interface le reçoit.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadFollow {
    pub room_id: String,
    pub root_id: String,
    /// Suivi ; sinon, l'utilisateur ne veut plus en entendre parler.
    pub followed: bool,
}

/// Les choix du compte, du plus récent au plus ancien. Une entrée illisible, ou
/// ce qu'une autre version d'Alpaga y aurait ajouté, est gardé tel quel.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
struct AccountFollows {
    #[serde(default)]
    threads: Vec<Value>,
    #[serde(flatten)]
    other: Map<String, Value>,
}

/// Une entrée : le salon, la racine du fil, et le choix.
#[derive(Deserialize)]
struct FollowRef {
    room_id: String,
    event_id: String,
    followed: bool,
}

impl AccountFollows {
    fn list(&self) -> Vec<ThreadFollow> {
        self.threads
            .iter()
            .filter_map(|entry| FollowRef::deserialize(entry).ok())
            .map(|entry| ThreadFollow { room_id: entry.room_id, root_id: entry.event_id, followed: entry.followed })
            .collect()
    }

    /// Le choix fait pour ce fil, s'il y en a un.
    fn choice(&self, root: &str) -> Option<bool> {
        self.threads.iter().find(|entry| entry["event_id"] == root)?["followed"].as_bool()
    }

    /// Change le choix, en tête de liste. Faux si rien ne change.
    fn set(&mut self, room_id: &str, root: &str, followed: bool) -> bool {
        if self.choice(root) == Some(followed) {
            return false;
        }
        self.threads.retain(|entry| entry["event_id"] != root);
        self.threads.insert(0, json!({ "room_id": room_id, "event_id": root, "followed": followed }));
        true
    }
}

/// Les choix lus dans la copie locale, que la synchronisation tient à jour.
async fn stored(client: &Client) -> Result<AccountFollows> {
    let raw = client.account().account_data_raw(FOLLOWS_EVENT.into()).await.context("lecture des fils suivis")?;
    parse(raw.map(|raw| raw.into_json()))
}

/// Les choix lus sur le serveur, avant de les changer : la copie locale peut
/// avoir un temps de retard sur un autre appareil.
async fn on_server(client: &Client) -> Result<AccountFollows> {
    let raw = client.account().fetch_account_data(FOLLOWS_EVENT.into()).await.context("lecture des fils suivis")?;
    parse(raw.map(|raw| raw.into_json()))
}

fn parse(json: Option<Box<serde_json::value::RawValue>>) -> Result<AccountFollows> {
    json.map_or_else(
        || Ok(AccountFollows::default()),
        |json| serde_json::from_str(json.get()).context("fils suivis illisibles"),
    )
}

/// L'utilisateur ne suit plus ce fil : ses réponses ne font plus de bannière.
/// Une mention, elle, prévient toujours : à l'appelant de la laisser passer.
pub(crate) async fn silenced(client: &Client, root: &str) -> bool {
    stored(client).await.is_ok_and(|follows| follows.choice(root) == Some(false))
}

/// Racines des fils suivis de ce salon, que le serveur ne rend pas avec ceux où
/// l'utilisateur a participé.
pub(super) async fn followed_in(client: &Client, room_id: &RoomId) -> Vec<String> {
    match stored(client).await {
        Ok(follows) => follows
            .list()
            .into_iter()
            .filter(|follow| follow.followed && follow.room_id == room_id.as_str())
            .map(|follow| follow.root_id)
            .collect(),
        Err(e) => {
            tracing::warn!("fils suivis pas lus : {e:#}");
            Vec::new()
        }
    }
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn thread_follows(service: tauri::State<'_, Arc<MatrixService>>) -> Result<Vec<ThreadFollow>, String> {
    service.inner().thread_follows().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn thread_follow(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    root_id: String,
    followed: bool,
) -> Result<Vec<ThreadFollow>, String> {
    service.inner().thread_follow(room_id, root_id, followed).await.map_err(crate::fail)
}

impl MatrixService {
    /// Les choix du compte connecté.
    pub async fn thread_follows(&self) -> Result<Vec<ThreadFollow>> {
        Ok(stored(&self.client().await?).await?.list())
    }

    /// Suit un fil, ou ne le suit plus, sur tous les appareils du compte. Rend
    /// les choix. L'écho de la synchronisation fait chercher le fil s'il manque
    /// à « Mes fils » (`follows_changed`).
    pub async fn thread_follow(&self, room_id: String, root_id: String, followed: bool) -> Result<Vec<ThreadFollow>> {
        RoomId::parse(&room_id).context("salon inconnu")?;
        EventId::parse(&root_id).context("fil inconnu")?;
        let client = self.client().await?;
        let _one_at_a_time = self.follow_writes.lock().await;
        let mut follows = on_server(&client).await?;
        if follows.set(&room_id, &root_id, followed) {
            let content = Raw::new(&follows)?.cast_unchecked();
            client
                .account()
                .set_account_data_raw(FOLLOWS_EVENT.into(), content)
                .await
                .context("Tchap a refusé ce choix")?;
            // Les lectures suivantes le trouvent dans la copie locale.
            for _ in 0..SETTLE_STEPS {
                if stored(&client).await.is_ok_and(|stored| stored == follows) {
                    break;
                }
                tokio::time::sleep(SETTLE_PAUSE).await;
            }
        }
        Ok(follows.list())
    }

    /// Les choix ont changé dans les données du compte. L'interface les reçoit,
    /// puis un fil suivi absent de « Mes fils » est demandé au serveur.
    pub(super) async fn follows_changed(self: Arc<Self>) {
        let follows = match self.thread_follows().await {
            Ok(follows) => follows,
            Err(e) => return tracing::warn!("fils suivis pas mis à jour : {e:#}"),
        };
        let _ = self.app.emit(FOLLOWS_CHANGED, follows.clone());
        let mut asked: Vec<String> = Vec::new();
        for follow in follows.into_iter().filter(|follow| follow.followed) {
            if asked.contains(&follow.room_id) || !self.participated_lacks(&follow.room_id, &follow.root_id) {
                continue;
            }
            asked.push(follow.room_id.clone());
            if let Err(e) = self.clone().refresh_participated(follow.room_id).await {
                tracing::debug!("fil suivi pas encore lu : {e:#}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_choix_par_fil_et_le_reste_garde() {
        let mut follows: AccountFollows = serde_json::from_value(json!({
            "threads": [{ "room_id": "!a:exemple.org", "event_id": "$un", "followed": true }, { "futur": 1 }],
            "version": 2,
        }))
        .unwrap();
        assert!(!follows.set("!a:exemple.org", "$un", true), "déjà suivi : rien à écrire");
        assert!(follows.set("!a:exemple.org", "$un", false));
        assert!(follows.set("!b:exemple.org", "$deux", true));
        assert_eq!(follows.choice("$un"), Some(false));
        assert_eq!(follows.choice("$trois"), None);
        // Ce que cette version ne lit pas repart tel quel.
        assert_eq!(
            serde_json::to_value(&follows).unwrap(),
            json!({
                "threads": [
                    { "room_id": "!b:exemple.org", "event_id": "$deux", "followed": true },
                    { "room_id": "!a:exemple.org", "event_id": "$un", "followed": false },
                    { "futur": 1 },
                ],
                "version": 2,
            })
        );
        assert_eq!(follows.list().len(), 2);
    }
}
