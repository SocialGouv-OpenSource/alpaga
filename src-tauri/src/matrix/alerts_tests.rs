//! Bannières, non-lus et pastille (#114). La bannière d'un message ne part
//! que si la règle de notification qui l'a déclenché le prévoit : mention,
//! son, message direct, ou règle posée par la personne ; un message ordinaire
//! de canal ne fait que la pastille. Les non-lus et les mentions de chaque
//! canal viennent des comptes du serveur, et la pastille de l'app les
//! additionne. Sur le banc d'essai de `session_tests` : faux serveur Matrix,
//! faux hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
    ruma::{RoomId, UserId, events::AnySyncTimelineEvent, push::Ruleset, serde::Raw},
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path},
        },
    },
};
use serde_json::{Value, json};

use super::session_tests::{Bench, PATIENCE, open_for, user_id};
use crate::notifications::{Unread, badge_count, unread, wants_banner};

/// Un canal de trois membres, où l'utilisateur n'a réglé aucune notification.
const CHANNEL: &str = "!canal:localhost";
/// Un message direct avec l'autre membre.
const DIRECT: &str = "!direct:localhost";
/// Un canal que l'utilisateur a marqué comme non lu.
const MARKED: &str = "!marque:localhost";
/// Un canal entièrement lu.
const READ: &str = "!lu:localhost";
const OTHER: &str = "@autre:localhost";
const THIRD: &str = "@troisieme:localhost";
/// Le mot-clé que l'utilisateur a demandé à suivre.
const KEYWORD: &str = "alpaga";

/// Règles de notification du compte : celles du serveur, plus le mot-clé
/// suivi par l'utilisateur, sans son ni mise en avant.
fn push_rules() -> Value {
    let me = UserId::parse(user_id()).unwrap();
    let mut rules = serde_json::to_value(Ruleset::server_default(&me)).unwrap();
    let mut content = rules["content"].as_array().cloned().unwrap_or_default();
    content.insert(
        0,
        json!({ "rule_id": KEYWORD, "pattern": KEYWORD, "enabled": true, "default": false, "actions": ["notify"] }),
    );
    rules["content"] = Value::Array(content);
    json!({ "type": "m.push_rules", "content": { "global": rules } })
}

/// Un salon rejoint : sa création, ses membres, ses comptes de non-lus d'après
/// le serveur et ses données propres, sans message.
fn joined(name: &str, members: &[&str], counts: Value, account_data: Value) -> Value {
    let mut state = vec![json!({
        "type": "m.room.create", "state_key": "", "sender": OTHER, "event_id": format!("${name}-creation"),
        "origin_server_ts": 1, "content": { "creator": OTHER, "room_version": "10" },
    })];
    for (i, member) in members.iter().enumerate() {
        state.push(json!({
            "type": "m.room.member", "state_key": member, "sender": member, "event_id": format!("${name}-membre-{i}"),
            "origin_server_ts": 2, "content": { "membership": "join" },
        }));
    }
    json!({
        "summary": { "m.joined_member_count": members.len() },
        "state": { "events": state },
        "timeline": { "events": [], "limited": false, "prev_batch": "p0" },
        "unread_notifications": counts,
        "account_data": { "events": account_data },
    })
}

/// Les quatre salons, les règles de notification du compte et le message direct.
fn sync_response() -> Value {
    let me = user_id();
    let me = me.as_str();
    json!({
        "next_batch": "s1",
        "account_data": { "events": [push_rules(), { "type": "m.direct", "content": { OTHER: [DIRECT] } }] },
        "rooms": { "join": {
            CHANNEL: joined("canal", &[OTHER, THIRD, me], json!({ "notification_count": 3, "highlight_count": 1 }), json!([])),
            DIRECT: joined("direct", &[OTHER, me], json!({ "notification_count": 1, "highlight_count": 0 }), json!([])),
            MARKED: joined("marque", &[OTHER, THIRD, me], json!({}), json!([{ "type": "m.marked_unread", "content": { "unread": true } }])),
            READ: joined("lu", &[OTHER, THIRD, me], json!({}), json!([])),
        } },
    })
}

