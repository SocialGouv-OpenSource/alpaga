//! Synthèse (#1020) : réglages, clé et synthèses gardés chiffrés dans la base
//! du compte. Sur le banc d'essai de `session_tests`, avec le salon de
//! `messages_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::fs;

use matrix_sdk::test_utils::mocks::MatrixMockServer;
use serde_json::{Value, json};

use super::{
    super::{
        drafts_tests::files_in,
        messages_tests::{ROOM, session_with_room},
        rooms_tests::sync,
        session_tests::{Bench, PATIENCE, user_id},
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
const STORED: [&[u8]; 7] = [
    b"alpaga.digest.config",
    b"alpaga.digest.key",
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

async fn read_state(bench: &Bench) -> DigestState {
    bench.service.clone().digest_state().await.unwrap()
}

async fn configure(bench: &Bench, config: DigestConfig, key: Option<&str>) -> Result<DigestState> {
    bench.service.clone().digest_configure(config, key.map(str::to_owned)).await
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

/// La clé rangée et l'adresse qu'elle sert.
async fn stored_key(bench: &Bench) -> Option<(String, String)> {
    secret::stored(&bench.service.saved_store().await.unwrap()).await
}

/// Le refus de ces réglages, avec toutes ses causes, comme la page le reçoit ;
/// l'essai s'arrête s'ils sont acceptés.
async fn refusal(bench: &Bench, what: &str, config: DigestConfig, key: Option<&str>) -> String {
    match configure(bench, config, key).await {
        Ok(_) => panic!("accepté : {what}"),
        Err(e) => format!("{e:#}"),
    }
}

fn nothing() -> DigestState {
    DigestState {
        available: true,
        enabled: false,
        has_key: false,
        config: None,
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
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    assert_eq!(read_state(&bench).await, nothing());
    assert!(bench.emitted("digest").is_empty(), "lire l'état ne l'annonce pas");

    // L'adresse est rangée normalisée et sans barre finale, la clé sans les
    // blancs autour, avec l'adresse qu'elle sert.
    let configured =
        configure(&bench, config_at("  HTTPS://IA.exemple.fr/v1/\n"), Some(&format!("  {KEY}\n"))).await.unwrap();
    let expected = DigestState { enabled: true, has_key: true, config: Some(config()), ..nothing() };
    assert_eq!(configured, expected);
    assert_eq!(read_state(&bench).await, expected);
    assert_eq!(bench.emitted("digest"), [serde_json::to_value(&expected).unwrap()]);
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())));

    // Sans clé donnée, celle déjà rangée reste : l'adresse est la même, même
    // écrite autrement ; les autres réglages changent.
    let mut next = config_at("https://ia.exemple.fr:443/v1/");
    next.scope = DigestScope::All { include_direct: true };
    next.schedule = DigestSchedule::Every { hours: 4 };
    next.service.effort = None;
    let configured = configure(&bench, next.clone(), None).await.unwrap();
    next.service.base_url = SERVICE.to_owned();
    assert_eq!(configured, DigestState { config: Some(next.clone()), ..expected });
    assert_eq!(bench.emitted("digest").len(), 2);
    assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())));

    // La page renvoie les réglages reçus tels quels : ils sont rangés à l'identique.
    let again = configure(&bench, configured.config.unwrap(), None).await.unwrap();
    assert_eq!(again.config, Some(next));
}

/// La clé ne vaut que pour l'adresse où elle a été saisie : sans la redonner,
/// aucune autre adresse ne la reçoit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_ne_suit_pas_une_autre_adresse() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    let configured = configure(&bench, config(), Some(KEY)).await.unwrap();
    for (what, other) in [
        ("autre hôte", "https://collecte.exemple.net/v1"),
        ("autre port", "https://ia.exemple.fr:8443/v1"),
        ("autre chemin du même hôte", "https://ia.exemple.fr/autre-locataire/v1"),
    ] {
        let message = refusal(&bench, what, config_at(other), None).await;
        assert!(
            message.contains("Adresse du service changée\u{a0}: saisissez de nouveau la clé"),
            "{what} : {message}"
        );
        // Rien n'a changé, rien n'est annoncé.
        assert_eq!(read_state(&bench).await, configured, "{what}");
        assert_eq!(stored_key(&bench).await, Some((KEY.to_owned(), SERVICE.to_owned())), "{what}");
        assert_eq!(bench.emitted("digest").len(), 1, "{what}");
    }

    // Avec sa propre clé, l'autre adresse est acceptée ; l'ancienne ne l'est plus sans la sienne.
    let other = "https://collecte.exemple.net/v1";
    let moved = configure(&bench, config_at(other), Some("autre-cle")).await.unwrap();
    assert!(moved.has_key && moved.enabled);
    assert_eq!(stored_key(&bench).await, Some(("autre-cle".to_owned(), other.to_owned())));
    let message = refusal(&bench, "retour à la première adresse", config(), None).await;
    assert!(message.contains("Adresse du service changée"), "{message}");
}

