//! Ce qui part au serveur pour chaque sorte de canal, comparé aux réglages du client officiel Tchap.

use matrix_sdk::ruma::{room_id, server_name};
use serde_json::{Value, json};

use super::*;

const TEAM: &str = "!equipe:exemple.fr";

fn new(access: &str, in_team: bool, external: bool) -> NewChannel {
    NewChannel {
        team_id: in_team.then(|| TEAM.to_owned()),
        name: "entraide".into(),
        topic: " Questions et réponses ".into(),
        access: access.into(),
        external,
    }
}

fn asked(input: &NewChannel) -> Request {
    let team = input.team_id.as_ref().map(|_| room_id!("!equipe:exemple.fr"));
    request(input, "entraide", team, server_name!("exemple.fr"), true).unwrap()
}

/// Le contenu d'un événement de l'état de départ ; `Null` s'il n'est pas demandé.
fn state(request: &Request, kind: &str) -> Value {
    let found: Vec<Value> = request
        .initial_state
        .iter()
        .map(|event| event.deserialize_as_unchecked::<Value>().unwrap())
        .filter(|event| event["type"] == kind)
        .collect();
    assert!(found.len() < 2, "{kind} demandé deux fois : {found:?}");
    found.first().map_or(Value::Null, |event| event["content"].clone())
}

fn federate(request: &Request) -> Value {
    request.creation_content.as_ref().unwrap().deserialize_as_unchecked::<Value>().unwrap()["m.federate"].clone()
}

/// Un forum (#1750) : public, dans l'annuaire, non chiffré, historique entier, fermé aux externes,
/// même si le formulaire les demandait.
#[test]
fn un_forum_a_les_reglages_de_tchap() {
    for in_team in [false, true] {
        for external in [false, true] {
            let request = asked(&new("forum", in_team, external));
            assert_eq!(request.visibility, Visibility::Public);
            assert_eq!(request.preset, Some(RoomPreset::PublicChat));
            assert_eq!(state(&request, "m.room.join_rules"), json!({ "join_rule": "public" }));
            assert_eq!(state(&request, "m.room.history_visibility"), json!({ "history_visibility": "shared" }));
            assert_eq!(state(&request, "m.room.encryption"), Value::Null);
            assert_eq!(state(&request, ACCESS_RULES_EVENT), json!({ "rule": "restricted" }));
            assert_eq!(federate(&request), json!(true));
            assert_eq!(request.topic.as_deref(), Some("Questions et réponses"));
            // Rangé dans l'équipe comme les autres canaux.
            assert_eq!(state(&request, "m.space.parent")["canonical"], if in_team { json!(true) } else { Value::Null });
        }
    }
}

/// Un canal reste chiffré et hors de l'annuaire, quel que soit son accès, même inconnu.
#[test]
fn un_canal_reste_chiffre_et_hors_de_l_annuaire() {
    for (access, in_team, join) in [
        (
            "team",
            true,
            json!({ "join_rule": "restricted", "allow": [{ "type": "m.room_membership", "room_id": TEAM }] }),
        ),
        ("team", false, json!({ "join_rule": "invite" })),
        ("invite", true, json!({ "join_rule": "invite" })),
        ("invite", false, json!({ "join_rule": "invite" })),
        ("Forum", true, json!({ "join_rule": "invite" })),
    ] {
        for external in [false, true] {
            let request = asked(&new(access, in_team, external));
            assert_eq!(request.visibility, Visibility::Private);
            assert_eq!(request.preset, Some(RoomPreset::PrivateChat));
            assert_eq!(state(&request, "m.room.join_rules"), join, "{access}, équipe : {in_team}");
            assert_eq!(state(&request, "m.room.history_visibility"), json!({ "history_visibility": "invited" }));
            assert_eq!(state(&request, "m.room.encryption")["algorithm"], "m.megolm.v1.aes-sha2");
            let rule = if external { "unrestricted" } else { "restricted" };
            assert_eq!(state(&request, ACCESS_RULES_EVENT), json!({ "rule": rule }));
            assert_eq!(federate(&request), json!(true));
        }
    }
}

/// Le client officiel garde les forums de ce serveur entre ses agents ; les canaux, non.
#[test]
fn un_forum_d_intradef_reste_sur_son_serveur() {
    let server = server_name!("agent.intradef.tchap.gouv.fr");
    let on = |access| request(&new(access, false, false), "entraide", None, server, true).unwrap();
    assert_eq!(federate(&on("forum")), json!(false));
    assert_eq!(federate(&on("invite")), json!(true));
}

/// Hors Tchap : pas de forum ; un canal s'y crée sans la règle d'accès de Tchap.
#[test]
fn hors_tchap_pas_de_forum() {
    let on = |access| request(&new(access, false, false), "entraide", None, server_name!("exemple.fr"), false);
    assert_eq!(on("forum").unwrap_err().to_string(), "Un forum ne se crée que sur Tchap.");
    assert_eq!(state(&on("invite").unwrap(), ACCESS_RULES_EVENT), Value::Null);
}
