//! Collecte de la synthèse (#1021), sur le banc d'essai de `session_tests` :
//! faux serveur Matrix, `/messages` simulé, sans réseau. Chaque page est
//! posée sur le chemin de son salon, là où le simulacre du SDK
//! (`mock_room_messages`) répond pour tous : la collecte lit plusieurs canaux
//! à la fois. Les pages se donnent du plus récent au plus ancien, chaînées
//! par leur jeton.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Mock, MockBuilder, ResponseTemplate,
        matchers::{method, path, query_param, query_param_is_missing},
    },
};
use serde_json::{Value, json};

use super::{
    super::super::{
        rooms_tests::{joined, open_session, state, sync},
        session_tests::{Bench, user_id},
    },
    *,
};

/// « Maintenant » pour la collecte (ms) : les heures des événements s'en déduisent.
const NOW: u64 = 1_800_000_000_000;
const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// Le canal courant des essais, et un second, qui le suit dans l'ordre des identifiants.
const ROOM: &str = "!atlas:localhost";
const SECOND_ROOM: &str = "!budget:localhost";
const THIRD_ROOM: &str = "!conseil:localhost";
/// Une conversation privée avec `OTHER`.
const DIRECT: &str = "!direct:localhost";
/// L'autre membre des salons : « Autre Membre ».
const OTHER: &str = "@autre:localhost";
/// Un compte dont la partie locale se reconnaît : elle ne doit jamais partir.
const STRANGER: &str = "@reconnaissable:localhost";
const TELLTALE: &str = "reconnaissable";

/// Un salon rejoint par le compte : sa création, l'arrivée du compte, puis `more`.
fn room_state(tag: &str, more: Vec<Value>) -> Value {
    let me = user_id();
    let mut events = vec![
        state(
            "m.room.create",
            "",
            OTHER,
            &format!("$creation-{tag}"),
            1,
            json!({ "creator": OTHER, "room_version": "10" }),
        ),
        state("m.room.member", &me, &me, &format!("$arrivee-{tag}"), 2, json!({ "membership": "join" })),
    ];
    events.extend(more);
    joined(events, vec![])
}

/// Le nom donné à un salon.
fn named(tag: &str, name: &str) -> Value {
    state("m.room.name", "", OTHER, &format!("$nom-{tag}"), 3, json!({ "name": name }))
}

/// La fiche de membre de `user`, avec ou sans nom affiché.
fn member(tag: &str, user: &str, displayname: Option<&str>) -> Value {
    let mut content = json!({ "membership": "join" });
    if let Some(displayname) = displayname {
        content["displayname"] = json!(displayname);
    }
    state("m.room.member", user, user, &format!("$membre-{tag}-{user}"), 4, content)
}

/// Un canal nommé, où `OTHER` s'appelle « Autre Membre ».
fn channel(tag: &str, name: &str) -> Value {
    room_state(tag, vec![named(tag, name), member(tag, OTHER, Some("Autre Membre"))])
}

/// Une session ouverte, les salons de `rooms` rejoints.
async fn session(server: &MatrixMockServer, rooms: Value) -> (Bench, Client) {
    let bench = open_session(server).await;
    sync(&bench, server, json!({ "next_batch": "s1", "rooms": { "join": rooms } })).await;
    let client = bench.service.client().await.unwrap();
    (bench, client)
}

/// Un événement `m.room.message` au contenu donné.
fn typed(sender: &str, id: &str, ts: u64, content: Value) -> Value {
    json!({ "type": "m.room.message", "sender": sender, "event_id": id, "origin_server_ts": ts, "content": content })
}

/// Un message texte.
fn text(sender: &str, id: &str, ts: u64, body: &str) -> Value {
    typed(sender, id, ts, json!({ "msgtype": "m.text", "body": body }))
}

/// La modification du message `target` par `sender`, comme Alpaga et Element l'écrivent.
fn edit(sender: &str, id: &str, ts: u64, target: &str, body: &str) -> Value {
    typed(
        sender,
        id,
        ts,
        json!({
            "msgtype": "m.text", "body": format!("* {body}"),
            "m.new_content": { "msgtype": "m.text", "body": body },
            "m.relates_to": { "rel_type": "m.replace", "event_id": target },
        }),
    )
}

/// Une réaction au message `target`.
fn reaction(id: &str, ts: u64, target: &str) -> Value {
    json!({
        "type": "m.reaction", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
        "content": { "m.relates_to": { "rel_type": "m.annotation", "event_id": target, "key": "+1" } },
    })
}

/// Le chemin de `/messages` pour ce salon.
fn messages_path(room: &str) -> String {
    format!("/_matrix/client/v3/rooms/{room}/messages")
}

/// La demande d'une page de `/messages` du salon `room`, telle que la collecte
/// la fait : en remontant, 50 événements, la première (`from` absent) ou
/// celle du jeton `from`.
fn asked(room: &str, from: Option<&str>) -> MockBuilder {
    let request = Mock::given(method("GET"))
        .and(path(messages_path(room)))
        .and(query_param("dir", "b"))
        .and(query_param("limit", "50"));
    match from {
        Some(token) => request.and(query_param("from", token)),
        None => request.and(query_param_is_missing("from")),
    }
}

/// La réponse du serveur : `events` du plus récent au plus ancien, et `end`,
/// le jeton de la page suivante.
fn chunk(room: &str, events: Vec<Value>, end: Option<&str>) -> ResponseTemplate {
    let events: Vec<Value> = events
        .into_iter()
        .map(|mut event| {
            event["room_id"] = json!(room);
            event
        })
        .collect();
    ResponseTemplate::new(200).set_body_json(json!({ "start": "debut", "end": end, "chunk": events, "state": [] }))
}

/// Pose une page de `/messages` sur le faux serveur.
async fn page(server: &MatrixMockServer, room: &str, from: Option<&str>, events: Vec<Value>, end: Option<&str>) {
    asked(room, from).respond_with(chunk(room, events, end)).mount(server.server()).await;
}

