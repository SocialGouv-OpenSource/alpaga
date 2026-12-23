//! Une exécution de la synthèse (#1021), sur le banc d'essai de
//! `session_tests` : faux serveur Matrix, `/messages` simulé, et de faux
//! iterion (scripts `sh`) à la place du moteur. Sans réseau : le service des
//! réglages porte un nom qui n'existe pas, rien ne peut y partir.
//!
//! La tâche du rythme dort pendant les essais (`TICK`) : ses passages se font
//! à la main, et le rythme y est donné par l'essai.

use std::{collections::HashSet, fs, time::Instant};

use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    },
};
use serde::Serialize;
use serde_json::json;
use tokio::task::{AbortHandle, JoinHandle};
use tracing::instrument::WithSubscriber;

use super::{
    super::{
        super::{
            rooms_tests::{joined, open_session, state, sync},
            session_tests::{Bench, open_for, user_id},
        },
        DigestAnswers, DigestItem, DigestScope, DigestService, DigestSource, SEEN_KEY,
        model::{Cursor, Kind, Message},
    },
    *,
};
use crate::iterion::workflow::tests::{
    Dir, Journal, SAID_ON_STDERR, SAID_ON_STDOUT, entries as listed, failing, fake_engine, finishing, keeping_recipe,
    running, sleeping,
};

/// La clé du service : rien de ce que le moteur rend, annonce ou journalise ne la contient.
const KEY: &str = "sk-FACTICE-essai-1021-execution-5d2e8a";
/// Le service des réglages, tel qu'ils le rangent : un nom qui n'existe pas.
const SERVICE: &str = "https://modeles.exemple.invalid/v1";
/// Un autre service, qui n'existe pas davantage.
const ELSEWHERE: &str = "https://autres-modeles.exemple.invalid/v1";
const BRIEF: &str = "Ce qui touche la mise en production.";
const ROOM: &str = "!atlas:localhost";
/// L'autre membre du canal : « Autre Membre ».
const OTHER: &str = "@autre:localhost";
/// Un compte dont la partie locale se reconnaît : elle ne part jamais.
const STRANGER: &str = "@reconnaissable:localhost";
/// Garde-fou des attentes : au-delà, l'essai échoue au lieu de rester bloqué.
const WAIT: Duration = Duration::from_secs(60);
/// Ce qu'iterion dit d'un échec dont il ne donne pas le code.
const FAILED_WITHOUT_CODE: &str = "La synthèse a échoué (statut failed, code inconnu).";
/// Ce qu'un service écrirait autour de la clé qu'il refuse.
const SAID_ABOUT_KEY: &str = "texte-factice-du-service-sur-la-cle";

/// Le salon du banc : sa création, l'arrivée du compte, puis `more`.
fn room(more: Vec<Value>) -> Value {
    let me = user_id();
    let mut events = vec![
        state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
        state("m.room.member", &me, &me, "$arrivee", 2, json!({ "membership": "join" })),
    ];
    events.extend(more);
    joined(events, vec![])
}

/// Un canal nommé « Projet Atlas », où `OTHER` s'appelle « Autre Membre ».
fn channel() -> Value {
    let named = json!({ "membership": "join", "displayname": "Autre Membre" });
    room(vec![
        state("m.room.name", "", OTHER, "$nom", 3, json!({ "name": "Projet Atlas" })),
        state("m.room.member", OTHER, OTHER, "$membre", 4, named),
    ])
}

/// Une session ouverte, le salon du banc rejoint.
async fn session_in(server: &MatrixMockServer, room: Value) -> Bench {
    let bench = open_session(server).await;
    sync(&bench, server, json!({ "next_batch": "s1", "rooms": { "join": { ROOM: room } } })).await;
    bench
}

/// Une session ouverte sur le canal « Projet Atlas ».
async fn session(server: &MatrixMockServer) -> Bench {
    session_in(server, channel()).await
}

/// Un message texte du canal, écrit par `sender` il y a `minutes` minutes.
fn text_from(sender: &str, id: &str, minutes: u64, body: &str) -> Value {
    json!({
        "type": "m.room.message", "sender": sender, "event_id": id, "room_id": ROOM,
        "origin_server_ts": now_ms() - minutes * 60_000,
        "content": { "msgtype": "m.text", "body": body },
    })
}

fn text(id: &str, minutes: u64, body: &str) -> Value {
    text_from(OTHER, id, minutes, body)
}

/// Deux messages récents du canal : « $m2 » est le dernier.
fn two_messages() -> Vec<Value> {
    vec![text("$m2", 1, "La recette est finie."), text("$m1", 2, "La mise en production est jeudi.")]
}

fn messages_path() -> String {
    format!("/_matrix/client/v3/rooms/{ROOM}/messages")
}

/// Ce que le serveur rend à `/messages` pour le canal : une page, `events` du
/// plus récent au plus ancien.
fn page(events: Vec<Value>) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "start": "debut", "end": null, "chunk": events, "state": [] }))
}

/// Pose l'historique du canal sur le faux serveur.
async fn history(server: &MatrixMockServer, events: Vec<Value>) {
    Mock::given(method("GET")).and(path(messages_path())).respond_with(page(events)).mount(server.server()).await;
}

/// Des réglages que tout accepte, sur le canal du banc, sans rythme.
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
            role: String::new(),
            matters: Vec::new(),
            matters_more: String::new(),
            ignore: Vec::new(),
            ignore_more: String::new(),
            length: "short".to_owned(),
            grouping: "priority".to_owned(),
        },
        schedule: DigestSchedule::Manual,
        banner: false,
    }
}

fn every(hours: u8) -> DigestConfig {
    DigestConfig { schedule: DigestSchedule::Every { hours }, ..config() }
}

/// Active la synthèse avec ces réglages et la clé du banc.
async fn configure(bench: &Bench, config: DigestConfig) -> DigestState {
    bench.service.clone().digest_configure(config, Some(KEY.to_owned())).await.expect("réglages acceptés")
}

async fn run(bench: &Bench) -> Result<DigestState> {
    bench.service.clone().digest_run_now().await
}

async fn read_state(bench: &Bench) -> DigestState {
    bench.service.clone().digest_state().await.expect("état lisible")
}

/// Range une valeur telle qu'une exécution, ou une version précédente, la laisse.
async fn put<T: Serialize>(bench: &Bench, key: &[u8], value: &T) {
    bench.service.saved_store().await.unwrap().write_value(key, value).await.unwrap();
}

/// La valeur telle que la base la garde, sans passer par le déchiffrement.
async fn raw(bench: &Bench, key: &[u8]) -> Option<Vec<u8>> {
    bench.service.client().await.unwrap().state_store().get_custom_value(key).await.unwrap()
}

/// La dernière exécution et les repères, tels qu'ils sont rangés.
async fn progress(bench: &Bench) -> Option<Progress> {
    bench.service.saved_store().await.unwrap().read_value(LAST_RUN_KEY).await.expect("dernière exécution lisible")
}

async fn cursors(bench: &Bench) -> Cursors {
    progress(bench).await.map(|progress| progress.cursors).unwrap_or_default()
}

/// Les repères rangés : pour chaque canal, l'identifiant du dernier événement lu.
async fn read_up_to(bench: &Bench) -> Vec<(String, String)> {
    cursors(bench).await.into_iter().map(|(room, cursor)| (room, cursor.event_id)).collect()
}

/// Le canal du banc, lu jusqu'à l'événement `event_id`.
fn up_to(event_id: &str) -> Vec<(String, String)> {
    vec![(ROOM.to_owned(), event_id.to_owned())]
}

async fn store_dir(bench: &Bench) -> PathBuf {
    bench.service.active.lock().await.as_ref().expect("session ouverte").store_dir.clone()
}

