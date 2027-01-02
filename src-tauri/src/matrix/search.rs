//! Recherche dans tout l'historique (#672) : un index local, chiffré, de tous
//! les messages lus par l'appareil, et de ceux que la remontée de l'historique
//! va chercher en tâche de fond (environ trois mois).
//!
//! L'index est celui du SDK, son option `experimental-search` : un index
//! tantivy par salon, alimenté par le cache d'événements à mesure que les
//! messages arrivent ou se déchiffrent, et chiffré sur le disque (AES-CTR et
//! HMAC-SHA256, clé tirée de la phrase de passe de la session). Ce module est
//! le seul à toucher cette API expérimentale.
//!
//! Bureau seulement pour l'instant (décision ALPAGA du 2026-12-20) : la
//! compression de tantivy (`zstd-sys`) n'est pas vérifiée pour iOS et
//! Android. Ailleurs, la recherche ne rend rien et l'interface garde la
//! recherche dans les messages chargés. La TUI (`sans_tauri`) a l'index comme
//! le bureau : `tui/moteur/Cargo.toml` active la même option du SDK (#679).
//!
//! Les accents : l'index garde les mots en minuscules, avec leurs accents.
//! La requête envoyée cherche donc chaque mot sous sa forme tapée, sans
//! accents, et avec les accents les plus courants du français
//! ([`accent_variants`]) ; l'interface vérifie ensuite chaque résultat comme
//! elle le fait pour les messages chargés, sans accents ni majuscules.
//! Un accent écrit à part de sa lettre, comme dans bien des noms de fichiers
//! venus d'un Mac, coupe le mot dans l'index (« re », « union ») : la requête
//! cherche aussi ces morceaux à la suite ([`split_at_accents`]).

// Hors du bureau, seules la commande et la requête servent.
#![cfg_attr(not(desktop), allow(dead_code))]

use std::sync::Mutex;

use serde::Serialize;

use super::{Arc, MatrixService, Result, saved::SavedMessage};
use crate::model::Attachment;

/// Où en est l'index, pour la note du panneau de recherche : rien hors du
/// bureau, la remontée de l'historique en cours, puis à jour. Ou impossible à
/// garder sur le disque (#736) : la page le dit, au lieu d'un avancement qui
/// n'arrive jamais.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum IndexState {
    None,
    Building,
    /// L'historique a déjà été indexé en entier : le passage de ce lancement n'y
    /// ajoute que les messages reçus pendant que l'app était fermée (#1078).
    Updating,
    Ready,
    Unavailable,
}

/// L'état de l'index, pour une page qui le demande après l'événement.
static INDEX_STATE: Mutex<IndexState> = Mutex::new(IndexState::None);

/// Événement de la page : l'état de l'index a changé.
const INDEX_EVENT: &str = "search-index";

impl MatrixService {
    /// L'index change d'état : retenu, et dit à la page.
    #[cfg_attr(not(all(desktop, not(sans_tauri))), allow(dead_code))]
    fn set_index_state(&self, state: IndexState) {
        *INDEX_STATE.lock().unwrap() = state;
        let _ = self.app.emit(INDEX_EVENT, state);
    }
}

/// Où en est l'index de l'appareil.
#[cfg(not(sans_tauri))]
#[tauri::command]
pub fn search_index_state() -> IndexState {
    *INDEX_STATE.lock().unwrap()
}

/// Résultats rendus au plus, les plus récents.
const MAX_RESULTS: usize = 100;
/// Messages relus au plus pour une recherche de fichiers : l'index ne sait pas
/// lesquels en ont un, et un mot courant ferait relire tout l'historique.
const MAX_READ: usize = if cfg!(test) { 40 } else { 2_000 };
/// Variantes accentuées d'un mot, au plus : au-delà, la requête grossit pour rien.
const MAX_VARIANTS: usize = 48;

/// Un résultat : le message, et sa pièce jointe (#1829). L'index connaît le nom
/// du fichier en plus de sa légende : sans elle, la page ne verrait pas pourquoi
/// un fichier légendé répond à la recherche.
#[derive(Clone, Debug, Serialize)]
pub struct FoundMessage {
    #[serde(flatten)]
    pub message: SavedMessage,
    pub attachment: Option<Attachment>,
}

