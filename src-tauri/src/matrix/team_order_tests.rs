//! Ordre des équipes (#1816) : celui d'Element, lu et écrit dans les données du
//! compte. Sur le banc d'essai de `session_tests` : faux serveur Matrix, faux
//! hôte, sans réseau.

use std::time::Duration;

use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path_regex},
    },
};
use serde_json::{Value, json};

use super::{
    session_tests::{mock_server, user_id},
    unread_tests::{open_session, rooms_when, state, sync},
};

/// Donnée du compte, par espace, telle qu'Element l'écrit.
const ORDER_EVENT: &str = "org.matrix.msc3230.space_order";

const A: &str = "!a:localhost";
const B: &str = "!b:localhost";
const C: &str = "!c:localhost";

fn order(value: &str) -> Value {
    json!({ "type": ORDER_EVENT, "content": { "order": value } })
}

/// Une équipe rejointe, avec ses données du compte.
fn team(name: &str, account_data: Vec<Value>) -> Value {
    let me = user_id();
    json!({
        "state": { "events": [
            state("m.room.create", "", &me, "$creation", json!({ "creator": me, "room_version": "10", "type": "m.space" })),
            state("m.room.member", &me, &me, "$arrivee", json!({ "membership": "join" })),
            state("m.room.name", "", &me, "$nom", json!({ "name": name })),
        ] },
        "timeline": { "events": [], "limited": false, "prev_batch": "p0" },
        "account_data": { "events": account_data },
    })
}

/// Ce que la synchronisation rapporte quand une équipe change de place.
fn moved(team: &str, value: &str, batch: &str) -> Value {
    json!({ "next_batch": batch, "rooms": { "join": { team: { "account_data": { "events": [order(value)] } } } } })
}

fn ids(rooms: &Value) -> Vec<&str> {
    rooms["teams"].as_array().unwrap().iter().filter_map(|team| team["id"].as_str()).collect()
}

/// Les chaînes envoyées au serveur : l'équipe, sa chaîne.
async fn written(server: &MatrixMockServer) -> Vec<(String, String)> {
    let requests = server.server().received_requests().await.unwrap_or_default();
    requests
        .iter()
        .filter(|request| request.url.path().ends_with(ORDER_EVENT))
        .map(|request| {
            let path = request.url.path().replace("%21", "!").replace("%3A", ":");
            let team = [A, B, C].into_iter().find(|id| path.contains(id)).unwrap();
            let content: Value = request.body_json().unwrap();
            (team.to_owned(), content["order"].as_str().unwrap().to_owned())
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn l_ordre_des_equipes_suit_le_compte_et_s_y_ecrit() {
    let server = mock_server().await;
    Mock::given(method("PUT"))
        .and(path_regex(format!("/account_data/{}$", ORDER_EVENT.replace('.', r"\."))))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;
    let bench = open_session(&server).await;
    let joined = json!({ A: team("Ateliers", vec![]), B: team("Bureau", vec![]), C: team("Cabinet", vec![]) });
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": joined } })).await;
    rooms_when(&bench, "les équipes sans ordre choisi", |rooms| ids(rooms) == [A, B, C]).await;

    // Changé sur un autre appareil, ou dans Tchap web : la liste suit.
    sync(&bench, &server, moved(C, "m", "s2")).await;
    rooms_when(&bench, "l'ordre choisi ailleurs", |rooms| ids(rooms) == [C, A, B]).await;
    assert!(written(&server).await.is_empty());

    // Changé ici : une seule chaîne part, et la liste suit la synchronisation.
    let service = bench.service.clone();
    let wanted = [C, B, A].map(str::to_owned).to_vec();
    let moving = tokio::spawn(async move { service.set_team_order(wanted).await });
    let sent = loop {
        let sent = written(&server).await;
        if !sent.is_empty() {
            break sent;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(sent[0].0, B);
    sync(&bench, &server, moved(B, &sent[0].1, "s3")).await;
    moving.await.unwrap().unwrap();
    rooms_when(&bench, "l'ordre choisi ici", |rooms| ids(rooms) == [C, B, A]).await;
    assert_eq!(written(&server).await.len(), 1);

    // Le même ordre, demandé de nouveau : rien ne part.
    bench.service.set_team_order([C, B, A].map(str::to_owned).to_vec()).await.unwrap();
    assert_eq!(written(&server).await.len(), 1);
}
