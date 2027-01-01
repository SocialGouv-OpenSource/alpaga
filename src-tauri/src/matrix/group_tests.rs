//! Écrire à plusieurs (#1777) : la conversation retrouvée par ses personnes, et rangée dans les
//! messages directs du compte. Sur le banc d'essai de `session_tests`, sans réseau.

use matrix_sdk::test_utils::wiremock::{
    Mock, ResponseTemplate,
    matchers::{method, path_regex},
};
use serde_json::json;

use super::{
    messages_tests::received,
    rooms_tests::{joined, open_session, state as event, sync},
    session_tests::{mock_server, user_id},
};

/// Écrire à plusieurs (#1777) : la conversation rouverte est celle qui a exactement ces personnes,
/// sans départ ni arrivée depuis. Une conversation à deux, ou avec une personne de plus, n'en est pas une.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_conversation_a_plusieurs_se_retrouve_par_ses_personnes() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let [ana, bea, cyr] = ["@ana:exemple.fr", "@bea:exemple.fr", "@cyr:exemple.fr"];
    let me = user_id();
    let with = |people: &[(&str, &str)]| {
        let member = |i: usize, id: &str, membership: &str| {
            event("m.room.member", id, me.as_str(), &format!("$membre{i}"), 1, json!({ "membership": membership }))
        };
        let mut members = vec![member(0, me.as_str(), "join")];
        members.extend(people.iter().enumerate().map(|(i, (id, membership))| member(i + 1, id, membership)));
        let mut room = joined(members, vec![]);
        let count = |kind: &str| people.iter().filter(|(_, membership)| *membership == kind).count();
        room["summary"] =
            json!({ "m.joined_member_count": 1 + count("join"), "m.invited_member_count": count("invite") });
        room
    };
    let direct = json!({
        ana: ["!deux:exemple.fr", "!trois:exemple.fr", "!quatre:exemple.fr", "!parti:exemple.fr"],
        bea: ["!trois:exemple.fr", "!quatre:exemple.fr"],
        cyr: ["!quatre:exemple.fr", "!parti:exemple.fr"],
    });
    let body = json!({
        "next_batch": "s1",
        "account_data": { "events": [{ "type": "m.direct", "content": direct }] },
        "rooms": { "join": {
            "!deux:exemple.fr": with(&[(ana, "join")]),
            "!trois:exemple.fr": with(&[(ana, "join"), (bea, "invite")]),
            "!quatre:exemple.fr": with(&[(ana, "join"), (bea, "join"), (cyr, "join")]),
            "!parti:exemple.fr": with(&[(ana, "join"), (cyr, "leave")]),
        } },
    });
    sync(&bench, &server, body).await;
    let found = async |people: &[&str]| {
        let ids = people.iter().map(|id| (*id).to_owned()).collect();
        bench.service.group_room(ids).await.unwrap()
    };
    assert_eq!(found(&[bea, ana]).await.as_deref(), Some("!trois:exemple.fr"));
    assert_eq!(found(&[ana, bea, cyr]).await.as_deref(), Some("!quatre:exemple.fr"));
    assert_eq!(found(&[bea, cyr]).await, None);
    assert_eq!(found(&[ana, cyr]).await, None, "une personne est partie");
    assert_eq!(found(&[ana]).await, None);
    assert_eq!(bench.service.direct_room(ana.into()).await.unwrap().as_deref(), Some("!deux:exemple.fr"));
}

/// Le canal se range avec toutes ses personnes, sans toucher aux conversations déjà rangées.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ranger_une_conversation_a_plusieurs_garde_les_autres() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let [ana, bea] = ["@ana:exemple.fr", "@bea:exemple.fr"];
    let stored = || path_regex(r"/account_data/m\.direct$");
    Mock::given(method("GET"))
        .and(stored())
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ ana: ["!deux:exemple.fr"] })))
        .mount(server.server())
        .await;
    Mock::given(method("PUT"))
        .and(stored())
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;
    bench.service.mark_group("!trois:exemple.fr".into(), vec![ana.into(), bea.into()]).await.unwrap();
    let sent = received(&server, "/account_data/m.direct", 1).await;
    assert_eq!(sent[0].1, json!({ ana: ["!deux:exemple.fr", "!trois:exemple.fr"], bea: ["!trois:exemple.fr"] }));
}
