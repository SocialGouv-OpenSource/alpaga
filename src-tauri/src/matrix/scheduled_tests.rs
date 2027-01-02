//! Messages programmés (#1776) : partis dans leur fenêtre, une seule fois, ou signalés.
//! Sur le banc d'essai de `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use matrix_sdk::{
    ruma::event_id,
    test_utils::{
        mocks::{MatrixMockServer, RoomRelationsResponseTemplate},
        wiremock::{Mock, Request, ResponseTemplate, matchers::path_regex},
    },
};
use serde_json::json;

use super::{
    compose::OutgoingMentions,
    messages_tests::{ROOM, received, session_with_room},
    scheduled::{Fate, Quoted, ROOM_NOTICE_MIN, Scheduled, banner_title},
    session_tests::{Bench, FauxServeur, mock_server, user_id},
    unread_tests::sync,
};

/// Des heures lointaines (2096) : la tâche du moteur, qui tourne aussi pendant l'essai, ne les voit
/// pas venir.
const FAR: u64 = 4_000_000_000_000;
const MINUTE: u64 = 60_000;

fn message(text: &str, at: u64) -> Scheduled {
    Scheduled {
        key: String::new(),
        room_id: ROOM.into(),
        room_name: "#atlas".into(),
        thread_root: None,
        text: text.into(),
        html: None,
        markdown: text.into(),
        mentions: None,
        reply: None,
        at,
        fate: Fate::Waiting,
        reason: None,
        untold: false,
        room_confirmed: false,
        could_notify: false,
        asks_room: false,
    }
}

async fn open() -> (FauxServeur, Bench) {
    let server = mock_server().await;
    server.mock_room_send().ok(event_id!("$envoi")).mount().await;
    let bench = session_with_room(&server).await;
    (server, bench)
}

/// Les messages reçus par le serveur, une fois `count` arrivés et le temps d'en voir un de trop.
async fn sent(server: &MatrixMockServer, count: usize) -> Vec<String> {
    received(server, "/send/m.room.message/", count).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let all = server.server().received_requests().await.unwrap_or_default();
    let sent = all.iter().filter(|request| request.url.path().contains("/send/m.room.message/"));
    sent.map(|request| request.body_json::<serde_json::Value>().unwrap()["body"].as_str().unwrap().to_owned()).collect()
}

const SENDS: &str = "/send/m.room.message/";
const VERSIONS: &str = "^/_matrix/client/versions$";

/// Une panne du serveur, jusqu'à `repair`. Un mock que l'on retire ne convient pas : wiremock
/// enlève le mauvais quand un autre a une priorité différente.
struct Outage(Arc<AtomicBool>);

