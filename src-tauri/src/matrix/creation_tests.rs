//! Ce qui part au serveur pour chaque sorte de canal, comparé aux réglages du client officiel Tchap,
//! et ce que devient une création dont la réponse se perd (#1830).

use std::sync::{Arc, Mutex};

use matrix_sdk::{
    ruma::{api::client::session::get_login_types, room_id, server_name},
    test_utils::mocks::MatrixMockServer,
    test_utils::wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path, path_regex},
    },
};
use serde_json::{Value, json};

use super::*;
use crate::{
    matrix::{
        rooms_tests::{joined, open_session, state as event, sync},
        session_tests::{mock_server, user_id},
    },
    model::CreatedChannel,
};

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

/// L'équipe refuse de ranger le forum : il existe et il est public. Le moteur le rend donc, au lieu
/// d'une erreur qui inviterait à en créer un second.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_forum_que_l_equipe_refuse_est_rendu_quand_meme() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let team = joined(
        vec![
            event(
                "m.room.create",
                "",
                me.as_str(),
                "$creation",
                1,
                json!({ "creator": me, "room_version": "10", "type": "m.space" }),
            ),
            event("m.room.member", me.as_str(), me.as_str(), "$arrivee", 2, json!({ "membership": "join" })),
        ],
        vec![],
    );
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { TEAM: team } } })).await;
    for (filing, filed) in [(403, false), (200, true)] {
        let _refusal = answer_filing(&server, filing).await;
        let _creation = Mock::given(method("POST"))
            .and(path("/_matrix/client/v3/createRoom"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "room_id": "!forum:exemple.fr" })))
            .expect(1)
            .mount_as_scoped(server.server())
            .await;
        let created = bench.service.create_channel(new("forum", true, false)).await.unwrap();
        assert_eq!(created, CreatedChannel { id: "!forum:exemple.fr".into(), filed, already: false });
    }
}

/// La réponse de l'équipe quand on y range un canal.
async fn answer_filing(server: &MatrixMockServer, status: u16) -> impl Sized {
    let body = match status {
        200 => json!({ "event_id": "$range" }),
        _ => json!({ "errcode": "M_FORBIDDEN", "error": "refusé" }),
    };
    Mock::given(method("PUT"))
        .and(path_regex(r"/state/m\.space\.child/"))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .expect(1)
        .mount_as_scoped(server.server())
        .await
}

/// Le compte vu du serveur : ses canaux, avec leur état, et ce que le serveur répond.
#[derive(Clone, Default)]
struct Account(Arc<Mutex<Answers>>);

