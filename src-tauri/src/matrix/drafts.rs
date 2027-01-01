//! Brouillons des zones de saisie (#317), rangés par le SDK dans la base locale
//! du compte (`Room::save_composer_draft`). La base les chiffre comme le reste
//! de ses données, avec la phrase de passe de la session (dans le trousseau).
//! Un brouillon par zone de saisie : le canal, et chacun de ses fils. Ils
//! survivent à un redémarrage de la page (mort du processus de rendu sous
//! Android, rechargement par iOS) comme à l'arrêt de l'app, et disparaissent
//! avec la base à la déconnexion.
//!
//! Une conversation directe pas encore créée (#1655) n'a pas de salon où ranger le
//! sien : il est gardé à part, avec la personne. La base ne chiffre pas ces valeurs ;
//! elles le sont ici, avec la clé des messages enregistrés (`saved.rs`).

use matrix_sdk::{ComposerDraft, ComposerDraftType, Room};
use serde::{Deserialize, Serialize};

use super::{Arc, Context, EventId, MatrixService, OwnedEventId, Result, RoomId, UserId};
use crate::model::Person;

/// Brouillons des conversations directes pas encore créées, chiffrés.
pub(super) const DIRECT_KEY: &[u8] = b"alpaga.direct_drafts";

/// Le brouillon d'une zone de saisie, tel que l'interface le garde.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Draft {
    /// Le texte, mentions comprises (« @Prénom Nom »).
    pub text: String,
    /// Le même texte en HTML, où chaque mention choisie est un lien matrix.to,
    /// comme dans un message envoyé ; rien sans mention.
    pub html: Option<String>,
}

/// Le premier message d'une conversation directe pas encore créée (#1655).
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct DirectDraft {
    /// La personne choisie, telle que l'interface la montre.
    pub person: Person,
    pub text: String,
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

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn direct_drafts(service: tauri::State<'_, Arc<MatrixService>>) -> Result<Vec<DirectDraft>, String> {
    service.inner().clone().direct_drafts().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn direct_draft_save(
    service: tauri::State<'_, Arc<MatrixService>>,
    person: Person,
    text: Option<String>,
) -> Result<(), String> {
    service.inner().clone().direct_draft_save(person, text).await.map_err(crate::fail)
}

impl MatrixService {
    /// Les premiers messages commencés, pas encore envoyés.
    pub async fn direct_drafts(self: Arc<Self>) -> Result<Vec<DirectDraft>> {
        self.saved_store().await?.read_value(DIRECT_KEY).await
    }

    /// Range le premier message commencé pour cette personne ; rien, ou un texte
    /// vide, l'efface (conversation créée, texte supprimé).
    pub async fn direct_draft_save(self: Arc<Self>, person: Person, text: Option<String>) -> Result<()> {
        UserId::parse(person.user_id.as_deref().context("personne sans compte")?)?;
        let store = self.saved_store().await?;
        // Illisible, la liste repart de rien : sinon plus aucun premier message ne se garderait.
        let mut list: Vec<DirectDraft> = store.read_value(DIRECT_KEY).await.unwrap_or_else(|e| {
            tracing::warn!("premiers messages illisibles, remplacés : {e:#}");
            Vec::new()
        });
        list.retain(|kept| kept.person.user_id != person.user_id);
        if let Some(text) = text.filter(|text| !text.trim().is_empty()) {
            list.push(DirectDraft { person, text });
        }
        store.write_value(DIRECT_KEY, &list).await
    }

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
