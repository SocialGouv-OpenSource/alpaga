//! Appels : une durée hors limites compte comme terminée. Chaque participant
//! d'un appel de groupe dit combien de temps il reste dans l'appel ; au-delà de
//! ce qu'une date peut dire, il ne compte pas, et le reste du salon arrive
//! comme d'habitude. Par la synchronisation glissante de l'app, puis à la
//! relance. Sur le banc d'essai de `session_tests`, sans réseau.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use matrix_sdk::{
    Client, Room, RoomInfo, StateChanges,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, MockServer, Request, ResponseTemplate,
            matchers::{method, path},
        },
    },
};
use serde_json::{Value, json};

use super::{
    rooms_tests::{channel, rooms_when, state},
    session_tests::{Bench, user_id},
};

pub(super) const ROOM: &str = "!reunion:localhost";
pub(super) const OTHER: &str = "@autre:localhost";
const THIRD: &str = "@tiers:localhost";
const HOUR: u64 = 3_600_000;
/// Le plus grand entier d'un événement Matrix.
const LONGEST: u64 = (1 << 53) - 1;

/// La copie de ruma-events est prise par le SDK et l'app. Si une montée de
/// version la laisse de côté, cargo ne fait qu'un avertissement :
/// `src-tauri/ruma-events/COPIE.md` dit quoi faire.
#[test]
fn copie_de_ruma_events_prise() {
    let lock = include_str!("../../Cargo.lock").replace("\r\n", "\n");
    let found: Vec<&str> =
        lock.split("[[package]]\n").filter(|package| package.starts_with("name = \"ruma-events\"\n")).collect();
    assert_eq!(found.len(), 1, "une seule version de ruma-events attendue : {found:?}");
    // Prise par git dans ce dépôt ; laissée de côté, sa source serait crates.io.
    // `outils/copies-ruma.sh` vérifie que ce commit porte bien le dossier d'ici.
    let source = "\nsource = \"git+https://github.com/SocialGouv-OpenSource/alpaga?rev=";
    assert!(found[0].contains(source), "la copie de ruma-events n'est plus prise : {}", found[0]);
}

fn now() -> u64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

/// Un participant entré à l'instant, pour `expires` millisecondes.
fn in_call(user: &str, expires: u64) -> Value {
    let content = json!({
        "application": "m.call", "call_id": "", "scope": "m.room", "device_id": "POSTE", "expires": expires,
        "focus_active": { "type": "livekit", "focus_selection": "oldest_membership" }, "foci_preferred": [],
    });
    let (key, id) = (format!("_{user}_POSTE_m.call"), format!("$appel-{}", &user[1..5]));
    state("org.matrix.msc3401.call.member", &key, user, &id, now(), content)
}

/// Le même, dans l'ancien format : tous les appareils d'une personne ensemble.
fn in_call_old_format(user: &str, expires: u64) -> Value {
    let content = json!({ "memberships": [{
        "application": "m.call", "call_id": "", "scope": "m.room", "device_id": "POSTE", "expires": expires,
        "membershipID": "0", "foci_active": [],
    }] });
    state("org.matrix.msc3401.call.member", user, user, "$appel-ancien", now(), content)
}

/// La position donnée avec le salon : l'app la rend quand elle l'a reçu.
const SENT: &str = "envoye";

/// Un serveur qui envoie le salon, avec ces états et ces messages en plus,
/// quand le drapeau rendu est levé, et jusqu'à ce que l'app dise l'avoir reçu,
/// comme Synapse : une demande abandonnée ne perd rien. Le texte « 1e999 » y devient un nombre, que `Value` ne sait pas porter.
pub(super) async fn server(states: Vec<Value>, timeline: Vec<Value>) -> (MatrixMockServer, Arc<AtomicBool>) {
    // Un serveur neuf. `MatrixMockServer::new` en reprend un d'un essai fini, que
    // l'app de cet essai interroge parfois encore : elle recevrait le salon à la
    // place de celle d'ici.
    let server = MatrixMockServer::from_server(MockServer::builder().start().await);
    server.mock_versions().ok().mount().await;
    let me = user_id();
    let mut required = vec![
        state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
        state("m.room.member", &me, &me, "$arrivee", 2, json!({ "membership": "join" })),
        state("m.room.name", "", OTHER, "$nom", 3, json!({ "name": "reunion" })),
    ];
    required.extend(states);
    let send = Arc::new(AtomicBool::new(true));
    let due = send.clone();
    Mock::given(method("POST"))
        .and(path("/_matrix/client/unstable/org.matrix.simplified_msc3575/sync"))
        .respond_with(move |request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
            let list = body["conn_id"] == "room-list";
            if list && request.url.query_pairs().any(|(name, value)| name == "pos" && value == SENT) {
                due.store(false, Ordering::SeqCst);
            }
            let (pos, lists, rooms) = if list && due.load(Ordering::SeqCst) {
                let room =
                    json!({ "initial": true, "membership": "join", "required_state": required, "timeline": timeline });
                (SENT, json!({ "all_rooms": { "count": 1 } }), json!({ ROOM: room }))
            } else {
                ("1", json!({}), json!({}))
            };
            let body = json!({ "pos": pos, "lists": lists, "rooms": rooms, "extensions": {} }).to_string();
            ResponseTemplate::new(200)
                .set_body_raw(body.replace("\"1e999\"", "1e999"), "application/json")
                .set_delay(Duration::from_millis(100))
        })
        .mount(server.server())
        .await;
    (server, send)
}

