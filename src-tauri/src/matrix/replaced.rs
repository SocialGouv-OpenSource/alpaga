//! Canaux remplacés par une nouvelle version (`m.room.tombstone`, #1139).
//!
//! L'ancien reste rejoint tant que l'agent ne le quitte pas, et Alpaga ne le
//! quitte jamais à sa place. Quand la nouvelle version est rejointe, il sort
//! seulement de la liste, et l'ouvrir mène à elle. Sinon il y reste, avec de quoi
//! y aller.
//!
//! Le filtre du SDK (`deduplicate_versions`) ne convient pas : il masque aussi
//! l'ancien quand la nouvelle version a été quittée. L'agent n'aurait plus aucun
//! des deux.

use std::collections::HashSet;

use matrix_sdk::{
    Client, RoomState,
    ruma::{OwnedServerName, RoomId},
};

use crate::model::Channel;

/// Où mène un canal remplacé.
#[derive(Debug, PartialEq)]
enum Lead {
    /// La dernière version rejointe : elle prend sa place dans la liste.
    Joined(String),
    /// Aucune n'est rejointe : la dernière connue, à rejoindre.
    Away(String),
}

/// Suit les remplacements depuis `id` : A, remplacé par B, puis par C. `None` sans
/// remplacement, ou quand ils tournent en rond : masquer chacun au profit de
/// l'autre les ferait tous disparaître.
fn lead(id: &str, successor: impl Fn(&str) -> Option<String>, joined: impl Fn(&str) -> bool) -> Option<Lead> {
    let mut seen = HashSet::from([id.to_owned()]);
    let mut last = None;
    let mut last_joined = None;
    let mut next = successor(id);
    while let Some(version) = next {
        if !seen.insert(version.clone()) {
            return None;
        }
        if joined(&version) {
            last_joined = Some(version.clone());
        }
        next = successor(&version);
        last = Some(version);
    }
    last_joined.map(Lead::Joined).or(last.map(Lead::Away))
}

/// Sort de `channels` les canaux dont la suite est dans la liste, et les rend, sans
/// non-lu. Les autres canaux remplacés y restent, avec leur suite.
pub(super) fn set_aside(client: &Client, channels: &mut Vec<Channel>) -> Vec<Channel> {
    let room = |id: &str| <&RoomId>::try_from(id).ok().and_then(|id| client.get_room(id));
    let successor = |id: &str| room(id)?.successor_room().map(|next| next.room_id.to_string());
    // Rejointe et déjà dans la liste : masquer l'ancien avant laisserait un trou.
    let listed: HashSet<String> =
        channels.iter().filter(|channel| !channel.invited).map(|channel| channel.id.clone()).collect();
    let joined = |id: &str| listed.contains(id) && room(id).is_some_and(|room| room.state() == RoomState::Joined);
    let mut replaced = Vec::new();
    channels.retain_mut(|channel| {
        if channel.invited {
            return true;
        }
        match lead(&channel.id, successor, joined) {
            None => true,
            Some(Lead::Away(next)) => {
                channel.replaced_by = Some(next);
                true
            }
            Some(Lead::Joined(next)) => {
                replaced.push(Channel {
                    replaced_by: Some(next),
                    unread: false,
                    unread_count: 0,
                    mentions: 0,
                    unread_threads: Vec::new(),
                    ..channel.clone()
                });
                false
            }
        }
    });
    replaced
}

