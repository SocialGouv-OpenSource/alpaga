//! « Mes fils » (#113) : les fils où l'utilisateur a participé, demandés au
//! serveur salon par salon, lus ou non lus d'après les accusés de lecture,
//! puis rafraîchis après une réponse ; et l'accusé de lecture envoyé quand on
//! lit un canal. Le nombre de réponses sous les racines d'un canal (#288).
//! Sur le banc d'essai de `session_tests` : faux serveur Matrix, faux hôte,
//! sans réseau.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use crate::matrix::session_tests::mock_server;
use matrix_sdk::{
    config::SyncSettings,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, MockGuard, ResponseTemplate,
            matchers::{method, path, path_regex, query_param, query_param_is_missing},
        },
    },
};
use serde_json::{Value, json};

use super::session_tests::{Bench, open_for, user_id};

/// Le salon du faux serveur, déjà rejoint par l'utilisateur.
pub(super) const ROOM: &str = "!fils-essai:localhost";
/// L'autre membre du salon.
pub(super) const OTHER: &str = "@autre:localhost";
/// Un fil dont la dernière réponse est plus récente que l'accusé de lecture.
const ROOT_UNREAD: &str = "$racine-non-lue";
const REPLY_UNREAD: &str = "$reponse-non-lue";
/// Un fil lu jusqu'à sa dernière réponse, par un accusé propre au fil.
const ROOT_READ: &str = "$racine-lue";
const REPLY_READ: &str = "$reponse-lue";
/// Messages du canal : le premier est lu, le dernier pas encore.
const EARLIER: &str = "$ancien-message";
const LATEST: &str = "$dernier-message";

/// Le salon tel que le serveur l'envoie à la synchronisation : les deux
/// membres, deux messages de l'autre membre, et les accusés de l'utilisateur.
fn sync_response() -> Value {
    let me = user_id();
    let me = me.as_str();
    let state = |kind: &str, key: &str, sender: &str, id: &str, ts: u64, content: Value| json!({ "type": kind, "state_key": key, "sender": sender, "event_id": id, "origin_server_ts": ts, "content": content });
    let message = |id: &str, ts: u64, body: &str| {
        json!({
            "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
            "content": { "msgtype": "m.text", "body": body },
        })
    };
    json!({
        "next_batch": "s1",
        "rooms": { "join": { ROOM: {
            "state": { "events": [
                state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
                state("m.room.member", OTHER, OTHER, "$arrivee-autre", 2, json!({ "membership": "join", "displayname": "Autre Membre" })),
                state("m.room.member", me, me, "$arrivee-moi", 3, json!({ "membership": "join" })),
            ] },
            "timeline": {
                "events": [message(EARLIER, 5, "Bonjour"), message(LATEST, 40, "Où en est-on ?")],
                "limited": false,
                "prev_batch": "p0",
            },
            // Le fil lu jusqu'à sa dernière réponse, et le canal lu jusqu'au
            // premier message.
            "ephemeral": { "events": [{ "type": "m.receipt", "content": {
                REPLY_READ: { "m.read": { me: { "ts": 50, "thread_id": ROOT_READ } } },
                EARLIER: { "m.read": { me: { "ts": 20 } } },
            } }] },
        } } },
    })
}

/// Racine d'un fil telle que la liste du serveur la donne, avec le résumé du
/// fil : nombre de réponses et dernière réponse.
pub(super) fn thread_root(root: &str, body: &str, count: u32, reply: &str, reply_sender: &str, reply_ts: u64) -> Value {
    json!({
        "type": "m.room.message", "sender": OTHER, "event_id": root, "origin_server_ts": 1, "room_id": ROOM,
        "content": { "msgtype": "m.text", "body": body },
        "unsigned": { "m.relations": { "m.thread": {
            "latest_event": {
                "type": "m.room.message", "sender": reply_sender, "event_id": reply, "origin_server_ts": reply_ts,
                "room_id": ROOM,
                "content": {
                    "msgtype": "m.text", "body": "Réponse",
                    "m.relates_to": { "rel_type": "m.thread", "event_id": root },
                },
            },
            "count": count,
            "current_user_participated": true,
        } } },
    })
}

/// Une session ouverte sur le faux serveur, avec le salon synchronisé.
pub(super) async fn session_with_room(server: &MatrixMockServer) -> Bench {
    session_synced(server, sync_response()).await
}

/// Une session ouverte sur le faux serveur, après une synchronisation qui
/// renvoie `sync`.
///
/// La synchronisation glissante de l'app y reçoit la réponse sans rien de
/// neuf du banc (`mock_server()`) : refusée, elle ferait vider le cache
/// d'événements au bout de 5 s : sur une machine lente, avant que la timeline
/// montre les messages, qui ne reviendraient plus (#1126).
async fn session_synced(server: &MatrixMockServer, sync: Value) -> Bench {
    server.mock_versions().ok().mount().await;
    server.mock_room_state_encryption().plain().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());

    // Synchronisation classique, plus simple à simuler que la synchronisation
    // glissante de l'app : même base locale à l'arrivée.
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sync))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
    bench
}

/// Le serveur liste ces fils pour le salon (`GET /rooms/{id}/threads`).
pub(super) async fn threads_listed(server: &MatrixMockServer, chunk: Value) -> MockGuard {
    Mock::given(method("GET"))
        .and(path_regex(r"^/_matrix/client/v1/rooms/[^/]+/threads$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": chunk })))
        .mount_as_scoped(server.server())
        .await
}

/// Nombre de demandes de la liste des fils reçues par le faux serveur.
async fn thread_requests(server: &MatrixMockServer) -> usize {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|request| request.method.as_str() == "GET" && request.url.path().ends_with("/threads"))
        .count()
}

