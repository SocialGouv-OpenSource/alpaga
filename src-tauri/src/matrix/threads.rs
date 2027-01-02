//! « Mes fils » : les fils de discussion où l'utilisateur a participé, dans
//! tous les salons rejoints. C'est le filtre « Mes fils » d'Element appliqué à
//! tous les salons à la fois, comme la vue « Threads » de Mattermost.
//!
//! Le serveur les liste salon par salon (`GET /rooms/{id}/threads`, filtre
//! `participated`) : une passe parcourt les salons rejoints, quelques-uns à la
//! fois. Le résultat reste en mémoire, jamais sur le disque, car il contient
//! le début des messages, déchiffrés. Un salon n'est redemandé que si son
//! activité a changé depuis, ou au bout d'une demi-heure.
//!
//! Le serveur prend les fils du salon par pages, les plus récemment actifs
//! d'abord, puis ne garde de chaque page que ceux où l'on a participé : une page
//! peut être vide et avoir une suite. La première recherche d'un salon lit donc
//! jusqu'à [`FIRST_PAGES`] pages (#1644) ; les suivantes n'en lisent qu'une. Un fil
//! déjà connu qui n'est plus dans cette page reste dans « Mes fils » (#517).
//!
//! Un fil suivi sans y avoir écrit (`followed.rs`, #1773) n'est pas dans cette liste :
//! il se cherche parmi les fils récents de tous, une page pour tout le salon. Sa racine
//! n'est demandée à part que la première fois, s'il n'y est pas.
//!
//! « Tous les fils » demande de même les fils de tous (`all`), mais seulement quand on
//! choisit cet affichage, pour les salons que l'interface nomme (ceux de l'équipe
//! ouverte), et une page par salon (#1644).

use std::sync::atomic::{AtomicBool, AtomicU64};

use matrix_sdk::{
    deserialized_responses::TimelineEvent,
    notification_settings::RoomNotificationMode,
    ruma::{
        MilliSecondsSinceUnixEpoch,
        api::client::threads::get_threads::v1::IncludeThreads,
        events::{
            AnySyncMessageLikeEvent, AnySyncTimelineEvent, SyncMessageLikeEvent,
            receipt::{ReceiptThread, ReceiptType as ReceiptKind},
        },
    },
};
use serde::Serialize;

use super::{
    Arc, Client, Context, Duration, EventId, HashMap, HashSet, Instant, ListThreadsOptions, MatrixService, MessageType,
    Ordering, Raw, Result, Room, RoomId, StdMutex, StreamExt, UserId, extract_thread_root, fallback_name, followed,
    receipts,
};
use crate::model::{Message, ThreadInfo};

/// Salons interrogés en même temps : la passe reste discrète pour le serveur.
const PARALLEL: usize = 3;

/// Fils demandés par page, les plus récemment actifs d'abord.
const PER_PAGE: u32 = 20;

/// Pages lues à la première recherche d'un salon : ses 100 fils les plus récents.
const FIRST_PAGES: usize = 5;

/// Au-delà, un salon sans activité nouvelle est quand même redemandé.
const MAX_AGE: Duration = Duration::from_secs(30 * 60);

/// Entre deux passes : rouvrir souvent la vue ne relance pas de requêtes. Les
/// nouvelles réponses arrivent entre-temps salon par salon (`threads_refresh`).
const MIN_INTERVAL: Duration = Duration::from_secs(60);

/// Pendant une passe, la liste est renvoyée à l'interface tous les N salons.
const EMIT_EVERY: usize = 10;
/// Un lien n'attend pas plus la réponse du serveur : il s'ouvre dans le canal.
const LINK_PATIENCE: Duration = Duration::from_secs(3);

/// Fil où l'utilisateur a participé, avec sa racine.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipatedThread {
    pub room_id: String,
    pub root: Message,
    /// Réponses plus récentes que le dernier accusé de lecture connu du fil.
    pub unread: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipatedUpdate {
    pub items: Vec<ParticipatedThread>,
    /// Une passe est en cours : la liste peut encore s'allonger.
    pub loading: bool,
    /// Salons dont le serveur a refusé les fils : il peut en manquer.
    pub missing: Vec<String>,
}

/// Les deux listes demandées au serveur.
#[derive(Clone, Copy, PartialEq)]
enum List {
    /// « Mes fils ».
    Mine,
    /// « Tous les fils » de l'équipe ouverte.
    All,
}