impl Outage {
    fn repair(self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Le serveur répond ainsi à ces requêtes, tant que la panne dure.
async fn outage(server: &MatrixMockServer, requests: &str, answer: ResponseTemplate) -> Outage {
    let on = Arc::new(AtomicBool::new(true));
    let lasts = on.clone();
    let broken = Mock::given(path_regex(requests)).and(move |_: &Request| lasts.load(Ordering::SeqCst));
    broken.respond_with(answer).with_priority(1).mount(server.server()).await;
    Outage(on)
}

/// Les identifiants de transaction des envois reçus.
async fn transactions(server: &MatrixMockServer) -> Vec<String> {
    let all = server.server().received_requests().await.unwrap_or_default();
    let paths = all.iter().map(|request| request.url.path().to_owned());
    paths.filter_map(|path| Some(path.split_once("/send/m.room.message/")?.1.to_owned())).collect()
}

/// Les messages qu'une bannière annoncerait à cet instant.
async fn announced(bench: &Bench) -> Vec<(String, &'static str)> {
    let told = Mutex::new(Vec::new());
    let show = |kept: &Scheduled| {
        told.lock().unwrap().push((kept.text.clone(), banner_title(kept.fate)));
        true
    };
    bench.service.tell_untold(show).await.unwrap();
    told.into_inner().unwrap()
}

async fn fates(bench: &Bench) -> Vec<(String, Fate)> {
    bench.service.scheduled_list().await.unwrap().into_iter().map(|kept| (kept.text, kept.fate)).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_part_a_son_heure_une_seule_fois() {
    let (server, bench) = open().await;
    let service = &bench.service;
    service.scheduled_add(message("Plus tard", FAR + 9 * MINUTE), FAR).await.unwrap();
    service.scheduled_add(message("À l'heure", FAR + MINUTE), FAR).await.unwrap();
    assert!(service.scheduled_add(message("Hier", FAR - 1), FAR).await.is_err());

    service.clone().fire_scheduled(FAR).await.unwrap();
    assert_eq!(fates(&bench).await, [("À l'heure".into(), Fate::Waiting), ("Plus tard".into(), Fate::Waiting)]);

    // Deux regards en même temps n'en envoient qu'un.
    let now = FAR + MINUTE + 1;
    let (one, two) = tokio::join!(service.clone().fire_scheduled(now), service.clone().fire_scheduled(now));
    one.unwrap();
    two.unwrap();
    assert_eq!(sent(&server, 1).await, ["À l'heure"]);
    assert_eq!(fates(&bench).await, [("Plus tard".into(), Fate::Waiting)]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_heure_manquee_se_signale_et_ne_part_que_sur_demande() {
    let (server, bench) = open().await;
    let service = &bench.service;
    service.scheduled_add(message("Bonjour", FAR + MINUTE), FAR).await.unwrap();
    service.clone().fire_scheduled(FAR + 60 * MINUTE).await.unwrap();
    service.clone().fire_scheduled(FAR + 61 * MINUTE).await.unwrap();
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Missed)]);
    assert!(sent(&server, 0).await.is_empty());

    let key = service.scheduled_list().await.unwrap()[0].key.clone();
    assert!(service.clone().scheduled_send_now(&key, false, false).await.unwrap().is_empty());
    assert_eq!(sent(&server, 1).await, ["Bonjour"]);
    // Déjà parti : ni renvoyé, ni repris pour le modifier.
    assert!(service.clone().scheduled_send_now(&key, false, false).await.is_err());
    assert!(service.scheduled_remove(&key).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn serveur_injoignable_il_attend_un_peu_puis_l_heure_est_manquee() {
    let (server, bench) = open().await;
    let service = &bench.service;
    service.scheduled_add(message("Bonjour", FAR + MINUTE), FAR).await.unwrap();
    let down = outage(&server, VERSIONS, ResponseTemplate::new(503)).await;
    service.clone().fire_scheduled(FAR + MINUTE).await.unwrap();
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Waiting)]);
    service.clone().fire_scheduled(FAR + 4 * MINUTE).await.unwrap();
    down.repair();
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Missed)]);
    assert!(sent(&server, 0).await.is_empty());
}

/// L'app s'arrête pendant l'envoi : au retour, le message est peut-être parti.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interrompu_pendant_l_envoi_il_ne_repart_pas_seul() {
    let (server, bench) = open().await;
    let service = &bench.service;
    service.scheduled_add(message("Bonjour", FAR + MINUTE), FAR).await.unwrap();
    service.leave_sending().await;
    let key = service.scheduled_list().await.unwrap()[0].key.clone();
    assert!(service.scheduled_remove(&key).await.is_err());

    service.doubt_interrupted().await.unwrap();
    service.clone().fire_scheduled(FAR + MINUTE).await.unwrap();
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Doubtful)]);
    assert!(sent(&server, 0).await.is_empty());
    // Une bannière le dit, une fois.
    assert_eq!(announced(&bench).await, [("Bonjour".into(), "Message programmé peut-être envoyé")]);
    assert!(announced(&bench).await.is_empty());

    // Le renvoyer se confirme : il est peut-être déjà dans la conversation.
    let refused = service.clone().scheduled_send_now(&key, false, false).await.unwrap_err();
    assert!(refused.to_string().contains("peut-être déjà parti"), "{refused:#}");
    assert!(sent(&server, 0).await.is_empty());
    assert!(service.clone().scheduled_send_now(&key, true, false).await.unwrap().is_empty());
    assert_eq!(sent(&server, 1).await, ["Bonjour"]);
}

