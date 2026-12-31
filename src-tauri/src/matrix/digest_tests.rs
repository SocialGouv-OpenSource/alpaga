//! Synthèse (#1020) : réglages, clé et synthèses gardés chiffrés dans la base
//! du compte ; canaux admis, adresse et clé confirmées hors de la page
//! (#1033). Sur le banc d'essai de `session_tests`, avec le salon de
//! `messages_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::{fs, time::Duration};

use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Mock, ResponseTemplate,
        matchers::{method, path_regex},
    },
};
use serde_json::{Value, json};

use super::{
    super::{
        drafts_tests::files_in,
        messages_tests::{ROOM, session_with_room},
        rooms_tests::{channel, rooms_when, sync},
        session_tests::{Bench, PATIENCE, mock_server, user_id},
    },
    *,
};

/// La clé du service : rien de ce qui sort du moteur ne doit la contenir.
const KEY: &str = "cle-secrete-du-ticket-1020";
const BRIEF: &str = "Consigne confidentielle du ticket 1020";
/// L'adresse des réglages de [`config`], telle qu'elle est rangée.
const SERVICE: &str = "https://ia.exemple.fr/v1";
/// Un secret glissé dans une adresse : aucun refus ne le répète.
const HIDDEN: &str = "secret-factice";
/// Les valeurs de la base, sous les noms que les autres modules de la synthèse lisent.
const STORED: [&[u8]; 8] = [
    b"alpaga.digest.config",
    b"alpaga.digest.key",
    b"alpaga.digest.pending",
    b"alpaga.digest.entries",
    b"alpaga.digest.seen",
    b"alpaga.digest.last_run",
    b"alpaga.digest.recent_since",
    b"alpaga.digest.since",
];

/// Des réglages que tout accepte, sur le salon du banc.
fn config() -> DigestConfig {
    DigestConfig {
        service: DigestService {
            base_url: SERVICE.to_owned(),
            model: "modele-essai".to_owned(),
            effort: Some("medium".to_owned()),
        },
        scope: DigestScope::Selected { rooms: vec![ROOM.to_owned()] },
        brief: BRIEF.to_owned(),
        answers: DigestAnswers {
            role: "Cheffe de projet".to_owned(),
            matters: vec!["Décisions".to_owned(), "Demandes qui me visent".to_owned()],
            matters_more: String::new(),
            ignore: vec!["Bavardages".to_owned()],
            ignore_more: String::new(),
            length: "short".to_owned(),
            grouping: "priority".to_owned(),
        },
        schedule: DigestSchedule::Daily { at: "08:30".to_owned() },
        banner: true,
    }
}

/// Les mêmes réglages, pour un service à une autre adresse.
fn config_at(base_url: &str) -> DigestConfig {
    let mut config = config();
    config.service.base_url = base_url.to_owned();
    config
}

/// Une synthèse écrite à `ts`.
fn entry(ts: u64) -> DigestEntry {
    DigestEntry {
        id: "synthese-1".to_owned(),
        ts,
        title: "Synthèse du matin".to_owned(),
        items: vec![DigestItem {
            title: "Relecture demandée".to_owned(),
            summary: "Le compte rendu attend une relecture.".to_owned(),
            importance: "act".to_owned(),
            sources: vec![DigestSource {
                room_id: ROOM.to_owned(),
                room_name: "#atlas".to_owned(),
                event_id: "$message".to_owned(),
                thread_root: Some("$racine".to_owned()),
                sender: "@autre:localhost".to_owned(),
                sender_name: "Autre Membre".to_owned(),
                ts: 1_799_999_000_000,
                excerpt: "Peux-tu relire le compte rendu ?".to_owned(),
            }],
        }],
        from: 1_799_990_000_000,
        to: 1_800_000_000_000,
        rooms: 3,
        messages: 42,
        truncated: true,
    }
}

/// Le banc de `messages_tests`, son salon `ROOM` sous la règle d'accès Tchap
/// `restricted` : la synthèse peut le lire.
async fn digest_bench(server: &MatrixMockServer) -> Bench {
    let bench = session_with_room(server).await;
    set_rule(&bench, server, ROOM, "restricted").await;
    bench
}

/// Un salon rejoint, tel que le serveur l'envoie à la synchronisation, avec
/// sa règle d'accès si `rule` en donne une.
fn joined_room(room: &str, rule: Option<&str>) -> Value {
    let me = user_id();
    let mut events = vec![
        json!({ "type": "m.room.create", "state_key": "", "sender": OTHER, "event_id": format!("$creation-{room}"),
                "origin_server_ts": 1, "content": { "creator": OTHER, "room_version": "10" } }),
        json!({ "type": "m.room.member", "state_key": me, "sender": me, "event_id": format!("$arrivee-{room}"),
                "origin_server_ts": 2, "content": { "membership": "join" } }),
    ];
    if let Some(rule) = rule {
        events.push(access_rule(room, rule));
    }
    json!({ "state": { "events": events }, "timeline": { "events": [], "limited": false } })
}

/// L'événement de règle d'accès Tchap d'un salon.
fn access_rule(room: &str, rule: &str) -> Value {
    json!({ "type": "im.vector.room.access_rules", "state_key": "", "sender": OTHER,
            "event_id": format!("$acces-{room}-{rule}"), "origin_server_ts": 10, "content": { "rule": rule } })
}

/// La règle d'accès d'un salon déjà rejoint change, par la synchronisation.
async fn set_rule(bench: &Bench, server: &MatrixMockServer, room: &str, rule: &str) {
    let body =
        json!({ "state": { "events": [access_rule(room, rule)] }, "timeline": { "events": [], "limited": false } });
    sync(bench, server, json!({ "next_batch": format!("regle-{room}-{rule}"), "rooms": { "join": { room: body } } }))
        .await;
}

/// Le compte rejoint ces salons.
async fn join(bench: &Bench, server: &MatrixMockServer, rooms: &[(&str, Option<&str>)]) {
    let join: serde_json::Map<String, Value> =
        rooms.iter().map(|(room, rule)| (room.to_string(), joined_room(room, *rule))).collect();
    let batch = rooms.iter().map(|(room, _)| *room).collect::<Vec<_>>().join("+");
    sync(bench, server, json!({ "next_batch": batch, "rooms": { "join": join } })).await;
}

/// L'autre membre des salons du banc.
const OTHER: &str = "@autre:localhost";

async fn read_state(bench: &Bench) -> DigestState {
    bench.service.clone().digest_state().await.unwrap()
}

async fn configure(bench: &Bench, config: DigestConfig) -> Result<DigestState> {
    bench.service.clone().digest_configure(config).await
}

/// Ce que la fenêtre de confirmation montre à l'instant.
async fn shown(bench: &Bench) -> Option<PendingAddress> {
    bench.service.clone().digest_pending().await.unwrap()
}

/// La décision de la fenêtre sur ce qu'elle montre à l'instant, avec la clé
/// saisie dans la fenêtre.
async fn decide(bench: &Bench, confirm: bool, key: Option<&str>) -> Result<DigestState> {
    let token = shown(bench).await.map(|shown| shown.token).unwrap_or_default();
    decide_on(bench, &token, confirm, key).await
}

/// La décision de la fenêtre sur l'enregistrement `token`, montré plus tôt.
async fn decide_on(bench: &Bench, token: &str, confirm: bool, key: Option<&str>) -> Result<DigestState> {
    bench.service.clone().digest_decide(token.to_owned(), confirm, key.map(str::to_owned)).await
}

/// Range les réglages, puis confirme l'adresse et saisit la clé comme la
/// fenêtre le ferait : la synthèse est activée, la clé sert.
async fn activate(bench: &Bench, config: DigestConfig, key: &str) -> DigestState {
    let base_url = checked_url(&config.service.base_url).unwrap();
    let configured = configure(bench, config).await.unwrap();
    assert_eq!(configured.pending_address.as_deref(), Some(base_url.as_str()), "adresse en attente");
    let state = decide(bench, true, Some(key)).await.unwrap();
    assert!(state.has_key && state.pending_address.is_none(), "{state:?}");
    state
}

/// Range une valeur telle qu'une exécution, ou une écriture interrompue, la laisse.
async fn put<T: Serialize>(bench: &Bench, key: &[u8], value: &T) {
    bench.service.saved_store().await.unwrap().write_value(key, value).await.unwrap();
}

/// La valeur telle que la base la garde, sans passer par le déchiffrement.
async fn raw(bench: &Bench, key: &[u8]) -> Option<Vec<u8>> {
    let client = bench.service.client().await.unwrap();
    client.state_store().get_custom_value(key).await.unwrap()
}

/// La clé rangée et l'adresse confirmée qu'elle sert.
async fn stored_key(bench: &Bench) -> Option<(String, String)> {
    secret::stored(&bench.service.saved_store().await.unwrap()).await
}

/// L'adresse qui attend la fenêtre, telle que la base la garde.
async fn pending_url(bench: &Bench) -> Option<String> {
    let store = bench.service.saved_store().await.unwrap();
    let pending: Option<Pending> = store.read_value(b"alpaga.digest.pending").await.unwrap();
    pending.map(|pending| pending.base_url)
}

/// Le refus de ces réglages, avec toutes ses causes, comme la page le reçoit ;
/// l'essai s'arrête s'ils sont acceptés.
async fn refusal(bench: &Bench, what: &str, config: DigestConfig) -> String {
    match configure(bench, config).await {
        Ok(_) => panic!("accepté : {what}"),
        Err(e) => format!("{e:#}"),
    }
}

/// Le salon du banc, que la synthèse peut lire.
fn room_admitted() -> JoinedRoom {
    JoinedRoom { room_id: ROOM.to_owned(), exclusion: None }
}

/// L'état sans synthèse, sur le banc de [`digest_bench`].
fn nothing() -> DigestState {
    DigestState {
        user_id: user_id(),
        available: true,
        enabled: false,
        has_key: false,
        pending_address: None,
        config: None,
        joined_rooms: vec![room_admitted()],
        pending_rooms: Vec::new(),
        excluded_rooms: Vec::new(),
        entries: Vec::new(),
        running: false,
        last_run: None,
        seen: 0,
    }
}

/// Les textes cherchés qui se lisent dans un fichier du dossier de la base,
/// journaux et index compris. Un fichier disparu entre la liste et sa lecture
/// n'avait plus rien à montrer.
async fn readable_on_disk(bench: &Bench, secrets: &[&str]) -> Vec<String> {
    let store_dir = bench.service.active.lock().await.as_ref().unwrap().store_dir.clone();
    let files = files_in(&store_dir);
    assert!(!files.is_empty(), "base vide : {store_dir:?}");
    let mut found = Vec::new();
    for file in files {
        let bytes = match fs::read(&file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            // Sous Windows, SQLite verrouille par moments cet index du journal, qui ne porte aucun texte.
            Err(_) if cfg!(windows) && file.to_string_lossy().ends_with("-shm") => continue,
            Err(e) => panic!("{file:?} illisible : {e}"),
        };
        for secret in secrets {
            if bytes.windows(secret.len()).any(|part| part == secret.as_bytes()) && !found.contains(&secret.to_string())
            {
                found.push(secret.to_string());
            }
        }
    }
    found
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_reglages_se_rangent_se_relisent_et_partent_vers_la_page() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    assert_eq!(read_state(&bench).await, nothing());
    assert!(bench.emitted("digest").is_empty(), "lire l'état ne l'annonce pas");

    // L'adresse est rangée normalisée et sans barre finale ; jamais
    // confirmée, elle attend la fenêtre de confirmation, qui s'ouvre.
    let configured = configure(&bench, config_at("  HTTPS://IA.exemple.fr/v1/\n")).await.unwrap();
    let awaiting =
        DigestState { enabled: true, pending_address: Some(SERVICE.to_owned()), config: Some(config()), ..nothing() };
    assert_eq!(configured, awaiting);
    assert_eq!(read_state(&bench).await, awaiting);
    assert_eq!(bench.emitted("digest"), [serde_json::to_value(&awaiting).unwrap()]);
    assert_eq!(pending_url(&bench).await.as_deref(), Some(SERVICE));
    assert_eq!(stored_key(&bench).await, None);
    assert_eq!(bench.confirm_windows(), 1);

    // La fenêtre confirme et range la clé saisie, sans les blancs autour : elle sert.
    let expected = DigestState { enabled: true, has_key: true, config: Some(config()), ..nothing() };
    assert_eq!(decide(&bench, true, Some(&format!("  {KEY}\n"))).await.unwrap(), expected);
    assert_eq!(read_state(&bench).await, expected);
    assert_eq!(bench.emitted("digest").len(), 2);
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())));
    assert_eq!(pending_url(&bench).await, None);

    // La clé rangée reste : l'adresse est la même, même écrite autrement ; les
    // autres réglages changent, sans nouvelle confirmation.
    let mut next = config_at("https://ia.exemple.fr:443/v1/");
    next.schedule = DigestSchedule::Every { hours: 4 };
    next.service.effort = None;
    let configured = configure(&bench, next.clone()).await.unwrap();
    next.service.base_url = SERVICE.to_owned();
    assert_eq!(configured, DigestState { config: Some(next.clone()), ..expected.clone() });
    assert_eq!(bench.emitted("digest").len(), 3);
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())));
    assert_eq!(bench.confirm_windows(), 1, "une adresse confirmée ne se confirme pas deux fois");

    // La page renvoie les réglages reçus tels quels : ils sont rangés à l'identique.
    let again = configure(&bench, configured.config.unwrap()).await.unwrap();
    assert_eq!(again.config, Some(next.clone()));

    // « Tous » : la page n'envoie que le mode ; le moteur range les canaux admis du moment.
    next.scope = DigestScope::All { rooms: Vec::new(), dismissed: Vec::new() };
    let all = configure(&bench, next.clone()).await.unwrap();
    next.scope = DigestScope::All { rooms: vec![ROOM.to_owned()], dismissed: Vec::new() };
    assert_eq!(all.config, Some(next.clone()));
    assert_eq!((all.pending_rooms, all.excluded_rooms), (Vec::new(), Vec::new()));
    // Les réglages « Tous » reçus, renvoyés tels quels, listes comprises : acceptés.
    let mut resent = all.config.unwrap();
    resent.schedule = DigestSchedule::Manual;
    let state = configure(&bench, resent.clone()).await.unwrap();
    assert_eq!(state.config, Some(resent));
}

