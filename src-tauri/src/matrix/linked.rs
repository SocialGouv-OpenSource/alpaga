//! Le message visé par un lien (#1814) : son auteur, sa date et le début de son texte, pour la
//! carte que l'interface montre sous le lien.
//!
//! La carte se fait sur l'appareil de celui qui lit, avec ses propres droits : rien du message visé
//! n'entre dans le message qui porte le lien. Un canal que le compte n'a pas rejoint ne se demande
//! même pas au serveur : le lien reste seul.
//!
//! Le texte est celui de la dernière modification, demandée au serveur : sans elle, la carte
//! montrerait ce que l'auteur a corrigé ou retiré. Si le serveur ne la rend pas, pas de carte.

use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use matrix_sdk::{
    Room, RoomState,
    deserialized_responses::TimelineEvent,
    room::{IncludeRelations, RelationsOptions},
    ruma::{
        EventId, OwnedEventId, RoomId,
        events::{
            AnySyncMessageLikeEvent, AnySyncTimelineEvent, OriginalSyncMessageLikeEvent, SyncMessageLikeEvent,
            relation::RelationType,
            room::message::{Relation, RoomMessageEventContent},
        },
    },
};
use serde::Serialize;

#[cfg(not(sans_tauri))]
use super::Arc;
use super::{MatrixService, message_excerpt, outage};

/// Au-delà, le serveur est dit sans réponse.
const PATIENCE: Duration = Duration::from_secs(10);
/// Modifications demandées, des plus récentes aux plus anciennes : celles d'un autre compte ne
/// comptent pas.
const EDITS: u32 = 50;

/// Ce que montre la carte. Le canal, l'interface le connaît déjà.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LinkedMessage {
    pub sender: String,
    pub sender_name: String,
    pub sender_avatar: Option<String>,
    /// Début du texte, sur une ligne et sans marques, ou ce qu'est le message (« Image »).
    pub excerpt: String,
    /// Heure du serveur, en millisecondes.
    pub ts: u64,
    /// La racine de son fil, s'il y est.
    pub thread_root: Option<String>,
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn linked_message(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    event_id: String,
) -> Result<Option<LinkedMessage>, String> {
    service.linked_message(room_id, event_id).await.map_err(crate::fail)
}

/// Le message que porte cet événement ; rien s'il est supprimé, illisible ou d'un autre genre.
fn message_of(event: &TimelineEvent) -> Option<OriginalSyncMessageLikeEvent<RoomMessageEventContent>> {
    match event.raw().deserialize().ok()? {
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(SyncMessageLikeEvent::Original(
            message,
        ))) => Some(message),
        _ => None,
    }
}

/// La dernière modification du message par son auteur, telle que le serveur la rend : chiffrée, si
/// l'appareil n'a pas sa clé.
async fn latest_edit(room: &Room, event_id: OwnedEventId, author: &str) -> Result<Option<TimelineEvent>> {
    let options = RelationsOptions {
        limit: Some(EDITS.into()),
        include_relations: IncludeRelations::RelationsOfType(RelationType::Replacement),
        ..Default::default()
    };
    let page = room.relations(event_id, options).await.context("Tchap n'a pas rendu les modifications")?;
    let edits = page.chunk.into_iter().filter(|event| event.sender().is_some_and(|sender| sender == author));
    Ok(edits.max_by_key(|event| event.timestamp()))
}

impl MatrixService {
    /// Le message visé par un lien. Rien s'il n'y a rien à montrer : canal pas rejoint, message
    /// introuvable, supprimé, illisible, ou d'une personne ignorée. Une erreur si le serveur n'a
    /// pas répondu : l'interface pourra redemander.
    pub async fn linked_message(&self, room_id: String, event_id: String) -> Result<Option<LinkedMessage>> {
        let client = self.client().await?;
        let room = RoomId::parse(&room_id).ok().and_then(|id| client.get_room(&id));
        let Some(room) = room.filter(|room| room.state() == RoomState::Joined) else { return Ok(None) };
        let Ok(event_id) = EventId::parse(&event_id) else { return Ok(None) };
        tokio::time::timeout(PATIENCE, self.read_linked(&room, event_id))
            .await
            .unwrap_or_else(|_| Err(anyhow!(outage::NO_ANSWER)))
    }