/// La réponse du serveur se perd : l'essai se refait dans la fenêtre, sous le même identifiant de
/// transaction, que le serveur reconnaît. Entre les deux, il ne se reprend pas pour le modifier.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_reponse_perdue_se_redemande_sans_doublon() {
    let (server, bench) = open().await;
    let service = &bench.service;
    let key = service.scheduled_add(message("Bonjour", FAR + MINUTE), FAR).await.unwrap()[0].key.clone();
    let lost = outage(&server, SENDS, ResponseTemplate::new(504)).await;
    service.clone().fire_scheduled(FAR + MINUTE).await.unwrap();
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Retrying)]);
    assert!(service.scheduled_remove(&key).await.is_err());
    lost.repair();

    service.clone().fire_scheduled(FAR + 2 * MINUTE).await.unwrap();
    assert_eq!(service.scheduled_list().await.unwrap(), []);
    assert!(announced(&bench).await.is_empty());
    assert_eq!(transactions(&server).await, [key.clone(), key]);
}

/// Passé la fenêtre, plus rien ne part, même quand le serveur revient : rien n'attend dans la file
/// d'envoi du SDK. L'agent l'apprend par une bannière.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn passe_la_fenetre_rien_ne_repart_et_l_agent_le_sait() {
    let (server, bench) = open().await;
    let service = &bench.service;
    service.scheduled_add(message("Bonjour", FAR + MINUTE), FAR).await.unwrap();
    // Le serveur répond trop tard : il reste une demi-seconde à la fenêtre.
    let slow = ResponseTemplate::new(200).set_delay(Duration::from_secs(20));
    let slow = outage(&server, SENDS, slow).await;
    let asked = std::time::Instant::now();
    service.clone().fire_scheduled(FAR + 3 * MINUTE - 500).await.unwrap();
    assert!(asked.elapsed() < Duration::from_secs(10), "l'essai dépasse la fenêtre : {:?}", asked.elapsed());
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Retrying)]);
    slow.repair();

    service.clone().fire_scheduled(FAR + 3 * MINUTE + 1).await.unwrap();
    service.client().await.unwrap().send_queue().set_enabled(true).await;
    service.clone().fire_scheduled(FAR + 60 * MINUTE).await.unwrap();
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Doubtful)]);
    assert_eq!(announced(&bench).await, [("Bonjour".into(), "Message programmé peut-être envoyé")]);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(transactions(&server).await.len(), 1);
}

/// « Envoyer maintenant » qui échoue rend une erreur, que la page montre ; le message reste.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn envoyer_maintenant_dit_son_echec() {
    let (server, bench) = open().await;
    let service = &bench.service;
    let key = service.scheduled_add(message("Bonjour", FAR + MINUTE), FAR).await.unwrap()[0].key.clone();
    let now = async || service.clone().scheduled_send_now(&key, false, false).await.unwrap_err().to_string();

    // Serveur injoignable : pas parti, il garde son heure.
    let down = outage(&server, VERSIONS, ResponseTemplate::new(503)).await;
    assert!(now().await.contains("ne répond pas"));
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Waiting)]);
    down.repair();

    let body = json!({ "errcode": "M_FORBIDDEN", "error": "interdit" });
    let refused = outage(&server, SENDS, ResponseTemplate::new(403).set_body_json(body)).await;
    let said = now().await;
    assert!(said.contains("interdit"), "{said}");
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Refused)]);
    refused.repair();

    let lost = outage(&server, SENDS, ResponseTemplate::new(502)).await;
    assert!(now().await.contains("pas confirmé"));
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Doubtful)]);
    lost.repair();
    // L'agent vient de le lire : pas de bannière en plus.
    assert!(announced(&bench).await.is_empty());
}

