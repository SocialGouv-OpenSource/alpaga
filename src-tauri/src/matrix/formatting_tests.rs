//! La mise en forme des messages reçus est lue avec des limites, dans la vraie
//! conversation : à l'arrivée, après une modification et dans une citation. Sur
//! le banc d'essai de `messages_tests`, sans réseau.

use crate::matrix::session_tests::mock_server;
use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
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
    messages_tests::{ROOM, session_with_room},
    session_tests::Bench,
};

const OTHER: &str = "@autre:localhost";

/// Le SDK et l'app prennent la copie de ruma-html, avec ses limites. Si une
/// montée de version la laisse de côté, cargo ne fait qu'un avertissement :
/// `src-tauri/ruma-html/COPIE.md` dit quoi faire.
#[test]
fn copie_de_ruma_html_prise() {
    let lock = include_str!("../../Cargo.lock").replace("\r\n", "\n");
    let found: Vec<&str> =
        lock.split("[[package]]\n").filter(|package| package.starts_with("name = \"ruma-html\"\n")).collect();
    assert_eq!(found.len(), 1, "une seule version de ruma-html attendue : {found:?}");
    // Prise par git dans ce dépôt ; laissée de côté, sa source serait crates.io.
    // `outils/copies-ruma.sh` vérifie que ce commit porte bien le dossier d'ici.
    let source = "\nsource = \"git+https://github.com/SocialGouv-OpenSource/alpaga?rev=";
    assert!(found[0].contains(source), "la copie de ruma-html n'est plus prise : {}", found[0]);
}

fn message(id: &str, body: &str, html: &str) -> Value {
    json!({
        "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": 6,
        "content": { "msgtype": "m.text", "body": body, "format": "org.matrix.custom.html", "formatted_body": html },
    })
}

/// Des messages de l'autre membre, arrivés par la synchronisation.
async fn receive(bench: &Bench, server: &MatrixMockServer, batch: &str, events: Vec<Value>) {
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": batch,
            "rooms": { "join": { ROOM: { "timeline": { "events": events, "limited": false } } } },
        })))
        .mount_as_scoped(server.server())
        .await;
    bench.service.client().await.unwrap().sync_once(SyncSettings::default()).await.unwrap();
}

/// Le message `id` tel que la page le reçoit, dès qu'il répond à `ready`.
async fn sent_to_page(bench: &Bench, moment: &str, id: &str, ready: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let last = bench.emitted("timeline").pop().unwrap_or_default();
        let items = last["items"].as_array().cloned().unwrap_or_default();
        if let Some(item) = items.into_iter().find(|item| item["eventId"] == id && ready(item)) {
            return item;
        }
        assert!(Instant::now() < deadline, "{moment} : {id} n'est pas arrivé à la page");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Un message à l'arrivée, puis le même contenu par une modification et dans
/// une citation. Rend le HTML des deux premiers et l'extrait cité.
async fn through_the_conversation(html: &str) -> (String, String, String) {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    let html_of = |item: Value| item["html"].as_str().unwrap_or_default().to_owned();

    receive(&bench, &server, "s2", vec![message("$recu", "Début", html), message("$court", "Avant", "<b>Avant</b>")])
        .await;
    let received = html_of(sent_to_page(&bench, "arrivée", "$recu", |_| true).await);

    let mut edit = message("$modification", "* Début", html);
    edit["content"]["m.new_content"] = message("", "Début", html)["content"].clone();
    edit["content"]["m.relates_to"] = json!({ "rel_type": "m.replace", "event_id": "$court" });
    let mut reply = message("$reponse", "Je confirme", "<b>Je confirme</b>");
    reply["content"]["m.relates_to"] = json!({ "m.in_reply_to": { "event_id": "$recu" } });
    receive(&bench, &server, "s3", vec![edit, reply]).await;
    let edited = html_of(sent_to_page(&bench, "modification", "$court", |item| item["html"] != "<b>Avant</b>").await);
    let quote = sent_to_page(&bench, "citation", "$reponse", |item| item["replyTo"]["state"] == "ready").await;
    (received, edited, quote["replyTo"]["excerpt"].as_str().unwrap_or_default().to_owned())
}

/// Un long message, de la taille la plus grande permise, reste entier.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn long_message_entier() {
    let line = "<p>Bonjour <b>à tous</b>, voir <a href=\"https://exemple.fr/\">le compte rendu</a></p>";
    let html = format!("{}<p>Fin</p>", line.repeat(60_000 / line.len()));
    let (received, edited, quoted) = through_the_conversation(&html).await;
    assert!(received == html, "message changé à l'arrivée : {} octets sur {}", received.len(), html.len());
    assert!(edited == html, "message changé par la modification : {} octets sur {}", edited.len(), html.len());
    assert!(quoted.starts_with("Début") || quoted.starts_with("Bonjour à tous"), "{quoted}");
}

/// Un message au-delà des limites garde son début, lisible.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn message_au_dela_des_limites() {
    let html = format!("<p>Début <b>lisible</b></p>{}<p>Fin</p>", "<br>".repeat(30_000));
    let (received, edited, quoted) = through_the_conversation(&html).await;
    for shown in [received, edited] {
        assert!(shown.starts_with("<p>Début <b>lisible</b></p><br>"), "{}", shown.get(..80).unwrap_or(&shown));
        assert!(!shown.contains("Fin") && shown.len() < html.len(), "{} octets", shown.len());
    }
    assert!(quoted.starts_with("Début"), "{quoted}");
}

/// Le texte d'une réponse arrive à la page sans sa citation de repli, mais
/// avec les lignes citées tapées en tête, que le SDK ôte de son corps.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_reponse_garde_ses_lignes_citees_tapees() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    let reply = |id: &str, body: &str| {
        json!({
            "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": 6,
            "content": { "msgtype": "m.text", "body": body, "m.relates_to": { "m.in_reply_to": { "event_id": "$cite" } } },
        })
    };
    let typed = "> <3 merci\n\nÀ tous";
    let quoted = format!("> <{OTHER}> On se voit ?\n\nOui, à 14 h");
    let emote = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": "$action", "origin_server_ts": 6,
        "content": { "msgtype": "m.emote", "body": "> * <https://exemple.gouv.fr> : lu\n\napplaudit", "m.relates_to": { "m.in_reply_to": { "event_id": "$cite" } } },
    });
    // Une citation tapée sous la forme d'un repli, que le HTML montre (sans `<mx-reply>`) : le corps reste entier.
    let shown_typed = format!("> <{OTHER}> cité à la main\n\nSuite");
    let mut html_typed = reply("$html", &shown_typed);
    html_typed["content"]["format"] = json!("org.matrix.custom.html");
    html_typed["content"]["formatted_body"] =
        json!(format!("<blockquote><p>&lt;{OTHER}&gt; cité à la main</p></blockquote><p>Suite</p>"));
    receive(&bench, &server, "s2", vec![reply("$tape", typed), reply("$repli", &quoted), emote, html_typed]).await;
    let body = |item: Value| item["body"].as_str().unwrap_or_default().to_owned();
    assert_eq!(body(sent_to_page(&bench, "tapée", "$tape", |_| true).await), typed);
    assert_eq!(body(sent_to_page(&bench, "repli", "$repli", |_| true).await), "Oui, à 14 h");
    assert_eq!(
        body(sent_to_page(&bench, "action", "$action", |_| true).await),
        "> * <https://exemple.gouv.fr> : lu\n\napplaudit"
    );
    assert_eq!(body(sent_to_page(&bench, "html", "$html", |_| true).await), shown_typed);
}