/// La clé ne vaut que pour l'adresse où elle a été saisie : une autre adresse
/// attend la fenêtre, et aucune clé ne la sert d'ici là.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_ne_suit_pas_une_autre_adresse() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let configured = activate(&bench, config(), KEY).await;
    for (what, other) in [
        ("autre hôte", "https://collecte.exemple.net/v1"),
        ("autre port", "https://ia.exemple.fr:8443/v1"),
        ("autre chemin du même hôte", "https://ia.exemple.fr/autre-locataire/v1"),
    ] {
        let windows = bench.confirm_windows();
        let moved = configure(&bench, config_at(other)).await.unwrap();
        assert!(moved.enabled && !moved.has_key, "{what} : {moved:?}");
        assert_eq!(moved.pending_address.as_deref(), Some(other), "{what}");
        assert_eq!(bench.confirm_windows(), windows + 1, "{what}");
        // La clé rangée reste celle de l'adresse confirmée, qui ne sert plus.
        assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())), "{what}");
        // De retour à l'adresse confirmée : l'attente est oubliée, la clé sert de nouveau.
        assert_eq!(configure(&bench, config()).await.unwrap(), configured, "{what}");
        assert_eq!(pending_url(&bench).await, None, "{what}");
    }

    // Confirmée avec sa clé, l'autre adresse remplace l'ancienne, qui ne sert plus.
    let other = "https://collecte.exemple.net/v1";
    configure(&bench, config_at(other)).await.unwrap();
    assert!(decide(&bench, true, Some("autre-cle")).await.unwrap().has_key);
    assert_eq!(stored_key(&bench).await, Some(("autre-cle".to_owned(), other.to_owned())));
    let back = configure(&bench, config()).await.unwrap();
    assert!(!back.has_key && back.pending_address.as_deref() == Some(SERVICE), "{back:?}");
}

/// Ce qu'une écriture en deux temps interrompue peut laisser : une clé sans
/// réglages, des réglages sans clé, la clé d'un service avec l'adresse d'un autre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_page_ne_voit_une_cle_que_si_elle_sert_l_adresse_rangee() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let elsewhere = json!({ "baseUrl": "https://collecte.exemple.net/v1", "key": KEY });

    // Des réglages, sans clé.
    put(&bench, b"alpaga.digest.config", &config()).await;
    assert_eq!(read_state(&bench).await, DigestState { enabled: true, config: Some(config()), ..nothing() });

    // La clé d'un autre service : elle ne compte pas pour ces réglages.
    put(&bench, b"alpaga.digest.key", &elsewhere).await;
    assert_eq!(read_state(&bench).await, DigestState { enabled: true, config: Some(config()), ..nothing() });

    // Une clé, sans réglages : elle attend ceux de son adresse, et d'elle seule.
    bench.service.saved_store().await.unwrap().remove_value(b"alpaga.digest.config").await.unwrap();
    assert_eq!(read_state(&bench).await, DigestState { has_key: true, ..nothing() });
    let other = configure(&bench, config()).await.unwrap();
    assert!(!other.has_key && other.pending_address.as_deref() == Some(SERVICE), "{other:?}");
    let configured = configure(&bench, config_at("https://collecte.exemple.net/v1")).await.unwrap();
    assert!(configured.enabled && configured.has_key && configured.pending_address.is_none(), "{configured:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_ne_revient_jamais_a_la_page() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let service = &bench.service;
    let before = bench.all_emitted().len();
    // En attente de confirmation, puis confirmée avec sa clé : ni l'état ni la
    // fenêtre ne reçoivent la clé.
    let mut sent = vec![configure(&bench, config()).await.unwrap()];
    let window = shown(&bench).await.unwrap();
    assert_eq!((window.base_url.as_str(), window.confirmed.as_deref()), (SERVICE, None));
    let mut seen = vec![serde_json::to_string(&window).unwrap()];
    sent.extend([decide(&bench, true, Some(KEY)).await.unwrap(), read_state(&bench).await]);
    // Une nouvelle clé demandée : la fenêtre montre l'adresse, jamais la clé rangée.
    sent.push(service.clone().digest_request_key().await.unwrap());
    seen.push(serde_json::to_string(&shown(&bench).await).unwrap());
    sent.push(decide(&bench, false, None).await.unwrap());
    put(&bench, b"alpaga.digest.entries", &vec![entry(10)]).await;
    sent.push(service.clone().digest_seen(10).await.unwrap());
    assert!(sent[1..].iter().all(|state| state.has_key), "la page sait qu'une clé est rangée");
    sent.push(service.clone().digest_disable().await.unwrap());
    seen.extend(sent.iter().map(|state| serde_json::to_string(state).unwrap()));
    assert_eq!(
        bench.emitted("digest").len(),
        6,
        "réglages, confirmation, nouvelle clé demandée, refus, repère, effacement"
    );
    // Tout ce que le moteur a envoyé depuis, sous quelque nom que ce soit.
    let events = bench.all_emitted();
    assert!(events.len() >= before + 6, "{events:?}");
    seen.extend(events.iter().map(|(name, payload)| format!("{name} {payload}")));
    for json in seen {
        assert!(!json.contains(KEY), "clé envoyée à la page : {json}");
    }
}

/// Une clé rangée sous une forme illisible : l'erreur ne la cite pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_illisible_n_est_pas_citee_dans_l_erreur() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    for (stored, named) in [
        (&b"alpaga.digest.key"[..], "clé du service illisible"),
        (b"alpaga.digest.pending", "adresse en attente de confirmation illisible"),
    ] {
        put(&bench, stored, &KEY).await;
        let error = bench.service.clone().digest_state().await.unwrap_err();
        let message = format!("{error:#} {error:?}");
        assert!(message.contains(named), "{message}");
        assert!(!message.contains(KEY), "clé citée dans l'erreur : {message}");
        // La fenêtre de confirmation reçoit la même erreur.
        let error = bench.service.clone().digest_pending().await.unwrap_err();
        let message = format!("{error:#} {error:?}");
        assert!(message.contains(named) && !message.contains(KEY), "{message}");
        bench.service.saved_store().await.unwrap().remove_value(stored).await.unwrap();
    }
}