struct RoomThreads {
    /// La première recherche est allée au bout de ses pages. Sinon, elle est à refaire.
    searched: bool,
    /// Activité du salon (horodatage de la synchronisation) lors de la demande.
    stamp: Option<u64>,
    fetched: Instant,
    threads: Vec<ParticipatedThread>,
    /// Dernière réponse de chaque fil (racine → réponse), telle que le serveur
    /// l'a jointe à la racine : de quoi redire si le fil est lu.
    latest: HashMap<String, TimelineEvent>,
}

impl RoomThreads {
    /// Le salon a eu de l'activité depuis la demande, ou elle date.
    fn stale(&self, room: &Room) -> bool {
        self.stamp != room.recency_stamp().map(u64::from) || self.fetched.elapsed() > MAX_AGE
    }
}

/// Ce qu'a donné la demande des fils d'un salon.
#[derive(Clone, Copy, PartialEq)]
enum Fetched {
    Same,
    Changed,
    /// Le serveur a refusé une page. Ce que les précédentes ont donné est gardé.
    Failed {
        changed: bool,
    },
}

impl Fetched {
    fn changed(self) -> bool {
        matches!(self, Self::Changed | Self::Failed { changed: true })
    }
}

/// Fils d'une des deux listes, salon par salon (champs de `MatrixService`).
#[derive(Default)]
pub(super) struct Participated {
    rooms: StdMutex<HashMap<String, RoomThreads>>,
    /// Salons refusés à la dernière demande.
    missing: StdMutex<HashSet<String>>,
    running: AtomicBool,
    /// « Tous les fils » : numéro de la dernière demande. Une autre équipe ouverte
    /// arrête la recherche de la précédente.
    turn: AtomicU64,
    /// Fin de la dernière passe complète.
    last_pass: StdMutex<Option<Instant>>,
    /// Change à chaque déconnexion : le résultat d'une passe lancée avant est jeté.
    epoch: AtomicU64,
}

impl Participated {
    /// À la déconnexion : plus rien ne reste en mémoire.
    pub(super) fn clear(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.rooms.lock().unwrap().clear();
        self.missing.lock().unwrap().clear();
        *self.last_pass.lock().unwrap() = None;
        self.running.store(false, Ordering::SeqCst);
    }

    /// Une passe peut commencer : aucune en cours, et la dernière n'est pas trop proche.
    fn start_pass(&self) -> bool {
        let recent = self.last_pass.lock().unwrap().is_some_and(|end| end.elapsed() < MIN_INTERVAL);
        !recent && !self.running.swap(true, Ordering::SeqCst)
    }

    /// Tous les fils connus, les plus récemment actifs d'abord.
    fn items(&self) -> Vec<ParticipatedThread> {
        let mut items: Vec<ParticipatedThread> =
            self.rooms.lock().unwrap().values().flat_map(|room| room.threads.iter().cloned()).collect();
        items.sort_by_key(|thread| std::cmp::Reverse(activity(thread)));
        items
    }

    /// Le salon a été lu, et ce fil n'y était pas.
    fn lacks(&self, room_id: &str, root: &str) -> bool {
        let rooms = self.rooms.lock().unwrap();
        rooms.get(room_id).is_some_and(|known| !known.threads.iter().any(|thread| thread.root.id == root))
    }

    fn update(&self) -> ParticipatedUpdate {
        let mut missing: Vec<String> = self.missing.lock().unwrap().iter().cloned().collect();
        missing.sort_unstable();
        ParticipatedUpdate { items: self.items(), loading: self.running.load(Ordering::SeqCst), missing }
    }
}

/// Dernière activité d'un fil : sa dernière réponse, sinon sa racine.
fn activity(thread: &ParticipatedThread) -> u64 {
    thread.root.thread.as_ref().and_then(|info| info.latest_ts).unwrap_or(thread.root.ts)
}

