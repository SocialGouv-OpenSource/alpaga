//! Masquer une conversation privée de la liste (#1825) : le choix part dans les
//! données du compte, et la conversation revient au message suivant, même lu ou
//! envoyé ailleurs. Sur le banc d'essai de `session_tests` : faux serveur
//! Matrix, faux hôte, sans réseau.

use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path_regex},
    },
};
use serde_json::{Value, json};

use super::{
    hidden::HIDDEN_EVENT,
    messages_tests::received,
    rooms_tests::{channel, joined, open_session, rooms_when, state, sync},
    session_tests::{Bench, mock_server, user_id},
};

const DIRECT: &str = "!direct:localhost";
const TEAM: &str = "!canal:localhost";
const OTHER: &str = "@autre:localhost";

/// Un message dans la conversation, non lu si `unread`.
fn message(batch: &str, id: &str, sender: &str, ts: u64, unread: bool) -> Value {
    json!({
        "next_batch": batch,
        "rooms": { "join": { DIRECT: {
            "timeline": {
                "events": [{
                    "type": "m.room.message", "sender": sender, "event_id": id, "origin_server_ts": ts,
                    "content": { "msgtype": "m.text", "body": "Bonjour" },
                }],
                "limited": false,
                "prev_batch": format!("p-{batch}"),
            },
            "unread_notifications": { "notification_count": u64::from(unread), "highlight_count": 0 },
        } } },
    })
}

/// La donnée du compte, telle qu'un autre appareil l'a écrite.
fn hidden_until(batch: &str, content: Value) -> Value {
    json!({
        "next_batch": batch,
        "rooms": { "join": { DIRECT: {
            "account_data": { "events": [{ "type": HIDDEN_EVENT, "content": content }] },
        } } },
    })
}

/// Une conversation privée, dont le dernier message, le nôtre, date de 20, et un canal.
async fn open(server: &MatrixMockServer) -> Bench {
    let bench = open_session(server).await;
    let me = user_id();
    let room = |id: &str| {
        joined(
            vec![
                state(
                    "m.room.create",
                    "",
                    OTHER,
                    &format!("$creation-{id}"),
                    1,
                    json!({ "creator": OTHER, "room_version": "10" }),
                ),
                state("m.room.member", OTHER, OTHER, &format!("$autre-{id}"), 2, json!({ "membership": "join" })),
                state("m.room.member", &me, &me, &format!("$moi-{id}"), 3, json!({ "membership": "join" })),
            ],
            vec![],
        )
    };
    let first = json!({
        "next_batch": "s1",
        "account_data": { "events": [{ "type": "m.direct", "content": { OTHER: [DIRECT] } }] },
        "rooms": { "join": { DIRECT: room(DIRECT), TEAM: room(TEAM) } },
    });
    sync(&bench, server, first).await;
    sync(&bench, server, message("s2", "$ancien", &me, 20, false)).await;
    rooms_when(&bench, "conversation attendue", |rooms| {
        channel(rooms, DIRECT).is_some_and(|room| room["kind"] == "dm" && room["hidden"] == json!(false))
    })
    .await;
    bench
}

async fn until_hidden(bench: &Bench, hidden: bool, what: &str) {
    rooms_when(bench, what, |rooms| channel(rooms, DIRECT).is_some_and(|room| room["hidden"] == json!(hidden))).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn masquee_ailleurs_elle_revient_au_message_suivant_meme_deja_lu() {
    let server = mock_server().await;
    let bench = open(&server).await;
    sync(&bench, &server, hidden_until("s3", json!({ "until": 20 }))).await;
    until_hidden(&bench, true, "conversation masquée").await;
    // Écrit depuis un autre appareil : rien n'est non lu, seule sa date compte.
    sync(&bench, &server, message("s4", "$suivant", &user_id(), 30, false)).await;
    until_hidden(&bench, false, "conversation revenue").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_lue_ou_remise_dans_la_liste_elle_n_est_pas_masquee() {
    let server = mock_server().await;
    let bench = open(&server).await;
    sync(&bench, &server, hidden_until("s3", json!({ "until": 50 }))).await;
    until_hidden(&bench, true, "conversation masquée").await;
    sync(&bench, &server, hidden_until("s4", json!({}))).await;
    until_hidden(&bench, false, "conversation remise").await;
    sync(&bench, &server, hidden_until("s5", json!({ "until": 50 }))).await;
    until_hidden(&bench, true, "conversation masquée de nouveau").await;
    // Un message non lu se montre, même daté d'avant par une horloge en retard.
    sync(&bench, &server, message("s6", "$recu", OTHER, 30, true)).await;
    until_hidden(&bench, false, "message non lu").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_choix_part_dans_les_donnees_du_compte() {
    let server = mock_server().await;
    let bench = open(&server).await;
    Mock::given(method("PUT"))
        .and(path_regex(r"/rooms/[^/]+/account_data/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;
    bench.service.set_conversation_hidden(DIRECT.into(), true).await.unwrap();
    bench.service.set_conversation_hidden(DIRECT.into(), false).await.unwrap();
    let sent = received(&server, HIDDEN_EVENT, 2).await;
    assert!(sent[0].1["until"].is_u64(), "{sent:?}");
    assert_eq!(sent[1].1, json!({}));
    // Un canal ne se masque pas : il se range, ou se quitte.
    assert!(bench.service.set_conversation_hidden(TEAM.into(), true).await.is_err());
}
