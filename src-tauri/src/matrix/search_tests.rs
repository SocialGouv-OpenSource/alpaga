//! Recherche dans tout l'historique (#672) : un message arrivé par la
//! synchronisation entre dans l'index chiffré de l'appareil, et se retrouve
//! sans ses accents. Bureau seulement, comme l'index. Sur le banc d'essai de
//! `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

use crate::matrix::session_tests::mock_server;
use matrix_sdk::{
    config::SyncSettings,
    deserialized_responses::TimelineEvent,
    test_utils::wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path, path_regex},
    },
};
use serde_json::json;

#[cfg(not(windows))]
use super::session_tests::Bench;
use super::{
    messages_tests::{ROOM, session_with_room},
    search::{MAX_LOST, load_page},
};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_recu_se_retrouve_sans_ses_accents() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;

    // Un nouveau message, une fois le salon ouvert : le cache d'événements l'indexe.
    let client = bench.service.client().await.unwrap();
    let message = json!({
        "type": "m.room.message", "sender": "@autre:localhost", "event_id": "$comite", "origin_server_ts": 10,
        "content": { "msgtype": "m.text", "body": "Réunion du comité lundi" },
    });
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": "s2",
            "rooms": { "join": { ROOM: { "timeline": { "events": [message], "limited": false } } } },
        })))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let found = bench.service.clone().search_messages("reunion comite".into(), None, false).await.unwrap().hits;
        if found.iter().any(|hit| hit.message.key == "$comite") {
            let hit = found.iter().find(|hit| hit.message.key == "$comite").unwrap();
            assert_eq!(hit.message.room_id, ROOM);
            assert_eq!(hit.message.body, "Réunion du comité lundi");
            // Dans ce salon seulement, aussi.
            let here =
                bench.service.clone().search_messages("lundi".into(), Some(ROOM.into()), false).await.unwrap().hits;
            assert!(here.iter().any(|hit| hit.message.key == "$comite"), "{here:?}");
            return;
        }
        assert!(Instant::now() < deadline, "pas encore dans l'index : {found:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Un fichier se trouve par son nom, même s'il a une légende, et par sa légende
/// (#1829). La recherche de fichiers laisse les messages qui disent le même mot.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_fichier_se_trouve_par_son_nom_et_par_sa_legende() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let client = bench.service.client().await.unwrap();
    let event = |id: &str, ts: u32, content: serde_json::Value| {
        json!({
            "type": "m.room.message", "sender": "@autre:localhost", "event_id": id, "origin_server_ts": ts,
            "content": content,
        })
    };
    let file = |body: &str, filename: &str| {
        json!({
            "msgtype": "m.file", "body": body, "filename": filename, "url": "mxc://localhost/fichier",
            "info": { "size": 2048 },
        })
    };
    let events = [
        event("$legende", 10_000, file("Version de Sophie", "Tableau_budget-2027.xlsx")),
        event("$nu", 11_000, file("budget.ods", "budget.ods")),
        event("$texte", 12_000, json!({ "msgtype": "m.text", "body": "Le budget de Sophie est prêt" })),
    ];
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": "s2",
            "rooms": { "join": { ROOM: { "timeline": { "events": events, "limited": false } } } },
        })))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();

    let keys = async |text: &str, room: Option<&str>, files: bool| {
        let found = bench.service.clone().search_messages(text.into(), room.map(str::to_owned), files).await.unwrap();
        found.hits.into_iter().map(|hit| hit.message.key).collect::<Vec<_>>()
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while keys("budget", None, false).await.len() < 3 {
        assert!(Instant::now() < deadline, "les trois messages ne sont pas encore dans l'index");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(keys("budget", None, false).await, ["$texte", "$nu", "$legende"]);
    assert_eq!(keys("budget", None, true).await, ["$nu", "$legende"]);
    assert_eq!(keys("tableau", Some(ROOM), true).await, ["$legende"]);
    assert_eq!(keys("sophie", None, true).await, ["$legende"]);

    // La page reçoit le nom à côté de la légende, et l'antivirus n'a rien à dire : rien n'est lu.
    let found = bench.service.clone().search_messages("tableau".into(), None, true).await.unwrap();
    let hit = serde_json::to_value(&found.hits[0]).unwrap();
    assert_eq!(hit["body"], "Version de Sophie");
    assert_eq!(hit["attachment"]["name"], "Tableau_budget-2027.xlsx");
    assert_eq!(hit["attachment"]["size"], 2048);
}

/// Deux limites de la recherche de fichiers (#1829). Un fichier derrière trop de
/// messages plus récents qui disent le même mot n'est pas atteint : la réponse
/// dit qu'elle s'est arrêtée, et un mot de plus le trouve. Un nom venu d'un Mac,
/// ses accents écrits à part, se trouve comme un autre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_recherche_arretee_le_dit_et_les_accents_a_part_se_trouvent() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let client = bench.service.client().await.unwrap();
    let event = |id: String, ts: u32, content: serde_json::Value| {
        json!({
            "type": "m.room.message", "sender": "@autre:localhost", "event_id": id, "origin_server_ts": ts,
            "content": content,
        })
    };
    let file = |name: &str| json!({ "msgtype": "m.file", "body": name, "url": "mxc://localhost/fichier", "info": { "size": 2048 } });
    let mut events = vec![
        event("$ods".into(), 1_000, file("projet.ods")),
        event("$compose".into(), 2_000, file("R\u{e9}union-comit\u{e9}.pdf")),
        event("$a_part".into(), 3_000, file("Re\u{301}union-comite\u{301}.pdf")),
    ];
    events.extend((0..120_u32).map(|n| {
        event(format!("$texte{n}"), 10_000 + n * 1_000, json!({ "msgtype": "m.text", "body": "Le projet avance" }))
    }));
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": "s2",
            "rooms": { "join": { ROOM: { "timeline": { "events": events, "limited": false } } } },
        })))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();

    let search = async |text: &str, room: Option<&str>, files: bool| {
        let found = bench.service.clone().search_messages(text.into(), room.map(str::to_owned), files).await.unwrap();
        (found.hits.into_iter().map(|hit| hit.message.key).collect::<Vec<_>>(), found.partial)
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while !search("avance", None, false).await.1
        || search("ods", None, true).await.0.is_empty()
        || search("pdf", None, true).await.0.len() < 2
    {
        assert!(Instant::now() < deadline, "les messages ne sont pas encore dans l'index");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    for room in [None, Some(ROOM)] {
        assert_eq!(search("projet", room, true).await, (vec![], true));
        assert_eq!(search("projet ods", room, true).await, (vec!["$ods".to_owned()], false));
        // La limite de résultats aussi : 100 messages sur 121.
        let (messages, partial) = search("projet", room, false).await;
        assert_eq!((messages.len(), partial), (100, true));
    }
    for text in ["réunion", "reunion", "comité", "\"réunion comité\""] {
        assert_eq!(
            search(text, None, true).await,
            (vec!["$a_part".to_owned(), "$compose".to_owned()], false),
            "{text}"
        );
    }
}

/// L'index ne garde que l'identifiant d'un message : s'il n'est pas encore
/// dans le cache d'événements, il est demandé au serveur. Un résultat que le
/// serveur ne rend pas est écarté, sans faire échouer la recherche ni perdre
/// les autres résultats de la page. Sous Windows, cet instant entre l'index et
/// le cache faisait échouer l'essai ci-dessus, et sortait des PR de la file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_resultat_que_le_serveur_ne_rend_pas_est_ecarte() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(&matrix_sdk::ruma::RoomId::parse(ROOM).unwrap()).unwrap();
    // Le serveur ne connaît que ce message ; pour tout autre, il répond 404.
    Mock::given(method("GET"))
        .and(path_regex(r"/rooms/.*/event/\$ailleurs$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "type": "m.room.message", "sender": "@autre:localhost", "event_id": "$ailleurs", "origin_server_ts": 20,
            "room_id": ROOM, "content": { "msgtype": "m.text", "body": "Compte rendu du comité" },
        })))
        .mount(server.server())
        .await;
    let id = |id: &str| matrix_sdk::ruma::OwnedEventId::try_from(id).unwrap();

    let page = vec![(room.clone(), id("$perdu")), (room.clone(), id("$ailleurs")), (room.clone(), id("$perdu-aussi"))];
    let loaded = load_page(page, &AtomicUsize::new(0)).await;
    let ids: Vec<_> = loaded.iter().filter_map(|(_, event)| event.event_id()).collect();
    assert_eq!(ids, ["$ailleurs"]);

    // Une page dont rien ne se charge : aucun résultat, et pas d'erreur.
    assert!(load_page(vec![(room, id("$perdu"))], &AtomicUsize::new(0)).await.is_empty());
}

