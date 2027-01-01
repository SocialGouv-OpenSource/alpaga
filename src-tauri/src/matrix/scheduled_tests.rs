//! Messages programmés (#1776) : partis à l'heure, une seule fois ; signalés s'ils l'ont manquée.
//! Sur le banc d'essai de `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::{sync::Mutex, time::Duration};

use matrix_sdk::{
    ruma::event_id,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{Mock, ResponseTemplate, matchers::path},
    },
};

use super::{
    messages_tests::{ROOM, received, session_with_room},
    scheduled::{Fate, Scheduled},
    session_tests::{Bench, FauxServeur, mock_server},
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
    assert!(service.clone().scheduled_send_now(&key).await.unwrap().is_empty());
    assert_eq!(sent(&server, 1).await, ["Bonjour"]);
    // Déjà parti : ni renvoyé, ni repris pour le modifier.
    assert!(service.clone().scheduled_send_now(&key).await.is_err());
    assert!(service.scheduled_remove(&key).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn serveur_injoignable_il_attend_un_peu_puis_l_heure_est_manquee() {
    let (server, bench) = open().await;
    let service = &bench.service;
    service.scheduled_add(message("Bonjour", FAR + MINUTE), FAR).await.unwrap();
    let down = Mock::given(path("/_matrix/client/versions"))
        .respond_with(ResponseTemplate::new(503))
        .with_priority(1)
        .mount_as_scoped(server.server())
        .await;
    service.clone().fire_scheduled(FAR + MINUTE).await.unwrap();
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Waiting)]);
    service.clone().fire_scheduled(FAR + 4 * MINUTE).await.unwrap();
    drop(down);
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
    assert!(service.scheduled_remove(&key).await.unwrap().is_empty());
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
    service.clone().scheduled_send_now(&key).await.unwrap();
    assert_eq!(asked(true).await, ["Bonjour"]);
    assert!(asked(true).await.is_empty());
    assert_eq!(fates(&bench).await, [("Bonjour".into(), Fate::Missed)]);
}