/// Ce qui, dans la liste d'un salon, change ce que montre l'interface.
fn fingerprint(threads: &[ParticipatedThread]) -> Vec<(Option<&str>, u32, Option<u64>, bool)> {
    threads
        .iter()
        .map(|thread| {
            let info = thread.root.thread.as_ref();
            (
                thread.root.event_id.as_deref(),
                info.map_or(0, |info| info.count),
                info.and_then(|info| info.latest_ts),
                thread.unread,
            )
        })
        .collect()
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn threads_participated(service: tauri::State<'_, Arc<MatrixService>>) -> Result<ParticipatedUpdate, String> {
    service.inner().clone().participated_threads().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn threads_all(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_ids: Vec<String>,
) -> Result<ParticipatedUpdate, String> {
    service.inner().clone().all_threads(room_ids).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn threads_refresh(service: tauri::State<'_, Arc<MatrixService>>, room_id: String) -> Result<(), String> {
    service.inner().clone().refresh_participated(room_id).await.map_err(crate::fail)
}

impl MatrixService {
    /// Fils où l'utilisateur a participé, tels que connus maintenant. Lance au
    /// besoin une passe sur les salons rejoints : la suite arrive par
    /// l'événement `participated-threads`.
    pub async fn participated_threads(self: Arc<Self>) -> Result<ParticipatedUpdate> {
        let client = self.client().await?;
        if self.participated.start_pass() {
            let epoch = self.participated.epoch.load(Ordering::SeqCst);
            self.spawn_in_session(self.clone().participated_pass(client, epoch));
        }
        Ok(self.participated.update())
    }

    /// « Tous les fils » de ces salons, tels que connus maintenant. Demande au serveur
    /// ceux qui manquent : la suite arrive par l'événement `all-threads`.
    pub async fn all_threads(self: Arc<Self>, room_ids: Vec<String>) -> Result<ParticipatedUpdate> {
        let client = self.client().await?;
        let lists = &self.team_threads;
        let epoch = lists.epoch.load(Ordering::SeqCst);
        let turn = lists.turn.fetch_add(1, Ordering::SeqCst) + 1;
        let due = self.rooms_to_search(List::All, &client, |room, known| {
            room_ids.iter().any(|wanted| wanted == room.room_id().as_str())
                && known.is_none_or(|known| known.stale(room) && known.fetched.elapsed() > MIN_INTERVAL)
        });
        // Rien à demander : la réponse le dit elle-même. Un événement « fini » pourrait
        // arriver avant elle, et l'interface resterait sur « recherche en cours ».
        lists.running.store(!due.is_empty(), Ordering::SeqCst);
        if !due.is_empty() {
            self.spawn_in_session(self.clone().all_pass(due, epoch, turn));
        }
        Ok(lists.update())
    }

    async fn all_pass(self: Arc<Self>, due: Vec<Room>, epoch: u64, turn: u64) {
        let lists = &self.team_threads;
        let current = || lists.epoch.load(Ordering::SeqCst) == epoch && lists.turn.load(Ordering::SeqCst) == turn;
        let Some(refused) = self.search(List::All, due, epoch, &current).await else { return };
        if self.search(List::All, refused, epoch, &current).await.is_some() && current() {
            lists.running.store(false, Ordering::SeqCst);
            self.emit_threads(List::All);
        }
    }

    /// « Mes fils » a cherché dans ce salon sans y trouver ce fil (#1773).
    pub(super) fn participated_lacks(&self, room_id: &str, root: &str) -> bool {
        self.participated.lacks(room_id, root)
    }

    fn threads_of(&self, list: List) -> &Participated {
        match list {
            List::Mine => &self.participated,
            List::All => &self.team_threads,
        }
    }

    /// La racine du fil où est ce message, pour un lien qui n'en dit rien (#1646).
    /// `None` : il est dans le canal, racine d'un fil comprise.
    pub async fn thread_of(&self, room_id: String, event_id: String) -> Result<Option<String>> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon inconnu")?;
        let event_id = EventId::parse(&event_id)?;
        let event = room.load_or_fetch_event(&event_id, None);
        let event = tokio::time::timeout(LINK_PATIENCE, event).await.context("le serveur tarde")??;
        Ok(extract_thread_root(event.raw()).map(|root| root.to_string()))
    }

    /// Redemande tout de suite les fils d'un salon (réponse envoyée, fil lu,
    /// nouvelle réponse), puis renvoie la liste si elle a changé.
    pub async fn refresh_participated(self: Arc<Self>, room_id: String) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon inconnu")?;
        let epoch = self.participated.epoch.load(Ordering::SeqCst);
        if self.fetch_threads(List::Mine, &room, epoch).await.changed() {
            self.emit_threads(List::Mine);
        }
        Ok(())
    }

    /// Passe sur les salons rejoints dont la liste est absente ou dépassée,
    /// les plus actifs d'abord. Avant de finir, elle prend les salons arrivés
    /// entre-temps, puis redemande une fois ceux que le serveur a refusés (#1644).
    async fn participated_pass(self: Arc<Self>, client: Client, epoch: u64) {
        let current = || self.participated.epoch.load(Ordering::SeqCst) == epoch;
        let mut due = self.rooms_to_search(List::Mine, &client, |room, known| {
            known.is_none_or(|known| !known.searched || known.stale(room))
        });
        let mut asked: HashSet<String> = HashSet::new();
        let mut refused: Vec<Room> = Vec::new();
        let mut retried = false;
        loop {
            asked.extend(due.iter().map(|room| room.room_id().to_string()));
            match self.search(List::Mine, due, epoch, &current).await {
                Some(rooms) => refused.extend(rooms),
                None => return,
            }
            due = self.rooms_to_search(List::Mine, &client, |room, known| {
                known.is_none() && !asked.contains(room.room_id().as_str())
            });
            if due.is_empty() && !retried {
                retried = true;
                due = std::mem::take(&mut refused);
            }
            if due.is_empty() {
                break;
            }
        }
        // Salons quittés depuis la passe précédente.
        let joined: HashSet<String> = client.joined_rooms().iter().map(|room| room.room_id().to_string()).collect();
        self.participated.rooms.lock().unwrap().retain(|room_id, _| joined.contains(room_id));
        self.participated.missing.lock().unwrap().retain(|room_id| joined.contains(room_id));
        if current() {
            *self.participated.last_pass.lock().unwrap() = Some(Instant::now());
            self.participated.running.store(false, Ordering::SeqCst);
            self.emit_threads(List::Mine);
        }
    }

    /// Demande les fils de ces salons, quelques-uns à la fois, et rend ceux que le serveur
    /// a refusés. `None` : la recherche n'a plus lieu d'être (`current`).
    async fn search(
        self: &Arc<Self>,
        list: List,
        rooms: Vec<Room>,
        epoch: u64,
        current: &(impl Fn() -> bool + Sync),
    ) -> Option<Vec<Room>> {
        let mut fetched = futures_util::stream::iter(rooms)
            .map(|room| {
                let this = self.clone();
                async move {
                    let fetched = this.fetch_threads(list, &room, epoch).await;
                    (room, fetched)
                }
            })
            .buffer_unordered(PARALLEL);
        let mut refused = Vec::new();
        let mut done = 0;
        let mut changed = false;
        while let Some((room, fetched)) = fetched.next().await {
            if !current() {
                return None;
            }
            if matches!(fetched, Fetched::Failed { .. }) {
                refused.push(room);
            }
            changed |= fetched.changed();
            done += 1;
            if changed && done % EMIT_EVERY == 0 {
                self.emit_threads(list);
                changed = false;
            }
        }
        Some(refused)
    }

    /// Salons rejoints que `wanted` retient, d'après ce qu'on sait déjà de leurs
    /// fils, les plus actifs d'abord.
    fn rooms_to_search(
        &self,
        list: List,
        client: &Client,
        wanted: impl Fn(&Room, Option<&RoomThreads>) -> bool,
    ) -> Vec<Room> {
        let mut rooms = client.joined_rooms();
        let known = self.threads_of(list).rooms.lock().unwrap();
        rooms.retain(|room| !room.is_space() && wanted(room, known.get(room.room_id().as_str())));
        rooms.sort_by_key(|room| std::cmp::Reverse(room.recency_stamp()));
        rooms
    }

    /// Fils du salon pour cette liste, d'après le serveur.
    async fn fetch_threads(&self, list: List, room: &Room, epoch: u64) -> Fetched {
        let lists = self.threads_of(list);
        let stamp = room.recency_stamp().map(u64::from);
        let searched = lists.rooms.lock().unwrap().get(room.room_id().as_str()).is_some_and(|known| known.searched);
        let (include, pages) = match list {
            List::Mine => (IncludeThreads::Participated, if searched { 1 } else { FIRST_PAGES }),
            List::All => (IncludeThreads::All, 1),
        };
        let mut roots = Vec::new();
        let mut next = None;
        let mut failed = false;
        for page in 0..pages {
            let options = ListThreadsOptions {
                include_threads: include.clone(),
                limit: Some(PER_PAGE.into()),
                from: next.take(),
            };
            match room.list_threads(options).await {
                Ok(listed) => {
                    roots.extend(listed.chunk);
                    next = listed.prev_batch_token;
                }
                Err(error) => {
                    tracing::debug!(%error, room_id = %room.room_id(), page, "fils du salon");
                    failed = true;
                }
            }
            if lists.epoch.load(Ordering::SeqCst) != epoch {
                return Fetched::Same;
            }
            if failed && page == 0 {
                lists.missing.lock().unwrap().insert(room.room_id().to_string());
                return Fetched::Failed { changed: false };
            }
            if next.is_none() {
                break;
            }
        }
        let more = failed || next.is_some();
        // Un fil qui reçoit une réponse entre deux pages peut être dans les deux.
        let mut listed = HashSet::new();
        roots.retain(|event| event.event_id().is_none_or(|id| listed.insert(id.to_owned())));
        // Fils suivis sans y avoir écrit. Une seule page de tous les fils du salon les
        // relit ensemble : une réponse de plus les y ramène. Un fil déjà connu, absent de
        // cette page, n'a pas changé ; un fil encore inconnu se demande, lui, un à un.
        let mut unchanged: HashSet<String> = HashSet::new();
        let mut chosen = match list {
            List::Mine => followed::followed_in(&room.client(), room.room_id()).await,
            List::All => Vec::new(),
        };
        chosen.retain(|root| !listed.iter().any(|id| id.as_str() == root));
        if !chosen.is_empty() {
            let options =
                ListThreadsOptions { include_threads: IncludeThreads::All, limit: Some(PER_PAGE.into()), from: None };
            let mut recent = match room.list_threads(options).await {
                Ok(listed) => listed.chunk,
                Err(error) => {
                    tracing::debug!(%error, room_id = %room.room_id(), "fils récents du salon");
                    Vec::new()
                }
            };
            let known: HashSet<String> = {
                let rooms = lists.rooms.lock().unwrap();
                let known = rooms.get(room.room_id().as_str());
                known.map_or_else(HashSet::new, |known| known.threads.iter().map(|t| t.root.id.clone()).collect())
            };
            for root in chosen {
                let Ok(id) = EventId::parse(&root) else { continue };
                let found =
                    recent.iter().position(|event| event.event_id().is_some_and(|found| found.as_str() == root));
                if let Some(at) = found {
                    roots.push(recent.swap_remove(at));
                } else if known.contains(&root) {
                    unchanged.insert(root);
                } else {
                    match room.event(&id, None).await {
                        Ok(event) => roots.push(event),
                        Err(error) => tracing::debug!(%error, room_id = %room.room_id(), "fil suivi"),
                    }
                }
            }
        }
        let mut threads = Vec::with_capacity(roots.len());
        let mut latest = HashMap::new();
        for event in &roots {
            if let Some((thread, reply)) = self.participated_thread(room, event).await {
                if let Some(reply) = reply {
                    latest.insert(thread.root.id.clone(), reply);
                }
                threads.push(thread);
            }
        }
        // Il reste d'autres pages : un fil connu, absent de celle-ci, n'a pas
        // disparu, d'autres fils du salon ont seulement eu des réponses plus
        // récentes. Il reste, avec son résumé (inchangé : une réponse de plus
        // l'aurait ramené dans cette page) ; seul son état lu se redit. De même pour un
        // fil suivi que le serveur n'a pas rendu cette fois.
        if more || !unchanged.is_empty() {
            let kept: Vec<(ParticipatedThread, Option<TimelineEvent>)> = {
                let rooms = lists.rooms.lock().unwrap();
                rooms.get(room.room_id().as_str()).map_or_else(Vec::new, |known| {
                    let listed = |id: &str| threads.iter().any(|thread| thread.root.id == id);
                    let absent = known
                        .threads
                        .iter()
                        .filter(|thread| !listed(&thread.root.id) && (more || unchanged.contains(&thread.root.id)));
                    absent.map(|thread| (thread.clone(), known.latest.get(&thread.root.id).cloned())).collect()
                })
            };
            for (mut thread, reply) in kept {
                if let Ok(root) = EventId::parse(&thread.root.id) {
                    thread.unread = unread_thread(room, &root, reply.as_ref()).await;
                }
                if let Some(reply) = reply {
                    latest.insert(thread.root.id.clone(), reply);
                }
                threads.push(thread);
            }
        }
        if lists.epoch.load(Ordering::SeqCst) != epoch {
            return Fetched::Same;
        }
        let mut rooms = lists.rooms.lock().unwrap();
        let changed =
            rooms.get(room.room_id().as_str()).is_none_or(|known| fingerprint(&known.threads) != fingerprint(&threads));
        let known = RoomThreads { searched: searched || !failed, stamp, fetched: Instant::now(), threads, latest };
        rooms.insert(room.room_id().to_string(), known);
        let mut missing = lists.missing.lock().unwrap();
        if failed {
            missing.insert(room.room_id().to_string());
        } else {
            missing.remove(room.room_id().as_str());
        }
        match (failed, changed) {
            (true, changed) => Fetched::Failed { changed },
            (false, true) => Fetched::Changed,
            (false, false) => Fetched::Same,
        }
    }

    /// Racine d'un fil telle que la liste du serveur la donne (déchiffrée par
    /// le SDK quand il a la clé), avec le résumé du fil ; et la dernière
    /// réponse du fil, jointe à la racine.
    async fn participated_thread(
        &self,
        room: &Room,
        event: &TimelineEvent,
    ) -> Option<(ParticipatedThread, Option<TimelineEvent>)> {
        let event_id = event.event_id()?.to_owned();
        let sender = event.sender()?;
        let summary = event.thread_summary()?;
        let latest = event.bundled_latest_thread_event();
        let own = room.own_user_id();
        let (kind, body) = root_content(event.raw());
        let (sender_name, sender_avatar) = self.person(room, &sender).await;
        let latest_sender = match latest.as_ref().and_then(TimelineEvent::sender) {
            Some(user) => Some(self.person(room, &user).await.0),
            None => None,
        };
        let latest_ts = latest.as_ref().and_then(reply_ts).map(|ts| u64::from(ts.0));
        let unread = unread_thread(room, &event_id, latest.as_ref()).await;
        let thread = ParticipatedThread {
            room_id: room.room_id().to_string(),
            unread,
            root: Message {
                id: event_id.to_string(),
                event_id: Some(event_id.to_string()),
                own: sender.as_str() == own.as_str(),
                sender: sender.to_string(),
                sender_name,
                sender_avatar,
                ts: event.timestamp().map_or(0, |ts| u64::from(ts.0)),
                body,
                html: None,
                kind,
                attachment: None,
                link_previews: Vec::new(),
                highlighted: false,
                edited: false,
                reactions: Vec::new(),
                thread: Some(ThreadInfo { count: summary.num_replies, latest_ts, latest_sender }),
                send_state: None,
                readers: Vec::new(),
                readers_count: 0,
                reply_to: None,
                poll: None,
                location: None,
                device_warning: None,
            },
        };
        Some((thread, latest))
    }

    /// Nom et avatar d'une personne : déjà connus, sinon sa fiche de membre
    /// dans la base locale, sinon un nom tiré de son identifiant.
    pub(super) async fn person(&self, room: &Room, user: &UserId) -> (String, Option<String>) {
        let name = self.names.lock().unwrap().get(user.as_str()).cloned();
        let avatar = self.avatars.lock().unwrap().get(user.as_str()).cloned();
        if let Some(name) = name {
            return (name, avatar);
        }
        let member = room.get_member_no_sync(user).await.ok().flatten();
        let member_name = member
            .as_ref()
            .and_then(|m| m.display_name())
            .filter(|n| crate::notifications::readable(n))
            .map(str::to_owned);
        let member_avatar = member.as_ref().and_then(|m| m.avatar_url()).map(|url| url.to_string());
        if let Some(name) = &member_name {
            self.names.lock().unwrap().insert(user.to_string(), name.clone());
        }
        if let Some(url) = &member_avatar {
            self.avatars.lock().unwrap().insert(user.to_string(), url.clone());
        }
        (member_name.unwrap_or_else(|| fallback_name(user.as_str())), member_avatar.or(avatar))
    }

    fn emit_threads(&self, list: List) {
        let event = match list {
            List::Mine => "participated-threads",
            List::All => "all-threads",
        };
        let _ = self.app.emit(event, self.threads_of(list).update());
    }
}

/// Genre et texte d'une racine de fil, d'après l'événement (déjà déchiffré
/// quand le SDK avait la clé).
pub(super) fn root_content(raw: &Raw<AnySyncTimelineEvent>) -> (&'static str, String) {
    match raw.deserialize() {
        Ok(AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(event))) => match event {
            SyncMessageLikeEvent::Original(event) => {
                let kind = match &event.content.msgtype {
                    MessageType::Notice(_) => "notice",
                    MessageType::Emote(_) => "emote",
                    MessageType::Image(_) => "image",
                    MessageType::File(_) => "file",
                    MessageType::Video(_) => "video",
                    MessageType::Audio(_) => "audio",
                    _ => "text",
                };
                (kind, event.content.body().to_owned())
            }
            SyncMessageLikeEvent::Redacted(_) => ("redacted", "Message supprimé".to_owned()),
        },
        Ok(AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomEncrypted(_))) => {
            ("utd", "Message chiffré\u{a0}: la clé n’est pas encore disponible sur cet appareil.".to_owned())
        }
        Ok(AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::Sticker(_))) => {
            ("other", "Autocollant".to_owned())
        }
        _ => ("other", "Message".to_owned()),
    }
}

