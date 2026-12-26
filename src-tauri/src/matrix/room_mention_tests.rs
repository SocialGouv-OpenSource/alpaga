//! Ignorer @room dans un canal (#500, `room_mentions.rs`). L'essai de
//! faisabilité d'abord, sur les règles telles que le SDK les lit et les
//! évalue : deux règles `override` qui gardent l'action `notify` ne font pas
//! une sourdine, ôtent sa mise en avant à @room dans ce canal seulement et la
//! laissent aux mentions de l'utilisateur. Puis le moteur : le réglage part
//! au serveur, se lit dans la liste, survit à un changement de niveau (le SDK
//! efface alors les règles, le moteur les repose) mais pas à une sourdine, et
//! un @room ignoré n'a de bannière que si le message en aurait eu une sans
//! lui. Sur le banc d'essai de `session_tests` : faux serveur Matrix, faux
//! hôte, sans réseau.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use crate::matrix::session_tests::mock_server;
use matrix_sdk::{
    ruma::{
        RoomId, UserId,
        api::client::push::RuleKind,
        events::AnySyncTimelineEvent,
        push::{Action, Ruleset},
        serde::Raw,
    },
    test_utils::{
        mocks::{MatrixMockServer, PushRuleIdSpec},
        wiremock::{
            Mock, Request, ResponseTemplate,
            matchers::{method, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::{
    NotifyMode,
    session_tests::{Bench, user_id},
    unread_tests::{OTHER, channel, open_session, room, rooms_when, sync},
};
use crate::notifications::wants_banner;

/// Le canal où @room est ignoré.
const CHANNEL: &str = "!canal:localhost";
/// Un autre canal, sans réglage.
const ELSEWHERE: &str = "!ailleurs:localhost";
const QUIET_RULE: &str = "fr.gouv.social.alpaga.room_mention.!canal:localhost";
const MENTION_RULE: &str = "fr.gouv.social.alpaga.user_mention.!canal:localhost";
/// Le mot-clé que l'utilisateur a demandé à suivre.
const KEYWORD: &str = "alpaga";

/// Un canal où l'autre membre a le droit de mentionner tout le salon.
fn with_levels() -> Value {
    let mut room = room(vec![], 0, vec![], vec![]);
    room["state"]["events"].as_array_mut().unwrap().push(json!({
        "type": "m.room.power_levels", "state_key": "", "sender": OTHER, "event_id": "$droits", "origin_server_ts": 1,
        "content": { "users": { OTHER: 100 }, "users_default": 0, "notifications": { "room": 50 } },
    }));
    room
}

fn rules_event(rules: &Value) -> Value {
    json!({ "type": "m.push_rules", "content": { "global": rules } })
}

/// Une session avec les deux canaux et les règles du serveur, plus le mot-clé
/// suivi par l'utilisateur ; le faux serveur accepte les changements de règles.
async fn session(server: &MatrixMockServer) -> Bench {
    let bench = open_session(server).await;
    let me = UserId::parse(user_id()).unwrap();
    let mut rules = serde_json::to_value(Ruleset::server_default(&me)).unwrap();
    rules["content"] = json!([
        { "rule_id": KEYWORD, "pattern": KEYWORD, "enabled": true, "default": false, "actions": ["notify"] },
    ]);
    sync(
        &bench,
        server,
        json!({
            "next_batch": "s1",
            "account_data": { "events": [rules_event(&rules)] },
            "rooms": { "join": { CHANNEL: with_levels(), ELSEWHERE: with_levels() } },
        }),
    )
    .await;
    for kind in [RuleKind::Override, RuleKind::Room] {
        server.mock_set_push_rules(kind.clone(), PushRuleIdSpec::Any).ok().mount().await;
        server.mock_delete_push_rules(kind, PushRuleIdSpec::Any).ok().mount().await;
    }
    for rule in [QUIET_RULE, MENTION_RULE] {
        server.mock_enable_push_rule(RuleKind::Override, rule).ok().mount().await;
    }
    rooms_when(&bench, "les deux canaux", |rooms| [CHANNEL, ELSEWHERE].iter().all(|id| channel(rooms, id).is_some()))
        .await;
    bench
}

/// Le serveur renvoie les règles du compte, comme après chaque changement :
/// c'est d'après elles que le SDK évalue les messages reçus.
async fn rules_come_back(bench: &Bench, server: &MatrixMockServer, batch: &str) {
    // Les règles telles que le moteur les tient à jour après ses propres changements.
    let settings = bench.service.active.lock().await.as_ref().unwrap().notification_settings.clone();
    let rules = settings.ruleset().await;
    let rules = serde_json::to_value(rules).unwrap();
    sync(bench, server, json!({ "next_batch": batch, "account_data": { "events": [rules_event(&rules)] } })).await;
}

fn said(content: Value) -> Raw<AnySyncTimelineEvent> {
    serde_json::from_value(json!({
        "type": "m.room.message", "sender": OTHER, "event_id": "$nouveau", "origin_server_ts": 100, "content": content,
    }))
    .unwrap()
}

fn text(body: &str, mentions: Value) -> Raw<AnySyncTimelineEvent> {
    said(json!({ "msgtype": "m.text", "body": body, "m.mentions": mentions }))
}

/// Ce que les règles du compte décident pour ce message : il notifie, il est
/// mis en avant, et l'app en fait une bannière.
async fn verdict(bench: &Bench, room_id: &str, event: &Raw<AnySyncTimelineEvent>) -> (bool, bool, bool) {
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(&RoomId::parse(room_id).unwrap()).unwrap();
    let rules = client.account().push_rules().await.unwrap();
    let context = room.push_condition_room_ctx().await.unwrap().unwrap();
    let actions = rules.get_actions(event, &context).await.to_vec();
    let notifies = actions.iter().any(Action::should_notify);
    let banner = notifies && wants_banner(&actions, &room, event).await;
    (notifies, actions.iter().any(Action::is_highlight), banner)
}

/// Les changements de règles reçus par le faux serveur depuis `from` :
/// méthode, chemin (identifiant du salon en clair).
async fn rule_requests(server: &MatrixMockServer, from: usize) -> Vec<(String, String)> {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|request| request.method.as_str() != "GET" && request.url.path().contains("/pushrules/"))
        .map(|request| {
            let path = request.url.path().replace("%21", "!").replace("%3A", ":");
            (request.method.to_string(), path.trim_start_matches("/_matrix/client/v3/pushrules/global/").to_owned())
        })
        .skip(from)
        .collect()
}

/// Les règles d'un @room ignoré, refusées tant que l'interrupteur rendu est levé.
/// Pas de `mount_as_scoped` : avec une priorité, wiremock retire un autre faux que
/// celui-là à la fin.
async fn refusable_room_mention_rules(server: &MatrixMockServer) -> Arc<AtomicBool> {
    let refused = Arc::new(AtomicBool::new(false));
    let answer = {
        let refused = refused.clone();
        move |_: &Request| match refused.load(Ordering::SeqCst) {
            true => ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "Refusé." })),
            false => ResponseTemplate::new(200).set_body_json(json!({})),
        }
    };
    Mock::given(method("PUT"))
        .and(path_regex(r"/pushrules/global/override/fr\.gouv\.social\.alpaga\."))
        .respond_with(answer)
        .with_priority(1)
        .mount(server.server())
        .await;
    refused
}

