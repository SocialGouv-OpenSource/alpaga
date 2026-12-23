//! Signaler un message à la modération du serveur (#784), comme « Signaler
//! le contenu » dans Tchap et Element.
//!
//! Le signalement part par l'API de Matrix
//! (`POST /rooms/{salon}/report/{message}`) : les administrateurs du serveur
//! Tchap du compte le reçoivent, avec le motif. Dans un canal chiffré, ils ne
//! peuvent pas lire le message : le motif est tout ce qu'ils ont.

use anyhow::{Context, Result};
use matrix_sdk::ruma::{EventId, RoomId};

use super::MatrixService;

/// Longueur maximale du motif, celle que Synapse accepte.
const REASON_MAX_CHARS: usize = 1000;

/// Le motif tel qu'il part : sans blancs autour, coupé à la limite du serveur.
/// Vide, il ne part pas.
fn clean_reason(reason: &str) -> Option<String> {
    let reason: String = reason.trim().chars().take(REASON_MAX_CHARS).collect();
    (!reason.is_empty()).then_some(reason)
}

impl MatrixService {
    /// Signale un message d'un salon rejoint à la modération du serveur.
    pub async fn report_message(&self, room_id: String, event_id: String, reason: String) -> Result<()> {
        let client = self.client().await?;
        let room = RoomId::parse(&room_id).ok().and_then(|id| client.get_room(&id)).context("canal inconnu")?;
        let event_id = EventId::parse(&event_id).context("message inconnu")?;
        room.report_content(event_id, clean_reason(&reason)).await.context("Tchap a refusé le signalement")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::matrix::session_tests::mock_server;
    use matrix_sdk::test_utils::mocks::MatrixMockServer;
    use serde_json::{Value, json};

    use super::{
        super::{
            rooms_tests::{channel, joined, open_session, rooms_when, state, sync},
            session_tests::user_id,
        },
        clean_reason,
    };

    const ROOM: &str = "!canal:localhost";
    const OTHER: &str = "@autre:localhost";
    const MESSAGE: &str = "$message";

    /// Les signalements reçus par le faux serveur : le message visé et le contenu envoyé.
    async fn reports(server: &MatrixMockServer) -> Vec<(String, Value)> {
        server
            .server()
            .received_requests()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|request| request.method.as_str() == "POST")
            .filter_map(|request| {
                let path = request.url.path().replace("%24", "$");
                let (_, event) = path.split_once("/report/")?;
                Some((event.to_owned(), serde_json::from_slice(&request.body).unwrap_or(Value::Null)))
            })
            .collect()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_message_se_signale_a_la_moderation_avec_ou_sans_motif() {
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
        server.mock_report_room_event().ok().mount().await;

        bench.service.report_message(ROOM.into(), MESSAGE.into(), "  Hameçonnage \n".into()).await.unwrap();
        bench.service.report_message(ROOM.into(), MESSAGE.into(), "   ".into()).await.unwrap();
        let sent = reports(&server).await;
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert_eq!(sent[0], (MESSAGE.to_owned(), json!({ "reason": "Hameçonnage" })));
        // Sans motif : le champ ne part pas.
        assert_eq!(sent[1].0, MESSAGE);
        assert!(sent[1].1.get("reason").is_none(), "{:?}", sent[1].1);

        // Canal inconnu, message mal formé : rien ne part.
        assert!(
            bench.service.report_message("!ailleurs:localhost".into(), MESSAGE.into(), String::new()).await.is_err()
        );
        assert!(bench.service.report_message(ROOM.into(), "pas un message".into(), String::new()).await.is_err());
        assert_eq!(reports(&server).await.len(), 2);
    }

    #[test]
    fn le_motif_est_nettoye_et_coupe_a_la_limite_du_serveur() {
        assert_eq!(clean_reason("  Hameçonnage \n"), Some("Hameçonnage".to_owned()));
        assert_eq!(clean_reason(" \n "), None);
        assert_eq!(clean_reason(&"é".repeat(1200)).map(|r| r.chars().count()), Some(1000));
    }
}
