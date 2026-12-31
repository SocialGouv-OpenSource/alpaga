use matrix_sdk::{
    ruma::room_id,
    test_utils::wiremock::{Mock, ResponseTemplate, matchers::path_regex},
};
use serde_json::{Value, json};

use super::*;
use crate::matrix::{
    appel::essais::{self as banc},
    rooms_tests::{open_session, state, sync},
    session_tests::{Bench, FauxServeur, mock_server, user_id as own_id},
};

const SALON: &str = "!salon:localhost";
const NEWCOMER: &str = "@nouveau:localhost";

/// L'adhésion de ce compte, telle que la liste des membres la porte.
fn member(user: &str) -> Value {
    let mut event =
        state("m.room.member", user, user, &format!("$adhesion-{user}"), 5, json!({ "membership": "join" }));
    event["room_id"] = SALON.into();
    event
}

fn presence(user: &str, room: &str, content: Value) -> Value {
    let key = format!("_{user}_APPAREIL_m.call");
    let mut event = state(CALL_MEMBER, &key, user, &format!("$presence-{user}"), 6, content);
    event["room_id"] = room.into();
    event
}

fn here(user: &str) -> Value {
    presence(user, SALON, json!({ "application": "m.call" }))
}

fn update(events: Vec<Value>) -> String {
    json!({ "api": "toWidget", "widgetId": "w", "requestId": "1", "action": "update_state", "data": { "state": events } })
        .to_string()
}

/// Le salon de l'appel, où le serveur dit ces membres quand on lui demande la liste.
async fn call_room(members: &[&str]) -> (FauxServeur, Bench, Arrivals) {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, banc::room(vec![])).await;
    let chunk: Vec<Value> = members.iter().map(|user| member(user)).collect();
    Mock::given(path_regex("/members$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": chunk })))
        .with_priority(1)
        .mount(server.server())
        .await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    (server, bench, Arrivals::new(room, "w".into()))
}

async fn reads(server: &FauxServeur) -> usize {
    let requests = server.server().received_requests().await.unwrap();
    requests.iter().filter(|request| request.url.path().ends_with("/members")).count()
}

/// Les adhésions remises : de quel compte, dans quel salon.
fn given(said: &[String]) -> Vec<(String, String)> {
    said.iter()
        .map(|said| {
            let said: Value = serde_json::from_str(said).unwrap();
            assert_eq!(said["requestId"], ARRIVAL_REQUEST);
            assert_eq!(said["action"], "update_state");
            let events = said["data"]["state"].as_array().unwrap();
            assert_eq!(events.len(), 1);
            assert_eq!(events[0]["type"], "m.room.member");
            let text = |field: &str| events[0][field].as_str().unwrap().to_owned();
            (text("state_key"), text("room_id"))
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_participant_inconnu_est_relu_et_son_adhesion_va_a_la_page() {
    let (server, _bench, mut arrivals) = call_room(&[NEWCOMER]).await;
    let before = reads(&server).await;
    let said = arrivals.follow(&update(vec![here(NEWCOMER)])).await;
    assert_eq!(given(&said), [(NEWCOMER.to_owned(), SALON.to_owned())]);
    assert_eq!(reads(&server).await, before + 1);
    // La base le sait aussi : ses clés seront jugées en le connaissant.
    assert!(arrivals.room.get_member_no_sync(&UserId::parse(NEWCOMER).unwrap()).await.unwrap().is_some());
    // Une présence rafraîchie ne coûte plus rien.
    assert_eq!(arrivals.follow(&update(vec![here(NEWCOMER)])).await, Vec::<String>::new());
    assert_eq!(reads(&server).await, before + 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_seule_relecture_par_compte_et_peu_en_tout() {
    let (server, _bench, mut arrivals) = call_room(&[]).await;
    let before = reads(&server).await;
    for _ in 0..2 {
        assert_eq!(arrivals.follow(&update(vec![here("@parti:localhost")])).await, Vec::<String>::new());
    }
    assert_eq!(reads(&server).await, before + 1);
    for number in 0..READS + 4 {
        arrivals.follow(&update(vec![here(&format!("@parti{number}:localhost"))])).await;
    }
    assert_eq!(reads(&server).await, before + READS);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rien_pour_ce_qui_n_est_pas_une_presence_tenue_dans_ce_salon() {
    let (server, _bench, mut arrivals) = call_room(&[NEWCOMER]).await;
    let before = reads(&server).await;
    let own = own_id();
    let quiet = [
        presence(NEWCOMER, "!ailleurs:localhost", json!({ "application": "m.call" })),
        presence(NEWCOMER, SALON, json!({})),
        presence(NEWCOMER, SALON, json!({ "leave_reason": "parti" })),
        here(own.as_str()),
    ];
    assert_eq!(arrivals.follow(&update(quiet.to_vec())).await, Vec::<String>::new());
    // Une demande de la page n'est pas une présence que le serveur donne.
    let asked = update(vec![here(NEWCOMER)]).replace("toWidget", "fromWidget");
    assert_eq!(arrivals.follow(&asked).await, Vec::<String>::new());
    assert_eq!(reads(&server).await, before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rien_pour_qui_la_page_sait_deja_membre() {
    let (server, _bench, mut arrivals) = call_room(&[NEWCOMER]).await;
    let before = reads(&server).await;
    let both = update(vec![here(NEWCOMER), member(NEWCOMER)]);
    assert_eq!(arrivals.follow(&both).await, Vec::<String>::new());
    assert_eq!(arrivals.follow(&update(vec![here(NEWCOMER)])).await, Vec::<String>::new());
    assert_eq!(reads(&server).await, before);
}

/// La base a appris un membre sans que la page en soit avertie : il est remis sans relecture.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_membre_deja_dans_la_base_va_a_la_page_sans_relecture() {
    let (server, bench, mut arrivals) = call_room(&[]).await;
    let joined = state("m.room.member", NEWCOMER, NEWCOMER, "$entre", 5, json!({ "membership": "join" }));
    let mut entry = banc::plain_room(vec![joined]);
    entry["next_batch"] = json!("s3");
    sync(&bench, &server, entry).await;
    let before = reads(&server).await;
    let said = arrivals.follow(&update(vec![here(NEWCOMER)])).await;
    assert_eq!(given(&said), [(NEWCOMER.to_owned(), SALON.to_owned())]);
    assert_eq!(reads(&server).await, before);
}
