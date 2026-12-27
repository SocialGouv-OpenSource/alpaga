//! Sondages (#627) : ce que l'app montre d'un sondage de Tchap ou d'Element
//! (question, réponses, votes, clôture) et ce qu'elle envoie quand on vote ou
//! qu'on change son vote. Sur le banc d'essai de `session_tests` : faux
//! serveur Matrix, faux hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use matrix_sdk::{
    config::SyncSettings,
    ruma::event_id,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path},
        },
    },
};
use serde_json::{Value, json};

use super::{
    messages_tests::{received, segment_after},
    session_tests::{Bench, open_for, quiet_sliding_sync, user_id},
};

/// Le salon du faux serveur, déjà rejoint par l'utilisateur.
const ROOM: &str = "!salon-sondages:localhost";
/// Les deux autres membres du salon.
const OTHER: &str = "@autre:localhost";
const THIRD: &str = "@troisieme:localhost";
/// Le sondage de l'autre membre.
const POLL: &str = "$sondage";

fn member(user: &str, name: &str, id: &str) -> Value {
    json!({
        "type": "m.room.member", "state_key": user, "sender": user, "event_id": id, "origin_server_ts": 2,
        "content": { "membership": "join", "displayname": name },
    })
}

/// Vote de `sender` au sondage, au format MSC3381 de Tchap et d'Element.
fn vote(sender: &str, id: &str, ts: u64, answers: &[&str]) -> Value {
    json!({
        "type": "org.matrix.msc3381.poll.response", "sender": sender, "event_id": id, "origin_server_ts": ts,
        "content": {
            "org.matrix.msc3381.poll.response": { "answers": answers },
            "m.relates_to": { "rel_type": "m.reference", "event_id": POLL },
        },
    })
}

fn sync_response(batch: &str, state: Vec<Value>, events: Vec<Value>) -> Value {
    json!({
        "next_batch": batch,
        "rooms": { "join": { ROOM: {
            "state": { "events": state },
            "timeline": { "events": events, "limited": false, "prev_batch": "p0" },
        } } },
    })
}

async fn sync(bench: &Bench, server: &MatrixMockServer, response: Value) {
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(response))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
}

/// Une session ouverte sur le faux serveur, avec le salon synchronisé : le
/// sondage de l'autre membre (votes visibles), et le vote du troisième.
///
/// La synchronisation glissante de l'app y reçoit une réponse sans rien de
/// neuf (`quiet_sliding_sync`). Refusée, elle ferait vider le cache
/// d'événements au bout de 5 s : le sondage disparaîtrait de la conversation
/// (#1425).
async fn session_with_poll(server: &MatrixMockServer) -> Bench {
    quiet_sliding_sync(server).await;
    server.mock_versions().ok().mount().await;
    server.mock_room_state_encryption().plain().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());

    let state = vec![
        json!({
            "type": "m.room.create", "state_key": "", "sender": OTHER, "event_id": "$creation", "origin_server_ts": 1,
            "content": { "creator": OTHER, "room_version": "10" },
        }),
        member(OTHER, "Autre Membre", "$arrivee-autre"),
        member(THIRD, "Troisième Membre", "$arrivee-troisieme"),
        member(&user_id(), "Moi Même", "$arrivee-moi"),
    ];
    let poll = json!({
        "type": "org.matrix.msc3381.poll.start", "sender": OTHER, "event_id": POLL, "origin_server_ts": 4,
        "content": {
            "org.matrix.msc3381.poll.start": {
                "question": { "org.matrix.msc1767.text": "Date du séminaire ?" },
                "kind": "org.matrix.msc3381.poll.disclosed",
                "max_selections": 1,
                "answers": [
                    { "id": "jeudi", "org.matrix.msc1767.text": "Jeudi" },
                    { "id": "vendredi", "org.matrix.msc1767.text": "Vendredi" },
                ],
            },
            "org.matrix.msc1767.text": "Date du séminaire ?\n1. Jeudi\n2. Vendredi",
        },
    });
    sync(&bench, server, sync_response("s1", state, vec![poll, vote(THIRD, "$vote-troisieme", 5, &["vendredi"])]))
        .await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    bench
}

/// Le sondage tel que la dernière timeline envoyée à la page le montre, une
/// fois qu'il est celui attendu.
async fn poll_shown(bench: &Bench, expected: Value) {
    bench
        .until_emitted(|| {
            let shown = bench
                .emitted("timeline")
                .into_iter()
                .rev()
                .find(|update| update["roomId"] == ROOM && update["threadRoot"].is_null())
                .and_then(|update| {
                    let items = update["items"].as_array()?.clone();
                    items.into_iter().find(|message| message["eventId"] == POLL)
                });
            match shown {
                Some(message) if message["kind"] == "poll" && message["poll"] == expected => Ok(()),
                other => Err(format!("sondage montré : {other:?}\nattendu : {expected}")),
            }
        })
        .await;
}

