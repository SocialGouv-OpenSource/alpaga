//! Appel de groupe en cours dans un canal (#1160), côté moteur : le nombre de
//! participants de chaque salon dans la liste envoyée à l'interface, d'après
//! les événements d'état `m.call.member` que Tchap web pose et retire. Sur le
//! banc d'essai de `session_tests` : faux serveur Matrix, faux hôte, sans
//! réseau, sans vrai appel.

use crate::matrix::session_tests::mock_server;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use matrix_sdk::test_utils::mocks::MatrixMockServer;
use serde_json::{Value, json};

use super::{
    session_tests::{Bench, user_id},
    unread_tests::{OTHER, channel, message, open_session, room, rooms_when, state, sync},
};

const ROOM: &str = "!reunion:localhost";
const QUIET: &str = "!calme:localhost";
const HOUR: Duration = Duration::from_secs(3600);

/// La clé d'état d'un participant : un événement par appareil.
fn seat(user: &str, device: &str) -> String {
    format!("_{user}_{device}_m.call")
}

/// Un participant entré dans l'appel il y a `since`, pour quatre heures au
/// plus s'il ne le redit pas, comme le fait Element Call.
fn joins(user: &str, device: &str, since: Duration) -> Value {
    let entered = SystemTime::now().duration_since(UNIX_EPOCH).unwrap() - since;
    state(
        "org.matrix.msc3401.call.member",
        &seat(user, device),
        user,
        &format!("$entree-{device}"),
        json!({
            "application": "m.call", "call_id": "", "scope": "m.room", "device_id": device,
            "created_ts": u64::try_from(entered.as_millis()).unwrap(), "expires": 4 * 3_600_000,
            "focus_active": { "type": "livekit", "focus_selection": "oldest_membership" },
            "foci_preferred": [
                { "type": "livekit", "livekit_alias": ROOM, "livekit_service_url": "https://relais.exemple.fr" },
            ],
        }),
    )
}

/// Le même participant raccroche : son événement devient vide.
fn leaves(user: &str, device: &str) -> Value {
    state("org.matrix.msc3401.call.member", &seat(user, device), user, &format!("$sortie-{device}"), json!({}))
}

/// Une synchronisation qui n'apporte au canal que ces événements.
async fn call_events(bench: &Bench, server: &MatrixMockServer, batch: &str, events: Vec<Value>) {
    let body = json!({
        "next_batch": batch,
        "rooms": { "join": { ROOM: { "timeline": { "events": events, "limited": false, "prev_batch": batch } } } },
    });
    sync(bench, server, body).await;
}

/// La liste, dès que le canal y a `count` participants.
async fn with_participants(bench: &Bench, count: u64) -> Value {
    rooms_when(bench, &format!("{count} participants"), |rooms| {
        channel(rooms, ROOM).is_some_and(|room| room["callParticipants"] == json!(count))
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn appel_en_cours_apparait_change_et_disparait() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let quiet = || room(vec![message(OTHER, "$m1", 2, "Bonjour")], 0, vec![], vec![]);
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: quiet(), QUIET: quiet() } } })).await;
    with_participants(&bench, 0).await;

    // Quelqu'un lance l'appel : le canal le dit, sans rechargement ; l'autre n'a rien.
    call_events(&bench, &server, "s2", vec![joins(OTHER, "POSTE", Duration::ZERO)]).await;
    let rooms = with_participants(&bench, 1).await;
    assert_eq!(channel(&rooms, QUIET).unwrap()["callParticipants"], json!(0));

    // Une seconde personne entre, et la première rejoint aussi depuis son
    // téléphone : deux personnes, pas trois appareils.
    let me = user_id();
    let entered = vec![joins(&me, "MOI", Duration::ZERO), joins(OTHER, "TELEPHONE", Duration::ZERO)];
    call_events(&bench, &server, "s3", entered).await;
    with_participants(&bench, 2).await;

    // La première quitte ses deux appareils, puis la seconde : l'appel est fini.
    call_events(&bench, &server, "s4", vec![leaves(OTHER, "POSTE"), leaves(OTHER, "TELEPHONE")]).await;
    with_participants(&bench, 1).await;
    call_events(&bench, &server, "s5", vec![leaves(&me, "MOI")]).await;
    with_participants(&bench, 0).await;
}

/// Un appareil disparu sans raccrocher (coupure, app fermée de force) laisse
/// son événement : passé le délai qu'il porte, il ne compte plus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn participant_perime_ne_compte_pas() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let channel = room(vec![message(OTHER, "$m1", 2, "Bonjour")], 0, vec![], vec![]);
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: channel } } })).await;
    let me = user_id();
    call_events(&bench, &server, "s2", vec![joins(OTHER, "PERDU", 5 * HOUR), joins(&me, "MOI", HOUR)]).await;
    with_participants(&bench, 1).await;
}