    async fn read_linked(&self, room: &Room, event_id: OwnedEventId) -> Result<Option<LinkedMessage>> {
        let event = match room.load_or_fetch_event(&event_id, None).await {
            Ok(event) => event,
            // Le serveur a répondu : ce message n'existe pas, ou pas pour ce compte.
            Err(e) if e.client_api_error_kind().is_some() => return Ok(None),
            Err(e) => return Err(e).context("message introuvable"),
        };
        let Some(message) = message_of(&event) else { return Ok(None) };
        if room.client().is_user_ignored(&message.sender).await {
            return Ok(None);
        }
        let thread_root = match &message.content.relates_to {
            Some(Relation::Thread(thread)) => Some(thread.event_id.to_string()),
            // Le lien vise une modification, pas un message.
            Some(Relation::Replacement(_)) => return Ok(None),
            _ => None,
        };
        let msgtype = match latest_edit(room, event_id, message.sender.as_str()).await? {
            None => message.content.msgtype,
            Some(edit) => match message_of(&edit).and_then(|edit| edit.content.relates_to) {
                Some(Relation::Replacement(edit)) => edit.new_content.msgtype,
                _ => return Ok(None),
            },
        };
        let Some(excerpt) = message_excerpt(&msgtype) else { return Ok(None) };
        let (sender_name, sender_avatar) = self.person(room, &message.sender).await;
        Ok(Some(LinkedMessage {
            sender: message.sender.to_string(),
            sender_name,
            sender_avatar,
            excerpt,
            ts: u64::from(message.origin_server_ts.0),
            thread_root,
        }))
    }
}

#[cfg(test)]
mod tests {
    use crate::matrix::session_tests::mock_server;
    use matrix_sdk::{
        ruma::{events::AnyTimelineEvent, serde::Raw},
        test_utils::{
            mocks::{MatrixMockServer, RoomRelationsResponseTemplate},
            wiremock::{
                Mock, ResponseTemplate,
                matchers::{method, path_regex},
            },
        },
    };
    use serde_json::{Value, json};

    use super::{
        super::{
            rooms_tests::{channel, joined, open_session, rooms_when, state, sync},
            session_tests::{Bench, user_id},
        },
        LinkedMessage,
    };

    const ROOM: &str = "!canal:localhost";
    const ALICE: &str = "@alice:localhost";
    const IGNORED: &str = "@ignoree:localhost";
    const MESSAGE: &str = "$message";

    fn message(sender: &str, body: &str) -> Value {
        json!({
            "type": "m.room.message", "sender": sender, "event_id": MESSAGE, "origin_server_ts": 100, "room_id": ROOM,
            "content": { "msgtype": "m.text", "body": body },
        })
    }

    fn edit(sender: &str, id: &str, ts: u64, body: &str) -> Value {
        json!({
            "type": "m.room.message", "sender": sender, "event_id": id, "origin_server_ts": ts, "room_id": ROOM,
            "content": {
                "msgtype": "m.text", "body": format!("* {body}"),
                "m.new_content": { "msgtype": "m.text", "body": body },
                "m.relates_to": { "rel_type": "m.replace", "event_id": MESSAGE },
            },
        })
    }

    /// Un canal rejoint où Alice a un nom, et une personne ignorée par le compte.
    async fn bench(server: &MatrixMockServer) -> Bench {
        let bench = open_session(server).await;
        let me = user_id();
        let events = vec![
            state("m.room.create", "", ALICE, "$creation", 1, json!({ "creator": ALICE, "room_version": "10" })),
            state("m.room.member", &me, &me, "$arrivee", 2, json!({ "membership": "join" })),
            state(
                "m.room.member",
                ALICE,
                ALICE,
                "$alice",
                2,
                json!({ "membership": "join", "displayname": "Alice Martin" }),
            ),
        ];
        let ignored = json!({ "type": "m.ignored_user_list", "content": { "ignored_users": { IGNORED: {} } } });
        let body = json!({
            "next_batch": "s1", "account_data": { "events": [ignored] },
            "rooms": { "join": { ROOM: joined(events, vec![]) } },
        });
        sync(&bench, server, body).await;
        rooms_when(&bench, "canal rejoint", |rooms| channel(rooms, ROOM).is_some()).await;
        bench
    }

    async fn event(server: &MatrixMockServer, status: u16, body: Value) {
        Mock::given(method("GET"))
            .and(path_regex(r"^/_matrix/client/v3/rooms/.*/event/"))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(server.server())
            .await;
    }

    async fn edits(server: &MatrixMockServer, events: Vec<Value>) {
        let events: Vec<Raw<AnyTimelineEvent>> =
            events.into_iter().map(|event| serde_json::from_value(event).unwrap()).collect();
        server.mock_room_relations().ok(RoomRelationsResponseTemplate::default().events(events)).mount().await;
    }