/// Pages de `/messages` demandées au faux serveur pour ce salon.
async fn pages_asked(server: &MatrixMockServer, room: &str) -> usize {
    let requests = server.server().received_requests().await.expect("le faux serveur garde ses requêtes");
    requests.iter().filter(|request| request.url.path() == messages_path(room)).count()
}

/// Les salons choisis.
fn only(rooms: &[&str]) -> DigestScope {
    DigestScope::Selected { rooms: rooms.iter().map(|room| (*room).to_owned()).collect() }
}

/// Le repère d'un canal, tel qu'une exécution l'a rangé.
fn cursor_at(room: &str, event_id: &str, ts: u64) -> Cursors {
    Cursors::from([(room.to_owned(), Cursor { event_id: event_id.to_owned(), ts })])
}

/// Le futur d'une collecte traverse les fils : l'exécution le lance dans une tâche.
fn sendable<T: Send>(future: T) -> T {
    future
}

/// Le lot collecté à `NOW`.
async fn collected(client: &Client, scope: &DigestScope, cursors: &Cursors) -> Batch {
    sendable(collect(client, scope, cursors, NOW)).await.expect("la collecte rend un lot")
}

/// Le texte de chaque message du lot, dans son ordre.
fn texts(batch: &Batch) -> Vec<&str> {
    batch.messages.iter().map(|message| message.text.as_str()).collect()
}

/// Les canaux dont le lot porte un repère, dans leur ordre.
fn read_rooms(batch: &Batch) -> Vec<&str> {
    batch.cursors.keys().map(String::as_str).collect()
}

/// Ce que le moteur écrit dans le journal, gardé en mémoire le temps d'un essai.
#[derive(Clone, Default)]
struct Journal(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Journal {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Le résultat de `work`, et ce que le moteur écrit dans le journal pendant
/// ce temps, à tout niveau. Les lignes du SDK n'y sont pas : c'est ce que la
/// collecte écrit qui est jugé. Un témoin prouve que l'abonné capte.
async fn with_journal<T>(work: impl Future<Output = T>) -> (T, String) {
    use tracing::instrument::WithSubscriber;
    let journal = Journal::default();
    let writer = journal.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("alpaga_lib=trace"))
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let result = async {
        tracing::info!("temoin-du-journal");
        work.await
    }
    .with_subscriber(tracing::Dispatch::new(subscriber))
    .await;
    let written = String::from_utf8_lossy(&journal.0.lock().unwrap()).into_owned();
    assert!(written.contains("temoin-du-journal"), "le journal ne capte rien : {written}");
    (result, written)
}

/// Le périmètre : un salon choisi puis quitté, une invitation, un
/// espace, une conversation privée avec et sans `include_direct`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_perimetre_garde_les_salons_rejoints_et_les_conversations_demandees() {
    const LEFT: &str = "!quitte:localhost";
    const INVITED: &str = "!invitation:localhost";
    const SPACE: &str = "!espace:localhost";
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let space = {
        let created = json!({ "creator": me, "room_version": "10", "type": "m.space" });
        joined(
            vec![
                state("m.room.create", "", &me, "$creation-espace", 1, created),
                state("m.room.member", &me, &me, "$arrivee-espace", 2, json!({ "membership": "join" })),
            ],
            vec![],
        )
    };
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "account_data": { "events": [{ "type": "m.direct", "content": { OTHER: [DIRECT] } }] },
            "rooms": {
                "join": {
                    ROOM: channel("atlas", "Projet Atlas"),
                    LEFT: channel("quitte", "Ancien projet"),
                    SPACE: space,
                    DIRECT: room_state("direct", vec![member("direct", OTHER, Some("Autre Membre"))]),
                },
                "invite": {
                    INVITED: { "invite_state": { "events": [
                        {
                            "type": "m.room.create", "state_key": "", "sender": OTHER,
                            "content": { "creator": OTHER, "room_version": "10" },
                        },
                        {
                            "type": "m.room.member", "state_key": me, "sender": OTHER,
                            "content": { "membership": "invite" },
                        },
                    ] } },
                },
            },
        }),
    )
    .await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s2",
            "rooms": { "leave": { LEFT: {
                "timeline": {
                    "events": [state("m.room.member", &me, &me, "$depart", 5, json!({ "membership": "leave" }))],
                    "limited": false,
                },
            } } },
        }),
    )
    .await;
    let client = bench.service.client().await.unwrap();
    for room in [ROOM, LEFT, INVITED, SPACE, DIRECT] {
        page(&server, room, None, vec![text(OTHER, "$message", NOW - MINUTE, "Bonjour")], None).await;
    }

    // Choisis : ceux que le compte a encore rejoints, une fois chacun, dans l'ordre des identifiants.
    let chosen = collected(&client, &only(&[DIRECT, LEFT, "pas-un-salon", INVITED, ROOM, ROOM]), &Cursors::new()).await;
    assert_eq!(read_rooms(&chosen), [ROOM, DIRECT]);
    assert_eq!((chosen.rooms, chosen.skipped), (2, 0));
    assert_eq!((pages_asked(&server, LEFT).await, pages_asked(&server, INVITED).await), (0, 0));

    // Tous : ni l'espace, ni l'invitation, ni le salon quitté ; la conversation privée si elle est demandée.
    let all = collected(&client, &DigestScope::All { include_direct: false }, &Cursors::new()).await;
    assert_eq!(read_rooms(&all), [ROOM]);
    let with_direct = collected(&client, &DigestScope::All { include_direct: true }, &Cursors::new()).await;
    assert_eq!(read_rooms(&with_direct), [ROOM, DIRECT]);
    assert_eq!(
        (pages_asked(&server, LEFT).await, pages_asked(&server, INVITED).await, pages_asked(&server, SPACE).await),
        (0, 0, 0)
    );
}

