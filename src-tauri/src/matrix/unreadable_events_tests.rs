//! Notifications : un événement illisible ne déclenche rien, et la
//! synchronisation continue. Chaque sorte d'événement arrive par la
//! synchronisation glissante de l'app, avant un message ordinaire, puis de
//! nouveau à la relance. Sur le banc d'essai de `session_tests`, sans réseau.

use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use matrix_sdk::ruma::{
    OwnedRoomId, OwnedUserId,
    events::AnySyncTimelineEvent,
    push::{Action, NewPatternedPushRule, NewPushRule, NewSimplePushRule, PushConditionRoomCtx, Ruleset},
    serde::Raw,
};
use serde_json::{Value, json, value::RawValue};

use super::{
    expired_calls_tests::{OTHER, ROOM, listed, open, server, synced},
    rooms_tests::state,
    session_tests::Bench,
};

/// La copie de ruma-common est prise par le SDK et l'app. Si une montée de
/// version la laisse de côté, cargo ne fait qu'un avertissement :
/// `src-tauri/ruma-common/COPIE.md` dit quoi faire.
#[test]
fn copie_de_ruma_common_prise() {
    let lock = include_str!("../../Cargo.lock").replace("\r\n", "\n");
    let found: Vec<&str> =
        lock.split("[[package]]\n").filter(|package| package.starts_with("name = \"ruma-common\"\n")).collect();
    assert_eq!(found.len(), 1, "une seule version de ruma-common attendue : {found:?}");
    // Prise par git dans ce dépôt ; laissée de côté, sa source serait crates.io.
    // `outils/copies-ruma.sh` vérifie que ce commit porte bien le dossier d'ici.
    let source = "\nsource = \"git+https://github.com/SocialGouv-OpenSource/alpaga?rev=";
    assert!(found[0].contains(source), "la copie de ruma-common n'est plus prise : {}", found[0]);
}

/// Ce qui rend un événement illisible, de trois façons.
fn unreadable() -> [Value; 3] {
    let nested = (0..200).fold(json!(1), |inner, _| json!([inner]));
    let many: serde_json::Map<String, Value> = (0..4000).map(|n| (n.to_string(), json!(1))).collect();
    [nested, json!("1e999"), json!({ "c".repeat(30_000): many })]
}

fn event(kind: &str, id: &str, content: Value) -> Value {
    json!({ "type": kind, "sender": OTHER, "event_id": id, "origin_server_ts": 10, "content": content })
}

fn text(id: &str, body: &str) -> Value {
    event("m.room.message", id, json!({ "msgtype": "m.text", "body": body }))
}

/// Un événement de chaque sorte, avec un champ `x` que l'app ne sait pas lire.
fn one_of_each(name: &str, x: &Value) -> Vec<Value> {
    let id = |kind: &str| format!("${kind}-{name}");
    let about = |rel: &str| json!({ "rel_type": rel, "event_id": "$avant", "key": "👍" });
    let mut outside = text(&id("dehors"), "champ hors du contenu");
    outside["x"] = x.clone();
    vec![
        event("m.room.message", &id("message"), json!({ "msgtype": "m.text", "body": "message", "x": x })),
        event("m.reaction", &id("reaction"), json!({ "m.relates_to": about("m.annotation"), "x": x })),
        event("fr.essai.inconnu", &id("inconnu"), json!({ "x": x })),
        event(
            "org.matrix.msc3381.poll.response",
            &id("sondage"),
            json!({
                "m.relates_to": about("m.reference"), "x": x,
                "org.matrix.msc3381.poll.response": { "answers": ["a"] },
            }),
        ),
        event("m.room.redaction", &id("effacement"), json!({ "redacts": "$efface", "x": x })),
        state("m.room.topic", "", OTHER, &id("sujet"), 10, json!({ "topic": "sujet", "x": x })),
        state("fr.essai.etat", "", OTHER, &id("etat"), 10, json!({ "x": x })),
        outside,
    ]
}