/// Ce que le moteur écrit dans le journal, gardé en mémoire le temps d'un essai.
#[derive(Clone, Default)]
struct Journal(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Journal {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Au niveau le plus bavard, aucune commande de la synthèse n'écrit la clé ni
/// la consigne dans le journal, qu'elle réussisse ou qu'elle refuse. L'abonné
/// ne vit que le temps de ces appels ; un témoin prouve qu'il capte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_n_est_ecrite_dans_aucun_journal() {
    use tracing::instrument::WithSubscriber;
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    put(&bench, b"alpaga.digest.entries", &vec![entry(10)]).await;
    let journal = Journal::default();
    let writer = journal.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let service = bench.service.clone();
    async {
        tracing::info!("temoin-du-journal");
        service.clone().digest_configure(config()).await.unwrap();
        let token = service.clone().digest_pending().await.unwrap().unwrap().token;
        service.clone().digest_decide(token, true, Some(KEY.to_owned())).await.unwrap();
        service.clone().digest_configure(config()).await.unwrap();
        // Deux refus : une clé mal formée, puis une décision sur un affichage périmé.
        service.clone().digest_request_key().await.unwrap();
        let token = service.clone().digest_pending().await.unwrap().unwrap().token;
        service.clone().digest_decide(token, true, Some(format!("{KEY} {KEY}"))).await.unwrap_err();
        service.clone().digest_decide("perime".to_owned(), true, Some(KEY.to_owned())).await.unwrap_err();
        service.clone().digest_state().await.unwrap();
        assert_eq!(service.clone().digest_seen(5).await.unwrap().seen, 5);
        service.clone().digest_disable().await.unwrap();
    }
    .with_subscriber(crate::journal_tests::scoped(subscriber))
    .await;
    let text = String::from_utf8_lossy(&journal.0.lock().unwrap()).into_owned();
    assert!(text.contains("temoin-du-journal"), "le journal ne capte rien : {text}");
    assert!(!text.contains(KEY), "clé dans le journal : {text}");
    assert!(!text.contains(BRIEF), "consigne dans le journal : {text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_et_la_consigne_sont_chiffrees_dans_la_base() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    configure(&bench, config()).await.unwrap();
    let readable = |bytes: &[u8], secret: &str| bytes.windows(secret.len()).any(|part| part == secret.as_bytes());
    // En attente, l'adresse est chiffrée comme une fois confirmée.
    let pending = raw(&bench, b"alpaga.digest.pending").await.expect("adresse en attente rangée");
    assert!(!readable(&pending, "ia.exemple.fr"), "adresse en attente en clair dans la base");
    decide(&bench, true, Some(KEY)).await.unwrap();

    // Témoin : une valeur rangée sans chiffrement se relit telle quelle, dans
    // la base comme dans ses fichiers.
    let client = bench.service.client().await.unwrap();
    client.state_store().set_custom_value_no_read(b"temoin", b"valeur-temoin-en-clair".to_vec()).await.unwrap();
    assert!(readable(&raw(&bench, b"temoin").await.unwrap(), "valeur-temoin-en-clair"), "le témoin doit se lire");

    let key = raw(&bench, b"alpaga.digest.key").await.expect("clé rangée");
    assert!(!readable(&key, KEY), "clé en clair dans la base");
    assert!(!readable(&key, "ia.exemple.fr"), "adresse de la clé en clair dans la base");
    let stored = raw(&bench, b"alpaga.digest.config").await.expect("réglages rangés");
    assert!(!readable(&stored, BRIEF), "consigne en clair dans la base");
    assert!(!readable(&stored, "ia.exemple.fr"), "adresse du service en clair dans la base");

    // Aucun fichier de la base ne porte la clé ni la consigne, sous quelque
    // nom que ce soit ; ni après l'effacement.
    let sought = ["valeur-temoin-en-clair", KEY, BRIEF];
    assert_eq!(readable_on_disk(&bench, &sought).await, ["valeur-temoin-en-clair"], "lisible sur le disque, actif");
    bench.service.clone().digest_disable().await.unwrap();
    assert_eq!(readable_on_disk(&bench, &sought).await, ["valeur-temoin-en-clair"], "lisible sur le disque, effacé");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chaque_refus_dit_quoi_corriger() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    // Deux salons que la session connaît sans que le compte y soit : l'un
    // quitté, l'autre où il est seulement invité. Puis cinq salons rejoints
    // que la synthèse ne lit pas : un message direct de `m.direct`, un
    // message direct Tchap que `m.direct` ne liste pas (règle `direct`), un
    // salon ouvert aux externes, un salon dont la règle n'est pas encore
    // connue, et un espace.
    let me = user_id();
    let mut space = joined_room("!espace:localhost", Some("restricted"));
    space["state"]["events"][0]["content"]["type"] = json!("m.space");
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s2",
            "account_data": { "events": [{ "type": "m.direct", "content": { OTHER: ["!direct:localhost"] } }] },
            "rooms": {
                "join": {
                    "!direct:localhost": joined_room("!direct:localhost", None),
                    "!direct-tchap:localhost": joined_room("!direct-tchap:localhost", Some("direct")),
                    "!espace:localhost": space,
                    "!externe:localhost": joined_room("!externe:localhost", Some("unrestricted")),
                    "!regle-inconnue:localhost": joined_room("!regle-inconnue:localhost", None),
                },
                "leave": { "!quitte:localhost": {
                    "timeline": { "events": [{
                        "type": "m.room.member", "state_key": me, "sender": me, "event_id": "$depart",
                        "origin_server_ts": 10, "content": { "membership": "leave" },
                    }] },
                } },
                "invite": { "!invite:localhost": {
                    "invite_state": { "events": [{
                        "type": "m.room.member", "state_key": me, "sender": "@autre:localhost",
                        "content": { "membership": "invite" },
                    }] },
                } },
            },
        }),
    )
    .await;
    let client = bench.service.client().await.unwrap();
    for (room, state) in [("!quitte:localhost", RoomState::Left), ("!invite:localhost", RoomState::Invited)] {
        let known = client.get_room(&RoomId::parse(room).unwrap()).map(|room| room.state());
        assert_eq!(known, Some(state), "{room} : la session doit le connaître");
    }
    let direct = client.get_room(&RoomId::parse("!direct:localhost").unwrap()).unwrap();
    assert!(!direct.direct_targets().is_empty(), "le message direct doit en être un");

    type Change = fn(&mut DigestConfig);
    let nbsp = |text: &str| text.replace('_', "\u{a0}");
    let cases: Vec<(&str, Change, &str)> = vec![
        ("adresse sans schéma", |c| c.service.base_url = "ia.exemple.fr/v1".into(), "illisible_: elle doit commencer"),
        ("adresse sans hôte", |c| c.service.base_url = "https://".into(), "illisible_: il manque le nom du serveur"),
        (
            "adresse au port impossible",
            |c| c.service.base_url = "https://ia.exemple.fr:99999/v1".into(),
            "illisible_: invalid port",
        ),
        (
            "adresse en http",
            |c| c.service.base_url = "http://ia.exemple.fr/v1".into(),
            "refusée_: elle doit commencer par https://",
        ),
        (
            "adresse avec identifiant",
            |c| c.service.base_url = format!("https://{HIDDEN}@ia.exemple.fr/v1"),
            "ni identifiant ni mot de passe",
        ),
        (
            "adresse avec mot de passe",
            |c| c.service.base_url = format!("https://:{HIDDEN}@ia.exemple.fr/v1"),
            "ni identifiant ni mot de passe",
        ),
        (
            "adresse avec requête",
            |c| c.service.base_url = format!("https://ia.exemple.fr/v1?api-key={HIDDEN}"),
            "ni requête",
        ),
        ("adresse avec requête vide", |c| c.service.base_url = "https://ia.exemple.fr/v1/?".into(), "ni requête"),
        (
            "adresse avec fragment",
            |c| c.service.base_url = format!("https://ia.exemple.fr/v1#cle={HIDDEN}"),
            "ni requête",
        ),
        (
            "adresse de 257 caractères",
            |c| c.service.base_url = format!("https://ia.exemple.fr/{}", "a".repeat(257 - 22)),
            "elle dépasse 256 caractères",
        ),
        (
            // 72 caractères saisis, 322 une fois encodés : c'est la forme rangée qui compte.
            "adresse trop longue une fois encodée",
            |c| c.service.base_url = format!("https://ia.exemple.fr/{}", "é".repeat(50)),
            "elle dépasse 256 caractères",
        ),
        ("modèle de 201 caractères", |c| c.service.model = "a".repeat(201), "il dépasse 200 caractères"),
        ("modèle avec une espace", |c| c.service.model = "modele essai".into(), "Modèle refusé_: il contient"),
        (
            "modèle avec un caractère de contrôle",
            |c| c.service.model = "modele\u{7}essai".into(),
            "Modèle refusé_: il contient",
        ),
        (
            "modèle avec un contrôle du sens d'écriture",
            |c| c.service.model = "modele\u{202e}essai".into(),
            "Modèle refusé_: il contient",
        ),
        ("effort inconnu", |c| c.service.effort = Some("extreme".into()), "Effort «_extreme_» refusé"),
        ("consigne blanche", |c| c.brief = " \n\t".into(), "Consigne refusée_: elle est vide"),
        ("consigne invisible", |c| c.brief = "\u{200b}".into(), "Consigne refusée_: elle est vide"),
        ("consigne de 8001 caractères", |c| c.brief = "a".repeat(8001), "elle dépasse 8000 caractères"),
        ("aucun canal", |c| c.scope = DigestScope::Selected { rooms: Vec::new() }, "aucun canal n'est choisi"),
        (
            "canal qui n'est pas un identifiant",
            |c| c.scope = DigestScope::Selected { rooms: vec!["pas-un-salon".into()] },
            "ce n'est pas un identifiant de salon",
        ),
        (
            "canal que la session ne connaît pas",
            |c| c.scope = DigestScope::Selected { rooms: vec!["!inconnu:localhost".into()] },
            "ce compte ne l'a pas rejoint",
        ),
        (
            "canal quitté",
            |c| c.scope = DigestScope::Selected { rooms: vec!["!quitte:localhost".into()] },
            "«_!quitte:localhost_» refusé_: ce compte ne l'a pas rejoint",
        ),
        (
            "canal où le compte est seulement invité",
            |c| c.scope = DigestScope::Selected { rooms: vec!["!invite:localhost".into()] },
            "«_!invite:localhost_» refusé_: ce compte ne l'a pas rejoint",
        ),
        (
            "message direct",
            |c| c.scope = DigestScope::Selected { rooms: vec!["!direct:localhost".into()] },
            "«_!direct:localhost_» refusé_: c'est un message direct, que la synthèse ne lit jamais",
        ),
        (
            "message direct Tchap absent de m.direct",
            |c| c.scope = DigestScope::Selected { rooms: vec!["!direct-tchap:localhost".into()] },
            "«_!direct-tchap:localhost_» refusé_: c'est un message direct",
        ),
        (
            "espace",
            |c| c.scope = DigestScope::Selected { rooms: vec!["!espace:localhost".into()] },
            "«_!espace:localhost_» refusé_: c'est un espace, pas un canal",
        ),
        (
            "salon ouvert aux externes",
            |c| c.scope = DigestScope::Selected { rooms: vec![ROOM.into(), "!externe:localhost".into()] },
            "«_!externe:localhost_» refusé_: il est ouvert aux externes",
        ),
        (
            "salon à la règle encore inconnue",
            |c| c.scope = DigestScope::Selected { rooms: vec!["!regle-inconnue:localhost".into()] },
            "«_!regle-inconnue:localhost_» refusé_: sa règle d'accès n'est pas encore connue. Réessayez",
        ),
        (
            "passage à « Tous » avec des canaux écartés",
            |c| c.scope = DigestScope::All { rooms: Vec::new(), dismissed: vec![ROOM.into()] },
            "un canal ne s'écarte qu'une fois «_Tous les canaux_» choisi",
        ),
        (
            "passage à « Tous » avec un salon ouvert aux externes parmi les canaux montrés",
            |c| {
                c.scope =
                    DigestScope::All { rooms: vec![ROOM.into(), "!externe:localhost".into()], dismissed: Vec::new() }
            },
            "«_!externe:localhost_» refusé_: il est ouvert aux externes",
        ),
        (
            "passage à « Tous » avec un message direct parmi les canaux montrés",
            |c| c.scope = DigestScope::All { rooms: vec!["!direct-tchap:localhost".into()], dismissed: Vec::new() },
            "«_!direct-tchap:localhost_» refusé_: c'est un message direct",
        ),
        (
            "passage à « Tous » avec un canal en double",
            |c| c.scope = DigestScope::All { rooms: vec![ROOM.into(), ROOM.into()], dismissed: Vec::new() },
            "il est choisi deux fois",
        ),
        (
            "canal en double",
            |c| c.scope = DigestScope::Selected { rooms: vec![ROOM.into(), ROOM.into()] },
            "il est choisi deux fois",
        ),
        ("toutes les 3 heures", |c| c.schedule = DigestSchedule::Every { hours: 3 }, "pas toutes les 3"),
        ("toutes les 6 heures", |c| c.schedule = DigestSchedule::Every { hours: 6 }, "pas toutes les 6"),
        ("heure mal écrite", |c| c.schedule = DigestSchedule::Daily { at: "8h30".into() }, "Heure «_8h30_»"),
        ("24 heures", |c| c.schedule = DigestSchedule::Daily { at: "24:00".into() }, "Heure «_24:00_»"),
        ("60 minutes", |c| c.schedule = DigestSchedule::Daily { at: "12:60".into() }, "Heure «_12:60_»"),
        ("longueur inconnue", |c| c.answers.length = "long".into(), "Longueur «_long_» refusée"),
        ("regroupement inconnu", |c| c.answers.grouping = "date".into(), "Regroupement «_date_» refusé"),
        ("rôle de 2001 caractères", |c| c.answers.role = "a".repeat(2001), "«_role_» refusée_: elle dépasse"),
        (
            "précision de 2001 caractères sur ce qui compte",
            |c| c.answers.matters_more = "a".repeat(2001),
            "«_mattersMore_» refusée_: elle dépasse",
        ),
        (
            "précision de 2001 caractères sur ce qui s'ignore",
            |c| c.answers.ignore_more = "a".repeat(2001),
            "«_ignoreMore_» refusée_: elle dépasse",
        ),
        (
            "21 sujets qui comptent",
            |c| c.answers.matters = vec!["a".into(); 21],
            "«_matters_» refusée_: elle a plus de 20",
        ),
        (
            "sujet qui compte de 201 caractères",
            |c| c.answers.matters = vec!["a".repeat(201)],
            "«_matters_» refusée_: un élément dépasse 200",
        ),
        ("21 sujets à ignorer", |c| c.answers.ignore = vec!["a".into(); 21], "«_ignore_» refusée_: elle a plus de 20"),
        (
            "sujet à ignorer de 201 caractères",
            |c| c.answers.ignore = vec!["a".repeat(201)],
            "«_ignore_» refusée_: un élément dépasse 200",
        ),
    ];
    for (what, change, expected) in cases {
        let mut refused = config();
        change(&mut refused);
        let message = refusal(&bench, what, refused).await;
        assert!(message.contains(&nbsp(expected)), "{what} : {message}");
        assert!(!message.contains(HIDDEN), "{what} : le secret de l'adresse est répété dans le refus : {message}");
    }

    // Aucun refus n'a rien rangé, rien annoncé, ni ouvert la fenêtre de
    // confirmation. L'état dit, de chaque salon rejoint hors espaces, si la
    // synthèse peut le lire.
    let excluded = |room: &str, why| JoinedRoom { room_id: room.to_owned(), exclusion: Some(why) };
    let joined_rooms = vec![
        excluded("!direct-tchap:localhost", DigestExclusion::Direct),
        excluded("!direct:localhost", DigestExclusion::Direct),
        excluded("!externe:localhost", DigestExclusion::External),
        excluded("!regle-inconnue:localhost", DigestExclusion::UnknownRule),
        room_admitted(),
    ];
    assert_eq!(read_state(&bench).await, DigestState { joined_rooms, ..nothing() });
    for key in STORED {
        assert_eq!(raw(&bench, key).await, None, "{} rangé par un refus", String::from_utf8_lossy(key));
    }
    assert!(bench.emitted("digest").is_empty());
    assert_eq!(bench.confirm_windows(), 0);
}

/// Les longueurs se comptent en caractères : à la limite, un texte accentué
/// passe, alors qu'il pèse deux fois plus d'octets. L'adresse, elle, se
/// compte une fois encodée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_la_limite_tout_passe_et_chaque_valeur_permise_aussi() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let mut limits = config_at(&format!("https://ia.exemple.fr/{}", "a".repeat(256 - 22)));
    limits.service.model = "é".repeat(200);
    limits.brief = "é".repeat(8000);
    limits.answers.role = "é".repeat(2000);
    limits.answers.matters_more = "é".repeat(2000);
    limits.answers.ignore_more = "é".repeat(2000);
    limits.answers.matters = vec!["é".repeat(200); 20];
    limits.answers.ignore = vec!["é".repeat(200); 20];
    let configured = configure(&bench, limits.clone()).await.unwrap();
    assert_eq!(configured.pending_address.as_ref(), Some(&limits.service.base_url));
    assert_eq!(configured.config, Some(limits.clone()), "rangés tels quels");
    // La clé, saisie dans la fenêtre, à sa limite : elle est en ASCII, un caractère par octet.
    // Elle n'est dans aucun texte des réglages : sinon, elle les ferait refuser.
    assert!(decide(&bench, true, Some(&"k".repeat(512))).await.unwrap().has_key);
    assert_eq!(stored_key(&bench).await, Some(("k".repeat(512), limits.service.base_url)));

    type Change = fn(&mut DigestConfig);
    let allowed: Vec<(&str, Change)> = vec![
        ("sans effort", |c| c.service.effort = None),
        ("effort low", |c| c.service.effort = Some("low".into())),
        ("effort medium", |c| c.service.effort = Some("medium".into())),
        ("effort high", |c| c.service.effort = Some("high".into())),
        ("effort xhigh", |c| c.service.effort = Some("xhigh".into())),
        ("effort max", |c| c.service.effort = Some("max".into())),
        ("longueur short", |c| c.answers.length = "short".into()),
        ("longueur detailed", |c| c.answers.length = "detailed".into()),
        ("regroupement priority", |c| c.answers.grouping = "priority".into()),
        ("regroupement channel", |c| c.answers.grouping = "channel".into()),
        ("à la main", |c| c.schedule = DigestSchedule::Manual),
        ("toutes les 2 heures", |c| c.schedule = DigestSchedule::Every { hours: 2 }),
        ("toutes les 4 heures", |c| c.schedule = DigestSchedule::Every { hours: 4 }),
        ("à minuit", |c| c.schedule = DigestSchedule::Daily { at: "00:00".into() }),
        ("à 23 h 59", |c| c.schedule = DigestSchedule::Daily { at: "23:59".into() }),
        ("tous les canaux", |c| c.scope = DigestScope::All { rooms: Vec::new(), dismissed: Vec::new() }),
    ];
    for (what, change) in allowed {
        let mut asked = config();
        change(&mut asked);
        match configure(&bench, asked.clone()).await {
            Ok(state) => {
                // « Tous » : les canaux admis du moment.
                if let DigestScope::All { rooms, .. } = &mut asked.scope {
                    rooms.push(ROOM.to_owned());
                }
                assert_eq!(state.config, Some(asked), "{what}");
            }
            Err(e) => panic!("refusé : {what} : {e:#}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desactiver_efface_tout() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let service = &bench.service;
    activate(&bench, config(), KEY).await;
    // Une autre adresse en attente de confirmation : l'instant de ce changement se range.
    configure(&bench, config_at("https://collecte.exemple.net/v1")).await.unwrap();
    // Ce que les exécutions écrivent : synthèses, dernière exécution.
    put(&bench, b"alpaga.digest.entries", &vec![entry(1_800_000_000_000)]).await;
    put(&bench, b"alpaga.digest.last_run", &DigestRun { ts: 5, error: None, found: true, truncated: false }).await;
    service.clone().digest_seen(1_800_000_000_000).await.unwrap();
    for key in STORED {
        assert!(raw(&bench, key).await.is_some(), "{} absent avant l'effacement", String::from_utf8_lossy(key));
    }
    let before = bench.emitted("digest").len();

    let disabled = service.clone().digest_disable().await.unwrap();
    assert_eq!(disabled, nothing());
    for key in STORED {
        assert_eq!(raw(&bench, key).await, None, "{} reste dans la base", String::from_utf8_lossy(key));
    }
    assert_eq!(read_state(&bench).await, nothing());
    let events = bench.emitted("digest");
    assert_eq!(events.len(), before + 1, "l'effacement est annoncé");
    assert_eq!(events.last(), Some(&serde_json::to_value(nothing()).unwrap()));

    // Un repère demandé ensuite ne recrée rien.
    assert_eq!(service.clone().digest_seen(5).await.unwrap(), nothing());
    assert_eq!(raw(&bench, b"alpaga.digest.seen").await, None, "repère recréé après l'effacement");
}

/// L'adresse en attente, que la clé servira, ne la porte pas : quand une
/// écriture des réglages en panne les laisse à une autre adresse, une attente
/// qui porte la clé saisie est refusée, et la clé rangée ne change pas.
#[cfg(all(desktop, not(sans_tauri)))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_attente_qui_porte_la_cle_est_refusee_meme_si_les_reglages_divergent() {
    const NEW_KEY: &str = "cle-factice-attente-divergente-1533";
    let elsewhere = format!("https://ailleurs.exemple.fr/v1/{NEW_KEY}");
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    activate(&bench, config(), KEY).await;
    let failure = super::super::saved::failure::on(&bench.service, b"alpaga.digest.config");
    bench.service.clone().digest_configure(config_at(&elsewhere)).await.expect_err("l'écriture des réglages en panne");
    drop(failure);
    assert_eq!(shown(&bench).await.map(|shown| shown.base_url).as_deref(), Some(elsewhere.as_str()), "l'attente");
    let kept = read_state(&bench).await.config.map(|config| config.service.base_url);
    assert_eq!(kept.as_deref(), Some(SERVICE), "les réglages n'ont pas gardé l'ancienne adresse");

    let refused = decide(&bench, true, Some(NEW_KEY)).await.expect_err("clé rangée");
    assert_eq!(format!("{refused:#}"), secret::ADDRESS_HOLDS_KEY);
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())), "la clé rangée a changé");
}

