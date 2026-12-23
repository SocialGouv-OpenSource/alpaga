//! Element Call, côté serveur : l'adresse de sa page et ses réglages. Avec
//! `src/appel/element_call.rs`, c'est tout ce qui le nomme dans le moteur.
//!
//! Aucun de ses fichiers n'est dans Alpaga : sa licence (AGPL-3.0) attend un avis.

use anyhow::{Context, Result};
use matrix_sdk::{
    authentication::oauth::registration::language_tags::LanguageTag,
    widget::{
        ClientProperties, EncryptionSystem, Intent, VirtualElementCallWidgetConfig, VirtualElementCallWidgetProperties,
        WidgetDriver, WidgetSettings,
    },
};

use super::{PreparedCall, droits::Permissions, widget_id};
use crate::matrix::MatrixService;

impl MatrixService {
    /// Prépare l'écran d'Element Call pour l'appel en cours de ce salon. `page` :
    /// l'adresse de sa page. `client_id` lui dit quelle app l'embarque.
    pub async fn element_call(&self, room_id: &str, page: &str, client_id: &str, dark: bool) -> Result<PreparedCall> {
        // Sans appel en cours, Element Call en lancerait un.
        let room = self.room_in_call(room_id).await?;
        let user_id = room.client().user_id().context("non connecté")?.to_owned();

        // Comme les autres clients Tchap : des clés par participant dans un salon chiffré.
        let encrypted = room.encryption_state().is_encrypted();
        let direct = room.is_direct().await.unwrap_or(false);
        let widget_id = widget_id()?;
        let properties = VirtualElementCallWidgetProperties {
            element_call_url: page.to_owned(),
            widget_id: widget_id.clone(),
            encryption: if encrypted { EncryptionSystem::PerParticipantKeys } else { EncryptionSystem::Unencrypted },
            ..Default::default()
        };
        let config = VirtualElementCallWidgetConfig {
            // La page montre sa salle d'attente (aperçu du micro et de la
            // caméra), puis « Rejoindre ».
            intent: Some(if direct { Intent::JoinExistingDm } else { Intent::JoinExisting }),
            confine_to_room: Some(true),
            app_prompt: Some(false),
            // Le bouton masqué ; le refus, lui, est dans `appel/captures.js`.
            hide_screensharing: Some(true),
            ..Default::default()
        };
        let settings = WidgetSettings::new_virtual_element_call_widget(properties, config)?;
        let theme = if dark { "dark" } else { "light" }.to_owned();
        let client = ClientProperties::new(client_id, LanguageTag::parse("fr").ok(), Some(theme));
        let url = settings.generate_webview_url(&room, client).await?;
        let (driver, handle) = WidgetDriver::new(settings);
        tracing::info!("appel : pilote prêt (salon chiffré : {encrypted}, conversation directe : {direct})");
        Ok(PreparedCall { url, widget_id, driver, handle, room, permissions: Permissions { user_id } })
    }
}
