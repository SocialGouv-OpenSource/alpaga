//! La liste des salons que le moteur envoie à l'interface (#112) : équipes et
//! leurs canaux, messages directs, invitations et sections personnelles, puis
//! sa mise à jour quand Tchap web change les réglages du compte ou les
//! étiquettes des salons. Sur le banc d'essai de `session_tests` : faux serveur
//! Matrix, faux hôte, sans réseau.

use crate::matrix::session_tests::mock_server;
use std::time::{Duration, Instant};

use matrix_sdk::{
    config::SyncSettings,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path, path_regex},
        },
    },
};
use serde_json::{Value, json};

use super::{
    AccessRule,
    session_tests::{Bench, PATIENCE, open_for, user_id},
    unread_tests,
};

/// L'équipe : un espace, et le canal qu'il contient.
const TEAM: &str = "!equipe:localhost";
const TEAM_CHANNEL: &str = "!canal-equipe:localhost";
/// Un canal public, hors de l'équipe.
const FORUM: &str = "!forum:localhost";
/// Un message direct avec l'autre membre.
const DIRECT: &str = "!direct:localhost";
/// Une invitation de l'autre membre.
const INVITED: &str = "!invitation:localhost";
/// Un salon quitté : il n'apparaît pas.
const LEFT: &str = "!quitte:localhost";
const OTHER: &str = "@autre:localhost";
/// Une section personnelle, au format d'Element.
const SECTION: &str = "element.io.section.0d6c3b1e-2f4a-4c8e-9b7d-5a1f3e2c4b6d";

/// Un événement d'état, tel que le serveur l'envoie à la synchronisation.
pub(super) fn state(kind: &str, key: &str, sender: &str, id: &str, ts: u64, content: Value) -> Value {
    json!({ "type": kind, "state_key": key, "sender": sender, "event_id": id, "origin_server_ts": ts, "content": content })
}

/// Un salon rejoint : son état et ses données propres, sans message.
pub(super) fn joined(state_events: Vec<Value>, account_data: Vec<Value>) -> Value {
    json!({
        "state": { "events": state_events },
        "timeline": { "events": [], "limited": false, "prev_batch": "p0" },
        "account_data": { "events": account_data },
    })
}

/// Étiquettes d'un salon (`m.tag`) : c'est là qu'Element range un salon dans
/// une section.
fn tags(tags: Value) -> Value {
    json!({ "type": "m.tag", "content": { "tags": tags } })
}

/// Réglages d'Element : une section personnelle, placée avant les canaux et
/// les messages directs, et un autre réglage d'Element.
fn web_settings(section_name: &str) -> Value {
    json!({
        "type": "im.vector.web.settings",
        "content": {
            "RoomList.CustomSectionData": {
                SECTION: { "tag": SECTION, "name": section_name, "spaceId": "home-space" },
            },
            "RoomList.OrderedCustomSections": [SECTION, "chats", "im.vector.fake.direct"],
            "autreReglage": true,
        },
    })
}

/// Première synchronisation : l'équipe et son canal, rangé dans la section,
/// un canal public, un message direct, une invitation et un salon quitté.
fn first_sync() -> Value {
    let me = user_id();
    let me = me.as_str();
    json!({
        "next_batch": "s1",
        "account_data": { "events": [
            { "type": "m.direct", "content": { OTHER: [DIRECT] } },
            web_settings("Projets"),
        ] },
        "rooms": {
            "join": {
                TEAM: joined(vec![
                    state("m.room.create", "", me, "$equipe-creation", 1, json!({ "creator": me, "room_version": "10", "type": "m.space" })),
                    state("m.room.member", me, me, "$equipe-arrivee", 2, json!({ "membership": "join" })),
                    state("m.room.name", "", me, "$equipe-nom", 3, json!({ "name": "Équipe d'essai" })),
                    state("m.space.child", TEAM_CHANNEL, me, "$equipe-enfant", 4, json!({ "via": ["localhost"] })),
                ], vec![]),
                TEAM_CHANNEL: joined(vec![
                    state("m.room.create", "", OTHER, "$canal-creation", 5, json!({ "creator": OTHER, "room_version": "10" })),
                    state("m.room.join_rules", "", OTHER, "$canal-regle", 6, json!({
                        "join_rule": "restricted",
                        "allow": [{ "type": "m.room_membership", "room_id": TEAM }],
                    })),
                    state("m.room.member", me, me, "$canal-arrivee", 7, json!({ "membership": "join" })),
                    state("m.room.name", "", OTHER, "$canal-nom", 8, json!({ "name": "canal-equipe" })),
                    state("im.vector.room.access_rules", "", OTHER, "$canal-acces", 9, json!({ "rule": "restricted" })),
                ], vec![tags(json!({ SECTION: {} }))]),
                FORUM: joined(vec![
                    state("m.room.create", "", OTHER, "$forum-creation", 9, json!({ "creator": OTHER, "room_version": "10" })),
                    state("m.room.join_rules", "", OTHER, "$forum-regle", 10, json!({ "join_rule": "public" })),
                    state("m.room.member", me, me, "$forum-arrivee", 11, json!({ "membership": "join" })),
                    state("m.room.name", "", OTHER, "$forum-nom", 12, json!({ "name": "forum" })),
                    state("im.vector.room.access_rules", "", OTHER, "$forum-acces", 13, json!({ "rule": "unrestricted" })),
                ], vec![]),
                DIRECT: joined(vec![
                    state("m.room.create", "", OTHER, "$direct-creation", 13, json!({ "creator": OTHER, "room_version": "10" })),
                    state("m.room.member", OTHER, OTHER, "$direct-autre", 14, json!({ "membership": "join", "displayname": "Autre Membre" })),
                    state("m.room.member", me, me, "$direct-arrivee", 15, json!({ "membership": "join" })),
                ], vec![]),
            },
            "invite": {
                INVITED: { "invite_state": { "events": [
                    { "type": "m.room.create", "state_key": "", "sender": OTHER, "content": { "creator": OTHER, "room_version": "10" } },
                    { "type": "m.room.name", "state_key": "", "sender": OTHER, "content": { "name": "Invitation" } },
                    { "type": "m.room.member", "state_key": me, "sender": OTHER, "content": { "membership": "invite" } },
                ] } },
            },
            "leave": {
                LEFT: {
                    "state": { "events": [
                        state("m.room.create", "", OTHER, "$quitte-creation", 16, json!({ "creator": OTHER, "room_version": "10" })),
                    ] },
                    "timeline": { "events": [
                        state("m.room.member", me, me, "$quitte-depart", 17, json!({ "membership": "leave" })),
                    ], "limited": false },
                },
            },
        },
    })
}