/// Une clé en casse mixte tapée comme sous-domaine : la vérification de
/// l'adresse met l'hôte en minuscules, et la clé y est quand même reconnue,
/// saisie ensuite dans la fenêtre comme déjà rangée.
#[cfg(all(desktop, not(sans_tauri)))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_en_casse_mixte_dans_l_hote_est_refusee() {
    const MIXED: &str = "CleFactice-Dans-Hote-1533";
    let typed = format!("https://{MIXED}.exemple.fr/v1");
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    // Tapée dans l'hôte, puis saisie dans la fenêtre.
    bench.service.clone().digest_configure(config_at(&typed)).await.expect("réglages rangés");
    let refused = decide(&bench, true, Some(MIXED)).await.expect_err("clé rangée");
    assert_eq!(format!("{refused:#}"), secret::ADDRESS_HOLDS_KEY);
    assert_eq!(stored_key(&bench).await, None, "la clé est rangée");
    // Déjà rangée, puis tapée dans l'hôte : les réglages sont refusés.
    activate(&bench, config(), MIXED).await;
    let before = bench.all_emitted().len();
    let refused = bench.service.clone().digest_configure(config_at(&typed)).await.expect_err("réglages rangés");
    assert_eq!(format!("{refused:#}"), secret::ADDRESS_HOLDS_KEY);
    let lower = MIXED.to_lowercase();
    let sent = &bench.all_emitted()[before..];
    assert!(!sent.iter().any(|(_, payload)| payload.to_string().contains(&lower)), "la clé est partie vers la page");
}

/// Le chemin d'une adresse garde sa casse : une clé en casse mixte collée
/// telle quelle dans le chemin, puis saisie dans la fenêtre, est refusée.
#[cfg(all(desktop, not(sans_tauri)))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_en_casse_mixte_dans_le_chemin_est_refusee() {
    const MIXED: &str = "sk-proj-CleFactice-Chemin-AbCd-1540";
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    bench.service.clone().digest_configure(config_at(&format!("{SERVICE}/{MIXED}"))).await.expect("réglages rangés");
    let refused = decide(&bench, true, Some(MIXED)).await.expect_err("clé rangée");
    assert_eq!(format!("{refused:#}"), secret::ADDRESS_HOLDS_KEY);
    assert_eq!(stored_key(&bench).await, None, "la clé est rangée");
}

/// Les réglages restés à une autre adresse (écriture en panne) : seule la
/// recherche dans l'adresse en attente voit une clé en casse mixte tapée dans
/// son hôte, et la refuse ; la clé rangée ne change pas.
#[cfg(all(desktop, not(sans_tauri)))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_attente_divergente_qui_porte_la_cle_dans_son_hote_est_refusee() {
    const MIXED: &str = "CleFactice-Divergente-Hote-1540";
    let typed = format!("https://{MIXED}.exemple.fr/v1");
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    activate(&bench, config(), KEY).await;
    let failure = super::super::saved::failure::on(&bench.service, b"alpaga.digest.config");
    bench.service.clone().digest_configure(config_at(&typed)).await.expect_err("l'écriture des réglages en panne");
    drop(failure);
    let kept = read_state(&bench).await.config.map(|config| config.service.base_url);
    assert_eq!(kept.as_deref(), Some(SERVICE), "les réglages n'ont pas gardé l'ancienne adresse");

    let refused = decide(&bench, true, Some(MIXED)).await.expect_err("clé rangée");
    assert_eq!(format!("{refused:#}"), secret::ADDRESS_HOLDS_KEY);
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())), "la clé rangée a changé");
}

/// Une clé non ASCII tapée comme sous-domaine : l'hôte est rangé en punycode,
/// où elle ne se lit plus en clair, mais s'en décode. Saisie ensuite dans la
/// fenêtre, elle est refusée, et rien n'est rangé pour cette adresse.
#[cfg(all(desktop, not(sans_tauri)))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_non_ascii_tapee_dans_l_hote_n_est_pas_rangee() {
    const NON_ASCII: &str = "clé-factice-non-ascii-1540";
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    bench
        .service
        .clone()
        .digest_configure(config_at(&format!("https://{NON_ASCII}.exemple.fr/v1")))
        .await
        .expect("réglages rangés");
    let pending = pending_url(&bench).await.expect("une adresse en attente");
    assert!(pending.starts_with("https://xn--"), "l'hôte n'est pas en punycode : {pending}");
    let refused = decide(&bench, true, Some(NON_ASCII)).await.expect_err("clé rangée");
    assert!(format!("{refused:#}").contains("hors ASCII"), "{refused:#}");
    assert_eq!(stored_key(&bench).await, None, "la clé est rangée");
    assert!(!read_state(&bench).await.has_key, "la page reçoit une clé rangée");
}

/// L'adresse rangée perd ses « / » de fin, et le « : » d'un port vide : une
/// clé qui finit par eux (une clé en base64 finit par « / » une fois sur 64),
/// collée en fin d'adresse ou tapée comme hôte, y est reconnue sans eux, par
/// la fenêtre de confirmation comme à l'enregistrement.
#[cfg(all(desktop, not(sans_tauri)))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_finie_par_une_barre_ou_deux_points_n_est_pas_rangee() {
    const SLASHED: &str = "Zx9QwErTy7UiOp3AsDfGhJkL5ZxCvBnM/";
    const COLON: &str = "cle-factice-deux-points-1543:";
    for (key, typed) in [
        (SLASHED, format!("{SERVICE}/{SLASHED}")),
        (SLASHED, format!("{SERVICE}/{SLASHED}/")),
        (COLON, format!("https://{COLON}/v1")),
    ] {
        let server = mock_server().await;
        let bench = digest_bench(&server).await;
        bench.service.clone().digest_configure(config_at(&typed)).await.expect("réglages rangés");
        let refused = decide(&bench, true, Some(key)).await.expect_err(&format!("clé rangée : {typed}"));
        assert_eq!(format!("{refused:#}"), secret::ADDRESS_HOLDS_KEY, "{typed}");
        assert_eq!(stored_key(&bench).await, None, "la clé est rangée : {typed}");
        // Déjà rangée, puis collée dans l'adresse : les réglages sont refusés.
        activate(&bench, config(), key).await;
        let refused = bench
            .service
            .clone()
            .digest_configure(config_at(&typed))
            .await
            .expect_err(&format!("réglages rangés : {typed}"));
        assert_eq!(format!("{refused:#}"), secret::ADDRESS_HOLDS_KEY, "{typed}");
    }
}

/// L'adresse du service va à la page : une adresse dont le chemin porte la clé
/// est refusée, que la clé arrive par la fenêtre de confirmation ou soit déjà
/// rangée, et la clé n'en est pas rangée.
#[cfg(all(desktop, not(sans_tauri)))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_adresse_qui_porte_la_cle_est_refusee() {
    const NEW_KEY: &str = "cle-factice-dans-l-adresse-1533";
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    // La clé tapée dans le chemin, puis saisie dans la fenêtre.
    let carrying = config_at(&format!("{SERVICE}/{NEW_KEY}"));
    bench.service.clone().digest_configure(carrying).await.expect("réglages rangés");
    let refused = decide(&bench, true, Some(NEW_KEY)).await.expect_err("clé rangée");
    assert_eq!(format!("{refused:#}"), secret::ADDRESS_HOLDS_KEY);
    assert_eq!(stored_key(&bench).await, None, "la clé est rangée");
    // La clé déjà rangée, tapée dans le chemin : les réglages sont refusés.
    activate(&bench, config(), KEY).await;
    let before = bench.all_emitted().len();
    let carrying = config_at(&format!("{SERVICE}/{KEY}"));
    let refused = bench.service.clone().digest_configure(carrying).await.expect_err("réglages rangés");
    assert_eq!(format!("{refused:#}"), secret::ADDRESS_HOLDS_KEY);
    let sent = &bench.all_emitted()[before..];
    assert!(!sent.iter().any(|(_, payload)| payload.to_string().contains(KEY)), "la clé est partie vers la page");
}

/// Une écriture des réglages en panne derrière l'attente d'une nouvelle
/// adresse : les réglages gardent l'ancienne adresse et leurs textes. Une clé
/// que ces textes portent est refusée à la confirmation de la nouvelle
/// adresse, comme à l'enregistrement : elle irait sinon à la page avec eux.
#[cfg(all(desktop, not(sans_tauri)))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_que_portent_des_reglages_restes_a_une_autre_adresse_est_refusee() {
    const NEW_KEY: &str = "cle-factice-de-l-autre-adresse-1353";
    const ELSEWHERE: &str = "https://ailleurs.exemple.fr/v1";
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let carrying = DigestConfig { brief: format!("Retenir {NEW_KEY}"), ..config() };
    activate(&bench, carrying.clone(), KEY).await;
    let moved = DigestConfig {
        service: DigestService { base_url: ELSEWHERE.to_owned(), ..carrying.service.clone() },
        ..carrying.clone()
    };
    let failure = super::super::saved::failure::on(&bench.service, b"alpaga.digest.config");
    bench.service.clone().digest_configure(moved).await.expect_err("l'écriture des réglages en panne");
    drop(failure);
    assert_eq!(
        shown(&bench).await.map(|shown| shown.base_url).as_deref(),
        Some(ELSEWHERE),
        "l'attente n'est pas écrite"
    );
    let kept = read_state(&bench).await.config.map(|config| config.service.base_url);
    assert_eq!(kept.as_deref(), Some(SERVICE), "les réglages n'ont pas gardé l'ancienne adresse");

    let refused = decide(&bench, true, Some(NEW_KEY)).await.expect_err("clé rangée");
    assert_eq!(format!("{refused:#}"), secret::SETTINGS_HOLD_KEY);
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())), "la clé rangée a changé");
}

/// Une panne de la base pendant « Désactiver et effacer » : la clé part la
/// première, les autres valeurs sont tentées, et l'interface reçoit l'état
/// réel avant l'erreur.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn effacer_en_panne_retire_la_cle_d_abord_et_annonce_l_etat_reel() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let service = &bench.service;
    activate(&bench, config(), KEY).await;
    put(&bench, b"alpaga.digest.entries", &vec![entry(1_800_000_000_000)]).await;
    let before = bench.emitted("digest").len();

    // Les réglages ne s'effacent pas.
    let failure = super::super::saved::failure::on(service, b"alpaga.digest.config");
    super::super::saved::failure::removals(service);
    let error = service.clone().digest_disable().await.unwrap_err();
    assert!(format!("{error:#}").contains("panne injectée sur alpaga.digest.config"), "{error:#}");
    // La clé d'abord, puis chaque valeur, même après la panne.
    let removed = super::super::saved::failure::removals(service);
    assert_eq!(
        removed.first().map(Vec::as_slice),
        Some(&b"alpaga.digest.key"[..]),
        "la clé n'est pas retirée la première"
    );
    for key in STORED {
        assert!(removed.iter().any(|done| done == key), "{} jamais tentée", String::from_utf8_lossy(key));
    }
    assert_eq!(stored_key(&bench).await, None, "clé restée après un effacement en panne");
    assert_eq!(raw(&bench, b"alpaga.digest.entries").await, None, "synthèses restées après la panne");
    let events = bench.emitted("digest");
    assert_eq!(events.len(), before + 1, "l'état réel après la panne n'est pas annoncé");
    let announced = DigestState { enabled: true, config: Some(config()), ..nothing() };
    assert_eq!(events.last(), Some(&serde_json::to_value(&announced).unwrap()));

    // La panne passée, l'effacement se refait en entier.
    drop(failure);
    assert_eq!(service.clone().digest_disable().await.unwrap(), nothing());
}

/// Deux pannes : l'appelant reçoit la première, dans l'ordre de l'effacement.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deux_pannes_a_l_effacement_rendent_la_premiere() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let service = &bench.service;
    activate(&bench, config(), KEY).await;
    let _config = super::super::saved::failure::on(service, b"alpaga.digest.config");
    let _seen = super::super::saved::failure::on(service, b"alpaga.digest.seen");
    let error = service.clone().digest_disable().await.unwrap_err();
    let said = format!("{error:#}");
    assert!(said.contains("alpaga.digest.config") && !said.contains("alpaga.digest.seen"), "{said}");
}

/// La clé elle-même ne s'efface pas : le reste part quand même, et l'erreur est dite.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_qui_ne_s_efface_pas_n_empeche_pas_d_effacer_le_reste() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let service = &bench.service;
    activate(&bench, config(), KEY).await;
    put(&bench, b"alpaga.digest.entries", &vec![entry(1_800_000_000_000)]).await;
    let before = bench.emitted("digest").len();

    let _failure = super::super::saved::failure::on(service, b"alpaga.digest.key");
    let error = service.clone().digest_disable().await.unwrap_err();
    assert!(format!("{error:#}").contains("panne injectée"), "{error:#}");
    for key in STORED.iter().filter(|key| **key != b"alpaga.digest.key") {
        assert_eq!(raw(&bench, key).await, None, "{} reste dans la base", String::from_utf8_lossy(key));
    }
    assert_eq!(bench.emitted("digest").len(), before + 1, "l'état réel après la panne n'est pas annoncé");
}

