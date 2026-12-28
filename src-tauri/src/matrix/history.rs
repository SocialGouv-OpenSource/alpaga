//! Historique des modifications d'un message (#965), comme le clic sur
//! « (modifié) » dans Element.
//!
//! La timeline ne garde que la dernière version d'un message. Les autres se
//! lisent sur le serveur : le message d'origine (`GET /event`), puis ses
//! modifications (`GET /relations/{message}/m.replace`), que le SDK déchiffre
//! comme le reste. Rien n'est gardé sur l'appareil.
//!
//! Seules les modifications de l'auteur du message comptent : la
//! spécification de Matrix écarte celles d'un autre compte.

use anyhow::{Context, Result};
use matrix_sdk::{
    deserialized_responses::TimelineEvent,
    room::{IncludeRelations, RelationsOptions},
    ruma::{
        EventId, OwnedUserId, RoomId,
        events::{
            AnySyncMessageLikeEvent, AnySyncTimelineEvent, SyncMessageLikeEvent, relation::RelationType,
            room::message::Relation,
        },
    },
};
use serde::Serialize;

#[cfg(not(sans_tauri))]
use super::Arc;
use super::{MatrixService, strip_reply_fallback};

/// Modifications demandées au serveur par requête.
const PAGE: u32 = 50;
/// Au plus 200 modifications lues : au-delà, les plus anciennes manquent.
const MAX_PAGES: usize = 4;

/// Une version d'un message : son texte d'origine, ou celui d'une modification.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MessageVersion {
    pub event_id: String,
    /// Heure du serveur, en millisecondes.
    pub ts: u64,
    /// Texte de cette version ; absent si elle n'a pas pu être déchiffrée.
    pub body: Option<String>,
    /// Le message tel qu'il a été envoyé, avant toute modification.
    pub original: bool,
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn message_versions(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    event_id: String,
) -> Result<Vec<MessageVersion>, String> {
    service.message_versions(room_id, event_id).await.map_err(crate::fail)
}

/// L'auteur et la version que porte un événement : le message lui-même
/// (`original`), ou une de ses modifications, dont le texte est celui de
/// remplacement. Rien pour un événement supprimé, ou qui n'est pas un message.
fn version_of(event: &TimelineEvent, original: bool) -> Option<(OwnedUserId, MessageVersion)> {
    let (sender, event_id, ts, body) = match event.raw().deserialize().ok()? {
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(SyncMessageLikeEvent::Original(
            message,
        ))) => {
            let body = match (&message.content.relates_to, original) {
                // Element Android recopie la citation de repli dans le nouveau texte d'une réponse modifiée.
                (Some(Relation::Replacement(edit)), false) => {
                    strip_reply_fallback(edit.new_content.msgtype.body()).to_owned()
                }
                (_, true) => strip_reply_fallback(message.content.body()).to_owned(),
                // Une réponse ou un message de fil rendus parmi les modifications.
                (_, false) => return None,
            };
            (message.sender, message.event_id, message.origin_server_ts, Some(body))
        }
        // Clé absente : la version existe, son texte est illisible.
        AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomEncrypted(SyncMessageLikeEvent::Original(
            encrypted,
        ))) => (encrypted.sender, encrypted.event_id, encrypted.origin_server_ts, None),
        _ => return None,
    };
    Some((sender, MessageVersion { event_id: event_id.into(), ts: u64::from(ts.0), body, original }))
}