/// Ce que rend une recherche. `partial` : elle s'est arrêtée à l'une des deux
/// limites avant la fin de l'index ; la page le dit, au lieu de laisser croire
/// que le reste n'existe pas.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Found {
    pub hits: Vec<FoundMessage>,
    pub partial: bool,
}

/// Cherche dans l'index de l'appareil, dans un salon ou partout. `files` : seulement
/// les fichiers, par leur nom ou leur légende (#1829). Rien hors du bureau.
#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn search_messages(
    service: tauri::State<'_, Arc<MatrixService>>,
    text: String,
    room_id: Option<String>,
    files: bool,
) -> Result<Found, String> {
    service.inner().clone().search_messages(text, room_id, files).await.map_err(crate::fail)
}

impl MatrixService {
    pub async fn search_messages(self: Arc<Self>, text: String, room_id: Option<String>, files: bool) -> Result<Found> {
        let Some(query) = tantivy_query(&text) else { return Ok(Found::default()) };
        #[cfg(desktop)]
        let found = desktop::search(&self, &query, room_id.as_deref(), files).await;
        #[cfg(not(desktop))]
        let found: Result<Found> = {
            let _ = (&self, &query, room_id, files);
            Ok(Found::default())
        };
        found
    }
}

/// La requête pour l'index : chaque mot obligatoire, sous toutes ses formes
/// (`+(réunion reunion)`), chaque expression entre guillemets d'un seul tenant.
/// Rien sans mot de deux lettres au moins.
pub(super) fn tantivy_query(text: &str) -> Option<String> {
    let mut clauses = Vec::new();
    let mut rest = String::new();
    // Les expressions entre guillemets, d'un seul tenant ; le reste, mot à mot.
    for (i, part) in text.split('"').enumerate() {
        if i % 2 == 1 {
            let words = words(part);
            if !words.is_empty() {
                let exact = words.join(" ");
                let plain = words.iter().map(|w| fold(w)).collect::<Vec<_>>().join(" ");
                clauses.push(if plain == exact {
                    format!("+\"{exact}\"")
                } else {
                    let split = words.iter().map(|w| split_at_accents(w)).collect::<Vec<_>>().join(" ");
                    let split = if split == plain { String::new() } else { format!(" \"{split}\"") };
                    format!("+(\"{exact}\" \"{plain}\"{split})")
                });
            }
        } else {
            rest.push(' ');
            rest.push_str(part);
        }
    }
    for word in words(&rest) {
        if word.chars().count() < 2 {
            continue;
        }
        let mut forms = accent_variants(&word);
        let mut split = Vec::new();
        for form in &forms {
            let pieces = split_at_accents(form);
            // Un accent sur la dernière lettre ne coupe rien : la forme sans accents suffit.
            if pieces.contains(' ') && !split.contains(&pieces) {
                split.push(pieces);
            }
        }
        forms.extend(split.iter().map(|pieces| format!("\"{pieces}\"")));
        clauses.push(format!("+({})", forms.join(" ")));
    }
    (!clauses.is_empty()).then(|| clauses.join(" "))
}

/// Les mots, en minuscules, sans ce que la syntaxe de tantivy lirait comme un
/// opérateur (`+ - : ( ) * ~ ^ [ ] { } \ ! "`).
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’')
        .flat_map(|w| w.split(['\'', '’']))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Sans accents : « réunion » devient « reunion ».
fn fold(word: &str) -> String {
    word.chars().map(|c| base(c).unwrap_or(c)).collect()
}

/// Le mot tel que l'index le coupe quand ses accents sont écrits à part de leurs
/// lettres (« e » puis l'accent seul, qui n'est pas une lettre) : « réunion »
/// devient « re union », et « comité », « comite ».
fn split_at_accents(word: &str) -> String {
    let mut pieces = String::new();
    for c in word.chars() {
        match base(c) {
            Some(plain) => {
                pieces.push(plain);
                pieces.push(' ');
            }
            None => pieces.push(c),
        }
    }
    pieces.trim_end().to_owned()
}

/// La lettre sans accent, pour les lettres accentuées du français.
fn base(c: char) -> Option<char> {
    Some(match c {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ÿ' => 'y',
        _ => return None,
    })
}