/// « Mes fils » tels que l'interface les reçoit, une fois la passe sur les
/// salons finie.
pub(super) async fn participated(bench: &Bench) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let update = serde_json::to_value(bench.service.clone().participated_threads().await.unwrap()).unwrap();
        if update["loading"] == json!(false) {
            return update;
        }
        assert!(Instant::now() < deadline, "passe sur les salons trop longue : {update:#}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Un fil de « Mes fils », par sa racine.
pub(super) fn thread<'a>(update: &'a Value, root: &str) -> &'a Value {
    update["items"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["root"]["eventId"] == root))
        .unwrap_or_else(|| panic!("fil {root} absent : {update:#}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mes_fils_lus_non_lus_puis_rafraichis() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let listed = threads_listed(
        &server,
        json!([
            thread_root(ROOT_UNREAD, "Question ouverte ?", 2, REPLY_UNREAD, OTHER, 30),
            thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35),
        ]),
    )
    .await;

    // Les deux fils, la réponse la plus récente d'abord.
    let update = participated(&bench).await;
    assert_eq!(update["items"].as_array().map(Vec::len), Some(2), "{update:#}");
    assert_eq!(update["items"][0]["root"]["eventId"], ROOT_READ);
    let unread = thread(&update, ROOT_UNREAD);
    assert_eq!(unread["roomId"], ROOM);
    assert_eq!(unread["root"]["body"], "Question ouverte ?");
    assert_eq!(unread["root"]["senderName"], "Autre Membre");
    assert_eq!(unread["root"]["thread"], json!({ "count": 2, "latestTs": 30, "latestSender": "Autre Membre" }));
    // Réponse plus récente que l'accusé du canal : à lire. L'autre fil est lu
    // jusqu'à sa dernière réponse.
    assert_eq!(unread["unread"], json!(true));
    assert_eq!(thread(&update, ROOT_READ)["unread"], json!(false));

    // Rouvrir la vue ne redemande rien au serveur : une passe par minute au plus.
    assert_eq!(thread_requests(&server).await, 1);
    participated(&bench).await;
    assert_eq!(thread_requests(&server).await, 1);

    // L'utilisateur répond dans le premier fil : le salon est redemandé, et le
    // fil remonte en tête, avec une réponse de plus, sans rien à lire.
    drop(listed);
    let _listed = threads_listed(
        &server,
        json!([
            thread_root(ROOT_UNREAD, "Question ouverte ?", 3, "$ma-reponse", &user_id(), 60),
            thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35),
        ]),
    )
    .await;
    bench.service.clone().refresh_participated(ROOM.to_owned()).await.unwrap();
    assert_eq!(thread_requests(&server).await, 2);
    let update = participated(&bench).await;
    assert_eq!(update["items"][0]["root"]["eventId"], ROOT_UNREAD, "{update:#}");
    assert_eq!(update["items"][0]["root"]["thread"]["count"], 3);
    assert_eq!(update["items"][0]["unread"], json!(false));
}

/// Le salon de `sync_response`, avec pour seuls accusés de lecture `receipts`.
fn sync_with_receipts(receipts: Value) -> Value {
    let mut sync = sync_response();
    sync["rooms"]["join"][ROOM]["ephemeral"]["events"][0]["content"] = receipts;
    sync
}

/// Un fil que l'utilisateur n'a jamais lu : aucun accusé de lecture propre au
/// fil, et sa dernière réponse est d'un autre. Il est à lire dès la liste du
/// serveur, même si le canal a été lu depuis : Alpaga et Tchap web rangent
/// l'accusé du canal dans le fil « main », qui ne dit rien des autres fils.
/// Le SDK le compte ainsi dès qu'il a la réponse en mémoire, donc à
/// l'ouverture du salon : « Mes fils » le disait lu jusque-là, et le compteur
/// de « Fils de discussion » montait salon après salon (#515).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fil_jamais_lu_a_lire_des_la_liste_du_serveur() {
    use super::unread_tests::{channel, message, reply, rooms_when, sync};

    let server = mock_server().await;
    let me = user_id();
    let me = me.as_str();
    let receipts = json!({ LATEST: { "m.read": { me: { "ts": 45, "thread_id": "main" } } } });
    let bench = session_synced(&server, sync_with_receipts(receipts)).await;
    let _listed =
        threads_listed(&server, json!([thread_root(ROOT_UNREAD, "Ma question", 1, REPLY_UNREAD, OTHER, 30)])).await;

    let update = participated(&bench).await;
    assert_eq!(thread(&update, ROOT_UNREAD)["unread"], json!(true), "{update:#}");

    // Le SDK dit la même chose une fois la réponse reçue : les deux sources
    // de « Fils de discussion » sont d'accord avant comme après.
    let events = vec![message(OTHER, ROOT_UNREAD, 1, "Ma question"), reply(REPLY_UNREAD, 30, ROOT_UNREAD)];
    sync(
        &bench,
        &server,
        json!({ "next_batch": "s2", "rooms": { "join": { ROOM: { "timeline": { "events": events } } } } }),
    )
    .await;
    rooms_when(&bench, "le fil compté par le SDK", |rooms| {
        channel(rooms, ROOM).is_some_and(|c| c["unreadThreads"] == json!([ROOT_UNREAD]))
    })
    .await;
}