    async fn linked(bench: &Bench) -> Option<LinkedMessage> {
        bench.service.linked_message(ROOM.into(), MESSAGE.into()).await.unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn l_auteur_la_date_et_le_debut_du_texte() {
        let server = mock_server().await;
        let bench = bench(&server).await;
        let mut original = message(ALICE, "**Réunion** à 14 h,\n\nsalle B");
        original["content"]["m.relates_to"] = json!({ "rel_type": "m.thread", "event_id": "$racine" });
        event(&server, 200, original).await;
        edits(&server, vec![]).await;
        assert_eq!(
            serde_json::to_value(linked(&bench).await).unwrap(),
            json!({
                "sender": ALICE, "senderName": "Alice Martin", "senderAvatar": null,
                "excerpt": "Réunion à 14 h, salle B", "ts": 100, "threadRoot": "$racine",
            })
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn le_texte_est_celui_de_la_derniere_modification_de_l_auteur() {
        let server = mock_server().await;
        let bench = bench(&server).await;
        event(&server, 200, message(ALICE, "Le code est 1234")).await;
        let chunk = vec![
            edit(&user_id(), "$intrus", 400, "Réunion annulée"),
            edit(ALICE, "$deuxieme", 300, "Le code est dans le coffre"),
            edit(ALICE, "$premiere", 200, "Le code est 123"),
        ];
        edits(&server, chunk).await;
        let linked = linked(&bench).await.unwrap();
        assert_eq!((linked.excerpt.as_str(), linked.ts), ("Le code est dans le coffre", 100));
    }

    /// Le texte d'origine ne se montre pas à la place d'une modification que l'on ne peut pas lire.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn une_modification_illisible_ou_pas_rendue_pas_de_carte() {
        let server = mock_server().await;
        let bench = bench(&server).await;
        event(&server, 200, message(ALICE, "Le code est 1234")).await;
        {
            let _down = Mock::given(method("GET"))
                .and(path_regex(r"/relations/"))
                .respond_with(
                    ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "" })),
                )
                .mount_as_scoped(server.server())
                .await;
            assert!(bench.service.linked_message(ROOM.into(), MESSAGE.into()).await.is_err());
        }
        let unreadable = json!({
            "type": "m.room.encrypted", "sender": ALICE, "event_id": "$chiffree", "origin_server_ts": 200, "room_id": ROOM,
            "content": {
                "algorithm": "m.megolm.v1.aes-sha2", "ciphertext": "AwgAEnACgAkLmt6qF84IK++J7UDH2Za1YVchHyprqTqsg",
                "device_id": "APPAREIL", "sender_key": "IlRMeOPX2e0MurIyfWEucYBRVOEEUMrOHqn/8mLqMjA", "session_id": "session",
                "m.relates_to": { "rel_type": "m.replace", "event_id": MESSAGE },
            },
        });
        edits(&server, vec![unreadable]).await;
        assert_eq!(linked(&bench).await, None);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rien_d_un_message_supprime_absent_ou_d_une_personne_ignoree() {
        let mut redacted = message(ALICE, "");
        redacted["content"] = json!({});
        redacted["unsigned"] = json!({ "redacted_because": {
            "type": "m.room.redaction", "sender": ALICE, "event_id": "$retrait", "origin_server_ts": 200,
            "room_id": ROOM, "redacts": MESSAGE, "content": {},
        } });
        let absent = json!({ "errcode": "M_NOT_FOUND", "error": "absent" });
        for (case, status, body) in [
            ("supprimé", 200, redacted),
            ("absent", 404, absent),
            ("ignorée", 200, message(IGNORED, "Bonjour")),
            ("une modification", 200, edit(ALICE, MESSAGE, 200, "Bonjour")),
        ] {
            let server = mock_server().await;
            let bench = bench(&server).await;
            event(&server, status, body).await;
            edits(&server, vec![]).await;
            assert_eq!(linked(&bench).await, None, "{case}");
        }
    }

    /// Un canal que le compte n'a pas rejoint : le serveur n'en entend pas parler.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_canal_pas_rejoint_ne_se_demande_pas() {
        let server = mock_server().await;
        let bench = bench(&server).await;
        event(&server, 200, message(ALICE, "Bonjour")).await;
        let me = user_id();
        let left = state("m.room.member", &me, &me, "$depart", 3, json!({ "membership": "leave" }));
        let gone = json!({ "timeline": { "events": [left] } });
        sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "leave": { ROOM: gone } } })).await;
        for room in [ROOM, "!ailleurs:localhost", "#adresse:localhost", ""] {
            let answer = bench.service.linked_message(room.into(), MESSAGE.into()).await.unwrap();
            assert_eq!(answer, None, "{room}");
        }
        let requests = server.server().received_requests().await.unwrap();
        assert!(!requests.iter().any(|request| request.url.path().contains("/event/")));
    }
}