/// Indéchiffrable, supprimé, état, réaction, vidéo, audio, demande de
/// vérification et position n'entrent pas dans le lot.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_lot_ne_garde_que_les_messages_lisibles() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let ts = NOW - MINUTE;
    let unreadable = json!({
        "type": "m.room.encrypted", "sender": OTHER, "event_id": "$chiffre", "origin_server_ts": ts,
        "content": {
            "algorithm": "m.megolm.v1.aes-sha2", "ciphertext": "AwgAEnACgAkLmt6qF84IK++J7UDH2Za1YVchHyprqTqsg",
            "device_id": "APPAREIL", "sender_key": "IlRMeOPX2e0MurIyfWEucYBRVOEEUMrOHqn/8mLqMjA",
            "session_id": "session",
        },
    });
    let mut redacted = typed(OTHER, "$supprime", ts, json!({}));
    redacted["unsigned"] = json!({ "redacted_because": {
        "type": "m.room.redaction", "content": {}, "event_id": "$suppression", "sender": OTHER, "origin_server_ts": ts,
    } });
    let topic = state("m.room.topic", "", OTHER, "$sujet", ts, json!({ "topic": "Sujet du canal" }));
    let video = typed(
        OTHER,
        "$video",
        ts,
        json!({ "msgtype": "m.video", "body": "reunion.mp4", "url": "mxc://localhost/video" }),
    );
    let audio =
        typed(OTHER, "$audio", ts, json!({ "msgtype": "m.audio", "body": "note.ogg", "url": "mxc://localhost/audio" }));
    // Le corps d'une demande de vérification cite l'identifiant de son auteur.
    let verification = typed(
        STRANGER,
        "$verification",
        ts,
        json!({
            "msgtype": "m.key.verification.request", "body": format!("{STRANGER} is requesting to verify your key"),
            "from_device": "APPAREIL", "methods": ["m.sas.v1"], "to": user_id(),
        }),
    );
    let location = typed(
        OTHER,
        "$position",
        ts,
        json!({ "msgtype": "m.location", "body": "Position partagée", "geo_uri": "geo:48.85,2.35" }),
    );
    let kept = text(OTHER, "$texte", ts, "La réunion est décalée à jeudi.");
    let events = vec![
        unreadable,
        redacted,
        topic,
        reaction("$reaction", ts, "$texte"),
        video,
        audio,
        verification,
        location,
        kept,
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["La réunion est décalée à jeudi."]);
    assert_eq!(batch.messages[0].kind, Kind::Text);
    assert_eq!((batch.rooms, batch.skipped, batch.truncated), (1, 0, false));
}

/// Image et fichier sont gardés par leur nom, avec la notice et l'emote ;
/// vidéo et audio sont écartés.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn image_et_fichier_sont_gardes_par_leur_nom_video_et_audio_ecartes() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let ts = NOW - MINUTE;
    let media = |id: &str, msgtype: &str, name: &str| {
        typed(OTHER, id, ts, json!({ "msgtype": msgtype, "body": name, "url": format!("mxc://localhost/{name}") }))
    };
    let events = vec![
        media("$image", "m.image", "plan.png"),
        media("$video", "m.video", "reunion.mp4"),
        media("$fichier", "m.file", "compte-rendu.pdf"),
        media("$audio", "m.audio", "note.ogg"),
        typed(OTHER, "$notice", ts, json!({ "msgtype": "m.notice", "body": "Déploiement terminé" })),
        typed(OTHER, "$emote", ts, json!({ "msgtype": "m.emote", "body": "applaudit" })),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    let kept: Vec<(Kind, &str)> = batch.messages.iter().map(|message| (message.kind, message.text.as_str())).collect();
    assert_eq!(
        kept,
        [
            (Kind::Emote, "applaudit"),
            (Kind::Notice, "Déploiement terminé"),
            (Kind::File, "compte-rendu.pdf"),
            (Kind::Image, "plan.png"),
        ]
    );
}

/// Une modification puis son message dans la même page, et l'ordre
/// inverse sur deux pages. Un seul message à chaque fois, au texte modifié.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_modification_remplace_le_texte_de_son_message_sans_le_doubler() {
    let server = MatrixMockServer::new().await;
    let rooms = json!({ ROOM: channel("atlas", "Projet Atlas"), SECOND_ROOM: channel("budget", "Budget") });
    let (_bench, client) = session(&server, rooms).await;
    let same_page = vec![
        edit(OTHER, "$modification", NOW - MINUTE, "$message", "Réunion à 15 h"),
        text(OTHER, "$message", NOW - 2 * MINUTE, "Réunion à 14 h"),
    ];
    page(&server, ROOM, None, same_page, None).await;
    let original = vec![text(OTHER, "$origine", NOW - MINUTE, "Brouillon")];
    page(&server, SECOND_ROOM, None, original, Some("suite")).await;
    let later = vec![edit(OTHER, "$retouche", NOW - 2 * MINUTE, "$origine", "Version finale")];
    page(&server, SECOND_ROOM, Some("suite"), later, None).await;

    let batch = collected(&client, &only(&[ROOM, SECOND_ROOM]), &Cursors::new()).await;
    let kept: Vec<(&str, &str)> =
        batch.messages.iter().map(|message| (message.event_id.as_str(), message.text.as_str())).collect();
    assert_eq!(kept, [("$message", "Réunion à 15 h"), ("$origine", "Version finale")]);
    assert_eq!(pages_asked(&server, SECOND_ROOM).await, 2);
}

/// Seule la modification de l'auteur du message vaut : celle
/// d'un autre compte est écartée, même plus récente ; de deux modifications
/// de l'auteur, la plus récente l'emporte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn seule_la_modification_de_l_auteur_remplace_le_texte() {
    const INTRUDER: &str = "@intrus:localhost";
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let events = vec![
        edit(OTHER, "$version-2", NOW - MINUTE, "$c", "Version 2"),
        edit(OTHER, "$version-1", NOW - 2 * MINUTE, "$c", "Version 1"),
        text(OTHER, "$c", NOW - 3 * MINUTE, "Version 0"),
        edit(INTRUDER, "$faux", NOW - 4 * MINUTE, "$b", "Faux"),
        edit(OTHER, "$corrige", NOW - 5 * MINUTE, "$b", "Corrigé par son auteur"),
        text(OTHER, "$b", NOW - 6 * MINUTE, "Avant correction"),
        edit(INTRUDER, "$detourne", NOW - 7 * MINUTE, "$a", "Texte détourné"),
        text(OTHER, "$a", NOW - 8 * MINUTE, "Texte d'origine"),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["Texte d'origine", "Corrigé par son auteur", "Version 2"]);
}

