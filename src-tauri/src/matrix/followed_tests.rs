//! Fils suivis sans y avoir écrit (#1773) : un choix venu d'un autre appareil
//! fait entrer le fil dans « Mes fils », avec ses réponses à lire, et un choix
//! fait ici part de la liste du serveur. Sur le banc de `threads_tests`.

use std::time::Duration;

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
use serde_json::{Value, json};

use super::{
    followed::FOLLOWS_EVENT,
    session_tests::{Bench, mock_server},
    threads_tests::{OTHER, ROOM, participated, roots, session_with_room, thread, thread_root, threads_listed},
};

/// Un fil des autres, où l'utilisateur n'a rien écrit.
const ROOT: &str = "$racine-suivie";
const FOLLOWS_PATH: &str = r"^/_matrix/client/v3/user/[^/]+/account_data/fr\.gouv\.social\.alpaga\.followed_threads$";

fn choice(root: &str, followed: bool) -> Value {
    json!({ "room_id": ROOM, "event_id": root, "followed": followed })
}

/// La synchronisation apporte ces choix.
async fn sync_follows(bench: &Bench, server: &MatrixMockServer, batch: &str, follows: &Value) {
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "next_batch": batch,
            "account_data": { "events": [{ "type": FOLLOWS_EVENT, "content": follows }] },
        })))
        .mount_as_scoped(server.server())
        .await;
    bench.service.client().await.unwrap().sync_once(SyncSettings::default()).await.unwrap();
}

/// Les choix écrits sur le serveur, dans l'ordre.
async fn writes(server: &MatrixMockServer) -> Vec<Value> {
    let requests = server.server().received_requests().await.unwrap_or_default();
    requests
        .iter()
        .filter(|request| request.method.as_str() == "PUT" && request.url.path().ends_with(FOLLOWS_EVENT))
        .map(|request| serde_json::from_slice(&request.body).unwrap())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_fil_suivi_sur_un_autre_appareil_entre_dans_mes_fils() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    // Le serveur ne rend que les fils où l'on a participé : aucun.
    let _listed = threads_listed(&server, json!([])).await;
    assert!(roots(&participated(&bench).await).is_empty());
    Mock::given(method("GET"))
        .and(path_regex(r"/event/(%24|\$)racine-suivie$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(thread_root(ROOT, "Qui vient ?", 2, "$dit", OTHER, 60)))
        .mount(server.server())
        .await;

    sync_follows(&bench, &server, "s2", &json!({ "threads": [choice(ROOT, true)] })).await;
    let update = bench
        .until_emitted(|| {
            let last = bench.emitted("participated-threads").pop().unwrap_or_else(|| json!({ "items": [] }));
            if roots(&last) == [ROOT] { Ok(last) } else { Err(format!("{last:#}")) }
        })
        .await;
    let followed = thread(&update, ROOT);
    assert_eq!(followed["unread"], json!(true));
    assert_eq!(followed["root"]["body"], "Qui vient ?");
    assert_eq!(followed["root"]["thread"]["count"], 2);
    let told = bench.emitted("thread-follows").pop().unwrap_or_default();
    assert_eq!(told, json!([{ "roomId": ROOM, "rootId": ROOT, "followed": true }]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_choix_part_de_la_liste_du_serveur() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let _listed = threads_listed(&server, json!([])).await;
    // Le téléphone a choisi un autre fil, que cet appareil n'a pas encore reçu.
    Mock::given(method("GET"))
        .and(path_regex(FOLLOWS_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "threads": [choice("$tel", true)] })))
        .mount(server.server())
        .await;
    Mock::given(method("PUT"))
        .and(path_regex(FOLLOWS_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;

    let expected = json!({ "threads": [choice(ROOT, false), choice("$tel", true)] });
    // Le serveur rapporte la liste écrite, comme Tchap. Un choix refusé avant l'écriture
    // arrête tout de suite l'essai, avec son erreur, au lieu d'attendre une écriture sans fin.
    let echo = async {
        while writes(&server).await.is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        sync_follows(&bench, &server, "s2", &expected).await;
        Ok(())
    };
    let (list, ()) =
        tokio::try_join!(bench.service.thread_follow(ROOM.into(), ROOT.into(), false), echo).expect("choix enregistré");
    assert_eq!(writes(&server).await, [expected]);
    assert_eq!(list.len(), 2);
    assert!(!list[0].followed);
    assert_eq!(bench.service.thread_follows().await.unwrap(), list);

    // Un salon illisible : rien ne part.
    assert!(bench.service.thread_follow("pas un salon".into(), ROOT.into(), true).await.is_err());
    assert_eq!(writes(&server).await.len(), 1);
}