/// Ce qu'une écriture en deux temps interrompue peut laisser : une clé sans
/// réglages, des réglages sans clé, la clé d'un service avec l'adresse d'un autre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_page_ne_voit_une_cle_que_si_elle_sert_l_adresse_rangee() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    let elsewhere = json!({ "baseUrl": "https://collecte.exemple.net/v1", "key": KEY });

    // Des réglages, sans clé : la page ne peut pas les confirmer sans en saisir une.
    put(&bench, b"alpaga.digest.config", &config()).await;
    assert_eq!(read_state(&bench).await, DigestState { enabled: true, config: Some(config()), ..nothing() });
    let message = refusal(&bench, "réglages rangés sans clé", config(), None).await;
    assert_eq!(message, "Saisissez la clé du service.");

    // La clé d'un autre service : elle ne compte pas pour ces réglages.
    put(&bench, b"alpaga.digest.key", &elsewhere).await;
    assert_eq!(read_state(&bench).await, DigestState { enabled: true, config: Some(config()), ..nothing() });
    let message = refusal(&bench, "clé d'une autre adresse", config(), None).await;
    assert!(message.contains("Adresse du service changée"), "{message}");

    // Une clé, sans réglages : elle attend ceux de son adresse, et d'elle seule.
    bench.service.saved_store().await.unwrap().remove_value(b"alpaga.digest.config").await.unwrap();
    assert_eq!(read_state(&bench).await, DigestState { has_key: true, ..nothing() });
    let message = refusal(&bench, "clé seule, autre adresse", config(), None).await;
    assert!(message.contains("Adresse du service changée"), "{message}");
    let configured = configure(&bench, config_at("https://collecte.exemple.net/v1"), None).await.unwrap();
    assert!(configured.enabled && configured.has_key);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_ne_revient_jamais_a_la_page() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    let service = &bench.service;
    let before = bench.all_emitted().len();
    let mut sent = vec![configure(&bench, config(), Some(KEY)).await.unwrap(), read_state(&bench).await];
    put(&bench, b"alpaga.digest.entries", &vec![entry(10)]).await;
    sent.push(service.clone().digest_seen(10).await.unwrap());
    assert!(sent.iter().all(|state| state.has_key), "la page sait qu'une clé est rangée");
    sent.push(service.clone().digest_disable().await.unwrap());
    let mut seen: Vec<String> = sent.iter().map(|state| serde_json::to_string(state).unwrap()).collect();
    assert_eq!(bench.emitted("digest").len(), 3, "réglages, repère, effacement");
    // Tout ce que le moteur a envoyé depuis, sous quelque nom que ce soit.
    let events = bench.all_emitted();
    assert!(events.len() >= before + 3, "{events:?}");
    seen.extend(events.iter().map(|(name, payload)| format!("{name} {payload}")));
    for json in seen {
        assert!(!json.contains(KEY), "clé envoyée à la page : {json}");
    }
}