fn ignored_in(rooms: &Value, id: &str) -> (Value, Value) {
    let room = channel(rooms, id).unwrap();
    (room["ignoreRoomMention"].clone(), room["notify"].clone())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn room_ignore_dans_un_canal_sans_sourdine_et_sans_perdre_les_mentions() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let at_room = text("@room réunion à 14 h", json!({ "room": true }));
    let at_room_and_me = text("@room, et toi surtout", json!({ "room": true, "user_ids": [user_id()] }));
    let at_me = text("Une question pour toi", json!({ "user_ids": [user_id()] }));
    let keyword = text(&format!("@room le projet {KEYWORD} avance"), json!({ "room": true }));
    let plain = text("Bonjour", json!({}));

    // Avant : @room vaut une mention, partout.
    for id in [CHANNEL, ELSEWHERE] {
        assert_eq!(verdict(&bench, id, &at_room).await, (true, true, true), "{id}");
    }
    let rooms = serde_json::to_value(bench.service.rooms_snapshot()).unwrap();
    assert_eq!(ignored_in(&rooms, CHANNEL), (json!(false), Value::Null));

    bench.service.set_room_mention_ignored(CHANNEL.into(), true).await.unwrap();
    // Deux règles, celle des mentions de l'utilisateur en dernier : elle passe avant.
    assert_eq!(
        rule_requests(&server, 0).await,
        [("PUT".to_owned(), format!("override/{QUIET_RULE}")), ("PUT".to_owned(), format!("override/{MENTION_RULE}"))]
    );
    // Lu aussitôt dans la liste, sans attendre le serveur ; ce n'est pas une sourdine.
    let rooms = rooms_when(&bench, "@room ignoré", |rooms| ignored_in(rooms, CHANNEL).0 == json!(true)).await;
    assert_eq!(ignored_in(&rooms, CHANNEL), (json!(true), Value::Null));
    assert_eq!(ignored_in(&rooms, ELSEWHERE), (json!(false), Value::Null));

    rules_come_back(&bench, &server, "s2").await;
    // @room : un message ordinaire du canal, sans mise en avant ni bannière.
    assert_eq!(verdict(&bench, CHANNEL, &at_room).await, (true, false, false));
    // Ailleurs, rien ne change.
    assert_eq!(verdict(&bench, ELSEWHERE, &at_room).await, (true, true, true));
    // Une mention de l'utilisateur reste une mention, avec ou sans @room.
    assert_eq!(verdict(&bench, CHANNEL, &at_room_and_me).await, (true, true, true));
    assert_eq!(verdict(&bench, CHANNEL, &at_me).await, (true, true, true));
    // Un mot-clé suivi garde sa bannière ; un message ordinaire n'en a pas plus qu'avant.
    assert_eq!(verdict(&bench, CHANNEL, &keyword).await, (true, false, true));
    assert_eq!(verdict(&bench, CHANNEL, &plain).await, (true, false, false));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_reglage_survit_a_un_changement_de_niveau_pas_a_une_sourdine() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let at_room = text("@room réunion à 14 h", json!({ "room": true }));
    bench.service.set_room_mention_ignored(CHANNEL.into(), true).await.unwrap();
    let sent = rule_requests(&server, 0).await.len();

    // « Tous les messages » : le SDK pose la règle du salon et efface les
    // deux règles ; le moteur les repose.
    assert!(bench.service.set_notify_mode(CHANNEL.into(), Some(NotifyMode::All)).await.unwrap());
    let requests = rule_requests(&server, sent).await;
    assert_eq!(
        requests[requests.len() - 2..],
        [("PUT".to_owned(), format!("override/{QUIET_RULE}")), ("PUT".to_owned(), format!("override/{MENTION_RULE}"))],
        "{requests:?}"
    );
    assert!(requests.contains(&("DELETE".to_owned(), format!("override/{QUIET_RULE}"))), "{requests:?}");
    // Le niveau part avant que les règles d'un @room ignoré soient reposées :
    // la liste, recalculée entre les deux, peut d'abord montrer le niveau
    // seul (#1124). On attend le niveau et le réglage ensemble.
    let rooms =
        rooms_when(&bench, "tous les messages", |rooms| ignored_in(rooms, CHANNEL) == (json!(true), json!("all")))
            .await;
    assert_eq!(ignored_in(&rooms, CHANNEL), (json!(true), json!("all")));
    // @room y a la bannière de tout message du canal, sans mise en avant.
    rules_come_back(&bench, &server, "s2").await;
    assert_eq!(verdict(&bench, CHANNEL, &at_room).await, (true, false, true));

    // Retour au réglage par défaut : reposées aussi. Même course : on attend
    // le niveau et le réglage ensemble (#1124).
    bench.service.set_notify_mode(CHANNEL.into(), None).await.unwrap();
    let rooms =
        rooms_when(&bench, "par défaut", |rooms| ignored_in(rooms, CHANNEL) == (json!(true), Value::Null)).await;
    assert_eq!(ignored_in(&rooms, CHANNEL), (json!(true), Value::Null));

    // Case décochée : les règles sont désactivées, @room vaut de nouveau une mention.
    let sent = rule_requests(&server, 0).await.len();
    bench.service.set_room_mention_ignored(CHANNEL.into(), false).await.unwrap();
    assert_eq!(
        rule_requests(&server, sent).await,
        [
            ("PUT".to_owned(), format!("override/{QUIET_RULE}/enabled")),
            ("PUT".to_owned(), format!("override/{MENTION_RULE}/enabled")),
        ]
    );
    rooms_when(&bench, "@room de nouveau une mention", |rooms| ignored_in(rooms, CHANNEL).0 == json!(false)).await;
    rules_come_back(&bench, &server, "s3").await;
    assert_eq!(verdict(&bench, CHANNEL, &at_room).await, (true, true, true));

    // Recochée : réactivées avant d'être reposées, le serveur les garderait désactivées.
    let sent = rule_requests(&server, 0).await.len();
    bench.service.set_room_mention_ignored(CHANNEL.into(), true).await.unwrap();
    assert_eq!(
        rule_requests(&server, sent).await,
        [
            ("PUT".to_owned(), format!("override/{QUIET_RULE}/enabled")),
            ("PUT".to_owned(), format!("override/{QUIET_RULE}")),
            ("PUT".to_owned(), format!("override/{MENTION_RULE}/enabled")),
            ("PUT".to_owned(), format!("override/{MENTION_RULE}")),
        ]
    );
    rooms_when(&bench, "@room ignoré de nouveau", |rooms| ignored_in(rooms, CHANNEL).0 == json!(true)).await;

    // Sourdine : le SDK efface les règles, et le moteur ne les repose pas.
    let sent = rule_requests(&server, 0).await.len();
    bench.service.set_notify_mode(CHANNEL.into(), Some(NotifyMode::Mute)).await.unwrap();
    let requests = rule_requests(&server, sent).await;
    assert!(!requests.iter().any(|(method, path)| method == "PUT" && path.contains("alpaga")), "{requests:?}");
    let rooms = rooms_when(&bench, "sourdine", |rooms| ignored_in(rooms, CHANNEL).1 == json!("mute")).await;
    assert_eq!(ignored_in(&rooms, CHANNEL), (json!(false), json!("mute")));
    // En sourdine, le réglage est refusé : ses règles passeraient avant elle.
    let refused = bench.service.set_room_mention_ignored(CHANNEL.into(), true).await.unwrap_err();
    assert!(format!("{refused:#}").contains("sourdine"), "{refused:#}");
    // La sourdine levée, la case reste décochée.
    bench.service.set_notify_mode(CHANNEL.into(), None).await.unwrap();
    let rooms = rooms_when(&bench, "sourdine levée", |rooms| ignored_in(rooms, CHANNEL).1 == Value::Null).await;
    assert_eq!(ignored_in(&rooms, CHANNEL), (json!(false), Value::Null));
}