/// Une modification dont le message n'est pas dans le lot est écartée : il
/// est sous le repère, ou il a été supprimé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_modification_sans_son_message_est_ecartee() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let mut redacted = typed(OTHER, "$supprime", NOW - 3 * MINUTE, json!({}));
    redacted["unsigned"] = json!({ "redacted_because": {
        "type": "m.room.redaction", "content": {}, "event_id": "$suppression", "sender": OTHER,
        "origin_server_ts": NOW - 2 * MINUTE,
    } });
    let events = vec![
        edit(OTHER, "$retouche", NOW - MINUTE, "$deja-lu", "Nouveau texte d'un message déjà lu"),
        edit(OTHER, "$reste", NOW - 2 * MINUTE, "$supprime", "Texte que la suppression emporte"),
        redacted,
        text(OTHER, "$neuf", NOW - 4 * MINUTE, "Message neuf"),
        text(OTHER, "$repere", NOW - 5 * MINUTE, "Dernier message lu"),
        text(OTHER, "$deja-lu", NOW - 6 * MINUTE, "Ancien texte"),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &cursor_at(ROOM, "$repere", NOW - 5 * MINUTE)).await;
    assert_eq!(texts(&batch), ["Message neuf"]);
}

/// Les messages de l'agent sont gardés et marqués ; ceux des autres ne le sont pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_messages_de_l_agent_sont_marques() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let me = user_id();
    let events = vec![
        text(&me, "$reponse", NOW - MINUTE, "Je m'en occupe"),
        text(OTHER, "$question", NOW - 2 * MINUTE, "Qui prend le ticket"),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    let marks: Vec<(&str, &str, bool)> = batch
        .messages
        .iter()
        .map(|message| (message.sender.as_str(), message.sender_name.as_str(), message.own))
        .collect();
    assert_eq!(marks, [(OTHER, "Autre Membre", false), (me.as_str(), "Membre", true)]);
}

/// Une réponse dans un fil porte la racine de son fil.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_reponse_de_fil_porte_sa_racine() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let reply = typed(
        OTHER,
        "$reponse",
        NOW - MINUTE,
        json!({
            "msgtype": "m.text", "body": "Réponse dans le fil",
            "m.relates_to": {
                "rel_type": "m.thread", "event_id": "$racine", "is_falling_back": true,
                "m.in_reply_to": { "event_id": "$racine" },
            },
        }),
    );
    page(&server, ROOM, None, vec![reply, text(OTHER, "$racine", NOW - 2 * MINUTE, "Sujet du fil")], None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    let roots: Vec<(&str, Option<&str>)> =
        batch.messages.iter().map(|message| (message.event_id.as_str(), message.thread_root.as_deref())).collect();
    assert_eq!(roots, [("$racine", None), ("$reponse", Some("$racine"))]);
}

/// Le lot suit l'ordre des identifiants de salon, du plus ancien au plus
/// récent dans chaque canal, et nomme ses messages `m1`…`mN` d'un bout à l'autre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_lot_suit_l_ordre_des_salons_et_nomme_ses_messages() {
    let server = MatrixMockServer::new().await;
    let rooms = json!({ ROOM: channel("atlas", "Projet Atlas"), SECOND_ROOM: channel("budget", "Budget") });
    let (_bench, client) = session(&server, rooms).await;
    let atlas =
        vec![text(OTHER, "$a2", NOW - MINUTE, "Atlas, second"), text(OTHER, "$a1", NOW - 2 * MINUTE, "Atlas, premier")];
    page(&server, ROOM, None, atlas, None).await;
    let budget = vec![
        text(OTHER, "$b2", NOW - 3 * MINUTE, "Budget, second"),
        text(OTHER, "$b1", NOW - 4 * MINUTE, "Budget, premier"),
    ];
    page(&server, SECOND_ROOM, None, budget, None).await;

    let batch = collected(&client, &only(&[SECOND_ROOM, ROOM]), &Cursors::new()).await;
    let named: Vec<(&str, &str, &str, &str)> = batch
        .messages
        .iter()
        .map(|message| {
            (message.id.as_str(), message.room_id.as_str(), message.room_name.as_str(), message.text.as_str())
        })
        .collect();
    assert_eq!(
        named,
        [
            ("m1", ROOM, "Projet Atlas", "Atlas, premier"),
            ("m2", ROOM, "Projet Atlas", "Atlas, second"),
            ("m3", SECOND_ROOM, "Budget", "Budget, premier"),
            ("m4", SECOND_ROOM, "Budget", "Budget, second"),
        ]
    );
    assert_eq!(batch.messages[0].ts, Some(NOW - 2 * MINUTE));
    assert_eq!((batch.rooms, batch.skipped, batch.truncated), (2, 0, false));
}

/// La remontée s'arrête à l'événement du repère, même quand un
/// événement plus récent porte une heure plus ancienne que la sienne.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_remontee_s_arrete_a_l_evenement_du_repere_pas_a_son_heure() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let events = vec![
        text(OTHER, "$second", NOW - 40 * MINUTE, "Second, à l'heure en retard"),
        text(OTHER, "$premier", NOW - 10 * MINUTE, "Premier"),
        text(OTHER, "$repere", NOW - 30 * MINUTE, "Dernier message lu"),
        text(OTHER, "$avant", NOW - 5 * MINUTE, "Déjà lu, à l'heure en avance"),
    ];
    page(&server, ROOM, None, events, Some("suite")).await;
    page(&server, ROOM, Some("suite"), vec![text(OTHER, "$loin", NOW - HOUR, "Plus loin")], None).await;

    let cursors = cursor_at(ROOM, "$repere", NOW - 30 * MINUTE);
    let scope = only(&[ROOM]);
    let (batch, journal) = with_journal(collected(&client, &scope, &cursors)).await;
    assert_eq!(texts(&batch), ["Premier", "Second, à l'heure en retard"]);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$second", NOW - 40 * MINUTE));
    assert!(!batch.truncated);
    assert_eq!(pages_asked(&server, ROOM).await, 1, "la page sous le repère est demandée");
    assert!(!journal.contains("repère introuvable"), "repère trouvé, et dit introuvable : {journal}");
}

