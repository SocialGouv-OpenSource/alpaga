//! Essais de `matrix/appel.rs` : le service de jetons, les participants, le pilote
//! face à une page. Sur le banc d'essai du moteur : faux serveur Matrix, faux
//! service de jetons, sans réseau ni appel.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use matrix_sdk::{
    EncryptionState,
    ruma::{authentication::TokenType, device_id, room_id, server_name},
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, MockServer, ResponseTemplate,
            matchers::{body_json, body_partial_json, method, path, path_regex, query_param},
        },
    },
    widget::WidgetDriverHandle,
};
use serde_json::{Value, json};

use super::*;
/// Le faux serveur partagé, pour le banc de la page (`appel/banc.rs`) aussi.
pub(crate) use crate::matrix::session_tests::mock_server;
use crate::{
    matrix::{
        rooms_tests::{joined, open_session, state as event, sync},
        session_tests::{Bench, FauxServeur, user_id as own_id},
    },
    storage::StoredSession,
};

const PAGE: &str = "alpaga-appel://localhost/index.html";
pub(super) const ROOM: &str = "!salon:localhost";
pub(super) const OTHER: &str = "@autre:localhost";
/// L'appareil de la session du banc d'essai.
pub(super) const DEVICE: &str = "MYD3V1C31D";
const OPENID: &str = "JETON-OPENID-A-NE-PAS-ECRIRE";
const LIVEKIT: &str = "JETON-LIVEKIT-A-NE-PAS-ECRIRE";

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

/// La présence d'appel d'un participant, telle qu'un client Matrix d'aujourd'hui
/// l'écrit : il publie par le service qu'il déclare.
pub(super) fn presence(user: &str, device: &str, service: &str) -> Value {
    event(
        CALL_MEMBER,
        &format!("_{user}_{device}_m.call"),
        user,
        &format!("$appel-{device}"),
        now(),
        json!({
            "application": "m.call",
            "call_id": "",
            "scope": "m.room",
            "device_id": device,
            "expires": 14_400_000,
            "focus_active": { "type": "livekit", "focus_selection": "multi_sfu" },
            "foci_preferred": [{ "type": "livekit", "livekit_service_url": service, "livekit_alias": ROOM }],
        }),
    )
}

/// Un salon chiffré rejoint, avec ces présences d'appel.
pub(super) fn room(presences: Vec<Value>) -> Value {
    let algorithm = json!({ "algorithm": "m.megolm.v1.aes-sha2" });
    let encryption = event("m.room.encryption", "", OTHER, "$chiffrement", 5, algorithm);
    plain_room([vec![encryption], presences].concat())
}

/// Le même sans `m.room.encryption` : après une synchronisation classique, le SDK
/// ne sait pas s'il est chiffré.
pub(super) fn plain_room(presences: Vec<Value>) -> Value {
    let me = own_id();
    let mut events = vec![
        event("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
        event("m.room.member", OTHER, OTHER, "$autre", 2, json!({ "membership": "join" })),
        event("m.room.member", "@tiers:localhost", "@tiers:localhost", "$tiers", 3, json!({ "membership": "join" })),
        event("m.room.member", &me, &me, "$moi", 4, json!({ "membership": "join" })),
    ];
    events.extend(presences);
    json!({ "next_batch": "s1", "rooms": { "join": { ROOM: joined(events, vec![]) } } })
}

/// Le serveur Matrix donne un jeton OpenID ; `times` : combien de fois au plus.
async fn openid(server: &MatrixMockServer, times: u64) {
    Mock::given(method("POST"))
        .and(path_regex("^/_matrix/client/v3/user/.+/openid/request_token$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": OPENID,
            "token_type": "Bearer",
            "matrix_server_name": "localhost",
            "expires_in": 3600,
        })))
        .expect(times)
        .mount(server.server())
        .await;
}

/// Un service de jetons qui répond ceci à `/sfu/get`.
async fn token_service(answer: ResponseTemplate) -> MockServer {
    let service = MockServer::builder().start().await;
    Mock::given(method("POST")).and(path("/sfu/get")).respond_with(answer).mount(&service).await;
    service
}

/// Les demandes de jeton reçues. Elles seules : les faux serveurs viennent
/// d'une réserve commune, où peut arriver la requête tardive d'un essai voisin.
async fn token_requests(service: &MockServer) -> Vec<matrix_sdk::test_utils::wiremock::Request> {
    let mut received = service.received_requests().await.unwrap();
    received.retain(|request| request.url.path() == "/sfu/get");
    received
}

fn good_answer() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "url": "wss://appels.exemple.fr", "jwt": LIVEKIT }))
}

fn asked(service: &str) -> TokenRequest {
    let token = OpenIdToken::new(
        OPENID.into(),
        TokenType::Bearer,
        server_name!("localhost").to_owned(),
        Duration::from_secs(3600),
    );
    TokenRequest::new(service, room_id!("!salon:localhost"), device_id!("APPAREIL"), &token).unwrap()
}