/// Ce que Tchap web change ensuite : la section est renommée, le canal
/// d'équipe en sort et le canal public y entre.
fn second_sync() -> Value {
    json!({
        "next_batch": "s2",
        "account_data": { "events": [web_settings("Projets renommés")] },
        "rooms": { "join": {
            TEAM_CHANNEL: { "account_data": { "events": [tags(json!({}))] } },
            FORUM: { "account_data": { "events": [tags(json!({ SECTION: {} }))] } },
        } },
    })
}

/// Une session ouverte sur le faux serveur, sans salon.
///
/// La synchronisation glissante de l'app y reçoit la réponse sans rien de
/// neuf du banc (`mock_server()`) : refusée, elle ferait vider le cache
/// d'événements au bout de 5 s (#1425).
pub(super) async fn open_session(server: &MatrixMockServer) -> Bench {
    server.mock_versions().ok().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    bench
}

/// Une synchronisation classique, plus simple à simuler que la synchronisation
/// glissante de l'app : la base locale est la même à l'arrivée, et c'est d'elle
/// que la liste des salons est tirée.
pub(super) async fn sync(bench: &Bench, server: &MatrixMockServer, body: Value) {
    let client = bench.service.client().await.unwrap();
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
}

/// La liste telle que l'interface la reçoit, dès que `ready` la juge à jour :
/// le moteur la recalcule un quart de seconde après les changements.
pub(super) async fn rooms_when(bench: &Bench, what: &str, ready: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let rooms = serde_json::to_value(bench.service.rooms_snapshot()).unwrap();
        if ready(&rooms) {
            return rooms;
        }
        assert!(Instant::now() < deadline, "{what} : {rooms:#}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Un canal de la liste, par son identifiant.
pub(super) fn channel<'a>(rooms: &'a Value, id: &str) -> Option<&'a Value> {
    rooms["channels"].as_array()?.iter().find(|room| room["id"] == id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn equipes_canaux_messages_directs_et_invitations() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, first_sync()).await;
    // Les équipes viennent du service des espaces, qui suit la liste des salons à
    // son rythme (#688) : on attend l'état final, équipe et rattachement compris,
    // pas seulement la présence des salons.
    let rooms = rooms_when(&bench, "salons et équipe attendus", |rooms| {
        [TEAM_CHANNEL, FORUM, DIRECT, INVITED].iter().all(|id| channel(rooms, id).is_some())
            && rooms["teams"].as_array().is_some_and(|teams| teams.len() == 1 && teams[0]["id"] == TEAM)
            && channel(rooms, TEAM_CHANNEL).is_some_and(|room| room["teamIds"] == json!([TEAM]))
            && channel(rooms, TEAM).is_none()
    })
    .await;

    // L'espace est une équipe, pas un canal ; le salon quitté n'apparaît pas.
    assert_eq!(rooms["teams"].as_array().map(Vec::len), Some(1), "{rooms:#}");
    assert_eq!(rooms["teams"][0]["id"], TEAM);
    assert_eq!(rooms["teams"][0]["name"], "Équipe d'essai");
    assert!(channel(&rooms, TEAM).is_none(), "{rooms:#}");
    assert!(channel(&rooms, LEFT).is_none(), "{rooms:#}");

    // Ouvert aux membres de l'équipe, et rattaché à elle.
    let team_channel = channel(&rooms, TEAM_CHANNEL).unwrap();
    assert_eq!(team_channel["kind"], "team");
    assert_eq!(team_channel["teamIds"], json!([TEAM]));
    assert_eq!(team_channel["name"], "canal-equipe");
    assert_eq!(team_channel["invited"], json!(false));

    let forum = channel(&rooms, FORUM).unwrap();
    assert_eq!(forum["kind"], "forum");
    assert_eq!(forum["teamIds"], json!([]));

    // Externes admis ou non : connu dès la liste, sans ouvrir le salon (#485).
    assert_eq!(forum["external"], json!(true), "{rooms:#}");
    assert_eq!(team_channel["external"], json!(false), "{rooms:#}");

    // Message direct : déclaré dans `m.direct`, avec l'autre personne.
    let direct = channel(&rooms, DIRECT).unwrap();
    assert_eq!(direct["kind"], "dm");
    assert_eq!(direct["peer"], OTHER);

    let invited = channel(&rooms, INVITED).unwrap();
    assert_eq!(invited["invited"], json!(true));
    assert_eq!(invited["name"], "Invitation");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sections_puis_changements_venus_de_tchap_web() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, first_sync()).await;

    // La section et l'ordre viennent des réglages du compte ; le canal d'équipe
    // y est rangé par son étiquette.
    let rooms = rooms_when(&bench, "canal d'équipe dans la section", |rooms| {
        channel(rooms, TEAM_CHANNEL).is_some_and(|room| room["section"] == SECTION)
    })
    .await;
    assert_eq!(rooms["sections"], json!([{ "id": SECTION, "name": "Projets", "spaceId": null }]));
    assert_eq!(rooms["sectionOrder"], json!([SECTION, "channels", "dms"]));
    assert_eq!(channel(&rooms, FORUM).unwrap()["section"], Value::Null);

    // Tchap web renomme la section et y range un autre canal : la liste suit,
    // sans attendre de message.
    sync(&bench, &server, second_sync()).await;
    let rooms = rooms_when(&bench, "section renommée et canal déplacé", |rooms| {
        rooms["sections"][0]["name"] == "Projets renommés"
            && channel(rooms, FORUM).is_some_and(|room| room["section"] == SECTION)
            && channel(rooms, TEAM_CHANNEL).is_some_and(|room| room["section"].is_null())
    })
    .await;
    assert_eq!(rooms["sectionOrder"], json!([SECTION, "channels", "dms"]));
}