/// « @room » se revérifie à l'envoi : le canal a pu grandir, et le droit se perdre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn room_se_reverifie_a_l_envoi() {
    let (server, bench) = open().await;
    let service = &bench.service;
    // Le canal tel que le serveur le donne : ses membres, et le niveau de l'agent (50 pour « @room »).
    let batch = AtomicU64::new(0);
    let room = async |members: u64, level: u64| {
        let n = batch.fetch_add(1, Ordering::SeqCst);
        let levels = json!({
            "type": "m.room.power_levels", "state_key": "", "sender": "@autre:localhost",
            "event_id": format!("$droits{n}"), "origin_server_ts": 10 + n,
            "content": { "users": { "@autre:localhost": 100, user_id(): level }, "notifications": { "room": 50 } },
        });
        let joined = json!({
            "summary": { "m.joined_member_count": members },
            "timeline": { "events": [levels], "limited": false, "prev_batch": format!("p{n}") },
        });
        sync(&bench, &server, json!({ "next_batch": format!("r{n}"), "rooms": { "join": { ROOM: joined } } })).await;
    };
    let everyone = |text: &str, room_confirmed: bool| Scheduled {
        mentions: Some(OutgoingMentions { plain: text.into(), user_ids: vec![], room: true }),
        room_confirmed,
        ..message(text, FAR + MINUTE)
    };
    let fire = async || service.clone().fire_scheduled(FAR + MINUTE).await.unwrap();
    let reason = async || service.scheduled_list().await.unwrap()[0].reason.clone().unwrap_or_default();

    // Petit à la programmation, grand à l'envoi : personne n'a confirmé.
    room(ROOM_NOTICE_MIN - 1, 50).await;
    let key = service.scheduled_add(everyone("@room grandi", false), FAR).await.unwrap()[0].key.clone();
    room(ROOM_NOTICE_MIN, 50).await;
    fire().await;
    assert_eq!(fates(&bench).await, [("@room grandi".into(), Fate::Refused)]);
    assert!(reason().await.contains("préviendrait maintenant les 20"), "{}", reason().await);
    assert_eq!(announced(&bench).await, [("@room grandi".into(), "Message programmé non envoyé")]);
    assert!(service.clone().scheduled_send_now(&key, false, false).await.is_err());
    assert!(sent(&server, 0).await.is_empty());
    assert!(service.clone().scheduled_send_now(&key, false, true).await.unwrap().is_empty());

    // Demandé à la main avant son heure : la question se pose, et le message garde son heure.
    let key = service.scheduled_add(everyone("@room plus tard", false), FAR).await.unwrap()[0].key.clone();
    assert!(service.clone().scheduled_send_now(&key, false, false).await.is_err());
    // Renvoyer un message douteux ne confirme pas « @room ».
    assert!(service.clone().scheduled_send_now(&key, true, false).await.is_err());
    let kept = service.scheduled_list().await.unwrap().remove(0);
    assert_eq!((kept.fate, kept.asks_room, kept.untold), (Fate::Waiting, true, false));
    service.scheduled_remove(&key).await.unwrap();

    // Confirmé à la programmation : il part.
    service.scheduled_add(everyone("@room confirmé", true), FAR).await.unwrap();
    fire().await;
    assert!(fates(&bench).await.is_empty());

    // Le droit perdu entre-temps : il ne préviendrait personne, l'agent l'apprend avant.
    let key = service.scheduled_add(everyone("@room sans droit", true), FAR).await.unwrap()[0].key.clone();
    room(ROOM_NOTICE_MIN, 0).await;
    fire().await;
    assert_eq!(fates(&bench).await, [("@room sans droit".into(), Fate::Refused)]);
    assert!(reason().await.contains("plus le droit"), "{}", reason().await);
    // Il le sait : « Envoyer maintenant » l'envoie, sans question.
    assert!(!service.scheduled_list().await.unwrap()[0].asks_room);
    assert!(service.clone().scheduled_send_now(&key, false, false).await.unwrap().is_empty());
    assert_eq!(sent(&server, 3).await, ["@room grandi", "@room confirmé", "@room sans droit"]);
}

