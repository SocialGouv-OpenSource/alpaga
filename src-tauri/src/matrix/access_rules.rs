//! Règles d'accès Tchap des salons (#485), gardées sur l'appareil (#703).
//!
//! La synchronisation glissante de l'app ne demande pas l'état
//! `im.vector.room.access_rules` : sans copie locale, la règle de chaque salon
//! se lit sur le serveur. Avant #703, à chaque lancement, une requête par
//! salon, quatre à la fois, pendant la première synchronisation.
//!
//! Désormais, les règles lues sont gardées dans la base locale, chiffrées comme
//! les messages enregistrés : elles s'affichent dès le lancement. Seuls les
//! salons jamais lus le sont tout de suite. Les autres sont relus en fond, un à
//! la fois et à petit rythme, une fois le démarrage passé : un changement fait
//! pendant que l'app était fermée finit par s'afficher. Un changement reçu par
//! la synchronisation, lui, s'affiche aussitôt : la copie locale de l'état
//! l'emporte sur la règle gardée.
//!
//! Un salon sans règle d'accès (le serveur répond 404) est gardé comme tel,
//! et n'est plus redemandé (#735) : avant, il l'était à chaque lancement. Sa
//! règle, s'il en reçoit une, arrive par la synchronisation à son ouverture.
//! Une lecture qui échoue, elle, ne garde rien. Sans réponse du serveur Matrix
//! (réseau, erreur 5xx, page d'un pare-feu), elle est refaite un peu plus
//! tard, trois fois au plus ; refusée par le serveur, elle attend le
//! lancement suivant, ou l'ouverture du salon.

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use futures_util::{StreamExt, stream};
use matrix_sdk::{Client, Room};
use serde::{Deserialize, Serialize};

use super::{Arc, MatrixService, local_access_rule};
use crate::model::RoomMeta;

/// La règle d'accès Tchap d'un salon (`im.vector.room.access_rules`).
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AccessRule {
    /// Le salon n'en a pas, ou elle ne dit rien.
    Absent,
    /// Les externes n'y sont pas admis : `restricted`.
    Restricted,
    /// Les externes y sont admis : `unrestricted`.
    External,
    /// Un message direct : `direct`, posé par le serveur Tchap à sa création,
    /// que le compte le liste ou non dans `m.direct`.
    Direct,
    /// Une valeur que le moteur ne connaît pas, ou qui n'est pas un texte :
    /// rien ne dit si les externes y sont admis, et la synthèse ne le lit pas.
    Unknown,
}

impl AccessRule {
    /// La règle que dit le contenu de l'événement.
    pub(super) fn of(content: Option<&serde_json::Value>) -> Self {
        match content.and_then(|content| content.get("rule")).map(|rule| rule.as_str()) {
            None => Self::Absent,
            Some(Some("restricted")) => Self::Restricted,
            Some(Some("unrestricted")) => Self::External,
            Some(Some("direct")) => Self::Direct,
            Some(_) => Self::Unknown,
        }
    }

    /// Ce que la liste des salons en montre (colonne EXT) : `Some(true)` si
    /// les externes sont admis, `None` sans règle ou pour une règle inconnue.
    pub fn external(self) -> Option<bool> {
        match self {
            Self::Absent | Self::Unknown => None,
            Self::External => Some(true),
            Self::Restricted | Self::Direct => Some(false),
        }
    }
}

/// Les règles lues, par salon.
type Rules = HashMap<String, AccessRule>;

/// Les règles gardées, chiffrées, dans la base locale. « 3 » (#1033) : la
/// forme « 2 » ne retenait que l'admission des externes, et perdait la règle
/// `direct` d'un message direct ; elle n'est plus lue, et les salons sont
/// relus une fois sur le serveur. « 2 » (#735) avait remplacé une forme qui
/// gardait aussi les lectures en échec, comme des salons sans règle.
const RULES_KEY: &[u8] = b"alpaga.access_rules.3";
/// Attente de la session, avant de lire les règles gardées.
const SESSION_WAIT: Duration = Duration::from_secs(10);
/// Avant de relire un salon resté sans réponse du serveur : ce délai, puis le
/// double, puis le triple.
#[cfg(not(test))]
const RETRY_AFTER: Duration = Duration::from_secs(60);
#[cfg(test)]
const RETRY_AFTER: Duration = Duration::from_millis(300);
/// Relectures d'un salon resté sans réponse, par session.
const RETRIES: u32 = 3;

/// Ce que donne la lecture de la règle d'un salon sur le serveur.
enum Read {
    /// Lue : [`AccessRule::Absent`] si le salon n'en a pas.
    Rule(AccessRule),
    /// Refusée par le serveur Matrix (4xx) : inutile de la redemander.
    Refused,
    /// Sans réponse du serveur Matrix (réseau, 5xx, page d'un pare-feu) : à relire.
    Unreachable,
}
/// Avant la relecture en fond : le démarrage passe d'abord.
const RECHECK_AFTER: Duration = Duration::from_secs(60);
/// Entre deux salons relus en fond.
const RECHECK_PAUSE: Duration = Duration::from_secs(2);