/// Heure de la dernière réponse d'un fil, jointe à sa racine par le serveur.
/// Pas `TimelineEvent::timestamp` : pour une réponse jointe, matrix-sdk 0.20
/// la plafonne à l'heure de la racine, toujours plus ancienne (#293). On la
/// relit dans l'événement, plafonnée à l'heure actuelle contre les heures
/// venues du futur.
pub(super) fn reply_ts(latest: &TimelineEvent) -> Option<MilliSecondsSinceUnixEpoch> {
    let ts: MilliSecondsSinceUnixEpoch = latest.raw().get_field("origin_server_ts").ok().flatten()?;
    Some(ts.min(MilliSecondsSinceUnixEpoch::now()))
}

/// Salon mis en sourdine par l'utilisateur (« Aucune ») : ses fils se taisent,
/// comme lui (#378).
async fn muted(room: &Room) -> bool {
    room.user_defined_notification_mode().await == Some(RoomNotificationMode::Mute)
}

/// Le fil est à lire, d'après les accusés de lecture. Canal en sourdine : un
/// fil non lu ne compte plus, sauf s'il mentionne l'utilisateur (#378).
async fn unread_thread(room: &Room, root: &EventId, latest: Option<&TimelineEvent>) -> bool {
    unread_by_receipts(room, room.own_user_id(), root, latest).await
        && (!muted(room).await || mentions_me(room, root, latest).await)
}