/// Ce qui fait toujours passer un fil sans accusé propre pour lu : sa dernière
/// réponse est de l'utilisateur, ou un client qui ne connaît pas les fils a lu
/// le salon depuis (accusé hors fil, plus récent que la réponse).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fil_sans_accuse_lu_par_sa_reponse_ou_par_un_accuse_hors_fil() {
    let server = mock_server().await;
    let me = user_id();
    let bench =
        session_synced(&server, sync_with_receipts(json!({ LATEST: { "m.read": { me.as_str(): { "ts": 45 } } } })))
            .await;
    let _listed = threads_listed(
        &server,
        json!([
            thread_root(ROOT_READ, "Lu avec le salon", 1, REPLY_READ, OTHER, 30),
            thread_root(ROOT_UNREAD, "Réponse arrivée depuis", 1, REPLY_UNREAD, OTHER, 60),
            thread_root("$racine-repondue", "J'ai répondu en dernier", 2, "$ma-reponse", &me, 70),
        ]),
    )
    .await;

    let update = participated(&bench).await;
    assert_eq!(thread(&update, ROOT_READ)["unread"], json!(false), "{update:#}");
    assert_eq!(thread(&update, ROOT_UNREAD)["unread"], json!(true), "{update:#}");
    assert_eq!(thread(&update, "$racine-repondue")["unread"], json!(false), "{update:#}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accuse_de_lecture_du_canal() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    Mock::given(method("POST"))
        .and(path_regex(r"/receipt/m\.read/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;

    // Le canal affiché jusqu'à son dernier message, puis lu.
    let timeline = bench.service.timeline(ROOM, None).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let shown: Vec<String> =
            timeline.items().await.iter().filter_map(|item| Some(item.as_event()?.event_id()?.to_string())).collect();
        if shown.last().map(String::as_str) == Some(LATEST) {
            break;
        }
        assert!(Instant::now() < deadline, "messages affichés : {shown:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    bench.service.clone().mark_read(ROOM.to_owned(), None).await.unwrap();

    // Un seul accusé, pour le dernier message.
    let receipts: Vec<String> = server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|request| request.method.as_str() == "POST" && request.url.path().contains("/receipt/m.read/"))
        .map(|request| request.url.path().to_owned())
        .collect();
    assert_eq!(receipts.len(), 1, "{receipts:?}");
    let event = receipts[0].rsplit('/').next().unwrap_or_default();
    assert!(event == LATEST || event == LATEST.replacen('$', "%24", 1), "{receipts:?}");
}

/// Racine envoyée avec le résumé de son fil (7 réponses), dont le SDK n'a vu
/// passer qu'une réponse.
const ROOT_BUNDLED: &str = "$racine-resumee";
/// Racine dont le SDK a vu 2 réponses ; la liste des fils du serveur en compte 4.
const ROOT_LISTED: &str = "$racine-listee";
/// Racine dont le SDK a vu 3 réponses ; la liste du serveur, en retard, en
/// compte 1.
const ROOT_SEEN: &str = "$racine-vue";
/// Racines que le SDK croit sans réponse : il ne connaît leur fil que par un
/// accusé de lecture posé dedans depuis un autre appareil. Le serveur compte 3
/// réponses à la première, aucune à la seconde.
const ROOT_EMPTY: &str = "$racine-vide";
const ROOT_DEAD: &str = "$racine-sans-reponse";

/// Le salon avec ses fils, tel que le serveur l'envoie à la synchronisation :
/// les racines, les réponses que le SDK voit passer, et les accusés de lecture
/// de l'utilisateur dans les fils dont il n'a vu aucune réponse.
fn channel_sync() -> Value {
    let me = user_id();
    let me = me.as_str();
    let state = |kind: &str, key: &str, sender: &str, id: &str, ts: u64, content: Value| json!({ "type": kind, "state_key": key, "sender": sender, "event_id": id, "origin_server_ts": ts, "content": content });
    let message = |id: &str, ts: u64, body: &str| {
        json!({
            "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
            "content": { "msgtype": "m.text", "body": body },
        })
    };
    let reply = |id: &str, ts: u64, root: &str| {
        json!({
            "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
            "content": {
                "msgtype": "m.text", "body": "Réponse",
                "m.relates_to": { "rel_type": "m.thread", "event_id": root, "is_falling_back": true, "m.in_reply_to": { "event_id": root } },
            },
        })
    };
    let mut bundled = message(ROOT_BUNDLED, 10, "Question résumée");
    bundled["unsigned"] = json!({ "m.relations": { "m.thread": {
        "latest_event": reply("$reponse-resumee", 11, ROOT_BUNDLED), "count": 7, "current_user_participated": false,
    } } });
    json!({
        "next_batch": "s1",
        "rooms": { "join": { ROOM: {
            "state": { "events": [
                state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
                state("m.room.member", OTHER, OTHER, "$arrivee-autre", 2, json!({ "membership": "join", "displayname": "Autre Membre" })),
                state("m.room.member", me, me, "$arrivee-moi", 3, json!({ "membership": "join" })),
            ] },
            "timeline": {
                "events": [
                    bundled,
                    reply("$reponse-resumee", 11, ROOT_BUNDLED),
                    message(ROOT_LISTED, 12, "Question listée"),
                    reply("$reponse-listee-1", 13, ROOT_LISTED),
                    reply("$reponse-listee-2", 14, ROOT_LISTED),
                    message(ROOT_SEEN, 15, "Question vue"),
                    reply("$reponse-vue-1", 16, ROOT_SEEN),
                    reply("$reponse-vue-2", 17, ROOT_SEEN),
                    reply("$reponse-vue-3", 18, ROOT_SEEN),
                    message(ROOT_EMPTY, 19, "Question sans réponse vue"),
                    message(ROOT_DEAD, 20, "Question restée sans réponse"),
                ],
                "limited": false,
                "prev_batch": "p0",
            },
            "ephemeral": { "events": [{ "type": "m.receipt", "content": {
                "$reponse-vide-lue": { "m.read": { me: { "ts": 30, "thread_id": ROOT_EMPTY } } },
                "$reponse-morte-lue": { "m.read": { me: { "ts": 31, "thread_id": ROOT_DEAD } } },
            } }] },
        } } },
    })
}

/// Nombre de réponses affiché sous chaque message du canal, dans le dernier
/// envoi de sa timeline à l'interface (rien : pas de fil affiché).
fn shown_counts(bench: &Bench) -> HashMap<String, Option<u64>> {
    let updates = bench.emitted("timeline");
    let Some(update) = updates.iter().rev().find(|update| update["roomId"] == ROOM && update["threadRoot"].is_null())
    else {
        return HashMap::new();
    };
    update["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| Some((item["eventId"].as_str()?.to_owned(), item["thread"]["count"].as_u64())))
        .collect()
}

/// Événements demandés un à un au serveur (`GET /rooms/{id}/event/{id}`).
async fn events_asked(server: &MatrixMockServer) -> Vec<String> {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|request| request.method.as_str() == "GET" && request.url.path().contains("/event/"))
        .filter_map(|request| Some(request.url.path().rsplit('/').next()?.replacen("%24", "$", 1)))
        .collect()
}

/// Le nombre affiché sous une racine est le plus grand des trois : celui du
/// SDK (réponses vues passer), celui de la liste des fils du serveur, et celui
/// du résumé joint à la racine. Une racine que le SDK croit sans réponse est
/// demandée au serveur, une seule fois (#288).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nombre_de_reponses_des_fils_d_un_canal() {
    let server = mock_server().await;
    let bench = session_synced(&server, channel_sync()).await;
    let _listed = threads_listed(
        &server,
        json!([
            thread_root(ROOT_LISTED, "Question listée", 4, "$reponse-listee-4", OTHER, 40),
            thread_root(ROOT_SEEN, "Question vue", 1, "$reponse-vue-1", OTHER, 16),
        ]),
    )
    .await;
    // Une à une, le serveur joint à la racine le nombre de réponses de son fil :
    // 3 pour la première, aucun résumé pour l'autre, restée sans réponse.
    let mut empty = thread_root(ROOT_EMPTY, "Question sans réponse vue", 3, "$reponse-vide-3", OTHER, 35);
    empty["origin_server_ts"] = json!(19);
    let mut dead = thread_root(ROOT_DEAD, "Question restée sans réponse", 0, "", OTHER, 0);
    dead["origin_server_ts"] = json!(20);
    dead.as_object_mut().unwrap().remove("unsigned");
    for (root, event) in [(ROOT_EMPTY, empty), (ROOT_DEAD, dead)] {
        Mock::given(method("GET"))
            .and(path_regex(format!(r"/event/(%24|\$){}$", &root[1..])))
            .respond_with(ResponseTemplate::new(200).set_body_json(event))
            .mount(server.server())
            .await;
    }

    // Le canal ouvert, ses fils comptés : la liste des fils du serveur arrive
    // à l'ouverture, les racines que le SDK croit vides juste après.
    bench.service.timeline(ROOM, None).await.unwrap();
    let expected: HashMap<String, Option<u64>> = [
        (ROOT_BUNDLED, Some(7)),
        (ROOT_LISTED, Some(4)),
        (ROOT_SEEN, Some(3)),
        (ROOT_EMPTY, Some(3)),
        (ROOT_DEAD, None),
    ]
    .into_iter()
    .map(|(root, count)| (root.to_owned(), count))
    .collect();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let shown = shown_counts(&bench);
        let roots: HashMap<String, Option<u64>> =
            shown.into_iter().filter(|(id, _)| expected.contains_key(id)).collect();
        // La racine restée sans réponse n'affiche rien, avant comme après sa
        // demande, et part après l'autre : la liste des fils, arrivée entre les
        // deux, montrait déjà les nombres attendus. Sa demande s'attend donc
        // aussi (#1026).
        let asked = events_asked(&server).await;
        if roots == expected && asked.iter().any(|id| id == ROOT_DEAD) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "réponses affichées : {roots:?}, attendues : {expected:?}, demandées : {asked:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Seules les racines que le SDK croit vides sont demandées une à une, une
    // fois chacune, même quand le canal est de nouveau envoyé à l'interface.
    let once = |asked: &[String]| {
        for root in [ROOT_BUNDLED, ROOT_LISTED, ROOT_SEEN, ROOT_EMPTY, ROOT_DEAD] {
            let times = asked.iter().filter(|id| *id == root).count();
            let wanted = usize::from(root == ROOT_EMPTY || root == ROOT_DEAD);
            assert_eq!(times, wanted, "{root} demandée {times} fois : {asked:?}");
        }
    };
    once(&events_asked(&server).await);
    bench.service.reemit(ROOM, None).await;
    bench.service.reemit(ROOM, None).await;
    assert_eq!(shown_counts(&bench).get(ROOT_DEAD), Some(&None), "la racine restée sans réponse n'a pas de fil");
    once(&events_asked(&server).await);
}

/// Un canal en sourdine se tait aussi dans « Mes fils » : un fil non lu n'y
/// compte plus, sauf si une réponse mentionne l'utilisateur (`m.mentions`).
/// La règle de sourdine passe avant celles des mentions : le SDK ne les voit
/// pas, elles se lisent dans la réponse (#378).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mes_fils_d_un_canal_en_sourdine() {
    const ROOT_MENTION: &str = "$racine-mention";
    let me = user_id();
    let mut sync = sync_response();
    sync["account_data"] = json!({ "events": [{ "type": "m.push_rules", "content": { "global": {
        "override": [{
            "rule_id": ROOM, "default": false, "enabled": true, "actions": [],
            "conditions": [{ "kind": "event_match", "key": "room_id", "pattern": ROOM }],
        }],
        "room": [], "content": [], "sender": [], "underride": [],
    } } }] });
    let server = mock_server().await;
    let bench = session_synced(&server, sync).await;
    let mut mention = thread_root(ROOT_MENTION, "Avis demandé", 1, "$reponse-mention", OTHER, 32);
    mention["unsigned"]["m.relations"]["m.thread"]["latest_event"]["content"]["m.mentions"] =
        json!({ "user_ids": [me.as_str()] });
    let _listed = threads_listed(
        &server,
        json!([thread_root(ROOT_UNREAD, "Question ouverte ?", 2, REPLY_UNREAD, OTHER, 30), mention]),
    )
    .await;

    let update = participated(&bench).await;
    assert_eq!(thread(&update, ROOT_UNREAD)["unread"], json!(false), "sourdine : {update:#}");
    assert_eq!(thread(&update, ROOT_MENTION)["unread"], json!(true), "mention : {update:#}");
}