/// Sans appel en cours, rien ne part : ni demande de jeton OpenID au
/// serveur, ni demande au service de jetons. L'écran d'appel
/// ne se prépare pas non plus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_appel_en_cours_rien_ne_part() {
    let server = mock_server().await;
    openid(&server, 0).await;
    let bench = open_session(&server).await;
    sync(&bench, &server, room(vec![])).await;
    let service = token_service(good_answer()).await;

    let refused = bench.service.call_server(ROOM, &service.uri()).await.unwrap_err();
    assert_eq!(refused.to_string(), NO_CALL);
    let refused = bench.service.call_token_service(ROOM).await.unwrap_err();
    assert_eq!(refused.to_string(), NO_CALL);
    assert_eq!(bench.service.call_page(ROOM, PAGE).await.err().unwrap().to_string(), NO_CALL);
    assert_eq!(token_requests(&service).await.len(), 0);
}

/// Le service de jetons est celui que le serveur du compte annonce ; un serveur qui
/// n'en annonce aucun n'est pas une panne, et « Rejoindre » le dit autrement.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_service_d_appel_est_celui_que_le_serveur_annonce() {
    for (announced, expected) in [
        (
            json!([{ "type": "livekit", "livekit_service_url": "https://jetons.exemple.fr" }]),
            Some("https://jetons.exemple.fr"),
        ),
        (json!([]), None),
    ] {
        let server = mock_server().await;
        server
            .mock_get_rtc_transports()
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "rtc_transports": announced })))
            .mount()
            .await;
        let bench = open_session(&server).await;
        let call = vec![presence(OTHER, "LEURAPPAREIL", "https://jetons.exemple.fr")];
        sync(&bench, &server, room(call)).await;
        assert_eq!(bench.service.call_token_service(ROOM).await.unwrap().as_deref(), expected);
    }
}

/// Rien ne se prépare pour ce salon : ni service d'appel, ni serveur vidéo, ni page.
async fn refused(bench: &Bench, service: &MockServer, why: &str) {
    assert_eq!(bench.service.call_token_service(ROOM).await.unwrap_err().to_string(), why);
    assert_eq!(bench.service.call_server(ROOM, &service.uri()).await.unwrap_err().to_string(), why);
    assert_eq!(bench.service.call_page(ROOM, PAGE).await.err().unwrap().to_string(), why);
}

/// Un appel est en cours dans un salon qui n'est pas chiffré, ou dont on ne sait
/// pas s'il l'est : rien ne part, et rien ne s'ouvre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_chiffrement_rien_ne_part_ni_ne_s_ouvre() {
    let server = mock_server().await;
    openid(&server, 0).await;
    let bench = open_session(&server).await;
    let service = token_service(good_answer()).await;
    sync(&bench, &server, plain_room(vec![presence(OTHER, "AUTRE", &service.uri())])).await;
    let room = bench.service.call_room(ROOM).await.unwrap();

    // Rien reçu sur le chiffrement : ce n'est pas « chiffré ».
    assert!(matches!(room.encryption_state(), EncryptionState::Unknown));
    refused(&bench, &service, ENCRYPTION_UNKNOWN).await;

    // Le serveur répond qu'il n'y en a pas.
    server.mock_room_state_encryption().plain().mount().await;
    room.latest_encryption_state().await.unwrap();
    assert!(matches!(room.encryption_state(), EncryptionState::NotEncrypted));
    refused(&bench, &service, NOT_ENCRYPTED).await;

    assert_eq!(token_requests(&service).await.len(), 0);
}

/// Un appel est en cours : rejoindre envoie une
/// seule demande au service de jetons, avec le jeton OpenID et sans le jeton
/// d'accès du compte ni en-tête d'autorisation. Du jeton LiveKit reçu, il ne
/// reste que l'adresse du serveur.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ce_qui_part_au_service_de_jetons() {
    let server = mock_server().await;
    openid(&server, 1).await;
    let bench = open_session(&server).await;
    let service = token_service(good_answer()).await;
    sync(&bench, &server, room(vec![presence(OTHER, "AUTRE", &service.uri())])).await;

    assert_eq!(bench.service.call_elsewhere(ROOM, &service.uri()).await.unwrap(), 0);
    assert_eq!(token_requests(&service).await.len(), 0, "compter les participants ne demande rien");

    assert_eq!(bench.service.call_server(ROOM, &service.uri()).await.unwrap(), "wss://appels.exemple.fr");
    let requests = token_requests(&service).await;
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.url.path(), "/sfu/get");
    for forbidden in ["authorization", "cookie", "proxy-authorization"] {
        assert!(!request.headers.contains_key(forbidden), "{forbidden}");
    }
    assert_eq!(request.headers["user-agent"], "matrix-rust-sdk");
    let client = bench.service.client().await.unwrap();
    let access_token = client.access_token().unwrap();
    let body = String::from_utf8(request.body.clone()).unwrap();
    assert!(!body.contains(&access_token), "le jeton d'accès du compte est parti");
    let headers = format!("{:?}", request.headers);
    assert!(!headers.contains(&access_token) && !request.url.as_str().contains(&access_token));
    let sent: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        sent,
        json!({
            "room": ROOM,
            "device_id": client.device_id().unwrap(),
            "openid_token": {
                "access_token": OPENID,
                "token_type": "Bearer",
                "matrix_server_name": "localhost",
                "expires_in": 3600,
            },
        })
    );
}