/// Par quels serveurs rejoindre la nouvelle version `id` : ceux de l'ancien canal, où
/// ses membres sont déjà. Son identifiant ne le dit pas toujours. Vide pour un autre
/// canal.
pub(super) async fn servers_to(client: &Client, id: &str) -> Vec<OwnedServerName> {
    let old =
        client.joined_rooms().into_iter().find(|room| room.successor_room().is_some_and(|next| next.room_id == id));
    match old {
        Some(old) => old.route().await.unwrap_or_default(),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use matrix_sdk::{
        config::SyncSettings,
        test_utils::{
            mocks::MatrixMockServer,
            wiremock::{
                Mock, ResponseTemplate,
                matchers::{method, path, query_param},
            },
        },
    };
    use serde_json::{Value, json};

    use super::*;
    use crate::matrix::{
        rooms_tests::{joined as joined_room, state},
        session_tests::{Bench, quiet_sliding_sync, user_id},
    };

    /// `links` : qui remplace qui ; `joined` : les versions rejointes.
    fn lead_of(id: &str, links: &[(&str, &str)], joined: &[&str]) -> Option<Lead> {
        let successor = |id: &str| links.iter().find(|(old, _)| *old == id).map(|(_, new)| (*new).to_owned());
        lead(id, successor, |id| joined.contains(&id))
    }

    #[test]
    fn mene_a_la_derniere_version_rejointe() {
        let chain = [("a", "b"), ("b", "c")];
        assert_eq!(lead_of("a", &[], &["a"]), None, "canal ordinaire");
        assert_eq!(lead_of("a", &chain, &["a", "b", "c"]), Some(Lead::Joined("c".into())));
        assert_eq!(lead_of("b", &chain, &["a", "b", "c"]), Some(Lead::Joined("c".into())));
        assert_eq!(lead_of("c", &chain, &["a", "b", "c"]), None, "la dernière reste");
        assert_eq!(lead_of("a", &chain, &["a", "c"]), Some(Lead::Joined("c".into())), "b sauté");
        // C n'est pas rejoint : A mène à B, qui reste dans la liste et propose C.
        assert_eq!(lead_of("a", &chain, &["a", "b"]), Some(Lead::Joined("b".into())));
        assert_eq!(lead_of("b", &chain, &["a", "b"]), Some(Lead::Away("c".into())));
        assert_eq!(lead_of("a", &chain, &["a"]), Some(Lead::Away("c".into())));
    }

    #[test]
    fn une_boucle_ne_masque_rien() {
        let ring = [("a", "b"), ("b", "a"), ("x", "a"), ("s", "s")];
        for id in ["a", "b", "x", "s"] {
            assert_eq!(lead_of(id, &ring, &["a", "b", "x", "s"]), None, "{id}");
        }
    }

    /// Un canal, remplacé ou non, avec un message non lu.
    fn room(name: &str, next: Option<&str>) -> Value {
        let me = user_id();
        let id = |suffix: &str| format!("${name}-{suffix}");
        let mut events = vec![
            state("m.room.create", "", "@autre:localhost", &id("creation"), 1, json!({ "room_version": "10" })),
            state("m.room.member", &me, &me, &id("arrivee"), 2, json!({ "membership": "join" })),
            state("m.room.name", "", "@autre:localhost", &id("nom"), 3, json!({ "name": name })),
        ];
        if let Some(next) = next {
            let content = json!({ "body": "Remplacé", "replacement_room": next });
            events.push(state("m.room.tombstone", "", "@autre:localhost", &id("remplace"), 4, content));
        }
        let mut room = joined_room(events, vec![]);
        room["unread_notifications"] = json!({ "notification_count": 3, "highlight_count": 1 });
        room
    }

    /// La liste après chaque synchronisation : la nouvelle version rejointe, l'ancien
    /// canal en sort avec ses non-lus ; quittée, il y revient.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn l_ancien_canal_laisse_sa_place_puis_la_reprend() {
        const OLD: &str = "!ancien:localhost";
        const NEW: &str = "!nouveau:localhost";
        let server = MatrixMockServer::new().await;
        server.mock_versions().ok().mount().await;
        quiet_sliding_sync(&server).await;
        let bench = Bench::new();
        bench.store_session(&server.uri(), "base");
        bench.add_store("base");
        bench.service.clone().restore().await;
        let client = bench.service.client().await.unwrap();
        // Un jeton par réponse : le SDK ignore celle dont il a déjà le jeton.
        let sync = async |token: &str, rooms: Value| {
            Mock::given(method("GET"))
                .and(path("/_matrix/client/v3/sync"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "next_batch": token, "rooms": rooms })))
                .up_to_n_times(1)
                .mount(server.server())
                .await;
            client.sync_once(SyncSettings::default()).await.unwrap();
        };
        // Attend que la liste envoyée à l'interface soit celle-là.
        let listed = async |channels: &[(&str, Option<&str>)], replaced: &[(&str, Option<&str>)]| {
            let ids = |rooms: &[Channel]| {
                let mut ids: Vec<_> = rooms.iter().map(|c| (c.id.clone(), c.replaced_by.clone())).collect();
                ids.sort();
                ids
            };
            let expected = |rooms: &[(&str, Option<&str>)]| {
                let mut ids: Vec<_> = rooms.iter().map(|(id, by)| ((*id).to_owned(), by.map(str::to_owned))).collect();
                ids.sort();
                ids
            };
            bench
                .until_emitted(|| {
                    let update = bench.service.rooms_snapshot();
                    let seen = (ids(&update.channels), ids(&update.replaced));
                    if seen == (expected(channels), expected(replaced)) { Ok(update) } else { Err(format!("{seen:?}")) }
                })
                .await
        };

        sync("s1", json!({ "join": { OLD: room("projet", Some(NEW)) } })).await;
        listed(&[(OLD, Some(NEW))], &[]).await;

        // « Aller au nouveau canal » : la demande passe par un serveur de l'ancien.
        Mock::given(method("POST"))
            .and(path(format!("/_matrix/client/v3/join/{NEW}")))
            .and(query_param("via", "localhost"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "room_id": NEW })))
            .expect(1)
            .mount(server.server())
            .await;
        bench.service.join(NEW.to_owned(), Vec::new()).await.unwrap();

        sync("s2", json!({ "join": { NEW: room("projet", None) } })).await;
        let update = listed(&[(NEW, None)], &[(OLD, Some(NEW))]).await;
        let old = &update.replaced[0];
        assert_eq!((old.unread, old.unread_count, old.mentions), (false, 0, 0), "l'ancien compte encore");
        assert_eq!(client.get_room(OLD.try_into().unwrap()).unwrap().state(), RoomState::Joined, "ancien canal quitté");

        let left = state("m.room.member", &user_id(), &user_id(), "$depart", 9, json!({ "membership": "leave" }));
        sync("s3", json!({ "leave": { NEW: { "timeline": { "events": [left], "limited": false } } } })).await;
        listed(&[(OLD, Some(NEW))], &[]).await;
    }
}
