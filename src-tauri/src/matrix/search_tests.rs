//! Recherche dans tout l'historique (#672) : un message arrivé par la
//! synchronisation entre dans l'index chiffré de l'appareil, et se retrouve
//! sans ses accents. Bureau seulement, comme l'index. Sur le banc d'essai de
//! `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path, path_regex},
        },
    },
};
use serde_json::json;

use super::{
    messages_tests::{ROOM, session_with_room},
    search::load_page,
};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_recu_se_retrouve_sans_ses_accents() {
    let server = MatrixMockServer::new().await;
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
        let found = bench.service.clone().search_messages("reunion comite".into(), None).await.unwrap();
        if found.iter().any(|hit| hit.key == "$comite") {
            let hit = found.iter().find(|hit| hit.key == "$comite").unwrap();
            assert_eq!(hit.room_id, ROOM);
            assert_eq!(hit.body, "Réunion du comité lundi");
            // Dans ce salon seulement, aussi.
            let here = bench.service.clone().search_messages("lundi".into(), Some(ROOM.into())).await.unwrap();
            assert!(here.iter().any(|hit| hit.key == "$comite"), "{here:?}");
            return;
        }
        assert!(Instant::now() < deadline, "pas encore dans l'index : {found:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// L'index ne garde que l'identifiant d'un message : s'il n'est pas encore
/// dans le cache d'événements, il est demandé au serveur. Un résultat que le
/// serveur ne rend pas est écarté, sans faire échouer la recherche ni perdre
/// les autres résultats de la page. Sous Windows, cet instant entre l'index et
/// le cache faisait échouer l'essai ci-dessus, et sortait des PR de la file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_resultat_que_le_serveur_ne_rend_pas_est_ecarte() {
    let server = MatrixMockServer::new().await;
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
    let loaded = load_page(page).await;
    let ids: Vec<_> = loaded.iter().filter_map(|(_, event)| event.event_id()).collect();
    assert_eq!(ids, ["$ailleurs"]);

    // Une page dont rien ne se charge : aucun résultat, et pas d'erreur.
    assert!(load_page(vec![(room, id("$perdu"))]).await.is_empty());
}