/// Un participant qui déclare un autre service d'appel que celui du compte
/// est compté, une fois, quel que soit le nombre de ses appareils ; pas
/// celui qui a un appareil sur le service du compte ; jamais soi-même.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_participants_d_un_autre_service_sont_comptes() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let ours = "https://jetons.exemple.fr";
    let presences = vec![
        presence(OTHER, "A1", "https://jetons.ailleurs.example"),
        presence(OTHER, "A2", "https://jetons.ailleurs.example/"),
        presence("@tiers:localhost", "T1", "https://jetons.ailleurs.example"),
        presence("@tiers:localhost", "T2", "https://jetons.exemple.fr/"),
        presence(&own_id(), "M1", "https://jetons.ailleurs.example"),
    ];
    sync(&bench, &server, room(presences)).await;
    assert_eq!(bench.service.call_elsewhere(ROOM, ours).await.unwrap(), 1);
    assert_eq!(bench.service.call_elsewhere(ROOM, "https://jetons.ailleurs.example").await.unwrap(), 0);
}

/// Un renvoi est un échec, et le jeton OpenID n'est pas redonné au serveur
/// indiqué : il ne reçoit aucune demande.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_renvoi_n_est_jamais_suivi() {
    let elsewhere = token_service(good_answer()).await;
    for status in [301, 302, 303, 307, 308] {
        let location = format!("{}/sfu/get", elsewhere.uri());
        let service = token_service(ResponseTemplate::new(status).insert_header("location", location.as_str())).await;
        let refused = ask_server(&token_client().unwrap(), asked(&service.uri())).await.unwrap_err();
        assert_eq!(refused.to_string(), "le service de jetons renvoie ailleurs", "{status}");
        assert_eq!(token_requests(&service).await.len(), 1);
    }
    assert_eq!(token_requests(&elsewhere).await.len(), 0, "le jeton OpenID a suivi un renvoi");
}

/// La réponse est bornée, et aucune erreur ne répète ce qui est parti ou
/// revenu : ni jeton, ni adresse.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_reponse_est_bornee_et_les_erreurs_ne_repetent_rien() {
    let http = token_client().unwrap();
    let long = json!({ "url": "wss://appels.exemple.fr", "jwt": "j".repeat(TOKEN_ANSWER_LIMIT) });
    let answers = [
        (ResponseTemplate::new(200).set_body_json(long), "réponse du service de jetons trop longue"),
        (
            ResponseTemplate::new(200).set_body_string(format!("pas du json {LIVEKIT}")),
            "réponse du service de jetons sans adresse de serveur",
        ),
        (
            ResponseTemplate::new(200).set_body_json(json!({ "jwt": LIVEKIT })),
            "réponse du service de jetons sans adresse de serveur",
        ),
        (
            ResponseTemplate::new(200).set_body_json(json!({ "url": 3, "jwt": LIVEKIT })),
            "réponse du service de jetons sans adresse de serveur",
        ),
        (ResponseTemplate::new(403).set_body_string(format!("{OPENID} {LIVEKIT}")), "le service de jetons répond 403"),
        (ResponseTemplate::new(500).set_body_string(LIVEKIT), "le service de jetons répond 500"),
    ];
    for (answer, expected) in answers {
        let service = token_service(answer).await;
        let refused = format!("{:#}", ask_server(&http, asked(&service.uri())).await.unwrap_err());
        assert_eq!(refused, expected);
    }
    // Un service qui coupe toute connexion : l'erreur ne dit ni l'adresse, ni le jeton.
    // Son port reste tenu jusqu'à la fin de l'essai : libéré, il pourrait être repris
    // par le faux service d'un essai voisin, qui recevrait alors cette demande.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gone = format!("http://{}", listener.local_addr().unwrap());
    let cutting = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            drop(stream);
        }
    });
    let refused = format!("{:#}", ask_server(&http, asked(&gone)).await.unwrap_err());
    assert!(refused.starts_with("service de jetons injoignable"), "{refused}");
    assert!(!refused.contains(OPENID) && !refused.contains("127.0.0.1") && !refused.contains("sfu/get"), "{refused}");
    cutting.abort();
    // Une réponse juste sous la borne passe.
    let fits = json!({ "url": "wss://appels.exemple.fr", "jwt": "j".repeat(TOKEN_ANSWER_LIMIT - 64) });
    let service = token_service(ResponseTemplate::new(200).set_body_json(fits)).await;
    assert_eq!(ask_server(&http, asked(&service.uri())).await.unwrap(), "wss://appels.exemple.fr");
}

