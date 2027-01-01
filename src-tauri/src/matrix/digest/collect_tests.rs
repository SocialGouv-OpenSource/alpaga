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
        Mock, MockBuilder, Request, Respond, ResponseTemplate,
        matchers::{method, path, query_param, query_param_is_missing},
    },
};
use serde_json::{Value, json};

use super::{
    super::super::{
        rooms_tests::{joined, open_session, state, sync},
        session_tests::{Bench, mock_server, user_id},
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

/// Le service de la synthèse. Sa clé n'est dans aucun message de ces essais :
/// son retrait s'essaie dans `run_tests.rs`, par l'exécution.
fn service() -> Service {
    Service::new("https://modeles.exemple.invalid/v1".to_owned(), "sk-FACTICE-essai-1021-collecte-7c2e9a".to_owned())
}

/// Un juge qui n'exclut aucun canal. Les vraies exclusions, la règle relue
/// sur le serveur, s'essaient dans l'exécution (`run_tests.rs`).
fn admitted(_: OwnedRoomId) -> std::future::Ready<Option<DigestExclusion>> {
    std::future::ready(None)
}

/// Le lot collecté à `NOW`, sur les canaux de `scope` encore rejoints, sans
/// exclusion.
async fn collected(client: &Client, scope: &DigestScope, cursors: &Cursors) -> Batch {
    sendable(collect(rooms_in_scope(client, scope), admitted, cursors, NOW, &service()))
        .await
        .expect("la collecte rend un lot")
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
    .with_subscriber(crate::journal_tests::scoped(subscriber))
    .await;
    let written = String::from_utf8_lossy(&journal.0.lock().unwrap()).into_owned();
    assert!(written.contains("temoin-du-journal"), "le journal ne capte rien : {written}");
    (result, written)
}

/// Le périmètre : un salon choisi puis quitté, une invitation, un espace,
/// une conversation privée. En « Tous », seuls les canaux retenus se lisent,
/// jamais les canaux écartés.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_perimetre_garde_les_salons_rejoints_des_reglages() {
    const LEFT: &str = "!quitte:localhost";
    const INVITED: &str = "!invitation:localhost";
    const SPACE: &str = "!espace:localhost";
    let server = mock_server().await;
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

    // Tous : les canaux retenus encore rejoints ; jamais un canal écarté.
    let retained = [ROOM, LEFT, INVITED].map(str::to_owned).to_vec();
    let all = DigestScope::All { rooms: retained, dismissed: vec![DIRECT.to_owned(), SPACE.to_owned()] };
    let all = collected(&client, &all, &Cursors::new()).await;
    assert_eq!(read_rooms(&all), [ROOM]);
    assert_eq!(
        (pages_asked(&server, LEFT).await, pages_asked(&server, INVITED).await, pages_asked(&server, SPACE).await),
        (0, 0, 0)
    );
    assert_eq!(pages_asked(&server, DIRECT).await, 1, "un canal écarté lu en «\u{a0}Tous\u{a0}»");
}

/// Indéchiffrable, supprimé, état, réaction, vidéo, audio, demande de
/// vérification et position n'entrent pas dans le lot.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_lot_ne_garde_que_les_messages_lisibles() {
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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

/// Sans repère, un événement de plus de 24 h n'entre pas dans le lot ; seul,
/// il n'arrête pas la lecture.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_repere_un_message_de_plus_d_un_jour_n_entre_pas() {
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let events = vec![
        text(OTHER, "$journee", NOW - 23 * HOUR, "Dans la journée"),
        text(OTHER, "$veille", NOW - 25 * HOUR, "Trop ancien"),
        text(OTHER, "$derriere", NOW - HOUR, "Derrière la borne"),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["Derrière la borne", "Dans la journée"]);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$journee", NOW - 23 * HOUR));
    assert!(!batch.truncated, "la borne d'heure n'est pas un plafond");
}

/// Un repère introuvable laisse entrer les messages de sept jours au plus,
/// pas les autres, et le journal le dit sans rien des messages ni du canal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_repere_introuvable_borne_la_lecture_a_sept_jours() {
    let server = mock_server().await;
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
    assert_eq!(
        texts(&batch),
        ["Derrière la borne", "Message de six jours", "Message de trois jours", "Message récent"]
    );
    assert_eq!(batch.cursors, cursor_at(ROOM, "$recent", NOW - HOUR));
    assert!(!batch.truncated);
    assert_eq!(pages_asked(&server, ROOM).await, 3, "un seul message trop ancien n'arrête pas la remontée");
    assert!(journal.contains("repère introuvable"), "{journal}");
    for said in ["Message", "Autre Membre", "Projet Atlas", "$disparu", "atlas:localhost"] {
        assert!(!journal.contains(said), "« {said} » dans le journal : {journal}");
    }
}

