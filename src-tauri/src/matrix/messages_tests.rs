//! Ce que l'app envoie au serveur quand on modifie ou supprime un message
//! (#81), ou qu'on en envoie un avec des mentions (#139), et ce qu'elle montre
//! quand le serveur refuse ou ne répond plus (#158, #159). Sur le banc d'essai
//! de `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
    deserialized_responses::TimelineEvent,
    ruma::{event_id, events::room::message::RoomMessageEventContent, serde::Raw},
    test_utils::{
        mocks::{MatrixMockServer, RoomContextResponseTemplate},
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path, path_regex},
        },
    },
};
use matrix_sdk_ui::timeline::EventSendState;
use serde_json::{Value, json};

use super::{
    MatrixService,
    compose::OutgoingMentions,
    session_tests::{Bench, PATIENCE, open_for, user_id},
};
use crate::model::Focus;

/// Le salon du faux serveur, déjà rejoint par l'utilisateur.
pub(super) const ROOM: &str = "!salon-essai:localhost";
/// L'autre membre du salon.
const OTHER: &str = "@autre:localhost";
/// Un message de l'utilisateur, puis un de l'autre membre.
const MINE: &str = "$message-a-moi";
const THEIRS: &str = "$message-d-un-autre";

/// Le salon tel que le serveur l'envoie à la synchronisation : création, les
/// deux membres, puis les deux messages. `mine` : le type de celui de l'utilisateur.
fn sync_response(mine: &str) -> Value {
    let me = user_id();
    let state = |kind: &str, key: &str, sender: &str, id: &str, ts: u64, content: Value| json!({ "type": kind, "state_key": key, "sender": sender, "event_id": id, "origin_server_ts": ts, "content": content });
    let message = |sender: &str, id: &str, ts: u64, msgtype: &str, body: &str| {
        json!({
            "type": "m.room.message", "sender": sender, "event_id": id, "origin_server_ts": ts,
            "content": { "msgtype": msgtype, "body": body },
        })
    };
    json!({
        "next_batch": "s1",
        "rooms": { "join": { ROOM: {
            "state": { "events": [
                state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
                state("m.room.member", OTHER, OTHER, "$arrivee-autre", 2, json!({ "membership": "join", "displayname": "Autre Membre" })),
                state("m.room.member", &me, &me, "$arrivee-moi", 3, json!({ "membership": "join" })),
            ] },
            "timeline": {
                "events": [message(&me, MINE, 4, mine, "Bonjour"), message(OTHER, THEIRS, 5, "m.text", "Salut")],
                "limited": false,
                "prev_batch": "p0",
            },
        } } },
    })
}

/// Une session ouverte sur le faux serveur, avec le salon synchronisé et
/// affiché comme à l'écran : ses deux messages sont dans la timeline.
///
/// La synchronisation glissante de l'app y reçoit la réponse sans rien de
/// neuf du banc (`mock_server()`) : refusée, elle ferait vider le cache
/// d'événements au bout de 5 s : sur une machine lente, avant que la timeline
/// montre les messages, qui ne reviendraient plus (#1298).
pub(super) async fn session_with_room(server: &MatrixMockServer) -> Bench {
    session_with_mine(server, "m.text").await
}

