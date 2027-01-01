//! Accusés de lecture et mentions non lues, rangés comme Synapse range les
//! événements (#505).
//!
//! Synapse place chaque événement dans la conversation principale ou dans un
//! fil en remontant ses relations : la modification d'un message, une
//! réaction, suivent le message visé. Un accusé posé du mauvais côté est
//! refusé (« is not related to thread »), et rien n'est lu. Le SDK, lui, ne
//! regarde que la relation directe. Il lui arrive donc :
//!
//! - d'adresser l'accusé du salon à la modification d'une réponse de fil, que
//!   Tchap refuse : le salon reste non lu, ses mentions aussi ;
//! - de compter dans la conversation principale la mention portée par cette
//!   modification, qu'aucun accusé du salon ne peut atteindre.
//!
//! Ce module choisit donc l'événement de chaque accusé et compte les mentions
//! non lues avec une seule règle, celle du serveur : ce qui est compté peut
//! toujours être lu.

use matrix_sdk::{
    deserialized_responses::TimelineEvent,
    event_cache::{RoomEventCache, ThreadEventCache},
    ruma::{
        OwnedEventId,
        events::{AnySyncTimelineEvent, relation::RelationType},
        push::Action,
    },
    serde_helpers::{extract_relation, extract_thread_root},
};

use super::{
    Client, EventId, HashMap, Raw, Room, StdMutex, UserId,
    threads::{mentions_user, reply_ts},
};

/// Relations remontées au plus, comme Synapse (`get_thread_id`).
const MAX_DEPTH: usize = 4;

/// Événements demandés au serveur parce qu'une modification ou une réaction
/// les visait sans qu'ils soient connus ici, et où ils se rangent. En mémoire
/// seulement.
pub(super) type Fetched = StdMutex<HashMap<OwnedEventId, Place>>;

/// Où Synapse range un événement.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Place {
    /// La conversation principale.
    Main,
    /// Le fil de cette racine.
    Thread(OwnedEventId),
    /// Il vise cet événement, inconnu ici : on ne peut pas encore trancher.
    Unknown(OwnedEventId),
    /// Il vise un événement que le serveur ne donne pas non plus : on ne
    /// saura pas. Ni compté, ni choisi pour un accusé.
    Lost,
}

/// Rangement d'un événement du salon, d'après ceux que le SDK a gardés (en
/// mémoire et dans la base locale) et ceux déjà demandés au serveur.
async fn place(cache: &RoomEventCache, fetched: &Fetched, raw: &Raw<AnySyncTimelineEvent>) -> Place {
    let mut raw = raw.clone();
    for _ in 0..MAX_DEPTH {
        let target = match extract_relation(&raw) {
            None => return Place::Main,
            Some((RelationType::Thread, root)) => return Place::Thread(root),
            Some((_, target)) => target,
        };
        if let Some(place) = fetched.lock().unwrap().get(&target) {
            return place.clone();
        }
        match cache.find_event(&target).await {
            Ok(Some(event)) => raw = event.raw().clone(),
            _ => return Place::Unknown(target),
        }
    }
    Place::Main
}

/// L'événement met l'utilisateur en avant (mention, mot-clé), d'après les
/// règles de notification du compte, et n'a pas été supprimé depuis.
fn highlights(event: &TimelineEvent) -> bool {
    !is_redacted(event.raw()) && event.push_actions().is_some_and(|actions| actions.iter().any(Action::is_highlight))
}

fn is_redacted(raw: &Raw<AnySyncTimelineEvent>) -> bool {
    raw.get_field::<serde_json::Value>("unsigned")
        .ok()
        .flatten()
        .is_some_and(|unsigned| unsigned.get("redacted_because").is_some())
}

/// Événements qui suivent le dernier accusé de lecture pris en compte par le
/// SDK. S'il n'est pas parmi eux, le SDK les compte tous : on fait de même.
fn after<'a>(events: &'a [TimelineEvent], read: Option<&EventId>) -> &'a [TimelineEvent] {
    let start = read.and_then(|read| events.iter().position(|event| event.event_id() == Some(read)));
    &events[start.map_or(0, |at| at + 1)..]
}

