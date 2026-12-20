//! Rappels (#661) : gardés sur l'appareil, un par message, et retirés quand ils
//! échoient. Sur le banc d'essai de `session_tests` : faux serveur Matrix, faux
//! hôte, sans réseau.

use matrix_sdk::test_utils::mocks::MatrixMockServer;

use super::{reminders::Reminder, rooms_tests::open_session};

/// Des heures lointaines (2096) : la tâche des rappels, qui tourne aussi pendant
/// l'essai, ne les voit pas échus.
const FAR: u64 = 4_000_000_000_000;

fn reminder(key: &str, at: u64) -> Reminder {
    Reminder {
        key: key.to_owned(),
        room_id: "!salon:localhost".to_owned(),
        room_name: "#atlas".to_owned(),
        thread_root: None,
        sender: "@autre:localhost".to_owned(),
        sender_name: "Autre Membre".to_owned(),
        sender_avatar: None,
        body: "Compte rendu à relire".to_owned(),
        ts: 1,
        at,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_rappel_echu_part_les_autres_restent() {
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    let service = bench.service.clone();

    service.clone().reminder_add(reminder("$plus-tard", FAR + 2_000)).await.unwrap();
    let list = service.clone().reminder_add(reminder("$bientot", FAR + 1_000)).await.unwrap();
    assert_eq!(list.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["$bientot", "$plus-tard"]);
    // Pas encore envoyé : pas de rappel possible.
    assert!(service.clone().reminder_add(reminder("echo-local", 10)).await.is_err());

    let fired = service.fire_due_reminders(FAR + 1_500).await.unwrap();
    assert_eq!(fired.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["$bientot"]);
    let left = service.clone().reminders_list().await.unwrap();
    assert_eq!(left.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["$plus-tard"]);

    let left = service.clone().reminder_remove("$plus-tard".into()).await.unwrap();
    assert!(left.is_empty());
}