/// Le serveur sert ce fil : sa racine (`GET /event`) et ses réponses, en une
/// page (`GET /relations`, de la plus récente à la plus ancienne).
async fn thread_served(server: &MatrixMockServer, root: &str, newest_first: Vec<Value>) {
    Mock::given(method("GET"))
        .and(path_regex(format!(r"/relations/(%24|\$){}$", &root[1..])))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": newest_first })))
        .mount(server.server())
        .await;
    let mut event = thread_root(root, "Question", 0, "", OTHER, 0);
    event.as_object_mut().unwrap().remove("unsigned");
    Mock::given(method("GET"))
        .and(path_regex(format!(r"/event/(%24|\$){}$", &root[1..])))
        .respond_with(ResponseTemplate::new(200).set_body_json(event))
        .mount(server.server())
        .await;
}

/// Messages de la timeline d'un fil, une fois `count` messages affichés.
async fn thread_shown(bench: &Bench, root: &str, count: usize) {
    let timeline = bench.service.timeline(ROOM, Some(root)).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let shown = timeline.items().await.iter().filter(|item| item.as_event().is_some()).count();
        if shown == count {
            return;
        }
        assert!(Instant::now() < deadline, "{shown} messages affichés dans {root}, {count} attendus");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Accusés de lecture reçus par le faux serveur : l'évènement visé et le fil.
async fn receipts_sent(server: &MatrixMockServer) -> Vec<(String, Value)> {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|request| request.method.as_str() == "POST" && request.url.path().contains("/receipt/m.read/"))
        .map(|request| {
            let event = request.url.path().rsplit('/').next().unwrap_or_default().replacen("%24", "$", 1);
            (event, serde_json::from_slice::<Value>(&request.body).unwrap_or_default()["thread_id"].clone())
        })
        .collect()
}