/// Le dossier des lancements d'iterion de la session.
async fn runs_dir(bench: &Bench) -> PathBuf {
    store_dir(bench).await.join(RUN_DIR)
}

/// « Installe » sur le banc le faux iterion `script`.
fn install(bench: &Bench, dir: &Dir, script: &str) {
    bench.set_engine(fake_engine(&dir.0, script));
}

/// Entre guillemets simples, pour un script `sh`.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_str().expect("chemin lisible").replace('\'', r"'\''"))
}

/// Un faux iterion qui dit qu'il a démarré (`started`), attend `release`
/// deux minutes au plus, puis réussit avec `output`.
fn gated(started: &Path, release: &Path, output: &Value) -> String {
    format!(
        "touch {}\nturns=0\nwhile [ ! -e {} ] && [ $turns -lt 2400 ]; do sleep 0.05; turns=$((turns + 1)); done\n{}",
        quoted(started),
        quoted(release),
        finishing(recipe::NODE, output)
    )
}

/// Un faux iterion qui échoue en citant la clé reçue, comme un service la
/// citerait dans son refus : à la place du code, entière, entre guillemets
/// échappés, tronquée, et sur sa sortie d'erreur.
fn quoting_key() -> String {
    format!(
        r#"key=$OPENAI_COMPATIBLE_API_KEY
short=$(printf '%s' "$key" | cut -c1-14)
cat <<FIN
{{
  "error": "[$key] node \"digest\" execution failed: API error 401: Incorrect API key provided: $key, soit \"$key\" ou $short… {SAID_ABOUT_KEY}",
  "run_id": "01a29d6a-d535-748c-ab17-4ede19bfe294",
  "status": "failed",
  "store": "/travail/store",
  "workflow": "alpaga_digest_run (alpaga_digest)"
}}
FIN
echo "Delegation failed [digest]: API error 401: Incorrect API key provided: $key {SAID_ABOUT_KEY}" >&2
exit 1
"#
    )
}

/// Ce qu'un moteur ne doit jamais redire d'un service qui cite la clé.
fn hidden() -> [&'static str; 4] {
    [KEY, &KEY[..14], SAID_ABOUT_KEY, "Incorrect API key"]
}

/// Les fuites : chaque texte de `said` lu dans un des `places` (son nom, puis
/// ce qui y a été rendu, annoncé ou journalisé).
fn leaks(places: &[(&str, &str)], said: &[&str]) -> Vec<String> {
    let found = |(place, text): &(&str, &str)| {
        said.iter().filter(|said| text.contains(**said)).map(|said| format!("{place} : {said}")).collect::<Vec<_>>()
    };
    places.iter().flat_map(found).collect()
}

/// Une sortie du modèle qui donne une synthèse d'un point, tiré du premier message du lot.
fn summary_output() -> Value {
    json!({
        "nothing": false,
        "title": "Mise en production",
        "points": [{
            "title": "Jeudi", "summary": "La mise en production est jeudi.", "importance": "act", "sources": ["m1"],
        }],
    })
}

/// Une sortie du modèle qui n'a rien à signaler.
fn nothing_output() -> Value {
    json!({ "nothing": true, "title": "", "points": [] })
}

/// Une synthèse rangée, la `n`-ième.
fn stored(n: u64) -> DigestEntry {
    DigestEntry {
        id: format!("synthese-{n}"),
        ts: n,
        title: format!("Synthèse {n}"),
        items: vec![DigestItem {
            title: "Point".to_owned(),
            summary: "Résumé du point.".to_owned(),
            importance: "info".to_owned(),
            sources: vec![DigestSource {
                room_id: ROOM.to_owned(),
                room_name: "Projet Atlas".to_owned(),
                event_id: "$m1".to_owned(),
                thread_root: None,
                sender: OTHER.to_owned(),
                sender_name: "Autre Membre".to_owned(),
                ts: n,
                excerpt: "Extrait du message.".to_owned(),
            }],
        }],
        from: n,
        to: n,
        rooms: 1,
        messages: 1,
        truncated: false,
    }
}

/// Un message d'un lot, à l'heure `ts`.
fn message(ts: Option<u64>) -> Message {
    Message {
        id: "m1".to_owned(),
        room_id: ROOM.to_owned(),
        room_name: "Projet Atlas".to_owned(),
        event_id: "$m1".to_owned(),
        thread_root: None,
        sender: OTHER.to_owned(),
        sender_name: "Autre Membre".to_owned(),
        own: false,
        ts,
        kind: Kind::Text,
        text: "Bonjour".to_owned(),
    }
}