/// Une session ouverte sur le faux serveur, avec les salons synchronisés.
async fn session_with_rooms(server: &MatrixMockServer) -> Bench {
    open_with_rooms(server, Bench::new()).await
}

async fn open_with_rooms(server: &MatrixMockServer, bench: Bench) -> Bench {
    server.mock_versions().ok().mount().await;
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());

    // Synchronisation classique, plus simple à simuler que la synchronisation
    // glissante de l'app : même base locale à l'arrivée.
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sync_response()))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
    bench
}

/// Ce que l'app décide pour un nouveau message de l'autre membre : les actions
/// viennent des règles du compte, évaluées par le SDK comme à la réception.
async fn banner(bench: &Bench, room_id: &str, content: Value) -> bool {
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(&RoomId::parse(room_id).unwrap()).unwrap();
    let event: Raw<AnySyncTimelineEvent> = serde_json::from_value(json!({
        "type": "m.room.message", "sender": OTHER, "event_id": "$nouveau", "origin_server_ts": 100, "content": content,
    }))
    .unwrap();
    let rules = client.account().push_rules().await.unwrap();
    let context = room.push_condition_room_ctx().await.unwrap().unwrap();
    let actions = rules.get_actions(&event, &context).await.to_vec();
    // Le SDK n'appelle l'app que pour un message qui notifie.
    assert!(actions.iter().any(|action| action.should_notify()), "{room_id} : {actions:?}");
    wants_banner(&actions, &room, &event).await
}

/// La liste des salons telle que l'interface la reçoit, dès que `ready` la
/// juge à jour : le moteur la recalcule un quart de seconde après les
/// changements.
async fn rooms_when(bench: &Bench, ready: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let rooms = serde_json::to_value(bench.service.rooms_snapshot()).unwrap();
        if ready(&rooms) {
            return rooms;
        }
        assert!(Instant::now() < deadline, "salons attendus : {rooms:#}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Un canal de la liste, par son identifiant.
fn channel<'a>(rooms: &'a Value, id: &str) -> Option<&'a Value> {
    rooms["channels"].as_array()?.iter().find(|room| room["id"] == id)
}

/// Non-lus et mentions d'un canal de la liste.
fn unread_counts(rooms: &Value, id: &str) -> Option<(Value, Value)> {
    channel(rooms, id).map(|room| (room["unread"].clone(), room["mentions"].clone()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn banniere_seulement_si_la_regle_le_prevoit() {
    let server = mock_server().await;
    let bench = session_with_rooms(&server).await;
    let text = |body: &str| json!({ "msgtype": "m.text", "body": body });

    // Un message ordinaire de canal : la pastille seulement.
    assert!(!banner(&bench, CHANNEL, text("Bonjour à tous")).await);
    // Une mention de l'utilisateur.
    let mention =
        json!({ "msgtype": "m.text", "body": "Une question pour toi", "m.mentions": { "user_ids": [user_id()] } });
    assert!(banner(&bench, CHANNEL, mention).await);
    // Un message direct, même ordinaire.
    assert!(banner(&bench, DIRECT, text("Bonjour")).await);
    // Le mot-clé suivi par l'utilisateur : sa règle ne met rien en avant, mais
    // c'est lui qui l'a posée.
    assert!(banner(&bench, CHANNEL, text(&format!("Le projet {KEYWORD} avance"))).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_lus_mentions_et_pastille() {
    let server = mock_server().await;
    let bench = session_with_rooms(&server).await;
    let expected = [
        // Messages à lire dont une mention, d'après les comptes du serveur.
        (CHANNEL, (json!(true), json!(1))),
        (DIRECT, (json!(true), json!(0))),
        // Marqué comme non lu par l'utilisateur, sans message à lire.
        (MARKED, (json!(true), json!(0))),
        (READ, (json!(false), json!(0))),
    ];
    // Une liste calculée avant la fin du traitement de la synchronisation peut
    // avoir les salons sans leurs compteurs : le recalcul suivant les apporte.
    // On attend donc les compteurs eux-mêmes, pas seulement les salons (#329).
    rooms_when(&bench, |rooms| expected.iter().all(|(id, counts)| unread_counts(rooms, id).as_ref() == Some(counts)))
        .await;

    // La pastille : la mention. Le message direct n'a pas encore de message
    // compté, le SDK n'en a reçu aucun : non lu sans nombre, comme une
    // conversation marquée non lue, il ne compte pas (#491).
    assert_eq!(badge_count(&bench.service.rooms_snapshot()), 1);
    // Pour le point de la pastille (#358) : les messages non lus hors fils,
    // que le SDK compte parmi ceux qu'il a reçus (#366). Aucun encore ici :
    // seulement les comptes du serveur.
    assert_eq!(unread(&bench.service.rooms_snapshot()), Unread { mentions: 1, messages: 0 });

    // Un message ordinaire arrive dans le canal : il compte pour le point.
    let message = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": "$bonjour", "origin_server_ts": 100,
        "content": { "msgtype": "m.text", "body": "Bonjour" },
    });
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": "s2",
            "rooms": { "join": { CHANNEL: {
                "timeline": { "events": [message], "limited": false },
                "unread_notifications": { "notification_count": 4, "highlight_count": 1 },
            } } },
        })))
        .mount_as_scoped(server.server())
        .await;
    bench.service.client().await.unwrap().sync_once(SyncSettings::default()).await.unwrap();
    rooms_when(&bench, |rooms| channel(rooms, CHANNEL).is_some_and(|c| c["unreadCount"] == 1)).await;
    assert_eq!(unread(&bench.service.rooms_snapshot()), Unread { mentions: 1, messages: 1 });
}

