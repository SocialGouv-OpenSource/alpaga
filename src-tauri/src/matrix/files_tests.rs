//! Fichiers d'un canal (#671) : ce que le panneau « Fichiers » reçoit de
//! l'historique chargé sur l'appareil. Sur le banc d'essai de `session_tests` :
//! faux serveur Matrix, faux hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use matrix_sdk::{
    config::SyncSettings,
    test_utils::wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path, path_regex},
    },
};
use serde_json::json;

use super::session_tests::{Bench, open_for, quiet_sliding_sync, user_id};

const ROOM: &str = "!salon-fichiers:localhost";
const OTHER: &str = "@autre:localhost";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fichiers_du_canal_sans_les_messages() {
    let server = mock_server().await;
    // La synchronisation glissante de l'app reçoit une réponse sans rien de
    // neuf : refusée, elle ferait vider le cache d'événements au bout de 5 s,
    // et les messages du canal disparaîtraient (#1425).
    quiet_sliding_sync(&server).await;
    server.mock_versions().ok().mount().await;
    server.mock_room_state_encryption().plain().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());

    let member = |user: &str, id: &str| {
        json!({
            "type": "m.room.member", "state_key": user, "sender": user, "event_id": id, "origin_server_ts": 2,
            "content": { "membership": "join" },
        })
    };
    let sync = json!({
        "next_batch": "s1",
        "rooms": { "join": { ROOM: {
            "state": { "events": [
                {
                    "type": "m.room.create", "state_key": "", "sender": OTHER, "event_id": "$creation",
                    "origin_server_ts": 1, "content": { "creator": OTHER, "room_version": "10" },
                },
                member(OTHER, "$arrivee-autre"),
                member(&user_id(), "$arrivee-moi"),
            ] },
            "timeline": {
                "events": [
                    {
                        "type": "m.room.message", "sender": OTHER, "event_id": "$texte", "origin_server_ts": 4,
                        "content": { "msgtype": "m.text", "body": "Voici le plan" },
                    },
                    {
                        "type": "m.room.message", "sender": OTHER, "event_id": "$plan", "origin_server_ts": 5,
                        "content": {
                            "msgtype": "m.image", "body": "plan.png", "url": "mxc://localhost/plan",
                            "info": { "mimetype": "image/png", "size": 1234, "w": 800, "h": 600 },
                        },
                    },
                ],
                "limited": false,
                "prev_batch": "p0",
            },
        } } },
    });
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sync))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();

    let found = bench.service.clone().room_files(ROOM.into(), false).await.unwrap();
    let files: Vec<_> = found.files.iter().map(|f| (f.message.event_id.clone(), f.message.kind)).collect();
    assert_eq!(files, [(Some("$plan".to_owned()), "image")], "seule l'image est un fichier");
    let attachment = found.files[0].message.attachment.as_ref().unwrap();
    assert_eq!(attachment.name, "plan.png");
    assert_eq!(found.searched_since, Some(4), "le plus ancien message parcouru");
}

/// Une image que le pare-feu de Tchap refuse (#735) : une page HTML, avec une
/// erreur 500. Trois essais, et l'échec est rendu tout de suite ; le SDK, seul,
/// la redemandait pendant un quart d'heure. Une erreur isolée, elle, passe.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_image_refusee_n_est_pas_redemandee_sans_fin() {
    use std::time::{Duration, Instant};

    let server = mock_server().await;
    // La synchronisation glissante de l'app reçoit une réponse sans rien de
    // neuf, comme dans `fichiers_du_canal_sans_les_messages` (#1425).
    quiet_sliding_sync(&server).await;
    server.mock_versions().ok().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());

    let thumbnail =
        |id: &str| Mock::given(method("GET")).and(path_regex(format!(r"/media/.*thumbnail/example\.org/{id}$")));
    let firewall =
        || ResponseTemplate::new(500).set_body_raw("<html>Le serveur semble injoignable</html>", "text/html");
    thumbnail("refusee").respond_with(firewall()).mount(server.server()).await;
    thumbnail("capricieuse").respond_with(firewall()).up_to_n_times(1).mount(server.server()).await;
    thumbnail("capricieuse")
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"image".to_vec()))
        .mount(server.server())
        .await;
    let asked = async |id: &str| {
        let requests = server.server().received_requests().await.unwrap_or_default();
        requests.iter().filter(|request| request.url.path().ends_with(&format!("/example.org/{id}"))).count()
    };

    let start = Instant::now();
    assert!(bench.service.avatar("example.org", "refusee").await.is_err());
    assert_eq!(asked("refusee").await, 3);
    assert!(start.elapsed() < Duration::from_secs(30), "échec rendu en {:?}", start.elapsed());

    assert_eq!(bench.service.avatar("example.org", "capricieuse").await.unwrap(), b"image");
    assert_eq!(asked("capricieuse").await, 2);
}