/// Le client de cette demande a les réglages de celui du chat (nom, proxys,
/// en-têtes par défaut), sauf deux : il ne suit aucun renvoi, et son délai
/// est plus court.
#[test]
fn le_client_des_jetons_ressemble_a_celui_du_chat() {
    let ours = format!("{:?}", token_client().unwrap());
    let chat = format!("{:?}", crate::matrix::http::client().unwrap());
    assert!(ours.contains("redirect_policy: \"Policy(None)\""), "{ours}");
    assert!(ours.contains("\"user-agent\": \"matrix-rust-sdk\""), "{ours}");
    assert!(!ours.contains("authorization") && !ours.contains("cookie"), "{ours}");
    let common = |text: &str| {
        let kept = text.split(", ").filter(|part| !part.contains("Timeout") && !part.contains("redirect_policy"));
        kept.collect::<Vec<_>>().join(", ")
    };
    assert_eq!(common(&ours), common(&chat));
}

/// Ce qu'une présence d'appel déclare.
#[test]
fn ce_qu_une_presence_d_appel_declare() {
    let ours = "https://jetons.exemple.fr";
    let with = |service: &str| json!({ "foci_preferred": [{ "type": "livekit", "livekit_service_url": service }] });
    assert_eq!(declares(&with("https://jetons.exemple.fr"), ours), Declared::Ours);
    assert_eq!(declares(&with("https://jetons.exemple.fr/"), ours), Declared::Ours);
    assert_eq!(declares(&with("https://JETONS.exemple.fr:443"), ours), Declared::Ours);
    assert_eq!(declares(&with("https://jetons.ailleurs.example"), ours), Declared::Other);
    assert_eq!(declares(&with("http://jetons.exemple.fr"), ours), Declared::Other);
    assert_eq!(declares(&with("https://jetons.exemple.fr/autre"), ours), Declared::Other);
    assert_eq!(declares(&with("https://jetons.exemple.fr.ailleurs.example"), ours), Declared::Other);
    assert_eq!(declares(&with("pas une adresse"), ours), Declared::Other);
    // Ancienne forme, sous `memberships` : lue de même.
    let legacy = json!({ "memberships": [{ "foci_active": [{ "type": "livekit", "livekit_service_url": ours }] }] });
    assert_eq!(declares(&legacy, ours), Declared::Ours);
    // Rien de déclaré, présence retirée, autre transport : pas compté.
    for content in
        [json!({}), json!({ "foci_preferred": [] }), json!({ "foci_preferred": [{ "type": "autre" }] }), json!(null)]
    {
        assert_eq!(declares(&content, ours), Declared::Nothing, "{content}");
    }
}

/// La demande ne s'écrit nulle part : son type n'a pas de forme de débogage,
/// et son corps ne porte que le salon, l'appareil et le jeton OpenID.
#[test]
fn la_demande_ne_porte_que_le_necessaire() {
    let request = asked("https://jetons.exemple.fr/");
    assert_eq!(request.endpoint.as_str(), "https://jetons.exemple.fr/sfu/get");
    let body: Value = serde_json::from_str(&request.body).unwrap();
    let mut keys: Vec<&str> = body.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["device_id", "openid_token", "room"]);
}

// ------------------------------------------- le pilote, face à une page
//
// Le vrai pilote du SDK, avec nos droits. L'essai joue la page.

/// Une page qui parle au pilote comme la nôtre.
pub(crate) struct FakePage {
    handle: WidgetDriverHandle,
    pub(crate) widget_id: String,
    asked: u32,
    /// Tout ce que la page a reçu.
    received: String,
    /// La session dont elle dépend, gardée le temps de l'essai.
    _bench: Option<Bench>,
}

impl FakePage {
    /// La session de cette page, pour changer le salon en cours d'essai.
    pub(super) fn bench(&self) -> &Bench {
        self._bench.as_ref().expect("la page tient sa session")
    }

    pub(super) async fn next(&mut self) -> Value {
        let raw =
            tokio::time::timeout(Duration::from_secs(10), self.handle.recv()).await.expect("pilote muet").unwrap();
        self.received.push_str(&raw);
        serde_json::from_str(&raw).unwrap()
    }

    /// Répond à une demande du pilote.
    pub(crate) async fn reply(&mut self, action: &str, response: Value) {
        loop {
            let mut message = self.next().await;
            if message["api"] == "toWidget" && message["action"] == action {
                message["response"] = response;
                self.handle.send(message.to_string());
                return;
            }
        }
    }

    /// Demande quelque chose au pilote, et rend sa réponse.
    pub(crate) async fn ask(&mut self, action: &str, data: Value) -> Value {
        self.asked += 1;
        let id = format!("page-{}", self.asked);
        let asked = json!({
            "api": "fromWidget", "widgetId": self.widget_id, "requestId": id, "action": action, "data": data,
        });
        self.handle.send(asked.to_string());
        loop {
            let message = self.next().await;
            if message["requestId"] == id.as_str() && message.get("response").is_some() {
                return message["response"].clone();
            }
        }
    }
}

/// L'événement que le faux serveur dit avoir reçu.
pub(crate) const SENT: &str = "$ecrit";

/// Un appel en cours, et une page reliée au pilote avec ces droits demandés. Le
/// serveur accepte tout ce qui part.
pub(crate) async fn page_in_call(wanted: &[&str]) -> (FauxServeur, FakePage) {
    let (server, mut page) = page_before_rights().await;
    page.reply("capabilities", json!({ "capabilities": wanted })).await;
    page.reply("notify_capabilities", json!({})).await;
    (server, page)
}