/// Un message direct de l'autre membre, non lu.
fn direct_message() -> Value {
    json!({
        "next_batch": "s3",
        "rooms": { "join": { DIRECT: {
            "timeline": {
                "events": [{
                    "type": "m.room.message", "sender": OTHER, "event_id": "$direct-message",
                    "origin_server_ts": 20, "content": { "msgtype": "m.text", "body": "Bonjour" },
                }],
                "limited": false,
                "prev_batch": "p1",
            },
            "unread_notifications": { "notification_count": 1, "highlight_count": 0 },
        } } },
    })
}

/// La pastille de l'app passe par le fil principal, qui peut tarder (icône de
/// la barre des menus). La liste des salons ne l'attend pas, et la pastille
/// reçoit le dernier compte dès qu'elle répond (#253).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_n_attend_pas_la_pastille() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    bench.hold_badge(true);

    sync(&bench, &server, first_sync()).await;
    rooms_when(&bench, "salons listés, pastille bloquée", |rooms| channel(rooms, DIRECT).is_some()).await;
    sync(&bench, &server, direct_message()).await;
    rooms_when(&bench, "message direct non lu, pastille bloquée", |rooms| {
        channel(rooms, DIRECT).is_some_and(|room| room["unread"] == json!(true))
    })
    .await;
    assert_eq!(bench.badges(), vec![], "la pastille bloquée a répondu");

    // Le fil principal se libère : la pastille reçoit les derniers non-lus,
    // dont le message direct à compter.
    bench.hold_badge(false);
    let deadline = Instant::now() + Duration::from_secs(10);
    while bench.badges().last().map(|unread| (unread.mentions, unread.messages > 0)) != Some((1, true)) {
        assert!(Instant::now() < deadline, "pastille : {:?}", bench.badges());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Des noms sans caractère visible (#381) : un autre compte pourrait s'en servir
/// pour se cacher. La liste, l'en-tête et le titre de la fenêtre prennent alors
/// un libellé neutre : « Équipe sans nom », « Canal sans nom », « Conversation
/// sans nom » pour un groupe. Un message direct à deux prend le nom de l'autre
/// personne, tiré de son identifiant (#436).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn noms_sans_caractere_visible() {
    const GROUP: &str = "!groupe-sans-nom:localhost";
    const THIRD: &str = "@tiers:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let me = me.as_str();
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "account_data": { "events": [{ "type": "m.direct", "content": { OTHER: [DIRECT, GROUP], THIRD: [GROUP] } }] },
            "rooms": { "join": {
                TEAM: joined(vec![
                    state("m.room.create", "", me, "$e1", 1, json!({ "creator": me, "room_version": "10", "type": "m.space" })),
                    state("m.room.member", me, me, "$e2", 2, json!({ "membership": "join" })),
                    // Remplissage de hangeul et braille vide : des blancs dessinés.
                    state("m.room.name", "", me, "$e3", 3, json!({ "name": "\u{3164}\u{2800}" })),
                ], vec![]),
                FORUM: joined(vec![
                    state("m.room.create", "", OTHER, "$f1", 4, json!({ "creator": OTHER, "room_version": "10" })),
                    state("m.room.join_rules", "", OTHER, "$f2", 5, json!({ "join_rule": "public" })),
                    state("m.room.member", me, me, "$f3", 6, json!({ "membership": "join" })),
                    // Largeur nulle, joint de mots, marque d'ordre des octets.
                    state("m.room.name", "", OTHER, "$f4", 7, json!({ "name": "\u{200B}\u{2060}\u{FEFF}" })),
                ], vec![]),
                DIRECT: joined(vec![
                    state("m.room.create", "", OTHER, "$d1", 8, json!({ "creator": OTHER, "room_version": "10" })),
                    state("m.room.member", OTHER, OTHER, "$d2", 9, json!({ "membership": "join", "displayname": "\u{202E}\u{200B}" })),
                    state("m.room.member", me, me, "$d3", 10, json!({ "membership": "join" })),
                ], vec![]),
                // Conversation de groupe nommée de blancs : le libellé neutre reste.
                GROUP: joined(vec![
                    state("m.room.create", "", OTHER, "$g1", 11, json!({ "creator": OTHER, "room_version": "10" })),
                    state("m.room.member", OTHER, OTHER, "$g2", 12, json!({ "membership": "join" })),
                    state("m.room.member", THIRD, THIRD, "$g3", 13, json!({ "membership": "join" })),
                    state("m.room.member", me, me, "$g4", 14, json!({ "membership": "join" })),
                    state("m.room.name", "", OTHER, "$g5", 15, json!({ "name": "\u{200B}" })),
                ], vec![]),
            } },
        }),
    )
    .await;
    let rooms = rooms_when(&bench, "salons attendus", |rooms| {
        [FORUM, DIRECT, GROUP].iter().all(|id| channel(rooms, id).is_some())
            && rooms["teams"].as_array().is_some_and(|t| !t.is_empty())
    })
    .await;
    assert_eq!(rooms["teams"][0]["name"], "Équipe sans nom", "{rooms:#}");
    assert_eq!(channel(&rooms, FORUM).unwrap()["name"], "Canal sans nom");
    // « autre » : le nom tiré de l'identifiant de l'autre personne.
    assert_eq!(channel(&rooms, DIRECT).unwrap()["name"], "autre", "{rooms:#}");
    assert_eq!(channel(&rooms, GROUP).unwrap()["name"], "Conversation sans nom", "{rooms:#}");
}

