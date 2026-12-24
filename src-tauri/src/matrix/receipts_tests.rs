//! Mentions lues qui restaient affichées (#505). L'accusé de lecture du salon
//! va à un événement de la conversation principale, celui d'un fil à un
//! événement du fil, comme Synapse les range : la modification d'une réponse
//! de fil suit sa réponse. Les mentions non lues sont comptées avec la même
//! règle. Sur le banc d'essai de `session_tests` : faux serveur Matrix, faux
//! hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use std::sync::atomic::{AtomicU64, Ordering};

use matrix_sdk::test_utils::{
    mocks::{MatrixMockServer, RoomRelationsResponseTemplate},
    wiremock::{
        Mock, ResponseTemplate,
        matchers::{body_partial_json, method, path_regex},
    },
};
use serde_json::{Value, json};

use super::{
    session_tests::{Bench, user_id},
    unread_tests::{OTHER, channel, message, open_session, reply, room, rooms_when, sync, timeline_with},
};

/// Un message de l'autre membre, dans la conversation principale, qui vous
/// mentionne.
fn mention(id: &str, ts: u64) -> Value {
    let mut event = message(OTHER, id, ts, "Une question pour toi");
    event["content"]["m.mentions"] = json!({ "user_ids": [user_id()] });
    event
}

/// La modification de `target` par l'autre membre, qui vous mentionne. Comme
/// Alpaga et le SDK l'écrivent : les mentions sont aussi au premier niveau,
/// et la règle de notification des mentions s'y applique.
fn edit(id: &str, ts: u64, target: &str) -> Value {
    let mentions = json!({ "user_ids": [user_id()] });
    json!({
        "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
        "content": {
            "msgtype": "m.text", "body": "* Une question pour toi, corrigée",
            "m.mentions": mentions,
            "m.new_content": { "msgtype": "m.text", "body": "Une question pour toi, corrigée", "m.mentions": mentions },
            "m.relates_to": { "rel_type": "m.replace", "event_id": target },
        },
    })
}

/// Votre accusé de lecture sur `event`, comme Synapse le renvoie : dans la
/// conversation principale (`main`) ou dans le fil d'une racine.
fn receipt(event: &str, thread: &str) -> Value {
    json!({ "type": "m.receipt", "content": { event: { "m.read": { user_id(): { "ts": 1000, "thread_id": thread } } } } })
}

/// Le faux serveur accepte les accusés de lecture.
async fn accept_receipts(server: &MatrixMockServer) {
    Mock::given(method("POST"))
        .and(path_regex(r"/receipt/m\.read/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;
}

/// Sauf sur `event`, rattaché à un fil : il le refuse comme Synapse.
async fn refuse_main_receipt_on(server: &MatrixMockServer, event: &str) {
    Mock::given(method("POST"))
        .and(path_regex(format!(r"/receipt/m\.read/\{event}$")))
        .and(body_partial_json(json!({ "thread_id": "main" })))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "errcode": "M_INVALID_PARAM",
            "error": format!("event_id {event} is not related to thread main"),
        })))
        .with_priority(1)
        .mount(server.server())
        .await;
}

/// Accusés de lecture reçus par le faux serveur : événement et fil.
async fn receipts_sent(server: &MatrixMockServer) -> Vec<(String, String)> {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|request| request.method.as_str() == "POST" && request.url.path().contains("/receipt/m.read/"))
        .map(|request| {
            let event = request.url.path().rsplit('/').next().unwrap_or_default().to_owned();
            let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
            (event, body["thread_id"].as_str().unwrap_or_default().to_owned())
        })
        .collect()
}

/// Synchronisation suivante : de nouveaux événements, ou vos accusés.
async fn next_sync(bench: &Bench, server: &MatrixMockServer, room: &str, events: Vec<Value>, receipts: Vec<Value>) {
    static BATCH: AtomicU64 = AtomicU64::new(2);
    sync(
        bench,
        server,
        json!({
            "next_batch": format!("s{}", BATCH.fetch_add(1, Ordering::Relaxed)),
            "rooms": { "join": { room: {
                "timeline": { "events": events, "limited": false },
                "ephemeral": { "events": receipts },
            } } },
        }),
    )
    .await;
}

/// Attend que le canal ait ce nombre de mentions et ces fils non lus.
async fn counts_when(bench: &Bench, room: &str, what: &str, mentions: u64, unread_threads: &[&str]) -> Value {
    rooms_when(bench, what, |rooms| {
        channel(rooms, room)
            .is_some_and(|c| c["mentions"] == json!(mentions) && c["unreadThreads"] == json!(unread_threads))
    })
    .await
}

