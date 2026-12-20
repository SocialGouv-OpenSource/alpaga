//! Diagnostic des notifications push (#681, pour #203) : les abonnements push
//! (« pushers ») que le compte a déclarés auprès du serveur Tchap, en lecture
//! seule. On voit ainsi si un abonnement existe encore, et vers quelle
//! passerelle, sans que personne ait à manipuler de jeton.
//!
//! Le jeton de l'appareil (`pushkey`) n'est jamais rendu en entier : seule sa
//! fin, pour distinguer deux abonnements du même appareil.

use matrix_sdk::ruma::api::client::push::{PusherKind, get_pushers};
use serde::Serialize;

use super::{Arc, Context, MatrixService, Result};

/// Caractères gardés de la fin du jeton de l'appareil.
const PUSHKEY_END: usize = 6;

/// Un abonnement push, tel que la section de diagnostic le montre.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PusherInfo {
    /// Application déclarée (`app_id`), par exemple `fr.gouv.social.alpaga.ios`.
    pub app_id: String,
    pub app_name: String,
    pub device_name: String,
    /// `http`, `email`, ou un autre genre.
    pub kind: String,
    /// Adresse de la passerelle, pour un abonnement `http`.
    pub url: Option<String>,
    /// Format demandé à la passerelle (`event_id_only`), s'il y en a un.
    pub format: Option<String>,
    /// Fin du jeton de l'appareil, précédée de « … ».
    pub pushkey_end: String,
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn pushers_list(service: tauri::State<'_, Arc<MatrixService>>) -> Result<Vec<PusherInfo>, String> {
    service.inner().clone().pushers_list().await.map_err(crate::fail)
}

impl MatrixService {
    /// Les abonnements push du compte (`GET /_matrix/client/v3/pushers`).
    pub async fn pushers_list(self: Arc<Self>) -> Result<Vec<PusherInfo>> {
        let client = self.client().await?;
        let response = client.send(get_pushers::v3::Request::new()).await.context("lecture des abonnements push")?;
        Ok(response.pushers.iter().map(describe).collect())
    }
}

fn describe(pusher: &matrix_sdk::ruma::api::client::push::Pusher) -> PusherInfo {
    let (kind, url, format) = match &pusher.kind {
        PusherKind::Http(data) => ("http", Some(data.url.clone()), data.format.as_ref().map(|f| f.as_str().to_owned())),
        PusherKind::Email(_) => ("email", None, None),
        _ => ("autre", None, None),
    };
    PusherInfo {
        app_id: pusher.ids.app_id.clone(),
        app_name: pusher.app_display_name.clone(),
        device_name: pusher.device_display_name.clone(),
        kind: kind.to_owned(),
        url,
        format,
        pushkey_end: pushkey_end(&pusher.ids.pushkey),
    }
}

/// La fin du jeton, jamais le jeton entier : un jeton court ne montre rien.
fn pushkey_end(pushkey: &str) -> String {
    let count = pushkey.chars().count();
    if count <= PUSHKEY_END * 2 {
        return "…".to_owned();
    }
    let end: String = pushkey.chars().skip(count - PUSHKEY_END).collect();
    format!("…{end}")
}

#[cfg(test)]
mod tests {
    use matrix_sdk::ruma::api::client::push::Pusher;
    use serde_json::json;

    use super::*;

    #[test]
    fn un_abonnement_se_decrit_sans_son_jeton() {
        let pusher: Pusher = serde_json::from_value(json!({
            "pushkey": "abcdefghijklmnopqrstuvwxyz0123",
            "app_id": "fr.gouv.social.alpaga.ios",
            "kind": "http",
            "app_display_name": "Alpaga",
            "device_display_name": "iPhone de test",
            "lang": "fr",
            "data": { "url": "https://passerelle.exemple.fr/_matrix/push/v1/notify", "format": "event_id_only" },
        }))
        .unwrap();
        let info = describe(&pusher);
        assert_eq!(info.app_id, "fr.gouv.social.alpaga.ios");
        assert_eq!(info.device_name, "iPhone de test");
        assert_eq!(info.kind, "http");
        assert_eq!(info.url.as_deref(), Some("https://passerelle.exemple.fr/_matrix/push/v1/notify"));
        assert_eq!(info.format.as_deref(), Some("event_id_only"));
        assert_eq!(info.pushkey_end, "…yz0123");
        assert!(!serde_json::to_string(&info).unwrap().contains("abcdefghijklmnop"), "le jeton n'est jamais rendu");
    }

    #[test]
    fn un_jeton_court_ne_montre_rien() {
        assert_eq!(pushkey_end("court"), "…");
        assert_eq!(pushkey_end("0123456789abcdef"), "…abcdef");
    }
}