pub(super) async fn open(server: &MatrixMockServer) -> Bench {
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    bench
}

fn participants(room: &Room) -> Vec<String> {
    room.active_room_call_participants().iter().map(ToString::to_string).collect()
}

/// Le salon, dès que la liste envoyée à l'interface le porte.
pub(super) async fn listed(bench: &Bench, when: &str) -> (Client, Room) {
    rooms_when(bench, &format!("le salon dans la liste, {when}"), |rooms| channel(rooms, ROOM).is_some()).await;
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(ROOM.try_into().unwrap()).unwrap();
    (client, room)
}

/// Attend que l'app ait reçu et traité le salon : elle ne demande la suite
/// qu'après.
pub(super) async fn synced(server: &MatrixMockServer, send: &AtomicBool, when: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while send.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "salon pas reçu, {when}, après {} demandes", asked(server).await);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Le nombre de synchronisations demandées pour la liste des salons.
async fn asked(server: &MatrixMockServer) -> usize {
    let requests = server.server().received_requests().await.unwrap_or_default();
    let list = |request: &&Request| {
        serde_json::from_slice::<Value>(&request.body).is_ok_and(|body| body["conn_id"] == "room-list")
    };
    requests.iter().filter(list).count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_duree_hors_limites_compte_comme_terminee() {
    let me = user_id();
    let calls = vec![in_call(&me, HOUR), in_call(OTHER, LONGEST), in_call_old_format(THIRD, LONGEST)];
    let (server, send) = server(calls, vec![]).await;
    let mut bench = open(&server).await;
    synced(&server, &send, "à l'arrivée").await;
    let (client, room) = listed(&bench, "à l'arrivée").await;
    assert_eq!(participants(&room), [me.as_str()], "à l'arrivée");
    drop((room, client));

    // L'app relancée, et le serveur qui renvoie les mêmes événements.
    bench.close_app().await;
    send.store(true, Ordering::SeqCst);
    bench.reopen_app();
    bench.service.clone().restore().await;
    synced(&server, &send, "à la relance").await;
    let (_, room) = listed(&bench, "à la relance").await;
    assert_eq!(participants(&room), [me.as_str()], "à la relance");
}

/// La même durée, déjà dans la base au lancement : l'app s'ouvre, ne compte pas
/// ce participant, et garde le salon.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_duree_hors_limites_deja_enregistree() {
    let me = user_id();
    let (server, send) = server(vec![in_call(&me, HOUR), in_call(OTHER, 2 * HOUR)], vec![]).await;
    let mut bench = open(&server).await;
    synced(&server, &send, "à l'arrivée").await;
    let (client, room) = listed(&bench, "à l'arrivée").await;
    assert_eq!(participants(&room).len(), 2);

    let info = serde_json::to_string(&room.clone_info()).unwrap();
    let longer = info.replace(&format!("\"expires\":{}", 2 * HOUR), &format!("\"expires\":{LONGEST}"));
    assert_ne!(info, longer, "durée absente de la base : l'essai ne prouve rien");
    let mut changes = StateChanges::default();
    changes.add_room(serde_json::from_str::<RoomInfo>(&longer).unwrap());
    client.state_store().save_changes(&changes).await.unwrap();
    drop((room, client));

    bench.close_app().await;
    bench.reopen_app();
    bench.service.clone().restore().await;
    let (_, room) = listed(&bench, "à l'ouverture").await;
    let stored = serde_json::to_string(&room.clone_info()).unwrap();
    assert!(stored.contains(&LONGEST.to_string()), "la durée n'est pas relue de la base : l'essai ne prouve rien");
    assert_eq!(participants(&room), [me.as_str()], "à l'ouverture");

    // Un nouvel événement d'appel fait relire ceux d'avant.
    send.store(true, Ordering::SeqCst);
    synced(&server, &send, "à la réception suivante").await;
    assert_eq!(participants(&room).len(), 2, "après une synchronisation");
}
