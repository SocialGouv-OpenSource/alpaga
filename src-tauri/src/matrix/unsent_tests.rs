//! Un envoi refusé ne bloque plus les suivants du salon (#1940).

use std::{
    collections::HashSet,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use matrix_sdk::{
    Client, QueueWedgeError,
    ruma::{MilliSecondsSinceUnixEpoch, RoomId, serde::Raw},
    store::SerializableEventContent,
    test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, Request, ResponseTemplate,
            matchers::{method, path_regex},
        },
    },
};
use matrix_sdk_ui::timeline::EventSendState;
use serde_json::{Value, json};

use super::{
    messages_tests::{ROOM, session_with_room},
    reminders::now_ms,
    saved::LocalBase,
    session_tests::{Bench, mock_server, open_for, user_id},
    unsent,
    uploads::Upload,
};

/// Le serveur refuse les messages qui ont ces textes, et toute réaction.
#[derive(Clone, Default)]
struct Refusing(Arc<Mutex<HashSet<String>>>);

/// Le temps que met un serveur lent à prendre un message.
const SLOW: Duration = Duration::from_millis(1500);

impl Refusing {
    async fn mount(server: &MatrixMockServer, bodies: &[&str]) -> Self {
        Self::mount_slow(server, bodies, Duration::ZERO).await
    }

    /// Ce qu'il accepte, il ne le dit qu'après ce délai.
    async fn mount_slow(server: &MatrixMockServer, bodies: &[&str], delay: Duration) -> Self {
        let refusing = Self(Arc::new(Mutex::new(bodies.iter().map(|body| (*body).to_owned()).collect())));
        let bodies = refusing.0.clone();
        Mock::given(method("PUT"))
            .and(path_regex(r"/send/"))
            .respond_with(move |request: &Request| {
                let body = text(request);
                if request.url.path().contains("/send/m.reaction/") || bodies.lock().unwrap().contains(&body) {
                    return ResponseTemplate::new(403)
                        .set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "refusé" }));
                }
                let id = request.url.path().rsplit('/').next().unwrap().replace(|c: char| !c.is_alphanumeric(), "");
                ResponseTemplate::new(200).set_body_json(json!({ "event_id": format!("${id}") })).set_delay(delay)
            })
            .mount(server.server())
            .await;
        refusing
    }

    fn accept_all(&self) {
        self.0.lock().unwrap().clear();
    }
}

fn text(request: &Request) -> String {
    let content: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    content["body"].as_str().unwrap_or_default().to_owned()
}

/// Les textes que le serveur a reçus, dans l'ordre.
async fn asked(server: &MatrixMockServer) -> Vec<String> {
    let requests = server.server().received_requests().await.unwrap();
    requests.iter().filter(|request| request.url.path().contains("/send/m.room.message/")).map(text).collect()
}

async fn until(what: &str, mut ready: impl AsyncFnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready().await {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn send(bench: &Bench, body: &str) {
    bench.service.clone().send_message(ROOM.into(), None, body.into(), None, Vec::new(), None).await.unwrap();
}

/// Les messages en échec dans le canal : identifiant de la ligne et texte.
async fn failed(bench: &Bench) -> Vec<(String, String)> {
    let timeline = bench.service.timeline(ROOM, None).await.unwrap();
    let items = timeline.items().await;
    items
        .iter()
        .filter_map(|item| Some((item.unique_id().0.clone(), item.as_event()?)))
        .filter(|(_, event)| matches!(event.send_state(), Some(EventSendState::SendingFailed { .. })))
        .map(|(id, event)| (id, event.content().as_message().unwrap().body().to_owned()))
        .collect()
}

async fn failed_texts(bench: &Bench) -> Vec<String> {
    failed(bench).await.into_iter().map(|(_, body)| body).collect()
}

/// La base de la session ouverte.
async fn base(bench: &Bench) -> LocalBase {
    let active = bench.service.active.lock().await;
    let active = active.as_ref().unwrap();
    LocalBase {
        client: active.client.clone(),
        store_dir: active.store_dir.clone(),
        passphrase: active.passphrase.clone(),
    }
}

/// Ferme l'app et la rouvre, sur la même base.
async fn relaunch(bench: &mut Bench) {
    bench.close_app().await;
    reopen(bench).await;
}

async fn reopen(bench: &mut Bench) {
    bench.reopen_app();
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
}

/// Un fichier de ce dossier contient ce texte.
fn on_disk(dir: &Path, text: &str) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() {
            return on_disk(&path, text);
        }
        // Un fichier peut disparaître entre-temps.
        std::fs::read(path).is_ok_and(|bytes| bytes.windows(text.len()).any(|window| window == text.as_bytes()))
    })
}