/// Une réponse non lue du fil mentionne l'utilisateur : la dernière, que le
/// serveur joint à la racine, ou l'une de celles que le SDK a gardées.
async fn mentions_me(room: &Room, root: &EventId, latest: Option<&TimelineEvent>) -> bool {
    let own = room.own_user_id();
    if latest.is_some_and(|latest| mentions_user(latest.raw(), own)) {
        return true;
    }
    let client = room.client();
    let Some(event_cache) = client.event_cache() else { return false };
    let Ok((thread, _drop_handles)) = event_cache.thread(room.room_id(), root).await else { return false };
    receipts::unread_reply_mentions(&thread, root, own).await
}

/// La réponse mentionne l'utilisateur de façon explicite (`m.mentions`, comme
/// l'écrivent Element et Tchap). Dans un canal en sourdine, la règle de
/// sourdine passe avant celles des mentions : le SDK n'y compte aucune
/// mention. D'où cette lecture directe (#378).
pub(super) fn mentions_user(raw: &Raw<AnySyncTimelineEvent>, own: &UserId) -> bool {
    raw.get_field::<serde_json::Value>("content")
        .ok()
        .flatten()
        .and_then(|content| content.get("m.mentions")?.get("user_ids")?.as_array().cloned())
        .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(own.as_str())))
}

