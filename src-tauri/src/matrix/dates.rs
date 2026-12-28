//! Aller à une date dans un canal (#968), comme `/jumptodate` dans Element.
//!
//! Le serveur donne le premier événement d'un salon à partir d'un instant
//! (`GET /rooms/{salon}/timestamp_to_event`, MSC3030, entré dans Matrix 1.6).
//! L'interface ouvre ensuite le canal sur lui, comme « Aller au message » (#614).

use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use matrix_sdk::ruma::{
    MilliSecondsSinceUnixEpoch, RoomId, UInt,
    api::{Direction, client::room::get_event_by_timestamp::v1::Request, error::ErrorKind},
};

use super::{MatrixService, outage};

/// Au-delà, le serveur est dit sans réponse (#1611). Aller à la date demande ensuite les
/// messages autour : les deux attentes tiennent en moins d'une demi-minute.
const PATIENCE: Duration = Duration::from_secs(8);

impl MatrixService {
    /// Le premier événement du salon à partir de `ts` (ms depuis 1970), vers les plus récents.
    pub async fn event_at(&self, room_id: String, ts: u64) -> Result<String> {
        let client = self.client().await?;
        let room_id = RoomId::parse(&room_id).context("canal inconnu")?;
        let ts = MilliSecondsSinceUnixEpoch(UInt::try_from(ts).context("date invalide")?);
        let request = Request::new(room_id, ts, Direction::Forward);
        let Ok(answer) = tokio::time::timeout(PATIENCE, client.send(request)).await else {
            return Err(anyhow!(outage::NO_ANSWER));
        };
        match answer {
            Ok(response) => Ok(response.event_id.to_string()),
            Err(e) => Err(match e.client_api_error_kind() {
                Some(ErrorKind::NotFound) => anyhow!("aucun message à partir de cette date."),
                _ if outage::http_down(&e) => anyhow!(outage::NO_ANSWER),
                Some(ErrorKind::Unrecognized) => anyhow!("le serveur Tchap ne sait pas aller à une date."),
                _ => anyhow!(e).context("Tchap n'a pas trouvé cette date"),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::matrix::session_tests::mock_server;
    use matrix_sdk::test_utils::wiremock::{
        Mock, MockBuilder, ResponseTemplate,
        matchers::{method, path_regex, query_param},
    };
    use serde_json::json;
    use std::time::Duration;

    use super::super::{
        outage,
        rooms_tests::{channel, joined, open_session, rooms_when, state, sync},
        session_tests::user_id,
    };

    const ROOM: &str = "!canal:localhost";
    const OTHER: &str = "@autre:localhost";
    /// Lundi 14 décembre 2026, minuit à Paris.
    const MONDAY: u64 = 1_797_202_800_000;

    fn timestamp_to_event() -> MockBuilder {
        Mock::given(method("GET")).and(path_regex("/rooms/.*/timestamp_to_event$"))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn le_premier_message_d_un_jour_est_demande_au_serveur() {
        let server = mock_server().await;
        let bench = open_session(&server).await;
        let me = user_id();
        let events = vec![
            state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
            state("m.room.member", &me, &me, "$arrivee", 2, json!({ "membership": "join" })),
        ];
        sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: joined(events, vec![]) } } }))
            .await;
        rooms_when(&bench, "canal rejoint", |rooms| channel(rooms, ROOM).is_some()).await;

        // Vers les plus récents, à partir de l'instant donné : le premier message du jour.
        let _found = timestamp_to_event()
            .and(query_param("ts", MONDAY.to_string()))
            .and(query_param("dir", "f"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "event_id": "$lundi", "origin_server_ts": MONDAY + 30_600_000 })),
            )
            .expect(1)
            .mount_as_scoped(server.server())
            .await;
        assert_eq!(bench.service.event_at(ROOM.into(), MONDAY).await.unwrap(), "$lundi");
        drop(_found);

        // Rien après cette date : l'interface le dit tel quel.
        let _none = timestamp_to_event()
            .respond_with(
                ResponseTemplate::new(404)
                    .set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "Unable to find event" })),
            )
            .mount_as_scoped(server.server())
            .await;
        let error = bench.service.event_at(ROOM.into(), MONDAY).await.unwrap_err();
        assert_eq!(error.to_string(), "aucun message à partir de cette date.");
        drop(_none);

        // Un serveur qui ne connaît pas la requête (avant Matrix 1.6).
        let _old = timestamp_to_event()
            .respond_with(
                ResponseTemplate::new(404)
                    .set_body_json(json!({ "errcode": "M_UNRECOGNIZED", "error": "Unrecognized request" })),
            )
            .mount_as_scoped(server.server())
            .await;
        let error = bench.service.event_at(ROOM.into(), MONDAY).await.unwrap_err();
        assert_eq!(error.to_string(), "le serveur Tchap ne sait pas aller à une date.");
        drop(_old);

        // En panne (#1611) : une réponse bornée, qui n'accuse pas la date.
        let _down =
            timestamp_to_event().respond_with(ResponseTemplate::new(503)).mount_as_scoped(server.server()).await;
        let asked = bench.service.event_at(ROOM.into(), MONDAY);
        let error = tokio::time::timeout(Duration::from_secs(20), asked).await.expect("rien après 20 s").unwrap_err();
        assert_eq!(error.to_string(), outage::NO_ANSWER);
        drop(_down);

        // Canal mal formé : rien ne part.
        assert!(bench.service.event_at("pas un canal".into(), MONDAY).await.is_err());
    }
}