/// Une ligne de mesure, écrite sur la vraie sortie standard : `cargo test`
/// ne capture que `println!`, et cache la sortie d'un essai réussi. Sur
/// GitHub, elle devient une annotation du lancement (`::notice::`), lisible
/// sur sa page et par l'API des annotations.
fn report(line: &str) {
    use std::io::Write;
    let prefix = if std::env::var_os("GITHUB_ACTIONS").is_some() { "::notice title=Mesure::" } else { "" };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{prefix}{line}");
    let _ = out.flush();
}

/// Nombre de salons des deux mesures : 500, ou `ALPAGA_SALONS` pour comparer
/// plusieurs tailles (`docs/mesures.md`).
fn salons() -> usize {
    std::env::var("ALPAGA_SALONS").ok().and_then(|n| n.parse().ok()).unwrap_or(500)
}

/// Mesure (#703, #702) : la liste d'un compte de 500 salons, calculée en
/// entier comme avant #702 à chaque message reçu, puis comme maintenant :
/// rien de changé, puis un seul salon changé. Le calcul partiel doit rendre
/// exactement la liste du calcul entier. Pas de plafond sur la durée : cet
/// essai mesure, il ne fait pas échouer la file. Sont exigées les égalités, et
/// qu'un salon changé ne coûte pas plus qu'un calcul entier ; le budget
/// viendra des chiffres des postes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn liste_de_500_salons_mesuree() {
    use super::room_rows::{Dirty, RowCache};

    let salons = salons();
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let me = me.as_str();
    let mut join = serde_json::Map::new();
    for i in 0..salons {
        let id = format!("!salon-{i}:localhost");
        let events = vec![
            state(
                "m.room.create",
                "",
                OTHER,
                &format!("$creation-{i}"),
                1,
                json!({ "creator": OTHER, "room_version": "10" }),
            ),
            state("m.room.member", me, me, &format!("$arrivee-{i}"), 2, json!({ "membership": "join" })),
            state("m.room.name", "", OTHER, &format!("$nom-{i}"), 3, json!({ "name": format!("salon {i}") })),
            state("im.vector.room.access_rules", "", OTHER, &format!("$acces-{i}"), 4, json!({ "rule": "restricted" })),
        ];
        join.insert(id, joined(events, vec![]));
    }
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": join } })).await;
    let json = |update: &crate::model::RoomsUpdate| serde_json::to_value(update).unwrap();

    // Le premier calcul lit la base ; les suivants, comme ceux de l'app en
    // cours de journée, trouvent les salons déjà chargés.
    let mut rows = RowCache::default();
    let (full, first) = bench.service.time_rooms_build(&mut rows, &Dirty::all()).await;
    assert_eq!(full.channels.len(), salons);
    let mut entire = Vec::new();
    for _ in 0..3 {
        entire.push(bench.service.time_rooms_build(&mut RowCache::default(), &Dirty::all()).await.1);
    }
    let entire = *entire.iter().max().unwrap();

    // Rien de changé : toutes les lignes sont reprises.
    let (same, unchanged) = bench.service.time_rooms_build(&mut rows, &Dirty::none()).await;
    assert_eq!(json(&same), json(&full));

    // Un salon renommé, comme à l'arrivée d'un message : lui seul est refait.
    sync(
        &bench,
        &server,
        json!({ "next_batch": "s2", "rooms": { "join": { "!salon-7:localhost": { "timeline": { "events": [
            state("m.room.name", "", OTHER, "$nom-7-bis", 5, json!({ "name": "salon sept" })),
        ], "limited": false } } } } }),
    )
    .await;
    let (partial, one) = bench.service.time_rooms_build(&mut rows, &Dirty::none()).await;
    let (expected, _) = bench.service.time_rooms_build(&mut RowCache::default(), &Dirty::all()).await;
    assert_eq!(json(&partial), json(&expected));
    assert!(channel(&json(&partial), "!salon-7:localhost").is_some_and(|c| c["name"] == "salon sept"));

    report(&format!(
        "#702 : liste de {salons} salons : premier calcul {} ms ; calcul entier (avant #702) {} ms ; \
         rien de changé {} ms ; un salon changé {} ms",
        first.as_millis(),
        entire.as_millis(),
        unchanged.as_millis(),
        one.as_millis()
    ));
    assert!(one <= entire, "un salon changé ({one:?}) plus long qu'un calcul entier ({entire:?})");
}