/// L'accusé de lecture d'un fil va à sa dernière réponse, jamais à la racine
/// d'un fil sans réponse, que Synapse refuse (« is not related to thread »,
/// #488).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accuse_de_lecture_d_un_fil() {
    const ROOT_NEW: &str = "$racine-sans-fil";
    const ROOT_CUT: &str = "$racine-repondue";
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    Mock::given(method("POST"))
        .and(path_regex(r"/receipt/m\.read/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;
    let reply = |id: &str, ts: u64| {
        json!({
            "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts, "room_id": ROOM,
            "content": { "msgtype": "m.text", "body": "Réponse", "m.relates_to": { "rel_type": "m.thread", "event_id": ROOT_CUT } },
        })
    };
    thread_served(&server, ROOT_NEW, vec![]).await;
    thread_served(&server, ROOT_CUT, vec![reply("$reponse-derniere", 30), reply("$reponse-premiere", 20)]).await;

    // Un fil que l'on ouvre sur un message sans réponse : rien à lire.
    thread_shown(&bench, ROOT_NEW, 1).await;
    bench.service.clone().mark_read(ROOM.to_owned(), Some(ROOT_NEW.to_owned())).await.unwrap();
    assert_eq!(receipts_sent(&server).await, vec![]);

    // Un fil avec deux réponses : la dernière, avec le fil pour `thread_id`.
    thread_shown(&bench, ROOT_CUT, 3).await;
    bench.service.clone().mark_read(ROOM.to_owned(), Some(ROOT_CUT.to_owned())).await.unwrap();
    assert_eq!(receipts_sent(&server).await, vec![("$reponse-derniere".to_owned(), json!(ROOT_CUT))]);
}

/// Un fil plus long qu'une page du serveur s'affiche en entier, jusqu'à sa
/// racine (#490, #392) : 120 réponses, servies 50 par 50.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fil_plus_long_qu_une_page() {
    const ROOT_LONG: &str = "$racine-longue";
    const REPLIES: usize = 120;
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let reply = |i: usize| {
        json!({
            "type": "m.room.message", "sender": OTHER, "event_id": format!("$reponse-longue-{i}"),
            "origin_server_ts": 100 + i, "room_id": ROOM,
            "content": {
                "msgtype": "m.text", "body": format!("Réponse {i}"),
                "m.relates_to": { "rel_type": "m.thread", "event_id": ROOT_LONG },
            },
        })
    };
    // Du plus récent au plus ancien : 119 à 70, 69 à 20, puis 19 à 0.
    let page = |from: usize, to: usize, next: Option<&str>| {
        let chunk: Vec<Value> = (to..from).rev().map(reply).collect();
        let mut body = json!({ "chunk": chunk });
        if let Some(next) = next {
            body["next_batch"] = json!(next);
        }
        ResponseTemplate::new(200).set_body_json(body)
    };
    let relations = r"/relations/";
    Mock::given(method("GET"))
        .and(path_regex(relations))
        .and(query_param_is_missing("from"))
        .respond_with(page(REPLIES, 70, Some("t1")))
        .mount(server.server())
        .await;
    Mock::given(method("GET"))
        .and(path_regex(relations))
        .and(query_param("from", "t1"))
        .respond_with(page(70, 20, Some("t2")))
        .mount(server.server())
        .await;
    Mock::given(method("GET"))
        .and(path_regex(relations))
        .and(query_param("from", "t2"))
        .respond_with(page(20, 0, None))
        .mount(server.server())
        .await;
    Mock::given(method("GET"))
        .and(path_regex(format!(r"/event/(%24|\$){}$", &ROOT_LONG[1..])))
        .respond_with(ResponseTemplate::new(200).set_body_json(thread_root(
            ROOT_LONG,
            "Longue discussion",
            REPLIES as u32,
            "$reponse-longue-119",
            OTHER,
            219,
        )))
        .mount(server.server())
        .await;

    let timeline = bench.service.timeline(ROOM, Some(ROOT_LONG)).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let shown: Vec<String> =
            timeline.items().await.iter().filter_map(|item| Some(item.as_event()?.event_id()?.to_string())).collect();
        if shown.len() == REPLIES + 1 {
            assert_eq!(shown[0], ROOT_LONG);
            assert_eq!(shown[1], "$reponse-longue-0");
            assert_eq!(shown[REPLIES], "$reponse-longue-119");
            break;
        }
        assert!(Instant::now() < deadline, "{} messages affichés sur {}", shown.len(), REPLIES + 1);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Un fil dont des réponses sont arrivées pendant que le salon n'était pas
/// ouvert : la synchronisation n'en a livré que les dernières, après un trou.
/// À l'ouverture, le fil les montre toutes, dans l'ordre (#490).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fil_troue_par_la_synchronisation() {
    const ROOT_GAP: &str = "$racine-trouee";
    let reply = |i: u64| {
        json!({
            "type": "m.room.message", "sender": OTHER, "event_id": format!("$reponse-trouee-{i}"),
            "origin_server_ts": 100 + i, "room_id": ROOM,
            "content": {
                "msgtype": "m.text", "body": format!("Réponse {i}"),
                "m.relates_to": { "rel_type": "m.thread", "event_id": ROOT_GAP },
            },
        })
    };
    // Première synchronisation : la racine et la première réponse.
    let mut first = sync_response();
    let mut root = thread_root(ROOT_GAP, "Question", 0, "", OTHER, 0);
    root.as_object_mut().unwrap().remove("unsigned");
    root["origin_server_ts"] = json!(50);
    let events = first["rooms"]["join"][ROOM]["timeline"]["events"].as_array_mut().unwrap();
    events.push(root);
    events.push(reply(1));
    let server = mock_server().await;
    let bench = session_synced(&server, first).await;

    // Le serveur : toutes les réponses depuis la fin, et celles d'avant le trou.
    let newest_first = |to: u64| (1..=to).rev().map(reply).collect::<Vec<_>>();
    Mock::given(method("GET"))
        .and(path_regex(r"/relations/"))
        .and(query_param_is_missing("from"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": newest_first(5) })))
        .mount(server.server())
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"/relations/"))
        .and(query_param("from", "p-trou"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": newest_first(3) })))
        .mount(server.server())
        .await;

    // Seconde synchronisation, limitée : les réponses 4 et 5, après un trou
    // où sont passées les réponses 2 et 3.
    let second = json!({
        "next_batch": "s2",
        "rooms": { "join": { ROOM: {
            "timeline": { "events": [reply(4), reply(5)], "limited": true, "prev_batch": "p-trou" },
        } } },
    });
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(second))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();

    let expected: Vec<String> =
        std::iter::once(ROOT_GAP.to_owned()).chain((1..=5).map(|i| format!("$reponse-trouee-{i}"))).collect();
    let timeline = bench.service.timeline(ROOM, Some(ROOT_GAP)).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let shown: Vec<String> =
            timeline.items().await.iter().filter_map(|item| Some(item.as_event()?.event_id()?.to_string())).collect();
        if shown == expected {
            break;
        }
        assert!(Instant::now() < deadline, "messages affichés : {shown:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Le serveur liste ces fils pour le salon, et dit s'il en reste d'autres pages
/// (`next_batch`).
async fn threads_page(server: &MatrixMockServer, chunk: Value, more: bool) -> MockGuard {
    let body = if more { json!({ "chunk": chunk, "next_batch": "suite" }) } else { json!({ "chunk": chunk }) };
    Mock::given(method("GET"))
        .and(path_regex(r"^/_matrix/client/v1/rooms/[^/]+/threads$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount_as_scoped(server.server())
        .await
}

/// Dans un salon riche en fils, le serveur ne donne que sa première page : les
/// fils les plus récemment actifs, parmi lesquels il garde ceux où l'on a
/// participé. Un fil de « Mes fils » qui n'y est plus, parce que d'autres fils
/// du salon ont eu des réponses depuis, existe toujours : il reste dans la
/// liste, au lieu d'en disparaître à la demande suivante (#517). Son état lu
/// ou non lu suit les accusés de lecture. Une liste complète sans lui le
/// retire.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mes_fils_gardes_quand_le_serveur_ne_donne_qu_une_page() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let unread = || thread_root(ROOT_UNREAD, "Question ouverte ?", 2, REPLY_UNREAD, OTHER, 30);
    let read = || thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35);
    let listed = threads_page(&server, json!([unread(), read()]), true).await;
    let update = participated(&bench).await;
    assert_eq!(update["items"].as_array().map(Vec::len), Some(2), "{update:#}");

    // D'autres fils du salon ont eu des réponses : le fil non lu a quitté la
    // première page. Il reste, toujours à lire.
    drop(listed);
    let listed = threads_page(&server, json!([read()]), true).await;
    bench.service.clone().refresh_participated(ROOM.to_owned()).await.unwrap();
    let update = participated(&bench).await;
    assert_eq!(update["items"].as_array().map(Vec::len), Some(2), "{update:#}");
    let kept = thread(&update, ROOT_UNREAD);
    assert_eq!(kept["root"]["thread"], json!({ "count": 2, "latestTs": 30, "latestSender": "Autre Membre" }));
    assert_eq!(kept["unread"], json!(true));

    // Le fil est lu (accusé propre au fil, sur sa dernière réponse) : il
    // reste dans la liste, sans rien à lire.
    let me = user_id();
    let receipt = json!({ "type": "m.receipt", "content": {
        REPLY_UNREAD: { "m.read": { me.as_str(): { "ts": 60, "thread_id": ROOT_UNREAD } } },
    } });
    super::unread_tests::sync(
        &bench,
        &server,
        json!({ "next_batch": "s2", "rooms": { "join": { ROOM: { "ephemeral": { "events": [receipt] } } } } }),
    )
    .await;
    bench.service.clone().refresh_participated(ROOM.to_owned()).await.unwrap();
    let update = participated(&bench).await;
    assert_eq!(thread(&update, ROOT_UNREAD)["unread"], json!(false), "{update:#}");

    // Liste complète, sans autre page, où le fil n'est plus : il sort.
    drop(listed);
    let _listed = threads_page(&server, json!([read()]), false).await;
    bench.service.clone().refresh_participated(ROOM.to_owned()).await.unwrap();
    let update = participated(&bench).await;
    assert_eq!(update["items"].as_array().map(Vec::len), Some(1), "{update:#}");
    assert_eq!(update["items"][0]["root"]["eventId"], ROOT_READ);
}

/// Le serveur donne cette page des fils d'un salon : celle qui suit `from`, ou la première.
async fn threads_page_after(server: &MatrixMockServer, from: Option<&str>, chunk: Value, next: Option<&str>) {
    let page = Mock::given(method("GET")).and(path_regex(r"^/_matrix/client/v1/rooms/[^/]+/threads$"));
    let page = match from {
        Some(from) => page.and(query_param("from", from)),
        None => page.and(query_param_is_missing("from")),
    };
    let mut body = json!({ "chunk": chunk });
    if let Some(next) = next {
        body["next_batch"] = json!(next);
    }
    page.respond_with(ResponseTemplate::new(200).set_body_json(body)).mount(server.server()).await;
}

/// Racines de « Mes fils », triées.
pub(super) fn roots(update: &Value) -> Vec<&str> {
    let items = update["items"].as_array().unwrap();
    let mut roots: Vec<&str> = items.iter().filter_map(|item| item["root"]["eventId"].as_str()).collect();
    roots.sort_unstable();
    roots
}

/// Le serveur choisit d'abord les fils les plus récemment actifs du canal, puis garde ceux
/// où l'on a participé : une page peut être vide et avoir une suite. La première recherche
/// lit les pages jusqu'aux 100 fils les plus récents (#1644), pas au-delà ; les suivantes
/// n'en lisent qu'une, et ne perdent pas les fils des autres pages.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mes_fils_au_dela_de_la_premiere_page() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let read = thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35);
    let unread = thread_root(ROOT_UNREAD, "Question ouverte ?", 2, REPLY_UNREAD, OTHER, 30);
    let trop_ancien = thread_root("$racine-101", "Trop ancien", 1, "$reponse-101", OTHER, 10);
    threads_page_after(&server, None, json!([]), Some("p2")).await;
    threads_page_after(&server, Some("p2"), json!([read]), Some("p3")).await;
    threads_page_after(&server, Some("p3"), json!([]), Some("p4")).await;
    threads_page_after(&server, Some("p4"), json!([]), Some("p5")).await;
    threads_page_after(&server, Some("p5"), json!([unread]), Some("p6")).await;
    threads_page_after(&server, Some("p6"), json!([trop_ancien]), None).await;

    let update = participated(&bench).await;
    assert_eq!(roots(&update), [ROOT_READ, ROOT_UNREAD], "{update:#}");
    assert_eq!(thread_requests(&server).await, 5);

    bench.service.clone().refresh_participated(ROOM.to_owned()).await.unwrap();
    assert_eq!(roots(&participated(&bench).await), [ROOT_READ, ROOT_UNREAD]);
    assert_eq!(thread_requests(&server).await, 6, "une seule page une fois le canal lu");
}

/// Un canal arrivé pendant la recherche est cherché avant qu'elle se dise finie (#1644).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mes_fils_d_un_canal_arrive_pendant_la_recherche() {
    const ARRIVE: &str = "!arrive-apres:localhost";
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let liste = |salon: &str, racine: Value| {
        Mock::given(method("GET")).and(path_regex(format!("/rooms/[^/]*{salon}[^/]*/threads$"))).respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "chunk": [racine] })).set_delay(Duration::from_secs(2)),
        )
    };
    liste("fils-essai", thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35))
        .mount(server.server())
        .await;
    let mut ailleurs = thread_root(ROOT_UNREAD, "Question ouverte ?", 2, REPLY_UNREAD, OTHER, 30);
    ailleurs["room_id"] = json!(ARRIVE);
    liste("arrive-apres", ailleurs).mount(server.server()).await;

    bench.service.clone().participated_threads().await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while thread_requests(&server).await == 0 {
        assert!(Instant::now() < deadline, "recherche jamais partie");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut salon = sync_response()["rooms"]["join"][ROOM].clone();
    salon["ephemeral"] = json!({ "events": [] });
    super::unread_tests::sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "join": { ARRIVE: salon } } }))
        .await;

    let update = participated(&bench).await;
    assert_eq!(roots(&update), [ROOT_READ, ROOT_UNREAD], "{update:#}");
    assert_eq!(thread_requests(&server).await, 2);
}