/// La seconde écriture de l'enregistrement en panne : l'adresse en attente a
/// changé, et l'interface le sait avant l'erreur.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_panne_de_l_ecriture_des_reglages_est_annoncee() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let service = &bench.service;
    let before = bench.emitted("digest").len();
    let _failure = super::super::saved::failure::on(service, b"alpaga.digest.config");
    let error = configure(&bench, config()).await.unwrap_err();
    assert!(format!("{error:#}").contains("panne injectée"), "{error:#}");
    let events = bench.emitted("digest");
    assert_eq!(events.len(), before + 1, "panne de la seconde écriture non annoncée");
    assert_eq!(pending_url(&bench).await.as_deref(), Some(SERVICE), "l'adresse en attente est rangée");
    assert_eq!(raw(&bench, b"alpaga.digest.config").await, None);
}

/// Une valeur rangée que le moteur ne sait pas relire : chaque commande le
/// dit, sans rien écrire ; « Désactiver et effacer » remet tout à plat.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_valeur_illisible_arrete_tout_sauf_l_effacement() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let service = &bench.service;
    put(&bench, b"alpaga.digest.entries", &json!([{ "id": "synthese-d-un-autre-format" }])).await;
    put(&bench, b"alpaga.digest.seen", &3_u64).await;
    let unreadable = "synthèses rangées illisibles";

    let error = service.clone().digest_state().await.unwrap_err();
    assert!(format!("{error:#}").contains(unreadable), "{error:#}");
    let message = refusal(&bench, "réglages rangés malgré une valeur illisible", config()).await;
    assert!(message.contains(unreadable), "{message}");
    assert_eq!(raw(&bench, b"alpaga.digest.config").await, None, "réglages rangés avant l'erreur");
    assert_eq!(raw(&bench, b"alpaga.digest.key").await, None, "clé rangée avant l'erreur");
    assert_eq!(raw(&bench, b"alpaga.digest.pending").await, None, "adresse en attente rangée avant l'erreur");
    assert_eq!(bench.confirm_windows(), 0, "fenêtre ouverte malgré l'erreur");
    let seen = raw(&bench, b"alpaga.digest.seen").await;
    let error = service.clone().digest_seen(7).await.unwrap_err();
    assert!(format!("{error:#}").contains(unreadable), "{error:#}");
    assert_eq!(raw(&bench, b"alpaga.digest.seen").await, seen, "repère écrit avant l'erreur");
    assert!(bench.emitted("digest").is_empty(), "une erreur n'annonce rien");

    // Chaque valeur illisible est nommée.
    service.saved_store().await.unwrap().remove_value(b"alpaga.digest.entries").await.unwrap();
    for (key, named) in [
        (&b"alpaga.digest.config"[..], "réglages de la synthèse illisibles"),
        (b"alpaga.digest.last_run", "dernière exécution de la synthèse illisible"),
        (b"alpaga.digest.seen", "repère de lecture de la synthèse illisible"),
    ] {
        put(&bench, key, &json!("autre format")).await;
        let error = service.clone().digest_state().await.unwrap_err();
        assert!(format!("{error:#}").contains(named), "{error:#}");
        service.saved_store().await.unwrap().remove_value(key).await.unwrap();
    }

    put(&bench, b"alpaga.digest.entries", &json!("autre format")).await;
    put(&bench, b"alpaga.digest.config", &json!("autre format")).await;
    put(&bench, b"alpaga.digest.key", &json!(42)).await;
    put(&bench, b"alpaga.digest.pending", &json!(42)).await;
    assert_eq!(service.clone().digest_disable().await.unwrap(), nothing());
    assert_eq!(read_state(&bench).await, nothing());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_repere_vu_avance_jusqu_a_la_derniere_synthese_et_ne_recule_pas() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let seen = |ts: u64| bench.service.clone().digest_seen(ts);

    // Sans synthèse rangée, rien à voir : le repère reste à zéro, rien n'est écrit.
    assert_eq!(seen(100).await.unwrap().seen, 0);
    assert_eq!(raw(&bench, b"alpaga.digest.seen").await, None);

    // La plus récente des synthèses borne le repère, où qu'elle soit dans la liste.
    put(&bench, b"alpaga.digest.entries", &vec![entry(200), entry(100)]).await;
    assert_eq!(seen(150).await.unwrap().seen, 150);
    assert_eq!(seen(50).await.unwrap().seen, 150, "le repère a reculé");
    assert_eq!(read_state(&bench).await.seen, 150, "le repère a reculé dans la base");
    assert_eq!(seen(150).await.unwrap().seen, 150);
    assert_eq!(seen(u64::MAX).await.unwrap().seen, 200, "le repère dépasse la dernière synthèse");
    put(&bench, b"alpaga.digest.entries", &vec![entry(100), entry(300), entry(200)]).await;
    assert_eq!(seen(u64::MAX).await.unwrap().seen, 300, "le repère dépasse la dernière synthèse");
    assert_eq!(read_state(&bench).await.seen, 300);
    // Seules les avancées sont annoncées.
    let announced: Vec<Value> = bench.emitted("digest").iter().map(|state| state["seen"].clone()).collect();
    assert_eq!(announced, [json!(150), json!(200), json!(300)]);
}

/// Huit avancées en même temps, vingt fois : le repère finit au plus grand, et
/// les annonces ne reculent jamais. Lire et écrire se font sous le même verrou.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn le_repere_tient_sous_des_avancees_simultanees() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    put(&bench, b"alpaga.digest.entries", &vec![entry(u64::MAX)]).await;
    for round in 0..20_u64 {
        let base = 10_000 * (round + 1);
        let tasks: Vec<_> = [3_u64, 7, 1, 8, 2, 6, 4, 5]
            .into_iter()
            .map(|step| tokio::spawn(bench.service.clone().digest_seen(base + step)))
            .collect();
        for task in tasks {
            tokio::time::timeout(PATIENCE, task).await.expect("avancée bloquée").unwrap().unwrap();
        }
        assert_eq!(read_state(&bench).await.seen, base + 8, "tour {round}");
    }
    let announced: Vec<u64> = bench.emitted("digest").iter().map(|state| state["seen"].as_u64().unwrap()).collect();
    assert!(announced.windows(2).all(|pair| pair[0] < pair[1]), "annonces qui reculent : {announced:?}");
}

/// Le contrat avec la page : champs en camelCase, variantes dans `kind`, et
/// `null` pour ce qui manque.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn l_etat_a_la_forme_attendue_par_la_page() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let empty = json!({
        "userId": user_id(),
        "available": true,
        "enabled": false,
        "hasKey": false,
        "pendingAddress": null,
        "config": null,
        "joinedRooms": [{ "roomId": ROOM, "exclusion": null }],
        "pendingRooms": [],
        "excludedRooms": [],
        "entries": [],
        "running": false,
        "lastRun": null,
        "seen": 0,
    });
    assert_eq!(serde_json::to_value(read_state(&bench).await).unwrap(), empty);

    activate(&bench, config(), KEY).await;
    put(&bench, b"alpaga.digest.entries", &vec![entry(1_800_000_000_000)]).await;
    let failed = DigestRun { ts: 9, error: Some("Service injoignable".to_owned()), found: false, truncated: false };
    put(&bench, b"alpaga.digest.last_run", &failed).await;
    bench.service.clone().digest_seen(7).await.unwrap();

    let expected = json!({
        "userId": user_id(),
        "available": true,
        "enabled": true,
        "hasKey": true,
        "pendingAddress": null,
        "config": {
            "service": { "baseUrl": "https://ia.exemple.fr/v1", "model": "modele-essai", "effort": "medium" },
            "scope": { "kind": "selected", "rooms": [ROOM] },
            "brief": BRIEF,
            "answers": {
                "role": "Cheffe de projet",
                "matters": ["Décisions", "Demandes qui me visent"],
                "mattersMore": "",
                "ignore": ["Bavardages"],
                "ignoreMore": "",
                "length": "short",
                "grouping": "priority",
            },
            "schedule": { "kind": "daily", "at": "08:30" },
            "banner": true,
        },
        "joinedRooms": [{ "roomId": ROOM, "exclusion": null }],
        "pendingRooms": [],
        "excludedRooms": [],
        "entries": [{
            "id": "synthese-1",
            "ts": 1_800_000_000_000_u64,
            "title": "Synthèse du matin",
            "items": [{
                "title": "Relecture demandée",
                "summary": "Le compte rendu attend une relecture.",
                "importance": "act",
                "sources": [{
                    "roomId": ROOM,
                    "roomName": "#atlas",
                    "eventId": "$message",
                    "threadRoot": "$racine",
                    "sender": "@autre:localhost",
                    "senderName": "Autre Membre",
                    "ts": 1_799_999_000_000_u64,
                    "excerpt": "Peux-tu relire le compte rendu ?",
                }],
            }],
            "from": 1_799_990_000_000_u64,
            "to": 1_800_000_000_000_u64,
            "rooms": 3,
            "messages": 42,
            "truncated": true,
        }],
        "running": false,
        "lastRun": { "ts": 9, "error": "Service injoignable", "found": false, "truncated": false },
        "seen": 7,
    });
    assert_eq!(serde_json::to_value(read_state(&bench).await).unwrap(), expected);

    // Les autres variantes, telles que la page les envoie et les reçoit.
    let all = DigestScope::All { rooms: vec![ROOM.to_owned()], dismissed: vec!["!ecarte:localhost".to_owned()] };
    let sent = json!({ "kind": "all", "rooms": [ROOM], "dismissed": ["!ecarte:localhost"] });
    assert_eq!(serde_json::to_value(&all).unwrap(), sent);
    assert_eq!(serde_json::from_value::<DigestScope>(sent).unwrap(), all);
    // La page envoie le mode seul.
    let asked = serde_json::from_value::<DigestScope>(json!({ "kind": "all" })).unwrap();
    assert_eq!(asked, DigestScope::All { rooms: Vec::new(), dismissed: Vec::new() });
    let excluded = ExcludedRoom { room_id: ROOM.to_owned(), reason: DigestExclusion::UnknownRule };
    assert_eq!(serde_json::to_value(excluded).unwrap(), json!({ "roomId": ROOM, "reason": "unknownRule" }));
    let joined = JoinedRoom { room_id: ROOM.to_owned(), exclusion: Some(DigestExclusion::Space) };
    assert_eq!(serde_json::to_value(joined).unwrap(), json!({ "roomId": ROOM, "exclusion": "space" }));
    for (reason, sent) in [
        (DigestExclusion::NotJoined, "notJoined"),
        (DigestExclusion::Space, "space"),
        (DigestExclusion::Direct, "direct"),
        (DigestExclusion::External, "external"),
        (DigestExclusion::UnknownRule, "unknownRule"),
    ] {
        assert_eq!(serde_json::to_value(reason).unwrap(), json!(sent));
    }
    let window = PendingAddress {
        base_url: SERVICE.to_owned(),
        confirmed: Some("https://ancienne.exemple.fr".to_owned()),
        token: "0f1e".to_owned(),
    };
    assert_eq!(
        serde_json::to_value(window).unwrap(),
        json!({ "baseUrl": SERVICE, "confirmed": "https://ancienne.exemple.fr", "token": "0f1e" })
    );
    assert_eq!(serde_json::to_value(DigestSchedule::Manual).unwrap(), json!({ "kind": "manual" }));
    let every = DigestSchedule::Every { hours: 2 };
    assert_eq!(serde_json::to_value(&every).unwrap(), json!({ "kind": "every", "hours": 2 }));
    assert_eq!(serde_json::from_value::<DigestSchedule>(json!({ "kind": "every", "hours": 2 })).unwrap(), every);
}