/// Le serveur finit par recevoir ces textes, et eux seuls. Sinon, l'échec dit ce qu'il a reçu.
async fn until_asked(server: &MatrixMockServer, expected: &[&str]) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let received = asked(server).await;
        if received == expected {
            return;
        }
        assert!(Instant::now() < deadline, "reçu {received:?}, attendu {expected:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Laisse le temps d'un envoi de trop.
async fn quiet() {
    tokio::time::sleep(Duration::from_millis(500)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apres_un_refus_les_suivants_partent() {
    let server = mock_server().await;
    let refusing = Refusing::mount(&server, &["un"]).await;
    let bench = session_with_room(&server).await;

    send(&bench, "un").await;
    until("« un » n'est pas en échec", async || failed_texts(&bench).await == ["un"]).await;
    send(&bench, "deux").await;
    send(&bench, "trois").await;
    until("les suivants ne partent pas", async || asked(&server).await.len() == 3).await;
    quiet().await;
    // Dans l'ordre, et « un » n'est pas redemandé.
    assert_eq!(asked(&server).await, ["un", "deux", "trois"]);
    assert_eq!(failed_texts(&bench).await, ["un"]);

    // Renvoyé, il part une fois, et n'est plus en échec.
    refusing.accept_all();
    let (id, _) = failed(&bench).await.remove(0);
    bench.service.resend_message(ROOM, None, &id).await.unwrap();
    until("« un » ne repart pas", async || asked(&server).await.len() == 4).await;
    until("« un » reste en échec", async || failed(&bench).await.is_empty()).await;
    assert_eq!(asked(&server).await[3], "un");
    assert!(bench.service.resend_message(ROOM, None, &id).await.is_err());
}

/// Écrits pendant que le précédent part encore : le refusé passe derrière eux aussi (#2038).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ecrits_pendant_un_envoi_ils_partent_aussi() {
    let server = mock_server().await;
    Refusing::mount_slow(&server, &["un"], SLOW).await;
    let bench = session_with_room(&server).await;
    send(&bench, "un").await;
    until("« un » n'est pas en échec", async || failed_texts(&bench).await == ["un"]).await;
    send(&bench, "deux").await;
    until("« deux » ne part pas", async || asked(&server).await.len() == 2).await;
    send(&bench, "trois").await;
    send(&bench, "quatre").await;
    until_asked(&server, &["un", "deux", "trois", "quatre"]).await;
    quiet().await;
    // Dans l'ordre, une fois chacun, et « un » reste à l'agent.
    assert_eq!(asked(&server).await, ["un", "deux", "trois", "quatre"]);
    assert_eq!(failed_texts(&bench).await, ["un"]);
}

/// Un refusé qui change de place a un instant l'air d'un envoi normal. La file relancée à cet
/// instant, par un autre message ou par la reprise du réseau, ne le renvoie pas (#2020).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deplace_il_ne_repart_pas_sans_l_agent() {
    for by_a_message in [true, false] {
        let server = mock_server().await;
        Refusing::mount(&server, &["un"]).await;
        let bench = session_with_room(&server).await;
        send(&bench, "un").await;
        until("« un » n'est pas en échec", async || failed_texts(&bench).await == ["un"]).await;
        let client = bench.service.client().await.unwrap();
        let requests = client.state_store().load_send_queue_requests(ROOM.try_into().unwrap()).await.unwrap();
        let (reached, resume) = unsent::stop_between_writes(requests[0].transaction_id.clone());
        send(&bench, "deux").await;
        tokio::time::timeout(Duration::from_secs(10), reached.notified()).await.expect("« un » n'est pas déplacé");
        let restart = async {
            if by_a_message {
                send(&bench, "trois").await;
            } else {
                bench.service.wake_all(&client).await;
            }
        };
        let ((), ()) = tokio::join!(restart, async {
            quiet().await;
            resume.notify_one();
        });
        let expected: &[&str] = if by_a_message { &["un", "deux", "trois"] } else { &["un", "deux"] };
        until_asked(&server, expected).await;
        quiet().await;
        assert_eq!(asked(&server).await, expected);
        assert_eq!(failed_texts(&bench).await, ["un"]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tous_refuses_chacun_n_est_demande_qu_une_fois() {
    let server = mock_server().await;
    Refusing::mount(&server, &["un", "deux", "trois"]).await;
    let bench = session_with_room(&server).await;
    for body in ["un", "deux", "trois"] {
        send(&bench, body).await;
    }
    until("un refus manque", async || failed(&bench).await.len() == 3).await;
    quiet().await;
    assert_eq!(asked(&server).await, ["un", "deux", "trois"]);
    assert_eq!(bench.emitted("notice").len(), 3, "{:?}", bench.emitted("notice"));

    // Supprimé, il quitte le canal ; les autres restent.
    let (id, _) = failed(&bench).await.into_iter().find(|(_, body)| body == "deux").unwrap();
    bench.service.discard_message(ROOM, None, &id).await.unwrap();
    until("« deux » est encore là", async || failed(&bench).await.len() == 2).await;
    quiet().await;
    assert_eq!(asked(&server).await.len(), 3);
    assert!(bench.service.discard_message(ROOM, None, &id).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_reaction_refusee_se_dit_et_ne_bloque_rien() {
    let server = mock_server().await;
    Refusing::mount(&server, &[]).await;
    let bench = session_with_room(&server).await;
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(<&RoomId>::try_from(ROOM).unwrap()).unwrap();
    let reaction = Raw::from_json_string(r#"{"m.relates_to":{}}"#.into()).unwrap();
    room.send_queue().send_raw(reaction, "m.reaction".into()).await.unwrap();
    send(&bench, "la suite").await;
    until("la réaction bloque la suite", async || asked(&server).await == ["la suite"]).await;
    let (waiting, _) = room.send_queue().subscribe().await.unwrap();
    assert!(waiting.iter().all(|echo| !format!("{:?}", echo.content).contains("m.reaction")), "{waiting:?}");
    assert_eq!(bench.emitted("notice"), [json!("Réaction non envoyée dans «\u{a0}Autre Membre\u{a0}».")]);
}

/// Une pièce jointe part hors de la file (`uploads.rs`) : refusée, au téléversement ou à l'envoi de
/// son message, l'erreur revient à la page et les messages écrits ensuite partent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_piece_jointe_refusee_ne_bloque_rien() {
    let server = mock_server().await;
    server.mock_authenticated_media_config().ok(10_000u32.into()).mount().await;
    Refusing::mount(&server, &["rapport.pdf"]).await;
    // Le premier fichier est refusé lui-même, le second est pris et son message est refusé.
    let uploads = AtomicUsize::new(0);
    Mock::given(method("POST"))
        .and(path_regex(r"/media/v3/upload$"))
        .respond_with(move |_: &Request| match uploads.fetch_add(1, Ordering::Relaxed) {
            0 => ResponseTemplate::new(413).set_body_json(json!({ "errcode": "M_TOO_LARGE", "error": "trop lourd" })),
            _ => ResponseTemplate::new(200).set_body_json(json!({ "content_uri": "mxc://example.org/rapport" })),
        })
        .mount(server.server())
        .await;
    let bench = session_with_room(&server).await;
    let store = bench.service.client().await.unwrap();
    let store = store.state_store();
    let mut expected = Vec::new();
    for refused in ["au téléversement", "à l'envoi du message"] {
        let upload = Upload {
            id: "envoi".into(),
            room_id: ROOM.into(),
            thread_root: None,
            name: "rapport.pdf".into(),
            mimetype: "application/pdf".into(),
            width: None,
            height: None,
            send_uncleaned: false,
            voice: None,
        };
        assert!(bench.service.clone().send_file(upload, b"%PDF-1.7".to_vec()).await.is_err(), "{refused}");
        assert!(store.load_send_queue_requests(ROOM.try_into().unwrap()).await.unwrap().is_empty(), "{refused}");
        if refused != "au téléversement" {
            expected.push("rapport.pdf");
        }
        for body in ["un", "deux"] {
            send(&bench, body).await;
            expected.push(body);
        }
        until(refused, async || asked(&server).await == expected).await;
    }
}

/// Bloqués par une ancienne version, ou l'app arrêtée au milieu d'un déplacement : au lancement,
/// la file repart et le message refusé est toujours là.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn au_lancement_la_file_repart_et_rien_n_est_perdu() {
    for put_back in [false, true] {
        let server = mock_server().await;
        Refusing::mount(&server, &["un"]).await;
        let mut bench = session_with_room(&server).await;
        send(&bench, "un").await;
        until("« un » n'est pas en échec", async || failed_texts(&bench).await == ["un"]).await;
        let room: &RoomId = ROOM.try_into().unwrap();
        {
            let base = base(&bench).await;
            unsent::stop_while_moving(&bench.service, &base, room, put_back).await;
            let left = base.client.state_store().load_send_queue_requests(room).await.unwrap();
            assert!(left.iter().all(|request| request.error.is_none()) && left.len() == usize::from(put_back));
        }
        // Un second lancement ne le double pas.
        for _ in 0..2 {
            relaunch(&mut bench).await;
            let client = bench.service.client().await.unwrap();
            let back = client.state_store().load_send_queue_requests(room).await.unwrap();
            assert_eq!(back.len(), 1);
            assert!(back[0].error.is_some(), "il repartirait seul");
            assert_eq!(failed_texts(&bench).await, ["un"]);
        }
        send(&bench, "deux").await;
        until("la suite ne part pas", async || asked(&server).await == ["un", "deux"]).await;
        assert_eq!(failed_texts(&bench).await, ["un"]);
        assert_eq!(bench.emitted("notice").len(), 1, "{:?}", bench.emitted("notice"));
    }
}

/// Pose une demande dans la file sans réveiller le SDK, comme une ancienne version l'y a laissée.
///
/// L'app doit être fermée : ouverte, elle relance ses files au bout de 2 s (`sending.rs`), et
/// enverrait une demande posée mais pas encore marquée refusée.
async fn left(client: &Client, id: &str, kind: &str, content: Value, hours: u64, refused: bool) {
    let store = client.state_store();
    let room: &RoomId = ROOM.try_into().unwrap();
    let content = SerializableEventContent::from_raw(Raw::new(&content).unwrap().cast_unchecked(), kind.into());
    let then = MilliSecondsSinceUnixEpoch((now_ms() - hours * 3_600_000).try_into().unwrap());
    store.save_send_queue_request(room, id.into(), then, content.into(), 0).await.unwrap();
    if refused {
        let error = QueueWedgeError::GenericApiError { msg: "refusé".into() };
        store.update_send_queue_request_status(room, id.into(), Some(error)).await.unwrap();
    }
}

/// Retenus derrière un refus par une ancienne version : au lancement, le message récent part, celui
/// de plus d'un jour attend l'agent, même quand c'est une réaction qui bloquait.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn au_lancement_un_message_trop_vieux_attend_l_agent() {
    let message = |body: &str| json!({ "msgtype": "m.text", "body": body });
    for (kind, content, kept) in [
        ("m.room.message", message("un"), vec!["un", "ancien"]),
        ("m.reaction", json!({ "m.relates_to": {} }), vec!["ancien"]),
    ] {
        let server = mock_server().await;
        Refusing::mount(&server, &[]).await;
        let mut bench = session_with_room(&server).await;
        {
            let client = bench.service.client().await.unwrap();
            bench.close_app().await;
            left(&client, "t0", kind, content, 30, true).await;
            left(&client, "t1", "m.room.message", message("ancien"), 25, false).await;
            left(&client, "t2", "m.room.message", message("récent"), 23, false).await;
        }
        reopen(&mut bench).await;
        until_asked(&server, &["récent"]).await;
        quiet().await;
        assert_eq!(asked(&server).await, ["récent"]);
        let mut failed = failed_texts(&bench).await;
        failed.sort_by_key(|body| body != "un");
        assert_eq!(failed, kept);
        // Le bandeau, une fois la page à l'écoute.
        until("rien n'est dit", async || !bench.emitted("notice").is_empty()).await;
        let told = bench.emitted("notice");
        assert_eq!(told.len(), 1, "{told:?}");
        let told = told[0].as_str().unwrap();
        assert!(told.contains("plus d’un jour") && told.contains("Autre Membre"), "{told}");
        assert_eq!(told.contains("Réaction non envoyée"), kind == "m.reaction", "{told}");
    }
}

/// Écrit hors ligne, sans refus devant lui : il part au retour du réseau, même tard.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn au_lancement_un_vieux_message_sans_refus_part() {
    let server = mock_server().await;
    Refusing::mount(&server, &[]).await;
    let mut bench = session_with_room(&server).await;
    {
        let client = bench.service.client().await.unwrap();
        bench.close_app().await;
        left(&client, "t1", "m.room.message", json!({ "msgtype": "m.text", "body": "hors ligne" }), 72, false).await;
    }
    reopen(&mut bench).await;
    until_asked(&server, &["hors ligne"]).await;
}

/// La copie du déplacement porte le texte : aucun fichier de la session, journal compris, ne le
/// montre, ni pendant ni après. Témoin : une valeur rangée sans chiffrement, elle, s'y lit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_deplace_ne_se_lit_pas_sur_le_disque() {
    const SECRET: &str = "texte-confidentiel";
    let server = mock_server().await;
    Refusing::mount(&server, &[SECRET]).await;
    let bench = session_with_room(&server).await;
    let base = base(&bench).await;
    let store = base.client.state_store();
    store.set_custom_value_no_read(b"temoin", b"valeur-temoin-en-clair".to_vec()).await.unwrap();
    assert!(on_disk(&base.store_dir, "valeur-temoin-en-clair"), "le témoin doit se lire");

    send(&bench, SECRET).await;
    until("pas en échec", async || failed_texts(&bench).await == [SECRET]).await;
    send(&bench, "suite").await;
    until("la suite ne part pas", async || asked(&server).await == [SECRET, "suite"]).await;
    assert!(!on_disk(&base.store_dir, SECRET), "lisible après le déplacement");

    until("la suite reste dans la file", async || {
        store.load_send_queue_requests(ROOM.try_into().unwrap()).await.unwrap().len() == 1
    })
    .await;
    unsent::stop_while_moving(&bench.service, &base, ROOM.try_into().unwrap(), false).await;
    assert!(!on_disk(&base.store_dir, SECRET), "lisible pendant le déplacement");
}