#[derive(Default)]
struct Answers {
    rooms: Vec<(String, Value)>,
    /// Le serveur ne dit plus quels sont les canaux du compte.
    silent: bool,
    /// Combien de fois la liste des canaux a été demandée.
    listed: usize,
    /// Le refus opposé à qui demande l'état d'un salon.
    state_refused: Option<u16>,
    /// Il se tait dès la prochaine création : le réseau coupe à ce moment-là.
    cut_by_creation: bool,
    /// Ce que répond chaque création, dans l'ordre : le code, et le canal créé s'il y en a un.
    creations: Vec<(u16, Option<(&'static str, Value)>)>,
    created: usize,
}

impl Account {
    fn set<T>(&self, change: impl FnOnce(&mut Answers) -> T) -> T {
        change(&mut self.0.lock().unwrap())
    }

    async fn mount(self, server: &MatrixMockServer) -> Self {
        let account = self.clone();
        Mock::given(method("GET"))
            .and(path("/_matrix/client/v3/joined_rooms"))
            .respond_with(move |_: &matrix_sdk::test_utils::wiremock::Request| {
                account.set(|now| {
                    now.listed += 1;
                    match now.silent {
                        true => ResponseTemplate::new(502),
                        false => ResponseTemplate::new(200).set_body_json(
                            json!({ "joined_rooms": now.rooms.iter().map(|r| &r.0).collect::<Vec<_>>() }),
                        ),
                    }
                })
            })
            .mount(server.server())
            .await;
        let account = self.clone();
        Mock::given(method("GET"))
            .and(path_regex(r"^/_matrix/client/v3/rooms/[^/]+/state$"))
            .respond_with(move |request: &matrix_sdk::test_utils::wiremock::Request| {
                let asked = request.url.path().replace("%3A", ":").replace("%21", "!");
                account.set(|now| {
                    if let Some(status) = now.state_refused {
                        return ResponseTemplate::new(status)
                            .set_body_json(json!({ "errcode": "M_UNKNOWN", "error": "refusé" }));
                    }
                    let (_, state) = now.rooms.iter().find(|(id, _)| asked.contains(id.as_str())).expect("canal connu");
                    ResponseTemplate::new(200).set_body_json(state)
                })
            })
            .mount(server.server())
            .await;
        self
    }

    /// À monter à part : d'autres essais ont leur propre réponse à la création.
    async fn mount_creations(&self, server: &MatrixMockServer) {
        let account = self.clone();
        Mock::given(method("POST"))
            .and(path("/_matrix/client/v3/createRoom"))
            .respond_with(move |_: &matrix_sdk::test_utils::wiremock::Request| {
                account.set(|now| {
                    now.created += 1;
                    now.silent |= now.cut_by_creation;
                    let (status, room) = now.creations.remove(0);
                    let id = room.as_ref().map(|room| room.0);
                    now.rooms.extend(room.map(|(id, state)| (id.to_owned(), state)));
                    ResponseTemplate::new(status).set_body_json(match status {
                        200 => json!({ "room_id": id }),
                        _ => json!({ "errcode": "M_FORBIDDEN", "error": "refusé" }),
                    })
                })
            })
            .mount(server.server())
            .await;
    }
}

/// L'état d'un salon : qui l'a créé, son nom, et son type.
fn room(creator: &str, name: &str, kind: Value) -> Value {
    room_since(MilliSecondsSinceUnixEpoch::now().0.into(), creator, name, kind)
}

/// Le même, créé à cette heure-là.
fn room_since(created: u64, creator: &str, name: &str, kind: Value) -> Value {
    json!([
        event("m.room.create", "", creator, "$creation", created, json!({ "room_version": "11", "type": kind })),
        event("m.room.name", "", creator, "$nom", created, json!({ "name": name })),
    ])
}

/// La réponse à la création se perd, le serveur ne dit d'abord plus rien, puis l'agent clique de
/// nouveau : le canal est retrouvé, et le serveur n'en a créé qu'un.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_second_essai_retrouve_le_canal_dont_la_reponse_s_est_perdue() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let account = Account::default().mount(&server).await;
    account.mount_creations(&server).await;
    let mine = room(me.as_str(), "entraide", Value::Null);
    account.set(|now| {
        // Du même nom et du même auteur, mais d'avant le premier clic. L'appareil ne connaît que le second.
        now.rooms.push(("!ancien:exemple.fr".into(), room_since(1, me.as_str(), "entraide", Value::Null)));
        now.rooms.push(("!connu:exemple.fr".into(), mine.clone()));
        now.creations.push((502, Some(("!nouveau:exemple.fr", mine))));
    });
    let known = joined(
        vec![event("m.room.member", me.as_str(), me.as_str(), "$moi", 1, json!({ "membership": "join" }))],
        vec![],
    );
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { "!connu:exemple.fr": known } } })).await;
    let create = || bench.service.create_channel(new("invite", false, false));

    account.set(|now| now.cut_by_creation = true);
    let error = format!("{:#}", create().await.unwrap_err());
    assert!(error.contains("a peut-être été créé"), "{error}");
    // Toujours pas de réponse : on ne sait pas, donc rien ne part.
    let error = format!("{:#}", create().await.unwrap_err());
    assert!(error.starts_with("Impossible de savoir si le canal a déjà été créé"), "{error}");
    account.set(|now| now.silent = false);

    let found = create().await.unwrap();
    assert_eq!(found, CreatedChannel { id: "!nouveau:exemple.fr".into(), filed: true, already: true });
    assert_eq!(account.set(|now| now.created), 1);
    // Retrouvé, il ne l'est plus une seconde fois : un canal du même nom se crée si on le demande.
    account.set(|now| now.cut_by_creation = false);
    account.set(|now| now.creations.push((200, Some(("!second:exemple.fr", json!([]))))));
    assert_eq!(create().await.unwrap().id, "!second:exemple.fr");
}

/// Le serveur répond encore juste après : le canal s'ouvre dès le premier essai.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_reponse_perdue_se_rattrape_tout_de_suite() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let account = Account::default().mount(&server).await;
    account.mount_creations(&server).await;
    let mine = room(user_id().as_str(), "entraide", Value::Null);
    account.set(|now| now.creations.push((504, Some(("!nouveau:exemple.fr", mine)))));
    let created = bench.service.create_channel(new("invite", false, false)).await.unwrap();
    assert_eq!(created, CreatedChannel { id: "!nouveau:exemple.fr".into(), filed: true, already: false });
}