/// Une heure nulle ou absente ne borne rien ; le message à l'heure
/// nulle n'en a pas dans le lot, et le repère d'un événement sans heure vaut zéro.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_heure_nulle_ou_absente_ne_borne_rien() {
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let service = service();
    let reading = async { sendable(collect(rooms_in_scope(&client, &scope), admitted, &cursors, NOW, &service)).await };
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
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let late = chunk(ROOM, vec![text(OTHER, "$tardif", NOW - MINUTE, "Trop tard")], None);
    asked(ROOM, None).respond_with(late.set_delay(Duration::from_secs(10))).mount(server.server()).await;

    let scope = only(&[ROOM]);
    let cursors = Cursors::new();
    let service = service();
    let reading = collect_within(
        rooms_in_scope(&client, &scope),
        admitted,
        &cursors,
        NOW,
        Duration::from_millis(200),
        READS,
        &service,
    );
    let (batch, journal) = with_journal(reading).await;
    let batch = batch.expect("la collecte rend un lot");
    assert_eq!((batch.rooms, batch.skipped), (0, 1));
    assert!(batch.messages.is_empty() && batch.cursors.is_empty(), "{batch:?}");
    assert_eq!(journal.matches("canal sauté").count(), 1, "{journal}");
}

/// La règle d'un canal se juge juste avant sa lecture, et non pour tous les
/// canaux avant la collecte : un canal dont la règle change pendant la lecture
/// d'un autre est jugé sur la règle nouvelle.
/// Un canal à la fois : le second attend la fin de la lecture du premier.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_regle_d_un_canal_se_juge_juste_avant_sa_lecture() {
    let server = mock_server().await;
    let rooms = json!({ ROOM: channel("atlas", "Projet Atlas"), SECOND_ROOM: channel("budget", "Budget") });
    let (_bench, client) = session(&server, rooms).await;
    let first = chunk(ROOM, vec![text(OTHER, "$atlas", NOW - MINUTE, "Atlas avance")], None);
    asked(ROOM, None).respond_with(first).mount(server.server()).await;
    let second = chunk(SECOND_ROOM, vec![text(OTHER, "$budget", NOW - MINUTE, "Budget à huis clos")], None);
    asked(SECOND_ROOM, None).respond_with(second).mount(server.server()).await;
    let pages = |room: &str| format!("/_matrix/client/v3/rooms/{room}/messages");
    let read = |requests: &[Request], room: &str| requests.iter().any(|request| request.url.path() == pages(room));
    // Le second canal s'ouvre aux externes une fois le premier lu : sa règle le dit dès lors.
    let server = &server;
    let judge = |room_id: OwnedRoomId| async move {
        let requests = server.server().received_requests().await.expect("le faux serveur garde ses requêtes");
        (room_id.as_str() == SECOND_ROOM && read(&requests, ROOM)).then_some(DigestExclusion::External)
    };

    let scope = only(&[ROOM, SECOND_ROOM]);
    let cursors = Cursors::new();
    let service = service();
    let reading =
        collect_within(rooms_in_scope(&client, &scope), judge, &cursors, NOW, Duration::from_secs(5), 1, &service);
    let batch = sendable(reading).await.expect("la collecte rend un lot");
    let requests = server.server().received_requests().await.expect("le faux serveur garde ses requêtes");
    assert!(!read(&requests, SECOND_ROOM), "le second canal a été lu sur une règle d'avant la lecture du premier");
    assert_eq!(texts(&batch), ["Atlas avance"]);
    assert_eq!((batch.rooms, batch.skipped), (1, 0));
    assert_eq!(batch.excluded, HashMap::from([(DigestExclusion::External, 1)]));
    assert_eq!(read_rooms(&batch), [ROOM]);
}

/// À plusieurs canaux à la fois, comme en production, chaque canal se lit
/// aussitôt sa règle jugée : aucun verdict n'attend en file qu'une lecture se
/// libère, ni la fin des autres jugements. Les trois lectures sont lentes, et
/// le juge du deuxième tarde au-delà du seuil. L'instant d'un verdict est
/// celui où le juge répond (son appel, plus son délai), pas celui où l'on
/// reprend son futur ; pour chaque canal, sa lecture arrive au serveur moins
/// d'une seconde après.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plusieurs_chaque_canal_se_lit_aussitot_juge() {
    let server = mock_server().await;
    let rooms = json!({
        ROOM: channel("atlas", "Projet Atlas"),
        SECOND_ROOM: channel("budget", "Budget"),
        THIRD_ROOM: channel("conseil", "Conseil"),
    });
    let (_bench, client) = session(&server, rooms).await;
    let reading_time = Duration::from_secs(3);
    let late_rule = Duration::from_millis(1500);
    let threshold = Duration::from_secs(1);
    let read_at: Noted = Arc::default();
    for (room, id, body) in [
        (ROOM, "$atlas", "Atlas avance"),
        (SECOND_ROOM, "$budget", "Budget voté"),
        (THIRD_ROOM, "$conseil", "Conseil lundi"),
    ] {
        let page = chunk(room, vec![text(OTHER, id, NOW - MINUTE, body)], None).set_delay(reading_time);
        let noting = Noting { room: room.to_owned(), page, at: read_at.clone() };
        asked(room, None).respond_with(noting).mount(server.server()).await;
    }
    let judged_at: Noted = Arc::default();
    let judge = |room_id: OwnedRoomId| {
        let delay = if room_id.as_str() == SECOND_ROOM { late_rule } else { Duration::ZERO };
        judged_at.lock().unwrap().push((room_id.to_string(), std::time::Instant::now() + delay));
        async move {
            tokio::time::sleep(delay).await;
            None
        }
    };

    let scope = only(&[ROOM, SECOND_ROOM, THIRD_ROOM]);
    let cursors = Cursors::new();
    let service = service();
    let reading =
        collect_within(rooms_in_scope(&client, &scope), judge, &cursors, NOW, Duration::from_secs(10), 2, &service);
    let batch = sendable(reading).await.expect("la collecte rend un lot");
    assert_eq!(batch.rooms, 3);
    let at = |noted: &Noted, room: &str| {
        let noted = noted.lock().unwrap();
        noted.iter().find(|(seen, _)| seen == room).map(|(_, at)| *at).expect("noté")
    };
    for room in [ROOM, SECOND_ROOM, THIRD_ROOM] {
        let waited = at(&read_at, room).saturating_duration_since(at(&judged_at, room));
        assert!(waited < threshold, "{room} : lu {waited:?} après son verdict, qui attendait en file");
    }
}