/// Les accents possibles sur une lettre, en français, les plus courants d'abord.
fn accents(c: char) -> &'static [char] {
    match c {
        'e' => &['é', 'è', 'ê', 'ë'],
        'a' => &['à', 'â'],
        'i' => &['î', 'ï'],
        'o' => &['ô'],
        'u' => &['ù', 'û'],
        'c' => &['ç'],
        _ => &[],
    }
}

/// Le mot tel que tapé, sans accents, puis avec les accents possibles sur ses
/// lettres, `MAX_VARIANTS` formes au plus : « reunion » trouve aussi
/// « réunion », « réunion » trouve aussi « reunion ».
pub(super) fn accent_variants(word: &str) -> Vec<String> {
    let plain = fold(word);
    let mut forms = vec![word.to_owned()];
    if plain != word {
        forms.push(plain.clone());
    }
    let mut current = vec![String::new()];
    for c in plain.chars() {
        let mut next = Vec::new();
        for prefix in &current {
            next.push(format!("{prefix}{c}"));
            for &accented in accents(c) {
                if next.len() >= MAX_VARIANTS {
                    break;
                }
                next.push(format!("{prefix}{accented}"));
            }
        }
        next.truncate(MAX_VARIANTS);
        current = next;
    }
    for form in current {
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    forms
}

#[cfg(desktop)]
mod desktop {
    use std::{
        path::{Path, PathBuf},
        sync::Mutex,
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
        time::Duration,
    };

    use anyhow::Context;
    use futures_util::{StreamExt, stream};
    use matrix_sdk::{
        Client, Room,
        deserialized_responses::TimelineEvent,
        event_cache::SearchBackfillStrategy,
        ruma::{
            OwnedEventId,
            events::{AnySyncMessageLikeEvent, AnySyncTimelineEvent},
        },
        search_index::SearchIndexStoreKind,
    };
    use matrix_sdk_ui::sync_service::State;
    use serde_json::Value;
    use sha2::{Digest, Sha256};

    use super::{Arc, Found, FoundMessage, IndexState, MAX_READ, MAX_RESULTS, MatrixService, Result, SavedMessage};
    use crate::{
        matrix::{attachment_of, sync_loops::Synchro, threads},
        model::Attachment,
    };

    /// Entre la première synchronisation et la remontée de l'historique pour
    /// l'index (#703) : la liste des salons et le canal ouvert d'abord.
    const BACKFILL_AFTER: Duration = Duration::from_secs(30);

    /// L'index de la session est sur le disque : la remontée de l'historique
    /// le remplit. Sinon, il est en mémoire (#736) : voir [`index_store`].
    static ON_DISK: AtomicBool = AtomicBool::new(true);

    pub fn index_on_disk() -> bool {
        ON_DISK.load(Ordering::Relaxed)
    }

    /// Le dossier de l'index de la session, quand il est sur le disque.
    static INDEX_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

    /// Marqueur, dans ce dossier : l'historique a été remonté une fois en
    /// entier (#1078). Il part avec l'index, à la déconnexion.
    pub const FIRST_PASS: &str = "alpaga-premier-passage";

    /// Ce que dit la page pendant la remontée : le SDK repasse tout
    /// l'historique à chaque lancement, une seconde par salon et par semaine,
    /// même quand il est déjà indexé. « En cours » n'est vrai que la première fois.
    pub(crate) fn state_during_pass(dir: Option<&Path>) -> IndexState {
        if dir.is_some_and(|dir| dir.join(FIRST_PASS).exists()) { IndexState::Updating } else { IndexState::Building }
    }

    /// Un passage est fini. Hors ligne, il n'a rien pu demander au serveur, et
    /// le SDK ne le dit pas : il ne compte pas, et le lancement suivant dira
    /// encore « en cours ».
    pub(crate) fn pass_done(dir: Option<&Path>, online: bool) {
        let Some(dir) = dir.filter(|_| online) else { return };
        if let Err(e) = std::fs::write(dir.join(FIRST_PASS), b"") {
            tracing::warn!("recherche : premier passage non noté (#1078) : {e}");
        }
    }

    /// Un dossier nommé comme celui que le SDK donne à l'index d'un salon.
    const PROBE: &str = "!sonde:alpaga";

    /// L'index chiffré, dans le dossier de la base de la session : il part avec
    /// elle à la déconnexion. Sa clé, de haute entropie, est tirée de la phrase de
    /// passe de la session (trousseau), qui ne sert pas telle quelle.
    ///
    /// Le SDK nomme le dossier de chaque salon d'après son identifiant
    /// (`!salon:serveur`). Windows refuse le « : » dans un nom de dossier
    /// (#736) : chaque ouverture échouait, et le SDK recréait l'index en
    /// boucle, sans jamais rien indexer. Un dossier de sonde, nommé comme ceux
    /// du SDK, est donc créé d'abord. S'il ne peut pas l'être, l'index reste en
    /// mémoire : il ne garde que les messages reçus pendant la séance, sans
    /// remontée de l'historique, et la page dit que l'index est indisponible.
    /// Le dossier laissé par la 0.4.9 est supprimé.
    pub fn index_store(store_dir: &Path, passphrase: &str) -> SearchIndexStoreKind {
        let dir = store_dir.join("recherche");
        let on_disk = room_dirs_allowed(&dir);
        ON_DISK.store(on_disk, Ordering::Relaxed);
        *INDEX_DIR.lock().unwrap() = on_disk.then(|| dir.clone());
        if !on_disk {
            if dir.exists()
                && let Err(e) = std::fs::remove_dir_all(&dir)
            {
                tracing::warn!("recherche : ancien index impossible à supprimer : {e}");
            }
            return SearchIndexStoreKind::InMemory;
        }
        reindex_once(&dir);
        let key = hex(&Sha256::digest(format!("alpaga-recherche:{passphrase}").as_bytes()));
        SearchIndexStoreKind::EncryptedDirectory(dir, key)
    }

    /// Le marqueur du SDK : les messages gardés sur l'appareil sont dans l'index.
    /// Sans lui, la prochaine remontée les y remet.
    pub const REINDEXED: &str = "reindexed-v1";
    /// Notre marqueur : l'index a été complété après la panne de #1068.
    pub const REPAIRED: &str = "alpaga-complete-1068";

    /// Fait réindexer, une fois, les messages gardés sur l'appareil (#1068).
    ///
    /// Jusqu'à la 0.4.14, l'app pouvait manquer de fichiers ouverts (#858). Le
    /// SDK prenait alors l'index d'un salon pour un index abîmé et le recréait
    /// vide, sans retirer son marqueur : les messages déjà reçus n'y revenaient
    /// jamais, et la recherche ne les trouvait plus. La réindexation ne demande
    /// rien au serveur, et laisse tels quels les messages déjà indexés.
    pub(crate) fn reindex_once(dir: &Path) {
        if dir.join(REPAIRED).exists() {
            return;
        }
        let marker = dir.join(REINDEXED);
        if marker.exists() {
            if let Err(e) = std::fs::remove_file(&marker) {
                tracing::warn!("recherche : index pas complété, marqueur impossible à retirer (#1068) : {e}");
                return;
            }
            tracing::info!("recherche : les messages de l'appareil seront réindexés (#1068)");
        }
        // Écrit en dernier : sans lui, le prochain lancement recommence.
        if let Err(e) = std::fs::write(dir.join(REPAIRED), b"") {
            tracing::warn!("recherche : marqueur de réparation non écrit (#1068) : {e}");
        }
    }

    /// Le dossier de l'index peut-il recevoir ceux des salons ? La sonde est
    /// créée puis supprimée.
    pub(crate) fn room_dirs_allowed(dir: &Path) -> bool {
        let probe = dir.join(PROBE);
        match std::fs::create_dir_all(&probe) {
            Ok(()) => {
                let _ = std::fs::remove_dir(&probe);
                true
            }
            Err(e) => {
                tracing::warn!("recherche : index impossible sur le disque, gardé en mémoire (#736) : {e}");
                false
            }
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// La remontée de l'historique pour l'index : environ trois mois de chaque
    /// salon, en priorité la plus basse, une seconde entre deux salons. Pas
    /// dans les essais (`start`). La page en suit l'état (`IndexState`).
    ///
    /// Elle ne part qu'après la première synchronisation, puis `BACKFILL_AFTER`
    /// (#703) : le démarrage passe d'abord. Avant, elle se lançait avec la
    /// session, en même temps que la synchronisation et la liste des salons.
    #[cfg_attr(test, allow(dead_code))]
    pub async fn backfill(service: Arc<MatrixService>, client: Client, sync: Arc<Synchro>) {
        if !index_on_disk() {
            service.set_index_state(IndexState::Unavailable);
            return;
        }
        let Some(event_cache) = client.event_cache() else {
            tracing::warn!("recherche : pas de cache d'événements, pas de remontée de l'historique");
            return;
        };
        // L'index se complète : la page le dit dès maintenant.
        let dir = INDEX_DIR.lock().unwrap().clone();
        service.set_index_state(state_during_pass(dir.as_deref()));
        if !crate::matrix::first_sync(&sync).await {
            return;
        }
        tokio::time::sleep(BACKFILL_AFTER).await;
        tracing::info!("recherche : remontée de l'historique commencée");
        event_cache.run_search_backfill(SearchBackfillStrategy::Foreground).await;
        pass_done(dir.as_deref(), matches!(sync.state().get(), State::Running));
        service.set_index_state(IndexState::Ready);
        crate::matrix::startup::step("index de recherche à jour", "");
    }

    pub async fn search(service: &MatrixService, query: &str, room_id: Option<&str>, files: bool) -> Result<Found> {
        let client = service.client().await?;
        let mut found = Vec::new();
        let mut read = 0;
        let mut partial = false;
        let lost = AtomicUsize::new(0);
        match room_id {
            Some(room_id) => {
                let room = client.get_room(&matrix_sdk::ruma::RoomId::parse(room_id)?).context("salon introuvable")?;
                let mut pages = Box::pin(room.search_messages(query.to_owned()));
                while let Some(page) = pages.next().await {
                    let page = page.context("recherche dans l'index")?.events;
                    if full(found.len(), read, files) {
                        partial = !page.is_empty();
                        break;
                    }
                    let ids: Vec<_> = page.into_iter().map(|(_, event_id)| (room.clone(), event_id)).collect();
                    read += ids.len();
                    for (room, event) in load_page(ids, &lost).await {
                        if let Some(hit) = hit(service, &room, &event, files).await {
                            found.push(hit);
                        }
                    }
                }
            }
            None => {
                let mut pages = Box::pin(client.search_messages(query.to_owned()).build());
                while let Some(page) = pages.next().await {
                    let page = page.context("recherche dans l'index")?;
                    if full(found.len(), read, files) {
                        partial = !page.is_empty();
                        break;
                    }
                    let ids: Vec<_> = page
                        .into_iter()
                        .filter_map(|(room_id, _, event_id)| Some((client.get_room(&room_id)?, event_id)))
                        .collect();
                    read += ids.len();
                    for (room, event) in load_page(ids, &lost).await {
                        if let Some(hit) = hit(service, &room, &event, files).await {
                            found.push(hit);
                        }
                    }
                }
            }
        }
        partial |= found.len() > MAX_RESULTS;
        found.truncate(MAX_RESULTS);
        Ok(Found { hits: found, partial })
    }

    /// Assez de résultats, ou assez de messages relus : la page suivante, s'il
    /// y en a une, n'est pas lue.
    fn full(found: usize, read: usize, files: bool) -> bool {
        found >= MAX_RESULTS || (files && read >= MAX_READ)
    }

    /// Chargements simultanés des messages absents du cache d'événements.
    const EVENT_LOADS: usize = 8;

    /// Les messages d'une page de résultats, dans son ordre. L'index ne garde
    /// que leurs identifiants : chacun est relu dans le cache d'événements,
    /// sinon demandé au serveur. Celui que ni l'un ni l'autre ne rendent (pas
    /// encore dans le cache, 404, pare-feu de Tchap, salon quitté) est écarté
    /// et noté au journal. Avec le chargement du SDK, un seul faisait échouer
    /// toute la recherche qui le contenait.
    ///
    /// Un index plein de messages que le serveur ne rend plus, ou une recherche
    /// hors ligne, les redemanderait tous à chaque fois : après `MAX_LOST` échecs
    /// (`lost`, compté sur toute la recherche), seul le cache répond (#1056).
    pub async fn load_page(found: Vec<(Room, OwnedEventId)>, lost: &AtomicUsize) -> Vec<(Room, TimelineEvent)> {
        let loads = found.into_iter().map(|(room, event_id)| async move {
            if lost.load(Ordering::Relaxed) >= MAX_LOST {
                return cached(&room, &event_id).await.map(|event| (room, event));
            }
            match room.load_or_fetch_event(&event_id, None).await {
                Ok(event) => Some((room, event)),
                Err(e) => {
                    tracing::warn!(room_id = %room.room_id(), "recherche : un résultat illisible est écarté : {e}");
                    if lost.fetch_add(1, Ordering::Relaxed) + 1 == MAX_LOST {
                        tracing::warn!(
                            "recherche : {MAX_LOST} résultats illisibles, la suite vient de l'appareil seul"
                        );
                    }
                    None
                }
            }
        });
        stream::iter(loads).buffered(EVENT_LOADS).filter_map(|loaded| async move { loaded }).collect().await
    }

    /// Messages non rendus par le serveur admis par recherche.
    pub const MAX_LOST: usize = 40;

    /// Le message, s'il est dans le cache d'événements de l'appareil.
    async fn cached(room: &Room, event_id: &OwnedEventId) -> Option<TimelineEvent> {
        let client = room.client();
        let (cache, _handles) = client.event_cache()?.room(room.room_id()).await.ok()?;
        cache.find_event(event_id).await.ok()?
    }

    /// La pièce jointe d'un message, si c'en est un.
    fn attachment(event: &TimelineEvent) -> Option<Attachment> {
        match event.raw().deserialize().ok()? {
            AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(event)) => {
                attachment_of(&event.as_original()?.content.msgtype)
            }
            _ => None,
        }
    }

    /// Un résultat tel que l'interface le montre ; rien pour un message illisible
    /// ou supprimé, ni, avec `files`, pour un message sans fichier.
    async fn hit(
        service: &MatrixService,
        room: &matrix_sdk::Room,
        event: &TimelineEvent,
        files: bool,
    ) -> Option<FoundMessage> {
        let attachment = attachment(event);
        if files && attachment.is_none() {
            return None;
        }
        let event_id = event.event_id()?;
        let sender = event.sender()?;
        let (kind, body) = threads::root_content(event.raw());
        if matches!(kind, "utd" | "redacted" | "other") {
            return None;
        }
        let relation = event
            .raw()
            .get_field::<Value>("content")
            .ok()
            .flatten()
            .map(|c| c["m.relates_to"].clone())
            .unwrap_or_default();
        let thread_root =
            (relation["rel_type"] == "m.thread").then(|| relation["event_id"].as_str().map(str::to_owned)).flatten();
        let (sender_name, sender_avatar) = service.person(room, &sender).await;
        let message = SavedMessage {
            key: event_id.to_string(),
            room_id: room.room_id().to_string(),
            thread_root,
            sender: sender.to_string(),
            sender_name,
            sender_avatar,
            body,
            ts: event.timestamp().map_or(0, |ts| u64::from(ts.0)),
        };
        Some(FoundMessage { message, attachment })
    }
}

#[cfg(desktop)]
#[cfg_attr(test, allow(unused_imports))]
pub(super) use desktop::{backfill, index_on_disk, index_store};
// Pour `search_tests` seulement ; les deux marqueurs, hors de Windows.
#[cfg(all(test, desktop))]
#[cfg_attr(windows, allow(unused_imports))]
pub(super) use desktop::{MAX_LOST, REINDEXED, REPAIRED, load_page};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_mot_est_obligatoire_sous_toutes_ses_formes() {
        let query = tantivy_query("Réunion lundi").unwrap();
        assert!(query.starts_with("+(réunion reunion "), "{query}");
        assert!(query.contains(" +(lundi "), "{query}");
        assert!(tantivy_query("a").is_none(), "un mot d'une lettre ne cherche rien");
        assert!(tantivy_query("  ").is_none());
    }

    #[test]
    fn un_mot_sans_accents_trouve_ses_formes_accentuees() {
        let forms = accent_variants("reunion");
        assert_eq!(forms[0], "reunion");
        assert!(forms.contains(&"réunion".to_owned()), "{forms:?}");
        assert!(forms.len() <= MAX_VARIANTS + 2);
        let forms = accent_variants("français");
        assert_eq!(&forms[..2], ["français", "francais"]);
        assert_eq!(accent_variants("xyz"), ["xyz"]);
    }

    #[test]
    fn une_expression_entre_guillemets_reste_d_un_seul_tenant() {
        assert_eq!(tantivy_query("\"compte rendu\"").unwrap(), "+\"compte rendu\"");
        assert_eq!(tantivy_query("\"Écrit là\"").unwrap(), "+(\"écrit là\" \"ecrit la\" \"e crit la\")");
    }

    /// « e » puis l'accent seul coupe le mot dans l'index : ses morceaux, à la
    /// suite. Pas pour un accent final, que la forme sans accents trouve déjà.
    #[test]
    fn un_accent_ecrit_a_part_se_cherche_en_morceaux() {
        assert!(tantivy_query("réunion").unwrap().contains(" \"re union\""));
        assert!(tantivy_query("reunion").unwrap().contains(" \"re union\""));
        assert_eq!(split_at_accents("comité"), "comite");
        assert!(!tantivy_query("lundi").unwrap().contains("\"lundi\""));
    }

    #[test]
    fn la_syntaxe_de_tantivy_ne_passe_pas() {
        let query = tantivy_query("de:karim (urgent) -test*").unwrap();
        assert!(!query.contains(':') && !query.contains('*') && !query.contains('-'), "{query}");
    }
}

#[cfg(all(test, desktop))]
mod index_dir_tests {
    /// « En cours » jusqu'au premier passage complet, puis la phrase discrète
    /// aux lancements suivants (#1078). Un passage hors ligne ne compte pas.
    #[test]
    fn en_cours_ne_se_dit_que_jusqu_au_premier_passage_complet() {
        use super::{
            IndexState,
            desktop::{pass_done, state_during_pass},
        };
        let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("alpaga-passage-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        let dir = Some(path.as_path());
        let first = state_during_pass(dir);
        pass_done(dir, false);
        let after_offline = state_during_pass(dir);
        pass_done(dir, true);
        let after_pass = state_during_pass(dir);
        let _ = std::fs::remove_dir_all(&path);
        assert_eq!(first, IndexState::Building);
        assert_eq!(after_offline, IndexState::Building);
        assert_eq!(after_pass, IndexState::Updating);
        // L'index effacé avec la session, ou gardé en mémoire : tout est à refaire.
        assert_eq!(state_during_pass(dir), IndexState::Building);
        assert_eq!(state_during_pass(None), IndexState::Building);
        assert_eq!(serde_json::to_value(IndexState::Updating).unwrap(), serde_json::json!({ "kind": "updating" }));
    }

    /// La réparation (#1068) retire le marqueur du SDK une seule fois : la
    /// réindexation ne se refait pas à chaque lancement.
    #[test]
    fn l_index_n_est_complete_qu_une_fois() {
        use super::desktop::{REINDEXED, REPAIRED, reindex_once};
        let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("alpaga-index-repare-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join(REINDEXED);
        std::fs::write(&marker, b"").unwrap();

        reindex_once(&dir);
        let first = (marker.exists(), dir.join(REPAIRED).exists());
        // Le SDK a réindexé et remis son marqueur : il reste, cette fois.
        std::fs::write(&marker, b"").unwrap();
        reindex_once(&dir);
        let second = marker.exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(first, (false, true));
        assert!(second, "le marqueur du SDK est retiré à chaque lancement");
    }

    /// La sonde (#736) : Windows refuse le « : » des identifiants de salon dans
    /// un nom de dossier, Linux et Mac l'acceptent. Essai lancé aussi dans le
    /// job Windows de la CI.
    #[test]
    fn la_sonde_dit_si_le_disque_accepte_les_dossiers_des_salons() {
        let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("alpaga-index-{}-{nanos}", std::process::id()));
        let allowed = super::desktop::room_dirs_allowed(&dir);
        let probe_left = dir.join("!sonde:alpaga").exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(allowed, cfg!(not(windows)));
        assert!(!probe_left, "sonde restée sur le disque");
    }
}
