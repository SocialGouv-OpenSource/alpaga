//! Messages enregistrés retrouvés sur tous les appareils (#26), avec un compte
//! sur le faux serveur Matrix de `session_tests`, sans réseau : la liste de
//! l'appareil rejoint celle du compte une seule fois, l'ajout et le retrait
//! partent de la liste du serveur, et un changement venu d'un autre appareil
//! arrive à l'interface, ses messages relus dans leur salon.

use std::{
    future::Future,
    time::{Duration, Instant},
};

use crate::matrix::session_tests::mock_server;
use matrix_sdk::{
    config::SyncSettings,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, MockGuard, ResponseTemplate,
            matchers::{method, path, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::{
    super::session_tests::{Bench, open_for, quiet_sliding_sync, user_id},
    *,
};

const ROOM: &str = "!salon:localhost";
const ALICE: &str = "@alice:localhost";
const TS: u64 = 1_765_000_000_000;
/// La liste dans les données du compte, quel que soit l'encodage de l'identifiant.
const LIST_PATH: &str = r"^/_matrix/client/v3/user/[^/]+/account_data/fr\.gouv\.social\.alpaga\.saved_messages$";

/// Une session ouverte sur le faux serveur.
///
/// La synchronisation glissante de l'app y reçoit une réponse sans rien de
/// neuf (`quiet_sliding_sync`). Refusée, elle ferait vider le cache
/// d'événements au bout de 5 s, et les messages relus dans leur salon
/// disparaîtraient (#1425).
async fn open_session(server: &MatrixMockServer) -> Bench {
    quiet_sliding_sync(server).await;
    server.mock_versions().ok().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    bench
}

/// Une synchronisation classique, plus simple à simuler que la synchronisation
/// glissante de l'app : la base locale est la même à l'arrivée.
async fn sync(bench: &Bench, server: &MatrixMockServer, body: Value) {
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
}

fn state(kind: &str, key: &str, sender: &str, id: &str, content: Value) -> Value {
    json!({ "type": kind, "state_key": key, "sender": sender, "event_id": id, "origin_server_ts": 1, "content": content })
}

/// Le salon, où Alice a un nom.
fn room_sync() -> Value {
    let me = user_id();
    json!({
        "next_batch": "s1",
        "rooms": { "join": { ROOM: {
            "state": { "events": [
                state("m.room.create", "", &me, "$creation", json!({ "creator": me, "room_version": "10" })),
                state("m.room.member", &me, &me, "$moi", json!({ "membership": "join", "displayname": "Moi" })),
                state("m.room.member", ALICE, ALICE, "$alice", json!({ "membership": "join", "displayname": "Alice Martin" })),
            ] },
            "timeline": { "events": [] },
        } } },
    })
}

/// La liste du compte, telle que la synchronisation l'apporte.
fn list_sync(batch: &str, list: &Value) -> Value {
    json!({ "next_batch": batch, "account_data": { "events": [{ "type": SAVED_EVENT, "content": list }] } })
}

/// La liste sur le serveur, rendue à la lecture (aucune : « introuvable »).
async fn server_list(server: &MatrixMockServer, list: Option<Value>) -> MockGuard {
    let response = match list {
        Some(list) => ResponseTemplate::new(200).set_body_json(list),
        None => ResponseTemplate::new(404).set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "absente" })),
    };
    Mock::given(method("GET")).and(path_regex(LIST_PATH)).respond_with(response).mount_as_scoped(server.server()).await
}