/// Des instants notés, par salon.
type Noted = Arc<Mutex<Vec<(String, std::time::Instant)>>>;

/// Une page de messages, qui note l'instant où le serveur reçoit sa demande.
struct Noting {
    room: String,
    page: ResponseTemplate,
    at: Noted,
}

impl Respond for Noting {
    fn respond(&self, _: &Request) -> ResponseTemplate {
        self.at.lock().unwrap().push((self.room.clone(), std::time::Instant::now()));
        self.page.clone()
    }
}

/// La citation de repli d'une réponse à une action (`m.emote`), qui porte
/// « * » devant l'identifiant de l'auteur cité, ne reste ni dans le texte d'un
/// message, sur une ou plusieurs lignes, ni dans celui d'une modification.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_citation_de_repli_d_une_reponse_a_une_action_ne_part_pas() {
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let quoted = |body: &str| format!("> * <{STRANGER}> applaudit la décision\n> et la salue\n\n{body}");
    let reply = typed(
        OTHER,
        "$reponse",
        NOW - 2 * MINUTE,
        json!({
            "msgtype": "m.text", "body": quoted("Merci, on valide."),
            "m.relates_to": { "m.in_reply_to": { "event_id": "$action" } },
        }),
    );
    let events = vec![
        edit(OTHER, "$retouche", NOW - MINUTE, "$a-retoucher", &quoted("Réponse retouchée")),
        reply,
        text(OTHER, "$a-retoucher", NOW - 3 * MINUTE, "Message à retoucher"),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["Réponse retouchée", "Merci, on valide."]);
    assert!(!sent_without_sender(&batch).contains(TELLTALE), "{:?}", batch.messages);
}

/// Les noms d'un lot, canal puis auteur, dans l'ordre de ses messages.
fn names(batch: &Batch) -> Vec<(&str, &str)> {
    batch.messages.iter().map(|message| (message.room_name.as_str(), message.sender_name.as_str())).collect()
}

/// Un nom d'auteur ou de canal qui porte un identifiant Matrix (compte,
/// adresse de salon, salon), seul, au milieu d'un texte ou coupé par un
/// caractère invisible, ne part pas : l'auteur s'appelle « Membre », le canal
/// « Canal sans nom », la conversation privée « Conversation ».
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_nom_qui_porte_un_identifiant_matrix_prend_le_repli() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let room = |tag: &str, name: &str, display: &str| {
        room_state(tag, vec![named(tag, name), member(tag, OTHER, Some(display))])
    };
    let rooms = json!({
        ROOM: room("atlas", "#reconnaissable:localhost", STRANGER),
        SECOND_ROOM: room("budget", "Suivi (!reconnaissable:localhost)", "Camille (@reconnaissable:localhost)"),
        THIRD_ROOM: room("conseil", "$reconnaissable:localhost", "@reconnais\u{200b}sable:localhost"),
        DIRECT: room("direct", "@reconnaissable:localhost", "Autre Membre"),
    });
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "account_data": { "events": [{ "type": "m.direct", "content": { OTHER: [DIRECT] } }] },
            "rooms": { "join": rooms },
        }),
    )
    .await;
    let client = bench.service.client().await.unwrap();
    let all = [ROOM, SECOND_ROOM, THIRD_ROOM, DIRECT];
    for room in all {
        page(&server, room, None, vec![text(OTHER, "$message", NOW - MINUTE, "Bonjour")], None).await;
    }

    let batch = collected(&client, &only(&all), &Cursors::new()).await;
    assert_eq!(
        names(&batch),
        [
            ("Canal sans nom", "Membre"),
            ("Canal sans nom", "Membre"),
            ("Canal sans nom", "Membre"),
            ("Conversation", "Autre Membre"),
        ]
    );
    assert!(!sent_without_sender(&batch).contains(TELLTALE), "{:?}", names(&batch));
}