/// Sans repère, la lecture s'arrête au premier événement de plus de 24 h.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_repere_un_message_de_plus_d_un_jour_n_entre_pas() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let events = vec![
        text(OTHER, "$journee", NOW - 23 * HOUR, "Dans la journée"),
        text(OTHER, "$veille", NOW - 25 * HOUR, "Trop ancien"),
        text(OTHER, "$derriere", NOW - HOUR, "Derrière la borne"),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["Dans la journée"]);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$journee", NOW - 23 * HOUR));
    assert!(!batch.truncated, "la borne d'heure n'est pas un plafond");
}

/// Un repère introuvable laisse lire jusqu'à sept jours, pas au-delà,
/// et le journal le dit sans rien des messages.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_repere_introuvable_borne_la_lecture_a_sept_jours() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let recent = vec![
        text(OTHER, "$recent", NOW - HOUR, "Message récent"),
        text(OTHER, "$trois", NOW - 3 * DAY, "Message de trois jours"),
    ];
    page(&server, ROOM, None, recent, Some("suite")).await;
    let old = vec![
        text(OTHER, "$six", NOW - 6 * DAY, "Message de six jours"),
        text(OTHER, "$huit", NOW - 8 * DAY, "Message de huit jours"),
        text(OTHER, "$derriere", NOW - DAY, "Derrière la borne"),
    ];
    page(&server, ROOM, Some("suite"), old, Some("encore")).await;
    page(&server, ROOM, Some("encore"), vec![], None).await;

    let cursors = cursor_at(ROOM, "$disparu", NOW - 2 * HOUR);
    let scope = only(&[ROOM]);
    let (batch, journal) = with_journal(collected(&client, &scope, &cursors)).await;
    assert_eq!(texts(&batch), ["Message de six jours", "Message de trois jours", "Message récent"]);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$recent", NOW - HOUR));
    assert!(!batch.truncated);
    assert_eq!(pages_asked(&server, ROOM).await, 2);
    assert!(journal.contains("repère introuvable"), "{journal}");
    for said in ["Message", "Autre Membre", "Projet Atlas", "$disparu"] {
        assert!(!journal.contains(said), "« {said} » dans le journal : {journal}");
    }
}

/// Une heure nulle ou absente ne borne rien ; le message à l'heure
/// nulle n'en a pas dans le lot, et le repère d'un événement sans heure vaut zéro.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_heure_nulle_ou_absente_ne_borne_rien() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    // Sans heure, un événement ne se lit pas comme un message : il n'entre pas, et n'arrête rien.
    let mut timeless = text(OTHER, "$sans-heure", 0, "Sans heure");
    timeless.as_object_mut().unwrap().remove("origin_server_ts");
    let events = vec![
        timeless,
        text(OTHER, "$avant", NOW - HOUR, "Avant"),
        text(OTHER, "$nulle", 0, "Heure nulle"),
        text(OTHER, "$apres", NOW - 2 * HOUR, "Après"),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    let timed: Vec<(&str, Option<u64>)> =
        batch.messages.iter().map(|message| (message.text.as_str(), message.ts)).collect();
    assert_eq!(timed, [("Après", Some(NOW - 2 * HOUR)), ("Heure nulle", None), ("Avant", Some(NOW - HOUR))]);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$sans-heure", 0));
}

/// La borne, seule. L'identifiant du repère d'abord, puis l'heure :
/// 7 jours toujours, 24 h sans repère ; une heure nulle ou absente ne borne rien.
#[test]
fn la_borne_tient_a_l_identifiant_du_repere_puis_a_l_heure() {
    let cursor = Cursor { event_id: "$repere".to_owned(), ts: NOW - HOUR };
    let with = Some(&cursor);
    assert!(bound_reached(Some("$repere"), Some(NOW), with, NOW));
    assert!(bound_reached(Some("$repere"), None, with, NOW));
    assert!(!bound_reached(Some("$autre"), Some(NOW - 2 * HOUR), with, NOW), "l'heure du repère ne borne pas");
    assert!(!bound_reached(None, Some(NOW - 2 * HOUR), with, NOW));

    assert!(!bound_reached(Some("$autre"), Some(NOW - 24 * HOUR), None, NOW));
    assert!(bound_reached(Some("$autre"), Some(NOW - 24 * HOUR - 1), None, NOW));
    assert!(!bound_reached(Some("$autre"), Some(NOW - 24 * HOUR - 1), with, NOW));
    assert!(!bound_reached(Some("$autre"), Some(NOW - 7 * DAY), with, NOW));
    assert!(bound_reached(Some("$autre"), Some(NOW - 7 * DAY - 1), with, NOW));
    assert!(bound_reached(None, Some(NOW - 7 * DAY - 1), None, NOW));

    for cursor in [None, with] {
        assert!(!bound_reached(Some("$autre"), None, cursor, NOW));
        assert!(!bound_reached(Some("$autre"), Some(0), cursor, NOW));
    }
    // Une horloge du poste plus jeune que la fenêtre : rien n'est « trop ancien ».
    assert!(!bound_reached(Some("$autre"), Some(1), None, HOUR));
}

/// Le nouveau repère est le premier événement de la première page,
/// même si ce n'est pas un message.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_repere_avance_au_dernier_evenement_du_canal_reaction_comprise() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let events =
        vec![reaction("$reaction", NOW - MINUTE, "$message"), text(OTHER, "$message", NOW - 2 * MINUTE, "Bonjour")];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["Bonjour"]);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$reaction", NOW - MINUTE));
}

/// Une page vide suivie d'un jeton n'arrête pas la remontée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_page_vide_suivie_d_un_jeton_n_arrete_pas_la_remontee() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    page(&server, ROOM, None, vec![], Some("suite")).await;
    page(&server, ROOM, Some("suite"), vec![text(OTHER, "$message", NOW - MINUTE, "Après la page vide")], None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["Après la page vide"]);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$message", NOW - MINUTE));
}