/// Le fil a des réponses plus récentes que le dernier accusé de lecture connu,
/// propre au fil ou hors fil (client qui ne connaît pas les fils). Si la
/// dernière réponse est de soi, le fil est lu. Sans accusé connu, il est à
/// lire, comme pour le SDK dès qu'il a ses réponses en mémoire : sinon le
/// compteur de « Fils de discussion » dépendrait des salons déjà ouverts
/// (#515). L'accusé du canal, rangé dans le fil « main », ne dit rien des
/// autres fils.
async fn unread_by_receipts(room: &Room, own: &UserId, root: &EventId, latest: Option<&TimelineEvent>) -> bool {
    let Some(latest) = latest else { return false };
    if latest.sender().is_some_and(|sender| sender.as_str() == own.as_str()) {
        return false;
    }
    let Some(latest_ts) = reply_ts(latest) else { return false };
    let mut newest: Option<MilliSecondsSinceUnixEpoch> = None;
    for thread in [ReceiptThread::Thread(root.to_owned()), ReceiptThread::Unthreaded] {
        for kind in [ReceiptKind::Read, ReceiptKind::ReadPrivate] {
            let Ok(Some((event_id, receipt))) = room.load_user_receipt(kind, &thread, own).await else { continue };
            if latest.event_id() == Some(&*event_id) {
                return false;
            }
            newest = newest.max(receipt.ts);
        }
    }
    newest.is_none_or(|ts| ts < latest_ts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(json: &str) -> Raw<AnySyncTimelineEvent> {
        Raw::from_json_string(json.to_owned()).unwrap()
    }

    #[test]
    fn root_text_and_kind() {
        let text = raw(
            r#"{"type":"m.room.message","event_id":"$a","sender":"@camille:example.org","origin_server_ts":1,"content":{"msgtype":"m.text","body":"Point d'étape jeudi ?"}}"#,
        );
        assert_eq!(root_content(&text), ("text", "Point d'étape jeudi ?".to_owned()));
        let file = raw(
            r#"{"type":"m.room.message","event_id":"$b","sender":"@camille:example.org","origin_server_ts":1,"content":{"msgtype":"m.file","body":"compte-rendu.pdf","url":"mxc://example.org/x"}}"#,
        );
        assert_eq!(root_content(&file).0, "file");
        let locked = raw(
            r#"{"type":"m.room.encrypted","event_id":"$c","sender":"@camille:example.org","origin_server_ts":1,"content":{"algorithm":"m.megolm.v1.aes-sha2","ciphertext":"x","device_id":"D","sender_key":"k","session_id":"s"}}"#,
        );
        assert_eq!(root_content(&locked).0, "utd");
    }

    fn thread(id: &str, latest: Option<u64>, ts: u64) -> ParticipatedThread {
        ParticipatedThread {
            room_id: "!r:example.org".to_owned(),
            unread: false,
            root: Message {
                id: id.to_owned(),
                event_id: Some(id.to_owned()),
                sender: "@camille:example.org".to_owned(),
                sender_name: "Camille".to_owned(),
                sender_avatar: None,
                ts,
                body: String::new(),
                html: None,
                kind: "text",
                attachment: None,
                link_previews: Vec::new(),
                own: false,
                highlighted: false,
                edited: false,
                reactions: Vec::new(),
                thread: Some(ThreadInfo { count: 1, latest_ts: latest, latest_sender: None }),
                send_state: None,
                readers: Vec::new(),
                readers_count: 0,
                reply_to: None,
                poll: None,
                location: None,
                device_warning: None,
            },
        }
    }

    #[test]
    fn most_recent_reply_first() {
        let cache = Participated::default();
        cache.rooms.lock().unwrap().insert(
            "!r:example.org".to_owned(),
            RoomThreads {
                searched: true,
                stamp: None,
                fetched: Instant::now(),
                threads: vec![thread("$old", Some(10), 1), thread("$new", Some(30), 2), thread("$root", None, 20)],
                latest: HashMap::new(),
            },
        );
        let order: Vec<_> = cache.items().into_iter().map(|t| t.root.id).collect();
        assert_eq!(order, ["$new", "$root", "$old"]);
        cache.clear();
        assert!(cache.items().is_empty());
    }

    #[test]
    fn reply_time_from_the_reply_itself() {
        let root = |at: u64| {
            TimelineEvent::from_plaintext(raw(&format!(
                r#"{{"type":"m.room.message","event_id":"$racine","sender":"@autre:example.org","origin_server_ts":10,"content":{{"msgtype":"m.text","body":"Question"}},"unsigned":{{"m.relations":{{"m.thread":{{"count":1,"current_user_participated":true,"latest_event":{{"type":"m.room.message","event_id":"$reponse","sender":"@autre:example.org","origin_server_ts":{at},"content":{{"msgtype":"m.text","body":"Réponse"}}}}}}}}}}}}"#
            )))
        };
        let reply = |at: u64| root(at).bundled_latest_thread_event().unwrap();
        // La réponse vient après la racine : son heure à elle.
        assert_eq!(reply_ts(&reply(30)).map(|ts| u64::from(ts.0)), Some(30));
        // Une heure venue du futur s'arrête à l'heure actuelle.
        let future = reply_ts(&reply(4_000_000_000_000)).unwrap();
        assert!(future <= MilliSecondsSinceUnixEpoch::now());
    }

    #[test]
    fn fingerprint_sees_new_replies_and_reads() {
        let before = vec![thread("$a", Some(10), 1)];
        let mut after = before.clone();
        assert_eq!(fingerprint(&before), fingerprint(&after));
        after[0].root.thread.as_mut().unwrap().latest_ts = Some(20);
        assert_ne!(fingerprint(&before), fingerprint(&after));
        let mut read = before.clone();
        read[0].unread = true;
        assert_ne!(fingerprint(&before), fingerprint(&read));
    }
}