/// Le serveur refuse une fois la liste d'un canal : elle est redemandée à la fin de la
/// recherche (#1644).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mes_fils_d_un_canal_refuse_une_fois() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let read = thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35);
    threads_page_after(&server, None, json!([read]), None).await;
    Mock::given(method("GET"))
        .and(path_regex("/threads$"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "Refusé" })))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(server.server())
        .await;

    let update = participated(&bench).await;
    assert_eq!(roots(&update), [ROOT_READ], "{update:#}");
    assert_eq!(thread_requests(&server).await, 2);
}

/// Le serveur refuse deux fois la deuxième page d'un canal. Ce que la première a donné est
/// gardé, et la demande suivante reprend toutes les pages (#1644).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mes_fils_d_un_canal_lu_a_moitie() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let read = thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35);
    let unread = thread_root(ROOT_UNREAD, "Question ouverte ?", 2, REPLY_UNREAD, OTHER, 30);
    threads_page_after(&server, None, json!([read]), Some("p2")).await;
    threads_page_after(&server, Some("p2"), json!([unread]), None).await;
    Mock::given(method("GET"))
        .and(path_regex("/threads$"))
        .and(query_param("from", "p2"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "Refusé" })))
        .up_to_n_times(2)
        .with_priority(1)
        .mount(server.server())
        .await;

    assert_eq!(roots(&participated(&bench).await), [ROOT_READ]);
    assert_eq!(thread_requests(&server).await, 4, "deux pages, puis un seul nouvel essai");

    bench.service.clone().refresh_participated(ROOM.to_owned()).await.unwrap();
    assert_eq!(roots(&participated(&bench).await), [ROOT_READ, ROOT_UNREAD]);
    assert_eq!(thread_requests(&server).await, 6);
}