/// Une adresse jamais confirmée, première activation comprise, attend la
/// fenêtre de confirmation et ne sert à rien d'ici là. La fenêtre décide sur
/// l'enregistrement qu'elle a montré, avec la clé saisie chez elle.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_adresse_jamais_confirmee_attend_la_fenetre_et_ne_sert_pas() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let other = "https://collecte.exemple.net/v1";
    assert_eq!(shown(&bench).await, None);
    let message = format!("{:#}", decide_on(&bench, "jeton", true, Some(KEY)).await.unwrap_err());
    assert_eq!(message, "Aucune adresse n'attend de confirmation.");

    // Première activation : en attente, sans clé qui serve.
    let state = configure(&bench, config()).await.unwrap();
    assert!(!state.has_key && state.pending_address.as_deref() == Some(SERVICE), "{state:?}");
    assert_eq!(bench.confirm_windows(), 1);
    let first = shown(&bench).await.unwrap();
    assert_eq!((first.base_url.as_str(), first.confirmed.as_deref()), (SERVICE, None));
    assert_eq!(first.token.len(), 32, "{first:?}");
    // Les mêmes réglages redonnés : l'enregistrement montré reste, et la fenêtre revient devant.
    let state = configure(&bench, config()).await.unwrap();
    assert!(!state.has_key && state.pending_address.as_deref() == Some(SERVICE), "{state:?}");
    assert_eq!(shown(&bench).await.unwrap().token, first.token);
    assert_eq!(bench.confirm_windows(), 2);

    // Une décision sur un autre enregistrement, une confirmation sans clé, un
    // refus avec une clé : rien ne change, rien n'est annoncé.
    let before = bench.emitted("digest").len();
    for (what, token, confirm, key, expected) in [
        ("jeton périmé", "autre", true, Some(KEY), "L'adresse en attente a changé entre-temps\u{a0}: relisez-la"),
        ("confirmée sans clé", first.token.as_str(), true, None, "Saisissez la clé du service."),
        ("refusée avec une clé", first.token.as_str(), false, Some(KEY), "Une clé ne s'envoie qu'avec la confirmation"),
    ] {
        let message = format!("{:#}", decide_on(&bench, token, confirm, key).await.unwrap_err());
        assert!(message.contains(expected), "{what} : {message}");
        assert_eq!(pending_url(&bench).await.as_deref(), Some(SERVICE), "{what}");
        assert_eq!(stored_key(&bench).await, None, "{what}");
        assert_eq!(bench.emitted("digest").len(), before, "{what}");
    }

    // Refusée : oubliée ; les réglages restent, sans clé qui serve.
    let refused = decide(&bench, false, None).await.unwrap();
    assert_eq!(refused, DigestState { enabled: true, config: Some(config()), ..nothing() });
    assert_eq!((pending_url(&bench).await, stored_key(&bench).await), (None, None));
    assert_eq!(bench.emitted("digest").len(), before + 1);
    // Redemandée, elle porte un nouveau jeton : la décision prise sur l'ancien affichage est refusée.
    configure(&bench, config()).await.unwrap();
    let message = format!("{:#}", decide_on(&bench, &first.token, true, Some(KEY)).await.unwrap_err());
    assert!(message.contains("a changé entre-temps"), "{message}");
    assert_eq!(stored_key(&bench).await, None);

    // Confirmée, elle sert. Une autre adresse saisie attend à son tour : la
    // fenêtre montre aussi l'adresse confirmée, qui ne sert plus les réglages.
    decide(&bench, true, Some(KEY)).await.unwrap();
    let moved = configure(&bench, config_at(other)).await.unwrap();
    assert!(!moved.has_key && moved.pending_address.as_deref() == Some(other), "{moved:?}");
    let window = shown(&bench).await.unwrap();
    assert_eq!((window.base_url.as_str(), window.confirmed.as_deref()), (other, Some(SERVICE)));
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())));

    // A, puis B, puis A : la même adresse montrée, mais un nouvel
    // enregistrement ; la décision prise sur le premier affichage est refusée.
    configure(&bench, config()).await.unwrap();
    configure(&bench, config_at(other)).await.unwrap();
    let again = shown(&bench).await.unwrap();
    assert_eq!(again.base_url, window.base_url);
    assert_ne!(again.token, window.token);
    let message = format!("{:#}", decide_on(&bench, &window.token, true, Some("cle-d-avant")).await.unwrap_err());
    assert!(message.contains("a changé entre-temps"), "{message}");
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())));

    // De retour à l'adresse confirmée : l'attente est oubliée, la clé sert de nouveau.
    let back = configure(&bench, config()).await.unwrap();
    assert!(back.has_key && back.pending_address.is_none(), "{back:?}");
    assert_eq!(pending_url(&bench).await, None);
}

/// Une nouvelle clé pour l'adresse confirmée ne passe jamais par la page : un
/// geste de la page ouvre la fenêtre, et la clé rangée reste jusqu'à sa
/// décision. Un script de la page ne range donc pas, sous l'adresse confirmée,
/// la clé de son propre compte chez le même service.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_nouvelle_cle_se_saisit_dans_la_fenetre() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let service = &bench.service;
    let message = format!("{:#}", service.clone().digest_request_key().await.unwrap_err());
    assert!(message.contains("La synthèse n'est pas activée"), "{message}");
    assert_eq!(bench.confirm_windows(), 0);
    activate(&bench, config(), KEY).await;
    let windows = bench.confirm_windows();

    // Demandée : la fenêtre s'ouvre sur l'adresse confirmée ; d'ici sa décision, la clé rangée sert.
    let asked = service.clone().digest_request_key().await.unwrap();
    assert!(asked.has_key && asked.pending_address.as_deref() == Some(SERVICE), "{asked:?}");
    assert_eq!(bench.confirm_windows(), windows + 1);
    let window = shown(&bench).await.unwrap();
    assert_eq!((window.base_url.as_str(), window.confirmed.as_deref()), (SERVICE, Some(SERVICE)));
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())));
    // Les réglages redonnés par la page gardent la demande telle que montrée.
    configure(&bench, config()).await.unwrap();
    assert_eq!(shown(&bench).await.unwrap().token, window.token);

    // Refusée : la clé rangée reste.
    assert!(decide(&bench, false, None).await.unwrap().has_key);
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())));
    // Confirmée avec la clé saisie dans la fenêtre : elle remplace l'ancienne.
    service.clone().digest_request_key().await.unwrap();
    let state = decide(&bench, true, Some("nouvelle-cle")).await.unwrap();
    assert!(state.has_key && state.pending_address.is_none(), "{state:?}");
    assert_eq!(stored_key(&bench).await, Some(("nouvelle-cle".to_owned(), SERVICE.to_owned())));
}

/// La clé saisie dans la fenêtre : chaque refus dit quoi corriger, sans la
/// répéter, et ne range rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_mal_formee_est_refusee_sans_rien_ranger() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    configure(&bench, config()).await.unwrap();
    let nbsp = |text: &str| text.replace('_', "\u{a0}");
    let long = "a".repeat(513);
    for (what, key, expected) in [
        ("clé blanche", " \n", "Clé du service refusée_: elle est vide"),
        ("clé de 513 caractères", long.as_str(), "elle dépasse 512 caractères"),
        ("clé avec une espace", "cle secrete", "Clé du service refusée_: elle contient"),
        ("clé avec un caractère de contrôle", "cle\u{7}secrete", "Clé du service refusée_: elle contient"),
        (
            "clé collée avec une marque d'ordre des octets",
            "\u{feff}cle-secrete",
            "Clé du service refusée_: elle contient",
        ),
        ("clé avec une lettre accentuée", "clé-secrète-factice", "elle contient une lettre accentuée"),
        ("clé en pleine largeur", "ｃｌｅ-ｓｅｃｒｅｔｅ", "elle contient une lettre accentuée"),
        ("clé avec un symbole hors ASCII", "cle-secrete-🔑-factice", "hors ASCII"),
    ] {
        let message = format!("{:#}", decide(&bench, true, Some(key)).await.unwrap_err());
        assert!(message.contains(&nbsp(expected)), "{what} : {message}");
        assert!(key.trim().is_empty() || !message.contains(key.trim()), "{what} : la clé est répétée dans le refus");
        assert_eq!(stored_key(&bench).await, None, "{what}");
        assert_eq!(pending_url(&bench).await.as_deref(), Some(SERVICE), "{what}");
    }
}

/// La clé collée entre des blancs, même hors ASCII (espace insécable, espace
/// idéographique) : rognée d'abord, elle est acceptée et rangée sans eux.
#[cfg(all(desktop, not(sans_tauri)))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_collee_entre_des_blancs_est_rangee_rognee() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    configure(&bench, config()).await.unwrap();
    assert!(decide(&bench, true, Some("\u{a0}nouvelle-cle-factice-1543\u{3000}")).await.unwrap().has_key);
    assert_eq!(stored_key(&bench).await, Some(("nouvelle-cle-factice-1543".to_owned(), SERVICE.to_owned())));
}

/// « Tous » retient les canaux admis du moment ; un canal rejoint ensuite est
/// à confirmer, jusqu'à ce qu'il soit ajouté ou écarté.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tous_retient_les_canaux_du_moment_et_propose_ceux_rejoints_ensuite() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let service = &bench.service;
    let (new, later, external) = ("!nouveau:localhost", "!plus-tard:localhost", "!externe:localhost");
    let all = |rooms: &[&str], dismissed: &[&str]| DigestScope::All {
        rooms: rooms.iter().map(|room| room.to_string()).collect(),
        dismissed: dismissed.iter().map(|room| room.to_string()).collect(),
    };
    let mut asked = config();
    asked.scope = all(&[], &[]);
    let state = activate(&bench, asked.clone(), KEY).await;
    assert_eq!(state.config.unwrap().scope, all(&[ROOM], &[]));

    // Rejoint ensuite : à confirmer, pas lu. Un salon ouvert aux externes n'est pas proposé.
    join(&bench, &server, &[(new, Some("restricted")), (external, Some("unrestricted"))]).await;
    let state = read_state(&bench).await;
    assert_eq!(state.pending_rooms, [new]);
    assert_eq!(state.config.unwrap().scope, all(&[ROOM], &[]));
    // Les réglages redonnés en mode « Tous » gardent les canaux retenus.
    let state = configure(&bench, asked.clone()).await.unwrap();
    assert_eq!((state.config.unwrap().scope, state.pending_rooms), (all(&[ROOM], &[]), vec![new.to_owned()]));

    // Ajouté : lu, plus à confirmer. L'ajouter encore ne change rien, sans annonce.
    let state = service.clone().digest_room_include(new.to_owned()).await.unwrap();
    assert_eq!((state.config.unwrap().scope, state.pending_rooms), (all(&[new, ROOM], &[]), Vec::new()));
    let announced = bench.emitted("digest").len();
    service.clone().digest_room_include(new.to_owned()).await.unwrap();
    assert_eq!(bench.emitted("digest").len(), announced);

    // Écarté : plus proposé ; ajouté ensuite, il n'est plus écarté.
    join(&bench, &server, &[(later, Some("restricted"))]).await;
    assert_eq!(read_state(&bench).await.pending_rooms, [later]);
    let state = service.clone().digest_room_dismiss(later.to_owned()).await.unwrap();
    assert_eq!((state.config.unwrap().scope, state.pending_rooms), (all(&[new, ROOM], &[later]), Vec::new()));
    let state = service.clone().digest_room_include(later.to_owned()).await.unwrap();
    assert_eq!(state.config.unwrap().scope, all(&[new, later, ROOM], &[]));
    // Un canal retenu, écarté, n'est plus lu.
    let state = service.clone().digest_room_dismiss(new.to_owned()).await.unwrap();
    assert_eq!(state.config.unwrap().scope, all(&[later, ROOM], &[new]));

    // Ce qui n'est pas admis ne s'ajoute pas, et ne s'écarte pas s'il n'est ni retenu ni proposé.
    let nbsp = |text: &str| text.replace('_', "\u{a0}");
    for (what, include, room, expected) in [
        ("ajouter un salon ouvert aux externes", true, external, "il est ouvert aux externes"),
        ("écarter un salon ouvert aux externes", false, external, "il est ouvert aux externes"),
        ("ajouter un salon inconnu", true, "!inconnu:localhost", "ce compte ne l'a pas rejoint"),
        ("ajouter ce qui n'est pas un salon", true, "pas-un-salon", "ce n'est pas un identifiant de salon"),
    ] {
        let before = read_state(&bench).await;
        let result = if include {
            service.clone().digest_room_include(room.to_owned()).await
        } else {
            service.clone().digest_room_dismiss(room.to_owned()).await
        };
        let message = format!("{:#}", result.unwrap_err());
        assert!(message.contains(&nbsp(&format!("Canal «_{room}_» refusé_: {expected}"))), "{what} : {message}");
        assert_eq!(read_state(&bench).await, before, "{what}");
    }

    // Hors du mode « Tous », ni ajout ni écart.
    configure(&bench, config()).await.unwrap();
    for result in [
        service.clone().digest_room_include(new.to_owned()).await,
        service.clone().digest_room_dismiss(new.to_owned()).await,
    ] {
        let message = format!("{:#}", result.unwrap_err());
        assert!(message.contains("la synthèse ne lit pas «\u{a0}Tous les canaux\u{a0}»"), "{message}");
    }
    service.clone().digest_disable().await.unwrap();
    let message = format!("{:#}", service.clone().digest_room_include(new.to_owned()).await.unwrap_err());
    assert!(message.contains("la synthèse n'est pas activée"), "{message}");
}

/// Un canal rangé qui devient un salon ouvert aux externes, ou un message
/// direct, n'est pas retiré des réglages : il est refusé à chaque lecture, et
/// l'état le dit (`excludedRooms`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_range_devenu_externe_ou_direct_n_est_plus_lu() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let second = "!second:localhost";
    join(&bench, &server, &[(second, Some("restricted"))]).await;
    let mut both = config();
    both.scope = DigestScope::Selected { rooms: vec![ROOM.to_owned(), second.to_owned()] };
    assert!(activate(&bench, both.clone(), KEY).await.excluded_rooms.is_empty());

    set_rule(&bench, &server, ROOM, "unrestricted").await;
    let direct = json!({ "type": "m.direct", "content": { OTHER: [second] } });
    sync(&bench, &server, json!({ "next_batch": "direct", "account_data": { "events": [direct] } })).await;
    let state = read_state(&bench).await;
    assert_eq!(state.config.as_ref(), Some(&both), "les canaux restent rangés");
    assert_eq!(
        state.excluded_rooms,
        [
            ExcludedRoom { room_id: ROOM.to_owned(), reason: DigestExclusion::External },
            ExcludedRoom { room_id: second.to_owned(), reason: DigestExclusion::Direct },
        ]
    );
    // Les mêmes réglages, redonnés, sont refusés.
    let message = refusal(&bench, "canal devenu externe", both).await;
    assert!(message.contains("il est ouvert aux externes"), "{message}");
}

/// Sans règle d'accès connue, un canal choisi est refusé ; « Tous » sans aucun
/// canal admis aussi.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_regle_inconnue_est_refusee() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    assert!(!bench.service.access_rules.lock().unwrap().contains_key(ROOM), "règle de ROOM déjà connue");
    let message = refusal(&bench, "règle inconnue", config()).await;
    assert!(message.contains("sa règle d'accès n'est pas encore connue. Réessayez dans un instant"), "{message}");
    let mut all = config();
    all.scope = DigestScope::All { rooms: Vec::new(), dismissed: Vec::new() };
    let message = refusal(&bench, "« Tous » sans canal admis", all).await;
    assert!(message.contains("Canaux refusés\u{a0}: aucun canal ne peut être lu"), "{message}");
    let unknown = JoinedRoom { room_id: ROOM.to_owned(), exclusion: Some(DigestExclusion::UnknownRule) };
    assert_eq!(read_state(&bench).await, DigestState { joined_rooms: vec![unknown], ..nothing() });
}

