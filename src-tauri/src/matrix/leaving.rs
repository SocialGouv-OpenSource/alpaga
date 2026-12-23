//! Quitter un canal ou une équipe, et refuser une invitation (#1153).
//!
//! `Room::leave` du SDK quitte aussi les anciennes versions du salon. L'agent n'a
//! demandé que celui-ci : la demande part donc d'ici, pour ce seul salon, sans
//! jamais remonter à ceux d'avant. `clippy.toml` refuse un nouvel appel à
//! `Room::leave`.
//!
//! Le SDK marquait lui-même le salon quitté dans la base locale. D'ici, on ne le
//! peut pas : on attend que la synchronisation le rapporte, le plus souvent tout
//! de suite, pour que la liste soit à jour quand la commande répond.

use std::time::Duration;

use anyhow::{Context, Result};
use matrix_sdk::{
    RoomState,
    ruma::{
        RoomId,
        api::{client::membership::leave_room, error::ErrorKind},
    },
};

use super::MatrixService;

/// Attente du départ dans la base locale. Au-delà, s'il est accepté, la liste
/// suivra à la prochaine synchronisation ; s'il est refusé, l'erreur se voit.
const PATIENCE: Duration = Duration::from_secs(5);

impl MatrixService {
    pub async fn leave(&self, room_id: String) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        let before = room.state();
        // Déjà parti, d'après la base : rien à demander.
        if matches!(before, RoomState::Left | RoomState::Banned) {
            return Ok(());
        }
        let invited = before == RoomState::Invited;
        let refused = match (room.is_space(), invited) {
            (true, true) => "impossible de refuser cette invitation",
            (true, false) => "impossible de quitter cette équipe",
            _ => "impossible de quitter ce canal",
        };
        match client.send(leave_room::v3::Request::new(room.room_id().to_owned())).await {
            Ok(_) => {
                let gone = async {
                    while room.state() == before {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                };
                if tokio::time::timeout(PATIENCE, gone).await.is_err() {
                    tracing::info!("départ accepté, pas encore rapporté par la synchronisation");
                    return Ok(());
                }
            }
            // Le serveur refuse le départ d'un salon où l'on n'est plus : exclu, ou parti
            // d'un autre appareil. On lui redemande où l'on en est, et la base se corrige.
            Err(error) if matches!(error.client_api_error_kind(), Some(ErrorKind::Forbidden)) => {
                self.ask_about(std::slice::from_ref(&room), 1, PATIENCE).await.context(refused)?;
                if room.state() == before {
                    return Err(error).context(refused);
                }
            }
            Err(error) => return Err(error).context(refused),
        }
        // Une invitation refusée est oubliée, sur le serveur et ici : elle ne revient pas.
        if invited && let Err(error) = room.forget().await {
            tracing::warn!("invitation refusée, pas oubliée : {error}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use matrix_sdk::{
        RoomState,
        test_utils::{
            mocks::MatrixMockServer,
            wiremock::{
                Mock, ResponseTemplate,
                matchers::{method, path_regex},
            },
        },
    };
    use serde_json::{Value, json};

    use crate::matrix::{
        rooms_tests::{channel, joined, open_session, rooms_when, state, sync},
        session_tests::user_id,
    };

    const OTHER: &str = "@autre:localhost";
    const FIRST: &str = "!premier:localhost";
    const SECOND: &str = "!deuxieme:localhost";
    const THIRD: &str = "!troisieme:localhost";
    const TEAM: &str = "!equipe:localhost";
    const INVITATION: &str = "!invitation:localhost";

    /// L'événement de création : le genre du salon, et l'ancienne version.
    fn created(kind: Option<&str>, old: Option<&str>) -> Value {
        let mut content = json!({ "creator": OTHER, "room_version": "10" });
        if let Some(kind) = kind {
            content["type"] = json!(kind);
        }
        if let Some(old) = old {
            content["predecessor"] = json!({ "room_id": old, "event_id": "$fin" });
        }
        content
    }

    fn room(name: &str, created: Value) -> Value {
        let me = user_id();
        joined(
            vec![
                state("m.room.create", "", OTHER, &format!("$creation-{name}"), 1, created),
                state("m.room.member", &me, &me, &format!("$arrivee-{name}"), 2, json!({ "membership": "join" })),
                state("m.room.name", "", OTHER, &format!("$nom-{name}"), 3, json!({ "name": name })),
            ],
            vec![],
        )
    }

    /// Quitter un canal ou une équipe, ou refuser une invitation, ne quitte que
    /// lui : ni l'ancienne version, ni celle d'avant (#1153). Quand la commande
    /// répond, la base locale le sait ; l'invitation refusée est oubliée.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn les_anciennes_versions_ne_sont_pas_quittees() {
        let server = MatrixMockServer::new().await;
        let bench = open_session(&server).await;
        let me = user_id();
        sync(
            &bench,
            &server,
            json!({ "next_batch": "s1", "rooms": {
                "join": {
                    FIRST: room("premier", created(None, None)),
                    SECOND: room("deuxieme", created(None, Some(FIRST))),
                    THIRD: room("troisieme", created(None, Some(SECOND))),
                    TEAM: room("equipe", created(Some("m.space"), Some(FIRST))),
                },
                "invite": { INVITATION: { "invite_state": { "events": [
                    { "type": "m.room.create", "state_key": "", "sender": OTHER, "content": created(None, Some(FIRST)) },
                    { "type": "m.room.member", "state_key": me, "sender": OTHER, "content": { "membership": "invite" } },
                ] } } },
            } }),
        )
        .await;
        Mock::given(method("POST"))
            .and(path_regex("/(leave|forget)$"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
            .mount(server.server())
            .await;
        let client = bench.service.client().await.unwrap();
        let state_of = |id: &str| client.get_room(id.try_into().unwrap()).map(|room| room.state());

        for (id, after) in [(INVITATION, None), (TEAM, Some(RoomState::Left)), (THIRD, Some(RoomState::Left))] {
            let gone = state("m.room.member", &me, &me, &format!("$depart-{id}"), 9, json!({ "membership": "leave" }));
            let rooms = json!({ "leave": { id: { "timeline": { "events": [gone], "limited": false } } } });
            let (left, ()) = tokio::join!(
                bench.service.leave(id.into()),
                sync(&bench, &server, json!({ "next_batch": format!("apres-{id}"), "rooms": rooms })),
            );
            left.unwrap();
            assert_eq!(state_of(id), after, "{id}");
        }

        // Déjà quitté : la réponse est immédiate, et rien n'est redemandé.
        bench.service.leave(THIRD.into()).await.unwrap();

        let requests = server.server().received_requests().await.unwrap();
        let asked = |what: &str| -> Vec<String> {
            let rooms = requests.iter().filter_map(|r| r.url.path().strip_suffix(what));
            rooms.map(|path| path.trim_start_matches("/_matrix/client/v3/rooms/").to_owned()).collect()
        };
        assert_eq!(asked("/leave"), [INVITATION, TEAM, THIRD]);
        assert_eq!(asked("/forget"), [INVITATION]);
        for id in [FIRST, SECOND] {
            assert_eq!(state_of(id), Some(RoomState::Joined), "{id}");
            rooms_when(&bench, id, |rooms| channel(rooms, id).is_some()).await;
        }
    }
}