/// Le chemin d'une requête, sans les identifiants : « GET v3/rooms/{salon}/state/… ».
fn endpoint(path: &str) -> String {
    let path = path.strip_prefix("/_matrix/client/").unwrap_or(path);
    let id = |part: &str, sigil: &str, encoded: &str| part.starts_with(sigil) || part.starts_with(encoded);
    path.split('/')
        .map(|part| {
            if id(part, "!", "%21") {
                "{salon}"
            } else if id(part, "$", "%24") {
                "{événement}"
            } else if id(part, "@", "%40") {
                "{personne}"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Nombre de requêtes reçues par le faux serveur.
async fn requests_seen(server: &MatrixMockServer) -> usize {
    server.server().received_requests().await.map_or(0, |requests| requests.len())
}

/// Attend que le faux serveur ne reçoive plus rien pendant une demi-seconde
/// (20 s au plus) : les travaux d'une session fermée sont finis.
async fn server_quiet(server: &MatrixMockServer) {
    let mut last = usize::MAX;
    for _ in 0..40 {
        let seen = requests_seen(server).await;
        if seen == last {
            return;
        }
        last = seen;
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Mesure (#703) : la relance de l'app avec 500 salons dans la base locale.
/// Le temps jusqu'à la liste envoyée à l'interface, les tâches de fond
/// lancées, et ce que le moteur demande au serveur dans les premières
/// secondes. Les salons n'ont pas de règle d'accès en base, comme avec la
/// synchronisation glissante de l'app, qui ne la demande pas (#485). Pas de
/// plafond sur la durée : cet essai mesure, il ne fait pas échouer la file.
/// Seule une liste qui ne vient pas — l'attente, bornée à `PATIENCE` — le fait
/// échouer ; le budget viendra des chiffres des postes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relance_avec_500_salons_mesuree() {
    use std::collections::BTreeMap;

    let salons = salons();
    const FENETRE: Duration = Duration::from_secs(3);
    let server = mock_server().await;
    let mut bench = open_session(&server).await;
    let me = user_id();
    let me = me.as_str();
    let mut join = serde_json::Map::new();
    for i in 0..salons {
        let events = vec![
            state(
                "m.room.create",
                "",
                OTHER,
                &format!("$creation-{i}"),
                1,
                json!({ "creator": OTHER, "room_version": "10" }),
            ),
            state("m.room.member", me, me, &format!("$arrivee-{i}"), 2, json!({ "membership": "join" })),
            state("m.room.name", "", OTHER, &format!("$nom-{i}"), 3, json!({ "name": format!("salon {i}") })),
        ];
        join.insert(format!("!salon-{i}:localhost"), joined(events, vec![]));
    }
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": join } })).await;

    // L'app se ferme ; ce que la session avait lancé se termine.
    bench.close_app().await;
    server_quiet(&server).await;

    // Relance : la session reprend, sur la base remplie.
    bench.reopen_app();
    let asked_before = requests_seen(&server).await;
    let listed_before = bench.emitted("rooms").len();
    let start = Instant::now();
    bench.service.clone().restore().await;
    let reopened = start.elapsed();
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    let tasks = bench.service.session_tasks().await;
    bench
        .until_emitted(|| {
            let rooms = bench.emitted("rooms");
            let sizes: Vec<usize> =
                rooms[listed_before..].iter().map(|update| update["channels"].as_array().map_or(0, Vec::len)).collect();
            if sizes.contains(&salons) { Ok(()) } else { Err(format!("listes reçues : {sizes:?}")) }
        })
        .await;
    let listed = start.elapsed();

    // Ce que le moteur demande au serveur dans les premières secondes.
    tokio::time::sleep_until((start + FENETRE).into()).await;
    let requests = server.server().received_requests().await.unwrap_or_default();
    let mut asked: BTreeMap<String, usize> = BTreeMap::new();
    for request in requests.iter().skip(asked_before) {
        *asked.entry(format!("{} {}", request.method, endpoint(request.url.path()))).or_default() += 1;
    }
    let total: usize = asked.values().sum();
    let mut asked: Vec<(String, usize)> = asked.into_iter().collect();
    asked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let detail: Vec<String> = asked.iter().take(8).map(|(what, n)| format!("{n} × {what}")).collect();

    report(&format!(
        "#703 : relance avec {salons} salons en base : session rouverte en {} ms, {tasks} tâches de fond ; \
         liste envoyée à l'interface à {} ms ; {total} requêtes au serveur dans les {} premières secondes : {}",
        reopened.as_millis(),
        listed.as_millis(),
        FENETRE.as_secs(),
        detail.join(", ")
    ));
}

#[test]
fn le_chemin_d_une_requete_sans_identifiants() {
    assert_eq!(
        endpoint("/_matrix/client/v3/rooms/%21salon-1%3Alocalhost/state/im.vector.room.access_rules/"),
        "v3/rooms/{salon}/state/im.vector.room.access_rules/"
    );
    assert_eq!(endpoint("/_matrix/client/v3/profile/@moi:localhost"), "v3/profile/{personne}");
    assert_eq!(endpoint("/_matrix/client/versions"), "versions");
}

/// Règles d'accès (#734) : un salon arrivé après la première liste a sa règle
/// lue sans qu'on l'ouvre. Avant, seuls les salons de la première liste
/// étaient lus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_regle_d_acces_d_un_salon_arrive_apres_la_premiere_liste() {
    const FIRST: &str = "!premier:localhost";
    const LATER: &str = "!arrive-ensuite:localhost";
    let server = mock_server().await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/_matrix/client/v3/rooms/[^/]+/state/im\.vector\.room\.access_rules/?$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "rule": "unrestricted" })))
        .mount(server.server())
        .await;
    let bench = open_session(&server).await;
    let me = user_id();
    let me = me.as_str();
    let room = |tag: &str, rule: Option<&str>| {
        let mut events = vec![
            state(
                "m.room.create",
                "",
                OTHER,
                &format!("$creation-{tag}"),
                1,
                json!({ "creator": OTHER, "room_version": "10" }),
            ),
            state("m.room.member", me, me, &format!("$arrivee-{tag}"), 2, json!({ "membership": "join" })),
        ];
        if let Some(rule) = rule {
            events.push(state(
                "im.vector.room.access_rules",
                "",
                OTHER,
                &format!("$acces-{tag}"),
                3,
                json!({ "rule": rule }),
            ));
        }
        joined(events, vec![])
    };

    // La première liste : un salon dont la règle est déjà dans la base.
    sync(
        &bench,
        &server,
        json!({ "next_batch": "s1", "rooms": { "join": { FIRST: room("premier", Some("restricted")) } } }),
    )
    .await;
    rooms_when(&bench, "première liste", |rooms| channel(rooms, FIRST).is_some()).await;

    // Un salon arrive ensuite, sans règle dans la base : elle est lue sur le serveur.
    sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "join": { LATER: room("ensuite", None) } } })).await;
    bench
        .until_emitted(|| {
            let metas = bench.emitted("room-meta");
            if metas.iter().any(|meta| meta["roomId"] == LATER && meta["external"] == true) {
                Ok(())
            } else {
                Err(format!("règles reçues : {metas:?}"))
            }
        })
        .await;
}