/// Preuve de la course de #1124, dans les conditions qui la font toujours :
/// le recalcul de la liste, réveillé par l'action d'avant et regroupé
/// 250 ms (`rooms_task`), tombe pendant que le moteur repose les règles.
/// L'ordre est forcé : le faux serveur répond avec 500 ms de retard à la
/// requête qui repose la première règle, plus longtemps que le
/// regroupement. L'essai obtient l'état final, comme l'interface.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_calculee_pendant_la_repose_des_regles_se_corrige() {
    let server = mock_server().await;
    Mock::given(method("PUT"))
        .and(path_regex(r"/pushrules/global/override/fr\.gouv\.social\.alpaga\.room_mention\."))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})).set_delay(Duration::from_millis(500)))
        .with_priority(1)
        .mount(server.server())
        .await;
    let bench = session(&server).await;
    bench.service.set_room_mention_ignored(CHANNEL.into(), true).await.unwrap();

    assert!(bench.service.set_notify_mode(CHANNEL.into(), Some(NotifyMode::All)).await.unwrap());
    let rooms =
        rooms_when(&bench, "tous les messages", |rooms| ignored_in(rooms, CHANNEL) == (json!(true), json!("all")))
            .await;
    assert_eq!(ignored_in(&rooms, CHANNEL), (json!(true), json!("all")));
}

