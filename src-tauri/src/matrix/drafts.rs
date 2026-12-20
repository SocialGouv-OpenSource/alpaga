//! Brouillons des zones de saisie (#317), rangés par le SDK dans la base locale
//! du compte (`Room::save_composer_draft`). La base les chiffre comme le reste
//! de ses données, avec la phrase de passe de la session (dans le trousseau).
//! Un brouillon par zone de saisie : le canal, et chacun de ses fils. Ils
//! survivent à un redémarrage de la page (mort du processus de rendu sous
//! Android, rechargement par iOS) comme à l'arrêt de l'app, et disparaissent
//! avec la base à la déconnexion.

use matrix_sdk::{ComposerDraft, ComposerDraftType, Room};
use serde::{Deserialize, Serialize};

use super::{Arc, Context, EventId, MatrixService, OwnedEventId, Result, RoomId};

/// Le brouillon d'une zone de saisie, tel que l'interface le garde.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Draft {
    /// Le texte, mentions comprises (« @Prénom Nom »).
    pub text: String,
    /// Le même texte en HTML, où chaque mention choisie est un lien matrix.to,
    /// comme dans un message envoyé ; rien sans mention.
    pub html: Option<String>,
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn draft_load(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    thread_root: Option<String>,
) -> Result<Option<Draft>, String> {
    service.inner().clone().draft_load(room_id, thread_root).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn draft_save(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    thread_root: Option<String>,
    draft: Option<Draft>,
) -> Result<(), String> {
    service.inner().clone().draft_save(room_id, thread_root, draft).await.map_err(crate::fail)
}

impl MatrixService {
    /// Le brouillon gardé pour le canal, ou pour son fil `thread_root`.
    pub async fn draft_load(self: Arc<Self>, room_id: String, thread_root: Option<String>) -> Result<Option<Draft>> {
        let (room, root) = self.draft_place(&room_id, thread_root.as_deref()).await?;
        let kept = room.load_composer_draft(root.as_deref()).await.context("lecture du brouillon")?;
        Ok(kept.map(|draft| Draft { text: draft.plain_text, html: draft.html_text }))
    }

    /// Range le brouillon du canal, ou de son fil ; rien, ou un texte vide,
    /// l'efface (message envoyé, texte supprimé).
    pub async fn draft_save(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        draft: Option<Draft>,
    ) -> Result<()> {
        let (room, root) = self.draft_place(&room_id, thread_root.as_deref()).await?;
        match draft.filter(|draft| !draft.text.trim().is_empty()) {
            Some(draft) => {
                let draft = ComposerDraft {
                    plain_text: draft.text,
                    html_text: draft.html,
                    draft_type: ComposerDraftType::NewMessage,
                    attachments: Vec::new(),
                };
                room.save_composer_draft(draft, root.as_deref()).await.context("écriture du brouillon")
            }
            None => room.clear_composer_draft(root.as_deref()).await.context("effacement du brouillon"),
        }
    }

    /// Le salon du brouillon, et la racine de son fil.
    async fn draft_place(&self, room_id: &str, thread_root: Option<&str>) -> Result<(Room, Option<OwnedEventId>)> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(room_id)?).context("salon introuvable")?;
        let root = thread_root.map(EventId::parse).transpose()?;
        Ok((room, root))
    }
}