/// Attend que la conversation montre ce message.
async fn shown(bench: &Bench, id: &str) {
    let timeline = bench.service.timeline(ROOM, None).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !timeline.items().await.iter().any(|item| item.as_event().and_then(|e| e.event_id()).is_some_and(|e| e == id))
    {
        assert!(Instant::now() < deadline, "message absent de la conversation : {id}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_evenement_illisible_n_arrete_rien() {
    let [nested, number, paths] = unreadable();
    let mut timeline = vec![text("$avant", "avant"), text("$efface", "effacé")];
    for (name, x) in [("a", nested), ("b", number), ("c", paths)] {
        timeline.extend(one_of_each(name, &x));
    }
    timeline.push(text("$apres", "après"));
    let states: Vec<Value> = timeline.iter().filter(|event| event.get("state_key").is_some()).cloned().collect();
    let (server, send) = server(states, timeline).await;

    let mut bench = open(&server).await;
    synced(&server, &send, "à l'arrivée").await;
    listed(&bench, "à l'arrivée").await;
    shown(&bench, "$apres").await;

    // L'app relancée : ce qu'elle a gardé, puis les mêmes événements de nouveau.
    bench.close_app().await;
    send.store(true, Ordering::SeqCst);
    bench.reopen_app();
    bench.service.clone().restore().await;
    synced(&server, &send, "à la relance").await;
    listed(&bench, "à la relance").await;
    shown(&bench, "$apres").await;
}

/// Même avec « tous les messages » sur ce salon, une règle qui ne regarde pas
/// l'événement lui-même.
#[tokio::test]
async fn un_evenement_illisible_ne_declenche_rien() {
    let me: OwnedUserId = "@moi:localhost".try_into().unwrap();
    let room: OwnedRoomId = ROOM.try_into().unwrap();
    let mut rules = Ruleset::server_default(&me);
    let every_message = NewSimplePushRule::new(room.clone(), vec![Action::Notify]);
    rules.insert(NewPushRule::Room(every_message), None, None).unwrap();
    let context = PushConditionRoomCtx::new(room, 5_u32.into(), me, "moi".to_owned());
    let raw = |event: &Value| -> Raw<AnySyncTimelineEvent> {
        Raw::from_json(RawValue::from_string(event.to_string().replace("\"1e999\"", "1e999")).unwrap())
    };

    let actions = rules.get_actions(&raw(&text("$ordinaire", "ordinaire")), &context).await;
    assert_eq!(actions.len(), 1, "un message ordinaire notifie");
    for x in unreadable() {
        for event in one_of_each("x", &x) {
            assert!(rules.get_actions(&raw(&event), &context).await.is_empty(), "{}", event["event_id"]);
        }
    }
}

/// Un mot-clé cherché dans un message de la plus grande taille, où il n'est
/// d'abord que la fin d'autres mots. Sur une petite pile.
#[test]
fn un_long_message_se_lit_en_entier() {
    let notifies = |body: String| {
        let me: OwnedUserId = "@moi:localhost".try_into().unwrap();
        let mut rules = Ruleset::new();
        let keyword = NewPatternedPushRule::new("mot-clé".to_owned(), "zoe".to_owned(), vec![Action::Notify]);
        rules.insert(NewPushRule::Content(keyword), None, None).unwrap();
        let context = PushConditionRoomCtx::new(ROOM.try_into().unwrap(), 5_u32.into(), me, "moi".to_owned());
        let raw: Raw<AnySyncTimelineEvent> = serde_json::from_value(text("$long", &body)).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let search = move || !runtime.block_on(rules.get_actions(&raw, &context)).is_empty();
        std::thread::Builder::new().stack_size(256 * 1024).spawn(search).unwrap().join().unwrap()
    };
    let others = "xzoe ".repeat(12_000);
    assert!(!notifies(others.clone()), "aucun de ces mots n'est le mot-clé");
    assert!(notifies(others + "zoe"), "le dernier mot est le mot-clé");
}
