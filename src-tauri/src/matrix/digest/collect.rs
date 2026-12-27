//! Collecte de la synthèse (#1021) : les messages récents des canaux choisis,
//! lus sur le serveur par `Room::messages`, sans toucher au cache des
//! conversations ouvertes.
//!
//! Chaque canal est remonté depuis son dernier événement jusqu'à son repère,
//! qui est un identifiant d'événement : `/messages` suit l'ordre du serveur,
//! pas celui des heures, et une heure est déclarée par le serveur d'origine.
//! L'heure ne sert que de borne approximative, à la première lecture d'un
//! canal (24 h) et comme garde-fou (7 jours) : un événement plus ancien
//! n'entre pas dans le lot, et seule une page entière de tels événements
//! arrête la remontée.
//!
//! Tous les canaux du périmètre sont lus, chacun dans ses plafonds, et un
//! message plus long que sa borne est coupé. Puis le lot entier tient dans
//! deux plafonds, celui de son texte et celui de ce qui part : au-delà, ses
//! messages les plus anciens sortent. « Ancien » se lit dans l'heure déclarée,
//! qui n'est ici qu'un ordre de priorité approximatif.
//!
//! Les noms envoyés au modèle ne viennent jamais d'un identifiant Matrix :
//! `MatrixService::person`, `person_name`, `room_label` et le nom calculé du
//! SDK s'y rabattent tous, et ne servent donc pas ici. Un nom donné qui porte
//! un identifiant ne part pas non plus ([`sendable_name`]).
//!
//! La clé du service ne part pas au modèle, même collée dans un message ou
//! dans un nom : elle est remplacée par une marque ([`Service::redacted`])
//! avant toute coupe, qui pourrait sinon la trancher et en laisser partir le
//! début.

use std::{collections::HashMap, future::Future, time::Duration};

use anyhow::{Context, Result};
use futures_util::{StreamExt, stream};
use matrix_sdk::{
    Client, Room, RoomState,
    deserialized_responses::TimelineEvent,
    room::MessagesOptions,
    ruma::{EventId, MilliSecondsSinceUnixEpoch, OwnedRoomId, OwnedUserId, RoomId, UserId},
};
use serde_json::Value;

use super::{
    super::{strip_reply_fallback, threads::root_content},
    DigestExclusion, DigestScope,
    model::{Batch, Cursor, Cursors, Kind, Message},
    recipe,
};
use crate::{iterion::workflow::Service, notifications::readable};

/// Événements demandés par page.
const PAGE: u32 = 50;
/// Pages lues par canal, au plus : un canal noyé sous les réactions, ou un
/// serveur qui rend des pages vides sans fin, s'arrête là comme à un plafond.
const ROOM_PAGES: usize = 20;
/// Messages gardés par canal, au plus : les plus récents.
const ROOM_MESSAGES: usize = 200;
/// Caractères gardés du texte d'un message, au plus : au-delà, il est coupé.
const MESSAGE_CHARS: usize = 6_000;
/// Caractères de texte gardés dans tout le lot, au plus.
const TOTAL_CHARS: usize = 60_000;
/// Caractères du lot tel que la recette le porte, au plus : chaque message
/// avec ses noms, son heure et sa marque ([`recipe::weight`]).
const SENT_CHARS: usize = 240_000;
/// Caractères gardés d'un nom d'auteur ou de canal, au plus.
const NAME_CHARS: usize = 200;
/// Octets d'un identifiant d'événement, au plus.
const EVENT_ID_BYTES: usize = 255;
/// Canaux lus en même temps.
const READS: usize = 8;
/// Délai de lecture d'un canal : au-delà, il est sauté. Il borne aussi les
/// relances du SDK, qui insiste 15 min sur une erreur 5xx.
const ROOM_TIMEOUT: Duration = Duration::from_secs(20);
/// Première lecture d'un canal : borne approximative, par l'heure.
const FIRST_WINDOW: Duration = Duration::from_secs(24 * 60 * 60);
/// Garde-fou : jamais plus loin en arrière, par l'heure, repère trouvé ou non.
const MAX_WINDOW: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Nom d'un auteur sans nom affiché lisible.
const NO_AUTHOR: &str = "Membre";
/// Nom d'une conversation privée sans nom lisible.
const NO_DIRECT_NAME: &str = "Conversation";
/// Nom de tout autre salon sans nom lisible.
const NO_CHANNEL_NAME: &str = "Canal sans nom";