/// « Tous les fils » ne demande que les salons nommés, ceux de tous, et une page par salon ;
/// un salon refusé est redemandé une fois, puis nommé (#1644).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tous_les_fils_des_canaux_de_l_equipe() {
    const REFUSE: &str = "!refuse:localhost";
    const AILLEURS: &str = "!autre-equipe:localhost";
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let mut salon = sync_response()["rooms"]["join"][ROOM].clone();
    salon["ephemeral"] = json!({ "events": [] });
    let salons = json!({ REFUSE: salon.clone(), AILLEURS: salon });
    super::unread_tests::sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "join": salons } })).await;
    let read = thread_root(ROOT_READ, "Question réglée", 4, REPLY_READ, OTHER, 35);
    threads_page_after(&server, None, json!([read]), Some("p2")).await;
    Mock::given(method("GET"))
        .and(path_regex("/rooms/[^/]*refuse[^/]*/threads$"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "Refusé" })))
        .with_priority(1)
        .mount(server.server())
        .await;
    let salons = vec![ROOM.to_owned(), REFUSE.to_owned()];
    bench.service.clone().all_threads(salons).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let update = loop {
        if let Some(update) = bench.emitted("all-threads").pop().filter(|update| update["loading"] == json!(false)) {
            break update;
        }
        assert!(Instant::now() < deadline, "recherche trop longue");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(roots(&update), [ROOT_READ], "{update:#}");
    assert_eq!(update["missing"], json!([REFUSE]));
    let recues = server.server().received_requests().await.unwrap();
    let demandes: Vec<_> = recues.iter().filter(|recue| recue.url.path().ends_with("/threads")).collect();
    assert_eq!(demandes.len(), 3, "une page, et deux essais pour le salon refusé");
    assert!(demandes.iter().all(|demande| !demande.url.query().unwrap_or_default().contains("participated")));
    assert!(demandes.iter().all(|demande| !demande.url.path().contains("autre-equipe")));

    // La vue rouverte aussitôt : le salon lu n'est pas redemandé, et la réponse dit que c'est fini.
    let encore = bench.service.clone().all_threads(vec![ROOM.to_owned()]).await.unwrap();
    assert!(!encore.loading);
    assert_eq!(encore.items.len(), 1);
}