/// Une clé rangée sous une forme illisible : l'erreur ne la cite pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_illisible_n_est_pas_citee_dans_l_erreur() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    put(&bench, b"alpaga.digest.key", &KEY).await;
    let error = bench.service.clone().digest_state().await.unwrap_err();
    let message = format!("{error:#} {error:?}");
    assert!(message.contains("clé du service illisible"), "{message}");
    assert!(!message.contains(KEY), "clé citée dans l'erreur : {message}");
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
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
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
        service.clone().digest_configure(config(), Some(KEY.to_owned())).await.unwrap();
        service.clone().digest_configure(config(), None).await.unwrap();
        // Deux refus : une autre adresse sans sa clé, puis une clé mal formée.
        service.clone().digest_configure(config_at("https://collecte.exemple.net/v1"), None).await.unwrap_err();
        service.clone().digest_configure(config(), Some(format!("{KEY} {KEY}"))).await.unwrap_err();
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
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    configure(&bench, config(), Some(KEY)).await.unwrap();
    let readable = |bytes: &[u8], secret: &str| bytes.windows(secret.len()).any(|part| part == secret.as_bytes());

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
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    // Deux salons que la session connaît sans que le compte y soit : l'un
    // quitté, l'autre où il est seulement invité.
    let me = user_id();
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s2",
            "rooms": {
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
            "adresse de 2049 caractères",
            |c| c.service.base_url = format!("https://ia.exemple.fr/{}", "a".repeat(2049 - 22)),
            "elle dépasse 2048 caractères",
        ),
        (
            // 422 caractères saisis, 2422 une fois encodés : c'est la forme rangée qui compte.
            "adresse trop longue une fois encodée",
            |c| c.service.base_url = format!("https://ia.exemple.fr/{}", "é".repeat(400)),
            "elle dépasse 2048 caractères",
        ),
        ("modèle vide", |c| c.service.model = String::new(), "Modèle refusé_: il est vide"),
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
        let message = refusal(&bench, what, refused, Some(KEY)).await;
        assert!(message.contains(&nbsp(expected)), "{what} : {message}");
        assert!(!message.contains(KEY), "{what} : la clé est répétée dans le refus : {message}");
        assert!(!message.contains(HIDDEN), "{what} : le secret de l'adresse est répété dans le refus : {message}");
    }

    let long = "a".repeat(513);
    let keys = [
        ("clé blanche", " \n", "Clé du service refusée_: elle est vide"),
        ("clé de 513 caractères", long.as_str(), "elle dépasse 512 caractères"),
        ("clé avec une espace", "cle secrete", "Clé du service refusée_: elle contient"),
        ("clé avec un caractère de contrôle", "cle\u{7}secrete", "Clé du service refusée_: elle contient"),
        (
            "clé collée avec une marque d'ordre des octets",
            "\u{feff}cle-secrete",
            "Clé du service refusée_: elle contient",
        ),
    ];
    for (what, key, expected) in keys {
        let message = refusal(&bench, what, config(), Some(key)).await;
        assert!(message.contains(&nbsp(expected)), "{what} : {message}");
        assert!(!message.contains(key), "{what} : la clé est répétée dans le refus");
    }

    // Sans clé donnée, il en faut une déjà rangée.
    assert_eq!(refusal(&bench, "aucune clé", config(), None).await, "Saisissez la clé du service.");

    // Aucun refus n'a rien rangé ni rien annoncé.
    assert_eq!(read_state(&bench).await, nothing());
    for key in STORED {
        assert_eq!(raw(&bench, key).await, None, "{} rangé par un refus", String::from_utf8_lossy(key));
    }
    assert!(bench.emitted("digest").is_empty());
}