/// Attend un fait, la patience des essais au plus.
async fn until(what: &str, mut seen: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !seen() {
        assert!(Instant::now() < deadline, "jamais vu : {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Lance une exécution dans une tâche : l'essai agit pendant qu'elle tourne.
fn start(bench: &Bench) -> JoinHandle<Result<DigestState>> {
    tokio::spawn(bench.service.clone().digest_run_now())
}

/// Ce qu'une tâche rend, une fois finie.
async fn ended<T>(task: JoinHandle<T>) -> T {
    tokio::time::timeout(WAIT, task).await.expect("la tâche finit").expect("la tâche ne panique pas")
}

/// Le refus, avec toutes ses causes, comme la page le reçoit ; l'essai s'arrête si c'est accepté.
fn refusal<T>(what: &str, result: Result<T>) -> String {
    match result {
        Ok(_) => panic!("accepté : {what}"),
        Err(e) => format!("{e:#}"),
    }
}

/// Les états de la synthèse annoncés à la page, dans l'ordre : leur `running`.
fn announced(bench: &Bench) -> Vec<bool> {
    bench.emitted("digest").iter().map(|state| state["running"] == json!(true)).collect()
}

/// Tout ce que le moteur a envoyé à la page, en texte.
fn sent(bench: &Bench) -> String {
    bench.all_emitted().iter().map(|(name, payload)| format!("{name} {payload}\n")).collect()
}

/// Le résultat de `work`, et ce que le moteur écrit dans le journal pendant
/// ce temps, au niveau le plus bavard. Un témoin prouve que l'abonné capte.
/// Ce qu'un fil bloquant journalise n'y est pas : c'est l'affaire des essais
/// du lancement (`workflow_tests`).
async fn with_journal<T>(work: impl Future<Output = T>) -> (T, String) {
    let journal = Journal::default();
    let result = async {
        tracing::info!("temoin-du-journal");
        work.await
    }
    .with_subscriber(journal.subscriber())
    .await;
    let written = journal.text();
    assert!(written.contains("temoin-du-journal"), "le journal ne capte rien : {written}");
    (result, written)
}

/// La tâche du rythme de la session, si elle en a une.
async fn rhythm(bench: &Bench) -> Option<AbortHandle> {
    let active = bench.service.active.lock().await;
    active.as_ref().expect("session ouverte").digest.task.as_ref().map(|task| task.inner().abort_handle())
}

/// Un ticket fait à la main, pour la base `store_dir`.
async fn ticket(bench: &Bench, store_dir: PathBuf, handle: Handle) -> Ticket {
    Ticket { store_dir, client: bench.service.client().await.unwrap(), handle }
}

/// Les demandes de `/messages` reçues par le faux serveur.
async fn history_asked(server: &MatrixMockServer) -> usize {
    let requests = server.server().received_requests().await.expect("le faux serveur garde ses requêtes");
    requests.iter().filter(|request| request.url.path() == messages_path()).count()
}

// ------------------------------------------------------------ une exécution

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_reperes_n_avancent_qu_apres_une_execution_reussie() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();

    // Un échec d'iterion : il est noté, et le canal garde son repère.
    install(&bench, &dir, &failing());
    let failed = run(&bench).await.expect("un échec de l'exécution n'est pas une erreur de la commande");
    let last = failed.last_run.expect("exécution notée");
    assert_eq!(last.error.as_deref(), Some("La synthèse a échoué (statut failed, code MODEL_UNAVAILABLE)."));
    assert!(!last.found && failed.entries.is_empty(), "aucune synthèse après un échec");
    assert!(read_up_to(&bench).await.is_empty(), "repère avancé par une exécution en échec");
    assert!(listed(&runs_dir(&bench).await).is_empty(), "rien ne reste du lancement");

    // Une réussite : la synthèse est rangée, et le repère est au dernier événement lu.
    install(&bench, &dir, &finishing(recipe::NODE, &summary_output()));
    let done = run(&bench).await.unwrap();
    let last = done.last_run.clone().expect("exécution notée");
    assert_eq!((last.error, last.found), (None, true));
    assert_eq!(read_up_to(&bench).await, up_to("$m2"), "repères rangés après une réussite");
    let [entry] = done.entries.as_slice() else { panic!("une synthèse rangée : {:?}", done.entries) };
    assert_eq!(entry.title, "Mise en production");
    assert_eq!((entry.rooms, entry.messages, entry.truncated), (1, 2, false));
    assert_eq!(entry.items[0].sources[0].event_id, "$m1");
    assert_eq!(entry.items[0].sources[0].sender_name, "Autre Membre");
    assert!(entry.from <= entry.to && entry.to <= entry.ts, "{entry:?}");
    assert!(listed(&runs_dir(&bench).await).is_empty(), "rien ne reste du lancement");
    assert_eq!(read_state(&bench).await, done, "l'état relu est celui que la commande rend");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rien_a_signaler_avance_les_reperes_sans_ecrire_de_synthese() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &nothing_output()));

    let done = run(&bench).await.unwrap();
    assert!(done.entries.is_empty(), "aucune synthèse : {:?}", done.entries);
    assert_eq!(raw(&bench, ENTRIES_KEY).await, None, "rien n'est rangé parmi les synthèses");
    let last = done.last_run.expect("exécution notée");
    assert_eq!((last.error, last.found), (None, false));
    // La même valeur porte la dernière exécution et les repères.
    assert_eq!(read_up_to(&bench).await, up_to("$m2"), "repères rangés sans rien à signaler");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_sortie_refusee_note_l_echec_et_garde_les_reperes() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    // Le canal a déjà été lu jusqu'à « $m1 ».
    let before = Progress {
        run: DigestRun { ts: 5, error: None, found: false },
        cursors: Cursors::from([(ROOM.to_owned(), Cursor { event_id: "$m1".to_owned(), ts: 5 })]),
    };
    put(&bench, LAST_RUN_KEY, &before).await;
    let dir = Dir::new();
    let unusable = json!({ "nothing": false, "title": "Titre", "points": "pas un tableau" });
    install(&bench, &dir, &finishing(recipe::NODE, &unusable));

    let done = run(&bench).await.unwrap();
    let last = done.last_run.expect("exécution notée");
    assert_eq!(last.error.as_deref(), Some("Le service a rendu une réponse inutilisable."));
    assert!(!last.found && done.entries.is_empty());
    assert_eq!(read_up_to(&bench).await, up_to("$m1"), "repères rangés après une sortie refusée");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_derniere_execution_et_les_reperes_se_rangent_en_une_valeur() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &summary_output()));

    // Une dernière exécution rangée seule, sans repères : l'exécution suivante part, de zéro.
    put(&bench, LAST_RUN_KEY, &DigestRun { ts: 5, error: None, found: true }).await;
    assert!(read_up_to(&bench).await.is_empty(), "une exécution rangée seule se relit sans repères");
    let done = run(&bench).await.expect("une exécution part d'une dernière exécution rangée seule");
    assert_eq!(done.entries.len(), 1, "{:?}", done.last_run);

    // Ce qu'elle range se relit comme la dernière exécution de l'état, et porte les repères.
    let kept = progress(&bench).await.expect("dernière exécution rangée");
    assert_eq!(read_state(&bench).await.last_run, Some(kept.run.clone()));
    assert_eq!(done.last_run, Some(kept.run));
    assert_eq!(read_up_to(&bench).await, up_to("$m2"), "repères rangés avec la dernière exécution");
    let value: Value = bench.service.saved_store().await.unwrap().read_value(LAST_RUN_KEY).await.unwrap();
    let mut fields: Vec<&str> = value.as_object().expect("un objet").keys().map(String::as_str).collect();
    fields.sort_unstable();
    assert_eq!(fields, ["cursors", "error", "found", "ts"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_lot_vide_ne_lance_pas_iterion_et_avance_les_reperes() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    // Le canal a été lu, et ne porte qu'une réaction : aucun message à garder.
    let reaction = json!({
        "type": "m.reaction", "sender": OTHER, "event_id": "$reaction", "room_id": ROOM,
        "origin_server_ts": now_ms() - 60_000,
        "content": { "m.relates_to": { "rel_type": "m.annotation", "event_id": "$ancien", "key": "+1" } },
    });
    history(&server, vec![reaction]).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));

    let done = run(&bench).await.unwrap();
    assert!(!launched.exists(), "iterion lancé sur un lot vide");
    let last = done.last_run.expect("exécution notée");
    assert_eq!((last.error, last.found), (None, false));
    assert!(done.entries.is_empty());
    assert_eq!(read_up_to(&bench).await, up_to("$reaction"), "repères rangés après un lot vide");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn si_aucun_canal_n_a_pu_etre_lu_l_echec_est_note_et_les_reperes_restent() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    // Le serveur refuse l'historique du canal : il est sauté.
    Mock::given(method("GET"))
        .and(path(messages_path()))
        .respond_with(ResponseTemplate::new(404))
        .mount(server.server())
        .await;
    configure(&bench, config()).await;
    let before = Progress {
        run: DigestRun { ts: 5, error: None, found: false },
        cursors: Cursors::from([(ROOM.to_owned(), Cursor { event_id: "$m1".to_owned(), ts: 5 })]),
    };
    put(&bench, LAST_RUN_KEY, &before).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));

    let done = run(&bench).await.unwrap();
    assert_eq!(history_asked(&server).await, 1, "le canal a bien été demandé");
    assert_eq!(done.last_run.expect("exécution notée").error.as_deref(), Some("Aucun canal n'a pu être lu."));
    assert!(!launched.exists(), "iterion lancé sans lot");
    assert_eq!(read_up_to(&bench).await, up_to("$m1"), "repères rangés sans canal lu");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn aucun_identifiant_matrix_ne_part_vers_iterion() {
    let server = MatrixMockServer::new().await;
    // Un salon sans nom, et un auteur sans fiche de membre.
    let bench = session_in(&server, room(Vec::new())).await;
    history(&server, vec![text_from(STRANGER, "$m1", 1, "La mise en production est jeudi.")]).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let received = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&received, recipe::NODE, &summary_output()));

    let done = run(&bench).await.unwrap();
    let recipe = fs::read_to_string(&received).expect("iterion a été lancé, et a reçu une recette");
    for expected in ["Canal sans nom", "Membre", "La mise en production est jeudi."] {
        assert!(recipe.contains(expected), "«\u{a0}{expected}\u{a0}» absent de la recette : {recipe}");
    }
    for identifier in [STRANGER, "reconnaissable", ROOM, "localhost", "$m1", "@", "!"] {
        assert!(!recipe.contains(identifier), "«\u{a0}{identifier}\u{a0}» dans la recette : {recipe}");
    }
    // Sur l'appareil, la source garde de quoi retrouver le message.
    let source = &done.entries[0].items[0].sources[0];
    assert_eq!((source.sender.as_str(), source.room_id.as_str(), source.event_id.as_str()), (STRANGER, ROOM, "$m1"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_consigne_et_les_dix_derniers_titres_sont_donnes_au_modele() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    put(&bench, ENTRIES_KEY, &(1..=12).map(stored).collect::<Vec<_>>()).await;
    let dir = Dir::new();
    let received = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&received, recipe::NODE, &nothing_output()));

    run(&bench).await.unwrap();
    let recipe: Value = serde_json::from_slice(&fs::read(&received).expect("iterion a été lancé")).unwrap();
    let vars = &recipe["preset_vars"];
    let titles: Vec<String> = (3..=12).map(|n| format!("Synthèse {n}")).collect();
    assert_eq!(vars["recent_json"], json!(titles), "les dix dernières, de la plus ancienne à la plus récente");
    assert_eq!(vars["instruction_json"], json!({ "consigne": BRIEF }));
    assert_eq!(vars["messages_json"].as_array().map(Vec::len), Some(2));
}

