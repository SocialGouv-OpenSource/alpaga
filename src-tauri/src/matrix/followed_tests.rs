//! Fils suivis sans y avoir écrit (#1773) : un choix venu d'un autre appareil
//! fait entrer le fil dans « Mes fils », avec ses réponses à lire, et un choix
//! fait ici part de la liste du serveur, ou se dit refusé. Écrire dans un fil que
//! l'on ne suivait plus le fait suivre de nouveau. Sur le banc de `threads_tests`.

use std::time::Duration;

use matrix_sdk::{
    config::SyncSettings,
    ruma::event_id,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path, path_regex, query_param, query_param_is_missing},
        },
    },
};
use serde_json::{Value, json};

use super::{
    followed::FOLLOWS_EVENT,
    messages_tests::{self, received},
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

/// Combien de fois la racine du fil a été demandée au serveur.
async fn roots_asked(server: &MatrixMockServer) -> usize {
    let requests = server.server().received_requests().await.unwrap_or_default();
    requests.iter().filter(|r| r.method.as_str() == "GET" && r.url.path().ends_with("racine-suivie")).count()
}

/// Le serveur refuse d'écrire les choix, `times` fois.
async fn refuse_writes(server: &MatrixMockServer, times: u64) {
    let refusal = json!({ "errcode": "M_FORBIDDEN", "error": "refusé" });
    Mock::given(method("PUT"))
        .and(path_regex(FOLLOWS_PATH))
        .respond_with(ResponseTemplate::new(403).set_body_json(refusal))
        .up_to_n_times(times)
        .mount(server.server())
        .await;
}

/// Le serveur rend ces choix, et prend ceux qu'on lui écrit.
async fn serve_choices(server: &MatrixMockServer, follows: &Value) {
    for (verb, answer) in [("GET", follows.clone()), ("PUT", json!({}))] {
        Mock::given(method(verb))
            .and(path_regex(FOLLOWS_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer))
            .mount(server.server())
            .await;
    }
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
    let listed = threads_listed(&server, json!([])).await;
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

    // Le serveur ne le rend toujours pas : il reste, sans être redemandé.
    let asked = roots_asked(&server).await;
    bench.service.clone().refresh_participated(ROOM.into()).await.unwrap();
    let update = participated(&bench).await;
    assert_eq!(roots(&update), [ROOT]);
    assert_eq!(thread(&update, ROOT)["root"]["thread"]["count"], 2);
    assert_eq!(roots_asked(&server).await, asked);

    // Une réponse de plus le ramène parmi les fils récents de tous. Cette page-là se
    // demande sans `include` : « all » est la valeur par défaut, que le SDK n'écrit pas.
    drop(listed);
    let page = || Mock::given(method("GET")).and(path_regex(r"^/_matrix/client/v1/rooms/[^/]+/threads$"));
    let chunk = |roots: Value| ResponseTemplate::new(200).set_body_json(json!({ "chunk": roots }));
    page().and(query_param("include", "participated")).respond_with(chunk(json!([]))).mount(server.server()).await;
    page()
        .and(query_param_is_missing("include"))
        .respond_with(chunk(json!([thread_root(ROOT, "Qui vient ?", 3, "$redit", OTHER, 70)])))
        .mount(server.server())
        .await;
    bench.service.clone().refresh_participated(ROOM.into()).await.unwrap();
    assert_eq!(thread(&participated(&bench).await, ROOT)["root"]["thread"]["count"], 3);
    assert_eq!(roots_asked(&server).await, asked);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_choix_part_de_la_liste_du_serveur() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let _listed = threads_listed(&server, json!([])).await;
    // Le téléphone a choisi un autre fil, que cet appareil n'a pas encore reçu. Un
    // troisième est dans un salon quitté depuis : il sort de la liste.
    let left = json!({ "room_id": "!quitte:localhost", "event_id": "$quitte", "followed": true });
    serve_choices(&server, &json!({ "threads": [choice("$tel", true), left] })).await;
    Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/joined_rooms"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "joined_rooms": [ROOM] })))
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_choix_refuse_se_dit_et_ne_change_rien() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    refuse_writes(&server, 1).await;
    serve_choices(&server, &json!({ "threads": [choice("$tel", true)] })).await;
    sync_follows(&bench, &server, "s2", &json!({ "threads": [choice("$tel", true)] })).await;

    let refused = bench.service.thread_follow(ROOM.into(), ROOT.into(), true).await.unwrap_err();
    assert!(format!("{refused:#}").contains("Tchap a refusé ce choix"), "{refused:#}");
    let kept = bench.service.thread_follows().await.unwrap();
    assert_eq!(kept.iter().map(|follow| follow.root_id.as_str()).collect::<Vec<_>>(), ["$tel"]);
}

/// Le choix attend comme le message quand le serveur ne le prend pas tout de suite :
/// le prochain envoi passé le refait partir.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ecrire_dans_un_fil_le_fait_suivre_de_nouveau() {
    const CHANNEL: &str = messages_tests::ROOM;
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$envoi")).mount().await;
    let bench = messages_tests::session_with_room(&server).await;
    let choices =
        |followed: bool| json!({ "threads": [{ "room_id": CHANNEL, "event_id": ROOT, "followed": followed }] });
    // Pour répondre dans un fil qu'il n'a pas, le SDK demande d'abord le message qui l'a lancé.
    for root in ["$autre-fil", ROOT] {
        Mock::given(method("GET"))
            .and(path_regex(format!(r"/rooms/[^/]+/event/(%24|\$){}$", &root[1..])))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "type": "m.room.message", "sender": OTHER, "event_id": root, "origin_server_ts": 1, "room_id": CHANNEL,
                "content": { "msgtype": "m.text", "body": "Qui vient ?" },
            })))
            .mount(server.server())
            .await;
    }
    refuse_writes(&server, 1).await;
    serve_choices(&server, &choices(false)).await;
    sync_follows(&bench, &server, "s2", &choices(false)).await;
    let send = |thread: Option<&str>, body: &str| {
        let thread = thread.map(str::to_owned);
        bench.service.clone().send_message(CHANNEL.into(), thread, body.into(), None, Vec::new(), None)
    };

    // Dans un fil sans choix : rien à écrire.
    send(Some("$autre-fil"), "Bonjour").await.unwrap();
    received(&server, "/send/m.room.message/", 1).await;
    send(Some(ROOT), "Une question").await.unwrap();
    received(&server, FOLLOWS_EVENT, 1).await;
    send(None, "Dans le canal").await.unwrap();
    received(&server, FOLLOWS_EVENT, 2).await;
    assert_eq!(writes(&server).await, [choices(true), choices(true)]);
}
