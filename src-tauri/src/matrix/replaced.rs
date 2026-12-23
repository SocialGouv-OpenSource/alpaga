//! Canaux remplacés par une nouvelle version (`m.room.tombstone`, #1139).
//!
//! L'ancien reste rejoint tant que l'agent ne le quitte pas, et Alpaga ne le
//! quitte jamais à sa place. Quand la nouvelle version est rejointe, il sort
//! seulement de la liste, et l'ouvrir mène à elle. Sinon il y reste, avec de quoi
//! y aller.
//!
//! Masquer un canal vivant serait pire qu'un doublon. Il faut donc que les deux
//! salons le disent : l'ancien désigne le nouveau, et le nouveau, dans son
//! événement de création, nomme l'ancien. Un salon peut en désigner un autre sans
//! rapport ; il ne masque alors rien.
//!
//! Il faut aussi que la suite soit dans toutes les équipes de l'ancien. Le serveur ne
//! l'y met pas en remplaçant le canal : c'est à un administrateur, ou à son client, de
//! le faire. Sans cela, le canal disparaîtrait de son équipe.
//!
//! Le filtre du SDK (`deduplicate_versions`) ne convient pas : il masque aussi
//! l'ancien quand la nouvelle version a été quittée. L'agent n'aurait plus aucun
//! des deux.

use std::collections::{HashMap, HashSet};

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

/// Le nouveau salon reconnaît-il l'ancien ?
#[derive(Clone, Copy, Debug, PartialEq)]
enum Predecessor {
    Confirmed,
    /// Il en nomme un autre, ou aucun : ce n'est pas un remplacement.
    Denied,
    /// Pas rejoint : son événement de création n'est pas connu.
    Unknown,
}

/// Suit les remplacements depuis `id` : A, remplacé par B, puis par C. `None` sans
/// remplacement, ou quand ils tournent en rond : masquer chacun au profit de
/// l'autre les ferait tous disparaître. Seule une suite de remplacements tous
/// confirmés mène à une version rejointe.
fn lead(
    id: &str,
    successor: impl Fn(&str) -> Option<(String, Predecessor)>,
    joined: impl Fn(&str) -> bool,
) -> Option<Lead> {
    let mut seen = HashSet::from([id.to_owned()]);
    let mut last = None;
    let mut last_joined = None;
    let mut confirmed = true;
    let mut next = successor(id);
    while let Some((version, predecessor)) = next {
        if predecessor == Predecessor::Denied {
            break;
        }
        confirmed &= predecessor == Predecessor::Confirmed;
        if !seen.insert(version.clone()) {
            return None;
        }
        if confirmed && joined(&version) {
            last_joined = Some(version.clone());
        }
        next = successor(&version);
        last = Some(version);
    }
    last_joined.map(Lead::Joined).or(last.map(Lead::Away))
}