/// Règles d'accès gardées (#733) : lue une fois sur le serveur, la règle d'un
/// salon est gardée dans la base locale, et s'affiche à la relance de l'app
/// sans nouvelle requête.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_regle_d_acces_lue_est_gardee_pour_la_relance() {
    const ROOM: &str = "!garde:localhost";
    const RULES: &str = "im.vector.room.access_rules";
    let server = mock_server().await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/_matrix/client/v3/rooms/[^/]+/state/im\.vector\.room\.access_rules/?$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "rule": "unrestricted" })))
        .mount(server.server())
        .await;
    let mut bench = open_session(&server).await;
    let me = user_id();
    let me = me.as_str();
    let events = vec![
        state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
        state("m.room.member", me, me, "$arrivee", 2, json!({ "membership": "join" })),
    ];
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: joined(events, vec![]) } } })).await;

    // Lue sur le serveur : l'interface en est prévenue. Au rythme des événements, avec la
    // patience des essais : une machine de CI chargée met parfois des secondes (#405).
    bench
        .until_emitted(|| {
            let metas = bench.emitted("room-meta");
            if metas.iter().any(|meta| meta["roomId"] == ROOM && meta["external"] == true) {
                Ok(())
            } else {
                Err(format!("règle jamais lue : {metas:?}"))
            }
        })
        .await;
    // Puis gardée dans la base, juste après.
    let deadline = Instant::now() + PATIENCE;
    while !bench.service.kept_access_rules().await.contains_key(ROOM) {
        assert!(Instant::now() < deadline, "règle lue mais jamais gardée dans la base");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // Relance : la règle s'affiche dans la liste, sans requête au serveur.
    bench.close_app().await;
    server_quiet(&server).await;
    bench.reopen_app();
    let asked_before = requests_seen(&server).await;
    let listed_before = bench.emitted("rooms").len();
    bench.service.clone().restore().await;
    bench
        .until_emitted(|| {
            let rooms = bench.emitted("rooms");
            let shown = rooms[listed_before..]
                .iter()
                .any(|update| channel(update, ROOM).is_some_and(|room| room["external"] == json!(true)));
            if shown {
                Ok(())
            } else {
                Err(format!("listes reçues après la relance : {}", rooms.len() - listed_before))
            }
        })
        .await;
    let requests = server.server().received_requests().await.unwrap_or_default();
    let asked = requests.iter().skip(asked_before).filter(|request| request.url.path().contains(RULES)).count();
    assert_eq!(asked, 0, "règle d'accès redemandée à la relance");
}