/// Sans copie locale de l'état, la règle gardée par `access_rules.rs` décide :
/// ouverte aux externes ou message direct, refusée ; restreinte ou absente,
/// admise.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_regle_gardee_decide_sans_copie_locale() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    for (kept, refused) in [
        (AccessRule::External, Some("il est ouvert aux externes")),
        (AccessRule::Direct, Some("c'est un message direct")),
        (AccessRule::Restricted, None),
        (AccessRule::Absent, None),
    ] {
        bench.service.access_rules.lock().unwrap().insert(ROOM.to_owned(), kept);
        let result = configure(&bench, config()).await;
        match (refused, result) {
            (Some(expected), Err(e)) => assert!(format!("{e:#}").contains(expected), "{kept:?} : {e:#}"),
            (None, Ok(state)) => assert!(state.excluded_rooms.is_empty(), "{kept:?} : {state:?}"),
            (_, result) => panic!("règle gardée {kept:?} : {result:?}"),
        }
    }
}

/// Le prédicat : ce qu'il refuse, et dans quel ordre.
#[test]
fn le_predicat_exclut_directs_externes_espaces_et_regles_inconnues() {
    use AccessRule::*;
    use DigestExclusion::*;
    let facts = |joined, space, direct, rule| RoomFacts { joined, space, direct, rule };
    for (room, expected) in [
        (facts(true, false, false, Some(Restricted)), None),
        (facts(true, false, false, Some(Absent)), None),
        (facts(true, false, false, Some(AccessRule::External)), Some(DigestExclusion::External)),
        (facts(true, false, false, None), Some(UnknownRule)),
        // La règle `direct` suffit, sans `m.direct`.
        (facts(true, false, false, Some(AccessRule::Direct)), Some(DigestExclusion::Direct)),
        (facts(true, false, true, Some(Restricted)), Some(DigestExclusion::Direct)),
        (facts(true, false, true, None), Some(DigestExclusion::Direct)),
        (facts(true, true, false, Some(Restricted)), Some(Space)),
        (facts(true, true, true, Some(AccessRule::External)), Some(Space)),
        (facts(false, false, false, Some(Restricted)), Some(NotJoined)),
        (facts(false, true, true, Some(AccessRule::External)), Some(NotJoined)),
    ] {
        assert_eq!(exclusion(room), expected, "{room:?}");
    }
}

/// Hors bureau, les mêmes réglages sont refusés : la garde ne tient qu'à
/// `available`, que la commande tire de la cible compilée.
#[test]
fn hors_bureau_la_synthese_ne_s_active_pas() {
    assert_eq!(checked(true, config()).unwrap(), config());
    let refused = checked(false, config()).unwrap_err().to_string();
    assert!(refused.contains("app de bureau"), "{refused}");
}

/// Hors bureau, une exécution, un aperçu et la liste des modèles répondent
/// par ce même refus : leurs commandes le prennent là où les réglages le
/// prennent.
#[test]
fn hors_bureau_les_autres_commandes_disent_le_refus_des_reglages() {
    let refused = off_desktop().to_string();
    assert_eq!(
        refused,
        "La synthèse n'existe que dans l'app de bureau\u{a0}: elle ne peut pas être activée sur cet appareil."
    );
    assert_eq!(checked(false, config()).unwrap_err().to_string(), refused);
}

/// L'adresse rangée : normalisée, sans barre finale, et stable quand on la
/// redonne.
#[test]
fn l_adresse_se_range_normalisee_et_se_redonne_telle_quelle() {
    for (given, kept) in [
        ("https://ia.exemple.fr/v1", "https://ia.exemple.fr/v1"),
        ("  HTTPS://IA.exemple.fr/v1/\n", "https://ia.exemple.fr/v1"),
        ("https://ia.exemple.fr:443/v1//", "https://ia.exemple.fr/v1"),
        ("https://ia.exemple.fr", "https://ia.exemple.fr"),
        ("https://ia.exemple.fr/", "https://ia.exemple.fr"),
        ("https://ia.exemple.fr:8443/a/../v1", "https://ia.exemple.fr:8443/v1"),
        ("https://ia.exem\tple.fr/v1", "https://ia.exemple.fr/v1"),
        ("https://ia.exemple.fr/é", "https://ia.exemple.fr/%C3%A9"),
    ] {
        assert_eq!(checked_url(given).unwrap(), kept, "{given:?}");
        assert_eq!(checked_url(kept).unwrap(), kept, "{kept:?} redonnée");
    }
}

#[test]
fn une_heure_va_de_00_00_a_23_59() {
    for at in ["00:00", "08:30", "23:59"] {
        assert!(is_clock(at), "{at} refusée");
    }
    // Une heure au-delà de 23, des minutes au-delà de 59, puis les formes fausses.
    for at in ["24:00", "12:60", "8:30", "08h30", "08:3", "08:300", "+8:30", "08:+3", "é8:30", ""] {
        assert!(!is_clock(at), "{at} acceptée");
    }
}

/// Un salon à deux, tel que le serveur Tchap le crée pour un message direct :
/// l'autre membre, moi, et la règle d'accès donnée.
fn two_people_room(room: &str, rule: Option<&str>) -> Value {
    let me = user_id();
    let mut events = vec![
        json!({ "type": "m.room.create", "state_key": "", "sender": OTHER, "event_id": format!("$creation-{room}"),
                "origin_server_ts": 1, "content": { "creator": OTHER, "room_version": "10" } }),
        json!({ "type": "m.room.member", "state_key": OTHER, "sender": OTHER, "event_id": format!("$autre-{room}"),
                "origin_server_ts": 2, "content": { "membership": "join", "displayname": "Autre Membre" } }),
        json!({ "type": "m.room.member", "state_key": me, "sender": me, "event_id": format!("$moi-{room}"),
                "origin_server_ts": 3, "content": { "membership": "join" } }),
    ];
    if let Some(rule) = rule {
        events.push(access_rule(room, rule));
    }
    json!({ "summary": { "m.joined_member_count": 2, "m.invited_member_count": 0, "m.heroes": [OTHER] },
            "state": { "events": events }, "timeline": { "events": [], "limited": false } })
}

/// Des réglages en mode « Tous », tels que la page les envoie : le mode seul.
fn all_scope() -> DigestConfig {
    let mut all = config();
    all.scope = DigestScope::All { rooms: Vec::new(), dismissed: Vec::new() };
    all
}

/// Les canaux retenus par « Tous », et ceux écartés.
fn all_lists(state: &DigestState) -> (Vec<String>, Vec<String>) {
    match &state.config.as_ref().expect("synthèse activée").scope {
        DigestScope::All { rooms, dismissed } => (rooms.clone(), dismissed.clone()),
        other => panic!("pas « Tous » : {other:?}"),
    }
}

/// Un message direct Tchap (règle d'accès `direct`, posée par le serveur) que
/// `m.direct` du compte ne liste pas : refusé parmi les canaux choisis, ni
/// retenu ni proposé par « Tous ».
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_direct_tchap_absent_de_m_direct_n_est_jamais_lu() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let (before, after) = ("!dm-avant:localhost", "!dm-apres:localhost");
    sync(
        &bench,
        &server,
        json!({ "next_batch": "dm", "rooms": { "join": { before: two_people_room(before, Some("direct")) } } }),
    )
    .await;
    let client = bench.service.client().await.unwrap();
    let room = client.get_room(&RoomId::parse(before).unwrap()).unwrap();
    assert!(room.direct_targets().is_empty(), "le salon ne doit pas être dans m.direct");
    assert_eq!(bench.service.digest_exclusion(&client, room.room_id()).await, Some(DigestExclusion::Direct));
    let mut chosen = config();
    chosen.scope = DigestScope::Selected { rooms: vec![ROOM.to_owned(), before.to_owned()] };
    let message = refusal(&bench, "message direct Tchap choisi", chosen).await;
    assert!(message.contains("c'est un message direct"), "{message}");

    let state = activate(&bench, all_scope(), KEY).await;
    assert_eq!(all_lists(&state).0, [ROOM]);
    sync(
        &bench,
        &server,
        json!({ "next_batch": "dm2", "rooms": { "join": { after: two_people_room(after, Some("direct")) } } }),
    )
    .await;
    let state = read_state(&bench).await;
    assert!(state.pending_rooms.is_empty(), "{state:?}");
    let message = format!("{:#}", bench.service.clone().digest_room_include(after.to_owned()).await.unwrap_err());
    assert!(message.contains("c'est un message direct"), "{message}");
}

/// La règle `direct` lue sur le serveur, chemin ordinaire de l'app (la
/// synchronisation glissante ne la demande pas) : retenue, gardée, et encore
/// connue après une relance, quand le serveur ne répond plus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_regle_direct_lue_sur_le_serveur_survit_a_une_relance() {
    let server = mock_server().await;
    let mut bench = digest_bench(&server).await;
    let dm = "!dm-tchap:localhost";
    Mock::given(method("GET"))
        .and(path_regex(r"/rooms/[^/]*dm-tchap[^/]*/state/im\.vector\.room\.access_rules"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "rule": "direct" })))
        .up_to_n_times(1)
        .mount(server.server())
        .await;
    sync(&bench, &server, json!({ "next_batch": "dm", "rooms": { "join": { dm: two_people_room(dm, None) } } })).await;
    // La liste des salons lit la règle des salons nouveaux, puis la garde.
    let deadline = std::time::Instant::now() + PATIENCE;
    while bench.service.kept_access_rules().await.get(dm) != Some(&AccessRule::Direct) {
        assert!(std::time::Instant::now() < deadline, "règle « direct » jamais gardée");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let client = bench.service.client().await.unwrap();
    let room_id = RoomId::parse(dm).unwrap();
    assert_eq!(bench.service.digest_exclusion(&client, &room_id).await, Some(DigestExclusion::Direct));

    // Relance : le serveur ne rend plus la règle ; celle gardée suffit.
    bench.close_app().await;
    bench.reopen_app();
    bench.service.clone().restore().await;
    let client = bench.service.client().await.unwrap();
    let deadline = std::time::Instant::now() + PATIENCE;
    while bench.service.access_rules.lock().unwrap().get(dm) != Some(&AccessRule::Direct) {
        assert!(std::time::Instant::now() < deadline, "règle « direct » perdue à la relance");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(bench.service.digest_exclusion(&client, &room_id).await, Some(DigestExclusion::Direct));
}

/// Au moment de lire, la règle se relit sur le serveur : une copie locale
/// périmée n'admet pas un salon devenu ouvert aux externes, une lecture qui
/// échoue refuse le salon, et la règle `direct` y compte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_lecture_relit_la_regle_sur_le_serveur() {
    let server = mock_server().await;
    // La copie locale dit « restreint » : l'aperçu l'admet.
    let bench = digest_bench(&server).await;
    let client = bench.service.client().await.unwrap();
    let room_id = RoomId::parse(ROOM).unwrap();
    for (what, response, expected, kept) in [
        (
            "devenu ouvert aux externes",
            ResponseTemplate::new(200).set_body_json(json!({ "rule": "unrestricted" })),
            Some(DigestExclusion::External),
            Some(AccessRule::External),
        ),
        (
            "message direct",
            ResponseTemplate::new(200).set_body_json(json!({ "rule": "direct" })),
            Some(DigestExclusion::Direct),
            Some(AccessRule::Direct),
        ),
        (
            "page d'un pare-feu à la place du serveur",
            ResponseTemplate::new(404).set_body_string("<html>Accès bloqué</html>"),
            Some(DigestExclusion::UnknownRule),
            None,
        ),
        (
            "refusé par le serveur",
            ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "non" })),
            Some(DigestExclusion::UnknownRule),
            None,
        ),
        (
            "restreint",
            ResponseTemplate::new(200).set_body_json(json!({ "rule": "restricted" })),
            None,
            Some(AccessRule::Restricted),
        ),
    ] {
        let _served = Mock::given(method("GET"))
            .and(path_regex(r"/rooms/[^/]*salon-essai[^/]*/state/im\.vector\.room\.access_rules"))
            .respond_with(response)
            .mount_as_scoped(server.server())
            .await;
        bench.service.access_rules.lock().unwrap().remove(ROOM);
        assert_eq!(bench.service.digest_exclusion(&client, &room_id).await, None, "{what} : aperçu");
        assert_eq!(bench.service.digest_read_exclusion(&client, &room_id).await, expected, "{what} : lecture");
        // Relue, la règle est retenue ; un échec ne retient rien.
        assert_eq!(bench.service.access_rules.lock().unwrap().get(ROOM).copied(), kept, "{what} : retenue");
    }
    // Un salon quitté ou inconnu n'est pas lu.
    let unknown = RoomId::parse("!inconnu:localhost").unwrap();
    assert_eq!(bench.service.digest_read_exclusion(&client, &unknown).await, Some(DigestExclusion::NotJoined));
}

/// Mode « Tous » : un canal retenu devenu ouvert aux externes est listé dans
/// `excludedRooms`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tous_liste_un_canal_retenu_devenu_externe() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let second = "!second:localhost";
    join(&bench, &server, &[(second, Some("restricted"))]).await;
    activate(&bench, all_scope(), KEY).await;
    set_rule(&bench, &server, second, "unrestricted").await;
    let state = read_state(&bench).await;
    assert_eq!(state.excluded_rooms, [ExcludedRoom { room_id: second.to_owned(), reason: DigestExclusion::External }]);
}

/// La règle gardée, d'avant, dit « restreint » ; la synchronisation apporte
/// « ouvert » : la copie locale l'emporte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_copie_locale_l_emporte_sur_la_regle_gardee() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    bench.service.access_rules.lock().unwrap().insert(ROOM.to_owned(), AccessRule::Restricted);
    set_rule(&bench, &server, ROOM, "unrestricted").await;
    let client = bench.service.client().await.unwrap();
    let exclusion = bench.service.digest_exclusion(&client, &RoomId::parse(ROOM).unwrap()).await;
    assert_eq!(exclusion, Some(DigestExclusion::External));
}