/// Un nom qui porte un des signes d'un identifiant sans en être un part tel
/// qu'il est : un mot-dièse, une arobase isolée, une adresse de messagerie,
/// un deux-points suivi d'une espace, un deux-points juste après le signe.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_nom_qui_porte_un_signe_sans_identifiant_part_tel_quel() {
    let server = mock_server().await;
    let room = |tag: &str, name: &str, display: &str| {
        room_state(tag, vec![named(tag, name), member(tag, OTHER, Some(display))])
    };
    let rooms = json!({
        ROOM: room("atlas", "#général", "camille.martin@exemple.invalid"),
        SECOND_ROOM: room("budget", "Point n°3 : budget !", "Camille @ Paris"),
        THIRD_ROOM: room("conseil", "Comité #2: suivi", "Bravo !:)"),
    });
    let (_bench, client) = session(&server, rooms).await;
    let all = [ROOM, SECOND_ROOM, THIRD_ROOM];
    for room in all {
        page(&server, room, None, vec![text(OTHER, "$message", NOW - MINUTE, "Bonjour")], None).await;
    }

    let batch = collected(&client, &only(&all), &Cursors::new()).await;
    assert_eq!(
        names(&batch),
        [
            ("#général", "camille.martin@exemple.invalid"),
            ("Point n°3 : budget !", "Camille @ Paris"),
            ("Comité #2: suivi", "Bravo !:)"),
        ]
    );
}

/// Un nom de canal ou d'auteur part coupé à 200 caractères, entre deux caractères.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_nom_trop_long_part_coupe_a_deux_cents_caracteres() {
    let server = mock_server().await;
    let (long_room, long_author) = ("é".repeat(300), "ü".repeat(300));
    let atlas = room_state("atlas", vec![named("atlas", &long_room), member("atlas", OTHER, Some(&long_author))]);
    let (_bench, client) = session(&server, json!({ ROOM: atlas })).await;
    page(&server, ROOM, None, vec![text(OTHER, "$message", NOW - MINUTE, "Bonjour")], None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(names(&batch), [("é".repeat(200).as_str(), "ü".repeat(200).as_str())]);
}

/// Un message plus long que sa borne part coupé à 6 000 caractères, et le lot
/// le dit. À lui seul, il ne fait sortir aucun message plus ancien, ni de son
/// canal ni d'un autre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_trop_long_part_coupe_sans_vider_le_lot() {
    let server = mock_server().await;
    let rooms = json!({ ROOM: channel("atlas", "Projet Atlas"), SECOND_ROOM: channel("budget", "Budget") });
    let (_bench, client) = session(&server, rooms).await;
    let pasted = format!("Journal{}", "é".repeat(61_000));
    let atlas =
        vec![text(OTHER, "$colle", NOW - MINUTE, &pasted), text(OTHER, "$atlas", NOW - HOUR, "On livre jeudi.")];
    page(&server, ROOM, None, atlas, None).await;
    page(&server, SECOND_ROOM, None, vec![text(OTHER, "$budget", NOW - 2 * HOUR, "Budget validé.")], None).await;

    let batch = collected(&client, &only(&[ROOM, SECOND_ROOM]), &Cursors::new()).await;
    let kept: Vec<(usize, String)> = batch
        .messages
        .iter()
        .map(|message| (message.text.chars().count(), message.text.chars().take(15).collect()))
        .collect();
    assert_eq!(
        kept,
        [(15, "On livre jeudi.".to_owned()), (6_000, "Journaléééééééé".to_owned()), (14, "Budget validé.".to_owned())]
    );
    assert!(batch.truncated, "un message coupé, et le lot ne le dit pas");
    assert_eq!(read_rooms(&batch), [ROOM, SECOND_ROOM]);
}

/// Un message à la borne n'est pas coupé, et le lot n'est pas dit tronqué.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_a_sa_borne_part_entier() {
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    page(&server, ROOM, None, vec![text(OTHER, "$long", NOW - MINUTE, &"é".repeat(6_000))], None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(batch.messages[0].text.chars().count(), 6_000);
    assert!(!batch.truncated, "un message entier, et le lot est dit tronqué");
}

/// Le plafond de caractères se tient sur le lot entier, pas canal après
/// canal : aucun message gardé n'est plus ancien qu'un message sorti, quel
/// que soit l'ordre des canaux.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_plus_anciens_sortent_d_abord_d_un_canal_a_l_autre() {
    let server = mock_server().await;
    let rooms = json!({ ROOM: channel("atlas", "Projet Atlas"), SECOND_ROOM: channel("budget", "Budget") });
    let (_bench, client) = session(&server, rooms).await;
    let sized = |tag: &str, chars: usize| format!("{tag}{}", "z".repeat(chars - tag.len()));
    // Le premier canal dépasse seul le plafond : 64 000 caractères.
    let mut atlas: Vec<Value> = (0..10)
        .map(|rank| text(OTHER, &format!("$recent-{rank}"), NOW - HOUR - rank * 1000, &sized("recent", 5_900)))
        .collect();
    atlas.push(text(OTHER, "$deux-heures", NOW - 2 * HOUR, &sized("deux-heures", 5_000)));
    page(&server, ROOM, None, atlas, None).await;
    // Le second, lu ensuite, tient dans la place que le premier laisse une fois coupé.
    let budget = vec![text(OTHER, "$vingt-heures", NOW - 20 * HOUR, &sized("vingt-heures", 1_000))];
    page(&server, SECOND_ROOM, None, budget, None).await;

    let batch = collected(&client, &only(&[ROOM, SECOND_ROOM]), &Cursors::new()).await;
    let has = |tag: &str| batch.messages.iter().any(|message| message.text.starts_with(tag));
    assert_eq!(batch.messages.iter().filter(|message| message.text.starts_with("recent")).count(), 10);
    assert!(
        !has("vingt-heures"),
        "un message de vingt heures gardé, celui de deux heures sorti : {}",
        has("deux-heures")
    );
    assert!(batch.truncated);
    assert_eq!(read_rooms(&batch), [ROOM, SECOND_ROOM]);
}