/// Mentions non lues de la conversation principale, parmi les événements que
/// le SDK a gardés : sans celles que portent les fils, ni ce qui s'y rattache
/// (la modification d'une réponse, par exemple). `explicit` : dans un canal
/// en sourdine, où la règle de sourdine cache les mentions au SDK, celles
/// qu'on lit dans `m.mentions` (#378).
pub(super) async fn unread_main_mentions(client: &Client, room: &Room, fetched: &Fetched, explicit: bool) -> u64 {
    let Some(event_cache) = client.event_cache() else { return 0 };
    let Ok((cache, _drop_handles)) = event_cache.room(room.room_id()).await else { return 0 };
    let Ok(events) = cache.events().await else { return 0 };
    let own = room.own_user_id();
    let read = room.read_receipts().latest_active.map(|receipt| receipt.event_id);
    let mut mentions = 0;
    for event in after(&events, read.as_deref()) {
        let mentioned = if explicit {
            event.sender().as_deref() != Some(own) && mentions_user(event.raw(), own)
        } else {
            highlights(event)
        };
        // Ce qui vise un événement encore inconnu compte, comme pour le SDK :
        // l'accusé de lecture du salon le fera ranger.
        if mentioned && matches!(place(&cache, fetched, event.raw()).await, Place::Main | Place::Unknown(_)) {
            mentions += 1;
        }
    }
    mentions
}

/// Événements du canal (arrivée, départ, nom, sujet, droits, épinglés…) reçus
/// depuis le dernier accusé de lecture, et que les règles du compte font
/// notifier : ceux que le serveur a comptés dans `notification_count`. Ils
/// restent affichés, mais ne rendent jamais un canal non lu (#500). Le
/// remplacement du salon (`m.room.tombstone`) n'en est pas : il garde sa
/// pastille.
pub(super) async fn unread_state_notifications(client: &Client, room: &Room) -> u64 {
    let Some(event_cache) = client.event_cache() else { return 0 };
    let Ok((cache, _drop_handles)) = event_cache.room(room.room_id()).await else { return 0 };
    let Ok(events) = cache.events().await else { return 0 };
    let own = room.own_user_id();
    let read = room.read_receipts().latest_active.map(|receipt| receipt.event_id);
    let counted = |event: &&TimelineEvent| {
        event.sender().as_deref() != Some(own)
            && is_channel_event(event.raw())
            && event.push_actions().is_some_and(|actions| actions.iter().any(Action::should_notify))
    };
    after(&events, read.as_deref()).iter().filter(counted).count() as u64
}

/// Un événement d'état du salon, hors son remplacement.
fn is_channel_event(raw: &Raw<AnySyncTimelineEvent>) -> bool {
    raw.get_field::<String>("state_key").ok().flatten().is_some()
        && raw.get_field::<String>("type").ok().flatten().as_deref() != Some("m.room.tombstone")
}

/// Le dernier événement de la conversation principale venu d'un autre que
/// l'utilisateur : celui de l'accusé de lecture du salon. Une modification ou
/// une réaction qui vise un événement inconnu ici le fait demander au serveur,
/// une fois. Si le serveur ne le donne pas, elle est laissée de côté pour de
/// bon ; s'il ne répond pas, pour cette fois.
pub(super) async fn latest_main_event(room: &Room, fetched: &Fetched) -> Option<OwnedEventId> {
    let client = room.client();
    let (cache, _drop_handles) = client.event_cache()?.room(room.room_id()).await.ok()?;
    let events = cache.events().await.ok()?;
    let own = room.own_user_id();
    for event in events.iter().rev() {
        let Some(event_id) = event.event_id() else { continue };
        if event.sender().as_deref() == Some(own) {
            continue;
        }
        let place = match place(&cache, fetched, event.raw()).await {
            Place::Unknown(target) => match room.load_or_fetch_event(&target, None).await {
                Ok(found) => {
                    let place = match extract_relation(found.raw()) {
                        Some((RelationType::Thread, root)) => Place::Thread(root),
                        _ => Place::Main,
                    };
                    fetched.lock().unwrap().insert(target, place.clone());
                    place
                }
                Err(e) => {
                    if e.as_client_api_error().is_some() {
                        fetched.lock().unwrap().insert(target, Place::Lost);
                    }
                    tracing::debug!("événement visé introuvable, accusé de lecture posé avant : {e:#}");
                    continue;
                }
            },
            place => place,
        };
        if place == Place::Main {
            return Some(event_id.to_owned());
        }
    }
    None
}

