//! Synthèse (#1018), ses réglages et ce qu'elle garde (#1020) : le service
//! choisi et sa clé, les canaux à lire, la consigne, le rythme, puis les
//! synthèses écrites, le repère « vu jusqu'à » et la dernière exécution.
//!
//! Tout reste sur l'appareil, chiffré comme les détails des messages
//! enregistrés (`saved.rs`), et disparaît avec la base à la déconnexion, ou
//! par « Désactiver et effacer ». La clé du service ne quitte jamais le
//! moteur : la page sait seulement s'il y en a une (`hasKey`). Elle est
//! rangée avec l'adresse pour laquelle elle a été saisie, et ne vaut que
//! pour elle.
//!
//! Une adresse jamais confirmée ne sert à rien : elle attend, avec sa clé,
//! qu'une fenêtre à part (`digest_confirm.rs`, page `confirmer-adresse.html`)
//! la montre et que l'agent la confirme. La page principale ne peut pas
//! confirmer : un script injecté dans la page ne redirige donc pas les
//! messages vers son adresse.
//!
//! La synthèse ne lit jamais un message direct, ni un salon ouvert aux
//! externes, ni un salon dont la règle d'accès n'est pas encore connue
//! ([`exclusion`]). « Tous les canaux » retient les canaux admis du moment ;
//! un canal rejoint ensuite reste à confirmer (`pendingRooms`).

use matrix_sdk::{Client, RoomState};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{Arc, Context, MatrixService, Result, RoomId, local_access_rule, saved::SavedStore};
use crate::texte;

/// Les réglages, chiffrés dans la base du compte.
const CONFIG_KEY: &[u8] = b"alpaga.digest.config";
/// La clé du service, avec l'adresse confirmée qu'elle sert.
const SECRET_KEY: &[u8] = b"alpaga.digest.key";
/// Une adresse saisie et sa clé, en attente de confirmation : jamais employées.
const PENDING_KEY: &[u8] = b"alpaga.digest.pending";
/// Les synthèses écrites.
const ENTRIES_KEY: &[u8] = b"alpaga.digest.entries";
/// Le repère « vu jusqu'à » (ms).
const SEEN_KEY: &[u8] = b"alpaga.digest.seen";
/// La dernière exécution.
const LAST_RUN_KEY: &[u8] = b"alpaga.digest.last_run";
/// Jusqu'où chaque canal a été lu.
const CURSOR_KEY: &[u8] = b"alpaga.digest.cursor";
/// Événement de l'interface : l'état de la synthèse a changé.
const DIGEST_CHANGED: &str = "digest";
/// La synthèse lance un programme à part, qui n'existe que sur le bureau.
const AVAILABLE: bool = cfg!(desktop);

const URL_CHARS: usize = 2048;
const MODEL_CHARS: usize = 200;
const SECRET_CHARS: usize = 512;
const BRIEF_CHARS: usize = 8000;
/// Un texte libre des réponses.
const ANSWER_CHARS: usize = 2000;
/// Une liste des réponses : ses éléments, et la longueur de chacun.
const CHOICES: usize = 20;
const CHOICE_CHARS: usize = 200;
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Le service qui écrit les synthèses : une adresse compatible OpenAI.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestService {
    pub base_url: String,
    pub model: String,
    pub effort: Option<String>,
}

/// Les canaux que la synthèse a le droit de lire.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DigestScope {
    Selected {
        #[serde(default)]
        rooms: Vec<String>,
    },
    /// Tous les canaux admis au moment du choix (`rooms`, rangés par le
    /// moteur). Un canal rejoint ensuite attend d'être ajouté, ou écarté
    /// (`dismissed`). La page envoie `{ "kind": "all" }`, sans liste.
    All {
        #[serde(default)]
        rooms: Vec<String>,
        #[serde(default)]
        dismissed: Vec<String>,
    },
}

/// Quand la synthèse s'écrit.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DigestSchedule {
    Manual,
    Every {
        hours: u8,
    },
    /// Chaque jour à `at` (« HH:MM »).
    Daily {
        at: String,
    },
}