async fn accept_writes(server: &MatrixMockServer) {
    Mock::given(method("PUT"))
        .and(path_regex(LIST_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;
}

/// Les listes écrites sur le serveur, dans l'ordre.
async fn writes(server: &MatrixMockServer) -> Vec<Value> {
    server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|request| request.method.as_str() == "PUT" && request.url.path().ends_with(SAVED_EVENT))
        .map(|request| serde_json::from_slice(&request.body).unwrap())
        .collect()
}

/// Un message du salon, tel que le serveur le rend à qui le demande.
async fn room_event(server: &MatrixMockServer, event_id: &str, event: Value) {
    let mut event = event;
    event["event_id"] = json!(event_id);
    event["room_id"] = json!(ROOM);
    event["sender"] = json!(ALICE);
    event["origin_server_ts"] = json!(TS);
    Mock::given(method("GET"))
        .and(path_regex(format!(r"/rooms/[^/]+/event/(%24|\$){}$", &event_id[1..])))
        .respond_with(ResponseTemplate::new(200).set_body_json(event))
        .mount(server.server())
        .await;
}

fn text(body: &str) -> Value {
    json!({ "type": "m.room.message", "content": { "msgtype": "m.text", "body": body } })
}

/// Le serveur rapporte chaque liste écrite par la synchronisation, comme
/// Tchap : le moteur attend cet écho avant de rendre la main.
async fn with_echo<T>(bench: &Bench, server: &MatrixMockServer, op: impl Future<Output = T>) -> T {
    let echo = async {
        let mut echoed = writes(server).await.len();
        loop {
            let written = writes(server).await;
            if written.len() > echoed {
                echoed = written.len();
                sync(bench, server, list_sync(&format!("echo{echoed}"), written.last().unwrap())).await;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::select! {
        result = op => result,
        _ = echo => unreachable!(),
    }
}

fn saved(key: &str, body: &str) -> SavedMessage {
    SavedMessage {
        key: key.into(),
        room_id: ROOM.into(),
        thread_root: None,
        sender: ALICE.into(),
        sender_name: "Alice Martin".into(),
        sender_avatar: None,
        body: body.into(),
        ts: TS,
    }
}

fn reference(event_id: &str) -> Value {
    json!({ "room_id": ROOM, "event_id": event_id })
}

fn keys(list: &[SavedMessage]) -> Vec<&str> {
    list.iter().map(|message| message.key.as_str()).collect()
}

/// Les détails gardés sur l'appareil.
async fn details(bench: &Bench) -> Vec<SavedMessage> {
    bench.service.saved_store().await.unwrap().read().await.unwrap()
}

/// La dernière liste envoyée à l'interface, dès que `ready` la juge à jour.
async fn sent_when(bench: &Bench, what: &str, ready: impl Fn(&[SavedMessage]) -> bool) -> Vec<SavedMessage> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let sent = bench.emitted(SAVED_CHANGED);
        if let Some(last) = sent.last() {
            let list: Vec<SavedMessage> = serde_json::from_value(last.clone()).unwrap();
            if ready(&list) {
                return list;
            }
        }
        assert!(Instant::now() < deadline, "{what} : {sent:#?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_de_l_appareil_rejoint_celle_du_compte_une_seule_fois() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, room_sync()).await;
    accept_writes(&server).await;
    room_event(&server, "$tel", text("Enregistré sur le téléphone")).await;
    // Avant #26, l'appareil gardait seul sa liste.
    bench.service.saved_store().await.unwrap().write(&[saved("$a", "Premier"), saved("$b", "Second")]).await.unwrap();

    // Le compte a déjà une liste, venue du téléphone, avec un champ d'une autre version.
    let phone = server_list(&server, Some(json!({ "messages": [reference("$tel")], "version": 2 }))).await;
    let list = with_echo(&bench, &server, bench.service.clone().saved_list()).await.unwrap();
    assert_eq!(
        writes(&server).await,
        [json!({ "messages": [reference("$tel"), reference("$a"), reference("$b")], "version": 2 })],
        "seulement les références, après celles du compte"
    );
    assert_eq!(keys(&list), ["$tel", "$a", "$b"]);
    // Le message du téléphone, relu dans son salon.
    assert_eq!(list[0], saved("$tel", "Enregistré sur le téléphone"));
    assert_eq!(keys(&details(&bench).await), ["$tel", "$a", "$b"], "ses détails restent sur l'appareil");
    drop(phone);

    // Le téléphone retire le second : il ne revient pas, la reprise est faite.
    let after = json!({ "messages": [reference("$tel"), reference("$a")], "version": 2 });
    let _phone = server_list(&server, Some(after.clone())).await;
    sync(&bench, &server, list_sync("s2", &after)).await;
    let list = bench.service.clone().saved_list().await.unwrap();
    assert_eq!(keys(&list), ["$tel", "$a"]);
    assert_eq!(writes(&server).await.len(), 1, "pas de nouvelle écriture");
    assert_eq!(keys(&details(&bench).await), ["$tel", "$a"], "les détails suivent la liste");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ajout_et_retrait_partent_de_la_liste_du_serveur() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, room_sync()).await;
    accept_writes(&server).await;
    room_event(&server, "$tel", text("Enregistré sur le téléphone")).await;
    // Appareil neuf, compte sans liste : rien à reprendre ni à écrire.
    let none = server_list(&server, None).await;
    assert!(bench.service.clone().saved_list().await.unwrap().is_empty());
    assert!(writes(&server).await.is_empty());
    drop(none);

    // Le téléphone en a enregistré un entre-temps : l'ajout le garde.
    let phone = server_list(&server, Some(json!({ "messages": [reference("$tel")] }))).await;
    let mut in_thread = saved("$a", "Réponse dans un fil");
    in_thread.thread_root = Some("$racine".into());
    let list = with_echo(&bench, &server, bench.service.clone().saved_add(in_thread.clone())).await.unwrap();
    let added = json!({ "messages": [
        { "room_id": ROOM, "event_id": "$a", "thread_root": "$racine" },
        reference("$tel"),
    ] });
    assert_eq!(writes(&server).await.last(), Some(&added), "en tête de liste, avec son fil");
    assert_eq!(list, [in_thread.clone(), saved("$tel", "Enregistré sur le téléphone")]);
    let stored = bench.service.saved_store().await.unwrap().stored_account_list().await.unwrap();
    assert_eq!(serde_json::to_value(stored).unwrap(), added, "rendu après l'écho : la copie locale est à jour");
    drop(phone);

    // Retrait, sur la liste du serveur.
    let _account = server_list(&server, Some(added)).await;
    let list = with_echo(&bench, &server, bench.service.clone().saved_remove("$tel".into())).await.unwrap();
    assert_eq!(
        writes(&server).await.last(),
        Some(&json!({ "messages": [{ "room_id": ROOM, "event_id": "$a", "thread_root": "$racine" }] }))
    );
    assert_eq!(list, [in_thread.clone()]);
    assert_eq!(details(&bench).await, [in_thread]);

    // Un message pas encore envoyé n'a pas de référence à partager.
    let error = bench.service.clone().saved_add(saved("local-1", "En cours d'envoi")).await.unwrap_err();
    assert!(error.to_string().contains("pas encore envoyé"), "{error}");
    assert_eq!(writes(&server).await.len(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_changement_venu_d_un_autre_appareil_arrive_a_l_interface() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, room_sync()).await;
    let _none = server_list(&server, None).await;
    assert!(bench.service.clone().saved_list().await.unwrap().is_empty());
    room_event(&server, "$tel", text("Enregistré sur le téléphone")).await;
    // Un message chiffré dont l'appareil n'a pas encore la clé.
    room_event(
        &server,
        "$chiffre",
        json!({ "type": "m.room.encrypted", "content": {
            "algorithm": "m.megolm.v1.aes-sha2",
            "ciphertext": "AwgAEnACgAkLmt6qF84IK++J7UDH2Za1YVchHyprqTqsg2yyOwAtHaZTwyNg37afzg8f3r9IsN9r4RNFg7MaZencUJe4qvELiDiopUjy5wYVDAtqdBzer5bWRD9ldxp1FLgbQvBcjkkywYjCsmsq6+hArLd9oAQZnGKn/qLsK+5uNX3PaWzDRC9wZPQvWYYPCTov3jCwXKTPsLKIiTrcCXDqMvnn8m+T3zF/I2zqxg158tnUwWWIw51UO",
            "device_id": "TELEPHONE",
            "sender_key": "uXUnFrRAf3T0iMfxNR7f6n28eyYo2kFVWPVkY0KZTzI",
            "session_id": "4kU5ly4F/AWvVrt2+7nG8fvT1cvDCUkUXvgwRkA4Ocs",
        } }),
    )
    .await;

    // Le téléphone enregistre deux messages.
    let phone = json!({ "messages": [reference("$tel"), reference("$chiffre")] });
    sync(&bench, &server, list_sync("s2", &phone)).await;
    let list = sent_when(&bench, "deux messages du téléphone", |list| list.len() == 2).await;
    assert_eq!(list[0], saved("$tel", "Enregistré sur le téléphone"));
    assert_eq!(list[1].key, "$chiffre");
    assert_eq!(list[1].sender_name, "Alice Martin");
    assert!(list[1].body.starts_with("Message chiffré"), "{}", list[1].body);
    assert_eq!(keys(&details(&bench).await), ["$tel"], "le message illisible sera relu plus tard");

    // Puis il les retire.
    sync(&bench, &server, list_sync("s3", &json!({ "messages": [] }))).await;
    sent_when(&bench, "liste vidée", <[SavedMessage]>::is_empty).await;
    assert!(details(&bench).await.is_empty());
}
