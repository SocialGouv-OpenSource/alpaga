//! La page d'appel d'Alpaga, côté serveur : son adresse et ses réglages.

use anyhow::{Context, Result};
use matrix_sdk::{
    Room,
    widget::{WidgetDriver, WidgetSettings},
};
use url::Url;

use super::{PreparedCall, droits::Permissions, widget_id};
use crate::matrix::MatrixService;

impl MatrixService {
    /// Prépare la page pour l'appel en cours de ce salon. `page` : son adresse. Après le
    /// `#`, qui ne part dans aucune demande, ce qu'elle doit savoir d'elle-même.
    pub async fn call_page(&self, room_id: &str, page: &str) -> Result<PreparedCall> {
        // Sans appel en cours, la page en lancerait un.
        let room = self.room_in_call(room_id).await?;
        // La synchronisation ne donne que les membres vus dans les messages. La page ignore la
        // présence de quelqu'un qu'elle ne sait pas membre du salon.
        room.sync_members().await.context("Les membres du salon n’ont pas pu être lus.")?;
        prepare(room, page)
    }
}

pub(crate) fn prepare(room: Room, page: &str) -> Result<PreparedCall> {
    let client = room.client();
    let user_id = client.user_id().context("non connecté")?.to_owned();
    let device_id = client.device_id().context("non connecté")?.to_owned();
    let widget_id = widget_id()?;
    let settings = [
        ("widgetId", widget_id.as_str()),
        ("salon", room.room_id().as_str()),
        ("compte", user_id.as_str()),
        ("appareil", device_id.as_str()),
    ];
    let mut url = Url::parse_with_params(page, settings)?;
    let settings = url.query().map(|query| format!("?{query}"));
    url.set_query(None);
    url.set_fragment(settings.as_deref());
    // La page dit elle-même quand elle est prête (`content_loaded`).
    let (driver, handle) = WidgetDriver::new(WidgetSettings::new(widget_id.clone(), true, url.as_str())?);
    tracing::info!("appel : pilote prêt (salon chiffré : {})", room.encryption_state().is_encrypted());
    Ok(PreparedCall { url, widget_id, driver, handle, room, permissions: Permissions { user_id, device_id } })
}