/// Le faux iterion écrit ce qu'il reçoit : la clé rangée, pour la racine de
/// l'adresse rangée, le modèle et l'effort des réglages.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn iterion_recoit_la_cle_rangee_pour_l_adresse_rangee() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let (env, args) = (dir.0.join("environnement"), dir.0.join("arguments"));
    let script = format!(
        "env > {}\nprintf '%s\\n' \"$@\" > {}\n{}",
        quoted(&env),
        quoted(&args),
        finishing(recipe::NODE, &nothing_output())
    );
    install(&bench, &dir, &script);

    run(&bench).await.unwrap();
    let env = fs::read_to_string(&env).unwrap_or_default();
    let has = |line: &str| env.lines().any(|seen| seen == line);
    assert!(has(&format!("OPENAI_COMPATIBLE_API_KEY={KEY}")), "la clé rangée n'est pas arrivée à iterion");
    assert!(has("OPENAI_COMPATIBLE_BASE_URL=https://modeles.exemple.invalid"), "l'adresse rangée, sans son /v1");
    assert!(!env.contains("ITERION_LLM_ENDPOINT_ALLOW_PRIVATE"), "une adresse privée n'est jamais permise ici");
    let args = fs::read_to_string(&args).unwrap_or_default();
    let args: Vec<&str> = args.lines().collect();
    let after = |flag: &str| args.iter().position(|arg| *arg == flag).and_then(|at| args.get(at + 1)).copied();
    assert_eq!(after("--model"), Some("digest=openai_compatible/modele-essai"));
    assert_eq!(after("--effort-for"), Some("medium"));
}

// ------------------------------------------------------------ la clé (P1)

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_rangee_ne_sert_que_l_adresse_pour_laquelle_elle_a_ete_saisie() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    let store = bench.service.saved_store().await.unwrap();
    let served = |base_url: &'static str| {
        let store = &store;
        async move { secret::service(store, base_url).await.expect("clé lisible").is_some() }
    };
    assert!(!served(SERVICE).await, "un service sans clé rangée");
    secret::keep(&store, SERVICE, KEY).await.unwrap();
    for (what, other) in [
        ("autre hôte", ELSEWHERE),
        ("autre port", "https://modeles.exemple.invalid:8443/v1"),
        ("autre chemin du même hôte", "https://modeles.exemple.invalid/autre-locataire/v1"),
        ("même hôte sans son chemin", "https://modeles.exemple.invalid"),
    ] {
        assert!(!served(other).await, "{what} : la clé d'une autre adresse est rendue");
    }
    assert!(served(SERVICE).await, "le service de l'adresse rangée");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_cle_donnee_une_autre_adresse_ne_recoit_rien() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
    let before = bench.emitted("digest").len();

    let models = bench.service.clone().digest_models(ELSEWHERE.to_owned(), None).await;
    assert_eq!(refusal("liste des modèles d'une autre adresse", models), "Saisissez la clé de ce service.");
    let elsewhere =
        DigestConfig { service: DigestService { base_url: ELSEWHERE.to_owned(), ..config().service }, ..config() };
    let preview = bench.service.clone().digest_preview(elsewhere, None).await;
    assert_eq!(refusal("aperçu pour une autre adresse", preview), "Saisissez la clé de ce service.");

    assert!(!launched.exists(), "iterion lancé avec la clé d'une autre adresse");
    assert_eq!(history_asked(&server).await, 0, "aucun canal n'est lu pour un aperçu refusé");
    assert_eq!(bench.emitted("digest").len(), before, "un refus n'annonce rien");
}

/// Aucun autre fichier de la synthèse ne lit la clé rangée par son nom.
#[test]
fn seul_le_fichier_de_la_cle_nomme_la_cle_rangee() {
    let matrix = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("matrix");
    let mut sources = vec![matrix.join("digest.rs")];
    sources.extend(fs::read_dir(matrix.join("digest")).unwrap().map(|entry| entry.unwrap().path()));
    let name = |source: &Path| source.file_name().unwrap().to_string_lossy().into_owned();
    // Témoin : le fichier de la clé est bien lu, et la nomme.
    let secret = sources.iter().find(|source| name(source) == "secret.rs").expect("secret.rs parmi les sources lues");
    assert!(fs::read_to_string(secret).unwrap().contains("alpaga.digest.key"));
    let judged: Vec<&PathBuf> =
        sources.iter().filter(|source| name(source) != "secret.rs" && !name(source).ends_with("_tests.rs")).collect();
    assert!(judged.iter().any(|source| name(source) == "run.rs") && judged.len() >= 7, "{judged:?}");
    for source in judged {
        let text = fs::read_to_string(source).unwrap();
        for named in ["alpaga.digest.key", "SECRET_KEY", "StoredKey"] {
            assert!(!text.contains(named), "{} nomme la clé rangée ({named})", name(source));
        }
    }
}

// ------------------------------------------------------------ les phrases (P3, P10)

#[test]
fn chaque_issue_a_sa_phrase() {
    let phrase = |outcome: Outcome| finished(outcome).err().map(|Failure(phrase)| phrase);
    let failed = |status: Option<&str>, code: Option<&str>| {
        phrase(Outcome::Failed { status: status.and_then(Label::parse), code: code.and_then(Label::parse) })
    };
    assert_eq!(phrase(Outcome::KeyRefused).as_deref(), Some("Le service refuse la clé."));
    assert_eq!(phrase(Outcome::Saturated).as_deref(), Some("Le service est saturé\u{a0}: réessayez plus tard."));
    assert_eq!(phrase(Outcome::TimedOut).as_deref(), Some("La synthèse n'a pas fini à temps\u{a0}: arrêtée."));
    assert_eq!(phrase(Outcome::Stopped).as_deref(), Some("La synthèse a été arrêtée."));
    assert_eq!(
        failed(Some("failed"), Some("MODEL_UNAVAILABLE")).as_deref(),
        Some("La synthèse a échoué (statut failed, code MODEL_UNAVAILABLE).")
    );
    assert_eq!(
        failed(Some("finished"), None).as_deref(),
        Some("La synthèse a échoué (statut finished, code inconnu).")
    );
    assert_eq!(failed(None, None).as_deref(), Some("La synthèse a échoué (statut inconnu, code inconnu)."));
    // Seule une issue finie rend la sortie du modèle.
    assert_eq!(finished(Outcome::Finished(nothing_output())), Ok(nothing_output()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_echec_d_iterion_ne_laisse_que_des_phrases_du_moteur() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &failing());

    let (failed, journal) = with_journal(run(&bench)).await;
    let failed = failed.unwrap();
    let (state, events) = (serde_json::to_string(&failed).unwrap(), sent(&bench));
    let places = [("état rendu", state.as_str()), ("annonce", events.as_str()), ("journal", journal.as_str())];
    let said = [SAID_ON_STDOUT, SAID_ON_STDERR, "API error", "Delegation failed"];
    assert_eq!(leaks(&places, &said), Vec::<String>::new(), "texte du service redit par le moteur");
    // Ce qui est dit de l'échec, à la page comme au journal : la phrase du moteur.
    let phrase = "La synthèse a échoué (statut failed, code MODEL_UNAVAILABLE).";
    assert_eq!(failed.last_run.as_ref().and_then(|run| run.error.as_deref()), Some(phrase));
    assert!(journal.contains(&format!("exécution finie, échec : {phrase}")), "le journal dit l'issue : {journal}");
}

/// Un service qui cite la clé dans son refus : l'exécution n'en redit rien, ni
/// dans l'état rendu, ni dans ce qu'elle annonce, ni dans le journal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_execution_ne_redit_ni_la_cle_ni_le_texte_du_service() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &quoting_key());

    let (failed, journal) = with_journal(run(&bench)).await;
    let failed = failed.unwrap();
    let (state, events) = (serde_json::to_string(&failed).unwrap(), sent(&bench));
    let places = [("état rendu", state.as_str()), ("annonce", events.as_str()), ("journal", journal.as_str())];
    assert_eq!(leaks(&places, &hidden()), Vec::<String>::new(), "clé ou texte du service redit par le moteur");
    assert_eq!(failed.last_run.as_ref().and_then(|run| run.error.as_deref()), Some(FAILED_WITHOUT_CODE));
    assert!(journal.contains(FAILED_WITHOUT_CODE), "le journal dit l'issue : {journal}");
}