/// La même, où le message de l'utilisateur est du type `mine`.
async fn session_with_mine(server: &MatrixMockServer, mine: &str) -> Bench {
    server.mock_versions().ok().mount().await;
    // Salon non chiffré : la file d'envoi le vérifie auprès du serveur.
    server.mock_room_state_encryption().plain().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());

    // Le salon arrive par une synchronisation classique, plus simple à simuler
    // que la synchronisation glissante de l'app : même base locale à l'arrivée.
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sync_response(mine)))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();

    let timeline = bench.service.timeline(ROOM, None).await.unwrap();
    let deadline = Instant::now() + PATIENCE;
    loop {
        let shown: Vec<String> =
            timeline.items().await.iter().filter_map(|item| Some(item.as_event()?.event_id()?.to_string())).collect();
        if shown == [MINE, THEIRS] {
            return bench;
        }
        assert!(Instant::now() < deadline, "messages affichés : {shown:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Requêtes `PUT` reçues par le faux serveur dont le chemin contient `part` :
/// chemin et corps. Les envois passent par la file d'envoi du salon, après la
/// réponse de la commande : on attend qu'il y en ait `count`.
pub(super) async fn received(server: &MatrixMockServer, part: &str, count: usize) -> Vec<(String, Value)> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let found: Vec<(String, Value)> = server
            .server()
            .received_requests()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|request| request.method.as_str() == "PUT" && request.url.path().contains(part))
            .map(|request| {
                (request.url.path().to_owned(), serde_json::from_slice(&request.body).unwrap_or(Value::Null))
            })
            .collect();
        if found.len() >= count {
            return found;
        }
        assert!(Instant::now() < deadline, "{} requête(s) « {part} » reçue(s), {count} attendue(s)", found.len());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Segment du chemin qui suit `name` : `/rooms/{salon}/…`, `/redact/{message}/…`.
pub(super) fn segment_after(path: &str, name: &str) -> String {
    let mut segments = path.split('/');
    segments.find(|segment| *segment == name);
    segments.next().unwrap_or_default().to_owned()
}

/// Texte affiché d'un message dans le canal ; `None` s'il est supprimé.
async fn shown(bench: &Bench, event_id: &str) -> Option<String> {
    let timeline = bench.service.timeline(ROOM, None).await.unwrap();
    let items = timeline.items().await;
    let item = items
        .iter()
        .filter_map(|item| item.as_event())
        .find(|item| item.event_id().is_some_and(|id| id.as_str() == event_id))?;
    Some(item.content().as_message()?.body().to_owned())
}

/// Refus du serveur : droits insuffisants.
fn forbidden() -> Value {
    json!({ "errcode": "M_FORBIDDEN", "error": "refusé" })
}

/// Mention de l'autre membre, comme la zone de saisie la prépare.
fn mention(plain: &str) -> OutgoingMentions {
    OutgoingMentions { plain: plain.to_owned(), user_ids: vec![OTHER.to_owned()], room: false }
}

/// Lien matrix.to de l'autre membre, en Markdown.
fn mention_link() -> String {
    format!("[Autre Membre](<https://matrix.to/#/{OTHER}>)")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn modification_d_un_message() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$modification")).mount().await;
    let bench = session_with_room(&server).await;

    // Le message d'un autre : refusé avant tout envoi.
    let refused = bench.service.clone().edit_message(ROOM.into(), None, THEIRS.into(), "Pas à moi".into(), None).await;
    assert!(refused.is_err(), "modification du message d'un autre acceptée");

    bench
        .service
        .clone()
        .edit_message(ROOM.into(), None, MINE.into(), "Bonjour à **tous**".into(), None)
        .await
        .unwrap();
    let sent = received(&server, "/send/m.room.message/", 1).await;
    assert_eq!(sent.len(), 1, "une seule modification envoyée : {sent:?}");
    let (path, edit) = &sent[0];
    assert_eq!(segment_after(path, "rooms"), ROOM);
    assert_eq!(edit["m.relates_to"], json!({ "rel_type": "m.replace", "event_id": MINE }), "{edit}");
    // Le nouveau texte, en Markdown comme à l'envoi.
    let mut new_content = serde_json::to_value(RoomMessageEventContent::text_markdown("Bonjour à **tous**")).unwrap();
    // Personne de cité, et `m.mentions` le dit aux deux niveaux (#1843).
    new_content["m.mentions"] = json!({});
    assert_eq!(edit["m.new_content"], new_content, "{edit}");
    assert_eq!(edit["m.mentions"], json!({}), "{edit}");
    // Texte de repli pour les clients qui ne gèrent pas les modifications.
    assert_eq!(edit["body"], "* Bonjour à **tous**", "{edit}");
}

/// Une action (« /me ») modifiée reste une action (#1915), aussi pour les clients qui ne gèrent
/// pas les modifications.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn modification_d_une_action() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$modification")).mount().await;
    let bench = session_with_mine(&server, "m.emote").await;

    let edit = |body: &str| bench.service.clone().edit_message(ROOM.into(), None, MINE.into(), body.into(), None);
    edit("arrive dans **5 minutes**").await.unwrap();
    edit("arrive dans 10 minutes").await.unwrap();
    let sent = received(&server, "/send/m.room.message/", 2).await;
    let mut new_content =
        serde_json::to_value(RoomMessageEventContent::emote_markdown("arrive dans **5 minutes**")).unwrap();
    new_content["m.mentions"] = json!({});
    assert_eq!(sent[0].1["m.new_content"], new_content, "{}", sent[0].1);
    // La seconde part de ce que la première a laissé à l'écran.
    for (_, edit) in &sent {
        assert_eq!(edit["m.relates_to"], json!({ "rel_type": "m.replace", "event_id": MINE }), "{edit}");
        assert_eq!(edit["m.new_content"]["msgtype"], "m.emote", "{edit}");
        assert_eq!(edit["msgtype"], "m.emote", "{edit}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn modification_qui_ajoute_une_mention() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$modification")).mount().await;
    let bench = session_with_room(&server).await;

    let markdown = format!("Bonjour {}", mention_link());
    let mentions = Some(mention("Bonjour @Autre Membre"));
    bench.service.clone().edit_message(ROOM.into(), None, MINE.into(), markdown, mentions).await.unwrap();
    let sent = received(&server, "/send/m.room.message/", 1).await;
    let edit = &sent[0].1;
    assert_eq!(edit["m.relates_to"]["event_id"], MINE, "{edit}");
    assert_eq!(edit["m.new_content"]["body"], "Bonjour @Autre Membre", "{edit}");
    assert_eq!(edit["m.new_content"]["m.mentions"], json!({ "user_ids": [OTHER] }), "{edit}");
    // La personne ajoutée par la modification est notifiée.
    assert_eq!(edit["m.mentions"], json!({ "user_ids": [OTHER] }), "{edit}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suppression_d_un_message() {
    let server = mock_server().await;
    server.mock_room_redact().ok(event_id!("$suppression")).mount().await;
    let bench = session_with_room(&server).await;

    bench.service.clone().redact_message(ROOM.into(), None, MINE.into()).await.unwrap();
    let redactions = received(&server, "/redact/", 1).await;
    let targets: Vec<(String, String)> =
        redactions.iter().map(|(path, _)| (segment_after(path, "rooms"), segment_after(path, "redact"))).collect();
    assert_eq!(targets, [(ROOM.to_owned(), MINE.to_owned())], "rédaction du message choisi, et de lui seul");
    assert_eq!(redactions[0].1, json!({}), "suppression sans motif");
    assert!(received(&server, "/send/", 0).await.is_empty(), "aucun message envoyé");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn envoi_avec_et_sans_mention() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$envoi")).mount().await;
    let bench = session_with_room(&server).await;

    bench
        .service
        .clone()
        .send_message(ROOM.into(), None, "**Réunion** à 10 h".into(), None, Vec::new(), None)
        .await
        .unwrap();
    let markdown = format!("{} tu peux relire ?", mention_link());
    let mentions = Some(mention("@Autre Membre tu peux relire ?"));
    bench.service.clone().send_message(ROOM.into(), None, markdown, mentions, Vec::new(), None).await.unwrap();
    let sent = received(&server, "/send/m.room.message/", 2).await;
    assert_eq!(sent.len(), 2, "{sent:?}");

    // Sans mention : le contenu d'avant #139, Markdown tapé en texte brut, et `m.mentions` vide.
    let mut before = serde_json::to_value(RoomMessageEventContent::text_markdown("**Réunion** à 10 h")).unwrap();
    before["m.mentions"] = json!({});
    assert_eq!(sent[0].1, before);

    // Avec une mention : « @Nom » en texte brut, le lien dans le HTML, et la
    // personne dans `m.mentions`, qui déclenche sa notification.
    let with = &sent[1].1;
    assert_eq!(with["body"], "@Autre Membre tu peux relire ?", "{with}");
    assert_eq!(with["format"], "org.matrix.custom.html", "{with}");
    let link = format!(r#"<a href="https://matrix.to/#/{OTHER}">Autre Membre</a> tu peux relire ?"#);
    assert_eq!(with["formatted_body"], link, "{with}");
    assert_eq!(with["m.mentions"], json!({ "user_ids": [OTHER] }), "{with}");
}

/// Une réponse de l'autre membre à `quoted`, arrivée par la synchronisation.
async fn receive_reply(bench: &Bench, server: &MatrixMockServer, id: &str, quoted: &str) {
    let reply = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": 6,
        "content": { "msgtype": "m.text", "body": "Je confirme",
                     "m.relates_to": { "m.in_reply_to": { "event_id": quoted } } },
    });
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": format!("apres-{id}"),
            "rooms": { "join": { ROOM: { "timeline": { "events": [reply], "limited": false } } } },
        })))
        .mount_as_scoped(server.server())
        .await;
    bench.service.client().await.unwrap().sync_once(SyncSettings::default()).await.unwrap();
}