/// Sort de `channels` les canaux dont la suite est dans la liste, et dans les mêmes
/// équipes, et les rend, sans non-lu. Les autres canaux remplacés y restent, avec leur suite.
pub(super) fn set_aside(client: &Client, channels: &mut Vec<Channel>) -> Vec<Channel> {
    let room = |id: &str| <&RoomId>::try_from(id).ok().and_then(|id| client.get_room(id));
    let successor = |id: &str| {
        let next = room(id)?.successor_room()?.room_id;
        let predecessor = match client.get_room(&next).and_then(|room| room.create_content()) {
            None => Predecessor::Unknown,
            Some(created) if created.predecessor.as_ref().is_some_and(|old| old.room_id == id) => {
                Predecessor::Confirmed
            }
            Some(_) => Predecessor::Denied,
        };
        Some((next.to_string(), predecessor))
    };
    // Rejointe et déjà dans la liste : masquer l'ancien avant laisserait un trou.
    let teams: HashMap<String, Vec<String>> = channels
        .iter()
        .filter(|channel| !channel.invited)
        .map(|channel| (channel.id.clone(), channel.team_ids.clone()))
        .collect();
    let joined = |id: &str| teams.contains_key(id) && room(id).is_some_and(|room| room.state() == RoomState::Joined);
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
            Some(Lead::Joined(next)) if !channel.team_ids.iter().all(|team| teams[&next].contains(team)) => {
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
        rooms_tests::{joined as joined_room, open_session, state, sync},
        session_tests::{Bench, quiet_sliding_sync, user_id},
    };
    use crate::model::RoomsUpdate;

    /// `links` : qui remplace qui ; `joined` : les versions rejointes.
    fn lead_of(id: &str, links: &[(&str, &str)], joined: &[&str]) -> Option<Lead> {
        lead_with(id, &links.iter().map(|(old, new)| (*old, *new, Predecessor::Confirmed)).collect::<Vec<_>>(), joined)
    }

    /// La même chose, en disant pour chacun si le nouveau reconnaît l'ancien.
    fn lead_with(id: &str, links: &[(&str, &str, Predecessor)], joined: &[&str]) -> Option<Lead> {
        let successor =
            |id: &str| links.iter().find(|(old, ..)| *old == id).map(|(_, new, by)| ((*new).to_owned(), *by));
        lead(id, successor, |id| joined.contains(&id))
    }

    /// Un salon qui en désigne un autre sans rapport ne masque rien, seul ou au milieu
    /// d'une chaîne.
    #[test]
    fn sans_predecesseur_reconnu_rien_n_est_masque() {
        use Predecessor::{Confirmed, Denied, Unknown};
        assert_eq!(lead_with("a", &[("a", "b", Denied)], &["a", "b"]), None);
        assert_eq!(lead_with("a", &[("a", "b", Unknown)], &["a", "b"]), Some(Lead::Away("b".into())));
        let chain = [("a", "b", Confirmed), ("b", "c", Denied)];
        assert_eq!(lead_with("a", &chain, &["a", "b", "c"]), Some(Lead::Joined("b".into())));
        assert_eq!(lead_with("b", &chain, &["a", "b", "c"]), None, "b reste");
        let chain = [("a", "b", Unknown), ("b", "c", Confirmed)];
        assert_eq!(lead_with("a", &chain, &["a", "c"]), Some(Lead::Away("c".into())));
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

    /// Un canal, avec des messages non lus : ce qu'il remplace, et ce qui le remplace.
    fn room(name: &str, old: Option<&str>, next: Option<&str>) -> Value {
        let me = user_id();
        let id = |suffix: &str| format!("${name}-{suffix}");
        let mut created = json!({ "room_version": "10" });
        if let Some(old) = old {
            created["predecessor"] = json!({ "room_id": old, "event_id": "$remplace" });
        }
        let mut events = vec![
            state("m.room.create", "", "@autre:localhost", &id("creation"), 1, created),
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

    /// Attend que la liste envoyée à l'interface soit celle-là : chaque canal et sa suite.
    async fn listed(
        bench: &Bench,
        channels: &[(&str, Option<&str>)],
        replaced: &[(&str, Option<&str>)],
    ) -> RoomsUpdate {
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
    }

    /// Un canal d'équipe reste dans la liste, avec de quoi aller à sa suite, tant que
    /// celle-ci n'est pas dans l'équipe elle aussi.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_canal_d_equipe_attend_que_sa_suite_y_soit() {
        const OLD: &str = "!ancien:localhost";
        const NEW: &str = "!nouveau:localhost";
        const TEAM: &str = "!equipe:localhost";
        let server = MatrixMockServer::new().await;
        let bench = open_session(&server).await;
        let child = |id: &str, ts: u64| {
            state("m.space.child", id, &user_id(), &format!("$enfant-{ts}"), ts, json!({ "via": ["localhost"] }))
        };
        let mut team = room("equipe", None, None);
        let events = team["state"]["events"].as_array_mut().unwrap();
        events[0]["content"]["type"] = json!("m.space");
        events.push(child(OLD, 5));
        let rooms = json!({ TEAM: team, OLD: room("projet", None, Some(NEW)), NEW: room("projet", Some(OLD), None) });
        sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": rooms } })).await;
        let update = listed(&bench, &[(OLD, Some(NEW)), (NEW, None)], &[]).await;
        let old = update.channels.iter().find(|channel| channel.id == OLD).unwrap();
        assert_eq!(old.team_ids, [TEAM], "l'ancien canal n'est pas dans l'équipe : l'essai ne prouve rien");
        assert_eq!(old.mentions, 1, "ses mentions ne comptent plus");

        let added = json!({ TEAM: { "timeline": { "events": [child(NEW, 6)], "limited": false } } });
        sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "join": added } })).await;
        listed(&bench, &[(NEW, None)], &[(OLD, Some(NEW))]).await;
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
        let listed = async |channels: &[(&str, Option<&str>)], replaced: &[(&str, Option<&str>)]| {
            listed(&bench, channels, replaced).await
        };

        sync("s1", json!({ "join": { OLD: room("projet", None, Some(NEW)) } })).await;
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

        sync("s2", json!({ "join": { NEW: room("projet", Some(OLD), None) } })).await;
        let update = listed(&[(NEW, None)], &[(OLD, Some(NEW))]).await;
        let old = &update.replaced[0];
        assert_eq!((old.unread, old.unread_count, old.mentions), (false, 0, 0), "l'ancien compte encore");
        assert_eq!(client.get_room(OLD.try_into().unwrap()).unwrap().state(), RoomState::Joined, "ancien canal quitté");

        let left = state("m.room.member", &user_id(), &user_id(), "$depart", 9, json!({ "membership": "leave" }));
        // Un salon désigne le nouveau canal, qui ne le reconnaît pas : tout reste en place.
        const FAKE: &str = "!faux:localhost";
        sync("s3", json!({ "join": { FAKE: room("faux", None, Some(NEW)) } })).await;
        listed(&[(NEW, None), (FAKE, None)], &[(OLD, Some(NEW))]).await;

        sync("s4", json!({ "leave": { NEW: { "timeline": { "events": [left], "limited": false } } } })).await;
        listed(&[(OLD, Some(NEW)), (FAKE, None)], &[]).await;
    }
}