/// Ce que le modèle lit d'un lot, en caractères : ses messages tels que la
/// recette les porte, où iterion écrit `<`, `>` et `&` en six caractères.
fn read_by_model(batch: &Batch) -> usize {
    let recipe = super::super::recipe::recipe(batch, "", &[], "");
    let messages = serde_json::to_string(&recipe["preset_vars"]["messages_json"]).unwrap();
    messages.chars().map(|c| if matches!(c, '<' | '>' | '&' | '\u{2028}' | '\u{2029}') { 6 } else { 1 }).sum()
}

/// Les séparateurs de ligne et de paragraphe (U+2028, U+2029) comptent pour
/// les six caractères qu'iterion en écrit (`\u2028`, mesuré sur le vrai
/// binaire : `vrai_iterion_ecrit_un_lot_dans_ce_que_la_collecte_en_compte`).
/// Un lot de séparateurs, que le plafond du texte laisse entier, perd ses
/// messages les plus anciens.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn des_separateurs_de_ligne_comptent_pour_ce_qu_iterion_en_ecrit() {
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let events: Vec<Value> = (0..12)
        .map(|rank| {
            let separators = if rank % 2 == 0 { "\u{2028}" } else { "\u{2029}" }.repeat(5_000);
            text(OTHER, &format!("$separateurs-{rank}"), NOW - MINUTE - rank * 1000, &separators)
        })
        .collect();
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    let read = read_by_model(&batch);
    assert!(read <= 240_000, "{read} caractères lus par le modèle, pour {} messages", batch.messages.len());
    assert_eq!(batch.messages.len(), 7, "{read} caractères lus par le modèle");
    assert!(batch.truncated);
}

/// Ce qui part tient dans son plafond de 240 000 caractères, compté comme le
/// modèle le lit : un lot de chevrons, que le plafond du texte laisse entier,
/// perd ses messages les plus anciens.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn des_chevrons_comptent_pour_ce_qu_iterion_en_ecrit() {
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    // Douze messages de 5 000 chevrons : 60 000 caractères de texte, le plafond du texte, pas plus.
    let events: Vec<Value> = (0..12)
        .map(|rank| text(OTHER, &format!("$chevrons-{rank}"), NOW - MINUTE - rank * 1000, &"<".repeat(5_000)))
        .collect();
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    let read = read_by_model(&batch);
    assert!(read <= 240_000, "{read} caractères lus par le modèle, pour {} messages", batch.messages.len());
    // Les plus récents restent : sept messages de 30 000 caractères lus et plus.
    assert_eq!(batch.messages.len(), 7, "{read} caractères lus par le modèle");
    assert_eq!(batch.messages.last().map(|message| message.event_id.as_str()), Some("$chevrons-0"));
    assert!(batch.truncated);
}

/// Les noms et l'enveloppe de chaque message comptent aussi : beaucoup de
/// messages courts, aux noms longs, tiennent dans le plafond de ce qui part.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_noms_et_l_enveloppe_comptent_dans_ce_qui_part() {
    let server = mock_server().await;
    let all = [ROOM, SECOND_ROOM, THIRD_ROOM];
    let mut rooms = serde_json::Map::new();
    for (index, room) in all.iter().enumerate() {
        let tag = format!("salon{index}");
        let state = room_state(&tag, vec![named(&tag, &"C".repeat(200)), member(&tag, OTHER, Some(&"A".repeat(200)))]);
        rooms.insert((*room).to_owned(), state);
    }
    let (_bench, client) = session(&server, Value::Object(rooms)).await;
    let tokens = [None, Some("p2"), Some("p3"), Some("p4"), None];
    for room in all {
        for at in 0..4 {
            let events: Vec<Value> = (at as u64 * 50..(at as u64 + 1) * 50)
                .map(|rank| text(OTHER, &format!("$ok-{rank}"), NOW - MINUTE - rank * 1000, "ok"))
                .collect();
            page(&server, room, tokens[at], events, tokens[at + 1]).await;
        }
    }

    let batch = collected(&client, &only(&all), &Cursors::new()).await;
    let text: usize = batch.messages.iter().map(|message| message.text.chars().count()).sum();
    let read = read_by_model(&batch);
    assert!(read <= 240_000, "{read} caractères lus par le modèle, pour {text} caractères de texte");
    // Le témoin : le plafond coupe, il ne vide pas.
    assert!(read > 230_000 && batch.messages.len() > 400, "{read} caractères, {} messages", batch.messages.len());
    assert!(batch.truncated);
    assert_eq!(read_rooms(&batch), all);
}