/// Un serveur qui rend des pages sans fin : la lecture s'arrête à son plafond
/// de pages, le canal est lu, tronqué, et son repère avance.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_remontee_sans_fin_s_arrete_au_plafond_de_pages() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    page(&server, ROOM, None, vec![reaction("$reaction", NOW - MINUTE, "$message")], Some("encore")).await;
    // Passé ce nombre, le faux serveur refuse : une lecture sans plafond échoue au lieu de tourner.
    asked(ROOM, Some("encore"))
        .respond_with(chunk(ROOM, vec![], Some("encore")))
        .up_to_n_times(ROOM_PAGES as u64 + 5)
        .mount(server.server())
        .await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!((batch.rooms, batch.skipped, batch.truncated), (1, 0, true));
    assert_eq!(batch.cursors, cursor_at(ROOM, "$reaction", NOW - MINUTE));
    assert_eq!(pages_asked(&server, ROOM).await, ROOM_PAGES);
}

/// Un canal lu sans message gardé a quand même son repère dans le lot.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_sans_message_garde_avance_quand_meme_son_repere() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let events = vec![
        reaction("$reaction", NOW - MINUTE, "$ancien"),
        state("m.room.topic", "", OTHER, "$sujet", NOW - 2 * MINUTE, json!({ "topic": "Sujet du canal" })),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert!(batch.messages.is_empty(), "{:?}", batch.messages);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$reaction", NOW - MINUTE));
    assert_eq!((batch.rooms, batch.skipped, batch.truncated), (1, 0, false));
}

/// Tout ce qu'un message du lot porte, hors l'identifiant de son auteur, en minuscules.
fn sent_without_sender(batch: &Batch) -> String {
    let mut all = String::new();
    for message in &batch.messages {
        let Message {
            id,
            room_id,
            room_name,
            event_id,
            thread_root,
            sender: _,
            sender_name,
            own: _,
            ts: _,
            kind: _,
            text,
        } = message;
        for field in [id, room_id, room_name, event_id, sender_name, text] {
            all.push_str(&field.to_lowercase());
            all.push('\n');
        }
        all.push_str(&thread_root.as_deref().unwrap_or_default().to_lowercase());
    }
    all
}

/// Un auteur sans fiche de membre s'appelle « Membre ». La partie
/// locale de son identifiant ne paraît nulle part ailleurs que dans `sender`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_auteur_sans_fiche_de_membre_s_appelle_membre() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    page(&server, ROOM, None, vec![text(STRANGER, "$message", NOW - MINUTE, "Bonjour")], None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(batch.messages.len(), 1);
    assert_eq!((batch.messages[0].sender.as_str(), batch.messages[0].sender_name.as_str()), (STRANGER, "Membre"));
    assert!(!sent_without_sender(&batch).contains(TELLTALE), "{:?}", batch.messages);
}

/// Un auteur dont la fiche de membre n'a pas de nom affiché s'appelle
/// « Membre », pas d'après son identifiant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_auteur_sans_nom_affiche_s_appelle_membre() {
    let server = MatrixMockServer::new().await;
    let atlas = room_state("atlas", vec![named("atlas", "Projet Atlas"), member("atlas", STRANGER, None)]);
    let (_bench, client) = session(&server, json!({ ROOM: atlas })).await;
    page(&server, ROOM, None, vec![text(STRANGER, "$message", NOW - MINUTE, "Bonjour")], None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(batch.messages.len(), 1);
    assert_eq!((batch.messages[0].sender.as_str(), batch.messages[0].sender_name.as_str()), (STRANGER, "Membre"));
    assert!(!sent_without_sender(&batch).contains(TELLTALE), "{:?}", batch.messages);
}

/// Un nom affiché fait de caractères invisibles ne vaut pas un nom.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_nom_affiche_invisible_devient_membre() {
    let server = MatrixMockServer::new().await;
    let hidden = member("atlas", STRANGER, Some("\u{202E}\u{200B}"));
    let atlas = room_state("atlas", vec![named("atlas", "Projet Atlas"), hidden]);
    let (_bench, client) = session(&server, json!({ ROOM: atlas })).await;
    page(&server, ROOM, None, vec![text(STRANGER, "$message", NOW - MINUTE, "Bonjour")], None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(batch.messages.len(), 1);
    assert_eq!(batch.messages[0].sender_name, "Membre");
}

/// Un salon sans nom lisible s'appelle « Canal sans nom », jamais du
/// nom que le SDK calcule d'après ses membres.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_salon_sans_nom_ne_prend_pas_le_nom_de_ses_membres() {
    let server = MatrixMockServer::new().await;
    let unnamed = room_state("atlas", vec![member("atlas", OTHER, Some("Nom Reconnaissable"))]);
    let hidden = room_state(
        "budget",
        vec![named("budget", "\u{200B}\u{2060}"), member("budget", OTHER, Some("Nom Reconnaissable"))],
    );
    let (_bench, client) = session(&server, json!({ ROOM: unnamed, SECOND_ROOM: hidden })).await;
    // Le nom que l'app calcule pour sa liste des salons : il vient des membres.
    let computed = client.get_room(&RoomId::parse(ROOM).unwrap()).unwrap().display_name().await.unwrap().to_string();
    assert!(computed.to_lowercase().contains(TELLTALE), "nom calculé sans le membre : {computed}");
    for room in [ROOM, SECOND_ROOM] {
        page(&server, room, None, vec![text(OTHER, "$message", NOW - MINUTE, "Bonjour")], None).await;
    }

    let batch = collected(&client, &only(&[ROOM, SECOND_ROOM]), &Cursors::new()).await;
    let names: Vec<&str> = batch.messages.iter().map(|message| message.room_name.as_str()).collect();
    assert_eq!(names, ["Canal sans nom", "Canal sans nom"]);
}