/// Les réponses aux questions de l'assistant, d'où la consigne est tirée.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestAnswers {
    pub role: String,
    pub matters: Vec<String>,
    pub matters_more: String,
    pub ignore: Vec<String>,
    pub ignore_more: String,
    /// `short` ou `detailed`.
    pub length: String,
    /// `priority` ou `channel`.
    pub grouping: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestConfig {
    pub service: DigestService,
    pub scope: DigestScope,
    /// La consigne de filtre et de synthèse.
    pub brief: String,
    pub answers: DigestAnswers,
    pub schedule: DigestSchedule,
    /// Une bannière à chaque synthèse.
    pub banner: bool,
}

/// Un message cité par une synthèse.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestSource {
    pub room_id: String,
    pub room_name: String,
    pub event_id: String,
    pub thread_root: Option<String>,
    pub sender: String,
    pub sender_name: String,
    pub ts: u64,
    pub excerpt: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestItem {
    pub title: String,
    pub summary: String,
    /// `act`, `important` ou `info`.
    pub importance: String,
    pub sources: Vec<DigestSource>,
}

/// Une synthèse : ce qu'elle retient des messages reçus de `from` à `to` (ms).
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestEntry {
    pub id: String,
    pub ts: u64,
    pub title: String,
    pub items: Vec<DigestItem>,
    pub from: u64,
    pub to: u64,
    /// Canaux et messages lus.
    pub rooms: u32,
    pub messages: u32,
    /// Des messages sont restés hors de la synthèse, faute de place.
    pub truncated: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestRun {
    pub ts: u64,
    pub error: Option<String>,
    /// Elle a trouvé de quoi écrire une synthèse.
    pub found: bool,
}

/// Pourquoi la synthèse ne lit pas un salon.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DigestExclusion {
    /// Le compte ne l'a pas rejoint (quitté, invité, inconnu).
    NotJoined,
    /// Un message direct.
    Direct,
    /// Un salon ouvert aux externes (règle d'accès Tchap `unrestricted`).
    External,
    /// Sa règle d'accès n'est pas encore connue.
    UnknownRule,
}

/// Un canal des réglages que la synthèse ne lit pas, et pourquoi.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcludedRoom {
    pub room_id: String,
    pub reason: DigestExclusion,
}

/// Ce que la page sait de la synthèse. La clé du service n'y est pas.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestState {
    pub available: bool,
    pub enabled: bool,
    /// Une clé sert l'adresse des réglages, et cette adresse est confirmée.
    pub has_key: bool,
    /// L'adresse qui attend sa confirmation dans la fenêtre à part.
    pub pending_address: Option<String>,
    pub config: Option<DigestConfig>,
    /// Mode « Tous » : les canaux admis rejoints depuis, ni ajoutés ni écartés.
    pub pending_rooms: Vec<String>,
    /// Les canaux des réglages que la synthèse ne lit pas, à cette lecture.
    pub excluded_rooms: Vec<ExcludedRoom>,
    pub entries: Vec<DigestEntry>,
    pub running: bool,
    pub last_run: Option<DigestRun>,
    pub seen: u64,
}

