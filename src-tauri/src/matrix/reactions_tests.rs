//! Réactions (#224) : ce que l'app envoie au serveur quand on réagit à un
//! message puis qu'on retire sa réaction, et ce qu'elle montre des réactions
//! reçues (emoji, nombre, qui a réagi), dans un canal et dans un fil. Sur le
//! banc d'essai de `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use futures_util::StreamExt;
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
    session_tests::{Bench, PATIENCE, open_for, quiet_sliding_sync, user_id},
};

/// Le salon du faux serveur, déjà rejoint par l'utilisateur.
const ROOM: &str = "!salon-reactions:localhost";
/// Les deux autres membres du salon.
const OTHER: &str = "@autre:localhost";
const THIRD: &str = "@troisieme:localhost";
/// Un message de l'autre membre, et une réponse dans son fil.
const MESSAGE: &str = "$message";
const REPLY: &str = "$reponse-dans-le-fil";

/// Fiche d'un membre du salon. `room` : pour la liste des membres demandée au
/// serveur, où chaque événement dit son salon.
fn member(user: &str, name: &str, id: &str, room: bool) -> Value {
    let mut event = json!({
        "type": "m.room.member", "state_key": user, "sender": user, "event_id": id, "origin_server_ts": 2,
        "content": { "membership": "join", "displayname": name },
    });
    if room {
        event["room_id"] = json!(ROOM);
    }
    event
}

/// Les trois membres, l'utilisateur compris.
fn members(room: bool) -> Vec<Value> {
    vec![
        member(OTHER, "Autre Membre", "$arrivee-autre", room),
        member(THIRD, "Troisième Membre", "$arrivee-troisieme", room),
        member(&user_id(), "Moi Même", "$arrivee-moi", room),
    ]
}

/// Réaction `key` de `sender` au message `target`.
fn reaction(sender: &str, id: &str, ts: u64, target: &str, key: &str) -> Value {
    json!({
        "type": "m.reaction", "sender": sender, "event_id": id, "origin_server_ts": ts,
        "content": { "m.relates_to": { "rel_type": "m.annotation", "event_id": target, "key": key } },
    })
}

/// Réponse de synchronisation pour le salon : `state` puis `events`.
fn sync_response(batch: &str, state: Vec<Value>, events: Vec<Value>) -> Value {
    json!({
        "next_batch": batch,
        "rooms": { "join": { ROOM: {
            "state": { "events": state },
            "timeline": { "events": events, "limited": false, "prev_batch": "p0" },
        } } },
    })
}

/// Une synchronisation classique, plus simple à simuler que la synchronisation
/// glissante de l'app : même base locale à l'arrivée.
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
/// message de l'autre membre, et dans son fil la réponse du troisième.
///
/// La synchronisation glissante de l'app y reçoit une réponse sans rien de
/// neuf (`quiet_sliding_sync`). Refusée, elle ferait vider le cache
/// d'événements au bout de 5 s : les messages affichés ne reviendraient plus
/// (#1425, comme #1298).
async fn session_with_room(server: &MatrixMockServer) -> Bench {
    quiet_sliding_sync(server).await;
    server.mock_versions().ok().mount().await;
    // Salon non chiffré : la file d'envoi le vérifie auprès du serveur.
    server.mock_room_state_encryption().plain().mount().await;
    // Les noms des membres, chargés à l'ouverture du canal.
    server.mock_get_members().ok_json(json!({ "chunk": members(true) })).mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());

    let mut state = vec![json!({
        "type": "m.room.create", "state_key": "", "sender": OTHER, "event_id": "$creation", "origin_server_ts": 1,
        "content": { "creator": OTHER, "room_version": "10" },
    })];
    state.extend(members(false));
    let message = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": MESSAGE, "origin_server_ts": 4,
        "content": { "msgtype": "m.text", "body": "Point d'étape jeudi ?" },
    });
    let reply = json!({
        "type": "m.room.message", "sender": THIRD, "event_id": REPLY, "origin_server_ts": 5,
        "content": {
            "msgtype": "m.text", "body": "Oui, à 10 h",
            "m.relates_to": {
                "rel_type": "m.thread", "event_id": MESSAGE, "is_falling_back": true,
                "m.in_reply_to": { "event_id": MESSAGE },
            },
        },
    });
    sync(&bench, server, sync_response("s1", state, vec![message, reply])).await;
    bench
}

/// Réactions du message `event_id` dans la dernière timeline envoyée à la page
/// pour le canal ou l'un de ses fils, une fois qu'elles sont celles attendues.
async fn reactions_shown(bench: &Bench, thread: Option<&str>, event_id: &str, expected: Value) {
    bench
        .until_emitted(|| {
            let shown = bench
                .emitted("timeline")
                .into_iter()
                .rev()
                .find(|update| update["roomId"] == ROOM && update["threadRoot"] == json!(thread))
                .and_then(|update| {
                    let items = update["items"].as_array()?.clone();
                    items
                        .into_iter()
                        .find(|message| message["eventId"] == event_id)
                        .map(|message| message["reactions"].clone())
                });
            if shown.as_ref() == Some(&expected) {
                Ok(())
            } else {
                Err(format!("réactions montrées : {shown:?}\nattendues : {expected}"))
            }
        })
        .await;
}

