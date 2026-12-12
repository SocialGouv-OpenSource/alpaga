//! Données envoyées à l'interface (sérialisées en JSON, champs en camelCase).

use serde::{Deserialize, Serialize};

/// État de la session, piloté par le moteur Matrix.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SessionState {
    /// Démarrage : lecture de la session enregistrée.
    Loading,
    /// Aucune session : écran de connexion.
    LoggedOut { error: Option<String> },
    /// Connexion en cours dans le navigateur.
    LoggingIn { homeserver: String },
    /// Connecté, première synchronisation en cours.
    Syncing { user_id: String },
    /// Cette session doit être déverrouillée avec la clé de récupération.
    NeedsRecovery { user_id: String, error: Option<String> },
    /// Prêt.
    Ready { user_id: String, display_name: String, verified: bool },
}

/// Un emoji de la comparaison, lors de la vérification depuis un autre appareil.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SasEmoji {
    /// Position dans la table des emojis de la spécification Matrix : sert à
    /// afficher le nom en français.
    pub index: u8,
    pub symbol: String,
    /// Nom anglais, au cas où l'interface ne connaît pas l'index.
    pub description: String,
}

/// Étape de la vérification de cette session depuis un autre appareil.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "stage", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum VerificationUpdate {
    /// Demande envoyée : à accepter sur un autre appareil.
    Requested,
    /// Demande acceptée : la comparaison se prépare.
    Accepted,
    /// Emojis à comparer avec ceux de l'autre appareil.
    Emojis { emojis: Vec<SasEmoji> },
    /// Confirmé ici : on attend l'autre appareil.
    Confirmed,
    /// Session vérifiée : récupération des clés de l'historique.
    Done,
    /// Vérification annulée ou échouée.
    Cancelled { reason: String },
}

/// Une équipe = un espace Tchap de premier niveau.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Team {
    pub id: String,
    pub name: String,
    pub member_count: u64,
    /// L'utilisateur peut y ranger un nouveau canal (droit d'envoyer `m.space.child` ;
    /// sur Tchap, réservé par défaut aux administrateurs de l'espace).
    pub can_add_channels: bool,
}

/// Formulaire « Nouveau canal ».
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewChannel {
    /// Équipe (espace Tchap) où ranger le canal ; `None` : hors équipe.
    pub team_id: Option<String>,
    pub name: String,
    pub topic: String,
    /// `team` : ouvert aux membres de l'équipe ; `invite` : sur invitation.
    pub access: String,
    /// Ouvert aux externes (règle Tchap `unrestricted`, définitive).
    pub external: bool,
}

/// Un canal = un salon (ou une conversation directe).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub id: String,
    /// Espaces de premier niveau qui contiennent ce salon.
    pub team_ids: Vec<String>,
    pub name: String,
    /// `team` (ouvert aux membres de l'espace), `invite`, `forum`, `dm` ou `group`.
    pub kind: &'static str,
    /// Pour un message direct : l'identifiant de l'autre personne.
    pub peer: Option<String>,
    /// Règle Tchap « externes autorisés », si elle est connue.
    pub external: Option<bool>,
    pub encrypted: bool,
    pub topic: String,
    pub member_count: u64,
    pub unread: bool,
    pub mentions: u64,
    pub favourite: bool,
    pub low_priority: bool,
    pub invited: bool,
    /// Rang dans l'ordre d'activité récente calculé par le SDK.
    pub order: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomsUpdate {
    pub teams: Vec<Team>,
    pub channels: Vec<Channel>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
    pub key: String,
    pub count: usize,
    pub mine: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadInfo {
    pub count: u32,
    pub latest_ts: Option<u64>,
    pub latest_sender: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    /// Identifiant stable dans la timeline (même avant l'envoi effectif).
    pub id: String,
    pub event_id: Option<String>,
    pub sender: String,
    pub sender_name: String,
    pub ts: u64,
    pub body: String,
    /// `text`, `notice`, `emote`, `image`, `file`, `video`, `audio`, `utd`,
    /// `redacted`, `membership` ou `other`.
    pub kind: &'static str,
    pub own: bool,
    pub highlighted: bool,
    pub edited: bool,
    pub reactions: Vec<Reaction>,
    pub thread: Option<ThreadInfo>,
    /// `sending` ou `failed` tant que le message n'est pas parti.
    pub send_state: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineUpdate {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub items: Vec<Message>,
    pub at_start: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomMeta {
    pub room_id: String,
    pub external: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseItem {
    pub id: String,
    pub name: String,
    pub topic: String,
    pub member_count: u64,
    pub joined: bool,
    /// `team`, `invite` ou `space`.
    pub kind: &'static str,
    pub via: Vec<String>,
}