/// Une conversation privée sans nom s'appelle « Conversation », pas du
/// nom de l'autre personne.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_conversation_privee_sans_nom_s_appelle_conversation() {
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    let direct = room_state("direct", vec![member("direct", OTHER, Some("Nom Reconnaissable"))]);
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "account_data": { "events": [{ "type": "m.direct", "content": { OTHER: [DIRECT] } }] },
            "rooms": { "join": { DIRECT: direct } },
        }),
    )
    .await;
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(&RoomId::parse(DIRECT).unwrap()).unwrap();
    let computed = room.display_name().await.unwrap().to_string();
    assert!(computed.to_lowercase().contains(TELLTALE), "nom calculé sans l'autre personne : {computed}");
    page(&server, DIRECT, None, vec![text(OTHER, "$message", NOW - MINUTE, "Bonjour")], None).await;

    let batch = collected(&client, &only(&[DIRECT]), &Cursors::new()).await;
    assert_eq!(batch.messages.len(), 1);
    assert_eq!(batch.messages[0].room_name, "Conversation");
}

/// La citation de repli d'une réponse, qui porte l'identifiant de
/// l'auteur cité, ne reste ni dans le texte d'un message ni dans celui d'une
/// modification.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_citation_de_repli_d_une_reponse_ne_part_pas() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let quoted = |body: &str| format!("> <{STRANGER}> Question citée\n\n{body}");
    let reply = |id: &str, ts: u64, body: &str| {
        typed(
            OTHER,
            id,
            ts,
            json!({
                "msgtype": "m.text", "body": quoted(body),
                "m.relates_to": { "m.in_reply_to": { "event_id": "$question" } },
            }),
        )
    };
    let events = vec![
        edit(OTHER, "$retouche", NOW - MINUTE, "$seconde", &quoted("Réponse retouchée")),
        reply("$seconde", NOW - 2 * MINUTE, "Réponse à retoucher"),
        reply("$premiere", NOW - 3 * MINUTE, "Demain matin"),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["Demain matin", "Réponse retouchée"]);
    assert!(!sent_without_sender(&batch).contains(TELLTALE), "{:?}", batch.messages);
}

/// Trois pages. Le canal garde ses 200 messages les plus récents, comptés
/// après tri ; le lot est tronqué, et le repère est le premier événement de la
/// première page. Arrêtée par ce plafond, la lecture ne dit pas son ancien
/// repère introuvable : il est peut-être plus loin.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_garde_ses_deux_cents_messages_les_plus_recents() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    // Le message `rank`, du plus récent (0) au plus ancien.
    let message = |rank: u64| text(OTHER, &format!("$message-{rank}"), NOW - MINUTE - rank * 1000, &format!("n{rank}"));
    // Autant de réactions que de messages dans la première page : 200 événements, 100 messages.
    let first: Vec<Value> = (0..100)
        .flat_map(|rank| [reaction(&format!("$reaction-{rank}"), NOW - MINUTE - rank * 1000, "$cible"), message(rank)])
        .collect();
    page(&server, ROOM, None, first, Some("p2")).await;
    page(&server, ROOM, Some("p2"), (100..200).map(message).collect(), Some("p3")).await;
    page(&server, ROOM, Some("p3"), (200..250).map(message).collect(), None).await;

    let cursors = cursor_at(ROOM, "$plus-loin", NOW - HOUR);
    let scope = only(&[ROOM]);
    let (batch, journal) = with_journal(collected(&client, &scope, &cursors)).await;
    assert_eq!(batch.messages.len(), ROOM_MESSAGES);
    assert_eq!((batch.messages[0].text.as_str(), batch.messages[199].text.as_str()), ("n199", "n0"));
    assert_eq!((batch.messages[0].id.as_str(), batch.messages[199].id.as_str()), ("m1", "m200"));
    assert!(batch.truncated);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$reaction-0", NOW - MINUTE));
    assert_eq!(pages_asked(&server, ROOM).await, 3);
    assert!(!journal.contains("repère introuvable"), "{journal}");
}

/// Le texte du lot tient dans 60 000 caractères, comptés en caractères
/// et non en octets ; les messages les plus anciens sortent, le lot est tronqué.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_texte_du_lot_tient_dans_soixante_mille_caracteres() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    // Mille caractères accentués, deux mille octets : le rang en tête, sur trois chiffres.
    let long = |rank: u64| format!("{rank:03}{}", "é".repeat(997));
    let message = |rank: u64| text(OTHER, &format!("$message-{rank}"), NOW - MINUTE - rank * 1000, &long(rank));
    page(&server, ROOM, None, (0..30).map(message).collect(), Some("p2")).await;
    page(&server, ROOM, Some("p2"), (30..60).map(message).collect(), Some("p3")).await;
    page(&server, ROOM, Some("p3"), (60..90).map(message).collect(), None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    let chars: usize = batch.messages.iter().map(|message| message.text.chars().count()).sum();
    assert_eq!((batch.messages.len(), chars), (60, TOTAL_CHARS));
    assert_eq!((&batch.messages[0].text[..3], &batch.messages[59].text[..3]), ("059", "000"));
    assert_eq!((batch.messages[0].id.as_str(), batch.messages[59].id.as_str()), ("m1", "m60"));
    assert!(batch.truncated);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$message-0", NOW - MINUTE));
}