/// Dans un fil, et en réponse à un message : la relation est celle d'un envoi ordinaire.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn il_garde_son_fil_et_le_message_cite() {
    let (server, bench) = open().await;
    let service = &bench.service;
    server.mock_room_relations().ok(RoomRelationsResponseTemplate::default()).mount().await;
    let root = "$message-d-un-autre";
    let quoted = Quoted { event_id: root.into(), sender_name: "Autre Membre".into(), excerpt: "Salut".into() };
    let thread = Scheduled { thread_root: Some(root.into()), ..message("Dans le fil", FAR + MINUTE) };
    let reply = Scheduled { reply: Some(quoted), ..message("En réponse", FAR + MINUTE) };
    for (scheduled, count) in [(thread, 1), (reply, 2)] {
        service.scheduled_add(scheduled, FAR).await.unwrap();
        service.clone().fire_scheduled(FAR + MINUTE).await.unwrap();
        assert!(fates(&bench).await.is_empty());
        let bodies = received(&server, SENDS, count).await;
        let relation = &bodies.last().unwrap().1["m.relates_to"];
        assert_eq!(relation["m.in_reply_to"]["event_id"], root, "{relation}");
        assert_eq!(relation["rel_type"] == "m.thread", count == 1, "{relation}");
        assert_eq!(relation["event_id"] == root, count == 1, "{relation}");
    }
}

/// Le même seuil que la page.
#[test]
fn le_seuil_de_room_est_celui_de_la_page() {
    let page = include_str!("../../../src/lib/store.ts");
    assert!(page.contains(&format!("export const ROOM_NOTICE_MIN = {ROOM_NOTICE_MIN};")));
}

/// Canal quitté entre-temps : l'envoi est refusé, et la raison se garde.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_envoi_refuse_garde_le_message_et_sa_raison() {
    let (_server, bench) = open().await;
    let service = &bench.service;
    let gone = Scheduled { room_id: "!quitte:localhost".into(), ..message("Bonjour", FAR + MINUTE) };
    service.scheduled_add(gone, FAR).await.unwrap();
    service.clone().fire_scheduled(FAR + MINUTE).await.unwrap();
    let list = service.scheduled_list().await.unwrap();
    assert_eq!(list[0].fate, Fate::Refused);
    assert!(list[0].reason.as_deref().is_some_and(|reason| reason.contains("introuvable")), "{:?}", list[0].reason);
}

/// Un message manqué pendant « Ne pas déranger » s'annonce à la fin, une seule fois ; celui que
/// l'agent a envoyé entre-temps ne s'annonce plus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn manque_pendant_ne_pas_deranger_il_s_annonce_a_la_fin() {
    let (_server, bench) = open().await;
    let service = &bench.service;
    service.scheduled_add(message("Bonjour", FAR + MINUTE), FAR).await.unwrap();
    service.scheduled_add(message("Envoyé à la main", FAR + 2 * MINUTE), FAR).await.unwrap();
    // Ce que la bannière a reçu, selon qu'elle se montre ou non.
    let asked = async |shown: bool| {
        let texts = Mutex::new(Vec::new());
        let show = |kept: &Scheduled| {
            texts.lock().unwrap().push(kept.text.clone());
            shown
        };
        service.tell_untold(show).await.unwrap();
        texts.into_inner().unwrap()
    };
    assert!(asked(true).await.is_empty());
    service.clone().fire_scheduled(FAR + 60 * MINUTE).await.unwrap();

    assert_eq!(asked(false).await, ["Bonjour", "Envoyé à la main"]);
    let key = service.scheduled_list().await.unwrap()[1].key.clone();
    service.clone().scheduled_send_now(&key, false, false).await.unwrap();
    assert_eq!(asked(true).await, ["Bonjour"]);
    assert!(asked(true).await.is_empty());
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Missed)]);
}