/// Un lien ne dit pas qu'un message est dans un fil : le message, si (#1646).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_fil_d_un_message_vise_par_un_lien() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let sert = async |id: &str, fil: Option<&str>| {
        let mut message = json!({
            "type": "m.room.message", "room_id": ROOM, "sender": OTHER, "event_id": id, "origin_server_ts": 100,
            "content": { "msgtype": "m.text", "body": "Bonjour" },
        });
        if let Some(racine) = fil {
            message["content"]["m.relates_to"] = json!({ "rel_type": "m.thread", "event_id": racine });
        }
        Mock::given(method("GET"))
            .and(path_regex(format!("/event/.*{}$", id.trim_start_matches('$'))))
            .respond_with(ResponseTemplate::new(200).set_body_json(message))
            .mount(server.server())
            .await;
    };
    sert("$dans-un-fil", Some("$sa-racine")).await;
    sert("$dans-le-canal", None).await;
    let fil = async |id: &str| bench.service.thread_of(ROOM.to_owned(), id.to_owned()).await;
    assert_eq!(fil("$dans-un-fil").await.unwrap().as_deref(), Some("$sa-racine"));
    assert_eq!(fil("$dans-le-canal").await.unwrap(), None);
    assert!(fil("pas un message").await.is_err());
}

/// Une notification ou un lien mène à un fil dont le premier message n'est pas déchiffré :
/// le fil s'ouvre quand même, sa racine en tête, et ses réponses se lisent (#1646).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fil_dont_le_premier_message_n_est_pas_dechiffre() {
    const RACINE: &str = "$racine-chiffree";
    const REPONSE: &str = "$reponse-chiffree";
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let chiffre = |id: &str, ts: u64| {
        json!({
            "type": "m.room.encrypted", "sender": OTHER, "event_id": id, "origin_server_ts": ts, "room_id": ROOM,
            "content": {
                "algorithm": "m.megolm.v1.aes-sha2", "ciphertext": "AwgAEnACgAkLmt6qF84IK++J7UDH2Za1YVchHyprqTqsg",
                "device_id": "APPAREIL", "sender_key": "IlRMeOPX2e0MurIyfWEucYBRVOEEUMrOHqn/8mLqMjA",
                "session_id": "session",
            },
        })
    };
    let fil = json!({ "rel_type": "m.thread", "event_id": RACINE });
    let mut reponse = chiffre(REPONSE, 30);
    reponse["content"]["m.relates_to"] = fil.clone();
    let lisible = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": "$reponse-lisible", "origin_server_ts": 20,
        "room_id": ROOM, "content": { "msgtype": "m.text", "body": "Réponse", "m.relates_to": fil },
    });
    for (id, event) in [(RACINE, chiffre(RACINE, 10)), (REPONSE, reponse.clone())] {
        Mock::given(method("GET"))
            .and(path_regex(format!(r"/event/(%24|\$){}$", &id[1..])))
            .respond_with(ResponseTemplate::new(200).set_body_json(event))
            .mount(server.server())
            .await;
    }
    Mock::given(method("GET"))
        .and(path_regex(r"/relations/(%24|\$)racine-chiffree$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": [reponse, lisible] })))
        .mount(server.server())
        .await;

    // Le lien vers la réponse, encore chiffrée, trouve son fil.
    let trouve = bench.service.thread_of(ROOM.to_owned(), REPONSE.to_owned()).await.unwrap();
    assert_eq!(trouve.as_deref(), Some(RACINE));

    thread_shown(&bench, RACINE, 3).await;
    let timeline = bench.service.timeline(ROOM, Some(RACINE)).await.unwrap();
    let items = timeline.items().await;
    let shown: Vec<(String, bool)> = items
        .iter()
        .filter_map(|item| item.as_event())
        .map(|event| (event.event_id().unwrap().to_string(), event.content().is_unable_to_decrypt()))
        .collect();
    let attendus = [(RACINE, true), ("$reponse-lisible", false), (REPONSE, true)];
    assert_eq!(shown, attendus.map(|(id, chiffre)| (id.to_owned(), chiffre)));
}