/// Salon sans règle d'accès (#735) : le serveur répond 404. Cette absence est
/// gardée, et le salon n'est plus redemandé à la relance : avant, il l'était à
/// chaque lancement. Une lecture refusée, elle, ne garde rien : elle est
/// refaite à la relance. La page 404 d'un pare-feu n'est pas une absence de
/// règle : elle ne se garde pas non plus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_salon_sans_regle_d_acces_n_est_pas_redemande_a_la_relance() {
    const ABSENT: &str = "!sans-regle:localhost";
    const REFUSED: &str = "!lecture-refusee:localhost";
    const FIREWALL: &str = "!page-pare-feu:localhost";
    let rules_of =
        |room: &str| format!(r"^/_matrix/client/v3/rooms/[^/]*{room}[^/]*/state/im\.vector\.room\.access_rules/?$");
    let server = mock_server().await;
    Mock::given(method("GET"))
        .and(path_regex(rules_of("sans-regle")))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "Event not found." })),
        )
        .mount(server.server())
        .await;
    Mock::given(method("GET"))
        .and(path_regex(rules_of("lecture-refusee")))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "Refusé." })))
        .mount(server.server())
        .await;
    Mock::given(method("GET"))
        .and(path_regex(rules_of("page-pare-feu")))
        .respond_with(ResponseTemplate::new(404).set_body_string("<html><body>Introuvable</body></html>"))
        .mount(server.server())
        .await;
    let mut bench = open_session(&server).await;
    let me = user_id();
    let me = me.as_str();
    let room = |tag: &str| {
        joined(
            vec![
                state(
                    "m.room.create",
                    "",
                    OTHER,
                    &format!("$creation-{tag}"),
                    1,
                    json!({ "creator": OTHER, "room_version": "10" }),
                ),
                state("m.room.member", me, me, &format!("$arrivee-{tag}"), 2, json!({ "membership": "join" })),
            ],
            vec![],
        )
    };
    sync(
        &bench,
        &server,
        json!({ "next_batch": "s1", "rooms": { "join": {
            ABSENT: room("absent"), REFUSED: room("refuse"), FIREWALL: room("pare-feu"),
        } } }),
    )
    .await;

    // Les deux salons sont lus ensemble, puis ce qui est su est gardé : l'absence, pas le refus.
    let deadline = Instant::now() + PATIENCE;
    let kept = loop {
        let kept = bench.service.kept_access_rules().await;
        if kept.contains_key(ABSENT) {
            break kept;
        }
        assert!(Instant::now() < deadline, "absence de règle jamais gardée : {kept:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert_eq!(kept.get(ABSENT), Some(&AccessRule::Absent), "{kept:?}");
    assert!(!kept.contains_key(REFUSED), "une lecture refusée ne se garde pas : {kept:?}");
    assert!(!kept.contains_key(FIREWALL), "la page d'un pare-feu n'est pas une absence de règle : {kept:?}");

    // Relance : le salon en échec est relu, celui sans règle n'est pas redemandé.
    bench.close_app().await;
    server_quiet(&server).await;
    bench.reopen_app();
    let asked_before = requests_seen(&server).await;
    bench.service.clone().restore().await;
    let asked_since = |needle: &'static str| {
        let server = &server;
        async move {
            let requests = server.server().received_requests().await.unwrap_or_default();
            requests
                .iter()
                .skip(asked_before)
                .filter(|request| request.url.path().contains("access_rules") && request.url.path().contains(needle))
                .count()
        }
    };
    let deadline = Instant::now() + PATIENCE;
    while asked_since("lecture-refusee").await == 0 {
        assert!(Instant::now() < deadline, "salon en échec jamais relu à la relance");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // Les salons à lire partent ensemble : le temps que l'autre serait parti aussi.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(asked_since("sans-regle").await, 0, "salon sans règle redemandé à la relance");
}

/// Salon resté sans réponse du serveur Matrix (#735) : ici la page d'un
/// pare-feu, une fois. Il est relu un peu plus tard, dans la même session, et
/// sa règle s'affiche alors.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_salon_sans_reponse_du_serveur_est_relu_plus_tard() {
    const ROOM: &str = "!relu:localhost";
    const RULES: &str = r"^/_matrix/client/v3/rooms/[^/]+/state/im\.vector\.room\.access_rules/?$";
    let server = mock_server().await;
    // La première lecture reçoit la page du pare-feu ; les suivantes, la règle. Un 404 :
    // le SDK ne le relance pas de lui-même, c'est bien la relecture du moteur qui est essayée.
    Mock::given(method("GET"))
        .and(path_regex(RULES))
        .respond_with(ResponseTemplate::new(404).set_body_string("<html><body>Introuvable</body></html>"))
        .up_to_n_times(1)
        .mount(server.server())
        .await;
    Mock::given(method("GET"))
        .and(path_regex(RULES))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "rule": "unrestricted" })))
        .mount(server.server())
        .await;
    let bench = open_session(&server).await;
    let me = user_id();
    let me = me.as_str();
    let events = vec![
        state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
        state("m.room.member", me, me, "$arrivee", 2, json!({ "membership": "join" })),
    ];
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: joined(events, vec![]) } } })).await;

    bench
        .until_emitted(|| {
            let metas = bench.emitted("room-meta");
            if metas.iter().any(|meta| meta["roomId"] == ROOM && meta["external"] == true) {
                Ok(())
            } else {
                Err(format!("règle jamais relue : {metas:?}"))
            }
        })
        .await;
    // Relue, elle est gardée comme les autres.
    let deadline = Instant::now() + PATIENCE;
    while bench.service.kept_access_rules().await.get(ROOM) != Some(&AccessRule::External) {
        assert!(Instant::now() < deadline, "règle relue mais jamais gardée");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// La tâche qui suit les canaux de la synthèse (#1033) ne demande que les
/// lignes des salons d'une réponse de synchronisation, jamais toute la liste
/// (#702) : ni pour une réponse vide, ni pour un message dans un salon. On
/// compte ses demandes, pas les lignes refaites : la tâche des fils en
/// demande aussi, salon par salon, au gré du cache d'événements.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_synchro_ne_fait_pas_recalculer_toute_la_liste() {
    use std::sync::atomic::Ordering;
    const SALONS: usize = 60;
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let me = me.as_str();
    let mut join = serde_json::Map::new();
    for i in 0..SALONS {
        let events = vec![
            state(
                "m.room.create",
                "",
                OTHER,
                &format!("$creation-{i}"),
                1,
                json!({ "creator": OTHER, "room_version": "10" }),
            ),
            state("m.room.member", me, me, &format!("$arrivee-{i}"), 2, json!({ "membership": "join" })),
            state("m.room.name", "", OTHER, &format!("$nom-{i}"), 3, json!({ "name": format!("salon {i}") })),
            state("im.vector.room.access_rules", "", OTHER, &format!("$acces-{i}"), 4, json!({ "rule": "restricted" })),
        ];
        join.insert(format!("!salon-{i}:localhost"), joined(events, vec![]));
    }
    sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": join } })).await;
    rooms_when(&bench, "liste complète", |rooms| rooms["channels"].as_array().is_some_and(|c| c.len() == SALONS)).await;
    server_quiet(&server).await;

    let before = bench.service.rooms_refresh.all_requests.load(Ordering::Relaxed);
    let marked_before = bench.service.rooms_refresh.digest_marks.load(Ordering::Relaxed);
    sync(&bench, &server, json!({ "next_batch": "vide" })).await;
    sync(
        &bench,
        &server,
        json!({ "next_batch": "m1", "rooms": { "join": { "!salon-9:localhost": {
            "timeline": { "events": [{ "type": "m.room.message", "sender": OTHER, "event_id": "$message",
                "origin_server_ts": 100, "content": { "msgtype": "m.text", "body": "Bonjour" } }], "limited": false },
            "unread_notifications": { "notification_count": 1, "highlight_count": 0 },
        } } } }),
    )
    .await;
    rooms_when(&bench, "message lu dans la liste", |rooms| {
        channel(rooms, "!salon-9:localhost").is_some_and(|c| c["unread"] == json!(true))
    })
    .await;
    let all = bench.service.rooms_refresh.all_requests.load(Ordering::Relaxed) - before;
    assert_eq!(all, 0, "recalculs de toute la liste pour une réponse vide puis un message dans 1 salon sur {SALONS}");
    let marked = bench.service.rooms_refresh.digest_marks.load(Ordering::Relaxed) - marked_before;
    assert_eq!(marked, 1, "salons demandés pour une réponse vide puis un message dans 1 salon sur {SALONS}");
}

