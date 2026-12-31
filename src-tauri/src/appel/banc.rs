//! Le banc de la page d'appel (#1161) : trois vrais clients du SDK, chiffrés, face à un faux
//! serveur Matrix, et une vraie page au bout de chacun. À lancer par
//! `outils/banc-appel/banc.mjs`, qui ouvre les pages dans un navigateur.
//!
//! Tout ce qui sépare la page du serveur est celui de l'app : le tri des messages
//! ([`route`]), la file des demandes et sa garde des entrées ([`to_driver`]), le passage à
//! la page avec le jugement de chaque clé ([`relay`]), les droits, le pilote et son
//! chiffrement.
//!
//! À côté des trois pages, des appareils sans page envoient des clés ([`Outsiders`]).

use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::TryRecvError,
    },
    time::Duration,
};

use matrix_sdk::{
    Client, Room,
    config::SyncSettings,
    ruma::{
        RoomId, device_id,
        events::{AnyToDeviceEventContent, ToDeviceEventType},
        serde::{Base64, Raw},
        to_device::DeviceIdOrAllDevices,
        user_id,
    },
    test_utils::wiremock::{
        Match, Mock, Request, ResponseTemplate,
        matchers::{method, path, path_regex},
    },
    widget::WidgetDriverHandle,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::{ARRIVAL_REQUEST, Desk, Fact, Next, OVER, Progress, Queued, Route, ecran, relay, route, to_driver};
use crate::matrix::appel::{appareils::Inbox, arrivants::Arrivals, essais::mock_server, page::prepare};

const ROOM: &str = "!salon:example.org";
const OPENID: &str = "essai-openid";
/// Quelqu'un déjà en appel, sans page : on rejoint un appel, on n'en lance pas.
const GHOST: &str = "@fantome:example.org";

/// Ce qui attend la prochaine synchronisation de chacun.
#[derive(Default)]
struct Waiting {
    states: BTreeMap<String, Vec<Value>>,
    to_device: BTreeMap<String, Vec<Value>>,
    /// Les présences du salon, par clé d'état.
    current: BTreeMap<String, Value>,
    /// Jusqu'à cette heure, les messages d'un appareil à l'autre attendent.
    held_until: u64,
    /// Les départs programmés : l'état qu'ils écriraient, le délai, et l'heure où il expire.
    delayed: BTreeMap<String, (Value, u64, u64)>,
    /// Ce qui est parti, sans contenu : pour le compte rendu.
    log: Vec<String>,
    count: u64,
}

impl Waiting {
    fn id(&mut self) -> String {
        self.count += 1;
        format!("$evenement{}", self.count)
    }

    /// Écrit les départs que personne n'a repoussés à temps, comme le vrai serveur.
    fn expire(&mut self, users: &[String]) {
        let late: Vec<String> =
            self.delayed.iter().filter(|(_, (.., due))| *due <= now()).map(|(id, _)| id.clone()).collect();
        for id in late {
            let (event, ..) = self.delayed.remove(&id).unwrap();
            self.log.push(format!("départ par expiration de {}", event["sender"].as_str().unwrap()));
            self.spread(users, &event);
        }
    }

    fn spread(&mut self, users: &[String], event: &Value) {
        self.current.insert(event["state_key"].as_str().unwrap().to_owned(), event.clone());
        for user in users {
            self.states.entry(user.clone()).or_default().push(event.clone());
        }
    }
}

/// Les pannes : jusqu'à quelle heure le serveur est injoignable, pour chaque `Authorization`.
#[derive(Clone, Default)]
struct Down(Arc<Mutex<BTreeMap<String, u64>>>);

impl Down {
    fn cuts(&self, bearer: &str) -> bool {
        self.0.lock().unwrap().get(bearer).is_some_and(|until| now() < *until)
    }
}

impl Match for Down {
    fn matches(&self, request: &Request) -> bool {
        request.headers.get("authorization").and_then(|value| value.to_str().ok()).is_some_and(|value| self.cuts(value))
    }
}

/// Une page du banc, vue du code de l'app.
#[derive(Clone)]
struct Seat {
    room: Room,
    handle: Arc<WidgetDriverHandle>,
    out: Arc<Mutex<TcpStream>>,
    progress: Arc<Mutex<Progress>>,
}

impl Desk for Seat {
    fn room(&self) -> Option<Room> {
        Some(self.room.clone())
    }

    fn update(&self, change: impl FnOnce(&mut Progress, &WidgetDriverHandle) -> Next) {
        change(&mut self.progress.lock().unwrap(), &self.handle);
    }

    fn post(&self, message: &str) {
        let read: Value = serde_json::from_str(message).unwrap();
        if let Some(why) = read["response"]["error"]["message"].as_str() {
            match why {
                OVER => println!("LANCERAIT"),
                why => println!("REFUSÉ {why}"),
            }
        }
        // La page partie, il n'y a plus personne à qui le dire.
        let _ = writeln!(self.out.lock().unwrap(), "{message}");
    }

    fn close(&self) {}
}

impl Seat {
    /// Ce que le pilote a à dire à la page, clés jugées. `page` : son rang.
    fn deliver(&self, page: usize, raw: &str) -> bool {
        let mut message: Value = serde_json::from_str(raw).unwrap();
        if let Some(error) = message["response"].get("error") {
            println!("REFUS {}\u{a0}: {}", message["action"], error["message"]);
        }
        if message["action"] == ecran::DISCARDED {
            let data = &message["data"];
            let (device, motif) = (data["device"].as_str().unwrap(), data["motif"].as_str().unwrap());
            println!("ÉCARTÉE p{page} {device} {motif}");
        } else if message["api"] == "toWidget" && message["action"] == "send_to_device" {
            let device = message["data"]["content"]["member"]["claimed_device_id"].as_str();
            println!("CLÉ p{page} {}", device.unwrap_or_default());
        }
        if message["requestId"] == ARRIVAL_REQUEST {
            println!("ADHÉSION p{page} {}", message["data"]["state"][0]["state_key"].as_str().unwrap());
        }
        let mut progress = self.progress.lock().unwrap();
        progress.add_unread(&mut message);
        progress.driver_says(&message);
        writeln!(self.out.lock().unwrap(), "{message}").is_ok()
    }
}

/// Des appareils sans page : `dave`, membre du salon, a signé le sien (`DAVE`) mais pas
/// `DAVE2` ; `eve` a signé `EVE` et n'entre dans le salon qu'en cours de route ; les clés de
/// `ALICE2` annoncent un autre appareil que le sien.
struct Outsiders {
    devices: Vec<(&'static str, Client)>,
    /// Les trois pages, dans leur ordre.
    pages: Vec<Client>,
    unreadable: Unreadable,
}

/// Tant qu'il est levé, les lectures d'appareils des pages répondent sans rien.
#[derive(Clone)]
struct Unreadable {
    raised: Arc<AtomicBool>,
    pages: Vec<String>,
}

impl Match for Unreadable {
    fn matches(&self, request: &Request) -> bool {
        self.raised.load(Ordering::SeqCst)
            && request.url.path().ends_with("/keys/query")
            && self.pages.iter().any(|page| request.headers["authorization"].as_bytes() == page.as_bytes())
    }
}

impl Outsiders {
    fn device(&self, name: &str) -> &Client {
        &self.devices.iter().find(|(known, _)| *known == name).expect("appareil du banc").1
    }

    /// `from` chiffre une clé d'appel, au rang `index`, pour l'appareil d'une page. Elle
    /// annonce `claimed`.
    async fn key(&self, from: &str, page: usize, index: u64, claimed: &str) {
        let sender = self.device(from);
        let to = &self.pages[page];
        let (user, device) = (to.user_id().unwrap(), to.device_id().unwrap());
        sender.encryption().request_user_identity(user).await.expect("lecture de la page");
        // Trente-deux octets, comme une clé d'appel : la page n'en range pas d'autre.
        let key: Base64 = Base64::new(b"cle du banc, sans page derriere.".to_vec());
        let content = json!({
            "room_id": ROOM,
            "member": { "claimed_device_id": claimed },
            "media_key": { "index": index, "key": key.encode() },
        });
        let content: Raw<AnyToDeviceEventContent> = Raw::from_json_string(content.to_string()).unwrap();
        let kind = ToDeviceEventType::from("io.element.call.encryption_keys");
        let to = BTreeMap::from([(user.to_owned(), vec![DeviceIdOrAllDevices::DeviceId(device.to_owned())])]);
        let failed = sender.send_encrypted_to_device(&kind, to, content).await;
        assert!(failed.expect("envoi de la clé").is_empty());
    }
}

/// Un ordre de `banc.mjs`, une ligne sur l'entrée : `coupe <fois> <chemin>` laisse sans réponse
/// les prochaines requêtes dont le chemin contient ce texte ; `panne <ms> <page>`, toutes celles
/// d'une page (0, 1 ou 2), un temps ;
/// `refus <fois> <chemin>` y répond 403 ; `retiens <ms>` garde un temps les messages d'un
/// appareil à l'autre ; `fantome` met [`GHOST`] dans l'appel, `parti` l'en retire.
/// `entre <appareil>` et `sort <appareil>` font de même pour un appareil sans page ; `cle
/// <appareil> <page> <rang>` lui fait envoyer une clé ; `arrive <appareil>` fait entrer son
/// compte dans le salon ; `illisible 1` rend vides les lectures d'appareils, jusqu'à
/// `illisible 0`.
async fn obey(
    server: &matrix_sdk::test_utils::mocks::MatrixMockServer,
    order: &str,
    down: &Down,
    waiting: &Mutex<Waiting>,
    users: &[String],
    bearers: &[String],
    outsiders: &Outsiders,
) {
    let words: Vec<&str> = order.split_whitespace().collect();
    match words[..] {
        ["fantome"] => waiting.lock().unwrap().spread(users, &member(GHOST, "FANTOME", true)),
        ["parti"] => waiting.lock().unwrap().spread(users, &member(GHOST, "FANTOME", false)),
        [way @ ("entre" | "sort"), device] => {
            let user = outsiders.device(device).user_id().unwrap().to_string();
            waiting.lock().unwrap().spread(users, &member(&user, device, way == "entre"));
        }
        ["cle", from, page, index] => {
            let page: usize = page.parse().unwrap();
            // `ALICE2` annonce un autre appareil que le sien.
            let claimed = if from == "ALICE2" { outsiders.pages[0].device_id().unwrap().as_str() } else { from };
            outsiders.key(from, page, index.parse().unwrap(), claimed).await;
        }
        ["arrive", device] => {
            let newcomer = outsiders.device(device);
            // Signé à l'arrivée seulement : le faux serveur rend à chaque lecture les clés de
            // signature de tous les comptes, les pages l'auraient donc déjà lu.
            newcomer.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
            let user = newcomer.user_id().unwrap().to_string();
            waiting.lock().unwrap().spread(users, &joined(&user));
        }
        // La liste des membres que le serveur rend désormais : ceux des pages, et ce compte.
        ["liste", name] => {
            let user = format!("@{name}:example.org");
            let members = users.iter().map(String::as_str).chain([GHOST, "@dave:example.org", &user]);
            let chunk: Vec<Value> = members
                .map(|user| {
                    let mut event = joined(user);
                    event["room_id"] = ROOM.into();
                    event
                })
                .collect();
            Mock::given(path_regex("/members$"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": chunk })))
                .with_priority(1)
                .mount(server.server())
                .await;
        }
        // Une présence sans adhésion : la synchronisation ne l'a pas portée.
        [way @ ("arrive-seul" | "part-seul"), name] => {
            let user = format!("@{name}:example.org");
            let device = name.to_uppercase();
            waiting.lock().unwrap().spread(users, &member(&user, &device, way == "arrive-seul"));
        }
        ["illisible", on] => outsiders.unreadable.raised.store(on == "1", Ordering::SeqCst),
        ["panne", ms, page] => {
            let bearer = bearers[page.parse::<usize>().unwrap()].clone();
            down.0.lock().unwrap().insert(bearer, now() + ms.parse::<u64>().unwrap());
        }
        ["retiens", ms] => waiting.lock().unwrap().held_until = now() + ms.parse::<u64>().unwrap(),
        [what, times, part] => {
            // Les chemins ordonnés ne portent rien à échapper.
            let mock = Mock::given(path_regex(format!("^/_matrix/.*{part}")));
            let mock = if what == "refus" {
                let body = json!({ "errcode": "M_FORBIDDEN", "error": "refus du banc" });
                mock.respond_with(ResponseTemplate::new(403).set_body_json(body))
            } else {
                mock.respond_with_err(|_: &Request| std::io::Error::from(std::io::ErrorKind::ConnectionReset))
            };
            mock.up_to_n_times(times.parse().unwrap()).with_priority(1).mount(server.server()).await;
        }
        _ => panic!("ordre inconnu"),
    }
    // Dit une fois l'ordre pris : `banc.mjs` l'attend avant d'agir.
    println!("ORDRE {order}");
}

/// L'entrée de ce compte dans le salon.
fn joined(user: &str) -> Value {
    json!({
        "type": "m.room.member", "state_key": user, "sender": user, "event_id": format!("$entre{user}"),
        "origin_server_ts": now(), "content": { "membership": "join" },
    })
}

/// La présence de cet appareil dans l'appel, ou son départ.
fn member(user: &str, device: &str, present: bool) -> Value {
    let content = if present {
        json!({
            "application": "m.call",
            "call_id": "",
            "scope": "m.room",
            "device_id": device,
            "expires": 14_400_000,
            "focus_active": { "type": "livekit", "focus_selection": "multi_sfu" },
            "foci_preferred": [{ "type": "livekit", "livekit_service_url": "https://jetons.exemple.fr", "livekit_alias": ROOM }],
        })
    } else {
        json!({})
    };
    json!({
        "type": "org.matrix.msc3401.call.member", "state_key": format!("_{user}_{device}_m.call"), "sender": user,
        "event_id": format!("${device}{}", now()), "origin_server_ts": now(), "content": content,
    })
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

async fn sync(server: &matrix_sdk::test_utils::mocks::MatrixMockServer, client: &Client, body: Value) {
    let _sync = Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount_as_scoped(server.server())
        .await;
    client.sync_once(SyncSettings::default()).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "à la main, par outils/banc-appel/banc.mjs"]
async fn banc_des_pages() {
    let server = mock_server().await;
    server.mock_crypto_endpoints_preset().await;
    server.mock_room_state_encryption().encrypted().mount().await;
    let (alice, bob) = server.set_up_alice_and_bob_for_encryption().await;
    server.exchange_e2ee_identities(&bob, &alice).await;
    // Pas `set_up_carl_for_encryption` : le faux serveur ne reçoit pas la signature d'un
    // appareil dont le nom porte un « _ ».
    let carl =
        server.client_builder_for_crypto_end_to_end(user_id!("@carlg:example.org"), device_id!("CARL")).build().await;
    server.mock_sync().ok_and_run(&carl, |_| {}).await;
    let dave =
        server.client_builder_for_crypto_end_to_end(user_id!("@dave:example.org"), device_id!("DAVE")).build().await;
    server.mock_sync().ok_and_run(&dave, |_| {}).await;
    // Chacun signe son appareil : le moteur n'accepte de clé que d'un appareil signé.
    let eve =
        server.client_builder_for_crypto_end_to_end(user_id!("@eve:example.org"), device_id!("EVE")).build().await;
    server.mock_sync().ok_and_run(&eve, |_| {}).await;
    for client in [&alice, &bob, &carl, &dave] {
        client.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    }
    let dave2 = server.set_up_new_device_for_encryption(&dave, device_id!("DAVE2"), vec![]).await;
    let alice2 = server.set_up_new_device_for_encryption(&alice, device_id!("ALICE2"), vec![]).await;
    let outsiders = Outsiders {
        devices: vec![("DAVE", dave), ("DAVE2", dave2), ("EVE", eve), ("ALICE2", alice2)],
        pages: vec![alice.clone(), bob.clone(), carl.clone()],
        unreadable: Unreadable {
            raised: Arc::default(),
            pages: [&alice, &bob, &carl].map(|client| format!("Bearer {}", client.access_token().unwrap())).into(),
        },
    };
    Mock::given(outsiders.unreadable.clone())
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .with_priority(1)
        .mount(server.server())
        .await;
    let users: Vec<String> = [&alice, &bob, &carl].map(|client| client.user_id().unwrap().to_string()).into();
    let bearers: Vec<String> =
        [&alice, &bob, &carl].map(|client| format!("Bearer {}", client.access_token().unwrap())).into();
    let tokens: BTreeMap<String, String> = [&alice, &bob, &carl]
        .into_iter()
        .chain(outsiders.devices.iter().map(|(_, client)| client))
        .map(|client| (format!("Bearer {}", client.access_token().unwrap()), client.user_id().unwrap().to_string()))
        .collect();
    let sender = move |request: &Request| tokens[request.headers["authorization"].to_str().unwrap()].clone();

    let waiting = Arc::new(Mutex::new(Waiting::default()));
    // Les présences, et les départs programmés (MSC4140).
    Mock::given(method("PUT"))
        .and(path_regex("^/_matrix/client/v3/rooms/.+/state/.+$"))
        .respond_with({
            let (waiting, users, sender) = (waiting.clone(), users.clone(), sender.clone());
            move |request: &Request| {
                let clear = |part: &str| part.replace("%40", "@").replace("%3A", ":").replace("%23", "#");
                let mut parts = request.url.path().rsplit('/').map(clear);
                let (key, kind) = (parts.next().unwrap(), parts.next().unwrap());
                let mut waiting = waiting.lock().unwrap();
                let id = waiting.id();
                let content: Value = request.body_json().unwrap();
                let empty = content.as_object().is_some_and(|content| content.is_empty());
                let event = json!({
                    "type": kind, "state_key": key, "sender": sender(request), "event_id": id,
                    "origin_server_ts": now(), "content": content,
                });
                if let Some((_, delay)) = request.url.query_pairs().find(|(name, _)| name.ends_with("msc4140.delay")) {
                    let delay = delay.parse::<u64>().unwrap();
                    waiting.log.push(format!("départ programmé de {}", sender(request)));
                    waiting.delayed.insert(id.clone(), (event, delay, now() + delay));
                    return ResponseTemplate::new(200).set_body_json(json!({ "delay_id": id }));
                }
                waiting.log.push(format!(
                    "{} {} de {}",
                    if empty { "départ" } else { "présence" },
                    event["type"].as_str().unwrap(),
                    sender(request)
                ));
                waiting.spread(&users, &event);
                ResponseTemplate::new(200).set_body_json(json!({ "event_id": id }))
            }
        })
        .mount(server.server())
        .await;
    Mock::given(method("POST"))
        .and(path_regex("/org.matrix.msc4140/delayed_events/.+$"))
        .respond_with({
            let (waiting, users) = (waiting.clone(), users.clone());
            move |request: &Request| {
                let mut waiting = waiting.lock().unwrap();
                let mut parts = request.url.path().rsplit('/').map(|part| part.replace("%24", "$"));
                let last = parts.next().unwrap();
                let (id, action) = if last.starts_with('$') {
                    (last, request.body_json::<Value>().unwrap()["action"].as_str().unwrap().to_owned())
                } else {
                    (parts.next().unwrap(), last)
                };
                match action.as_str() {
                    "send" => {
                        if let Some((event, ..)) = waiting.delayed.remove(&id) {
                            waiting.log.push(format!("départ de {}", event["sender"].as_str().unwrap()));
                            waiting.spread(&users, &event);
                        }
                    }
                    "cancel" => drop(waiting.delayed.remove(&id)),
                    _ => match waiting.delayed.get_mut(&id) {
                        Some((_, delay, due)) => *due = now() + *delay,
                        None => {
                            let body = json!({ "errcode": "M_NOT_FOUND", "error": "départ inconnu" });
                            return ResponseTemplate::new(404).set_body_json(body);
                        }
                    },
                }
                ResponseTemplate::new(200).set_body_json(json!({}))
            }
        })
        .mount(server.server())
        .await;
    // D'un appareil à l'autre : le serveur ne voit que des messages chiffrés.
    Mock::given(method("PUT"))
        .and(path_regex("^/_matrix/client/v3/sendToDevice/.+$"))
        .respond_with({
            let (waiting, sender) = (waiting.clone(), sender.clone());
            move |request: &Request| {
                let kind = request.url.path().rsplit('/').nth(1).unwrap().to_owned();
                let body: Value = request.body_json().unwrap();
                let mut waiting = waiting.lock().unwrap();
                for (user, devices) in body["messages"].as_object().unwrap() {
                    for (device, content) in devices.as_object().unwrap() {
                        waiting.log.push(format!("message d'appareil {kind} de {} à {device}", sender(request)));
                        let event = json!({ "type": kind, "sender": sender(request), "content": content });
                        waiting.to_device.entry(user.clone()).or_default().push(event);
                    }
                }
                ResponseTemplate::new(200).set_body_json(json!({}))
            }
        })
        .mount(server.server())
        .await;
    Mock::given(method("POST"))
        .and(path_regex("/openid/request_token$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": OPENID, "token_type": "Bearer", "matrix_server_name": "example.org", "expires_in": 3600,
        })))
        .mount(server.server())
        .await;

    let state = |kind: &str, key: &str, sender: &str, content: Value| json!({ "type": kind, "state_key": key, "sender": sender, "event_id": format!("${kind}{key}"), "origin_server_ts": 1, "content": content });
    let creator = users[0].as_str();
    let mut events = vec![
        state("m.room.create", "", creator, json!({ "creator": creator, "room_version": "10" })),
        state("m.room.encryption", "", creator, json!({ "algorithm": "m.megolm.v1.aes-sha2" })),
    ];
    events.extend(users.iter().map(|user| state("m.room.member", user, user, json!({ "membership": "join" }))));
    for other in [GHOST, "@dave:example.org"] {
        events.push(state("m.room.member", other, other, json!({ "membership": "join" })));
    }
    let room =
        json!({ "state": { "events": events }, "timeline": { "events": [], "limited": false, "prev_batch": "p" } });
    for client in [&alice, &bob, &carl] {
        sync(&server, client, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: room } } })).await;
    }
    // La lecture des présences avant une entrée : ce que le serveur a, à cet instant.
    Mock::given(method("POST"))
        .and(path_regex("/org.matrix.simplified_msc3575/sync$"))
        .respond_with({
            let waiting = waiting.clone();
            move |_: &Request| {
                let waiting = waiting.lock().unwrap();
                let required: Vec<&Value> = waiting.current.values().collect();
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "pos": "1", "rooms": { ROOM: { "required_state": required } } }))
            }
        })
        .with_priority(2)
        .mount(server.server())
        .await;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    println!("BANC {}", listener.local_addr().unwrap().port());
    // `alice`, `bob`, puis `carl` : une connexion par page, une ligne par message.
    for (page, client) in [&alice, &bob, &carl].into_iter().enumerate() {
        let room = client.get_room(<&RoomId>::try_from(ROOM).unwrap()).unwrap();
        let prepared = prepare(room, "http://page/index.html").unwrap();
        let (mut stream, _) = listener.accept().unwrap();
        writeln!(stream, "{}", json!({ "ancre": prepared.url.fragment().unwrap() })).unwrap();
        // Avant le pilote : les clés qu'il donnera à la page, le moteur les aura reçues aussi.
        let keys = Inbox::new(prepared.room.clone());
        let arrivals = Arrivals::new(prepared.room.clone(), prepared.widget_id.clone());
        let handle = Arc::new(prepared.handle);
        let seat = Seat {
            room: prepared.room.clone(),
            handle: handle.clone(),
            out: Arc::new(Mutex::new(stream.try_clone().unwrap())),
            progress: Arc::default(),
        };
        tokio::spawn(prepared.driver.run(prepared.room, prepared.permissions));
        let (queue, queued) = mpsc::unbounded_channel();
        tokio::spawn(to_driver(seat.clone(), queued));
        tokio::spawn({
            let seat = seat.clone();
            relay(handle, keys, arrivals, move |raw: &str| seat.deliver(page, raw))
        });
        let widget_id = prepared.widget_id;
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                let mut message: Value = serde_json::from_str(&line).unwrap();
                match route(&widget_id, &message) {
                    Route::Dropped => {}
                    Route::HungUp => {
                        println!("RACCROCHÉ");
                        let _ = queue.send(Queued::HungUp);
                    }
                    Route::App { fact, response } => {
                        println!("FAIT {fact:?}");
                        message["response"] = response;
                        seat.post(&message.to_string());
                        fact.map(|fact: Fact| seat.progress.lock().unwrap().hear(fact));
                    }
                    Route::Driver(written) => {
                        let _ = queue.send(Queued::Driver(message, written));
                    }
                }
            }
            println!("PAGE PARTIE");
        });
    }

    let (order, orders) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            let _ = order.send(line);
        }
    });
    let down = Down::default();
    Mock::given(down.clone())
        .respond_with_err(|_: &Request| std::io::Error::from(std::io::ErrorKind::ConnectionReset))
        .with_priority(1)
        .mount(server.server())
        .await;

    // Le serveur : chacun reçoit ce qui l'attend, sauf pendant sa panne. Il s'arrête quand
    // `banc.mjs` ferme son entrée, et au bout d'un quart d'heure au plus.
    for round in 0..18_000 {
        let closed = loop {
            match orders.try_recv() {
                Ok(order) => obey(&server, &order, &down, &waiting, &users, &bearers, &outsiders).await,
                Err(why) => break why == TryRecvError::Disconnected,
            }
        };
        if closed {
            break;
        }
        waiting.lock().unwrap().expire(&users);
        for (client, bearer) in [&alice, &bob, &carl].into_iter().zip(&bearers) {
            if down.cuts(bearer) {
                continue;
            }
            let user = client.user_id().unwrap().to_string();
            let (states, to_device, log) = {
                let mut waiting = waiting.lock().unwrap();
                let held = now() < waiting.held_until;
                (
                    waiting.states.remove(&user).unwrap_or_default(),
                    if held { Vec::new() } else { waiting.to_device.remove(&user).unwrap_or_default() },
                    std::mem::take(&mut waiting.log),
                )
            };
            for line in log {
                println!("SERVEUR {line}");
            }
            if states.is_empty() && to_device.is_empty() {
                continue;
            }
            // Comme la synchronisation de l'app, qui demande les présences dans l'état du salon.
            let room = json!({ "state": { "events": states }, "timeline": { "events": states, "limited": false, "prev_batch": "p" } });
            let body = json!({
                "next_batch": format!("t{round}"),
                "rooms": { "join": { ROOM: room } },
                "to_device": { "events": to_device },
            });
            sync(&server, client, body).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