impl MatrixService {
    /// Les versions d'un message, de la plus récente à celle d'origine.
    pub async fn message_versions(&self, room_id: String, event_id: String) -> Result<Vec<MessageVersion>> {
        let client = self.client().await?;
        let room = RoomId::parse(&room_id).ok().and_then(|id| client.get_room(&id)).context("canal inconnu")?;
        let event_id = EventId::parse(&event_id).context("message inconnu")?;
        let first = room.load_or_fetch_event(&event_id, None).await.context("message introuvable")?;
        let (author, original) = version_of(&first, true).context("ce message n'a pas d'historique")?;

        let mut versions = Vec::new();
        let mut from = None;
        for _ in 0..MAX_PAGES {
            let options = RelationsOptions {
                from,
                limit: Some(PAGE.into()),
                include_relations: IncludeRelations::RelationsOfType(RelationType::Replacement),
                ..Default::default()
            };
            let page =
                room.relations(event_id.clone(), options).await.context("Tchap n'a pas rendu les modifications")?;
            let edits = page.chunk.iter().filter_map(|event| version_of(event, false));
            versions.extend(edits.filter(|(sender, _)| *sender == author).map(|(_, version)| version));
            from = page.next_batch_token;
            if from.is_none() {
                break;
            }
        }
        versions.sort_by_key(|version| std::cmp::Reverse(version.ts));
        versions.push(original);
        Ok(versions)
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

    use super::super::{
        rooms_tests::{channel, joined, open_session, rooms_when, state, sync},
        session_tests::{Bench, user_id},
    };

    const ROOM: &str = "!canal:localhost";
    const OTHER: &str = "@autre:localhost";
    const MESSAGE: &str = "$message";

    fn message(sender: &str, id: &str, ts: u64, body: &str) -> Value {
        json!({
            "type": "m.room.message", "sender": sender, "event_id": id, "origin_server_ts": ts, "room_id": ROOM,
            "content": { "msgtype": "m.text", "body": body },
        })
    }

    /// La modification de `MESSAGE` par `sender`, comme Alpaga et Element l'écrivent.
    fn edit(sender: &str, id: &str, ts: u64, body: &str) -> Value {
        let mut event = message(sender, id, ts, &format!("* {body}"));
        event["content"]["m.new_content"] = json!({ "msgtype": "m.text", "body": body });
        event["content"]["m.relates_to"] = json!({ "rel_type": "m.replace", "event_id": MESSAGE });
        event
    }

    /// Un canal rejoint, et le message d'origine que le serveur rend.
    async fn bench_with(server: &MatrixMockServer, original: Value) -> Bench {
        let bench = open_session(server).await;
        let me = user_id();
        let events = vec![
            state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
            state("m.room.member", &me, &me, "$arrivee", 2, json!({ "membership": "join" })),
        ];
        sync(&bench, server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: joined(events, vec![]) } } }))
            .await;
        rooms_when(&bench, "canal rejoint", |rooms| channel(rooms, ROOM).is_some()).await;
        Mock::given(method("GET"))
            .and(path_regex(r"^/_matrix/client/v3/rooms/.*/event/"))
            .respond_with(ResponseTemplate::new(200).set_body_json(original))
            .mount(server.server())
            .await;
        bench
    }

    fn relations(events: Vec<Value>) -> RoomRelationsResponseTemplate {
        let events: Vec<Raw<AnyTimelineEvent>> =
            events.into_iter().map(|event| serde_json::from_value(event).unwrap()).collect();
        RoomRelationsResponseTemplate::default().events(events)
    }

    /// Le texte de chaque version, dans l'ordre rendu.
    fn bodies(versions: &[super::MessageVersion]) -> Vec<Option<&str>> {
        versions.iter().map(|version| version.body.as_deref()).collect()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn les_versions_d_un_message_de_la_plus_recente_a_celle_d_origine() {
        let server = mock_server().await;
        let bench = bench_with(&server, message(OTHER, MESSAGE, 100, "Réunion à 14 h")).await;
        // Le serveur rend les modifications dans son ordre à lui, avec celle
        // d'un autre compte et une réponse : ni l'une ni l'autre n'est une version.
        let mut reply = message(OTHER, "$reponse", 250, "D'accord");
        reply["content"]["m.relates_to"] = json!({ "m.in_reply_to": { "event_id": MESSAGE } });
        let chunk = vec![
            edit(OTHER, "$deuxieme", 300, "Réunion à 15 h, salle B"),
            edit(&user_id(), "$intrus", 260, "Réunion annulée"),
            reply,
            edit(OTHER, "$premiere", 200, "Réunion à 15 h"),
        ];
        server.mock_room_relations().ok(relations(chunk)).mount().await;

        let versions = bench.service.message_versions(ROOM.into(), MESSAGE.into()).await.unwrap();
        assert_eq!(
            bodies(&versions),
            [Some("Réunion à 15 h, salle B"), Some("Réunion à 15 h"), Some("Réunion à 14 h")]
        );
        assert_eq!(
            versions.iter().map(|v| v.event_id.as_str()).collect::<Vec<_>>(),
            ["$deuxieme", "$premiere", MESSAGE]
        );
        assert_eq!(versions.iter().map(|v| v.ts).collect::<Vec<_>>(), [300, 200, 100]);
        assert_eq!(versions.iter().map(|v| v.original).collect::<Vec<_>>(), [false, false, true]);
        assert_eq!(
            serde_json::to_value(&versions[2]).unwrap(),
            json!({ "eventId": MESSAGE, "ts": 100, "body": "Réunion à 14 h", "original": true })
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn une_version_illisible_reste_dans_la_liste_sans_son_texte() {
        let server = mock_server().await;
        let mut original = message(OTHER, MESSAGE, 100, "> <@moi:localhost> Quand ?\n\nDemain");
        original["content"]["m.relates_to"] = json!({ "m.in_reply_to": { "event_id": "$question" } });
        let bench = bench_with(&server, original).await;
        let unreadable = json!({
            "type": "m.room.encrypted", "sender": OTHER, "event_id": "$chiffree", "origin_server_ts": 200, "room_id": ROOM,
            "content": {
                "algorithm": "m.megolm.v1.aes-sha2", "ciphertext": "AwgAEnACgAkLmt6qF84IK++J7UDH2Za1YVchHyprqTqsg",
                "device_id": "APPAREIL", "sender_key": "IlRMeOPX2e0MurIyfWEucYBRVOEEUMrOHqn/8mLqMjA", "session_id": "session",
                "m.relates_to": { "rel_type": "m.replace", "event_id": MESSAGE },
            },
        });
        server.mock_room_relations().ok(relations(vec![unreadable])).mount().await;

        let versions = bench.service.message_versions(ROOM.into(), MESSAGE.into()).await.unwrap();
        // La citation de repli d'une réponse n'est pas le texte du message.
        assert_eq!(bodies(&versions), [None, Some("Demain")]);
    }

    /// Le message d'origine, vraie réponse dans un fil, se lit sans sa
    /// citation de repli ; un message de fil, qui porte un `m.in_reply_to` de
    /// repli, garde ses lignes citées tapées.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn la_version_d_origine_d_une_reponse_de_fil_n_a_pas_sa_citation_de_repli() {
        for (body, falling_back, expected) in [
            ("> <@julie:exemple.org> On se voit ?\n\nOui, à 14 h", false, "Oui, à 14 h"),
            ("> <3 merci\n\nÀ tous", true, "> <3 merci\n\nÀ tous"),
            // Une réponse montrée dans le fil (Element Android) porte sa citation sous le repli de fil.
            ("> <@julie:exemple.org> Le badge marche ?\n\nOui, à 14 h", true, "Oui, à 14 h"),
        ] {
            let server = mock_server().await;
            let mut original = message(OTHER, MESSAGE, 100, body);
            original["content"]["m.relates_to"] = json!({
                "rel_type": "m.thread", "event_id": "$racine", "is_falling_back": falling_back,
                "m.in_reply_to": { "event_id": "$question" },
            });
            let bench = bench_with(&server, original).await;
            server.mock_room_relations().ok(relations(Vec::new())).mount().await;

            let versions = bench.service.message_versions(ROOM.into(), MESSAGE.into()).await.unwrap();
            assert_eq!(bodies(&versions), [Some(expected)], "is_falling_back : {falling_back}");
        }
    }

    /// Element Android recopie la citation de repli dans le nouveau texte d'une réponse qu'on
    /// modifie : la version modifiée se lit sans elle, comme le message d'origine.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn la_version_modifiee_d_une_reponse_n_a_pas_sa_citation_de_repli() {
        let server = mock_server().await;
        let mut original = message(OTHER, MESSAGE, 100, "> <@julie:exemple.org> Le badge marche ?\n\nOui, à 14 h");
        original["content"]["m.relates_to"] = json!({ "m.in_reply_to": { "event_id": "$question" } });
        let bench = bench_with(&server, original).await;
        let changed = edit(OTHER, "$modif", 200, "> <@julie:exemple.org> Le badge marche ?\n\nOui, à 15 h");
        server.mock_room_relations().ok(relations(vec![changed])).mount().await;
        let versions = bench.service.message_versions(ROOM.into(), MESSAGE.into()).await.unwrap();
        let mut seen = bodies(&versions);
        seen.sort_unstable();
        assert_eq!(seen, [Some("Oui, à 14 h"), Some("Oui, à 15 h")]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn les_modifications_se_lisent_page_apres_page() {
        let server = mock_server().await;
        let bench = bench_with(&server, message(OTHER, MESSAGE, 100, "Brouillon")).await;
        server
            .mock_room_relations()
            .match_from("suite")
            .ok(relations(vec![edit(OTHER, "$premiere", 200, "Version 1")]))
            .mount()
            .await;
        server
            .mock_room_relations()
            .ok(relations(vec![edit(OTHER, "$deuxieme", 300, "Version 2")]).next_batch("suite"))
            .mount()
            .await;

        let versions = bench.service.message_versions(ROOM.into(), MESSAGE.into()).await.unwrap();
        assert_eq!(bodies(&versions), [Some("Version 2"), Some("Version 1"), Some("Brouillon")]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_canal_ou_un_message_inconnu_ne_demande_rien_au_serveur() {
        let server = mock_server().await;
        let bench = bench_with(&server, message(OTHER, MESSAGE, 100, "Bonjour")).await;
        let failure = |result: anyhow::Result<Vec<super::MessageVersion>>| result.unwrap_err().to_string();
        assert_eq!(
            failure(bench.service.message_versions("!ailleurs:localhost".into(), MESSAGE.into()).await),
            "canal inconnu"
        );
        assert_eq!(
            failure(bench.service.message_versions(ROOM.into(), "pas un message".into()).await),
            "message inconnu"
        );
    }
}