/// Un canal qui dépasse seul le plafond de caractères n'empêche pas
/// de lire le suivant. Le message récent du second est dans le lot, son repère
/// avance, et ce sont les messages les plus anciens qui sortent, par l'heure.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_bavard_n_empeche_pas_de_lire_les_suivants() {
    let server = MatrixMockServer::new().await;
    let rooms = json!({ ROOM: channel("atlas", "Projet Atlas"), SECOND_ROOM: channel("budget", "Budget") });
    let (_bench, client) = session(&server, rooms).await;
    let long = |rank: u64| format!("{rank:03}{}", "a".repeat(997));
    let chatty =
        (0..70).map(|rank| text(OTHER, &format!("$atlas-{rank}"), NOW - 2 * HOUR - rank * 1000, &long(rank))).collect();
    page(&server, ROOM, None, chatty, None).await;
    let quiet = vec![
        text(OTHER, "$budget-recent", NOW - MINUTE, "Budget validé"),
        text(OTHER, "$budget-ancien", NOW - 20 * HOUR, "Vieux message du budget"),
    ];
    page(&server, SECOND_ROOM, None, quiet, None).await;

    let batch = collected(&client, &only(&[ROOM, SECOND_ROOM]), &Cursors::new()).await;
    let from_second: Vec<&str> = batch
        .messages
        .iter()
        .filter(|message| message.room_id == SECOND_ROOM)
        .map(|message| message.text.as_str())
        .collect();
    assert_eq!(from_second, ["Budget validé"], "le plus ancien du lot sort d'abord, où qu'il soit");
    let from_first: Vec<&str> =
        batch.messages.iter().filter(|message| message.room_id == ROOM).map(|message| &message.text[..3]).collect();
    assert_eq!(from_first.len(), 59);
    assert_eq!((from_first[0], from_first[58]), ("058", "000"));
    let chars: usize = batch.messages.iter().map(|message| message.text.chars().count()).sum();
    assert!(chars <= TOTAL_CHARS, "{chars} caractères");
    assert_eq!(batch.messages.last().map(|message| message.id.as_str()), Some("m60"));
    assert_eq!(read_rooms(&batch), [ROOM, SECOND_ROOM]);
    assert_eq!(batch.cursors[SECOND_ROOM], Cursor { event_id: "$budget-recent".to_owned(), ts: NOW - MINUTE });
    assert_eq!((batch.rooms, batch.skipped, batch.truncated), (2, 0, true));
}

/// Un message fait à la main, pour le plafond de caractères.
fn sized(text: &str, ts: Option<u64>) -> Message {
    Message {
        id: String::new(),
        room_id: ROOM.to_owned(),
        room_name: "Projet Atlas".to_owned(),
        event_id: format!("${text}"),
        thread_root: None,
        sender: OTHER.to_owned(),
        sender_name: "Autre Membre".to_owned(),
        own: false,
        ts,
        kind: Kind::Text,
        text: text.to_owned(),
    }
}

/// Le plafond de caractères, seul : les plus anciens par l'heure sortent,
/// quelle que soit leur place ; sans heure, un message passe pour le plus
/// ancien ; à heure égale, le premier du lot sort d'abord.
#[test]
fn les_messages_les_plus_anciens_sortent_les_premiers() {
    let kept = |messages: &[Message]| messages.iter().map(|message| message.text.clone()).collect::<Vec<_>>();

    let mut fitting = vec![sized("aaaa", Some(1)), sized("bbbb", Some(2))];
    assert!(!fit(&mut fitting, 8));
    assert_eq!(kept(&fitting), ["aaaa", "bbbb"]);

    let mut by_time = vec![
        sized("récent", Some(50)),
        sized("sans heure", None),
        sized("ancien", Some(10)),
        sized("second", Some(40)),
        sized("milieu", Some(30)),
    ];
    assert!(fit(&mut by_time, 13));
    assert_eq!(kept(&by_time), ["récent", "second"]);

    let mut same_time = vec![sized("un", Some(20)), sized("deux", Some(20)), sized("trois", Some(30))];
    assert!(fit(&mut same_time, 9));
    assert_eq!(kept(&same_time), ["deux", "trois"]);

    // Un message plus long que le plafond à lui seul ne tient dans aucun lot.
    let mut too_long = vec![sized("court", Some(1)), sized("bien trop long", Some(2))];
    assert!(fit(&mut too_long, 6));
    assert_eq!(kept(&too_long), Vec::<String>::new());
}

/// Un canal en échec (une page de pare-feu en 404, une réponse illisible) est
/// sauté et compté ; les autres restent, et le journal ne dit rien de ce que
/// le serveur a rendu.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_en_echec_est_saute_et_les_autres_restent() {
    let server = MatrixMockServer::new().await;
    let rooms = json!({
        ROOM: channel("atlas", "Projet Atlas"),
        SECOND_ROOM: channel("budget", "Budget"),
        THIRD_ROOM: channel("conseil", "Conseil"),
    });
    let (_bench, client) = session(&server, rooms).await;
    asked(ROOM, None)
        .respond_with(ResponseTemplate::new(404).set_body_string("<html>page du pare-feu factice</html>"))
        .mount(server.server())
        .await;
    page(&server, SECOND_ROOM, None, vec![text(OTHER, "$budget", NOW - MINUTE, "Budget validé")], None).await;
    asked(THIRD_ROOM, None)
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "start": "debut", "chunk": "texte-factice-rendu-par-le-serveur" })),
        )
        .mount(server.server())
        .await;

    let scope = only(&[ROOM, SECOND_ROOM, THIRD_ROOM]);
    let cursors = Cursors::new();
    let reading = async { sendable(collect(&client, &scope, &cursors, NOW)).await };
    let (batch, journal) = with_journal(reading).await;
    let batch = batch.expect("un canal en échec arrête toute la collecte");
    assert_eq!((batch.rooms, batch.skipped, batch.truncated), (1, 2, false));
    assert_eq!(texts(&batch), ["Budget validé"]);
    assert_eq!(read_rooms(&batch), [SECOND_ROOM]);
    assert_eq!(journal.matches("canal sauté").count(), 2, "{journal}");
    for said in ["texte-factice", "pare-feu", "Budget validé", "Autre Membre"] {
        assert!(!journal.contains(said), "« {said} » dans le journal : {journal}");
    }
}

/// Un canal plus lent que son délai est sauté et compté, sans attendre sa réponse.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_plus_lent_que_son_delai_est_saute() {
    let server = MatrixMockServer::new().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let late = chunk(ROOM, vec![text(OTHER, "$tardif", NOW - MINUTE, "Trop tard")], None);
    asked(ROOM, None).respond_with(late.set_delay(Duration::from_secs(10))).mount(server.server()).await;

    let scope = only(&[ROOM]);
    let cursors = Cursors::new();
    let reading = collect_within(&client, &scope, &cursors, NOW, Duration::from_millis(200));
    let (batch, journal) = with_journal(reading).await;
    let batch = batch.expect("la collecte rend un lot");
    assert_eq!((batch.rooms, batch.skipped), (0, 1));
    assert!(batch.messages.is_empty() && batch.cursors.is_empty(), "{batch:?}");
    assert_eq!(journal.matches("canal sauté").count(), 1, "{journal}");
}