/// Attend l'écho de la réaction de l'utilisateur : le SDK connaît alors son
/// identifiant, et la retirer la supprime sur le serveur.
///
/// « Envoyée » ne suffit pas (#405). Une fois la réaction partie, la file
/// d'envoi du SDK la range aussi dans son cache d'événements, comme si la
/// synchronisation l'avait rapportée. Cet écho la remet sur le message : s'il
/// arrive après le retrait, la réaction revient, et seul l'écho de sa
/// suppression par la synchronisation l'enlèverait. Une réaction venue de cet
/// écho n'a plus d'état d'envoi.
async fn reaction_echoed(bench: &Bench, thread: Option<&str>, target: &str, key: &str) {
    let timeline = bench.service.timeline(ROOM, thread).await.unwrap();
    let me = user_id();
    // Abonné avant le premier constat : tout changement qui suit le réveille.
    let (_, changes) = timeline.subscribe().await;
    tokio::pin!(changes);
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let state = timeline.items().await.iter().filter_map(|item| item.as_event()).find_map(|event| {
            if event.event_id()?.as_str() != target {
                return None;
            }
            let (_, info) = event.reactions().get(key)?.iter().find(|(user, _)| user.as_str() == me)?;
            Some(info.send_state.clone())
        });
        if matches!(state, Some(None)) {
            return;
        }
        match tokio::time::timeout_at(deadline, changes.next()).await {
            Ok(Some(_)) => {}
            Ok(None) => panic!("timeline fermée, réaction sans écho : {state:?}"),
            Err(_) => panic!("réaction sans écho au bout de {PATIENCE:?} : {state:?}"),
        }
    }
}

/// Contenu d'une réaction envoyée au serveur.
fn annotation(target: &str, key: &str) -> Value {
    json!({ "m.relates_to": { "rel_type": "m.annotation", "event_id": target, "key": key } })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reaction_envoyee_puis_retiree() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$ma-reaction")).mount().await;
    server.mock_room_redact().ok(event_id!("$retrait")).mount().await;
    let bench = session_with_room(&server).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    reactions_shown(&bench, None, MESSAGE, json!([])).await;

    bench.service.clone().toggle_reaction(ROOM.into(), None, MESSAGE.into(), "👍".into()).await.unwrap();
    // À l'écran tout de suite, avec l'utilisateur pour seule personne.
    let me = json!({ "userId": user_id(), "name": "Moi Même" });
    reactions_shown(&bench, None, MESSAGE, json!([{ "key": "👍", "count": 1, "mine": true, "senders": [me] }])).await;
    // L'écho suit la réponse du serveur : la requête est donc déjà là.
    reaction_echoed(&bench, None, MESSAGE, "👍").await;
    let sent = received(&server, "/send/m.reaction/", 1).await;
    assert_eq!(segment_after(&sent[0].0, "rooms"), ROOM);
    assert_eq!(sent[0].1, annotation(MESSAGE, "👍"));

    // Le retrait attend la réponse du serveur à la suppression.
    bench.service.clone().toggle_reaction(ROOM.into(), None, MESSAGE.into(), "👍".into()).await.unwrap();
    reactions_shown(&bench, None, MESSAGE, json!([])).await;
    let redactions = received(&server, "/redact/", 1).await;
    let targets: Vec<String> = redactions.iter().map(|(path, _)| segment_after(path, "redact")).collect();
    assert_eq!(targets, ["$ma-reaction"], "la réaction envoyée est supprimée, et elle seule");
    assert_eq!(received(&server, "/send/m.reaction/", 1).await.len(), 1, "une seule réaction envoyée");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reactions_recues_regroupees_par_emoji() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    reactions_shown(&bench, None, MESSAGE, json!([])).await;

    // Deux 👍, arrivés dans le désordre, et un 🎉 de l'utilisateur, mis depuis
    // un autre appareil.
    let events = vec![
        reaction(THIRD, "$pouce-troisieme", 11, MESSAGE, "👍"),
        reaction(OTHER, "$pouce-autre", 10, MESSAGE, "👍"),
        reaction(&user_id(), "$fete-moi", 12, MESSAGE, "🎉"),
    ];
    sync(&bench, &server, sync_response("s2", vec![], events)).await;
    let expected = json!([
        {
            "key": "👍", "count": 2, "mine": false,
            "senders": [
                { "userId": OTHER, "name": "Autre Membre" },
                { "userId": THIRD, "name": "Troisième Membre" },
            ],
        },
        { "key": "🎉", "count": 1, "mine": true, "senders": [{ "userId": user_id(), "name": "Moi Même" }] },
    ]);
    reactions_shown(&bench, None, MESSAGE, expected).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reactions_dans_un_fil() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$ma-reaction")).mount().await;
    let bench = session_with_room(&server).await;
    bench.service.clone().timeline_open(ROOM.into(), Some(MESSAGE.into())).await.unwrap();
    reactions_shown(&bench, Some(MESSAGE), REPLY, json!([])).await;

    // Reçue : la réaction ne dit pas qu'elle est dans le fil, le fil la montre.
    sync(&bench, &server, sync_response("s2", vec![], vec![reaction(OTHER, "$yeux", 10, REPLY, "👀")])).await;
    let seen =
        json!({ "key": "👀", "count": 1, "mine": false, "senders": [{ "userId": OTHER, "name": "Autre Membre" }] });
    reactions_shown(&bench, Some(MESSAGE), REPLY, json!([seen])).await;

    // Envoyée depuis le fil.
    bench.service.clone().toggle_reaction(ROOM.into(), Some(MESSAGE.into()), REPLY.into(), "👍".into()).await.unwrap();
    let mine =
        json!({ "key": "👍", "count": 1, "mine": true, "senders": [{ "userId": user_id(), "name": "Moi Même" }] });
    reactions_shown(&bench, Some(MESSAGE), REPLY, json!([seen, mine])).await;
    let sent = received(&server, "/send/m.reaction/", 1).await;
    assert_eq!(sent[0].1, annotation(REPLY, "👍"));
}
