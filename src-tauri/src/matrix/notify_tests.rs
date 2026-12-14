//! Notifications réglables par canal (#24) : le réglage de chaque salon est lu
//! dans les règles de notification du compte, comme Tchap web et Element les
//! écrivent ; un canal coupé n'a ni non-lu ni mention ; un réglage choisi dans
//! Alpaga part au serveur et se voit aussitôt dans la liste. Sur le banc
//! d'essai de `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use matrix_sdk::{
    ruma::api::client::push::RuleKind,
    test_utils::mocks::{MatrixMockServer, PushRuleIdSpec},
};
use serde_json::{Value, json};

use super::{
    NotifyMode,
    rooms_tests::{channel, joined, open_session, rooms_when, state, sync},
    session_tests::user_id,
};

/// Un canal réglé sur « tous les messages ».
const ALL: &str = "!tous:localhost";
/// Un canal coupé, avec des compteurs du serveur d'avant le réglage.
const MUTED: &str = "!coupe:localhost";
/// Un message direct réglé sur « mentions et mots-clés ».
const DIRECT: &str = "!direct:localhost";
const OTHER: &str = "@autre:localhost";

/// Règles de notification du compte, réduites à celles posées par la personne.
fn push_rules(overrides: Vec<Value>, rooms: Vec<Value>) -> Value {
    json!({ "type": "m.push_rules", "content": { "global": {
        "override": overrides, "room": rooms, "content": [], "sender": [], "underride": [],
    } } })
}

/// Canal coupé, comme Element l'écrit : règle prioritaire sans notification.
fn mute_rule(room: &str) -> Value {
    json!({
        "rule_id": room, "default": false, "enabled": true, "actions": [],
        "conditions": [{ "kind": "event_match", "key": "room_id", "pattern": room }],
    })
}

/// Règle du salon : tous les messages (avec notification) ou mentions et mots-clés.
fn room_rule(room: &str, notify: bool) -> Value {
    let actions = if notify { json!(["notify", { "set_tweak": "sound", "value": "default" }]) } else { json!([]) };
    json!({ "rule_id": room, "default": false, "enabled": true, "actions": actions })
}

/// Un salon rejoint, avec les compteurs de non-lus du serveur.
fn room(name: &str, counts: (u64, u64)) -> Value {
    let me = user_id();
    let mut room = joined(
        vec![
            state(
                "m.room.create",
                "",
                OTHER,
                &format!("$creation-{name}"),
                1,
                json!({ "creator": OTHER, "room_version": "10" }),
            ),
            state("m.room.member", &me, &me, &format!("$arrivee-{name}"), 2, json!({ "membership": "join" })),
            state("m.room.name", "", OTHER, &format!("$nom-{name}"), 3, json!({ "name": name })),
        ],
        vec![],
    );
    room["unread_notifications"] = json!({ "notification_count": counts.0, "highlight_count": counts.1 });
    room
}

fn first_sync(account_data: Vec<Value>) -> Value {
    let mut direct = room("direct", (0, 0));
    direct["state"]["events"].as_array_mut().unwrap().push(state(
        "m.room.member",
        OTHER,
        OTHER,
        "$arrivee-autre",
        4,
        json!({ "membership": "join", "displayname": "Autre Membre" }),
    ));
    let mut account_data = account_data;
    account_data.push(json!({ "type": "m.direct", "content": { OTHER: [DIRECT] } }));
    // Un message non lu dans chaque canal : le SDK le compte (#366).
    let with_message = |mut room: Value, name: &str| {
        room["timeline"]["events"] = json!([{
            "type": "m.room.message", "sender": OTHER, "event_id": format!("$message-{name}"),
            "origin_server_ts": 5, "content": { "msgtype": "m.text", "body": "Bonjour" },
        }]);
        room
    };
    json!({
        "next_batch": "s1",
        "account_data": { "events": account_data },
        "rooms": { "join": {
            ALL: with_message(room("tous", (3, 1)), "tous"),
            MUTED: with_message(room("coupe", (3, 1)), "coupe"),
            DIRECT: direct,
        } },
    })
}

/// Les changements de règles reçus par le faux serveur : méthode, chemin
/// (identifiant du salon en clair) et contenu.
async fn rule_requests(server: &MatrixMockServer) -> Vec<(String, String, Value)> {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|request| request.method.as_str() != "GET" && request.url.path().contains("/pushrules/"))
        .map(|request| {
            let path = request.url.path().replace("%21", "!").replace("%3A", ":");
            (request.method.to_string(), path, serde_json::from_slice(&request.body).unwrap_or(Value::Null))
        })
        .collect()
}