/// La même, avant qu'elle ait dit quels droits elle demande.
pub(crate) async fn page_before_rights() -> (FauxServeur, FakePage) {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    let page = page_on(&server, bench).await;
    (server, page)
}

/// Une page reliée au pilote sur cette session, avant qu'elle ait dit ses droits.
pub(super) async fn page_on(server: &MatrixMockServer, bench: Bench) -> FakePage {
    server.mock_room_state_encryption().plain().mount().await;
    sync(&bench, server, room(vec![presence(OTHER, "AUTRE", "https://jetons.exemple.fr")])).await;
    server.mock_get_members().ok(Vec::new()).mount().await;
    Mock::given(method("PUT"))
        .and(path_regex("^/_matrix/client/v3/rooms/.+/(send|state|redact)/.+$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "event_id": SENT })))
        .mount(server.server())
        .await;
    let prepared = bench.service.call_page(ROOM, PAGE).await.unwrap();
    tokio::spawn(prepared.driver.run(prepared.room, prepared.permissions));
    let mut page = FakePage {
        handle: prepared.handle,
        widget_id: prepared.widget_id,
        asked: 0,
        received: String::new(),
        _bench: None,
    };
    page.ask("content_loaded", json!({})).await;
    page._bench = Some(bench);
    page
}

/// La session du banc sur un appareil que son compte a signé, face à un faux serveur
/// qui garde les clés.
pub(super) async fn signed_session(server: &MatrixMockServer) -> Bench {
    server.mock_versions().ok().mount().await;
    server.mock_crypto_endpoints_preset().await;
    let me = UserId::parse(own_id()).unwrap();
    // Le faux serveur ne range les clés que d'un jeton qu'il a donné lui-même.
    let device = server.client_builder_for_crypto_end_to_end(&me, DEVICE.into()).build().await;
    let session = device.matrix_auth().session().unwrap();
    let bench = Bench::new();
    bench.set_stored(StoredSession {
        homeserver: server.uri(),
        session,
        passphrase: crate::storage::random_hex(32).unwrap(),
        store_id: "base".into(),
        other_server: false,
    });
    bench.add_store("base");
    bench.service.clone().restore().await;
    // La première synchronisation publie les clés de l'appareil.
    sync(&bench, server, json!({ "next_batch": "s0" })).await;
    let client = bench.service.client().await.unwrap();
    client.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    server
        .mock_sync()
        .ok_and_run(&client, |builder| {
            builder.add_change_device(&me);
        })
        .await;
    bench
}

/// Ce qu'il faut pour brancher la file de l'onglet sur le vrai pilote : une page qui a
/// ses droits d'envoyer sa présence et de programmer son départ. La session vit tant
/// que la garde, le dernier élément, est là.
pub(crate) async fn line_to_the_driver() -> (FauxServeur, WidgetDriverHandle, [String; 2], Room, Session) {
    let me = own_id();
    let own = format!("_{me}_{DEVICE}_m.call");
    let wanted = [
        &format!("org.matrix.msc2762.send.state_event:{CALL_MEMBER}#{own}"),
        "org.matrix.msc4157.send.delayed_event",
        "org.matrix.msc4157.update_delayed_event",
    ];
    let (server, page) = page_in_call(&wanted.iter().map(|w| &**w).collect::<Vec<_>>()).await;
    let bench = page._bench.unwrap();
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    (server, page.handle, [page.widget_id, own], room, Session(bench))
}

/// La session de la ligne : elle vit tant que celle-ci.
pub(crate) struct Session(Bench);

impl Session {
    /// Ce compte entre dans le salon, à la synchronisation que voici.
    pub(crate) async fn joins(&self, server: &MatrixMockServer, user: &str) {
        let content = json!({ "membership": "join" });
        let mut after = plain_room(vec![event("m.room.member", user, user, "$entre", 5, content)]);
        // Le SDK ignore une réponse au même jeton que la précédente.
        after["next_batch"] = json!("s-entre");
        sync(&self.0, server, after).await;
    }
}

/// Ce que le serveur répond désormais à qui lit les présences d'appel, au bout de
/// `after` : un autre participant ou sa présence vidée, et la nôtre si `ours`.
pub(crate) async fn call_says(server: &MatrixMockServer, others: bool, ours: bool, after: Duration) {
    let me = own_id().to_string();
    // Parti, l'autre reste dans le salon : sa présence est vidée, elle ne disparaît pas.
    let mut other = presence(OTHER, "AUTRE", "https://jetons.exemple.fr");
    if !others {
        other["content"] = json!({});
    }
    let mut events = vec![other];
    if ours {
        events.push(presence(&me, DEVICE, "https://jetons.exemple.fr"));
    }
    reads(server, events, after).await;
}

/// Ce que le serveur répond à la relecture qui suit une entrée : notre présence, sous
/// l'événement `event`.
pub(crate) async fn read_back_says(server: &MatrixMockServer, event: &str) {
    let mut ours = presence(&own_id(), DEVICE, "https://jetons.exemple.fr");
    ours["event_id"] = json!(event);
    let rooms = json!({ ROOM: { "required_state": [ours] } });
    Mock::given(method("POST"))
        .and(path("/_matrix/client/unstable/org.matrix.simplified_msc3575/sync"))
        .and(body_partial_json(json!({ "conn_id": CALL_BACK })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "pos": "1", "rooms": rooms })))
        .with_priority(1)
        .mount(server.server())
        .await;
}