/// Collecte le lot de `rooms`, les canaux des réglages encore rejoints
/// (`rooms_in_scope`), chacun depuis son repère de `cursors` ; sans repère,
/// depuis 24 h environ avant `now` (ms). Juste avant de lire un canal, dans
/// le même futur et sans attente entre les deux, `judge` dit ce qui l'exclut
/// à cet instant (`run.rs` y relit sa règle d'accès sur le serveur) : un canal
/// exclu n'est pas lu, et compte sous sa raison ([`Batch::excluded`]). Un
/// canal en échec ou trop lent est sauté, compté, journalisé sans contenu. La
/// clé de `service` est retirée du texte et des noms de chaque message.
/// N'écrit rien.
pub(super) async fn collect<J, F>(
    rooms: Vec<Room>,
    judge: J,
    cursors: &Cursors,
    now: u64,
    service: &Service,
) -> Result<Batch>
where
    J: Fn(OwnedRoomId) -> F,
    F: Future<Output = Option<DigestExclusion>>,
{
    collect_within(rooms, judge, cursors, now, ROOM_TIMEOUT, READS, service).await
}

/// [`collect`], avec le délai de lecture d'un canal et le nombre de canaux
/// lus en même temps en arguments. Les canaux sont lus à plusieurs à la fois
/// et rangés dans l'ordre de leur identifiant ; les plafonds du lot sont
/// tenus une fois tous les canaux lus, et les messages gardés prennent leur
/// nom dans le lot à la fin.
async fn collect_within<J, F>(
    rooms: Vec<Room>,
    judge: J,
    cursors: &Cursors,
    now: u64,
    patience: Duration,
    at_once: usize,
    service: &Service,
) -> Result<Batch>
where
    J: Fn(OwnedRoomId) -> F,
    F: Future<Output = Option<DigestExclusion>>,
{
    let judge = &judge;
    // Chaque lecture possède son salon : le futur de la collecte traverse ainsi les fils.
    let reads = stream::iter(rooms)
        .map(|room| async move {
            // Jugé dans le futur qui le lit, au dernier moment : quand la lecture
            // commence, sa règle n'a que l'âge de sa relecture, quelle que soit la
            // durée des lectures passées avant lui. Le futur d'un canal n'est créé
            // qu'une fois une place libre : aucun verdict n'attend en file.
            if let Some(why) = judge(room.room_id().to_owned()).await {
                return (room, Err(why));
            }
            let read = read_or_skip(&room, cursors.get(room.room_id().as_str()), now, patience, service).await;
            (room, Ok(read))
        })
        .buffered(at_once);
    let mut reads = std::pin::pin!(reads);
    let mut batch = Batch::default();
    while let Some((room, read)) = reads.next().await {
        let read = match read {
            Err(why) => {
                *batch.excluded.entry(why).or_default() += 1;
                continue;
            }
            Ok(None) => {
                batch.skipped += 1;
                continue;
            }
            Ok(Some(read)) => read,
        };
        batch.rooms += 1;
        if let Some(cursor) = read.cursor {
            batch.cursors.insert(room.room_id().to_string(), cursor);
        }
        batch.messages.extend(read.messages);
        batch.truncated |= read.truncated;
        batch.undecryptable += read.undecryptable;
        batch.key_removed += read.key_removed;
    }
    // Sur le lot entier : le plus ancien sort d'abord, quel que soit son canal.
    batch.truncated |= fit(&mut batch.messages, TOTAL_CHARS);
    batch.truncated |= fit_sent(&mut batch.messages, SENT_CHARS);
    for (index, message) in batch.messages.iter_mut().enumerate() {
        message.id = format!("m{}", index + 1);
    }
    Ok(batch)
}

