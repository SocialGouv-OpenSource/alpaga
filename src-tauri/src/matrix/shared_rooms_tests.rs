//! Canaux en commun (#1815) : d'abord d'après la base locale, puis, sur
//! demande, d'après le serveur. Sur le banc d'essai de `session_tests` : faux
//! serveur Matrix, faux hôte, sans réseau.

use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path_regex},
    },
};
use serde_json::{Value, json};

use super::{
    session_tests::{Bench, mock_server, user_id},
    unread_tests::{open_session, state, sync},
};

const ALICE: &str = "@alice:localhost";
const HERE: &str = "!ici:localhost";
const UNKNOWN: &str = "!inconnu:localhost";
const ABSENT: &str = "!absente:localhost";
const REFUSED: &str = "!refuse:localhost";

fn member(user: &str, membership: &str) -> Value {
    let id = format!("$membre-{membership}-{}", &user[1..]);
    state("m.room.member", user, user, &id, json!({ "membership": membership }))
}

fn room(members: Vec<Value>) -> Value {
    let me = user_id();
    let mut events = vec![
        state("m.room.create", "", &me, "$creation", json!({ "creator": me, "room_version": "10" })),
        member(&me, "join"),
    ];
    events.extend(members);
    json!({
        "state": { "events": events },
        "timeline": { "events": [], "limited": false, "prev_batch": "p0" },
    })
}

/// Les membres que le serveur donne pour le salon `name`, demandés `times` fois.
async fn members_of(server: &MatrixMockServer, name: &str, times: u64, answer: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path_regex(format!("{name}.*/members$")))
        .respond_with(answer)
        .expect(times)
        .mount(server.server())
        .await;
}

async fn shared(bench: &Bench, rooms: &[&str], ask: bool) -> (Vec<String>, Vec<String>) {
    let rooms = rooms.iter().map(|id| id.to_string()).collect();
    let found = bench.service.shared_rooms(ALICE.to_owned(), rooms, ask).await.unwrap();
    (found.room_ids, found.unsure)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_canaux_en_commun_se_lisent_sur_l_appareil_puis_sur_demande_au_serveur() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let body = json!({ "next_batch": "s1", "rooms": { "join": {
        HERE: room(vec![member(ALICE, "join")]),
        UNKNOWN: room(vec![]),
        ABSENT: room(vec![member(ALICE, "leave")]),
        REFUSED: room(vec![]),
    } } });
    sync(&bench, &server, body).await;
    let with_room = |mut event: Value, room: &str| {
        event["room_id"] = json!(room);
        event
    };
    let chunk = |membership: &str, room: &str| {
        let me = user_id();
        let events = [with_room(member(&me, "join"), room), with_room(member(ALICE, membership), room)];
        ResponseTemplate::new(200).set_body_json(json!({ "chunk": events }))
    };
    // Là où l'appareil sait déjà, rien ne se demande ; ailleurs, une fois.
    members_of(&server, "ici", 0, chunk("join", HERE)).await;
    members_of(&server, "inconnu", 1, chunk("join", UNKNOWN)).await;
    members_of(&server, "absente", 1, chunk("leave", ABSENT)).await;
    let refusal = json!({ "errcode": "M_FORBIDDEN", "error": "refusé" });
    members_of(&server, "refuse", 2, ResponseTemplate::new(403).set_body_json(refusal)).await;

    let rooms = [HERE, UNKNOWN, ABSENT, REFUSED, "!ailleurs:localhost", "pas un salon"];
    // Sans rien demander : les canaux dont les membres manquent sont incertains.
    let (found, unsure) = shared(&bench, &rooms, false).await;
    assert_eq!(found, [HERE]);
    assert_eq!(unsure, [UNKNOWN, ABSENT, REFUSED]);

    // En demandant : un canal de plus, un où elle n'est plus, un qui a refusé.
    let (found, unsure) = shared(&bench, &rooms, true).await;
    assert_eq!(found, [HERE, UNKNOWN]);
    assert_eq!(unsure, [REFUSED]);

    // Ce que le serveur a dit reste connu : seul le refus se redemande.
    let (found, unsure) = shared(&bench, &rooms, false).await;
    assert_eq!(found, [HERE, UNKNOWN]);
    assert_eq!(unsure, [REFUSED]);
    shared(&bench, &rooms, true).await;
}