/// L'événement est dans le fil de `root` pour Synapse : une réponse du fil,
/// ou ce qui vise sa racine ou l'une de ses réponses encore en place. Une
/// réponse supprimée est détachée du fil, avec ce qui la visait.
fn in_thread(events: &[TimelineEvent], root: &EventId, raw: &Raw<AnySyncTimelineEvent>) -> bool {
    let mut raw = raw;
    for _ in 0..MAX_DEPTH {
        let target = match extract_relation(raw) {
            None => return false,
            Some((RelationType::Thread, thread)) => return thread == root,
            Some((_, target)) => target,
        };
        if target == root {
            return true;
        }
        let Some(event) = events.iter().find(|event| event.event_id() == Some(&*target)) else { return false };
        if is_redacted(event.raw()) {
            return false;
        }
        raw = event.raw();
    }
    false
}

/// Événements du fil gardés par le SDK, et son dernier accusé de lecture.
async fn thread_events(thread: &ThreadEventCache) -> Option<(Vec<TimelineEvent>, Option<OwnedEventId>)> {
    let (events, _subscriber) = thread.subscribe().await.ok()?;
    let read = thread.read_receipts().await.ok().and_then(|receipts| receipts.latest_active).map(|r| r.event_id);
    Some((events, read))
}

/// Mentions non lues d'un fil, parmi les événements que le SDK a gardés. Sa
/// racine n'en est pas : elle se lit dans la conversation principale.
pub(super) async fn unread_thread_mentions(thread: &ThreadEventCache, root: &EventId) -> u64 {
    let Some((events, read)) = thread_events(thread).await else { return 0 };
    let mentions = after(&events, read.as_deref())
        .iter()
        .filter(|event| highlights(event) && in_thread(&events, root, event.raw()))
        .count();
    u64::try_from(mentions).unwrap_or(u64::MAX)
}

/// Heure de la dernière réponse non lue d'un fil encore en place (#1740). Ni une
/// réaction ni une modification : elles n'ajoutent rien à lire au fil.
pub(super) async fn latest_unread_reply(thread: &ThreadEventCache, root: &EventId) -> Option<u64> {
    let (events, read) = thread_events(thread).await?;
    after(&events, read.as_deref())
        .iter()
        .filter(|event| !is_redacted(event.raw()))
        .filter(|event| extract_thread_root(event.raw()).is_some_and(|thread| thread == root))
        .filter_map(reply_ts)
        .max()
        .map(|ts| u64::from(ts.0))
}

/// Une réponse non lue d'un autre, ou sa modification, mentionne
/// l'utilisateur de façon explicite (`m.mentions`) : pour un canal en
/// sourdine, dont le SDK ne compte pas les mentions (#378).
pub(super) async fn unread_reply_mentions(thread: &ThreadEventCache, root: &EventId, own: &UserId) -> bool {
    let Some((events, read)) = thread_events(thread).await else { return false };
    after(&events, read.as_deref()).iter().any(|event| {
        event.sender().as_deref() != Some(own)
            && mentions_user(event.raw(), own)
            && in_thread(&events, root, event.raw())
    })
}

/// Où poser l'accusé de lecture du fil, du dernier événement au premier : la
/// modification de la dernière réponse en fait partie, pas une réponse
/// supprimée (#488). Les suivants servent si Synapse refuse le premier (#496).
/// Rien si le SDK n'a gardé aucune réponse du fil.
pub(super) async fn thread_receipt_targets(thread: &ThreadEventCache, root: &EventId) -> Vec<OwnedEventId> {
    let Some((events, _read)) = thread_events(thread).await else { return Vec::new() };
    // Sans réponse en place, le fil n'existe pas pour Synapse : il refuserait
    // l'accusé, même posé sur une réaction à la racine.
    let replied = |event: &TimelineEvent| extract_thread_root(event.raw()).is_some_and(|thread| thread == root);
    if !events.iter().any(|event| !is_redacted(event.raw()) && replied(event)) {
        return Vec::new();
    }
    events
        .iter()
        .rev()
        .filter(|event| !is_redacted(event.raw()) && in_thread(&events, root, event.raw()))
        .filter_map(|event| event.event_id().map(ToOwned::to_owned))
        .collect()
}