/// Le même service, pour un aperçu : son refus est une phrase du moteur.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_apercu_ne_redit_ni_la_cle_ni_le_texte_du_service() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    let dir = Dir::new();
    install(&bench, &dir, &quoting_key());

    // La clé est donnée avec l'aperçu : rien n'est encore rangé.
    let preview = bench.service.clone().digest_preview(config(), Some(KEY.to_owned()));
    let (refused, journal) = with_journal(preview).await;
    let Err(refused) = refused else { panic!("un aperçu rendu malgré l'échec d'iterion") };
    let (shown, events) = (format!("{refused:#} {refused:?}"), sent(&bench));
    let places = [("refus", shown.as_str()), ("annonce", events.as_str()), ("journal", journal.as_str())];
    assert_eq!(leaks(&places, &hidden()), Vec::<String>::new(), "clé ou texte du service redit par le moteur");
    assert_eq!(format!("{refused:#}"), FAILED_WITHOUT_CODE);
    assert!(journal.contains(FAILED_WITHOUT_CODE), "le journal dit l'issue : {journal}");
    assert_eq!(raw(&bench, LAST_RUN_KEY).await, None, "un aperçu en échec ne note rien");
}

/// Le même service, pour la liste des modèles : un refus qui cite la clé
/// reçue, entière, échappée et tronquée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_des_modeles_ne_redit_ni_la_cle_ni_le_texte_du_service() {
    let service = MockServer::start().await;
    let body = json!({ "error": {
        "message": format!("Incorrect API key provided: {KEY}, soit \"{KEY}\" ou {}… {SAID_ABOUT_KEY}", &KEY[..14]),
    } });
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(401).set_body_json(body))
        .mount(&service)
        .await;
    let local = Service::local(service.uri(), KEY.to_owned());

    let (refused, journal) = with_journal(models_of(&local)).await;
    let Err(refused) = refused else { panic!("une liste rendue malgré le refus du service") };
    // Le faux serveur est repris d'une réserve : une demande d'un autre essai peut encore y arriver.
    let asked: Vec<String> =
        service.received_requests().await.unwrap().iter().map(|request| request.url.path().to_owned()).collect();
    let times = asked.iter().filter(|path| *path == "/v1/models").count();
    assert_eq!(times, 1, "la liste des modèles a bien été demandée au service, une fois : {asked:?}");
    let shown = format!("{refused:#} {refused:?}");
    let places = [("refus", shown.as_str()), ("journal", journal.as_str())];
    assert_eq!(leaks(&places, &hidden()), Vec::<String>::new(), "clé ou texte du service redit par le moteur");
    assert!(shown.contains("401"), "le code du refus est dit : {shown}");
}

// ------------------------------------------------------------ la liste des modèles

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_des_modeles_ne_garde_que_ceux_que_les_reglages_acceptent() {
    let service = MockServer::start().await;
    let ids = ["modele-a", "", "avec une espace", "invisible\u{200b}", "fournisseur/modele-b=c"];
    let mut data: Vec<Value> = ids.iter().map(|id| json!({ "id": id })).collect();
    data.push(json!({ "id": "x".repeat(201) }));
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": data })))
        .mount(&service)
        .await;
    let models = models_of(&Service::local(service.uri(), KEY.to_owned())).await.unwrap();
    assert_eq!(models, ["modele-a", "fournisseur/modele-b=c"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_des_modeles_refuse_une_adresse_que_les_reglages_refusent() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    let models = |base_url: &str| bench.service.clone().digest_models(base_url.to_owned(), Some(KEY.to_owned()));
    let refused = refusal("adresse en http", models("http://modeles.exemple.invalid/v1").await);
    assert_eq!(refused, "Adresse du service refusée\u{a0}: elle doit commencer par https://.");
    // Une adresse que seule la règle des réglages refuse ainsi : rien d'autre ne dit « illisible ».
    let refused = refusal("adresse sans schéma", models("modeles.exemple.invalid/v1").await);
    assert_eq!(refused, "Adresse du service illisible\u{a0}: elle doit commencer par https://.");
    // Une clé mal formée n'est donnée à aucune adresse.
    let spaced = bench.service.clone().digest_models(SERVICE.to_owned(), Some("cle factice".to_owned())).await;
    assert!(refusal("clé avec une espace", spaced).contains("Clé du service refusée"));
}

// ------------------------------------------------------------ la place et l'annonce (P7)

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lancer_maintenant_rend_l_etat_une_fois_l_execution_finie() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let (started, release) = (dir.0.join("demarre"), dir.0.join("libere"));
    install(&bench, &dir, &gated(&started, &release, &summary_output()));
    let before = announced(&bench).len();

    let running = start(&bench);
    until("iterion lancé", || started.exists()).await;
    // Pendant l'exécution : annoncée en cours, et l'état le dit.
    assert_eq!(announced(&bench)[before..], [true], "une annonce, exécution en cours");
    assert!(read_state(&bench).await.running, "l'état lu pendant l'exécution");
    assert!(!running.is_finished(), "la commande attend la fin de l'exécution");

    fs::write(&release, "").unwrap();
    let done = ended(running).await.unwrap();
    assert!(!done.running, "l'état rendu est celui d'une exécution finie");
    assert_eq!(done.last_run.as_ref().map(|run| run.found), Some(true));
    assert_eq!(done.entries.len(), 1);
    assert_eq!(announced(&bench)[before..], [true, false]);
    assert_eq!(bench.emitted("digest").last(), Some(&serde_json::to_value(&done).unwrap()), "le dernier état annoncé");
    assert!(!read_state(&bench).await.running);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_seule_execution_a_la_fois() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let (started, release) = (dir.0.join("demarre"), dir.0.join("libere"));
    install(&bench, &dir, &gated(&started, &release, &summary_output()));

    let first = start(&bench);
    until("iterion lancé", || started.exists()).await;
    let announced_before = announced(&bench).len();
    // Une seconde demande, puis un aperçu : refusés aussitôt, sans rien annoncer.
    let second = tokio::time::timeout(Duration::from_secs(20), run(&bench)).await;
    let Ok(second) = second else { panic!("une seconde exécution est partie pendant la première") };
    assert_eq!(refusal("seconde exécution", second), "Une synthèse est déjà en cours.");
    let preview = bench.service.clone().digest_preview(config(), None);
    let Ok(preview) = tokio::time::timeout(Duration::from_secs(20), preview).await else {
        panic!("un aperçu est parti pendant une exécution")
    };
    assert_eq!(refusal("aperçu pendant une exécution", preview), "Une synthèse est déjà en cours.");
    assert_eq!(announced(&bench).len(), announced_before, "un refus n'annonce rien");

    // La première finit normalement.
    fs::write(&release, "").unwrap();
    let done = ended(first).await.unwrap();
    assert_eq!((done.entries.len(), done.running), (1, false));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_echec_apres_la_prise_de_la_place_la_libere() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;

    // Des réglages sans clé rangée.
    put(&bench, CONFIG_KEY, &config()).await;
    let without_key = run(&bench).await;
    assert_eq!(announced(&bench), [true, false], "la fin de l'exécution est annoncée");
    assert!(!read_state(&bench).await.running, "la place est libre");
    let without_key = without_key.expect("un échec de l'exécution n'est pas une erreur de la commande");
    assert_eq!(without_key.last_run.and_then(|run| run.error).as_deref(), Some("Saisissez la clé du service."));

    // Une clé, mais pas de moteur installé sur le poste.
    configure(&bench, config()).await;
    let without_engine = run(&bench).await;
    assert_eq!(announced(&bench).last(), Some(&false), "la fin de l'exécution est annoncée");
    assert!(!read_state(&bench).await.running, "la place est libre");
    let without_engine = without_engine.expect("un échec de l'exécution n'est pas une erreur de la commande");
    assert_eq!(
        without_engine.last_run.and_then(|run| run.error).as_deref(),
        Some("Le moteur de synthèse n'est pas installé.")
    );
    assert!(read_up_to(&bench).await.is_empty(), "repère avancé par une exécution en échec");

    // L'exécution suivante part.
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &summary_output()));
    let done = run(&bench).await.expect("l'exécution suivante part");
    assert_eq!(done.last_run.map(|run| (run.error, run.found)), Some((None, true)));
}