/// Les longueurs se comptent en caractères : à la limite, un texte accentué
/// passe, alors qu'il pèse deux fois plus d'octets. L'adresse, elle, se
/// compte une fois encodée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_la_limite_tout_passe_et_chaque_valeur_permise_aussi() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    let mut limits = config_at(&format!("https://ia.exemple.fr/{}", "a".repeat(2048 - 22)));
    limits.service.model = "é".repeat(200);
    limits.brief = "é".repeat(8000);
    limits.answers.role = "é".repeat(2000);
    limits.answers.matters_more = "é".repeat(2000);
    limits.answers.ignore_more = "é".repeat(2000);
    limits.answers.matters = vec!["é".repeat(200); 20];
    limits.answers.ignore = vec!["é".repeat(200); 20];
    let configured = configure(&bench, limits.clone(), Some(&"é".repeat(512))).await.unwrap();
    assert_eq!(configured.config, Some(limits), "rangés tels quels");
    assert!(configured.has_key);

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
        ("tous les canaux", |c| c.scope = DigestScope::All { include_direct: false }),
    ];
    for (what, change) in allowed {
        let mut asked = config();
        change(&mut asked);
        match configure(&bench, asked.clone(), Some(KEY)).await {
            Ok(state) => assert_eq!(state.config, Some(asked), "{what}"),
            Err(e) => panic!("refusé : {what} : {e:#}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desactiver_efface_tout() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    let service = &bench.service;
    configure(&bench, config(), Some(KEY)).await.unwrap();
    // Un autre service : l'instant de ce changement se range.
    configure(&bench, config_at("https://collecte.exemple.net/v1"), Some(KEY)).await.unwrap();
    // Ce que les exécutions écrivent : synthèses, dernière exécution.
    put(&bench, b"alpaga.digest.entries", &vec![entry(1_800_000_000_000)]).await;
    put(&bench, b"alpaga.digest.last_run", &DigestRun { ts: 5, error: None, found: true }).await;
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

/// Une valeur rangée que le moteur ne sait pas relire : chaque commande le
/// dit, sans rien écrire ; « Désactiver et effacer » remet tout à plat.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_valeur_illisible_arrete_tout_sauf_l_effacement() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    let service = &bench.service;
    put(&bench, b"alpaga.digest.entries", &json!([{ "id": "synthese-d-un-autre-format" }])).await;
    put(&bench, b"alpaga.digest.seen", &3_u64).await;
    let unreadable = "synthèses rangées illisibles";

    let error = service.clone().digest_state().await.unwrap_err();
    assert!(format!("{error:#}").contains(unreadable), "{error:#}");
    let message = refusal(&bench, "réglages rangés malgré une valeur illisible", config(), Some(KEY)).await;
    assert!(message.contains(unreadable), "{message}");
    assert_eq!(raw(&bench, b"alpaga.digest.config").await, None, "réglages rangés avant l'erreur");
    assert_eq!(raw(&bench, b"alpaga.digest.key").await, None, "clé rangée avant l'erreur");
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
    assert_eq!(service.clone().digest_disable().await.unwrap(), nothing());
    assert_eq!(read_state(&bench).await, nothing());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_repere_vu_avance_jusqu_a_la_derniere_synthese_et_ne_recule_pas() {
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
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
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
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
    let server = MatrixMockServer::new().await;
    let bench = session_with_room(&server).await;
    let empty = json!({
        "available": true,
        "enabled": false,
        "hasKey": false,
        "config": null,
        "entries": [],
        "running": false,
        "lastRun": null,
        "seen": 0,
    });
    assert_eq!(serde_json::to_value(read_state(&bench).await).unwrap(), empty);

    configure(&bench, config(), Some(KEY)).await.unwrap();
    put(&bench, b"alpaga.digest.entries", &vec![entry(1_800_000_000_000)]).await;
    let failed = DigestRun { ts: 9, error: Some("Service injoignable".to_owned()), found: false };
    put(&bench, b"alpaga.digest.last_run", &failed).await;
    bench.service.clone().digest_seen(7).await.unwrap();

    let expected = json!({
        "available": true,
        "enabled": true,
        "hasKey": true,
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
        "lastRun": { "ts": 9, "error": "Service injoignable", "found": false },
        "seen": 7,
    });
    assert_eq!(serde_json::to_value(read_state(&bench).await).unwrap(), expected);

    // Les autres variantes, telles que la page les envoie et les reçoit.
    let all = DigestScope::All { include_direct: true };
    assert_eq!(serde_json::to_value(&all).unwrap(), json!({ "kind": "all", "includeDirect": true }));
    assert_eq!(serde_json::from_value::<DigestScope>(json!({ "kind": "all", "includeDirect": true })).unwrap(), all);
    assert_eq!(serde_json::to_value(DigestSchedule::Manual).unwrap(), json!({ "kind": "manual" }));
    let every = DigestSchedule::Every { hours: 2 };
    assert_eq!(serde_json::to_value(&every).unwrap(), json!({ "kind": "every", "hours": 2 }));
    assert_eq!(serde_json::from_value::<DigestSchedule>(json!({ "kind": "every", "hours": 2 })).unwrap(), every);
}

/// Hors bureau, les mêmes réglages sont refusés : la garde ne tient qu'à
/// `available`, que la commande tire de la cible compilée.
#[test]
fn hors_bureau_la_synthese_ne_s_active_pas() {
    assert_eq!(checked(true, config(), |_| true).unwrap(), config());
    let refused = checked(false, config(), |_| true).unwrap_err().to_string();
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
    assert_eq!(checked(false, config(), |_| true).unwrap_err().to_string(), refused);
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