/// Une réponse de fil déjà lue est modifiée, et la modification vous
/// mentionne : le fil redevient non lu, et le lire efface la mention.
/// L'accusé du fil allait à la dernière réponse (#488), déjà lue : la
/// modification, placée après, gardait sa mention sans que rien ne la lise.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mention_d_une_reponse_modifiee_lue_avec_son_fil() {
    const ROOM: &str = "!fil-lu:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let mut answer = reply("$reponse", 3, "$racine");
    answer["content"]["m.mentions"] = json!({ "user_ids": [user_id()] });
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                ROOM: room(
                    vec![message(OTHER, "$racine", 2, "Racine"), answer],
                    0,
                    vec![receipt("$racine", "main"), receipt("$reponse", "$racine")],
                    vec![],
                ),
            } },
        }),
    )
    .await;
    counts_when(&bench, ROOM, "fil lu", 0, &[]).await;

    // La modification arrive : une mention, dans un fil à relire. Elle n'est
    // pas comptée une seconde fois dans la conversation principale.
    next_sync(&bench, &server, ROOM, vec![edit("$modif", 4, "$reponse")], vec![]).await;
    let rooms = counts_when(&bench, ROOM, "mention de la modification", 1, &["$racine"]).await;
    // La mention garde sa pastille, mais le canal n'est pas non lu pour un fil (#502).
    assert_eq!(channel(&rooms, ROOM).unwrap()["unread"], json!(false));

    // Le fil est lu : son accusé va à la modification, son dernier événement.
    accept_receipts(&server).await;
    server.mock_room_relations().ok(RoomRelationsResponseTemplate::default()).mount().await;
    bench.service.clone().timeline_open(ROOM.to_owned(), Some("$racine".to_owned())).await.unwrap();
    timeline_with(&bench, ROOM, Some("$racine"), 1).await;
    bench.service.clone().mark_read(ROOM.to_owned(), Some("$racine".to_owned())).await.unwrap();
    assert_eq!(receipts_sent(&server).await, vec![("$modif".to_owned(), "$racine".to_owned())]);

    // Synapse le renvoie : plus de mention, plus de fil à lire.
    next_sync(&bench, &server, ROOM, vec![], vec![receipt("$modif", "$racine")]).await;
    let rooms = counts_when(&bench, ROOM, "fil relu", 0, &[]).await;
    assert_eq!(channel(&rooms, ROOM).unwrap()["unread"], json!(false));
}

/// Une mention dans le dernier message du salon, suivie de la modification
/// d'une réponse de fil : la mention se lit avec le salon, la modification
/// avec son fil, sans compter deux fois.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mention_du_salon_et_modification_d_une_reponse_de_fil() {
    const ROOM: &str = "!salon-et-fil:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                ROOM: room(
                    vec![
                        message(OTHER, "$racine", 2, "Racine"),
                        reply("$reponse", 3, "$racine"),
                        mention("$mention", 4),
                        edit("$modif", 5, "$reponse"),
                    ],
                    0,
                    vec![receipt("$racine", "main")],
                    vec![],
                ),
            } },
        }),
    )
    .await;
    // Une mention dans la conversation principale, une dans le fil.
    counts_when(&bench, ROOM, "deux mentions", 2, &["$racine"]).await;

    // Le salon est lu : l'accusé va à la mention, le dernier événement de la
    // conversation principale. Synapse refuserait la modification, qui suit.
    accept_receipts(&server).await;
    refuse_main_receipt_on(&server, "$modif").await;
    bench.service.clone().timeline_open(ROOM.to_owned(), None).await.unwrap();
    timeline_with(&bench, ROOM, None, 2).await;
    bench.service.clone().mark_read(ROOM.to_owned(), None).await.unwrap();
    assert_eq!(receipts_sent(&server).await, vec![("$mention".to_owned(), "main".to_owned())]);
    next_sync(&bench, &server, ROOM, vec![], vec![receipt("$mention", "main")]).await;
    // Reste la mention du fil.
    let rooms = counts_when(&bench, ROOM, "salon lu", 1, &["$racine"]).await;
    assert_eq!(channel(&rooms, ROOM).unwrap()["unreadCount"], json!(0));

    // Puis le fil.
    server.mock_room_relations().ok(RoomRelationsResponseTemplate::default()).mount().await;
    bench.service.clone().timeline_open(ROOM.to_owned(), Some("$racine".to_owned())).await.unwrap();
    timeline_with(&bench, ROOM, Some("$racine"), 1).await;
    bench.service.clone().mark_read(ROOM.to_owned(), Some("$racine".to_owned())).await.unwrap();
    assert_eq!(receipts_sent(&server).await.last(), Some(&("$modif".to_owned(), "$racine".to_owned())));
    next_sync(&bench, &server, ROOM, vec![], vec![receipt("$modif", "$racine")]).await;
    let rooms = counts_when(&bench, ROOM, "tout lu", 0, &[]).await;
    assert_eq!(channel(&rooms, ROOM).unwrap()["unread"], json!(false));
}

