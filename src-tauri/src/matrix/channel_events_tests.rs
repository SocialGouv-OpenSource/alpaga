//! Les événements du canal ne notifient jamais (#500) : une arrivée, un
//! départ, un changement de nom ou de sujet restent affichés, sans bannière,
//! sans non-lu et sans rien sur l'icône de l'app, quel que soit le réglage du
//! canal. Le serveur, lui, les compte dans deux cas, joués ici comme il les
//! enverrait :
//!
//! - le canal est réglé sur « Tous les messages » : sa règle vaut pour tout
//!   événement du salon, donc pour un changement de nom ou de sujet ;
//! - le compte a activé `.m.rule.member_event` (« quand quelqu'un rejoint ou
//!   quitte un salon », dans Tchap web) : chaque arrivée, chaque départ compte.
//!
//! Le compteur du serveur garde son rôle pour ce que le SDK n'a pas reçu
//! (#366), et le remplacement d'un salon (`m.room.tombstone`) garde sa
//! pastille. Sur le banc d'essai de `session_tests` : faux serveur Matrix,
//! faux hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use matrix_sdk::{
    ruma::{RoomId, UserId, events::AnySyncTimelineEvent, push::Ruleset, serde::Raw},
    test_utils::mocks::MatrixMockServer,
};
use serde_json::{Value, json};

use super::{
    session_tests::{Bench, user_id},
    unread_tests::{OTHER, channel, message, open_session, read_up_to, room, rooms_when, state, sync},
};
use crate::notifications::{Unread, badge_count, can_announce, unread};

/// Un canal où l'utilisateur n'a rien réglé.
const DEFAULT: &str = "!defaut:localhost";
/// Un canal réglé sur « Tous les messages ».
const ALL: &str = "!tous:localhost";
/// Un message direct avec l'autre membre.
const DIRECT: &str = "!direct:localhost";
const THIRD: &str = "@troisieme:localhost";

/// Règles de notification du compte : celles du serveur, le canal `ALL` réglé
/// sur « Tous les messages » et, si `member_events`, les arrivées et départs
/// qui notifient.
fn push_rules(member_events: bool) -> Value {
    let me = UserId::parse(user_id()).unwrap();
    let mut rules = serde_json::to_value(Ruleset::server_default(&me)).unwrap();
    rules["room"] = json!([{
        "rule_id": ALL, "default": false, "enabled": true,
        "actions": ["notify", { "set_tweak": "sound", "value": "default" }],
    }]);
    if member_events {
        let rule = rules["override"]
            .as_array_mut()
            .and_then(|rules| rules.iter_mut().find(|rule| rule["rule_id"] == ".m.rule.member_event"))
            .expect("règle des arrivées et départs");
        rule["actions"] = json!(["notify"]);
    }
    json!({ "type": "m.push_rules", "content": { "global": rules } })
}

fn arrival(id: &str) -> Value {
    state("m.room.member", THIRD, THIRD, id, json!({ "membership": "join", "displayname": "Troisième Membre" }))
}

fn departure(id: &str) -> Value {
    state("m.room.member", THIRD, THIRD, id, json!({ "membership": "leave" }))
}

fn renamed(id: &str) -> Value {
    state("m.room.name", "", OTHER, id, json!({ "name": "Nouveau nom" }))
}

fn new_topic(id: &str, topic: &str) -> Value {
    state("m.room.topic", "", OTHER, id, json!({ "topic": topic }))
}

/// Une session avec les trois salons, chacun lu jusqu'à son dernier message.
async fn session(server: &MatrixMockServer, member_events: bool) -> Bench {
    let bench = open_session(server).await;
    let read = |id: &str| room(vec![message(OTHER, id, 2, "Bonjour")], 0, vec![read_up_to(id)], vec![]);
    sync(
        &bench,
        server,
        json!({
            "next_batch": "s1",
            "account_data": { "events": [
                push_rules(member_events),
                { "type": "m.direct", "content": { OTHER: [DIRECT] } },
            ] },
            "rooms": { "join": { DEFAULT: read("$lu-defaut"), ALL: read("$lu-tous"), DIRECT: read("$lu-direct") } },
        }),
    )
    .await;
    let rooms = rooms_when(&bench, "les trois salons, lus", |rooms| {
        [DEFAULT, ALL, DIRECT].iter().all(|id| channel(rooms, id).is_some_and(|room| room["unread"] == json!(false)))
            && channel(rooms, ALL).is_some_and(|room| room["notify"] == json!("all"))
            && channel(rooms, DIRECT).is_some_and(|room| room["kind"] == json!("dm"))
    })
    .await;
    assert_eq!(channel(&rooms, DEFAULT).unwrap()["notify"], Value::Null);
    assert_eq!(badge_count(&bench.service.rooms_snapshot()), 0);
    bench
}