/// Les salons à lire, dans l'ordre de leur identifiant : ceux des réglages
/// encore rejoints. En « Tous », ce sont les canaux retenus par le moteur
/// (`rooms`), jamais les canaux écartés ni ceux à confirmer. Le journal dit
/// combien de canaux des réglages ne sont plus rejoints.
pub(super) fn rooms_in_scope(client: &Client, scope: &DigestScope) -> Vec<Room> {
    let (DigestScope::Selected { rooms: chosen } | DigestScope::All { rooms: chosen, .. }) = scope;
    let candidates = chosen.iter().filter_map(|id| client.get_room(&RoomId::parse(id).ok()?));
    // `get_room` rend aussi les invitations et les salons quittés.
    let mut rooms: Vec<Room> = candidates.filter(|room| room.state() == RoomState::Joined).collect();
    rooms.sort_by(|a, b| a.room_id().cmp(b.room_id()));
    rooms.dedup_by(|a, b| a.room_id() == b.room_id());
    // Les réglages ne rangent que des canaux rejoints, chacun une fois : il en manque, ils ont été quittés.
    if rooms.len() < chosen.len() {
        tracing::warn!(
            "synthèse : canaux des réglages qui ne sont plus rejoints : {} sur {}",
            chosen.len() - rooms.len(),
            chosen.len()
        );
    }
    rooms
}

/// Ce que la lecture d'un canal apporte au lot.
struct RoomRead {
    /// Les messages gardés, du plus ancien au plus récent ; leur nom dans le
    /// lot est posé par la collecte.
    messages: Vec<Message>,
    /// Le dernier événement du canal ; rien si le serveur n'en rend aucun.
    cursor: Option<Cursor>,
    /// Arrêtée par un plafond avant d'atteindre son repère, ou un de ses
    /// messages est coupé.
    truncated: bool,
    /// Messages que l'appareil ne sait pas déchiffrer, restés sous le nouveau repère.
    undecryptable: u32,
    /// Textes et noms dont la clé du service a été retirée.
    key_removed: u32,
}

/// Lit un canal dans son délai. Rien s'il échoue ou tarde : il est sauté, et
/// le journal le dit sans rien de ses messages. D'un échec, il n'écrit que
/// l'étape manquée, une phrase fixe : la cause peut citer la réponse du
/// serveur, et une requête refusée a déjà sa ligne (`journal_requetes.rs`).
async fn read_or_skip(
    room: &Room,
    cursor: Option<&Cursor>,
    now: u64,
    patience: Duration,
    service: &Service,
) -> Option<RoomRead> {
    match tokio::time::timeout(patience, read_room(room, cursor, now, service)).await {
        Ok(Ok(read)) => Some(read),
        Ok(Err(e)) => {
            tracing::warn!(room_id = %room.room_id(), "synthèse : canal sauté : {e}");
            None
        }
        Err(_) => {
            tracing::warn!(room_id = %room.room_id(), "synthèse : canal sauté, pas lu en {patience:?}");
            None
        }
    }
}