/// Un moteur installé qui ne se lance pas : une faute de l'appareil, notée
/// sans sa cause, qui va au journal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_moteur_qui_ne_se_lance_pas_est_note_sans_sa_cause() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    // Le chemin d'un binaire qui n'existe pas.
    bench.set_engine(dir.0.join("iterion-absent"));

    let (failed, journal) = with_journal(run(&bench)).await;
    let failed = failed.expect("un échec de l'exécution n'est pas une erreur de la commande");
    assert_eq!(
        failed.last_run.and_then(|run| run.error).as_deref(),
        Some("La synthèse n'a pas pu être lancée sur cet appareil.")
    );
    assert!(journal.contains("Cause : lancement d'iterion"), "la cause va au journal : {journal}");
    assert!(listed(&runs_dir(&bench).await).is_empty(), "rien ne reste du lancement");
    assert!(read_up_to(&bench).await.is_empty(), "repère avancé par une exécution en échec");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_synthese_activee_lancer_maintenant_refuse_et_ne_note_rien() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    let refused = run(&bench).await;
    assert_eq!(raw(&bench, LAST_RUN_KEY).await, None, "un refus noté comme une exécution");
    assert_eq!(refusal("exécution sans synthèse activée", refused), "La synthèse n'est pas activée.");
    assert_eq!(history_asked(&server).await, 0, "aucun canal n'est lu");
    assert!(!read_state(&bench).await.running, "la place est libre");
    assert_eq!(announced(&bench).last(), Some(&false));
}

// ------------------------------------------------------------ l'aperçu

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_apercu_n_ecrit_rien() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &summary_output()));
    // Une exécution d'abord : une synthèse rangée, et le canal lu jusqu'à « $m2 ».
    run(&bench).await.unwrap();
    let mut before = Vec::new();
    for key in [CONFIG_KEY, ENTRIES_KEY, LAST_RUN_KEY, SEEN_KEY] {
        before.push(raw(&bench, key).await);
    }
    assert!(before[1].is_some() && before[2].is_some(), "synthèse et dernière exécution rangées");
    let announced_before = announced(&bench).len();

    // L'aperçu relit les dernières 24 heures, sans tenir compte du repère, avec la clé rangée.
    let received = dir.0.join("recette-de-l-apercu.json");
    install(&bench, &dir, &keeping_recipe(&received, recipe::NODE, &summary_output()));
    let preview = bench.service.clone().digest_preview(config(), None).await.unwrap();
    let preview = preview.expect("un aperçu de la synthèse");
    assert_eq!((preview.title.as_str(), preview.messages), ("Mise en production", 2));
    assert_eq!(history_asked(&server).await, 2, "l'aperçu relit le canal");
    // La synthèse déjà rangée ne compte pas : son titre n'est pas redonné au modèle.
    let recipe: Value = serde_json::from_slice(&fs::read(&received).expect("iterion a été lancé")).unwrap();
    assert_eq!(recipe["preset_vars"]["recent_json"], json!([]), "titres redonnés au modèle pour un aperçu");
    assert_eq!(recipe["preset_vars"]["messages_json"].as_array().map(Vec::len), Some(2));
    for (key, kept) in [CONFIG_KEY, ENTRIES_KEY, LAST_RUN_KEY, SEEN_KEY].into_iter().zip(before) {
        assert_eq!(raw(&bench, key).await, kept, "{} changé par un aperçu", String::from_utf8_lossy(key));
    }
    assert!(listed(&runs_dir(&bench).await).is_empty(), "rien ne reste du lancement");
    // L'aperçu tient la place le temps de tourner, et l'annonce.
    assert_eq!(announced(&bench)[announced_before..], [true, false]);

    // Rien à signaler : l'aperçu ne rend rien.
    install(&bench, &dir, &finishing(recipe::NODE, &nothing_output()));
    assert_eq!(bench.service.clone().digest_preview(config(), None).await.unwrap(), None);
}