/// Attend que le dernier envoi à la page donne la citation de `id` dans l'état
/// `state`. Un état gardé sans fin est le défaut cherché, et le moteur abandonne la
/// citation de lui-même au bout de `QUOTE_PATIENCE` : l'attente finit bien avant.
async fn quote_when(bench: &Bench, moment: &str, id: &str, state: &str) -> Value {
    let deadline = Instant::now() + super::QUOTE_PATIENCE / 3;
    loop {
        let last = bench.emitted("timeline").pop().unwrap_or_default();
        let items = last["items"].as_array().cloned().unwrap_or_default();
        let quote = items.iter().find(|item| item["eventId"] == id).map(|item| item["replyTo"].clone());
        if let Some(quote) = &quote
            && quote["state"] == state
        {
            return quote.clone();
        }
        assert!(Instant::now() < deadline, "{moment} : citation de {id}, {state} attendu, reçu {quote:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Une citation se retrouve quand le canal est reconstruit (#1093) : retour dans un
/// canal quitté des yeux, ou saut à une date puis retour au direct. Elle restait sur « Recherche du message cité… »
/// pour toute la session. Introuvable, elle le dit, sans être redemandée à
/// chaque envoi de la liste.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_citation_revient_apres_un_saut_dans_le_canal() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let event = |id: &str| path_regex(format!(r"/rooms/.*/event/(%24|\$){id}$"));
    let old = |id: &str, content: Value| {
        json!({ "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": 1, "room_id": ROOM,
                "content": content })
    };
    let found = old("$cite", json!({ "msgtype": "m.text", "body": "Réunion lundi ?" }));
    Mock::given(method("GET"))
        .and(event("cite"))
        .respond_with(ResponseTemplate::new(200).set_body_json(found))
        .mount(server.server())
        .await;
    // Une réaction ne se cite pas : le SDK laisse alors la recherche « en cours ».
    let reaction = json!({
        "type": "m.reaction", "sender": OTHER, "event_id": "$reaction", "origin_server_ts": 1, "room_id": ROOM,
        "content": { "m.relates_to": { "rel_type": "m.annotation", "event_id": "$ailleurs", "key": "👍" } },
    });
    Mock::given(method("GET"))
        .and(event("reaction"))
        .respond_with(ResponseTemplate::new(200).set_body_json(reaction))
        .mount(server.server())
        .await;
    let asked = async |id: &str| {
        let requests = server.server().received_requests().await.unwrap_or_default();
        requests
            .iter()
            .filter(|request| {
                request.url.path().ends_with(&format!("/event/${id}"))
                    || request.url.path().ends_with(&format!("/event/%24{id}"))
            })
            .count()
    };

    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    receive_reply(&bench, &server, "$reponse", "$cite").await;
    assert_eq!(quote_when(&bench, "première ouverture", "$reponse", "ready").await["excerpt"], "Réunion lundi ?");

    // Quitter le canal, puis y revenir : le cas de tous les jours.
    bench.service.timeline_close(ROOM.into(), None).await;
    let before = bench.emitted("timeline").len();
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    // Le dernier envoi d'avant montrait déjà la citation : seuls comptent les suivants.
    bench
        .until_emitted(|| match bench.emitted("timeline").len() {
            sent if sent > before => Ok(()),
            _ => Err("rien d'envoyé au retour dans le canal".to_owned()),
        })
        .await;
    let quote = quote_when(&bench, "retour dans le canal", "$reponse", "ready").await;
    assert_eq!(quote["excerpt"], "Réunion lundi ?");

    // Le saut, puis le retour : la timeline est reconstruite deux fois.
    let context =
        RoomContextResponseTemplate::new(old_message("$ancien", 2, "Le compte rendu")).start("debut").end("fin");
    server.mock_room_event_context().ok(context).mount().await;
    bench.service.clone().timeline_focus(ROOM.into(), "$ancien".into()).await.unwrap();
    wait_for_ids(&bench, &["$ancien"]).await;
    bench.service.timeline_close(ROOM.into(), None).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    assert_eq!(quote_when(&bench, "retour au direct", "$reponse", "ready").await["excerpt"], "Réunion lundi ?");

    // Un message effacé du serveur, puis une réaction : « Message introuvable ».
    receive_reply(&bench, &server, "$sans-cite", "$perdu").await;
    quote_when(&bench, "message effacé du serveur", "$sans-cite", "missing").await;
    receive_reply(&bench, &server, "$cite-reaction", "$reaction").await;
    quote_when(&bench, "réaction citée", "$cite-reaction", "missing").await;
    let before = (asked("perdu").await, asked("reaction").await);
    // D'autres messages arrivent : rien n'est redemandé.
    receive_reply(&bench, &server, "$encore", MINE).await;
    quote_when(&bench, "message suivant", "$encore", "ready").await;
    quote_when(&bench, "message suivant", "$cite-reaction", "missing").await;
    assert_eq!((asked("perdu").await, asked("reaction").await), before);
}

/// Répondre en citant (#603) : la réponse porte `m.in_reply_to`, comme dans
/// Tchap, et l'auteur cité est mentionné, donc prévenu.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reponse_citee() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$reponse")).mount().await;
    let bench = session_with_room(&server).await;

    bench
        .service
        .clone()
        .send_message(ROOM.into(), None, "D'accord".into(), None, Vec::new(), Some(THEIRS.into()))
        .await
        .unwrap();
    let sent = received(&server, "/send/m.room.message/", 1).await;
    let reply = &sent[0].1;
    assert_eq!(reply["m.relates_to"], json!({ "m.in_reply_to": { "event_id": THEIRS } }), "{reply}");
    assert_eq!(reply["m.mentions"], json!({ "user_ids": [OTHER] }), "{reply}");
    assert_eq!(reply["body"], "D'accord", "{reply}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suppression_refusee_par_le_serveur() {
    let server = mock_server().await;
    server.mock_room_redact().respond_with_code_and_json(403, forbidden()).mount().await;
    let bench = session_with_room(&server).await;

    let answer = bench.service.clone().redact_message(ROOM.into(), None, MINE.into()).await;
    assert!(answer.is_err(), "suppression refusée annoncée comme faite");
    assert_eq!(shown(&bench, MINE).await.as_deref(), Some("Bonjour"), "le message reste affiché");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn modification_refusee_par_le_serveur() {
    let server = mock_server().await;
    server.mock_room_send().respond_with_code_and_json(403, forbidden()).mount().await;
    let bench = session_with_room(&server).await;

    let answer = bench.service.clone().edit_message(ROOM.into(), None, MINE.into(), "Corrigé".into(), None).await;
    assert!(answer.is_err(), "modification refusée annoncée comme faite");
    assert_eq!(shown(&bench, MINE).await.as_deref(), Some("Bonjour"), "le texte d'origine reste affiché");
}

/// Transférer un message (#616) : son contenu repart tel quel, sans relation
/// ni mention, donc sans prévenir à nouveau personne.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn transfert_d_un_message() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$transfert")).mount().await;
    let bench = session_with_room(&server).await;

    bench.service.clone().forward_message(ROOM.into(), None, THEIRS.into(), ROOM.into()).await.unwrap();
    let sent = received(&server, "/send/m.room.message/", 1).await;
    let forwarded = &sent[0].1;
    assert_eq!(forwarded["body"], "Salut", "{forwarded}");
    assert_eq!(forwarded["msgtype"], "m.text", "{forwarded}");
    assert!(forwarded.get("m.relates_to").is_none(), "{forwarded}");
    assert_eq!(forwarded["m.mentions"], json!({}), "{forwarded}");
}

/// « @room » que personne n'a choisi comme mention (#1843) : dans du code, dans une action, ou tapé
/// dans la réponse d'une bannière, qui passe aussi par `send_message` sans mention. `m.mentions`
/// part vide : sans lui, les anciennes règles de notification préviendraient tout le canal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn room_non_choisi_ne_previent_personne() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$envoi")).mount().await;
    let bench = session_with_room(&server).await;

    let message =
        |body: &str| bench.service.clone().send_message(ROOM.into(), None, body.into(), None, Vec::new(), None);
    message("Tapez `@room` pour prévenir tout le canal").await.unwrap();
    message("@room je suis en retard").await.unwrap();
    bench.service.clone().send_emote(ROOM.into(), None, "explique `@room`".into(), None).await.unwrap();

    let sent = received(&server, "/send/m.room.message/", 3).await;
    assert_eq!(sent.len(), 3, "{sent:?}");
    for (_, content) in &sent {
        assert_eq!(content["m.mentions"], json!({}), "{content}");
    }
    assert_eq!(sent[2].1["msgtype"], "m.emote", "{}", sent[2].1);
}

/// Un signet ou une visio épinglés (#1843) : leur titre est du texte, même quand il contient « @room ».
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn titre_d_un_lien_epingle_ne_previent_personne() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$lien")).mount().await;
    let bench = session_with_room(&server).await;

    for title in [Some("Règles de @room".to_owned()), None] {
        // Seul l'envoi compte ici : ce serveur ne répond pas à l'épinglage qui le suit.
        let _ = bench.service.pin_link(ROOM.into(), "https://exemple.fr/regles".into(), title, None).await;
    }
    let sent = received(&server, "/send/m.room.message/", 2).await;
    let bodies: Vec<&Value> = sent.iter().map(|(_, content)| &content["body"]).collect();
    assert_eq!(bodies, ["Règles de @room : https://exemple.fr/regles", "https://exemple.fr/regles"]);
    for (_, content) in &sent {
        assert_eq!(content["m.mentions"], json!({}), "{content}");
    }
}