/// Un index plein de messages que le serveur ne rend plus (salon quitté,
/// pare-feu) ne les lui redemande pas tous (#1056) : après `MAX_LOST` échecs,
/// plus aucune requête, et un message de l'appareil est toujours rendu.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apres_trop_d_echecs_la_recherche_ne_lit_plus_que_l_appareil() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(&matrix_sdk::ruma::RoomId::parse(ROOM).unwrap()).unwrap();
    let id = |id: String| matrix_sdk::ruma::OwnedEventId::try_from(id).unwrap();
    // Un message arrivé par la synchronisation : il est dans le cache.
    let message = json!({
        "type": "m.room.message", "sender": "@autre:localhost", "event_id": "$garde", "origin_server_ts": 10,
        "content": { "msgtype": "m.text", "body": "Gardé sur l'appareil" },
    });
    let sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": "s2",
            "rooms": { "join": { ROOM: { "timeline": { "events": [message], "limited": false } } } },
        })))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
    drop(sync);
    let deadline = Instant::now() + Duration::from_secs(10);
    let known = || async {
        let (cache, _handles) = client.event_cache()?.room(room.room_id()).await.ok()?;
        cache.find_event(&id("$garde".into())).await.ok()?
    };
    while known().await.is_none() {
        assert!(Instant::now() < deadline, "le message n'est pas entré dans le cache");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let asked = || async {
        let requests = server.server().received_requests().await.unwrap_or_default();
        requests.iter().filter(|request| request.url.path().contains("/event/")).count()
    };
    let page = |from: usize, len: usize| -> Vec<_> {
        let gone = (from..from + len).map(|n| (room.clone(), id(format!("$parti{n}"))));
        gone.chain([(room.clone(), id("$garde".into()))]).collect()
    };
    let ids = |loaded: Vec<(matrix_sdk::Room, _)>| -> Vec<String> {
        let events = loaded.iter().filter_map(|(_, event): &(_, TimelineEvent)| event.event_id());
        events.map(|id| id.to_string()).collect()
    };
    let lost = AtomicUsize::new(0);

    assert_eq!(ids(load_page(page(0, MAX_LOST), &lost).await), ["$garde"]);
    assert_eq!(lost.load(Ordering::Relaxed), MAX_LOST);
    let before = asked().await;
    assert!(before >= MAX_LOST, "{before} requêtes");

    // La page suivante de la même recherche : plus rien n'est demandé.
    assert_eq!(ids(load_page(page(1000, 100), &lost).await), ["$garde"]);
    assert_eq!(asked().await, before);
}