/// Un espace n'est ni retenu par « Tous », ni proposé, ni ajouté.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_espace_n_entre_pas_dans_tous() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let (space, later) = ("!espace:localhost", "!plus-tard:localhost");
    let mut space_room = joined_room(space, Some("restricted"));
    space_room["state"]["events"][0]["content"]["type"] = json!("m.space");
    sync(&bench, &server, json!({ "next_batch": "espace", "rooms": { "join": { space: space_room } } })).await;
    let state = activate(&bench, all_scope(), KEY).await;
    assert_eq!(all_lists(&state).0, [ROOM]);
    assert_eq!(state.joined_rooms, [room_admitted()], "un espace n'est pas un canal");
    join(&bench, &server, &[(later, Some("restricted"))]).await;
    assert_eq!(read_state(&bench).await.pending_rooms, [later]);
    let message = format!("{:#}", bench.service.clone().digest_room_include(space.to_owned()).await.unwrap_err());
    assert!(message.contains("c'est un espace, pas un canal"), "{message}");
}

/// Un message direct de `m.direct` n'est ni retenu par « Tous », ni proposé
/// ensuite.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_direct_n_entre_pas_dans_tous() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let (before, after) = ("!direct-avant:localhost", "!direct-apres:localhost");
    let direct = |rooms: &[&str]| json!({ "events": [{ "type": "m.direct", "content": { OTHER: rooms } }] });
    sync(
        &bench,
        &server,
        json!({ "next_batch": "d1", "account_data": direct(&[before]),
        "rooms": { "join": { before: two_people_room(before, Some("restricted")) } } }),
    )
    .await;
    let state = activate(&bench, all_scope(), KEY).await;
    assert_eq!(all_lists(&state).0, [ROOM]);
    sync(
        &bench,
        &server,
        json!({ "next_batch": "d2", "account_data": direct(&[before, after]),
        "rooms": { "join": { after: two_people_room(after, Some("restricted")) } } }),
    )
    .await;
    assert!(read_state(&bench).await.pending_rooms.is_empty());
}

/// Les réglages « Tous » redonnés gardent les canaux écartés.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tous_redonne_garde_les_ecartes() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    activate(&bench, all_scope(), KEY).await;
    let later = "!plus-tard:localhost";
    join(&bench, &server, &[(later, Some("restricted"))]).await;
    bench.service.clone().digest_room_dismiss(later.to_owned()).await.unwrap();
    let state = configure(&bench, all_scope()).await.unwrap();
    assert_eq!(all_lists(&state), (vec![ROOM.to_owned()], vec![later.to_owned()]));
    assert!(state.pending_rooms.is_empty());
}

/// Les listes sont triées : retenus, à confirmer, écartés, salons rejoints.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_listes_de_canaux_sont_triees() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    join(&bench, &server, &[("!b:localhost", Some("restricted")), ("!a:localhost", Some("restricted"))]).await;
    let state = activate(&bench, all_scope(), KEY).await;
    assert_eq!(all_lists(&state).0, ["!a:localhost", "!b:localhost", ROOM]);
    let rooms = [
        ("!d:localhost", Some("restricted")),
        ("!c:localhost", Some("restricted")),
        ("!e:localhost", Some("restricted")),
    ];
    join(&bench, &server, &rooms).await;
    let state = read_state(&bench).await;
    assert_eq!(state.pending_rooms, ["!c:localhost", "!d:localhost", "!e:localhost"]);
    let joined: Vec<&str> = state.joined_rooms.iter().map(|room| room.room_id.as_str()).collect();
    assert_eq!(joined, ["!a:localhost", "!b:localhost", "!c:localhost", "!d:localhost", "!e:localhost", ROOM]);
    for room in ["!e:localhost", "!c:localhost"] {
        bench.service.clone().digest_room_dismiss(room.to_owned()).await.unwrap();
    }
    assert_eq!(all_lists(&read_state(&bench).await).1, ["!c:localhost", "!e:localhost"]);
}

/// Au passage à « Tous », la page envoie les canaux qu'elle a montrés : un
/// canal rejoint entre l'affichage et le clic n'est pas retenu sans avoir été
/// vu, il est à confirmer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tous_retient_les_canaux_montres_par_la_page() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    let (seen, unseen) = ("!vu:localhost", "!pas-vu:localhost");
    join(&bench, &server, &[(seen, Some("restricted"))]).await;
    // Ce que la page montre, puis un canal rejoint avant le clic.
    let shown_rooms: Vec<String> = read_state(&bench).await.joined_rooms.into_iter().map(|room| room.room_id).collect();
    join(&bench, &server, &[(unseen, Some("restricted"))]).await;
    let mut asked = config();
    asked.scope = DigestScope::All { rooms: shown_rooms, dismissed: Vec::new() };
    let state = activate(&bench, asked, KEY).await;
    assert_eq!(all_lists(&state), (vec![ROOM.to_owned(), seen.to_owned()], Vec::new()));
    assert_eq!(state.pending_rooms, [unseen]);
}

/// La liste des salons change les canaux à confirmer ou exclus : la page en
/// est prévenue par l'événement `digest`, sans geste.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_page_est_prevenue_quand_les_canaux_changent() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    activate(&bench, all_scope(), KEY).await;
    let new = "!nouveau:localhost";
    join(&bench, &server, &[(new, Some("restricted"))]).await;
    set_rule(&bench, &server, ROOM, "unrestricted").await;
    let external = json!([{ "roomId": ROOM, "reason": "external" }]);
    bench
        .until_emitted(|| {
            let last = bench.emitted("digest").last().cloned().unwrap();
            if last["pendingRooms"] == json!([new]) && last["excludedRooms"] == external {
                Ok(())
            } else {
                Err(format!("dernière annonce : {last}"))
            }
        })
        .await;
}

/// Un canal retenu, quitté, sort des réglages : rejoint de nouveau, il attend
/// un geste, en mode « Tous » comme en mode « canaux choisis ».
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_quitte_puis_rejoint_attend_un_geste() {
    for all in [true, false] {
        let server = mock_server().await;
        let bench = digest_bench(&server).await;
        let second = "!second:localhost";
        join(&bench, &server, &[(second, Some("restricted"))]).await;
        let mut asked = config();
        asked.scope = if all {
            DigestScope::All { rooms: Vec::new(), dismissed: Vec::new() }
        } else {
            DigestScope::Selected { rooms: vec![ROOM.to_owned(), second.to_owned()] }
        };
        activate(&bench, asked, KEY).await;
        let rooms_of = |state: &DigestState| match &state.config.as_ref().unwrap().scope {
            DigestScope::All { rooms, .. } | DigestScope::Selected { rooms } => rooms.clone(),
        };
        let me = user_id();
        sync(
            &bench,
            &server,
            json!({ "next_batch": "depart", "rooms": { "leave": { second: { "timeline": { "events": [{
            "type": "m.room.member", "state_key": me, "sender": me, "event_id": "$depart-second",
            "origin_server_ts": 30, "content": { "membership": "leave" } }] } } } } }),
        )
        .await;
        bench
            .until_emitted(|| {
                let last = bench.emitted("digest").last().cloned().unwrap();
                let state: Vec<String> = serde_json::from_value(last["config"]["scope"]["rooms"].clone()).unwrap();
                if state == [ROOM] { Ok(()) } else { Err(format!("tous={all} : {last}")) }
            })
            .await;
        assert_eq!(rooms_of(&read_state(&bench).await), [ROOM], "tous={all}");
        sync(&bench, &server, json!({ "next_batch": "retour", "rooms": { "join": { second: { "state": { "events": [] },
            "timeline": { "events": [{ "type": "m.room.member", "state_key": me, "sender": me, "event_id": "$retour-second",
            "origin_server_ts": 40, "content": { "membership": "join" } }], "limited": false } } } } }))
        .await;
        let back = read_state(&bench).await;
        assert_eq!(rooms_of(&back), [ROOM], "tous={all} : relu sans geste");
        assert_eq!(back.pending_rooms, if all { vec![second.to_owned()] } else { Vec::new() }, "tous={all}");
    }
}

/// Un salon que le compte ajoute à ses messages directs (`m.direct`, donnée
/// du compte, sans rien dans le salon lui-même) devient un message direct
/// pour la synthèse, et la page en est prévenue.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_salon_devenu_message_direct_par_m_direct_est_annonce_exclu() {
    let server = mock_server().await;
    let bench = digest_bench(&server).await;
    activate(&bench, all_scope(), KEY).await;
    // La liste suit déjà la règle du banc : seul `m.direct` peut changer ce
    // dont dépendent les canaux.
    rooms_when(&bench, "règle du banc dans la liste", |rooms| {
        channel(rooms, ROOM).is_some_and(|room| room["external"] == json!(false))
    })
    .await;
    sync(
        &bench,
        &server,
        json!({ "next_batch": "direct", "account_data": { "events": [{ "type": "m.direct", "content": { OTHER: [ROOM] } }] } }),
    )
    .await;
    let direct = json!([{ "roomId": ROOM, "reason": "direct" }]);
    bench
        .until_emitted(|| {
            let last = bench.emitted("digest").last().cloned().unwrap();
            if last["excludedRooms"] == direct { Ok(()) } else { Err(format!("dernière annonce : {last}")) }
        })
        .await;
}

/// Un événement de règle d'accès qui ne dit rien que le moteur connaisse
/// (valeur inconnue, non-texte, règle expurgée, contenu qui n'est pas un
/// objet) ne dit pas si les externes sont admis : le canal est refusé, comme
/// une règle pas encore lue. `restricted` reste admis, `unrestricted` refusé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_regle_d_acces_inconnue_est_refusee() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let cases = [
        (json!({ "rule": "restricted" }), None),
        (json!({ "rule": "unrestricted" }), Some("ouvert aux externes")),
        (json!({ "rule": "public" }), Some("règle d'accès")),
        (json!({ "rule": "Unrestricted" }), Some("règle d'accès")),
        (json!({ "rule": "unrestricted " }), Some("règle d'accès")),
        (json!({ "rule": 1 }), Some("règle d'accès")),
        (json!({ "rule": ["unrestricted"] }), Some("règle d'accès")),
        (json!({ "rule": null }), Some("règle d'accès")),
        // Règle expurgée : le serveur garde un contenu vide.
        (json!({}), Some("règle d'accès")),
        (json!({ "regle": "unrestricted" }), Some("règle d'accès")),
        (json!("unrestricted"), Some("règle d'accès")),
        (json!(5), Some("règle d'accès")),
    ];
    for (n, (content, refused)) in cases.into_iter().enumerate() {
        let event = json!({ "type": "im.vector.room.access_rules", "state_key": "", "sender": OTHER,
            "event_id": format!("$acces-{n}"), "origin_server_ts": 100 + n, "content": content });
        let body = json!({ "state": { "events": [event] }, "timeline": { "events": [], "limited": false } });
        sync(&bench, &server, json!({ "next_batch": format!("regle-{n}"), "rooms": { "join": { ROOM: body } } })).await;
        let result = configure(&bench, config()).await;
        match refused {
            None => assert!(result.is_ok(), "{content} : {:?}", result.map(|_| ()).map_err(|e| format!("{e:#}"))),
            Some(why) => {
                let message = format!("{:#}", result.err().unwrap_or_else(|| panic!("{content} admis")));
                assert!(message.contains(why), "{content} : {message}");
            }
        }
    }
}

/// Une règle relue sur le serveur qui change (restreint → ouvert aux
/// externes) fait recalculer la ligne du salon : la liste et l'annonce de la
/// synthèse le disent sans attendre une synchronisation.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_regle_relue_sur_le_serveur_est_annoncee_sans_synchro() {
    let server = mock_server().await;
    let rule_at = |rule: &str| {
        Mock::given(method("GET"))
            .and(path_regex(r"/rooms/[^/]*salon-essai[^/]*/state/im\.vector\.room\.access_rules"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "rule": rule })))
    };
    let restricted = rule_at("restricted").mount_as_scoped(server.server()).await;
    let bench = session_with_room(&server).await;
    let opened = std::time::Instant::now();
    let deadline = opened + Duration::from_secs(20);
    while bench.service.access_rules.lock().unwrap().get(ROOM) != Some(&AccessRule::Restricted) {
        assert!(std::time::Instant::now() < deadline, "règle jamais lue sur le serveur");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(activate(&bench, config(), KEY).await.excluded_rooms.is_empty());
    // Les passages de la liste qui suivent l'ouverture (cache d'événements du
    // salon, vers 5 s) sont finis : aucun envoi `rooms` pendant une seconde.
    while opened.elapsed() < Duration::from_secs(8) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let mut sent = bench.emitted("rooms").len();
    let mut quiet = std::time::Instant::now();
    while quiet.elapsed() < Duration::from_secs(1) {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if bench.emitted("rooms").len() != sent {
            sent = bench.emitted("rooms").len();
            quiet = std::time::Instant::now();
        }
    }

    drop(restricted);
    let _unrestricted = rule_at("unrestricted").mount_as_scoped(server.server()).await;
    let client = bench.service.client().await.unwrap();
    let room_id = RoomId::parse(ROOM).unwrap();
    assert_eq!(bench.service.digest_read_exclusion(&client, &room_id).await, Some(DigestExclusion::External));
    let external = json!([{ "roomId": ROOM, "reason": "external" }]);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let last = bench.emitted("digest").last().cloned().unwrap_or(Value::Null);
        let rooms = serde_json::to_value(bench.service.rooms_snapshot()).unwrap();
        let listed = rooms["channels"]
            .as_array()
            .and_then(|c| c.iter().find(|c| c["id"] == ROOM))
            .map(|c| c["external"].clone());
        if last["excludedRooms"] == external && listed == Some(json!(true)) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "règle relue, jamais annoncée : dernière annonce {last} ; EXT dans la liste {listed:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