/// Ce qu'un salon reçoit ensuite : des événements, et le compteur du serveur.
fn then(events: Vec<Value>, notifications: u64, highlights: u64) -> Value {
    json!({
        "timeline": { "events": events, "limited": false },
        "unread_notifications": { "notification_count": notifications, "highlight_count": highlights },
    })
}

/// Sujet du canal dans la liste : il dit que la synchronisation est arrivée
/// jusqu'à l'interface.
fn topic_is(rooms: &Value, id: &str, topic: &str) -> bool {
    channel(rooms, id).is_some_and(|room| room["topic"] == json!(topic))
}

/// Non-lu, nombre de non-lus et mentions d'un salon de la liste.
fn marks(rooms: &Value, id: &str) -> (Value, Value, Value) {
    let room = channel(rooms, id).unwrap();
    (room["unread"].clone(), room["unreadCount"].clone(), room["mentions"].clone())
}

fn quiet() -> (Value, Value, Value) {
    (json!(false), json!(0), json!(0))
}

/// Les règles du compte font-elles notifier cet événement, comme le serveur
/// le compterait, et l'app en ferait-elle une bannière ?
async fn notifies_and_announces(bench: &Bench, room_id: &str, event: &Value) -> (bool, bool) {
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(&RoomId::parse(room_id).unwrap()).unwrap();
    let raw: Raw<AnySyncTimelineEvent> = serde_json::from_value(event.clone()).unwrap();
    let rules = client.account().push_rules().await.unwrap();
    let context = room.push_condition_room_ctx().await.unwrap().unwrap();
    let notifies = rules.get_actions(&raw, &context).await.iter().any(|action| action.should_notify());
    (notifies, can_announce(&raw.deserialize().unwrap()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn en_tous_les_messages_un_nouveau_nom_ou_sujet_ne_rend_pas_le_canal_non_lu() {
    let server = mock_server().await;
    let bench = session(&server, false).await;
    let events = [renamed("$nom"), new_topic("$sujet", "Nouveau sujet"), arrival("$arrivee"), departure("$depart")];

    // La règle du canal fait notifier le nom et le sujet ; celle des arrivées
    // et départs, qui ne notifie pas, passe avant elle. Aucune bannière.
    let mut counted = 0;
    for event in &events {
        let (notifies, announces) = notifies_and_announces(&bench, ALL, event).await;
        assert!(!announces, "{event}");
        counted += u64::from(notifies);
    }
    assert_eq!(counted, 2);

    // Les mêmes événements dans un canal sans réglage et dans un message
    // direct : aucune règle ne les fait notifier, le serveur ne compte rien.
    for id in [DEFAULT, DIRECT] {
        for event in &events {
            assert_eq!(notifies_and_announces(&bench, id, event).await, (false, false), "{id} : {event}");
        }
    }

    let quiet_events = |room: &str| {
        vec![
            renamed(&format!("$nom-{room}")),
            new_topic(&format!("$sujet-{room}"), "Nouveau sujet"),
            arrival(&format!("$arrivee-{room}")),
            departure(&format!("$depart-{room}")),
        ]
    };
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s2",
            "rooms": { "join": {
                ALL: then(quiet_events("tous"), counted, 0),
                DEFAULT: then(quiet_events("defaut"), 0, 0),
                DIRECT: then(quiet_events("direct"), 0, 0),
            } },
        }),
    )
    .await;
    let rooms = rooms_when(&bench, "nom et sujet reçus, sans non-lu", |rooms| {
        [ALL, DEFAULT, DIRECT]
            .iter()
            .all(|id| topic_is(rooms, id, "Nouveau sujet") && channel(rooms, id).unwrap()["unread"] == json!(false))
    })
    .await;
    for id in [ALL, DEFAULT, DIRECT] {
        assert_eq!(marks(&rooms, id), quiet(), "{id}");
    }
    // Rien sur l'icône de l'app, ni nombre ni point.
    assert_eq!(badge_count(&bench.service.rooms_snapshot()), 0);
    assert_eq!(unread(&bench.service.rooms_snapshot()), Unread { mentions: 0, messages: 0 });

    // Un message, lui, compte toujours : non lu, et le point sur l'icône de l'app.
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s3",
            "rooms": { "join": { ALL: then(vec![message(OTHER, "$message", 10, "Du nouveau")], counted + 1, 0) } },
        }),
    )
    .await;
    let rooms =
        rooms_when(&bench, "le message compté", |rooms| channel(rooms, ALL).unwrap()["unreadCount"] == json!(1)).await;
    assert_eq!(marks(&rooms, ALL), (json!(true), json!(1), json!(0)));
    // Un canal réglé sur « Tous les messages » garde la pastille grise : sur
    // l'icône de l'app, le point des autres non-lus, pas un nombre (#491).
    assert_eq!(unread(&bench.service.rooms_snapshot()), Unread { mentions: 0, messages: 1 });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn arrivees_et_departs_que_le_compte_fait_notifier_ne_rendent_rien_non_lu() {
    let server = mock_server().await;
    // Le compte a activé « quand quelqu'un rejoint ou quitte un salon ».
    let bench = session(&server, true).await;

    // Le serveur compte chaque arrivée et chaque départ, partout ; l'app n'en
    // fait jamais une bannière.
    for id in [DEFAULT, ALL, DIRECT] {
        for event in [arrival("$arrivee"), departure("$depart")] {
            assert_eq!(notifies_and_announces(&bench, id, &event).await, (true, false), "{id} : {event}");
        }
    }

    let comings = |room: &str| {
        vec![
            arrival(&format!("$arrivee-{room}")),
            departure(&format!("$depart-{room}")),
            // Ne compte pas pour le serveur ici : il dit que tout est arrivé.
            new_topic(&format!("$sujet-{room}"), "Après les allées et venues"),
        ]
    };
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s2",
            "rooms": { "join": {
                DEFAULT: then(comings("defaut"), 2, 0),
                DIRECT: then(comings("direct"), 2, 0),
                // « Tous les messages » : le sujet compte aussi.
                ALL: then(comings("tous"), 3, 0),
            } },
        }),
    )
    .await;
    let rooms = rooms_when(&bench, "arrivées et départs reçus, sans non-lu", |rooms| {
        [DEFAULT, ALL, DIRECT].iter().all(|id| {
            topic_is(rooms, id, "Après les allées et venues") && channel(rooms, id).unwrap()["unread"] == json!(false)
        })
    })
    .await;
    for id in [DEFAULT, ALL, DIRECT] {
        assert_eq!(marks(&rooms, id), quiet(), "{id}");
    }
    assert_eq!(badge_count(&bench.service.rooms_snapshot()), 0);
    assert_eq!(unread(&bench.service.rooms_snapshot()), Unread { mentions: 0, messages: 0 });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_compteur_du_serveur_garde_son_role_et_le_remplacement_du_salon_sa_pastille() {
    let server = mock_server().await;
    let bench = session(&server, false).await;
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s2",
            "rooms": { "join": {
                // Une arrivée, que le serveur ne compte pas : son compteur vient
                // d'ailleurs, d'un message pas encore reçu ou d'une réponse de
                // fil (#366). Le canal est non lu.
                DEFAULT: then(vec![arrival("$arrivee"), new_topic("$sujet-defaut", "Suite")], 1, 0),
                // Un nouveau sujet, compté, et un message pas encore reçu.
                ALL: then(vec![new_topic("$sujet-tous", "Suite")], 2, 0),
                // Le salon est remplacé : mis en avant par la règle du serveur.
                DIRECT: then(
                    vec![
                        new_topic("$sujet-direct", "Suite"),
                        state("m.room.tombstone", "", OTHER, "$remplace", json!({
                            "body": "Ce salon a été remplacé", "replacement_room": "!suivant:localhost",
                        })),
                    ],
                    1,
                    1,
                ),
            } },
        }),
    )
    .await;
    let rooms = rooms_when(&bench, "les trois salons non lus", |rooms| {
        [DEFAULT, ALL, DIRECT]
            .iter()
            .all(|id| topic_is(rooms, id, "Suite") && channel(rooms, id).unwrap()["unread"] == json!(true))
    })
    .await;
    assert_eq!(marks(&rooms, DEFAULT), (json!(true), json!(0), json!(0)));
    assert_eq!(marks(&rooms, ALL), (json!(true), json!(0), json!(0)));
    assert_eq!(marks(&rooms, DIRECT), (json!(true), json!(0), json!(1)));
}
