//! Rappels (#661) : gardés sur l'appareil, un par message, échus compris jusqu'à ce
//! qu'on les retire (#2004). Sur le banc d'essai de `session_tests` : faux serveur Matrix, faux
//! hôte, sans réseau.

use crate::matrix::session_tests::mock_server;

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
        due: false,
    }
}

/// Chaque rappel de la liste, et s'il est échu.
fn marks(list: &[Reminder]) -> Vec<(&str, bool)> {
    list.iter().map(|r| (r.key.as_str(), r.due)).collect()
}

/// Échu (#2004), un rappel reste dans la liste, en tête, et sa bannière ne se montre qu'une
/// fois, même après un redémarrage. Reporté, il sonne de nouveau ; retiré, il disparaît.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_rappel_echu_reste_et_ne_sonne_qu_une_fois() {
    let server = mock_server().await;
    let mut bench = open_session(&server).await;
    let service = bench.service.clone();

    service.clone().reminder_add(reminder("$plus-tard", FAR + 2_000)).await.unwrap();
    let list = service.clone().reminder_add(reminder("$bientot", FAR + 1_000)).await.unwrap();
    assert_eq!(marks(&list), [("$bientot", false), ("$plus-tard", false)]);
    // Pas encore envoyé : pas de rappel possible.
    assert!(service.clone().reminder_add(reminder("echo-local", 10)).await.is_err());

    let fired = service.fire_due_reminders(FAR + 1_500).await.unwrap();
    assert_eq!(marks(&fired), [("$bientot", true)]);
    assert!(service.fire_due_reminders(FAR + 1_500).await.unwrap().is_empty());
    drop(service);

    bench.close_app().await;
    bench.reopen_app();
    bench.service.clone().restore().await;
    let service = bench.service.clone();
    let kept = service.clone().reminders_list().await.unwrap();
    assert_eq!(marks(&kept), [("$bientot", true), ("$plus-tard", false)]);
    assert!(service.fire_due_reminders(FAR + 1_500).await.unwrap().is_empty());

    // Reporté, même si la page rend la marque : à venir, puis échu une seconde fois.
    let postponed = Reminder { due: true, ..reminder("$bientot", FAR + 3_000) };
    let list = service.clone().reminder_add(postponed).await.unwrap();
    assert_eq!(marks(&list), [("$plus-tard", false), ("$bientot", false)]);
    assert_eq!(service.fire_due_reminders(FAR + 3_500).await.unwrap().len(), 2);

    service.clone().reminder_remove("$plus-tard".into()).await.unwrap();
    assert!(service.reminder_remove("$bientot".into()).await.unwrap().is_empty());
}