/// « Trop de demandes » (429) sur l'état du canal ne dit pas qu'il n'est pas le bon : rien ne part,
/// et l'essai suivant le retrouve. Un salon quitté (403, 404), lui, n'est pas celui qu'on cherche.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_serveur_trop_sollicite_laisse_le_doute() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let account = Account::default().mount(&server).await;
    account.mount_creations(&server).await;
    let mine = room(user_id().as_str(), "entraide", Value::Null);
    let create = || bench.service.create_channel(new("invite", false, false));
    account.set(|now| {
        now.creations = vec![(502, Some(("!nouveau:exemple.fr", mine)))];
        now.state_refused = Some(429);
    });
    assert!(format!("{:#}", create().await.unwrap_err()).contains("a peut-être été créé"));
    let error = format!("{:#}", create().await.unwrap_err());
    assert!(error.starts_with("Impossible de savoir si le canal a déjà été créé"), "{error}");
    assert_eq!(account.set(|now| now.created), 1);
    account.set(|now| now.state_refused = None);
    assert_eq!(
        create().await.unwrap(),
        CreatedChannel { id: "!nouveau:exemple.fr".into(), filed: true, already: true }
    );

    for status in [403, 404] {
        account.set(|now| {
            now.creations =
                vec![(502, Some(("!quitte:exemple.fr", json!([])))), (200, Some(("!autre:exemple.fr", json!([]))))];
            now.state_refused = Some(status);
            now.rooms.clear();
        });
        create().await.unwrap_err();
        assert!(!create().await.unwrap().already, "{status}");
    }
}

/// Ce qui n'est pas le canal cherché ne passe pas pour lui, et un refus ne laisse aucun doute.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rien_de_cree_un_second_essai_cree_le_canal() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let account = Account::default().mount(&server).await;
    account.mount_creations(&server).await;
    account.set(|now| {
        now.creations = vec![(502, None), (200, Some(("!nouveau:exemple.fr", json!([])))), (403, None), (200, None)];
    });
    let create = || bench.service.create_channel(new("invite", false, false));
    assert!(format!("{:#}", create().await.unwrap_err()).contains("a peut-être été créé"));
    account.set(|now| {
        now.rooms = vec![
            ("!autrui:exemple.fr".into(), room("@autre:exemple.fr", "entraide", Value::Null)),
            ("!autre-nom:exemple.fr".into(), room(me.as_str(), "projet", Value::Null)),
            ("!espace:exemple.fr".into(), room(me.as_str(), "entraide", json!("m.space"))),
        ];
    });
    let created = create().await.unwrap();
    assert_eq!(created, CreatedChannel { id: "!nouveau:exemple.fr".into(), filed: true, already: false });

    let error = format!("{:#}", create().await.unwrap_err());
    assert!(error.starts_with("le serveur a refusé la création du canal"), "{error}");
}

/// Le canal retrouvé n'a pas les réglages demandés au second clic : l'agent l'apprend, au lieu
/// d'ouvrir un canal qu'il croirait être un forum.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d_autres_reglages_au_second_essai_se_disent() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let account = Account::default().mount(&server).await;
    account.mount_creations(&server).await;
    account.set(|now| {
        now.creations = vec![(502, None), (200, Some(("!externes:exemple.fr", json!([]))))];
    });
    bench.service.create_channel(new("invite", false, false)).await.unwrap_err();
    let mine = room(user_id().as_str(), "entraide", Value::Null);
    account.set(|now| now.rooms.push(("!premier:exemple.fr".into(), mine)));
    let create = || bench.service.create_channel(new("invite", false, true));
    let error = format!("{:#}", create().await.unwrap_err());
    assert!(error.contains("avec les réglages d'alors"), "{error}");
    assert_eq!(account.set(|now| now.created), 1);
    assert_eq!(create().await.unwrap().id, "!externes:exemple.fr");
}

/// Une création sans essai en suspens ne demande rien de plus au serveur, qu'elle passe ou qu'elle
/// soit refusée : ni attente, ni nouvelle cause d'échec.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_premiere_creation_ne_demande_pas_la_liste_des_canaux() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let account = Account::default().mount(&server).await;
    account.mount_creations(&server).await;
    account.set(|now| {
        now.silent = true;
        now.creations = vec![(200, Some(("!nouveau:exemple.fr", json!([])))), (403, None), (429, None)];
    });
    let before = account.set(|now| now.listed);
    let create = || bench.service.create_channel(new("invite", false, false));
    assert_eq!(create().await.unwrap().id, "!nouveau:exemple.fr");
    create().await.unwrap_err();
    create().await.unwrap_err();
    assert_eq!(account.set(|now| now.listed), before);
}

/// Sans réseau, la demande ne part pas : aucun doute à lever, et le message le dit.
#[tokio::test]
async fn serveur_injoignable_rien_n_est_parti() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let client = Client::builder()
        .homeserver_url(format!("http://127.0.0.1:{port}"))
        .server_versions([matrix_sdk::ruma::api::MatrixVersion::V1_11])
        .build()
        .await
        .unwrap();
    let config = client.request_config().disable_retry();
    // Une demande qui se fait sans être connecté au compte.
    let error = client.send(get_login_types::v3::Request::new()).with_request_config(config).await.unwrap_err();
    let error = Error::from(error);
    assert!(unsent(&error), "{error:?}");
}
