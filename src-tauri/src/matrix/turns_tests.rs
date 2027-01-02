//! Les messages d'un canal partent dans l'ordre où ils ont été écrits (#1631).

use std::time::{Duration, Instant};

use anyhow::Result;
use matrix_sdk::{
    ruma::event_id,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{Mock, ResponseTemplate, matchers::path_regex},
    },
};
use serde_json::json;

use super::{
    messages_tests::{ROOM, received, session_with_room},
    opengraph::PreviewImage,
    previews::OutgoingPreview,
    session_tests::{Bench, mock_server},
};

const PAGE: &str = "https://exemple.fr/page";
const QUOTED: &str = "$pas-garde";
/// Bien plus long que l'envoi d'un message court.
const SLOW: Duration = Duration::from_millis(1500);

/// L'image d'un aperçu, sans réseau : `opengraph` refuse, avec raison, le faux serveur.
pub(super) async fn fetch_image(_url: &str) -> Result<PreviewImage> {
    Ok(PreviewImage { bytes: b"\x89PNG".to_vec(), mime: "image/png" })
}

fn preview() -> Vec<OutgoingPreview> {
    let image = Some("https://exemple.fr/image.png".to_owned());
    vec![OutgoingPreview { url: PAGE.into(), title: Some("Page".into()), description: None, image }]
}

/// Un canal ouvert, et un serveur qui prend les messages.
async fn open(server: &MatrixMockServer) -> Bench {
    server.mock_room_send().ok(event_id!("$envoi")).mount().await;
    let bench = session_with_room(server).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    bench
}

async fn sent(server: &MatrixMockServer, count: usize) -> Vec<String> {
    let sent = received(server, "/send/m.room.message/", count).await;
    sent.iter().map(|(_, body)| body["body"].as_str().unwrap_or_default().to_owned()).collect()
}

/// L'image de l'aperçu tarde à partir : les messages écrits ensuite, dans le canal comme
/// dans un fil, attendent leur tour.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn un_message_court_ne_double_pas_un_apercu() {
    let server = mock_server().await;
    let uploaded = json!({ "content_uri": "mxc://localhost/image" });
    Mock::given(path_regex("/upload$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(uploaded).set_delay(SLOW))
        .mount(server.server())
        .await;
    let bench = open(&server).await;
    let send = |thread: Option<&str>, body: &str, previews| {
        bench.service.clone().send_message(ROOM.into(), thread.map(str::to_owned), body.into(), None, previews, None)
    };

    let link = format!("Voir {PAGE}");
    let first = tokio::spawn(send(None, &link, preview()));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let second = tokio::spawn(send(None, "Et voilà", Vec::new()));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let third = tokio::spawn(send(Some("$message-d-un-autre"), "Dans le fil", Vec::new()));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let fourth = tokio::spawn(bench.service.clone().send_emote(ROOM.into(), None, "part".into(), None));

    assert_eq!(sent(&server, 4).await, [link.as_str(), "Et voilà", "Dans le fil", "part"]);
    for sending in [first, second, third, fourth] {
        sending.await.unwrap().unwrap();
    }
    let first = &received(&server, "/send/m.room.message/", 4).await[0].1;
    let image = &first["com.beeper.linkpreviews"][0]["og:image"];
    assert_eq!(image, "mxc://localhost/image", "l'aperçu part avec son image : {first}");
}

/// Le message cité tarde, puis manque, puis le serveur ne répond plus : le message suivant
/// attend, puis part, et la réponse qui ne part pas le dit.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn une_reponse_qui_tarde_ou_echoue_n_arrete_pas_la_suite() {
    let missing = json!({ "errcode": "M_NOT_FOUND", "error": "Event not found." });
    let quoted = json!({
        "type": "m.room.message", "sender": "@autre:localhost", "event_id": QUOTED, "origin_server_ts": 1,
        "room_id": ROOM, "content": { "msgtype": "m.text", "body": "Ancien" },
    });
    for (case, answer, leaves) in [
        ("lente", ResponseTemplate::new(200).set_body_json(quoted).set_delay(SLOW), true),
        ("introuvable", ResponseTemplate::new(404).set_body_json(missing).set_delay(SLOW), false),
        ("en panne", ResponseTemplate::new(503), false),
    ] {
        let server = mock_server().await;
        Mock::given(path_regex("/event/")).respond_with(answer).mount(server.server()).await;
        let bench = open(&server).await;
        let send = |body: &str, reply: Option<&str>| {
            let reply = reply.map(str::to_owned);
            bench.service.clone().send_message(ROOM.into(), None, body.into(), None, Vec::new(), reply)
        };
        let begun = Instant::now();
        let reply = tokio::spawn(send("D'accord", Some(QUOTED)));
        tokio::time::sleep(Duration::from_millis(200)).await;
        let next = tokio::spawn(send("Ensuite", None));
        let expected: &[&str] = if leaves { &["D'accord", "Ensuite"] } else { &["Ensuite"] };
        assert_eq!(sent(&server, expected.len()).await, expected, "{case}, après {:?}", begun.elapsed());
        assert_eq!(reply.await.unwrap().is_ok(), leaves, "{case}");
        next.await.unwrap().unwrap();
    }
}

/// Le compte change pendant l'attente : le message ne part pas au nom du suivant.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn un_message_en_attente_ne_change_pas_d_auteur() {
    let server = mock_server().await;
    let missing = json!({ "errcode": "M_NOT_FOUND", "error": "Event not found." });
    Mock::given(path_regex("/event/"))
        .respond_with(ResponseTemplate::new(404).set_body_json(missing).set_delay(SLOW))
        .mount(server.server())
        .await;
    let bench = open(&server).await;
    let send = |body: &str, reply: Option<&str>| {
        let reply = reply.map(str::to_owned);
        bench.service.clone().send_message(ROOM.into(), None, body.into(), None, Vec::new(), reply)
    };
    let reply = tokio::spawn(send("D'accord", Some(QUOTED)));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let waiting = tokio::spawn(send("En attente", None));
    tokio::time::sleep(Duration::from_millis(50)).await;
    bench.service.me.lock().unwrap().as_mut().unwrap().user_id = "@suivant:localhost".into();
    reply.await.unwrap().unwrap_err();
    waiting.await.unwrap().unwrap_err();
    send("Du suivant", None).await.unwrap();
    assert_eq!(sent(&server, 1).await, ["Du suivant"]);
}