/// La racine d'un fil ne se garde que si c'est un identifiant d'événement de
/// 255 octets au plus : elle se range avec chaque source.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_racine_de_fil_qui_n_est_pas_un_identifiant_d_evenement_n_est_pas_gardee() {
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let in_thread = |id: &str, root: &str| {
        let relation = json!({ "rel_type": "m.thread", "event_id": root });
        typed(OTHER, id, NOW - MINUTE, json!({ "msgtype": "m.text", "body": "Dans un fil", "m.relates_to": relation }))
    };
    let events = vec![
        in_thread("$texte", &format!("pas-un-identifiant {}", "R".repeat(50_000))),
        in_thread("$long", &format!("${}", "r".repeat(255))),
        in_thread("$court", "pas-un-identifiant"),
        in_thread("$borne", &format!("${}", "r".repeat(254))),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    let roots: Vec<(&str, Option<usize>)> = batch
        .messages
        .iter()
        .map(|message| (message.event_id.as_str(), message.thread_root.as_ref().map(String::len)))
        .collect();
    assert_eq!(roots, [("$borne", Some(255)), ("$court", None), ("$long", None), ("$texte", None)]);
}

/// Un canal choisi que le compte a quitté n'est pas lu, et le journal en dit
/// le nombre : les autres canaux choisis restent lus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_choisi_puis_quitte_se_dit_au_journal() {
    let server = mock_server().await;
    let rooms = json!({ ROOM: channel("atlas", "Projet Atlas"), SECOND_ROOM: channel("budget", "Budget") });
    let (bench, client) = session(&server, rooms).await;
    let me = user_id();
    let left = json!({ "timeline": {
        "events": [state("m.room.member", &me, &me, "$depart", 5, json!({ "membership": "leave" }))],
        "limited": false,
    } });
    sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "leave": { SECOND_ROOM: left } } })).await;
    for room in [ROOM, SECOND_ROOM] {
        page(&server, room, None, vec![text(OTHER, "$message", NOW - MINUTE, "Bonjour")], None).await;
    }

    let scope = only(&[ROOM, SECOND_ROOM]);
    let cursors = Cursors::new();
    let (batch, journal) = with_journal(collected(&client, &scope, &cursors)).await;
    assert_eq!((read_rooms(&batch), batch.rooms, batch.skipped), (vec![ROOM], 1, 0));
    assert_eq!(pages_asked(&server, SECOND_ROOM).await, 0, "le canal quitté a été lu");
    assert!(journal.contains("canaux des réglages qui ne sont plus rejoints : 1 sur 2"), "{journal}");

    // Le témoin : tous rejoints, le journal n'en dit rien.
    let scope = only(&[ROOM]);
    let (_, journal) = with_journal(collected(&client, &scope, &cursors)).await;
    assert!(!journal.contains("plus rejoints"), "{journal}");
}

/// Une heure trop ancienne sur un seul événement n'arrête pas la remontée :
/// l'heure est déclarée par le serveur d'origine. L'événement n'entre pas, et
/// ceux qui le suivent sont lus, avec un repère comme à la première lecture.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_heure_trop_ancienne_sur_un_evenement_n_arrete_pas_la_remontee() {
    let server = mock_server().await;
    let rooms = json!({ ROOM: channel("atlas", "Projet Atlas"), SECOND_ROOM: channel("budget", "Budget") });
    let (_bench, client) = session(&server, rooms).await;
    // Avec un repère : une réaction datée de huit jours, entre des messages d'il y a trois minutes.
    let with_cursor = vec![
        text(OTHER, "$m3", NOW - MINUTE, "Troisième"),
        reaction("$horloge-fausse", NOW - 8 * DAY, "$m3"),
        text(OTHER, "$m2", NOW - 2 * MINUTE, "Deuxième"),
        text(OTHER, "$m1", NOW - 3 * MINUTE, "Premier"),
        text(OTHER, "$repere", NOW - HOUR, "Dernier message lu"),
        text(OTHER, "$avant", NOW - 2 * HOUR, "Déjà lu"),
    ];
    page(&server, ROOM, None, with_cursor, None).await;
    // Sans repère : une réaction datée de vingt-cinq heures, en tête.
    let first_read = vec![
        reaction("$datee-d-hier", NOW - 25 * HOUR, "$b2"),
        text(OTHER, "$b2", NOW - MINUTE, "Second du budget"),
        text(OTHER, "$b1", NOW - 2 * MINUTE, "Premier du budget"),
    ];
    page(&server, SECOND_ROOM, None, first_read, None).await;

    let scope = only(&[ROOM, SECOND_ROOM]);
    let cursors = cursor_at(ROOM, "$repere", NOW - HOUR);
    let (batch, journal) = with_journal(collected(&client, &scope, &cursors)).await;
    assert_eq!(texts(&batch), ["Premier", "Deuxième", "Troisième", "Premier du budget", "Second du budget"]);
    assert_eq!(batch.cursors[ROOM], Cursor { event_id: "$m3".to_owned(), ts: NOW - MINUTE });
    assert_eq!(batch.cursors[SECOND_ROOM], Cursor { event_id: "$datee-d-hier".to_owned(), ts: NOW - 25 * HOUR });
    assert!(!batch.truncated);
    assert!(!journal.contains("repère introuvable"), "repère trouvé, et dit introuvable : {journal}");
}