/// Remonte un canal page par page jusqu'à son repère, au début du salon, à
/// une page entière d'événements au-delà de la borne d'heure, ou à un plafond
/// (messages gardés, pages lues). Une page vide suivie d'un jeton ne l'arrête
/// pas, un événement isolé au-delà de la borne non plus : il n'entre pas dans
/// le lot. Un message indéchiffrable est compté. Une modification ne remplace
/// le texte d'un message que si elle vient de son auteur : celle d'un autre
/// compte est écartée, comme celle dont le message n'est pas dans le lot. La
/// clé du service est retirée du texte, puis un texte plus long que sa borne
/// est coupé, entre deux caractères.
async fn read_room(room: &Room, cursor: Option<&Cursor>, now: u64, service: &Service) -> Result<RoomRead> {
    let room_id = room.room_id().to_string();
    let mut key_removed = 0;
    let room_name = channel_name(room, service, &mut key_removed);
    let own = room.own_user_id();
    let mut names: HashMap<OwnedUserId, String> = HashMap::new();
    // Du plus récent au plus ancien, comme le serveur les rend.
    let mut messages: Vec<Message> = Vec::new();
    // Par message visé, la modification la plus récente de chaque expéditeur :
    // la première rencontrée en remontant. L'auteur du message n'est connu
    // qu'une fois le message lui-même rencontré.
    let mut edits: HashMap<String, Vec<(OwnedUserId, String)>> = HashMap::new();
    let mut newest = None;
    let mut cursor_met = false;
    let mut truncated = false;
    let mut undecryptable = 0;
    // Événements de suite au-delà de la borne d'heure.
    let mut stale = 0;
    // Arrêtée par une page entière de tels événements, avant le repère.
    let mut stale_stop = false;
    let mut from: Option<String> = None;
    let mut pages = 0;
    'pages: loop {
        if pages == ROOM_PAGES {
            truncated = true;
            break;
        }
        pages += 1;
        let mut options = MessagesOptions::backward().from(from.as_deref());
        options.limit = PAGE.into();
        let page = room.messages(options).await.context("le serveur n'a pas rendu les messages du canal")?;
        for event in &page.chunk {
            let event_id = event.event_id();
            let ts = declared_ts(event);
            if newest.is_none()
                && let Some(event_id) = event_id
            {
                newest = Some(Cursor { event_id: event_id.to_string(), ts: ts.unwrap_or(0) });
            }
            if bound_reached(event_id.map(|id| id.as_str()), ts, cursor, now) {
                cursor_met = cursor.is_some_and(|cursor| event_id.is_some_and(|id| id == cursor.event_id.as_str()));
                // Le repère arrête la remontée. Une heure trop ancienne, seulement
                // quand toute une page de suite la porte : elle est déclarée par le
                // serveur d'origine, et l'ordre des pages n'est pas celui des heures.
                stale += 1;
                if cursor_met {
                    break 'pages;
                }
                if stale == PAGE {
                    // Un repère attendu, pas atteint : ce qui suit ces événements
                    // anciens reste hors du lot, et le lot le dit.
                    stale_stop = cursor.is_some();
                    truncated |= stale_stop;
                    break 'pages;
                }
                continue;
            }
            stale = 0;
            if event.kind.is_utd() {
                undecryptable += 1;
            }
            let (Some(event_id), Some(sender)) = (event_id, event.sender()) else { continue };
            match sorted(event) {
                Sorted::Dropped => {}
                Sorted::Edit { target, text } => {
                    let known = edits.entry(target).or_default();
                    if !known.iter().any(|(editor, _)| *editor == sender) {
                        known.push((sender, text));
                    }
                }
                Sorted::Message { kind, text, thread_root } => {
                    if messages.len() == ROOM_MESSAGES {
                        truncated = true;
                        break 'pages;
                    }
                    let sender_name = match names.get(&sender) {
                        Some(name) => name.clone(),
                        None => {
                            let name = author_name(room, &sender, service, &mut key_removed).await?;
                            names.insert(sender.clone(), name.clone());
                            name
                        }
                    };
                    messages.push(Message {
                        id: String::new(),
                        room_id: room_id.clone(),
                        room_name: room_name.clone(),
                        event_id: event_id.to_string(),
                        thread_root,
                        own: sender == own,
                        sender: sender.to_string(),
                        sender_name,
                        ts,
                        kind,
                        text,
                    });
                }
            }
        }
        match page.end {
            Some(token) => from = Some(token),
            None => break,
        }
    }
    if stale_stop {
        tracing::warn!(
            room_id = %room.room_id(),
            "synthèse : remontée arrêtée par une page d'événements anciens avant le repère, lot tronqué"
        );
    } else if cursor.is_some() && !cursor_met && !truncated {
        tracing::warn!(
            room_id = %room.room_id(),
            "synthèse : repère introuvable dans ce canal, lecture bornée à sept jours"
        );
    }
    for message in &mut messages {
        let by_author = edits
            .get(&message.event_id)
            .and_then(|known| known.iter().find(|(editor, _)| editor.as_str() == message.sender));
        if let Some((_, text)) = by_author {
            message.text.clone_from(text);
        }
        // Avant la coupe : coupée, la clé n'y serait plus entière, et son début partirait.
        if let Some(clean) = service.redacted(&message.text) {
            message.text = clean;
            key_removed += 1;
        }
        // Coupé après sa modification : à lui seul, un message ne vide pas le lot.
        if let Some((end, _)) = message.text.char_indices().nth(MESSAGE_CHARS) {
            message.text.truncate(end);
            truncated = true;
        }
    }
    messages.reverse();
    Ok(RoomRead { messages, cursor: newest, truncated, undecryptable, key_removed })
}