/// L'adresse en attente, telle que la fenêtre de confirmation la montre. Sa
/// clé n'y est pas.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingAddress {
    pub base_url: String,
    /// L'adresse confirmée jusqu'ici, s'il y en a une.
    pub confirmed: Option<String>,
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_state(service: tauri::State<'_, Arc<MatrixService>>) -> Result<DigestState, String> {
    service.inner().clone().digest_state().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_configure(
    service: tauri::State<'_, Arc<MatrixService>>,
    config: DigestConfig,
    key: Option<String>,
) -> Result<DigestState, String> {
    service.inner().clone().digest_configure(config, key).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_disable(service: tauri::State<'_, Arc<MatrixService>>) -> Result<DigestState, String> {
    service.inner().clone().digest_disable().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_seen(service: tauri::State<'_, Arc<MatrixService>>, ts: u64) -> Result<DigestState, String> {
    service.inner().clone().digest_seen(ts).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_room_include(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
) -> Result<DigestState, String> {
    service.inner().clone().digest_room_include(room_id).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_room_dismiss(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
) -> Result<DigestState, String> {
    service.inner().clone().digest_room_dismiss(room_id).await.map_err(crate::fail)
}

impl MatrixService {
    pub async fn digest_state(self: Arc<Self>) -> Result<DigestState> {
        let client = self.client().await?;
        let kept = kept(&self.saved_store().await?).await?;
        Ok(self.state_of(&client, kept).await)
    }

    /// Range les réglages, et la clé si elle est donnée : la synthèse est
    /// activée. Sans clé donnée, celle déjà rangée reste, si elle a été
    /// saisie pour cette adresse. Une adresse jamais confirmée attend, avec
    /// sa clé, la fenêtre de confirmation, qui s'ouvre.
    pub async fn digest_configure(self: Arc<Self>, config: DigestConfig, key: Option<String>) -> Result<DigestState> {
        let client = self.client().await?;
        let mut config = checked(AVAILABLE, config)?;
        let key = key.as_deref().map(checked_key).transpose()?;
        if let DigestScope::Selected { rooms } = &config.scope {
            for room in rooms {
                let room_id = parsed_room(room)?;
                if let Some(why) = self.digest_exclusion(&client, &room_id).await {
                    return Err(refused(room, why));
                }
            }
        }
        let store = self.saved_store().await?;
        // Lu avant toute écriture : une valeur illisible arrête la commande sans rien changer.
        let kept = kept(&store).await?;
        if let DigestScope::All { .. } = config.scope {
            config.scope = match kept.config.map(|kept| kept.scope) {
                // Déjà « Tous » : les canaux retenus et écartés restent.
                Some(scope @ DigestScope::All { .. }) => scope,
                _ => {
                    let rooms = self.admitted_rooms(&client).await;
                    if rooms.is_empty() {
                        return Err(anyhow::anyhow!(
                            "Canaux refusés\u{a0}: aucun canal ne peut être lu. La synthèse ne lit ni les messages directs, ni les salons ouverts aux externes, ni ceux dont la règle d'accès n'est pas encore connue. Réessayez dans un instant."
                        ));
                    }
                    DigestScope::All { rooms, dismissed: Vec::new() }
                }
            };
        }
        let url = &config.service.base_url;
        let confirmed = kept.key.as_ref().is_some_and(|stored| &stored.base_url == url);
        let awaiting = kept.pending.as_ref().is_some_and(|pending| &pending.base_url == url);
        match key {
            Some(key) => {
                let bound = StoredKey { base_url: url.clone(), key: key.to_owned() };
                store.write_value(if confirmed { SECRET_KEY } else { PENDING_KEY }, &bound).await?;
            }
            None if confirmed || awaiting => {}
            None if kept.key.is_none() && kept.pending.is_none() => {
                return Err(anyhow::anyhow!("Saisissez la clé du service."));
            }
            None => {
                return Err(anyhow::anyhow!(
                    "Adresse du service changée\u{a0}: saisissez de nouveau la clé de ce service."
                ));
            }
        }
        // De retour à l'adresse confirmée : l'adresse en attente ne sert plus.
        if confirmed && kept.pending.is_some() {
            store.remove_value(PENDING_KEY).await?;
        }
        // L'interface reçoit l'état réel même si cette écriture échoue : la clé a pu changer.
        let written = store.write_value(CONFIG_KEY, &config).await;
        let state = self.changed(&client, &store).await?;
        written?;
        if state.pending_address.as_ref() == Some(&config.service.base_url) {
            self.app.confirm_address().context("fenêtre de confirmation de l'adresse non ouverte")?;
        }
        Ok(state)
    }

    /// « Désactiver et effacer » : les valeurs de la synthèse sont retirées de
    /// la base, sans être relues ; une valeur illisible s'efface aussi.
    pub async fn digest_disable(self: Arc<Self>) -> Result<DigestState> {
        let client = self.client().await?;
        let store = self.saved_store().await?;
        for key in [CONFIG_KEY, SECRET_KEY, PENDING_KEY, ENTRIES_KEY, SEEN_KEY, LAST_RUN_KEY, CURSOR_KEY] {
            store.remove_value(key).await?;
        }
        self.changed(&client, &store).await
    }

    /// Avance le repère « vu jusqu'à », au plus jusqu'à la synthèse rangée la
    /// plus récente ; il ne recule jamais.
    pub async fn digest_seen(self: Arc<Self>, ts: u64) -> Result<DigestState> {
        let client = self.client().await?;
        let store = self.saved_store().await?;
        let kept = kept(&store).await?;
        let latest = kept.entries.iter().map(|entry| entry.ts).max().unwrap_or(0);
        let ts = ts.min(latest);
        if ts <= kept.seen {
            return Ok(self.state_of(&client, kept).await);
        }
        store.write_value(SEEN_KEY, &ts).await?;
        self.changed(&client, &store).await
    }

    /// Mode « Tous » : un canal à confirmer est ajouté à ceux que la synthèse
    /// lit. Il doit être admis ; s'il était écarté, il ne l'est plus.
    pub async fn digest_room_include(self: Arc<Self>, room_id: String) -> Result<DigestState> {
        let client = self.client().await?;
        let parsed = parsed_room(&room_id)?;
        if let Some(why) = self.digest_exclusion(&client, &parsed).await {
            return Err(refused(&room_id, why));
        }
        self.change_all_scope(&client, &room_id, |rooms, dismissed| {
            if rooms.contains(&room_id) {
                return Ok(false);
            }
            rooms.push(room_id.clone());
            rooms.sort();
            dismissed.retain(|kept| kept != &room_id);
            Ok(true)
        })
        .await
    }

    /// Mode « Tous » : un canal à confirmer est écarté, ou un canal retenu est
    /// retiré. Il ne sera plus proposé.
    pub async fn digest_room_dismiss(self: Arc<Self>, room_id: String) -> Result<DigestState> {
        let client = self.client().await?;
        let parsed = parsed_room(&room_id)?;
        let exclusion = self.digest_exclusion(&client, &parsed).await;
        self.change_all_scope(&client, &room_id, |rooms, dismissed| {
            if rooms.contains(&room_id) {
                rooms.retain(|kept| kept != &room_id);
            } else if dismissed.contains(&room_id) {
                return Ok(false);
            } else if let Some(why) = exclusion {
                // Ni retenu ni proposé : il n'y a rien à écarter.
                return Err(refused(&room_id, why));
            }
            dismissed.push(room_id.clone());
            dismissed.sort();
            Ok(true)
        })
        .await
    }

    /// Change les canaux du mode « Tous » ; `change` rend faux s'il n'y a rien
    /// à changer : rien n'est écrit, rien n'est annoncé. Un refus non plus.
    async fn change_all_scope(
        &self,
        client: &Client,
        room_id: &str,
        change: impl FnOnce(&mut Vec<String>, &mut Vec<String>) -> Result<bool>,
    ) -> Result<DigestState> {
        let store = self.saved_store().await?;
        let mut kept = kept(&store).await?;
        let Some(config) = kept.config.as_mut() else {
            return Err(anyhow::anyhow!("Canal «\u{a0}{room_id}\u{a0}» refusé\u{a0}: la synthèse n'est pas activée."));
        };
        let DigestScope::All { rooms, dismissed } = &mut config.scope else {
            return Err(anyhow::anyhow!(
                "Canal «\u{a0}{room_id}\u{a0}» refusé\u{a0}: la synthèse ne lit pas «\u{a0}Tous les canaux\u{a0}»."
            ));
        };
        if !change(rooms, dismissed)? {
            return Ok(self.state_of(client, kept).await);
        }
        store.write_value(CONFIG_KEY, config).await?;
        self.changed(client, &store).await
    }

    /// L'adresse qui attend sa confirmation, pour la fenêtre à part.
    pub async fn digest_pending(self: Arc<Self>) -> Result<Option<PendingAddress>> {
        let kept = kept(&self.saved_store().await?).await?;
        Ok(kept
            .pending
            .map(|pending| PendingAddress { base_url: pending.base_url, confirmed: kept.key.map(|key| key.base_url) }))
    }

    /// La décision de la fenêtre de confirmation sur l'adresse qu'elle a
    /// montrée, `base_url`. Confirmée, elle et sa clé remplacent l'adresse
    /// confirmée ; refusée, elle est oubliée. Une adresse en attente changée
    /// entre-temps est refusée : la fenêtre doit montrer la nouvelle.
    pub async fn digest_decide(self: Arc<Self>, base_url: String, confirm: bool) -> Result<DigestState> {
        let client = self.client().await?;
        let store = self.saved_store().await?;
        let kept = kept(&store).await?;
        let Some(pending) = kept.pending else {
            return Err(anyhow::anyhow!("Aucune adresse n'attend de confirmation."));
        };
        if pending.base_url != base_url {
            return Err(anyhow::anyhow!(
                "L'adresse en attente a changé entre-temps\u{a0}: relisez-la avant de décider."
            ));
        }
        if confirm {
            store.write_value(SECRET_KEY, &pending).await?;
        }
        store.remove_value(PENDING_KEY).await?;
        self.changed(&client, &store).await
    }

    /// Pourquoi la synthèse ne lit pas ce salon, ou `None` si elle peut le
    /// lire : [`exclusion`] avec ce que la session sait du salon. La règle
    /// d'accès vient de la copie locale de l'état, sinon de celle gardée par
    /// `access_rules.rs`, comme la colonne EXT de la liste.
    pub(crate) async fn digest_exclusion(&self, client: &Client, room_id: &RoomId) -> Option<DigestExclusion> {
        let Some(room) = client.get_room(room_id).filter(|room| room.state() == RoomState::Joined) else {
            return exclusion(false, false, None);
        };
        let direct = !room.direct_targets().is_empty();
        let rule = match local_access_rule(&room).await {
            Some(rule) => Some(rule),
            None => self.access_rules.lock().unwrap().get(room_id.as_str()).copied(),
        };
        exclusion(true, direct, rule)
    }

    /// Les canaux rejoints que la synthèse peut lire, triés. Un espace n'est
    /// pas un canal.
    async fn admitted_rooms(&self, client: &Client) -> Vec<String> {
        let mut admitted = Vec::new();
        for room in client.joined_rooms() {
            if !room.is_space() && self.digest_exclusion(client, room.room_id()).await.is_none() {
                admitted.push(room.room_id().to_string());
            }
        }
        admitted.sort();
        admitted
    }

    /// Ce que la page sait de la synthèse : ce que la base garde, et ce que
    /// la session dit des canaux à cet instant.
    async fn state_of(&self, client: &Client, kept: Kept) -> DigestState {
        let (mut pending_rooms, mut excluded_rooms) = (Vec::new(), Vec::new());
        let rooms: &[String] = match kept.config.as_ref().map(|config| &config.scope) {
            Some(DigestScope::Selected { rooms }) => rooms,
            Some(DigestScope::All { rooms, dismissed }) => {
                pending_rooms = self.admitted_rooms(client).await;
                pending_rooms.retain(|room| !rooms.contains(room) && !dismissed.contains(room));
                rooms
            }
            None => &[],
        };
        for room in rooms {
            let reason = match RoomId::parse(room) {
                Ok(room_id) => self.digest_exclusion(client, &room_id).await,
                Err(_) => Some(DigestExclusion::NotJoined),
            };
            if let Some(reason) = reason {
                excluded_rooms.push(ExcludedRoom { room_id: room.clone(), reason });
            }
        }
        DigestState {
            available: AVAILABLE,
            enabled: kept.config.is_some(),
            has_key: key_serves(kept.key.as_ref(), kept.config.as_ref()),
            pending_address: kept.pending.map(|pending| pending.base_url),
            config: kept.config,
            pending_rooms,
            excluded_rooms,
            entries: kept.entries,
            running: false,
            last_run: kept.last_run,
            seen: kept.seen,
        }
    }

    /// L'état après un changement, envoyé à l'interface. Le verrou de `store`
    /// est encore tenu : deux changements de suite arrivent dans l'ordre.
    async fn changed(&self, client: &Client, store: &SavedStore<'_>) -> Result<DigestState> {
        let state = self.state_of(client, kept(store).await?).await;
        self.app.emit(DIGEST_CHANGED, &state)?;
        Ok(state)
    }
}

/// Pourquoi la synthèse ne lit pas un salon : le compte ne l'a pas rejoint,
/// c'est un message direct, il est ouvert aux externes, ou sa règle d'accès
/// est inconnue. `rule` : ce qu'on sait de la règle d'accès Tchap, `None` si
/// rien, `Some(None)` si le salon n'en a pas, `Some(Some(true))` si les
/// externes sont admis. Le même prédicat filtre chaque lecture (#1021).
pub fn exclusion(joined: bool, direct: bool, rule: Option<Option<bool>>) -> Option<DigestExclusion> {
    if !joined {
        Some(DigestExclusion::NotJoined)
    } else if direct {
        Some(DigestExclusion::Direct)
    } else {
        match rule {
            None => Some(DigestExclusion::UnknownRule),
            Some(Some(true)) => Some(DigestExclusion::External),
            Some(_) => None,
        }
    }
}

/// Le refus d'un canal que la synthèse ne lit pas.
fn refused(room: &str, why: DigestExclusion) -> anyhow::Error {
    let reason = match why {
        DigestExclusion::NotJoined => "ce compte ne l'a pas rejoint.",
        DigestExclusion::Direct => "c'est un message direct, que la synthèse ne lit jamais.",
        DigestExclusion::External => "il est ouvert aux externes, et la synthèse ne le lit pas.",
        DigestExclusion::UnknownRule => "sa règle d'accès n'est pas encore connue. Réessayez dans un instant.",
    };
    anyhow::anyhow!("Canal «\u{a0}{room}\u{a0}» refusé\u{a0}: {reason}")
}

fn parsed_room(room: &str) -> Result<matrix_sdk::ruma::OwnedRoomId> {
    RoomId::parse(room)
        .map_err(|_| anyhow::anyhow!("Canal «\u{a0}{room}\u{a0}» refusé\u{a0}: ce n'est pas un identifiant de salon."))
}

/// La clé du service, avec l'adresse pour laquelle elle a été saisie. Elle ne
/// s'affiche pas (ni `Debug`, ni type envoyé à la page).
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredKey {
    base_url: String,
    key: String,
}

/// La clé ne vaut que pour l'adresse confirmée où elle a été saisie : une
/// autre adresse ne la reçoit jamais, ni l'adresse en attente. Sans
/// réglages, elle attend ceux de son adresse.
fn key_serves(key: Option<&StoredKey>, config: Option<&DigestConfig>) -> bool {
    key.is_some_and(|key| config.is_none_or(|config| key.base_url == config.service.base_url))
}

/// Ce que la base garde de la synthèse.
struct Kept {
    config: Option<DigestConfig>,
    key: Option<StoredKey>,
    pending: Option<StoredKey>,
    entries: Vec<DigestEntry>,
    last_run: Option<DigestRun>,
    seen: u64,
}

/// Lit ce que l'état montre et les clés, pas le curseur ; une valeur
/// illisible est une erreur qui la nomme, jamais une valeur par défaut.
async fn kept(store: &SavedStore<'_>) -> Result<Kept> {
    Ok(Kept {
        config: store.read_value(CONFIG_KEY).await.context("réglages de la synthèse illisibles")?,
        // La cause n'est pas jointe : une erreur de lecture cite la valeur lue, ici la clé.
        key: store.read_value(SECRET_KEY).await.map_err(|_| anyhow::anyhow!("clé du service illisible"))?,
        pending: store
            .read_value(PENDING_KEY)
            .await
            .map_err(|_| anyhow::anyhow!("adresse en attente de confirmation illisible"))?,
        entries: store.read_value(ENTRIES_KEY).await.context("synthèses rangées illisibles")?,
        last_run: store.read_value(LAST_RUN_KEY).await.context("dernière exécution de la synthèse illisible")?,
        seen: store.read_value(SEEN_KEY).await.context("repère de lecture de la synthèse illisible")?,
    })
}

/// Les réglages tels qu'ils sont rangés, ou le refus qui dit quoi corriger.
/// Ce qui dépend de la session (canaux rejoints, admis) se vérifie ensuite.
fn checked(available: bool, mut config: DigestConfig) -> Result<DigestConfig> {
    if !available {
        return Err(anyhow::anyhow!(
            "La synthèse n'existe que dans l'app de bureau\u{a0}: elle ne peut pas être activée sur cet appareil."
        ));
    }
    config.service.base_url = checked_url(&config.service.base_url)?;
    check_model(&config.service.model)?;
    if let Some(effort) = &config.service.effort
        && !EFFORTS.contains(&effort.as_str())
    {
        return Err(anyhow::anyhow!(
            "Effort «\u{a0}{effort}\u{a0}» refusé\u{a0}: les valeurs possibles sont low, medium, high, xhigh et max."
        ));
    }
    if config.brief.chars().all(texte::invisible) {
        return Err(anyhow::anyhow!("Consigne refusée\u{a0}: elle est vide."));
    }
    if longer(&config.brief, BRIEF_CHARS) {
        return Err(anyhow::anyhow!("Consigne refusée\u{a0}: elle dépasse {BRIEF_CHARS} caractères."));
    }
    match &config.scope {
        DigestScope::Selected { rooms } => check_rooms(rooms)?,
        // La liste du mode « Tous » est celle du moteur, jamais celle de la page.
        DigestScope::All { rooms, dismissed } if !rooms.is_empty() || !dismissed.is_empty() => {
            return Err(anyhow::anyhow!(
                "Canaux refusés\u{a0}: en mode «\u{a0}Tous les canaux\u{a0}», la liste des canaux est tenue par l'app, pas envoyée."
            ));
        }
        DigestScope::All { .. } => {}
    }
    check_schedule(&config.schedule)?;
    check_answers(&config.answers)?;
    Ok(config)
}

/// L'adresse du service telle qu'elle est rangée : normalisée, sans barre
/// finale. En `https`, sans identifiant ni mot de passe, sans requête ni
/// fragment : un secret peut s'y loger, et le chemin d'un appel s'ajoute à la
/// fin. Une adresse `https` lisible a toujours un hôte. Aucun refus ne répète
/// l'adresse.
fn checked_url(base_url: &str) -> Result<String> {
    let url = Url::parse(base_url).map_err(|e| {
        let why = match e {
            url::ParseError::RelativeUrlWithoutBase => "elle doit commencer par https://".to_owned(),
            url::ParseError::EmptyHost => "il manque le nom du serveur".to_owned(),
            other => other.to_string(),
        };
        anyhow::anyhow!("Adresse du service illisible\u{a0}: {why}.")
    })?;
    if url.scheme() != "https" {
        return Err(anyhow::anyhow!("Adresse du service refusée\u{a0}: elle doit commencer par https://."));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(anyhow::anyhow!(
            "Adresse du service refusée\u{a0}: elle ne doit contenir ni identifiant ni mot de passe."
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(anyhow::anyhow!(
            "Adresse du service refusée\u{a0}: elle ne doit porter ni requête (après «\u{a0}?\u{a0}») ni fragment (après «\u{a0}#\u{a0}»)."
        ));
    }
    // Sans requête ni fragment, l'adresse finit par son chemin.
    let kept = url.as_str().trim_end_matches('/');
    if longer(kept, URL_CHARS) {
        return Err(anyhow::anyhow!(
            "Adresse du service refusée\u{a0}: elle dépasse {URL_CHARS} caractères, une fois ses caractères spéciaux encodés."
        ));
    }
    Ok(kept.to_owned())
}

fn check_model(model: &str) -> Result<()> {
    if model.is_empty() {
        return Err(anyhow::anyhow!("Modèle refusé\u{a0}: il est vide."));
    }
    if longer(model, MODEL_CHARS) {
        return Err(anyhow::anyhow!("Modèle refusé\u{a0}: il dépasse {MODEL_CHARS} caractères."));
    }
    if has_hidden(model) {
        return Err(anyhow::anyhow!("Modèle refusé\u{a0}: il contient une espace ou un caractère invisible."));
    }
    Ok(())
}

/// La clé telle qu'elle est rangée, sans les blancs autour. Aucun message ne
/// la répète.
fn checked_key(key: &str) -> Result<&str> {
    let key = key.trim();
    if key.is_empty() {
        return Err(anyhow::anyhow!("Clé du service refusée\u{a0}: elle est vide."));
    }
    if longer(key, SECRET_CHARS) {
        return Err(anyhow::anyhow!("Clé du service refusée\u{a0}: elle dépasse {SECRET_CHARS} caractères."));
    }
    if has_hidden(key) {
        return Err(anyhow::anyhow!(
            "Clé du service refusée\u{a0}: elle contient une espace ou un caractère invisible."
        ));
    }
    Ok(key)
}

/// Les canaux choisis : au moins un, chacun un identifiant de salon, une seule fois.
fn check_rooms(rooms: &[String]) -> Result<()> {
    if rooms.is_empty() {
        return Err(anyhow::anyhow!("Canaux refusés\u{a0}: aucun canal n'est choisi."));
    }
    for (index, room) in rooms.iter().enumerate() {
        parsed_room(room)?;
        if rooms[..index].contains(room) {
            return Err(anyhow::anyhow!("Canal «\u{a0}{room}\u{a0}» refusé\u{a0}: il est choisi deux fois."));
        }
    }
    Ok(())
}

fn check_schedule(schedule: &DigestSchedule) -> Result<()> {
    match schedule {
        DigestSchedule::Manual => Ok(()),
        DigestSchedule::Every { hours: 2 | 4 } => Ok(()),
        DigestSchedule::Every { hours } => {
            Err(anyhow::anyhow!("Rythme refusé\u{a0}: toutes les 2 ou 4 heures seulement, pas toutes les {hours}."))
        }
        DigestSchedule::Daily { at } if is_clock(at) => Ok(()),
        DigestSchedule::Daily { at } => Err(anyhow::anyhow!(
            "Heure «\u{a0}{at}\u{a0}» refusée\u{a0}: le format attendu est HH:MM, de 00:00 à 23:59."
        )),
    }
}

/// Une heure « HH:MM », de 00:00 à 23:59.
fn is_clock(at: &str) -> bool {
    let bytes = at.as_bytes();
    bytes.len() == 5
        && bytes[2] == b':'
        && [0, 1, 3, 4].iter().all(|&at| bytes[at].is_ascii_digit())
        && at[..2].parse::<u8>().is_ok_and(|hours| hours < 24)
        && at[3..].parse::<u8>().is_ok_and(|minutes| minutes < 60)
}

fn check_answers(answers: &DigestAnswers) -> Result<()> {
    if !["short", "detailed"].contains(&answers.length.as_str()) {
        return Err(anyhow::anyhow!(
            "Longueur «\u{a0}{}\u{a0}» refusée\u{a0}: les valeurs possibles sont short et detailed.",
            answers.length
        ));
    }
    if !["priority", "channel"].contains(&answers.grouping.as_str()) {
        return Err(anyhow::anyhow!(
            "Regroupement «\u{a0}{}\u{a0}» refusé\u{a0}: les valeurs possibles sont priority et channel.",
            answers.grouping
        ));
    }
    for (name, text) in
        [("role", &answers.role), ("mattersMore", &answers.matters_more), ("ignoreMore", &answers.ignore_more)]
    {
        if longer(text, ANSWER_CHARS) {
            return Err(anyhow::anyhow!(
                "Réponse «\u{a0}{name}\u{a0}» refusée\u{a0}: elle dépasse {ANSWER_CHARS} caractères."
            ));
        }
    }
    for (name, list) in [("matters", &answers.matters), ("ignore", &answers.ignore)] {
        if list.len() > CHOICES {
            return Err(anyhow::anyhow!(
                "Réponse «\u{a0}{name}\u{a0}» refusée\u{a0}: elle a plus de {CHOICES} éléments."
            ));
        }
        if list.iter().any(|choice| longer(choice, CHOICE_CHARS)) {
            return Err(anyhow::anyhow!(
                "Réponse «\u{a0}{name}\u{a0}» refusée\u{a0}: un élément dépasse {CHOICE_CHARS} caractères."
            ));
        }
    }
    Ok(())
}

/// Plus de `max` caractères : pas des octets, une lettre accentuée compte pour une.
fn longer(text: &str, max: usize) -> bool {
    text.chars().count() > max
}

/// Une espace, un contrôle ou un caractère qui ne s'affiche pas (sens
/// d'écriture, espace sans chasse, remplissage) : ni un nom de modèle ni une
/// clé n'en contiennent.
fn has_hidden(text: &str) -> bool {
    text.chars().any(texte::invisible)
}

/// Sur le banc d'essai : réglages rangés, refus, effacement, forme du JSON.
#[cfg(test)]
#[path = "digest_tests.rs"]
mod tests;