// ------------------------------------------------------------ le rangement (P4, P5)

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_ticket_d_une_autre_session_ne_range_rien() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    // Une exécution tient la place : celle du ticket n'y touche pas.
    bench.service.active.lock().await.as_mut().unwrap().digest.current = Some(Handle::new());
    let elsewhere = store_dir(&bench).await.with_file_name("autre-base");
    let foreign = ticket(&bench, elsewhere, Handle::new()).await;
    let settled = bench.service.digest_settle(&foreign, Verdict::Written(stored(1), Cursors::new())).await.unwrap();
    assert_eq!(settled, None, "l'exécution d'une autre session ne vaut plus");
    for key in [ENTRIES_KEY, LAST_RUN_KEY] {
        assert_eq!(raw(&bench, key).await, None, "{} écrit par une autre session", String::from_utf8_lossy(key));
    }
    assert!(bench.emitted("digest").is_empty(), "rien n'est annoncé");
    assert!(read_state(&bench).await.running, "la place n'est pas touchée");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_ticket_dont_la_poignee_est_arretee_ne_range_rien() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    bench.service.active.lock().await.as_mut().unwrap().digest.current = Some(Handle::new());
    let stopped = Handle::new();
    stopped.stop();
    let halted = ticket(&bench, store_dir(&bench).await, stopped).await;
    let settled = bench.service.digest_settle(&halted, Verdict::Written(stored(1), Cursors::new())).await.unwrap();
    assert_eq!(settled, None, "une exécution arrêtée ne vaut plus");
    for key in [ENTRIES_KEY, LAST_RUN_KEY] {
        assert_eq!(raw(&bench, key).await, None, "{} écrit après l'arrêt", String::from_utf8_lossy(key));
    }
    assert!(bench.emitted("digest").is_empty(), "rien n'est annoncé");
    assert!(read_state(&bench).await.running, "la place n'est pas touchée");

    // Témoin : le même rangement, pour la session et une poignée qui tient, écrit et annonce.
    let valid = ticket(&bench, store_dir(&bench).await, Handle::new()).await;
    let settled = bench.service.digest_settle(&valid, Verdict::Written(stored(1), Cursors::new())).await.unwrap();
    let state = settled.expect("un rangement qui vaut");
    assert_eq!((state.entries.len(), state.running), (1, false));
    assert_eq!(bench.emitted("digest").len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_desactivation_pendant_la_collecte_ne_lance_rien() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    // Le serveur met cinq secondes à rendre l'historique : la collecte attend.
    Mock::given(method("GET"))
        .and(path(messages_path()))
        .respond_with(page(two_messages()).set_delay(Duration::from_secs(5)))
        .mount(server.server())
        .await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));

    let collecting = start(&bench);
    let deadline = Instant::now() + WAIT;
    while history_asked(&server).await == 0 {
        assert!(Instant::now() < deadline, "la collecte n'a jamais demandé l'historique");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let disabled = bench.service.clone().digest_disable().await.unwrap();
    assert!(!disabled.running && !disabled.enabled);
    let announced_after = announced(&bench).len();

    // La collecte finit, puis l'exécution trouve sa poignée arrêtée.
    let stopped = ended(collecting).await;
    assert_eq!(refusal("exécution désactivée en route", stopped), "La synthèse a été arrêtée.");
    assert!(!launched.exists(), "iterion lancé après la désactivation");
    for key in [CONFIG_KEY, ENTRIES_KEY, LAST_RUN_KEY] {
        assert_eq!(raw(&bench, key).await, None, "{} rangé après la désactivation", String::from_utf8_lossy(key));
    }
    assert_eq!(announced(&bench).len(), announced_after, "rien n'est annoncé après la désactivation");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cinquante_syntheses_sont_gardees_et_aucune_n_est_reecrite() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    let store_dir = store_dir(&bench).await;
    // La même synthèse, sous le même identifiant, rangée cinquante et une fois.
    let settle = |n: u64| {
        let (bench, store_dir) = (&bench, store_dir.clone());
        async move {
            let entry = DigestEntry { id: "meme-identifiant".to_owned(), ..stored(n) };
            let valid = ticket(bench, store_dir, Handle::new()).await;
            let settled = bench.service.digest_settle(&valid, Verdict::Written(entry, Cursors::new())).await;
            settled.expect("rangement").expect("un rangement qui vaut").entries
        }
    };
    let mut fifty = Vec::new();
    for n in 1..=50 {
        fifty = settle(n).await;
    }
    assert_eq!(fifty.len(), 50, "cinquante synthèses rangées, une par rangement");
    let kept = settle(51).await;
    assert_eq!(kept.len(), 50, "cinquante synthèses gardées au plus");
    let titles: Vec<&str> = kept.iter().map(|entry| entry.title.as_str()).collect();
    assert_eq!((titles[0], titles[49]), ("Synthèse 2", "Synthèse 51"), "la plus ancienne est sortie");
    let ids: HashSet<&str> = kept.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids.len(), 50, "un identifiant par synthèse");
    // Les quarante-neuf autres n'ont pas changé, à l'octet de leur forme rangée.
    let bytes =
        |entries: &[DigestEntry]| entries.iter().map(|entry| serde_json::to_vec(entry).unwrap()).collect::<Vec<_>>();
    assert_eq!(bytes(&kept[..49]), bytes(&fifty[1..]));
}

// ------------------------------------------------------------ les arrêts

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_restes_d_un_lancement_interrompu_s_effacent_a_l_ouverture_de_la_session() {
    let server = MatrixMockServer::new().await;
    server.mock_versions().ok().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base");
    bench.add_store("base");
    // Ce qu'un plantage laisse : un dossier de travail, et dedans ce qu'iterion a écrit en clair.
    let runs = bench.stores_dir().join("base").join(RUN_DIR);
    fs::create_dir_all(runs.join("reste").join("store")).unwrap();
    fs::write(runs.join("reste").join("store").join("run.json"), "texte d'un message").unwrap();

    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    assert_eq!(runs_dir(&bench).await, runs, "le dossier des lancements est sous la base du compte");
    assert!(listed(&runs).is_empty(), "restes d'un lancement après l'ouverture : {:?}", listed(&runs));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_deconnexion_arrete_iterion_avant_d_effacer_la_base() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let pid = dir.0.join("pid");
    install(&bench, &dir, &sleeping(&pid));

    let hanging = start(&bench);
    until("iterion lancé", || running(&pid)).await;
    bench.service.clone().logout().await.unwrap();
    let announced_after = announced(&bench).len();
    until("iterion arrêté par la déconnexion", || !running(&pid)).await;
    assert!(bench.stores().is_empty(), "bases restées après la déconnexion : {:?}", bench.stores());

    // L'exécution rend la main sans rien ranger ni annoncer : sa session est fermée.
    let stopped = ended(hanging).await;
    assert_eq!(refusal("exécution après la déconnexion", stopped), "La synthèse a été arrêtée.");
    assert_eq!(announced(&bench).len(), announced_after, "rien n'est annoncé après la déconnexion");
    assert!(bench.stores().is_empty(), "une base recréée après la déconnexion");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desactiver_arrete_iterion_et_efface_tout() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let pid = dir.0.join("pid");
    install(&bench, &dir, &sleeping(&pid));
    let runs = runs_dir(&bench).await;

    let hanging = start(&bench);
    until("iterion lancé", || running(&pid)).await;
    // À côté du dossier de travail de l'exécution, ce qu'un lancement interrompu a laissé.
    fs::create_dir_all(runs.join("reste")).unwrap();
    fs::write(runs.join("reste").join("run.json"), "texte d'un message").unwrap();
    assert_eq!(listed(&runs).len(), 2, "le dossier de travail de l'exécution, et le reste");
    let disabled = bench.service.clone().digest_disable().await.unwrap();
    // Sans attendre : la désactivation ne rend la main qu'une fois tout effacé.
    assert!(listed(&runs).is_empty(), "dossiers restés après la désactivation : {:?}", listed(&runs));
    assert!(!disabled.running, "l'exécution n'est plus en cours après la désactivation");
    assert!(!disabled.enabled && !disabled.has_key);
    until("iterion arrêté par la désactivation", || !running(&pid)).await;
    for key in [CONFIG_KEY, ENTRIES_KEY, LAST_RUN_KEY, SEEN_KEY] {
        assert_eq!(raw(&bench, key).await, None, "{} reste dans la base", String::from_utf8_lossy(key));
    }
    assert!(rhythm(&bench).await.is_none(), "plus de rythme sans synthèse activée");

    let stopped = ended(hanging).await;
    assert_eq!(refusal("exécution désactivée en route", stopped), "La synthèse a été arrêtée.");
    assert_eq!(raw(&bench, LAST_RUN_KEY).await, None, "exécution notée après la désactivation");
    assert_eq!(bench.emitted("digest").last(), Some(&serde_json::to_value(&disabled).unwrap()));
}