impl MatrixService {
    /// Règle d'accès de chaque salon rejoint, dès la première liste (#485) :
    /// l'étiquette EXT s'affiche sans ouvrir le salon. Les règles gardées
    /// d'abord, puis celles des salons jamais lus, puis la relecture en fond.
    pub(super) async fn fetch_access_rules(self: Arc<Self>, client: Client) {
        // À la relance, la première liste vient de la base locale, parfois avant
        // que la session soit rangée. Sans elle, les règles gardées ne se lisent
        // pas, et chaque salon serait redemandé au serveur (#735).
        let deadline = Instant::now() + SESSION_WAIT;
        while self.active.lock().await.is_none() {
            if Instant::now() >= deadline {
                // On continue sans elles : les salons sont lus sur le serveur, comme
                // avant #733. S'arrêter ici laisserait toute la session sans règles.
                tracing::warn!(
                    "règles d'accès : session pas prête après {} s, les règles gardées ne sont pas lues",
                    SESSION_WAIT.as_secs()
                );
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let kept = self.kept_access_rules().await;
        if !kept.is_empty() {
            {
                let mut rules = self.access_rules.lock().unwrap();
                for (room_id, rule) in &kept {
                    rules.entry(room_id.clone()).or_insert(*rule);
                }
            }
            // La liste se recalcule avec elles : la colonne EXT, sans attendre le réseau.
            self.rooms_refresh.notify_one();
        }
        // À relire en fond : les règles connues. Un salon sans règle n'est pas redemandé (#735).
        let recheck: Vec<Room> = client
            .joined_rooms()
            .into_iter()
            .filter(|room| kept.get(room.room_id().as_str()).is_some_and(|rule| *rule != AccessRule::Absent))
            .collect();
        // Désormais, les salons jamais lus le sont dès leur arrivée (#734).
        *self.access_asked.lock().unwrap() = Some(HashSet::new());
        self.clone().fetch_new_access_rules(client).await;
        // La relecture en fond suit la session : elle s'arrête à sa fin.
        if !recheck.is_empty()
            && let Some(active) = self.active.lock().await.as_mut()
        {
            active.tasks.push(tauri::async_runtime::spawn(self.clone().recheck_access_rules(recheck)));
        }
    }

    /// Règle des salons jamais lus : à la première liste, puis à l'arrivée de
    /// chaque salon dans la liste (#734). Avant, seuls ceux de la première
    /// liste étaient lus, et ceux arrivés ensuite attendaient d'être ouverts.
    /// Chaque salon n'est demandé qu'une fois par session. Rien avant que les
    /// règles gardées soient chargées : elles évitent la plupart des requêtes.
    pub(super) async fn fetch_new_access_rules(self: Arc<Self>, client: Client) {
        let rooms: Vec<Room> = {
            let mut asked = self.access_asked.lock().unwrap();
            let Some(asked) = asked.as_mut() else { return };
            let known = self.access_rules.lock().unwrap();
            client
                .joined_rooms()
                .into_iter()
                .filter(|room| {
                    let id = room.room_id().as_str();
                    !known.contains_key(id) && asked.insert(id.to_owned())
                })
                .collect()
        };
        if rooms.is_empty() {
            return;
        }
        let unreachable: Vec<Room> = stream::iter(rooms)
            .map(|room| {
                let this = self.clone();
                async move {
                    let again = local_access_rule(&room).await.is_none() && !this.fetch_access_rule(room.clone()).await;
                    again.then_some(room)
                }
            })
            .buffer_unordered(4)
            .filter_map(|room| async move { room })
            .collect()
            .await;
        self.keep_access_rules().await;
        // Restés sans réponse du serveur : relus plus tard, avec la session.
        if !unreachable.is_empty()
            && let Some(active) = self.active.lock().await.as_mut()
        {
            active.tasks.push(tauri::async_runtime::spawn(self.clone().retry_access_rules(unreachable)));
        }
    }

    /// Relit les salons restés sans réponse du serveur : après `RETRY_AFTER`,
    /// puis le double, puis le triple. Un refus du serveur arrête là pour ce salon.
    async fn retry_access_rules(self: Arc<Self>, mut rooms: Vec<Room>) {
        for attempt in 1..=RETRIES {
            tokio::time::sleep(RETRY_AFTER * attempt).await;
            let mut left = Vec::new();
            let mut read = false;
            for room in rooms {
                if local_access_rule(&room).await.is_some() {
                    continue;
                }
                match read_access_rule(&room).await {
                    Read::Rule(rule) => {
                        let room_id = room.room_id().to_string();
                        self.access_rules.lock().unwrap().insert(room_id.clone(), rule);
                        let _ = self.app.emit("room-meta", RoomMeta { room_id, external: rule.external() });
                        read = true;
                    }
                    Read::Refused => {}
                    Read::Unreachable => left.push(room),
                }
            }
            if read {
                self.keep_access_rules().await;
            }
            if left.is_empty() {
                return;
            }
            rooms = left;
        }
        tracing::warn!("règles d'accès : {} salon(s) sans réponse du serveur après {RETRIES} relectures", rooms.len());
    }

    /// Relit en fond les règles gardées, un salon à la fois. Seul un
    /// changement est envoyé à l'interface.
    async fn recheck_access_rules(self: Arc<Self>, rooms: Vec<Room>) {
        tokio::time::sleep(RECHECK_AFTER).await;
        let mut changed = false;
        for room in rooms {
            if local_access_rule(&room).await.is_none()
                && let Read::Rule(rule) = read_access_rule(&room).await
            {
                let room_id = room.room_id().to_string();
                let before = self.access_rules.lock().unwrap().insert(room_id.clone(), rule);
                if before != Some(rule) {
                    changed = true;
                    let _ = self.app.emit("room-meta", RoomMeta { room_id, external: rule.external() });
                }
            }
            tokio::time::sleep(RECHECK_PAUSE).await;
        }
        if changed {
            self.keep_access_rules().await;
        }
    }

    /// Lit la règle d'accès Tchap d'un salon (externes autorisés ou non). Une
    /// lecture qui échoue ne change rien : ni règle retenue, ni interface
    /// prévenue. Rend faux si le serveur n'a pas répondu : à relire plus tard.
    pub(super) async fn fetch_access_rule(self: Arc<Self>, room: Room) -> bool {
        let room_id = room.room_id().to_string();
        match read_access_rule(&room).await {
            Read::Rule(rule) => {
                self.access_rules.lock().unwrap().insert(room_id.clone(), rule);
                let _ = self.app.emit("room-meta", RoomMeta { room_id, external: rule.external() });
                true
            }
            Read::Refused => true,
            Read::Unreachable => false,
        }
    }

    /// La règle du salon lue sur le serveur à l'instant, retenue comme les
    /// autres ; `None` si la lecture échoue, refusée ou sans réponse. Ni la
    /// copie locale ni la règle gardée ne la remplacent : elles peuvent dater.
    #[cfg_attr(not(test), expect(dead_code, reason = "la lecture de la synthèse (#1021) l'emploie"))]
    pub(super) async fn server_access_rule(&self, room: &Room) -> Option<AccessRule> {
        let Read::Rule(rule) = read_access_rule(room).await else { return None };
        let room_id = room.room_id().to_string();
        let before = self.access_rules.lock().unwrap().insert(room_id.clone(), rule);
        if before != Some(rule) {
            let _ = self.app.emit("room-meta", RoomMeta { room_id, external: rule.external() });
        }
        Some(rule)
    }

    /// Les règles gardées dans la base locale ; aucune si elle est illisible.
    pub(super) async fn kept_access_rules(&self) -> Rules {
        let kept = match self.saved_store().await {
            Ok(store) => store.read_value::<Rules>(RULES_KEY).await,
            Err(e) => Err(e),
        };
        kept.unwrap_or_else(|e| {
            tracing::warn!("règles d'accès gardées illisibles : {e:#}");
            Rules::new()
        })
    }

    /// Garde les règles lues dans la base locale.
    async fn keep_access_rules(&self) {
        let rules = self.access_rules.lock().unwrap().clone();
        if rules.is_empty() {
            return;
        }
        let kept = match self.saved_store().await {
            Ok(store) => store.write_value(RULES_KEY, &rules).await,
            Err(e) => Err(e),
        };
        if let Err(e) = kept {
            tracing::warn!("règles d'accès non gardées : {e:#}");
        }
    }
}

/// La règle d'un salon, lue sur le serveur.
async fn read_access_rule(room: &Room) -> Read {
    match super::access_rules_state(&room.client(), room.room_id()).await {
        Ok(content) => Read::Rule(AccessRule::of(content.as_ref())),
        // Une erreur Matrix en 4xx : le serveur a répondu, et refuse.
        Err(e)
            if e.client_api_error_kind().is_some()
                && e.as_client_api_error().is_some_and(|api| api.status_code.is_client_error()) =>
        {
            tracing::debug!("règle d'accès refusée par le serveur : {e}");
            Read::Refused
        }
        Err(e) => {
            tracing::debug!("règle d'accès sans réponse du serveur, à relire plus tard : {e}");
            Read::Unreachable
        }
    }
}