/// De la synchronisation à la bannière du système (#575) : le SDK évalue les
/// règles du compte, l'app décide, puis demande la bannière, avec son titre,
/// son texte et son salon. Seul le dernier pas, l'affichage par macOS, Windows
/// ou Linux, reste à la recette.
#[cfg(not(sans_tauri))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn de_la_synchronisation_a_la_banniere() {
    use std::{sync::atomic::Ordering, time::SystemTime};

    use crate::notifications::{OpenThread, TestBanner};

    let server = mock_server().await;
    let (bench, desk) = Bench::with_alerts();
    let bench = open_with_rooms(&server, bench).await;
    let client = bench.service.client().await.unwrap();

    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
    let message = |id: &str, sender: &str, ts: u64, body: &str, mentions: Value| {
        json!({
            "type": "m.room.message", "sender": sender, "event_id": id, "origin_server_ts": ts,
            "content": { "msgtype": "m.text", "body": body, "m.mentions": mentions },
        })
    };
    let me = user_id();
    let nobody = json!({});
    // Chaque lot : ce qui arrive dans un salon.
    let receive = async |batch: &str, room: &str, events: Vec<Value>| {
        let _sync = Mock::given(method("GET"))
            .and(path("/_matrix/client/v3/sync"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "next_batch": batch,
                "rooms": { "join": { room: { "timeline": { "events": events, "limited": false } } } },
            })))
            .mount_as_scoped(server.server())
            .await;
        client.sync_once(SyncSettings::default()).await.unwrap();
    };
    // Les bannières partent à part de la synchronisation, et peuvent se croiser :
    // chacune s'attend elle-même. Celles qui ne doivent pas partir se cherchent à
    // la fin, dans la liste entière.
    let shown = async |body: &str| -> TestBanner {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let banners = desk.banners.lock().unwrap().clone();
            if let Some(banner) = banners.iter().find(|banner| banner.body == body) {
                return banner.clone();
            }
            assert!(Instant::now() < deadline, "« {body} » n'a pas eu sa bannière : {banners:?}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };

    // Un message direct : le nom de la personne, puis ce qu'elle dit.
    receive("s2", DIRECT, vec![message("$direct", OTHER, now, "Tu as une minute ?", nobody.clone())]).await;
    let direct = shown("Tu as une minute ?").await;
    assert_eq!(
        direct,
        TestBanner {
            title: "autre".into(),
            body: "Tu as une minute ?".into(),
            room_id: Some(DIRECT.into()),
            thread_root: None,
            sound: true
        }
    );

    // Dans un canal : ni un message ordinaire, ni le sien, ni une mention d'il
    // y a une heure. La mention d'aujourd'hui, oui, avec qui l'écrit.
    let mention = json!({ "user_ids": [me.as_str()] });
    receive(
        "s3",
        CHANNEL,
        vec![
            message("$ordinaire", OTHER, now, "Bonjour à tous", nobody.clone()),
            message("$mien", me.as_str(), now, "Je vous réponds", mention.clone()),
            message("$vieux", OTHER, now - 3_600_000, "Une vieille question", mention.clone()),
            message("$mention", OTHER, now, "Une question pour toi", mention.clone()),
        ],
    )
    .await;
    let question = shown("autre\u{a0}: Une question pour toi").await;
    assert_eq!((question.room_id.as_deref(), question.thread_root), (Some(CHANNEL), None));

    // Une réponse dans un fil : la bannière porte ce fil, que son clic ouvrira (#1646).
    let mut answer = message("$reponse", OTHER, now, "Une réponse pour toi", mention.clone());
    answer["content"]["m.relates_to"] = json!({ "rel_type": "m.thread", "event_id": "$racine" });
    receive("s3-fil", CHANNEL, vec![answer]).await;
    let answer = shown("autre\u{a0}: Une réponse pour toi").await;
    assert_eq!((answer.room_id.as_deref(), answer.thread_root.as_deref()), (Some(CHANNEL), Some("$racine")));

    // La conversation ouverte, la fenêtre derrière une autre : la bannière part.
    // La fenêtre au premier plan : la personne lit le message, pas de bannière.
    bench.service.alerts.as_ref().unwrap().set_active_room(Some(DIRECT.into()));
    receive("s4", DIRECT, vec![message("$derriere", OTHER, now, "Et maintenant ?", nobody.clone())]).await;
    shown("Et maintenant ?").await;
    desk.in_front.store(true, Ordering::Relaxed);
    receive("s5", DIRECT, vec![message("$sous-les-yeux", OTHER, now, "Tu lis ceci", nobody)]).await;
    receive("s6", CHANNEL, vec![message("$ailleurs", OTHER, now, "Encore toi", mention.clone())]).await;
    shown("autre\u{a0}: Encore toi").await;

    // Un fil de ce canal reste ouvert à côté de la conversation (#1841) : ce qui y arrive est
    // sous les yeux, mais pas ce qui arrive dans un autre de ses fils.
    bench
        .service
        .alerts
        .as_ref()
        .unwrap()
        .set_active_thread(Some(OpenThread { room_id: CHANNEL.into(), root_id: "$ordinaire".into() }));
    let reply = |id: &str, root: &str, body: &str| {
        let mut reply = message(id, OTHER, now, body, mention.clone());
        reply["content"]["m.relates_to"] = json!({ "rel_type": "m.thread", "event_id": root });
        reply
    };
    receive("s7", CHANNEL, vec![reply("$fil-ouvert", "$ordinaire", "Dans le fil ouvert")]).await;
    receive("s8", CHANNEL, vec![reply("$autre-fil", "$mention", "Dans un autre fil")]).await;
    shown("autre\u{a0}: Dans un autre fil").await;

    // Un fil que l'on ne suit plus (#1773) : ses réponses se taisent, même dans un
    // message direct, mais pas une mention.
    desk.in_front.store(false, Ordering::Relaxed);
    {
        let follows = json!({ "threads": [{ "room_id": DIRECT, "event_id": "$fil", "followed": false }] });
        let _sync = Mock::given(method("GET"))
            .and(path("/_matrix/client/v3/sync"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "next_batch": "s9",
                "account_data": { "events": [{ "type": super::followed::FOLLOWS_EVENT, "content": follows }] },
            })))
            .mount_as_scoped(server.server())
            .await;
        client.sync_once(SyncSettings::default()).await.unwrap();
    }
    let in_unfollowed = |id: &str, body: &str, mentions: Value| {
        let mut reply = message(id, OTHER, now, body, mentions);
        reply["content"]["m.relates_to"] = json!({ "rel_type": "m.thread", "event_id": "$fil" });
        reply
    };
    receive("s10", DIRECT, vec![in_unfollowed("$tu", "Une réponse de plus", json!({}))]).await;
    receive("s11", DIRECT, vec![in_unfollowed("$cite", "Ton avis ?", json!({ "user_ids": [me.as_str()] }))]).await;
    shown("Ton avis ?").await;

    let mut all: Vec<String> = desk.banners.lock().unwrap().iter().map(|banner| banner.body.clone()).collect();
    all.sort();
    assert_eq!(
        all,
        [
            "Et maintenant ?",
            "Ton avis ?",
            "Tu as une minute ?",
            "autre\u{a0}: Dans un autre fil",
            "autre\u{a0}: Encore toi",
            "autre\u{a0}: Une question pour toi",
            "autre\u{a0}: Une réponse pour toi"
        ]
    );
}