/// L'index d'un salon recréé vide par le SDK, faute de fichiers ouverts
/// (#1068) : ses anciens messages, pourtant sur l'appareil, ne se trouvent plus,
/// et la remontée ne les y remet pas. La réparation les fait revenir, sans le
/// serveur. Pas sous Windows, où l'index reste en mémoire (#736).
#[cfg(not(windows))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_index_recree_vide_est_complete_depuis_l_appareil() {
    use matrix_sdk::event_cache::SearchBackfillStrategy;

    use super::search::{REINDEXED, REPAIRED};

    async fn found(bench: &Bench) -> bool {
        let hits = bench.service.clone().search_messages("comité".into(), None, false).await.unwrap().hits;
        hits.iter().any(|hit| hit.message.key == "$comite")
    }
    /// Une relance de l'app, puis la remontée de l'historique, comme en vrai.
    async fn relaunch(bench: &mut Bench) {
        bench.reopen_app();
        bench.service.clone().restore().await;
        let client = bench.service.client().await.unwrap();
        client.event_cache().unwrap().run_search_backfill(SearchBackfillStrategy::Background).await;
    }

    let server = mock_server().await;
    let mut bench = session_with_room(&server).await;
    let base = bench.stores_dir().join("base");
    std::fs::write(base.join("essai-remontee"), b"").unwrap();
    let client = bench.service.client().await.unwrap();
    let message = json!({
        "type": "m.room.message", "sender": "@autre:localhost", "event_id": "$comite", "origin_server_ts": 10,
        "content": { "msgtype": "m.text", "body": "Réunion du comité lundi" },
    });
    let sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": "s2",
            "rooms": { "join": { ROOM: { "timeline": { "events": [message], "limited": false } } } },
        })))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
    drop((sync, client));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !found(&bench).await {
        assert!(Instant::now() < deadline, "le message n'est pas entré dans l'index");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // La panne : l'index du salon est effacé, les marqueurs restent.
    bench.close_app().await;
    let index = base.join("recherche");
    std::fs::remove_dir_all(index.join(ROOM)).unwrap();
    std::fs::write(index.join(REINDEXED), b"").unwrap();
    assert!(index.join(REPAIRED).exists());
    relaunch(&mut bench).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!found(&bench).await, "la remontée suffit : la réparation ne sert à rien");

    // La première version corrigée : elle ne s'est pas encore marquée.
    bench.close_app().await;
    std::fs::remove_file(index.join(REPAIRED)).unwrap();
    // Fermée avant la fin : le marqueur du SDK est retiré, rien n'est réindexé.
    bench.reopen_app();
    bench.service.clone().restore().await;
    bench.close_app().await;
    assert!(index.join(REPAIRED).exists() && !index.join(REINDEXED).exists());
    // Le lancement suivant reprend.
    relaunch(&mut bench).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !found(&bench).await {
        assert!(Instant::now() < deadline, "le message n'est pas revenu dans l'index");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(index.join(REPAIRED).exists() && index.join(REINDEXED).exists());
}
