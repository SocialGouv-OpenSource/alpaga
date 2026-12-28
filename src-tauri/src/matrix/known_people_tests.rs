//! Personnes connues (#1582) : les membres des canaux, lus dans la base locale.
//! Sur le banc d'essai de `session_tests` : faux serveur Matrix, faux hôte,
//! sans réseau.

use serde_json::{Value, json};

use super::{
    session_tests::{mock_server, user_id},
    unread_tests::{open_session, state, sync},
};

const FIRST: &str = "!premier:localhost";
const SECOND: &str = "!second:localhost";
const ELSEWHERE: &str = "!ailleurs:localhost";

fn member(user: &str, membership: &str, name: Option<&str>) -> Value {
    let mut content = json!({ "membership": membership });
    if let Some(name) = name {
        content["displayname"] = json!(name);
    }
    state("m.room.member", user, user, &format!("$membre-{membership}-{}", &user[1..]), content)
}

/// Un canal rejoint, avec ces membres en plus du compte.
fn room(members: Vec<Value>) -> Value {
    let me = user_id();
    let mut events = vec![
        state("m.room.create", "", &me, "$creation", json!({ "creator": me, "room_version": "10" })),
        member(&me, "join", Some("Moi")),
    ];
    events.extend(members);
    json!({
        "state": { "events": events },
        "timeline": { "events": [], "limited": false, "prev_batch": "p0" },
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_membres_connus_viennent_de_la_base_une_seule_fois() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let body = json!({
        "next_batch": "s1",
        "account_data": { "events": [
            { "type": "m.ignored_user_list", "content": { "ignored_users": { "@ignoree:localhost": {} } } },
        ] },
        "rooms": { "join": {
            FIRST: room(vec![
                member("@alice:localhost", "join", Some("Alice Exemple")),
                member("@ignoree:localhost", "join", Some("Personne Ignorée")),
                member("@sans-nom:localhost", "join", None),
                member("@partie:localhost", "leave", Some("Partie Exemple")),
                member("@invitee:localhost", "invite", Some("Invitée Exemple")),
            ]),
            SECOND: room(vec![
                member("@alice:localhost", "join", Some("Alice Exemple")),
                member("@bruno:localhost", "join", Some("Bruno Exemple")),
            ]),
            ELSEWHERE: room(vec![member("@chloe:localhost", "join", Some("Chloé Exemple"))]),
        } },
    });
    sync(&bench, &server, body).await;

    let rooms = [FIRST, SECOND, "!inconnu:localhost", "pas un salon"].map(str::to_owned).to_vec();
    let mut found = bench.service.known_people(rooms).await.unwrap();
    found.sort_by(|a, b| a.user_id.cmp(&b.user_id));
    let people: Vec<_> = found.iter().map(|p| (p.user_id.as_deref().unwrap(), p.name.as_str())).collect();
    // Ni le compte, ni la personne ignorée, ni celle partie, ni l'invitée, ni
    // les membres d'un canal qui n'est pas demandé ; Alice, une seule fois.
    assert_eq!(people.len(), 3, "{people:?}");
    assert_eq!(people[0], ("@alice:localhost", "Alice Exemple"));
    assert_eq!(people[1], ("@bruno:localhost", "Bruno Exemple"));
    assert_eq!(people[2].0, "@sans-nom:localhost");
    assert!(!people[2].1.is_empty());

    assert_eq!(bench.service.known_ignored().await.unwrap(), ["@ignoree:localhost"]);

    // Rien n'a été demandé au serveur : ni les membres, ni l'annuaire, ni la
    // liste des personnes ignorées.
    let asked: Vec<String> = server
        .server()
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .map(|request| request.url.path().to_owned())
        .filter(|path| {
            ["/members", "/joined_members", "/user_directory/", "/m.ignored_user_list"].iter().any(|p| path.contains(p))
        })
        .collect();
    assert!(asked.is_empty(), "{asked:?}");
}