/// Une invitation à une équipe (#1080) : transmise à part des canaux, avec son
/// nom et la personne qui invite, puis retirée une fois acceptée ou refusée.
/// Avant, elle était écartée avec les espaces, et ne s'affichait nulle part.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_invitation_a_une_equipe_est_transmise_puis_repondue() {
    const TEAM: &str = "!equipe-invitee:localhost";
    const UNNAMED: &str = "!equipe-sans-nom:localhost";
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let space = json!({ "creator": OTHER, "room_version": "10", "type": "m.space" });
    let invite = |name: &str, topic: &str| {
        json!({ "invite_state": { "events": [
            { "type": "m.room.create", "state_key": "", "sender": OTHER, "content": space },
            { "type": "m.room.name", "state_key": "", "sender": OTHER, "content": { "name": name } },
            { "type": "m.room.topic", "state_key": "", "sender": OTHER, "content": { "topic": topic } },
            { "type": "m.room.member", "state_key": OTHER, "sender": OTHER,
              "content": { "membership": "join", "displayname": "Alice Martin" } },
            { "type": "m.room.member", "state_key": me, "sender": OTHER, "content": { "membership": "invite" } },
        ] } })
    };
    sync(
        &bench,
        &server,
        json!({ "next_batch": "s1", "rooms": { "invite": {
            TEAM: invite("Équipe numérique", "Les projets"),
            UNNAMED: invite("\u{200B}", ""),
        } } }),
    )
    .await;
    let invites = |rooms: &Value| rooms["teamInvites"].as_array().cloned().unwrap_or_default();
    let rooms = rooms_when(&bench, "deux invitations à une équipe", |rooms| invites(rooms).len() == 2).await;
    let of = |id: &str| invites(&rooms).into_iter().find(|invite| invite["id"] == id).unwrap();
    assert_eq!(
        of(TEAM),
        json!({ "id": TEAM, "name": "Équipe numérique", "avatar": null, "topic": "Les projets", "inviter": "Alice Martin" })
    );
    assert_eq!(of(UNNAMED)["name"], "Équipe sans nom");
    // Ni un canal, ni une équipe tant qu'elle n'est pas acceptée.
    assert!(channel(&rooms, TEAM).is_none(), "{rooms:#}");
    assert_eq!(rooms["teams"], json!([]));

    // Tchap refuse : l'erreur parle d'une équipe.
    let refused = bench.service.join(TEAM.into(), vec![]).await.unwrap_err();
    assert_eq!(refused.to_string(), "impossible de rejoindre cette équipe");
    let refused = bench.service.leave(TEAM.into()).await.unwrap_err();
    assert_eq!(refused.to_string(), "impossible de refuser cette invitation");

    // Acceptée, elle passe parmi les équipes ; refusée, elle disparaît.
    sync(
        &bench,
        &server,
        json!({ "next_batch": "s2", "rooms": {
            "join": { TEAM: joined(vec![
                state("m.room.create", "", OTHER, "$e1", 1, space.clone()),
                state("m.room.name", "", OTHER, "$e2", 2, json!({ "name": "Équipe numérique" })),
                state("m.room.member", me.as_str(), me.as_str(), "$e3", 3, json!({ "membership": "join" })),
            ], vec![]) },
            "leave": { UNNAMED: { "state": { "events": [] }, "timeline": { "events": [
                state("m.room.member", me.as_str(), me.as_str(), "$e4", 4, json!({ "membership": "leave" })),
            ], "limited": false } } },
        } }),
    )
    .await;
    let rooms = rooms_when(&bench, "équipe rejointe, plus d'invitation", |rooms| {
        invites(rooms).is_empty() && rooms["teams"].as_array().is_some_and(|teams| !teams.is_empty())
    })
    .await;
    assert_eq!(rooms["teams"][0]["id"], TEAM);
}

/// Un forum fermé aux autres serveurs, comme ceux d'Intradef, se dit tel (#1830) :
/// c'est le salon qui le dit, pas le serveur de l'agent. Un canal sur invitation n'est
/// pas un forum, même fermé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_forum_dit_s_il_est_ferme_aux_autres_serveurs() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.service.clone().restore().await;
    let me = user_id();
    let salon = |rule: &str, create: Value| {
        joined(
            vec![
                state("m.room.create", "", OTHER, "$creation", 1, create),
                state("m.room.join_rules", "", OTHER, "$regle", 2, json!({ "join_rule": rule })),
                state("m.room.member", &me, &me, "$arrivee", 3, json!({ "membership": "join" })),
            ],
            vec![],
        )
    };
    let create = |federate: Option<bool>| {
        let mut create = json!({ "creator": OTHER, "room_version": "10" });
        if let Some(federate) = federate {
            create["m.federate"] = json!(federate);
        }
        create
    };
    let attendus = [
        ("!ferme:localhost", "public", Some(false), true),
        ("!ouvert:localhost", "public", Some(true), false),
        ("!sans-reglage:localhost", "public", None, false),
        ("!invite:localhost", "invite", Some(false), false),
    ];
    let join: serde_json::Map<String, Value> =
        attendus.iter().map(|(id, rule, federate, _)| ((*id).to_owned(), salon(rule, create(*federate)))).collect();
    unread_tests::sync(&bench, &server, json!({ "next_batch": "s1", "rooms": { "join": join } })).await;
    let rooms = unread_tests::rooms_when(&bench, "les quatre salons", |rooms| {
        attendus.iter().all(|(id, ..)| unread_tests::channel(rooms, id).is_some())
    })
    .await;
    for (id, _, _, ferme) in attendus {
        assert_eq!(unread_tests::channel(&rooms, id).unwrap()["ownServerOnly"], ferme, "{id}");
    }
}