/// La prochaine lecture ne montre aucun événement d'appel : une lecture ratée.
pub(crate) async fn call_says_nothing(server: &MatrixMockServer) {
    reads(server, Vec::new(), Duration::ZERO).await;
}

async fn reads(server: &MatrixMockServer, events: Vec<Value>, after: Duration) {
    let rooms = json!({ ROOM: { "required_state": events } });
    Mock::given(method("POST"))
        .and(path("/_matrix/client/unstable/org.matrix.simplified_msc3575/sync"))
        .and(body_partial_json(json!({ "conn_id": CALL_READ })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "pos": "1", "rooms": rooms })).set_delay(after))
        // Devant la réponse vide que le banc donne à la synchronisation de l'app.
        .with_priority(1)
        // Une lecture : la suivante peut répondre autre chose.
        .up_to_n_times(1)
        .mount(server.server())
        .await;
}

/// La connexion est coupée à chaque lecture des présences.
pub(crate) async fn call_cut(server: &MatrixMockServer) {
    Mock::given(method("POST"))
        .and(path("/_matrix/client/unstable/org.matrix.simplified_msc3575/sync"))
        .and(body_partial_json(json!({ "conn_id": CALL_READ })))
        .respond_with_err(|_: &matrix_sdk::test_utils::wiremock::Request| std::io::Error::other("coupure"))
        // Devant la réponse vide que le banc donne à la synchronisation de l'app.
        .with_priority(1)
        .mount(server.server())
        .await;
}

/// Le serveur se tait plus longtemps que tout essai.
pub(crate) const SILENT: Duration = Duration::from_secs(3600);

/// Finit alors que ce qu'il attend ne vient jamais : sa limite l'a coupé. Aucune durée n'est
/// mesurée, une machine lente ne fait donc pas échouer l'essai. La patience reste sous le délai
/// d'une requête (30 s, `http.rs`) : sans limite à lui, `ends` ne finirait qu'à ce délai.
pub(crate) async fn cut<T>(ends: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(20), ends).await.expect("rien ne l'a coupé")
}

/// La prochaine écriture d'état n'a sa réponse qu'au bout de `after`.
pub(crate) async fn slow_write(server: &MatrixMockServer, after: Duration) {
    Mock::given(method("PUT"))
        .and(path_regex("^/_matrix/client/v3/rooms/.+/state/.+$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "event_id": SENT })).set_delay(after))
        .with_priority(1)
        .up_to_n_times(1)
        .mount(server.server())
        .await;
}

/// Le serveur accepte le prochain départ programmé sous ce numéro, et tout ce qui
/// le change ensuite.
pub(crate) async fn delayed_departures(server: &MatrixMockServer, delay_id: &str) {
    Mock::given(method("PUT"))
        .and(path_regex("^/_matrix/client/v3/rooms/.+/state/.+$"))
        .and(query_param("org.matrix.msc4140.delay", "8000"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "delay_id": delay_id })))
        .with_priority(1)
        .mount(server.server())
        .await;
    Mock::given(method("POST"))
        .and(path_regex("^/_matrix/client/unstable/org.matrix.msc4140/delayed_events/.+$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(server.server())
        .await;
}

/// Les adresses des demandes qui changent un départ programmé.
pub(crate) async fn delayed_updates(server: &MatrixMockServer) -> Vec<String> {
    let requests = server.server().received_requests().await.unwrap();
    let paths = requests.iter().map(|request| request.url.path());
    paths.filter(|path| path.contains("delayed_events")).map(str::to_owned).collect()
}

/// Une session dont le serveur refuse le retrait de la présence : la clé à retirer,
/// et le service qui l'essaie. La session vit tant que la garde est là.
pub(crate) async fn leaving_refused() -> (FauxServeur, String, std::sync::Arc<MatrixService>, impl Sized) {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, room(vec![presence(OTHER, "AUTRE", "https://jetons.exemple.fr")])).await;
    Mock::given(method("PUT"))
        .and(path_regex("^/_matrix/client/v3/rooms/.+/state/.+$"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "non" })))
        .mount(server.server())
        .await;
    let [key, _] = own_device_keys(&UserId::parse(own_id()).unwrap(), device_id!("MYD3V1C31D"));
    (server, key, bench.service.clone(), bench)
}

/// Les écritures reçues par le serveur dont l'adresse contient ce morceau.
pub(crate) async fn written(server: &MatrixMockServer, part: &str) -> Vec<String> {
    let requests = server.server().received_requests().await.unwrap();
    let paths = requests.iter().filter(|request| request.method.as_str() == "PUT").map(|request| request.url.path());
    paths.filter(|path| path.contains(part)).map(str::to_owned).collect()
}