/// Une page entière d'événements au-delà de la borne arrête la remontée : un
/// repère perdu ne fait pas relire tout le canal. Ce qui suit ces événements
/// reste hors du lot, et le lot le dit (tronqué). Un de moins, et elle
/// continue.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_page_entiere_au_dela_de_la_borne_arrete_la_remontee() {
    let server = mock_server().await;
    let rooms = json!({ ROOM: channel("atlas", "Projet Atlas"), SECOND_ROOM: channel("budget", "Budget") });
    let (_bench, client) = session(&server, rooms).await;
    let old = |rank: u64| text(OTHER, &format!("$vieux-{rank}"), NOW - 8 * DAY - rank * 1000, "Vieux message");
    // Cinquante événements de suite au-delà des sept jours : la page suivante n'est pas demandée.
    page(&server, ROOM, None, vec![text(OTHER, "$recent", NOW - HOUR, "Message récent")], Some("p2")).await;
    page(&server, ROOM, Some("p2"), (0..50).map(old).collect(), Some("p3")).await;
    page(&server, ROOM, Some("p3"), vec![text(OTHER, "$loin", NOW - 2 * HOUR, "Trop loin")], None).await;
    // Quarante-neuf seulement : le message qui les suit est lu.
    let mut almost = vec![text(OTHER, "$recent", NOW - HOUR, "Récent du budget")];
    almost.extend((0..49).map(old));
    almost.push(text(OTHER, "$derriere", NOW - 2 * HOUR, "Derrière les vieux"));
    // Un de plus ensuite : ils ne se suivent pas, le compte est reparti de zéro.
    almost.push(old(49));
    almost.push(text(OTHER, "$encore", NOW - 3 * HOUR, "Encore derrière"));
    page(&server, SECOND_ROOM, None, almost, None).await;

    let scope = only(&[ROOM, SECOND_ROOM]);
    let mut cursors = cursor_at(ROOM, "$disparu", NOW - 3 * HOUR);
    cursors.extend(cursor_at(SECOND_ROOM, "$disparu", NOW - 3 * HOUR));
    let (batch, journal) = with_journal(collected(&client, &scope, &cursors)).await;
    assert_eq!(texts(&batch), ["Message récent", "Encore derrière", "Derrière les vieux", "Récent du budget"]);
    assert_eq!(pages_asked(&server, ROOM).await, 2, "la page d'après les cinquante est demandée");
    assert!(batch.truncated, "« Trop loin » reste hors du lot sans que le lot le dise");
    assert_eq!(journal.matches("lot tronqué").count(), 1, "{journal}");
    assert_eq!(journal.matches("repère introuvable").count(), 1, "{journal}");
    // Deux canaux lus : le journal ne dit pas lesquels.
    for room in ["atlas:localhost", "budget:localhost"] {
        assert!(!journal.contains(room), "« {room} » dans le journal : {journal}");
    }
}

/// Sans repère, à la première lecture, une page entière d'événements
/// au-delà de la borne d'heure est la fin attendue de la remontée : le lot
/// n'est pas tronqué.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_repere_une_page_ancienne_arrete_la_remontee_sans_tronquer() {
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let old = |rank: u64| text(OTHER, &format!("$vieux-{rank}"), NOW - 2 * DAY - rank * 1000, "Vieux message");
    page(&server, ROOM, None, vec![text(OTHER, "$recent", NOW - HOUR, "Message récent")], Some("p2")).await;
    page(&server, ROOM, Some("p2"), (0..50).map(old).collect(), Some("p3")).await;

    let (batch, journal) = with_journal(collected(&client, &only(&[ROOM]), &Cursors::new())).await;
    assert_eq!(texts(&batch), ["Message récent"]);
    assert!(!batch.truncated, "la borne de la première lecture n'est pas un plafond");
    assert!(!journal.contains("lot tronqué"), "{journal}");
}

/// Un texte tapé qui commence comme une citation de repli (« > * < »,
/// « > < ») n'en est pas une s'il n'est pas une réponse (`m.in_reply_to`) :
/// il part entier. La citation de repli d'une vraie réponse, elle, est ôtée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_texte_qui_n_est_pas_une_reponse_garde_ses_lignes_citees() {
    const TYPED: &str = "> * <https://www.service-public.fr/demarche> : la nouvelle procédure\n> * <https://www.service-public.fr/formulaire> : le formulaire\n\nÀ appliquer dès lundi.";
    const HEART: &str = "> * <3 pour toute l'équipe\n\nMerci à tous";
    const ARROW: &str = "> <3 aussi\n\nBravo";
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let mut reply = text(OTHER, "$reponse", NOW - MINUTE, &format!("> * <{OTHER}> applaudit\n\nRéponse"));
    reply["content"]["m.relates_to"] = json!({ "m.in_reply_to": { "event_id": "$action" } });
    let events = vec![
        reply,
        text(OTHER, "$fleche", NOW - 2 * MINUTE, ARROW),
        text(OTHER, "$coeur", NOW - 3 * MINUTE, HEART),
        text(OTHER, "$tape", NOW - 4 * MINUTE, TYPED),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), [TYPED, HEART, ARROW, "Réponse"]);
}