fn answers(jeudi: (usize, bool), vendredi: (usize, bool)) -> Value {
    json!([
        { "id": "jeudi", "text": "Jeudi", "votes": jeudi.0, "mine": jeudi.1 },
        { "id": "vendredi", "text": "Vendredi", "votes": vendredi.0, "mine": vendredi.1 },
    ])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sondage_montre_puis_vote_et_change_de_vote() {
    let server = mock_server().await;
    // Chaque vote reçoit son propre identifiant, comme sur un vrai serveur.
    server.mock_room_send().ok(event_id!("$mon-vote")).mock_once().mount().await;
    server.mock_room_send().ok(event_id!("$nouveau-vote")).mount().await;
    let bench = session_with_poll(&server).await;
    let poll = |answers: Value, voters: usize| {
        json!({
            "question": "Date du séminaire ?", "disclosed": true, "maxSelections": 1,
            "answers": answers, "voters": voters, "ended": false,
        })
    };
    poll_shown(&bench, poll(answers((0, false), (1, false)), 1)).await;

    // Le vote part au format de Tchap, en référence au sondage.
    bench.service.clone().poll_vote(ROOM.into(), None, POLL.into(), vec!["jeudi".into()]).await.unwrap();
    let sent = received(&server, "/send/org.matrix.msc3381.poll.response/", 1).await;
    assert_eq!(segment_after(&sent[0].0, "rooms"), ROOM);
    let expected = json!({
        "org.matrix.msc3381.poll.response": { "answers": ["jeudi"] },
        "m.relates_to": { "rel_type": "m.reference", "event_id": POLL },
    });
    assert_eq!(sent[0].1, expected);
    sync(&bench, &server, sync_response("s2", vec![], vec![vote(&user_id(), "$mon-vote", 6, &["jeudi"])])).await;
    poll_shown(&bench, poll(answers((1, true), (1, false)), 2)).await;

    // Changer d'avis : le dernier vote remplace le précédent.
    bench.service.clone().poll_vote(ROOM.into(), None, POLL.into(), vec!["vendredi".into()]).await.unwrap();
    assert_eq!(received(&server, "/send/org.matrix.msc3381.poll.response/", 2).await.len(), 2);
    sync(&bench, &server, sync_response("s3", vec![], vec![vote(&user_id(), "$nouveau-vote", 7, &["vendredi"])])).await;
    poll_shown(&bench, poll(answers((0, false), (2, true)), 2)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sondage_clos() {
    let server = mock_server().await;
    let bench = session_with_poll(&server).await;
    let end = json!({
        "type": "org.matrix.msc3381.poll.end", "sender": OTHER, "event_id": "$cloture", "origin_server_ts": 8,
        "content": {
            "org.matrix.msc3381.poll.end": {},
            "org.matrix.msc1767.text": "Le sondage est terminé.",
            "m.relates_to": { "rel_type": "m.reference", "event_id": POLL },
        },
    });
    sync(&bench, &server, sync_response("s2", vec![], vec![end])).await;
    let expected = json!({
        "question": "Date du séminaire ?", "disclosed": true, "maxSelections": 1,
        "answers": answers((0, false), (1, false)), "voters": 1, "ended": true,
    });
    poll_shown(&bench, expected).await;
}

/// Créer un sondage (#637) : au format de Tchap, avec un texte de repli qui
/// liste les réponses ; les réponses vides sont écartées.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sondage_cree_au_format_de_tchap() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$nouveau-sondage")).mount().await;
    let bench = session_with_poll(&server).await;

    let answers = vec!["Jeudi".to_owned(), "  ".to_owned(), "Vendredi".to_owned()];
    bench.service.clone().poll_create(ROOM.into(), " Date du pot ? ".into(), answers, false, 5).await.unwrap();
    let sent = received(&server, "/send/org.matrix.msc3381.poll.start/", 1).await;
    assert_eq!(segment_after(&sent[0].0, "rooms"), ROOM);
    let expected = json!({
        "org.matrix.msc3381.poll.start": {
            "question": { "org.matrix.msc1767.text": "Date du pot ?" },
            "kind": "org.matrix.msc3381.poll.undisclosed",
            "max_selections": 2,
            "answers": [
                { "id": "reponse-1", "org.matrix.msc1767.text": "Jeudi" },
                { "id": "reponse-2", "org.matrix.msc1767.text": "Vendredi" },
            ],
        },
        "org.matrix.msc1767.text": "Date du pot ?\n1. Jeudi\n2. Vendredi",
    });
    assert_eq!(sent[0].1, expected);

    // Une seule réponse : refusé avant tout envoi.
    let refused = bench.service.clone().poll_create(ROOM.into(), "Seul ?".into(), vec!["Oui".into()], true, 1).await;
    assert!(refused.is_err());
}

/// Clore son sondage (#637) : un événement de fin, en référence au sondage.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sondage_clos_par_son_auteur() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$fin")).mount().await;
    let bench = session_with_poll(&server).await;

    bench.service.clone().poll_end(ROOM.into(), None, POLL.into()).await.unwrap();
    let sent = received(&server, "/send/org.matrix.msc3381.poll.end/", 1).await;
    let end = &sent[0].1;
    assert_eq!(end["m.relates_to"], json!({ "rel_type": "m.reference", "event_id": POLL }), "{end}");
    assert!(end.get("org.matrix.msc3381.poll.end").is_some(), "{end}");
}