/// Un reste qui ne s'efface pas : la désactivation le dit, une fois tout le reste effacé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desactiver_dit_quand_un_reste_ne_s_efface_pas() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    // À la place du dossier des lancements, un fichier : rien ne s'y efface.
    fs::write(runs_dir(&bench).await, "pas un dossier").unwrap();

    let refused = refusal("désactivation", bench.service.clone().digest_disable().await);
    assert!(refused.starts_with("Les restes d'une synthèse n'ont pas pu être effacés de cet appareil"), "{refused}");
    for key in [CONFIG_KEY, ENTRIES_KEY, LAST_RUN_KEY, SEEN_KEY] {
        assert_eq!(raw(&bench, key).await, None, "{} reste dans la base", String::from_utf8_lossy(key));
    }
    let last = bench.emitted("digest").last().cloned().expect("l'état réel est annoncé");
    assert_eq!((&last["enabled"], &last["hasKey"]), (&json!(false), &json!(false)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quitter_l_app_arrete_iterion() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let pid = dir.0.join("pid");
    install(&bench, &dir, &sleeping(&pid));
    let runs = runs_dir(&bench).await;

    let hanging = start(&bench);
    until("iterion lancé", || running(&pid)).await;
    assert_eq!(listed(&runs).len(), 1, "un dossier de travail pendant l'exécution");
    bench.service.digest_quit().await;
    // Sans attendre : l'arrêt ne rend la main qu'une fois le dossier de travail effacé.
    assert!(listed(&runs).is_empty(), "dossier de travail resté après l'arrêt : {:?}", listed(&runs));
    until("iterion arrêté à la sortie de l'app", || !running(&pid)).await;
    assert!(rhythm(&bench).await.is_none(), "le rythme s'arrête avec l'app");

    // Rien n'est noté : la synthèse reste activée pour le prochain lancement de l'app.
    let stopped = ended(hanging).await;
    assert_eq!(refusal("exécution à la sortie de l'app", stopped), "La synthèse a été arrêtée.");
    assert_eq!(raw(&bench, LAST_RUN_KEY).await, None);
    assert!(raw(&bench, CONFIG_KEY).await.is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn de_nouveaux_reglages_arretent_l_execution_en_cours() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let pid = dir.0.join("pid");
    install(&bench, &dir, &sleeping(&pid));

    let hanging = start(&bench);
    until("iterion lancé", || running(&pid)).await;
    let configured = configure(&bench, every(4)).await;
    assert!(!configured.running, "l'état rendu après de nouveaux réglages");
    until("iterion arrêté par les nouveaux réglages", || !running(&pid)).await;
    let stopped = ended(hanging).await;
    assert_eq!(refusal("exécution sous d'anciens réglages", stopped), "La synthèse a été arrêtée.");
    assert_eq!(raw(&bench, LAST_RUN_KEY).await, None, "exécution notée après son arrêt");
    assert!(rhythm(&bench).await.is_some_and(|task| !task.is_finished()), "le rythme repart");
}

// ------------------------------------------------------------ le rythme (P9)

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_rythme_ne_tourne_que_si_la_synthese_est_activee() {
    let server = MatrixMockServer::new().await;
    // Une session sans salon : aucun salon n'y ajoute de tâche en cours de route.
    let mut bench = open_session(&server).await;
    let every = |hours| DigestConfig { scope: DigestScope::All { include_direct: false }, ..every(hours) };
    // Sans synthèse activée : pas de tâche du rythme, et dix tâches de session.
    assert!(rhythm(&bench).await.is_none(), "une tâche du rythme sans synthèse activée");
    assert_eq!(bench.service.session_tasks().await, 10);

    // Activée : une tâche, à part de celles de la session.
    configure(&bench, every(2)).await;
    let first = rhythm(&bench).await.expect("une tâche du rythme, la synthèse activée");
    assert!(!first.is_finished());
    assert_eq!(bench.service.session_tasks().await, 10);

    // De nouveaux réglages : la tâche précédente est abandonnée, une neuve la remplace.
    configure(&bench, every(4)).await;
    let second = rhythm(&bench).await.expect("une tâche du rythme, après de nouveaux réglages");
    until("tâche précédente abandonnée", || first.is_finished()).await;
    assert!(!second.is_finished());
    assert_eq!(bench.service.session_tasks().await, 10);

    // L'app se ferme : la tâche s'arrête. Elle repart à l'ouverture, la synthèse étant activée.
    bench.close_app().await;
    until("tâche arrêtée à la fermeture de l'app", || second.is_finished()).await;
    bench.reopen_app();
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    let third = rhythm(&bench).await.expect("une tâche du rythme, à l'ouverture de la session");
    assert!(!third.is_finished());
    assert_eq!(bench.service.session_tasks().await, 10);

    // Désactivée : plus de tâche.
    bench.service.clone().digest_disable().await.unwrap();
    assert!(rhythm(&bench).await.is_none(), "une tâche du rythme après la désactivation");
    until("tâche abandonnée à la désactivation", || third.is_finished()).await;
}

/// Un passage du rythme, fait à la main : le rythme est celui que l'essai donne.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_passage_du_rythme_lance_l_execution_due_et_elle_seule() {
    let server = MatrixMockServer::new().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
    let service = &bench.service;

    // Sans réglages : rien, et le rythme n'est pas consulté.
    service.digest_tick(1_000, 2_000, |_, _, _| panic!("rythme consulté sans réglages")).await.unwrap();
    assert!(announced(&bench).is_empty());

    // Jamais exécutée : l'échéance compte depuis le démarrage de la tâche. Pas due : rien ne part.
    configure(&bench, every(2)).await;
    let mut asked = Vec::new();
    let not_due = |schedule: &DigestSchedule, after: u64, now: u64| {
        asked.push((schedule.clone(), after, now));
        Ok(false)
    };
    service.digest_tick(1_000, 2_000, not_due).await.unwrap();
    assert_eq!(asked, [(DigestSchedule::Every { hours: 2 }, 1_000, 2_000)]);
    assert!(!launched.exists(), "une exécution lancée hors de son échéance");
    assert_eq!(raw(&bench, LAST_RUN_KEY).await, None);

    // Une heure locale illisible : le passage échoue, rien ne part.
    let unreadable = service.digest_tick(1_000, 2_000, |_, _, _| Err(anyhow!("heure locale illisible"))).await;
    assert!(unreadable.is_err() && !launched.exists());

    // Due : l'exécution part et se range.
    service.digest_tick(1_000, 2_000, |_, _, _| Ok(true)).await.unwrap();
    assert!(launched.exists(), "l'exécution due n'est pas partie");
    let state = read_state(&bench).await;
    let last = state.last_run.expect("exécution notée");
    assert!(last.found && state.entries.len() == 1);

    // Ensuite l'échéance compte depuis cette exécution.
    let mut after_run = None;
    let since = |_: &DigestSchedule, after: u64, _: u64| {
        after_run = Some(after);
        Ok(false)
    };
    service.digest_tick(1_000, 3_000, since).await.unwrap();
    assert_eq!(after_run, Some(last.ts));
    assert_eq!(read_state(&bench).await.entries.len(), 1, "une seconde exécution hors de son échéance");
}

// ------------------------------------------------------------ ce qu'une synthèse retient

#[test]
fn la_periode_d_une_synthese_va_du_premier_au_dernier_message_date() {
    let batch = |times: &[Option<u64>]| Batch {
        messages: times.iter().map(|ts| message(*ts)).collect(),
        rooms: 2,
        truncated: true,
        ..Batch::default()
    };
    // Les messages sans heure ne comptent pas.
    assert_eq!(span(&batch(&[Some(300), None, Some(100), Some(200)]), 1_000), (100, 300));
    // La fin est bornée à maintenant, et le début ne la dépasse pas.
    assert_eq!(span(&batch(&[Some(100), Some(5_000)]), 1_000), (100, 1_000));
    assert_eq!(span(&batch(&[Some(4_000), Some(5_000)]), 1_000), (1_000, 1_000));
    // Aucun message daté : maintenant.
    assert_eq!(span(&batch(&[None, None]), 1_000), (1_000, 1_000));
    assert_eq!(span(&Batch::default(), 1_000), (1_000, 1_000));

    let summary = Summary { title: "Titre".to_owned(), items: stored(1).items };
    let entry = drafted(summary, &batch(&[Some(300), None, Some(100), Some(200)]), 1_000).unwrap();
    assert_eq!((entry.ts, entry.from, entry.to), (1_000, 100, 300));
    assert_eq!((entry.rooms, entry.messages, entry.truncated), (2, 4, true));
    assert_eq!((entry.title.as_str(), entry.items), ("Titre", stored(1).items));
    assert_eq!(entry.id.len(), 32, "un identifiant tiré au hasard : {}", entry.id);
}