/// #1194 : le niveau passe, mais les règles d'un @room ignoré ne peuvent pas être
/// reposées. Le moteur le dit, et la liste montre @room tel qu'il est.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_reglage_perdu_au_changement_de_niveau_se_dit() {
    let server = mock_server().await;
    let bench = session(&server).await;
    // Rien à garder : rien à dire, même si ces règles ne passent pas.
    let refused = refusable_room_mention_rules(&server).await;
    refused.store(true, Ordering::SeqCst);
    assert!(bench.service.set_notify_mode(CHANNEL.into(), Some(NotifyMode::Mentions)).await.unwrap());
    refused.store(false, Ordering::SeqCst);
    bench.service.set_room_mention_ignored(CHANNEL.into(), true).await.unwrap();
    rooms_when(&bench, "@room ignoré", |rooms| ignored_in(rooms, CHANNEL).0 == json!(true)).await;

    refused.store(true, Ordering::SeqCst);
    assert!(!bench.service.set_notify_mode(CHANNEL.into(), Some(NotifyMode::All)).await.unwrap());
    refused.store(false, Ordering::SeqCst);
    let rooms = rooms_when(&bench, "tous les messages", |rooms| ignored_in(rooms, CHANNEL).1 == json!("all")).await;
    assert_eq!(ignored_in(&rooms, CHANNEL), (json!(false), json!("all")));

    // L'agent recoche la case : le réglage tient de nouveau.
    bench.service.set_room_mention_ignored(CHANNEL.into(), true).await.unwrap();
    assert!(bench.service.set_notify_mode(CHANNEL.into(), None).await.unwrap());
    // Même course qu'au-dessus : le niveau et le réglage ensemble (#1124).
    let rooms =
        rooms_when(&bench, "par défaut", |rooms| ignored_in(rooms, CHANNEL) == (json!(true), Value::Null)).await;
    assert_eq!(ignored_in(&rooms, CHANNEL), (json!(true), Value::Null));
}