/// « Me prévenir seulement à ces heures » (#1813) : hors de ces heures, ni
/// bannière ni rappel ; le premier message de la reprise prévient, sans rien
/// toucher. Un message arrivé hors des heures pendant une veille se tait aussi
/// au réveil.
#[cfg(not(sans_tauri))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hors_des_heures_choisies_ni_banniere_ni_rappel() {
    use std::time::SystemTime;

    use matrix_sdk::{deserialized_responses::RawAnySyncOrStrippedTimelineEvent, sync::Notification};

    use crate::notifications::NotificationPrefs;

    const DAY: u64 = 86_400_000;

    let server = mock_server().await;
    let (bench, desk) = Bench::with_alerts();
    let bench = open_with_rooms(&server, bench).await;
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(&RoomId::parse(DIRECT).unwrap()).unwrap();
    let alerts = bench.service.alerts.as_ref().unwrap();
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;

    // Le jour de la semaine, du lundi (1) au dimanche (7), `shift` jours après
    // aujourd'hui en UTC : à l'heure du poste, c'est ce jour-là ou un voisin.
    let day = |shift: u64| (now / DAY + shift + 3) % 7 + 1;
    let choose = |enabled: bool, days: &[u64]| {
        let hours = json!({ "enabled": true, "days": days, "from": "00:00", "to": "00:00" });
        alerts.set_prefs(NotificationPrefs {
            enabled,
            hours: Some(serde_json::from_value(hours).unwrap()),
            ..NotificationPrefs::default()
        });
    };
    let receive = async |id: &str, ts: u64| {
        let event: Raw<AnySyncTimelineEvent> = serde_json::from_value(json!({
            "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": ts,
            "content": { "msgtype": "m.text", "body": id },
        }))
        .unwrap();
        let rules = client.account().push_rules().await.unwrap();
        let context = room.push_condition_room_ctx().await.unwrap().unwrap();
        let actions = rules.get_actions(&event, &context).await.to_vec();
        let notification = Notification { actions, event: RawAnySyncOrStrippedTimelineEvent::Sync(event) };
        alerts.on_notification(notification, room.clone()).await
    };

    // Aujourd'hui n'est pas choisi.
    choose(true, &[day(3)]);
    assert!(!receive("$hors-des-heures", now).await);
    assert!(!alerts.remind("Rappel", "hors des heures", DIRECT));
    assert!(desk.banners.lock().unwrap().is_empty());
    // Notifications coupées : les heures ne retiennent plus le rappel demandé.
    choose(false, &[day(3)]);
    assert!(alerts.remind("Rappel", "demandé", DIRECT));

    // La reprise : hier, aujourd'hui et demain sont choisis.
    choose(true, &[day(6), day(0), day(1)]);
    assert!(receive("$a-la-reprise", now).await);
    // Sortie de veille : ce qui est arrivé il y a trois jours était hors des heures.
    alerts.catch_up_since(now - 4 * DAY);
    assert!(!receive("$pendant-la-veille", now - 3 * DAY).await);
    // Témoin : tous les jours choisis, un message du même âge prévient.
    choose(true, &[1, 2, 3, 4, 5, 6, 7]);
    assert!(receive("$de-la-veille", now - 3 * DAY).await);

    let shown: Vec<String> = desk.banners.lock().unwrap().iter().map(|banner| banner.body.clone()).collect();
    assert_eq!(shown, ["demandé", "$a-la-reprise", "$de-la-veille"]);
}