/// L'heure que le serveur d'origine déclare, lue dans l'événement : rien pour
/// une heure absente, nulle ou illisible. `TimelineEvent::timestamp` la
/// plafonne à l'heure courante, et ne sert donc pas ici.
fn declared_ts(event: &TimelineEvent) -> Option<u64> {
    let ts: MilliSecondsSinceUnixEpoch = event.raw().get_field("origin_server_ts").ok().flatten()?;
    Some(u64::from(ts.0)).filter(|ts| *ts != 0)
}

/// Cet événement n'entre pas dans le lot : c'est celui du repère, ou son heure
/// passe sous la borne (7 jours ; 24 h sans repère). Une heure nulle ou
/// absente ne borne rien.
fn bound_reached(event_id: Option<&str>, ts: Option<u64>, cursor: Option<&Cursor>, now: u64) -> bool {
    if let (Some(event_id), Some(cursor)) = (event_id, cursor)
        && event_id == cursor.event_id
    {
        return true;
    }
    let Some(ts) = ts.filter(|ts| *ts != 0) else { return false };
    let older_than = |window: Duration| ts < now.saturating_sub(window.as_millis() as u64);
    older_than(MAX_WINDOW) || (cursor.is_none() && older_than(FIRST_WINDOW))
}

/// Retire du lot ses messages les plus anciens tant que son texte dépasse
/// `max` caractères, et dit s'il en a retiré. « Ancien » se lit dans l'heure
/// déclarée, un ordre de priorité approximatif ; un message sans heure passe
/// pour le plus ancien, et à heure égale le premier du lot sort d'abord.
fn fit(messages: &mut Vec<Message>, max: usize) -> bool {
    drop_oldest(messages, max, |message| message.text.chars().count())
}

/// Retire du lot ses messages les plus anciens, comme [`fit`], tant que ce
/// que la recette en porte dépasse `max` caractères : chaque message y pèse
/// son texte, ses noms, son heure et sa marque ([`recipe::weight`]), et son
/// nom dans le lot, pas encore posé, compté pour le plus long.
fn fit_sent(messages: &mut Vec<Message>, max: usize) -> bool {
    // Les noms (`m1`, `m2`…) se posent après la coupe : aucun n'est plus long que celui du dernier.
    let name = format!("m{}", messages.len()).len();
    drop_oldest(messages, max, |message| recipe::weight(message) + name)
}

/// Retire du lot ses messages les plus anciens tant que la somme de leurs
/// tailles (`size`) dépasse `max`, et dit s'il en a retiré.
fn drop_oldest(messages: &mut Vec<Message>, max: usize, size: impl Fn(&Message) -> usize) -> bool {
    let sizes: Vec<usize> = messages.iter().map(size).collect();
    let mut total: usize = sizes.iter().sum();
    if total <= max {
        return false;
    }
    let mut oldest_first: Vec<usize> = (0..messages.len()).collect();
    oldest_first.sort_by_key(|&index| (messages[index].ts.unwrap_or(0), index));
    let mut kept = vec![true; messages.len()];
    for index in oldest_first {
        if total <= max {
            break;
        }
        total -= sizes[index];
        kept[index] = false;
    }
    let mut kept = kept.into_iter();
    messages.retain(|_| kept.next().unwrap_or(false));
    true
}

/// Un événement remonté, tel que la collecte le range.
enum Sorted {
    /// Un message gardé : texte, notice, emote ; image et fichier par leur nom.
    Message { kind: Kind, text: String, thread_root: Option<String> },
    /// Une modification : le nouveau texte du message `target`, lu dans
    /// `m.new_content`. Elle ne vaut que si son expéditeur est l'auteur de
    /// `target`, ce que seule la lecture du canal sait.
    Edit { target: String, text: String },
    /// Supprimé, indéchiffrable, état, réaction, vidéo, audio, autre : écarté.
    Dropped,
}