/// Le dernier événement du salon modifie une réponse de fil que le SDK n'a
/// pas : il la prenait pour un événement de la conversation principale et lui
/// adressait l'accusé du salon, que Synapse refuse (« is not related to
/// thread main »). La mention du dernier message restait donc non lue.
async fn mention_suivie_d_une_modification_inconnue(server_knows_the_reply: bool) {
    const ROOM: &str = "!reponse-ancienne:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                ROOM: room(
                    vec![message(OTHER, "$un", 2, "Un"), mention("$mention", 3), edit("$modif", 4, "$reponse-ancienne")],
                    0,
                    vec![receipt("$un", "main")],
                    vec![],
                ),
            } },
        }),
    )
    .await;
    rooms_when(&bench, "mention non lue", |rooms| channel(rooms, ROOM).is_some_and(|c| c["mentions"] != json!(0)))
        .await;

    // La réponse visée, demandée au serveur : une réponse de fil, ou rien.
    let answer = if server_knows_the_reply {
        let mut answer = reply("$reponse-ancienne", 1, "$racine-ancienne");
        answer["room_id"] = json!(ROOM);
        ResponseTemplate::new(200).set_body_json(answer)
    } else {
        ResponseTemplate::new(404).set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "Event not found." }))
    };
    Mock::given(method("GET"))
        .and(path_regex(r"/rooms/.*/event/\$reponse-ancienne$"))
        .respond_with(answer)
        .mount(server.server())
        .await;
    accept_receipts(&server).await;
    refuse_main_receipt_on(&server, "$modif").await;

    bench.service.clone().timeline_open(ROOM.to_owned(), None).await.unwrap();
    timeline_with(&bench, ROOM, None, 2).await;
    bench.service.clone().mark_read(ROOM.to_owned(), None).await.unwrap();
    assert_eq!(receipts_sent(&server).await, vec![("$mention".to_owned(), "main".to_owned())]);

    next_sync(&bench, &server, ROOM, vec![], vec![receipt("$mention", "main")]).await;
    let rooms = counts_when(&bench, ROOM, "salon lu", 0, &[]).await;
    let read = channel(&rooms, ROOM).unwrap();
    assert_eq!((&read["unread"], &read["unreadCount"]), (&json!(false), &json!(0)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accuse_du_salon_pas_sur_la_modification_d_une_reponse_de_fil_inconnue() {
    mention_suivie_d_une_modification_inconnue(true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accuse_du_salon_pas_sur_ce_qui_vise_un_evenement_introuvable() {
    mention_suivie_d_une_modification_inconnue(false).await;
}

/// Synapse refuse l'accusé du fil sur `event` : une réponse supprimée, que la
/// suppression a détachée du fil, mais que la vue du fil croit encore là.
async fn refuse_thread_receipt_on(server: &MatrixMockServer, event: &str, root: &str) {
    Mock::given(method("POST"))
        .and(path_regex(format!(r"/receipt/m\.read/\{event}$")))
        .and(body_partial_json(json!({ "thread_id": root })))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "errcode": "M_INVALID_PARAM",
            "error": format!("event_id {event} is not related to thread {root}"),
        })))
        .with_priority(1)
        .mount(server.server())
        .await;
}

/// La dernière réponse du fil a été supprimée sans que le moteur le sache
/// encore : Synapse refuse l'accusé posé dessus, et l'accusé se pose alors sur
/// la réponse d'avant, au lieu de laisser le fil non lu (#496).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accuse_du_fil_repose_sur_la_reponse_d_avant() {
    const ROOM: &str = "!fil-supprime:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "rooms": { "join": {
                ROOM: room(
                    vec![message(OTHER, "$racine", 2, "Racine"), reply("$avant", 3, "$racine"), reply("$supprimee", 4, "$racine")],
                    0,
                    vec![receipt("$racine", "main")],
                    vec![],
                ),
            } },
        }),
    )
    .await;
    accept_receipts(&server).await;
    refuse_thread_receipt_on(&server, "$supprimee", "$racine").await;
    server.mock_room_relations().ok(RoomRelationsResponseTemplate::default()).mount().await;

    bench.service.clone().timeline_open(ROOM.to_owned(), Some("$racine".to_owned())).await.unwrap();
    timeline_with(&bench, ROOM, Some("$racine"), 2).await;
    bench.service.clone().mark_read(ROOM.to_owned(), Some("$racine".to_owned())).await.unwrap();
    assert_eq!(
        receipts_sent(&server).await,
        vec![("$supprimee".to_owned(), "$racine".to_owned()), ("$avant".to_owned(), "$racine".to_owned())]
    );
}