fn notify_of(rooms: &Value, id: &str) -> Value {
    channel(rooms, id).map(|c| c["notify"].clone()).unwrap_or(Value::Null)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reglages_lus_dans_les_regles_du_compte_puis_changes_dans_tchap_web() {
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    let rules = push_rules(vec![mute_rule(MUTED)], vec![room_rule(ALL, true), room_rule(DIRECT, false)]);
    sync(&bench, &server, first_sync(vec![rules])).await;

    let rooms = rooms_when(&bench, "trois salons et leurs réglages", |rooms| {
        notify_of(rooms, ALL) == "all"
            && notify_of(rooms, MUTED) == "mute"
            && notify_of(rooms, DIRECT) == "mentions"
            && channel(rooms, ALL).is_some_and(|c| c["unreadCount"] == 1)
    })
    .await;
    // Mêmes compteurs du serveur et du SDK : le canal coupé n'a ni non-lu, ni
    // nombre de messages non lus (#366), ni mention.
    let all = channel(&rooms, ALL).unwrap();
    let counts = |c: &Value| (c["unread"].clone(), c["unreadCount"].clone(), c["mentions"].clone());
    assert_eq!(counts(all), (json!(true), json!(1), json!(1)), "{all:#}");
    let muted = channel(&rooms, MUTED).unwrap();
    assert_eq!(counts(muted), (json!(false), json!(0), json!(0)), "{muted:#}");

    // Marqué non lu à la main, le canal coupé le redevient, toujours sans mention.
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s2",
            // Le serveur redonne ses compteurs à chaque synchronisation du salon.
            "rooms": { "join": { MUTED: {
                "account_data": { "events": [{ "type": "m.marked_unread", "content": { "unread": true } }] },
                "unread_notifications": { "notification_count": 3, "highlight_count": 1 },
            } } },
        }),
    )
    .await;
    rooms_when(&bench, "canal coupé marqué non lu", |rooms| {
        channel(rooms, MUTED).is_some_and(|c| c["unread"] == true && c["mentions"] == 0)
    })
    .await;

    // Tchap web rend son réglage par défaut au canal coupé et coupe le message direct.
    let rules = push_rules(vec![mute_rule(DIRECT)], vec![room_rule(ALL, true)]);
    sync(&bench, &server, json!({ "next_batch": "s3", "account_data": { "events": [rules] } })).await;
    let rooms = rooms_when(&bench, "réglages changés dans Tchap web", |rooms| {
        notify_of(rooms, MUTED).is_null() && notify_of(rooms, DIRECT) == "mute"
    })
    .await;
    let muted = channel(&rooms, MUTED).unwrap();
    assert_eq!(muted["mentions"], json!(1), "les mentions reviennent : {muted:#}");
    assert_eq!(notify_of(&rooms, ALL), json!("all"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reglage_envoye_a_tchap_et_montre_aussitot() {
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, first_sync(vec![])).await;
    rooms_when(&bench, "trois salons, sans réglage propre", |rooms| {
        [ALL, MUTED, DIRECT].iter().all(|id| channel(rooms, id).is_some_and(|c| c["notify"].is_null()))
    })
    .await;
    for kind in [RuleKind::Override, RuleKind::Room] {
        server.mock_set_push_rules(kind.clone(), PushRuleIdSpec::Any).ok().mount().await;
        server.mock_delete_push_rules(kind, PushRuleIdSpec::Any).ok().mount().await;
    }

    // Couper : une règle prioritaire sans notification, et la liste suit sans
    // attendre la synchronisation.
    bench.service.set_notify_mode(MUTED.into(), Some(NotifyMode::Mute)).await.unwrap();
    let override_path = format!("/_matrix/client/v3/pushrules/global/override/{MUTED}");
    assert_eq!(
        rule_requests(&server).await,
        [(
            "PUT".to_owned(),
            override_path.clone(),
            json!({
                "actions": [],
                "conditions": [{ "kind": "event_match", "key": "room_id", "pattern": MUTED }],
            }),
        )]
    );
    rooms_when(&bench, "canal coupé ici", |rooms| {
        channel(rooms, MUTED).is_some_and(|c| c["notify"] == "mute" && c["unread"] == false && c["mentions"] == 0)
    })
    .await;

    // Revenir au réglage par défaut : la règle est retirée.
    bench.service.set_notify_mode(MUTED.into(), None).await.unwrap();
    assert_eq!(rule_requests(&server).await.last().unwrap(), &("DELETE".to_owned(), override_path, json!({})));
    rooms_when(&bench, "canal rendu au réglage par défaut", |rooms| {
        channel(rooms, MUTED).is_some_and(|c| c["notify"].is_null() && c["mentions"] == 1)
    })
    .await;

    // Mentions et mots-clés, puis tous les messages : la règle du salon.
    let room_path = format!("/_matrix/client/v3/pushrules/global/room/{DIRECT}");
    bench.service.set_notify_mode(DIRECT.into(), Some(NotifyMode::Mentions)).await.unwrap();
    assert_eq!(
        rule_requests(&server).await.last().unwrap(),
        &("PUT".to_owned(), room_path.clone(), json!({ "actions": [] }))
    );
    rooms_when(&bench, "message direct réglé sur les mentions", |rooms| notify_of(rooms, DIRECT) == "mentions").await;
    bench.service.set_notify_mode(DIRECT.into(), Some(NotifyMode::All)).await.unwrap();
    assert_eq!(
        rule_requests(&server).await.last().unwrap(),
        &("PUT".to_owned(), room_path, json!({ "actions": ["notify", { "set_tweak": "sound", "value": "default" }] }),)
    );
    rooms_when(&bench, "message direct réglé sur tous les messages", |rooms| notify_of(rooms, DIRECT) == "all").await;
}

/// Un canal en sourdine : ses fils non lus ne comptent plus dans « Fils de
/// discussion », sauf celui dont une réponse mentionne l'utilisateur, et ses
/// mentions se lisent dans les messages non lus. Un canal ordinaire garde ses
/// fils (#378).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fils_d_un_canal_en_sourdine() {
    let me = user_id();
    let message = |id: &str, ts: u64, content: Value| json!({ "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts, "content": content });
    let text = |body: &str| json!({ "msgtype": "m.text", "body": body });
    let reply = |root: &str, mention: bool| {
        let mut content = json!({ "msgtype": "m.text", "body": "Réponse", "m.relates_to": { "rel_type": "m.thread", "event_id": root } });
        if mention {
            content["m.mentions"] = json!({ "user_ids": [me.as_str()] });
        }
        content
    };
    let threads = |name: &str| {
        json!([
            message(&format!("$racine-{name}"), 10, text("Question")),
            message(&format!("$reponse-{name}"), 11, reply(&format!("$racine-{name}"), false)),
            message(&format!("$racine-mention-{name}"), 12, text("Avis demandé")),
            message(&format!("$reponse-mention-{name}"), 13, reply(&format!("$racine-mention-{name}"), true)),
        ])
    };
    let mut first = first_sync(vec![push_rules(vec![mute_rule(MUTED)], vec![])]);
    // Dans la conversation principale du canal coupé : un message ordinaire,
    // et un autre qui mentionne l'utilisateur.
    let mut muted_events = threads("coupe");
    let mut mention = text("Une question pour toi");
    mention["m.mentions"] = json!({ "user_ids": [me.as_str()] });
    muted_events
        .as_array_mut()
        .unwrap()
        .extend([message("$ordinaire-coupe", 14, text("Bonjour")), message("$mention-coupe", 15, mention)]);
    first["rooms"]["join"][MUTED]["timeline"]["events"] = muted_events;
    first["rooms"]["join"][ALL]["timeline"]["events"] = threads("tous");
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, first).await;

    // Une liste peut partir avant que la règle de sourdine, venue avec la même
    // synchronisation, soit lue (« notify » encore vide) : elle garderait tous
    // les fils. L'attendre, comme l'essai des réglages.
    let rooms = rooms_when(&bench, "fils des deux canaux, sourdine lue", |rooms| {
        channel(rooms, ALL).is_some_and(|c| c["unreadThreads"].as_array().is_some_and(|t| t.len() == 2))
            && notify_of(rooms, MUTED) == "mute"
            && channel(rooms, MUTED).is_some_and(|c| c["unreadThreads"].as_array().is_some_and(|t| !t.is_empty()))
    })
    .await;
    let muted = channel(&rooms, MUTED).unwrap();
    assert_eq!(muted["unreadThreads"], json!(["$racine-mention-coupe"]), "{rooms:#}");
    // Ses mentions, lues dans les messages : celle de la conversation
    // principale et celle du fil gardé, pour la pastille rouge (#391).
    assert_eq!(muted["mentions"], json!(2), "{muted:#}");
}