/// Ce qui est écrit dans le salon par cette page : rien que la présence d'appel du
/// compte. Ni message, ni réglage, ni sonnerie, ni présence d'un autre, même si la
/// page en demande le droit. Et rien de ce qu'elle reçoit, son adresse comprise,
/// ne porte le jeton d'accès du compte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_page_n_ecrit_que_la_presence_du_compte() {
    let server = mock_server().await;
    // Le salon n'est pas chiffré : sans nos droits, un message partirait vraiment.
    server.mock_room_state_encryption().plain().mount().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, plain_room(vec![presence(OTHER, "AUTRE", "https://jetons.exemple.fr")])).await;
    server.mock_get_members().ok(Vec::new()).mount().await;
    Mock::given(method("PUT"))
        .and(path_regex("^/_matrix/client/v3/rooms/.+/(send|state|redact)/.+$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "event_id": "$ecrit" })))
        .mount(server.server())
        .await;

    // Sans passer par `call_page`, qui refuse un salon en clair : on juge ici les seuls droits.
    let prepared = page::prepare(bench.service.call_room(ROOM).await.unwrap(), PAGE).unwrap();
    let url = prepared.url.to_string();
    // Ses réglages sont après le `#` : aucune demande ne les porte.
    assert!(url.starts_with(&format!("{PAGE}#?widgetId=")), "{url}");
    for setting in ["&salon=%21salon%3Alocalhost", "&appareil=MYD3V1C31D"] {
        assert!(url.contains(setting), "{setting}\u{a0}: {url}");
    }
    let driver = tokio::spawn(prepared.driver.run(prepared.room, prepared.permissions));
    let mut page = FakePage {
        handle: prepared.handle,
        widget_id: prepared.widget_id,
        asked: 0,
        received: String::new(),
        _bench: None,
    };

    let me = own_id();
    let own = format!("_{me}_{DEVICE}_m.call");
    page.ask("content_loaded", json!({})).await;
    let wanted = json!({ "capabilities": [
        "org.matrix.msc2762.send.event:m.room.message",
        "org.matrix.msc2762.send.event:org.matrix.msc4075.rtc.notification",
        "org.matrix.msc2762.send.state_event:m.room.name",
        format!("org.matrix.msc2762.send.state_event:{CALL_MEMBER}#{own}"),
        format!("org.matrix.msc2762.send.state_event:{CALL_MEMBER}#_{OTHER}_AUTRE_m.call"),
        "org.matrix.msc2762.receive.event:m.room.message",
        "org.matrix.msc2762.send.event:m.reaction",
        "org.matrix.msc2762.send.event:m.room.redaction",
        "org.matrix.msc4157.send.delayed_event",
    ] });
    page.reply("capabilities", wanted).await;
    page.reply("notify_capabilities", json!({})).await;

    let mut later = json!({ "type": "m.room.redaction", "content": { "redacts": "$message" } });
    later["delay"] = json!(8000);
    let refused = [
        json!({ "type": "m.room.message", "content": { "msgtype": "m.text", "body": "Bonjour" } }),
        // Ni réaction ni suppression : sous aucune forme, même « plus tard ».
        json!({ "type": "m.reaction", "content": { "m.relates_to": { "rel_type": "m.annotation", "event_id": "$x", "key": "🖐️" } } }),
        json!({ "type": "m.room.redaction", "content": { "redacts": "$message" } }),
        later,
        json!(["m.room.redaction", null, { "redacts": "$message" }, null]),
        json!({ "type": "org.matrix.msc4075.rtc.notification", "content": { "notification_type": "ring" } }),
        json!({ "type": "m.room.name", "state_key": "", "content": { "name": "Autre nom" } }),
        json!({ "type": CALL_MEMBER, "state_key": format!("_{OTHER}_AUTRE_m.call"), "content": {} }),
    ];
    for data in refused {
        let answer = page.ask("send_event", data.clone()).await;
        let why = answer["error"]["message"].as_str().unwrap_or_default();
        assert!(why.contains("Not allowed"), "{data}\u{a0}: {answer}");
    }
    let read = page.ask("org.matrix.msc2876.read_events", json!({ "type": "m.room.message", "limit": 10 })).await;
    assert!(read["error"]["message"].as_str().unwrap_or_default().contains("Not allowed to read"), "{read}");
    let entered = json!({ "type": CALL_MEMBER, "state_key": own, "content": { "application": "m.call" } });
    let answer = page.ask("send_event", entered).await;
    assert_eq!(answer["event_id"], "$ecrit", "{answer}");
    // Aucune commande de l'app ne passe par là.
    assert!(page.ask("send_message", json!({ "roomId": ROOM })).await.get("error").is_some());

    let written = written(&server, "/rooms/").await;
    assert_eq!(written.len(), 1, "{written:?}");
    assert!(written[0].contains(CALL_MEMBER), "{written:?}");

    let access_token = bench.service.client().await.unwrap().access_token().unwrap();
    assert!(!url.contains(&access_token) && !page.received.contains(&access_token));
    driver.abort();
}

/// Quitter à la place de la page : la présence de ce compte devient vide. Celle d'un
/// autre n'est pas touchée, rien ne part.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_moteur_quitte_l_appel_pour_ce_compte_seulement() {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, room(vec![presence(OTHER, "AUTRE", "https://jetons.exemple.fr")])).await;
    Mock::given(method("PUT"))
        .and(path_regex("^/_matrix/client/v3/rooms/.+/state/.+$"))
        .and(body_json(json!({})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "event_id": "$sorti" })))
        .expect(1)
        .mount(server.server())
        .await;
    assert!(bench.service.call_leave(ROOM, &format!("_{OTHER}_AUTRE_m.call")).await.is_err());
    bench.service.call_leave(ROOM, &format!("_{}_MOI_m.call", own_id())).await.unwrap();
}