/// Range un événement d'après son genre (`threads::root_content`) et sa
/// relation (`m.relates_to`). La citation de repli d'une réponse, qui porte
/// l'identifiant de l'auteur cité, est ôtée du texte, et de celui d'une
/// modification (`strip_reply_fallback`) ; les autres lignes citées restent.
fn sorted(event: &TimelineEvent) -> Sorted {
    let raw = event.raw();
    let (genre, body) = root_content(raw);
    let content: Value = raw.get_field("content").ok().flatten().unwrap_or_default();
    let kind = match genre {
        // `root_content` range aussi sous « text » les genres qu'il ne nomme
        // pas : une demande de vérification, dont le corps cite l'identifiant
        // de son auteur, une position, un avis du serveur.
        "text" if content["msgtype"] == "m.text" => Kind::Text,
        "notice" => Kind::Notice,
        "emote" => Kind::Emote,
        "image" => Kind::Image,
        "file" => Kind::File,
        _ => return Sorted::Dropped,
    };
    let relation = &content["m.relates_to"];
    if relation["rel_type"] == "m.replace" {
        return match (relation["event_id"].as_str(), content["m.new_content"]["body"].as_str()) {
            (Some(target), Some(text)) => {
                Sorted::Edit { target: target.to_owned(), text: strip_reply_fallback(text).to_owned() }
            }
            _ => Sorted::Dropped,
        };
    }
    // La racine se range avec chaque source : un identifiant d'événement, ou rien.
    let thread_root = (relation["rel_type"] == "m.thread")
        .then(|| relation["event_id"].as_str().filter(|id| id.len() <= EVENT_ID_BYTES && EventId::parse(id).is_ok()))
        .flatten()
        .map(str::to_owned);
    Sorted::Message { kind, text: strip_reply_fallback(&body).to_owned(), thread_root }
}

/// Le nom d'auteur envoyé au modèle : le nom affiché de sa fiche de membre
/// dans la base locale, s'il peut partir ([`sendable_name`]). Sans fiche, ou
/// avec une fiche sans un tel nom : « Membre », jamais un nom tiré de
/// l'identifiant.
async fn author_name(room: &Room, user: &UserId, service: &Service, key_removed: &mut u32) -> Result<String> {
    let member = room.get_member_no_sync(user).await.context("fiche de membre illisible dans la base locale")?;
    let name = member
        .as_ref()
        .and_then(|member| member.display_name())
        .and_then(|name| sendable_name(name, service, key_removed));
    Ok(name.unwrap_or_else(|| NO_AUTHOR.to_owned()))
}

/// Le nom de canal envoyé au modèle : le nom donné au salon, s'il peut partir
/// ([`sendable_name`]), sinon « Conversation » pour une conversation privée et
/// « Canal sans nom » pour le reste. Jamais le nom que le SDK calcule d'après
/// les membres.
fn channel_name(room: &Room, service: &Service, key_removed: &mut u32) -> String {
    match room.name().as_deref().and_then(|name| sendable_name(name, service, key_removed)) {
        Some(name) => name,
        None if room.direct_targets().is_empty() => NO_CHANNEL_NAME.to_owned(),
        None => NO_DIRECT_NAME.to_owned(),
    }
}

/// Un nom tel qu'il part vers le modèle et se range dans une source : ses
/// `NAME_CHARS` premiers caractères, la clé du service retirée avant la coupe
/// (comptée dans `key_removed`). Rien s'il n'est pas lisible, ou s'il porte un
/// identifiant Matrix. Le seul passage d'un nom vers le lot.
fn sendable_name(name: &str, service: &Service, key_removed: &mut u32) -> Option<String> {
    let clean = service.redacted(name);
    *key_removed += u32::from(clean.is_some());
    let name = clean.as_deref().unwrap_or(name);
    (readable(name) && !holds_identifier(name)).then(|| name.chars().take(NAME_CHARS).collect())
}

/// Le texte porte un identifiant Matrix avec son serveur, seul ou parmi
/// d'autres mots : un compte (`@nom:serveur`), une adresse de salon
/// (`#nom:serveur`), un salon (`!nom:serveur`) ou un événement
/// (`$nom:serveur`). Seul un blanc finit le mot qui suit le signe : un
/// caractère invisible ne coupe pas un identifiant.
fn holds_identifier(text: &str) -> bool {
    text.split(['@', '#', '!', '$']).skip(1).any(|after| {
        let word = after.split(char::is_whitespace).next().unwrap_or_default();
        word.split_once(':').is_some_and(|(name, server)| !name.is_empty() && !server.is_empty())
    })
}

/// Sur le banc d'essai, avec `/messages` simulé : périmètre, genres,
/// modifications, plafonds, repères, noms.
#[cfg(test)]
#[path = "collect_tests.rs"]
mod tests;