/// Refusé après coup (#1919) : le canal a pu être quitté, son fil ne dit plus rien. Le bandeau
/// nomme le canal, une fois. Une réaction refusée a le sien (`unsent_tests`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn message_refuse_apres_coup() {
    let server = mock_server().await;
    server.mock_room_send().respond_with_code_and_json(403, forbidden()).mount().await;
    let bench = session_with_room(&server).await;

    let send = |body: &str| bench.service.clone().send_message(ROOM.into(), None, body.into(), None, Vec::new(), None);
    send("Bonjour").await.unwrap();
    bench.service.timeline_close(ROOM.into(), None).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    while bench.emitted("notice").is_empty() {
        assert!(Instant::now() < deadline, "le refus n'est jamais dit");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Rouvrir le canal montre l'échec sans le redire.
    bench.service.timeline(ROOM, None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let said = bench.emitted("notice");
    assert_eq!(said, [json!("Message non envoyé dans «\u{a0}Autre Membre\u{a0}»\u{a0}: le serveur l’a refusé.")]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn envoi_apres_une_coupure() {
    let server = mock_server().await;
    // Coupure : le serveur répond 503 aux trois essais du premier message.
    let unavailable = json!({ "errcode": "M_UNKNOWN", "error": "indisponible" });
    server.mock_room_send().respond_with_code_and_json(503, unavailable).up_to_n_times(3).mount().await;
    server.mock_room_send().ok(event_id!("$envoi")).mount().await;
    let bench = session_with_room(&server).await;

    bench
        .service
        .clone()
        .send_message(ROOM.into(), None, "Pendant la coupure".into(), None, Vec::new(), None)
        .await
        .unwrap();
    let timeline = bench.service.timeline(ROOM, None).await.unwrap();
    let deadline = Instant::now() + PATIENCE;
    loop {
        let items = timeline.items().await;
        let failed = items
            .iter()
            .filter_map(|item| item.as_event())
            .any(|item| matches!(item.send_state(), Some(EventSendState::SendingFailed { .. })));
        if failed {
            break;
        }
        assert!(Instant::now() < deadline, "premier message jamais en échec");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Le serveur répond de nouveau : le message suivant doit partir.
    bench
        .service
        .clone()
        .send_message(ROOM.into(), None, "Après la coupure".into(), None, Vec::new(), None)
        .await
        .unwrap();
    let deadline = Instant::now() + PATIENCE;
    loop {
        let sent = received(&server, "/send/m.room.message/", 0).await;
        if sent.iter().any(|(_, body)| body["body"] == "Après la coupure") {
            break;
        }
        assert!(Instant::now() < deadline, "message jamais parti après la coupure ({} envois reçus)", sent.len());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Un ancien message, hors de la synchronisation, tel que le serveur le donne
/// avec son contexte (#614).
fn old_message(id: &str, ts: u64, body: &str) -> TimelineEvent {
    let json = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
        "room_id": ROOM, "content": { "msgtype": "m.text", "body": body },
    });
    TimelineEvent::from_plaintext(Raw::from_json(serde_json::value::to_raw_value(&json).unwrap()))
}

/// Ids des messages de la timeline du canal, attendus jusqu'à `expected`.
async fn wait_for_ids(bench: &Bench, expected: &[&str]) {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let timeline = bench.service.timeline(ROOM, None).await.unwrap();
        let shown: Vec<String> =
            timeline.items().await.iter().filter_map(|item| Some(item.as_event()?.event_id()?.to_string())).collect();
        if shown == expected {
            return;
        }
        assert!(Instant::now() < deadline, "messages affichés : {shown:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Aller au message (#614) : le canal s'ouvre centré sur un ancien message,
/// avec ce qui l'entoure, sans faire avancer la lecture ; puis il revient au
/// direct.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn canal_ouvert_sur_un_ancien_message() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let context = RoomContextResponseTemplate::new(old_message("$ancien", 2, "Le compte rendu"))
        .events_before(vec![old_message("$avant", 1, "Avant")])
        .events_after(vec![old_message("$apres", 3, "Après")])
        .start("debut")
        .end("fin");
    server.mock_room_event_context().ok(context).mount().await;

    bench.service.clone().timeline_focus(ROOM.into(), "$ancien".into()).await.unwrap();
    wait_for_ids(&bench, &["$avant", "$ancien", "$apres"]).await;
    let key = MatrixService::key(ROOM, None);
    let timeline = bench.service.timeline(ROOM, None).await.unwrap();
    assert_eq!(
        bench.service.focus_of(&key, &timeline),
        Some(Focus { event_id: "$ancien".into(), at_end: false }),
        "le message visé est dit à l'interface"
    );
    // Lire autour d'un ancien message ne lit pas le canal.
    bench.service.clone().mark_read(ROOM.into(), None).await.unwrap();
    let receipts = server.server().received_requests().await.unwrap_or_default();
    assert!(!receipts.iter().any(|request| request.url.path().contains("/receipt/")), "aucun accusé de lecture");

    // « Aller aux messages récents » : le canal revient au direct.
    bench.service.timeline_close(ROOM.into(), None).await;
    bench.service.clone().timeline_open(ROOM.into(), None).await.unwrap();
    wait_for_ids(&bench, &[MINE, THEIRS]).await;
    assert!(!bench.service.is_focused(&key), "le canal n'est plus centré");
}

/// Transférer un message n'envoie ni la citation de repli d'une réponse ni
/// son HTML (`<mx-reply>`), qui citent un autre message et son auteur, même
/// quand le SDK ne le voit pas comme une réponse (dans un fil, la réponse
/// d'Element Android) ; les lignes citées tapées d'une réponse repartent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_transfert_n_envoie_pas_la_citation_de_repli() {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$transfert")).mount().await;
    let bench = session_with_room(&server).await;
    let unseen = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": "$sans-relation", "origin_server_ts": 6,
        "content": {
            "msgtype": "m.text", "body": format!("> <{OTHER}> Le badge marche ?\n\nOui"),
            "format": "org.matrix.custom.html",
            "formatted_body": format!("<mx-reply><blockquote><a href=\"https://matrix.to/#/{ROOM}/$q\">En réponse à</a> <a href=\"https://matrix.to/#/{OTHER}\">{OTHER}</a><br>Le badge marche ?</blockquote></mx-reply>Oui"),
        },
    });
    let typed = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": "$tapee", "origin_server_ts": 7,
        "content": { "msgtype": "m.text", "body": "> <3 merci\n\nÀ tous", "m.relates_to": { "m.in_reply_to": { "event_id": THEIRS } } },
    });
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": "s2",
            "rooms": { "join": { ROOM: { "timeline": { "events": [unseen, typed], "limited": false } } } },
        })))
        .mount_as_scoped(server.server())
        .await;
    bench.service.client().await.unwrap().sync_once(SyncSettings::default()).await.unwrap();
    let timeline = bench.service.timeline(ROOM, None).await.unwrap();
    let deadline = Instant::now() + PATIENCE;
    while timeline
        .items()
        .await
        .iter()
        .filter_map(|item| item.as_event()?.event_id().map(|id| id.to_string()))
        .filter(|id| id == "$tapee" || id == "$sans-relation")
        .count()
        < 2
    {
        assert!(Instant::now() < deadline, "les messages ne sont pas arrivés");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    for id in ["$sans-relation", "$tapee"] {
        bench.service.clone().forward_message(ROOM.into(), None, id.into(), ROOM.into()).await.unwrap();
    }
    let sent = received(&server, "/send/m.room.message/", 2).await;
    let (first, second) = (&sent[0].1, &sent[1].1);
    assert_eq!(first["body"], "Oui", "{first}");
    assert!(!first.to_string().contains(OTHER) && !first.to_string().contains("mx-reply"), "{first}");
    assert_eq!(second["body"], "> <3 merci\n\nÀ tous", "{second}");
}