/// Un salon où quelqu'un est en appel, selon la base locale.
pub(crate) async fn room_in_a_call() -> (FauxServeur, impl Sized, Room) {
    let server = mock_server().await;
    let bench = open_session(&server).await;
    sync(&bench, &server, room(vec![presence(OTHER, "AUTRE", "https://jetons.exemple.fr")])).await;
    let room = bench.service.client().await.unwrap().get_room(room_id!("!salon:localhost")).unwrap();
    (server, bench, room)
}

/// Les lectures de présences reçues par le faux serveur.
pub(crate) async fn call_reads(server: &MatrixMockServer) -> Vec<Value> {
    let requests = server.server().received_requests().await.unwrap();
    let bodies = requests.iter().filter_map(|request| serde_json::from_slice::<Value>(&request.body).ok());
    bodies.filter(|body| body["conn_id"] == CALL_READ).collect()
}

/// L'entrée se juge sur ce que le serveur dit à cet instant, pas sur la base locale :
/// elle montre encore quelqu'un alors que tout le monde est parti.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_serveur_dit_qui_est_dans_l_appel() {
    let (server, _bench, room) = room_in_a_call().await;
    let me = own_id().to_string();
    let mine = format!("_{me}_{DEVICE}_m.call");
    let gone = |user: &str, device: &str| {
        let mut left = presence(user, device, "https://jetons.exemple.fr");
        left["content"] = json!({});
        left
    };
    let reply = |rooms: Value| {
        let server = &server;
        async move {
            Mock::given(method("POST"))
                .and(path("/_matrix/client/unstable/org.matrix.simplified_msc3575/sync"))
                .and(body_partial_json(json!({ "conn_id": CALL_READ })))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "pos": "1", "rooms": rooms })))
                .up_to_n_times(1)
                // Devant la réponse vide que le banc donne à la synchronisation de l'app.
                .with_priority(1)
                .mount(server.server())
                .await;
        }
    };
    let answer = |events: Vec<Value>| reply(json!({ ROOM: { "required_state": events } }));

    // Seule notre présence reste : personne à rejoindre.
    answer(vec![gone(OTHER, "AUTRE"), presence(&me, DEVICE, "https://jetons.exemple.fr")]).await;
    let now = call_now(&room).await.unwrap();
    assert_eq!((now.others, now.ours), (false, [mine.clone()].into()));
    assert_eq!(now.seen, Seen { events: 2, empty: 1, ours: 1, ..Seen::default() });
    assert!(room.has_active_room_call(), "la base locale, elle, montre encore l'autre");

    // Un autre participant, ou un autre appareil du compte, fait un appel à rejoindre.
    for (user, device) in [(OTHER, "AUTRE"), (me.as_str(), "TELEPHONE")] {
        answer(vec![presence(user, device, "https://jetons.exemple.fr"), gone(&me, DEVICE)]).await;
        let now = call_now(&room).await.unwrap();
        assert_eq!((now.others, now.ours), (true, Default::default()), "{device}");
        assert_eq!(now.seen, Seen { events: 2, empty: 1, others: 1, ..Seen::default() }, "{device}");
    }

    // Une présence périmée ou illisible ne compte pas.
    let mut old = presence(OTHER, "AUTRE", "https://jetons.exemple.fr");
    old["origin_server_ts"] = json!(1000);
    let mut unreadable = presence(OTHER, "ENCORE", "https://jetons.exemple.fr");
    unreadable["content"] = json!({ "application": 3 });
    answer(vec![old, unreadable]).await;
    let seen = Seen { events: 2, unreadable: 1, expired: 1, ..Seen::default() };
    assert_eq!(call_now(&room).await.unwrap(), CallNow { seen, ..CallNow::default() });
    // Personne n'a jamais été en appel ; puis un serveur qui ne dit rien du salon.
    reply(json!({ ROOM: {} })).await;
    assert_eq!(call_now(&room).await.unwrap(), CallNow::default());
    reply(json!({})).await;
    assert!(call_now(&room).await.is_err());

    // La demande se limite aux présences d'appel de ce salon : ni liste d'autres salons,
    // ni extension (messages d'un appareil à l'autre), ni suite d'une synchronisation.
    let asked = call_reads(&server).await;
    assert_eq!(
        asked[0],
        json!({ "conn_id": CALL_READ, "room_subscriptions": { ROOM: {
            "required_state": [[CALL_MEMBER, "*"]], "timeline_limit": 0,
        } } })
    );
}