/// Un message de fil porte un `m.in_reply_to` de repli (`is_falling_back`)
/// sans être une réponse : ses lignes citées tapées partent entières. Une
/// vraie réponse dans un fil (`is_falling_back` faux, ou absent) perd sa
/// citation de repli, qui porte l'identifiant de l'auteur cité.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_de_fil_garde_ses_lignes_citees_une_reponse_de_fil_les_perd() {
    const TYPED: &str =
        "> * <https://www.service-public.fr/demarche> : la nouvelle procédure\n\nÀ appliquer dès lundi.";
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let in_thread = |id: &str, minutes: u64, body: &str, falling_back: Option<bool>, quoted: &str| {
        let mut event = text(OTHER, id, NOW - minutes * MINUTE, body);
        let mut relation =
            json!({ "rel_type": "m.thread", "event_id": "$racine", "m.in_reply_to": { "event_id": quoted } });
        if let Some(falling_back) = falling_back {
            relation["is_falling_back"] = json!(falling_back);
        }
        event["content"]["m.relates_to"] = relation;
        event
    };
    let events = vec![
        // Une réponse montrée dans le fil (Element Android) : citation de repli sous le repli de fil.
        in_thread("$android", 0, &format!("> <{OTHER}> Le badge marche ?\n\nOui"), Some(true), "$question"),
        in_thread("$sans-drapeau", 1, &format!("> <{OTHER}> Et vendredi ?\n\nAussi"), None, "$question"),
        in_thread("$reponse", 2, &format!("> <{OTHER}> On se voit ?\n\nOui, à 14 h"), Some(false), "$question"),
        in_thread("$fil", 3, TYPED, Some(true), "$racine"),
        text(OTHER, "$racine", NOW - 4 * MINUTE, "Racine du fil"),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["Racine du fil", TYPED, "Oui, à 14 h", "Aussi", "Oui"]);
}

/// La synthèse écarte les messages directs marqués comme tels (`m.direct`,
/// ou règle d'accès `direct` : `exclusion`). Une conversation à deux sans
/// cette marque est lue comme un canal, et nommée comme lui.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_conversation_a_deux_sans_marque_privee_est_lue_comme_un_canal() {
    let server = mock_server().await;
    let pair = room_state("direct", vec![member("direct", OTHER, Some("Autre Membre"))]);
    let (_bench, client) = session(&server, json!({ DIRECT: pair })).await;
    page(&server, DIRECT, None, vec![text(OTHER, "$message", NOW - MINUTE, "Message à deux")], None).await;

    let batch = collected(&client, &only(&[DIRECT]), &Cursors::new()).await;
    assert_eq!(texts(&batch), ["Message à deux"]);
    assert_eq!(names(&batch), [("Canal sans nom", "Autre Membre")]);
}

/// Un message que l'appareil ne sait pas déchiffrer n'entre pas dans le lot :
/// il est compté, et le repère passe au-dessus de lui. Sous le repère, ou
/// supprimé, il ne compte pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_indechiffrable_se_compte_sans_entrer_dans_le_lot() {
    let server = mock_server().await;
    let (_bench, client) = session(&server, json!({ ROOM: channel("atlas", "Projet Atlas") })).await;
    let unreadable = |id: &str, ts: u64| {
        json!({
            "type": "m.room.encrypted", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
            "content": {
                "algorithm": "m.megolm.v1.aes-sha2", "ciphertext": "AwgAEnACgAkLmt6qF84IK++J7UDH2Za1YVchHyprqTqsg",
                "device_id": "APPAREIL", "sender_key": "IlRMeOPX2e0MurIyfWEucYBRVOEEUMrOHqn/8mLqMjA",
                "session_id": "session",
            },
        })
    };
    let mut redacted = unreadable("$supprime", NOW - 3 * MINUTE);
    redacted["content"] = json!({});
    redacted["unsigned"] = json!({ "redacted_because": {
        "type": "m.room.redaction", "content": {}, "event_id": "$suppression", "sender": OTHER,
        "origin_server_ts": NOW - 3 * MINUTE,
    } });
    let events = vec![
        text(OTHER, "$m2", NOW - MINUTE, "Après"),
        unreadable("$cle-en-retard", NOW - 2 * MINUTE),
        redacted,
        text(OTHER, "$m1", NOW - 4 * MINUTE, "Avant"),
        text(OTHER, "$repere", NOW - HOUR, "Dernier message lu"),
        unreadable("$deja-passe", NOW - 2 * HOUR),
    ];
    page(&server, ROOM, None, events, None).await;

    let batch = collected(&client, &only(&[ROOM]), &cursor_at(ROOM, "$repere", NOW - HOUR)).await;
    assert_eq!(texts(&batch), ["Avant", "Après"]);
    assert_eq!(batch.undecryptable, 1);
    assert_eq!(batch.cursors, cursor_at(ROOM, "$m2", NOW - MINUTE));
    assert!(!batch.truncated);
}
