//! Une exécution de la synthèse (#1021), sur le banc d'essai de
//! `session_tests` : faux serveur Matrix, `/messages` simulé, et de faux
//! iterion (scripts `sh`) à la place du moteur. Sans réseau : le service des
//! réglages porte un nom qui n'existe pas, rien ne peut y partir.
//!
//! La tâche du rythme dort pendant les essais (`TICK`) : ses passages se font
//! à la main, et le rythme y est donné par l'essai.

use std::{collections::HashSet, fs, sync::Mutex as StdMutex, time::Instant};

use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Match, Mock, MockServer, ResponseTemplate,
        matchers::{method, path, path_regex},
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
            session_tests::{Bench, FauxServeur, mock_server, open_for, user_id},
        },
        DigestAnswers, DigestItem, DigestScope, DigestService, DigestSource, PENDING_KEY, SEEN_KEY,
        model::{Cursor, Kind, Message},
    },
    *,
};
use crate::iterion::workflow::tests::{
    Dir, Journal, SAID_ON_STDERR, SAID_ON_STDOUT, entries as listed, failing, fake_engine, finishing, hold,
    keeping_recipe, running, sleeping,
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

/// La règle d'accès Tchap d'un salon fermé aux externes : la synthèse peut le lire.
fn restricted(tag: &str) -> Value {
    state("im.vector.room.access_rules", "", OTHER, &format!("$acces-{tag}"), 2, json!({ "rule": "restricted" }))
}

/// Le salon du banc : sa création, l'arrivée du compte, sa règle d'accès
/// (fermé aux externes), puis `more`.
fn room(more: Vec<Value>) -> Value {
    let me = user_id();
    let mut events = vec![
        state("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
        state("m.room.member", &me, &me, "$arrivee", 2, json!({ "membership": "join" })),
        restricted("atlas"),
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

/// Le chemin de la règle d'accès Tchap d'un salon sur le serveur ; `room`
/// est une partie de son identifiant, ou `[^/]+` pour tous.
fn rule_path(room: &str) -> String {
    format!(r"^/_matrix/client/v3/rooms/[^/]*{room}[^/]*/state/im\.vector\.room\.access_rules/?$")
}

/// Le serveur rend la règle `rule` pour les salons dont l'identifiant contient
/// `room`, avant la règle de tous les salons du banc.
async fn server_rule(server: &MatrixMockServer, room: &str, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path_regex(rule_path(room)))
        .respond_with(response)
        .with_priority(1)
        .mount(server.server())
        .await;
}

fn rule(rule: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "rule": rule }))
}

/// Le serveur dit chaque salon fermé aux externes quand l'exécution relit sa
/// règle d'accès.
async fn rules_on_server(server: &MatrixMockServer) {
    Mock::given(method("GET"))
        .and(path_regex(rule_path("[^/]+")))
        .respond_with(rule("restricted"))
        .mount(server.server())
        .await;
}

/// Une session ouverte, le salon du banc rejoint, sa règle sur le serveur.
async fn session_in(server: &MatrixMockServer, room: Value) -> Bench {
    rules_on_server(server).await;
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

/// Active la synthèse avec ces réglages. Une adresse en attente est
/// confirmée avec la clé du banc, saisie dans la fenêtre de confirmation.
async fn configure(bench: &Bench, config: DigestConfig) -> DigestState {
    let state = bench.service.clone().digest_configure(config).await.expect("réglages acceptés");
    if state.pending_address.is_none() {
        return state;
    }
    confirm(bench, KEY).await.expect("adresse confirmée")
}

/// La fenêtre de confirmation confirme l'adresse qu'elle montre, avec `key`.
async fn confirm(bench: &Bench, key: &str) -> Result<DigestState> {
    let token = bench.service.clone().digest_pending().await?.context("aucune adresse en attente")?.token;
    bench.service.clone().digest_decide(token, true, Some(key.to_owned())).await
}

/// Range ces réglages, puis la clé `key` saisie dans la fenêtre de
/// confirmation, qui s'ouvre aussi pour une adresse déjà confirmée.
async fn configure_with(bench: &Bench, config: DigestConfig, key: &str) -> Result<DigestState> {
    let state = bench.service.clone().digest_configure(config).await?;
    if state.pending_address.is_none() {
        bench.service.clone().digest_request_key().await?;
    }
    confirm(bench, key).await
}

/// « Tous les canaux », réglages « Tous » vides : le moteur les remplit.
fn all() -> DigestScope {
    DigestScope::All { rooms: Vec::new(), dismissed: Vec::new() }
}

/// Range directement des réglages « Tous » sur le canal du banc, et la clé du
/// banc : une session sans salon ne peut pas les faire accepter. Rangés, des
/// réglages « Tous » gardent leurs canaux (`all_scope`).
async fn kept_all(bench: &Bench, config: DigestConfig) {
    let store = bench.service.saved_store().await.unwrap();
    let scope = DigestScope::All { rooms: vec![ROOM.to_owned()], dismissed: Vec::new() };
    store.write_value(CONFIG_KEY, &DigestConfig { scope, ..config }).await.unwrap();
    secret::keep(&store, SERVICE, KEY).await.unwrap();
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

/// Une exécution a annoncé son départ, puis sa fin en dernier. D'autres
/// annonces de l'état peuvent tomber avant, entre ou après : la liste des
/// salons l'annonce aussi, depuis une tâche à part (`digest_rooms_listed`).
fn start_then_end(announced: &[bool]) -> bool {
    announced.iter().position(|running| *running).is_some_and(|start| start + 1 < announced.len())
        && announced.last() == Some(&false)
}

/// Ce que la tâche de la liste des salons (`digest_rooms_listed`, lancée à
/// part à chaque liste) annonce, fait ici : des réglages rangés sans annonce
/// (`put`) sont annoncés une fois, maintenant. Une tâche de la liste qui
/// passe plus tard n'a plus rien à annoncer.
async fn rooms_listed(bench: &Bench) {
    let client = bench.service.client().await.unwrap();
    bench.service.clone().digest_rooms_listed(client).await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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

/// Une sortie que le moteur refuse en entier : `points` n'est pas un tableau,
/// et le titre est un texte du service, qui ne doit jamais s'afficher.
fn unusable_output() -> Value {
    json!({ "nothing": false, "title": "Texte-du-service-refuse", "points": "pas un tableau" })
}

/// Les textes des messages de la recette reçue par le faux iterion en `path`.
fn recipe_texts(path: &Path) -> Vec<String> {
    let recipe: Value = serde_json::from_slice(&fs::read(path).expect("iterion lancé")).unwrap();
    let messages = recipe["preset_vars"]["messages_json"].as_array().expect("un lot").clone();
    messages.iter().filter_map(|message| message["text"].as_str().map(str::to_owned)).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_sortie_refusee_repart_une_fois_puis_les_reperes_avancent() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let sent = |pass: u32| dir.0.join(format!("recette-{pass}.json"));
    let both = ["La mise en production est jeudi.", "La recette est finie."];

    // Premier refus : les repères restent, la note retient d'où le lot est parti.
    install(&bench, &dir, &keeping_recipe(&sent(1), recipe::NODE, &unusable_output()));
    let first = run(&bench).await.unwrap().last_run.expect("exécution notée");
    assert_eq!(first.error.as_deref(), Some("Le service a rendu une réponse inutilisable."));
    assert!(!first.found);
    assert_eq!(recipe_texts(&sent(1)), both);
    let kept = progress(&bench).await.expect("dernière exécution rangée");
    assert!(kept.cursors.is_empty(), "repères avancés au premier refus : {:?}", kept.cursors);
    let note = kept.refused.expect("le refus n'est pas noté");
    assert_eq!((note.start, note.messages, note.truncated), (Cursors::new(), 2, false));
    assert_eq!(note.read.keys().collect::<Vec<_>>(), [ROOM], "la note ne dit pas où le lot s'arrêtait");

    // Second refus du même lot : il est reparti une fois, puis les repères avancent.
    install(&bench, &dir, &keeping_recipe(&sent(2), recipe::NODE, &unusable_output()));
    let second = run(&bench).await.unwrap();
    assert_eq!(recipe_texts(&sent(2)), both, "le même lot n'est pas reparti");
    let last = second.last_run.clone().expect("exécution notée");
    assert_eq!(
        last.error.as_deref(),
        Some(
            "Le service a rendu deux fois de suite une réponse inutilisable pour les mêmes messages\u{a0}: 2 messages n'ont pas pu être résumés."
        )
    );
    assert!(!last.found && second.entries.is_empty());
    assert_eq!(read_up_to(&bench).await, up_to("$m2"), "repères restés après le second refus");
    assert_eq!(progress(&bench).await.expect("rangée").refused, None, "la note du refus reste");
    assert!(!serde_json::to_string(&second).unwrap().contains("Texte-du-service"), "un texte du service s'affiche");

    // Le passage suivant ne renvoie plus ces messages : rien de neuf, iterion n'est pas lancé.
    install(&bench, &dir, &keeping_recipe(&sent(3), recipe::NODE, &unusable_output()));
    let third = run(&bench).await.unwrap().last_run.expect("exécution notée");
    assert!(!sent(3).exists(), "le lot refusé deux fois est reparti");
    assert_eq!(third.error, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_seul_message_refuse_deux_fois_se_dit_au_singulier() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    // Le canal a déjà été lu jusqu'à « $m1 » : le lot n'a que « $m2 ».
    let before = Progress {
        run: DigestRun { ts: 5, error: None, found: false, truncated: false },
        cursors: Cursors::from([(ROOM.to_owned(), Cursor { event_id: "$m1".to_owned(), ts: 5 })]),
        refused: None,
    };
    put(&bench, LAST_RUN_KEY, &before).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &unusable_output()));
    run(&bench).await.unwrap();
    assert_eq!(read_up_to(&bench).await, up_to("$m1"), "repères avancés au premier refus");
    let last = run(&bench).await.unwrap().last_run.expect("exécution notée");
    assert_eq!(
        last.error.as_deref(),
        Some(
            "Le service a rendu deux fois de suite une réponse inutilisable pour les mêmes messages\u{a0}: 1 message n'a pas pu être résumé."
        )
    );
    assert_eq!(read_up_to(&bench).await, up_to("$m2"));
}

/// Un échec sans sortie à juger entre deux refus ne remet pas le compte à
/// zéro : le lot ne repart qu'une fois vers le modèle. Une synthèse écrite
/// efface la note.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_echec_sans_sortie_garde_la_note_du_refus_une_synthese_l_efface() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &unusable_output()));
    run(&bench).await.unwrap();
    install(&bench, &dir, &failing());
    let failed = run(&bench).await.unwrap().last_run.expect("exécution notée");
    assert_eq!(failed.error.as_deref(), Some("La synthèse a échoué (statut failed, code MODEL_UNAVAILABLE)."));
    let note = progress(&bench).await.expect("rangée").refused;
    assert_eq!(note.map(|note| note.start), Some(Cursors::new()), "l'échec efface la note");
    install(&bench, &dir, &finishing(recipe::NODE, &unusable_output()));
    run(&bench).await.unwrap();
    assert_eq!(read_up_to(&bench).await, up_to("$m2"), "le lot est reparti une troisième fois vers le modèle");

    // Ailleurs, une synthèse écrite après un refus efface la note.
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    install(&bench, &dir, &finishing(recipe::NODE, &unusable_output()));
    run(&bench).await.unwrap();
    install(&bench, &dir, &finishing(recipe::NODE, &summary_output()));
    assert_eq!(run(&bench).await.unwrap().entries.len(), 1);
    assert_eq!(progress(&bench).await.expect("rangée").refused, None, "une synthèse écrite garde la note du refus");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_apercu_refuse_dit_la_reponse_inutilisable_sans_rien_ranger() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &unusable_output()));
    let refused = bench.service.clone().digest_preview(config()).await.expect_err("un aperçu refusé");
    assert_eq!(format!("{refused:#}"), "Le service a rendu une réponse inutilisable.");
    assert_eq!(progress(&bench).await, None, "un aperçu a rangé quelque chose");
}

/// Des messages arrivés entre deux refus du même lot n'ont été envoyés qu'une
/// fois : au second refus, les repères n'avancent que jusqu'à la fin du
/// premier lot, la phrase compte ses messages, et les nouveaux repartent au
/// passage suivant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn des_messages_arrives_entre_deux_refus_repartent_ensuite() {
    let server = mock_server().await;
    let bench = session(&server).await;
    Mock::given(method("GET"))
        .and(path(messages_path()))
        .respond_with(page(two_messages()))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(server.server())
        .await;
    let later = vec![
        text("$m4", 0, "La démo est avancée à mardi."),
        text("$m3", 0, "Merci de valider le budget avant ce soir."),
        text("$m2", 1, "La recette est finie."),
        text("$m1", 2, "La mise en production est jeudi."),
    ];
    history(&server, later).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let sent = |pass: u32| dir.0.join(format!("recette-{pass}.json"));
    install(&bench, &dir, &keeping_recipe(&sent(1), recipe::NODE, &unusable_output()));
    run(&bench).await.unwrap();
    install(&bench, &dir, &keeping_recipe(&sent(2), recipe::NODE, &unusable_output()));
    let second = run(&bench).await.unwrap().last_run.expect("exécution notée");
    assert_eq!(recipe_texts(&sent(2)).len(), 4, "le second lot n'a pas les messages arrivés depuis");
    assert_eq!(
        second.error.as_deref(),
        Some(
            "Le service a rendu deux fois de suite une réponse inutilisable pour les mêmes messages\u{a0}: 2 messages n'ont pas pu être résumés."
        )
    );
    assert_eq!(read_up_to(&bench).await, up_to("$m2"), "repères avancés au-delà du premier lot");
    install(&bench, &dir, &keeping_recipe(&sent(3), recipe::NODE, &summary_output()));
    run(&bench).await.unwrap();
    assert_eq!(recipe_texts(&sent(3)), ["Merci de valider le budget avant ce soir.", "La démo est avancée à mardi."]);
}

/// D'autres réglages entre deux refus (ici, un autre modèle) font un autre
/// lot : son premier refus garde les repères, et la note change.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d_autres_reglages_entre_deux_refus_font_un_premier_refus() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &unusable_output()));
    run(&bench).await.unwrap();
    let first = progress(&bench).await.and_then(|progress| progress.refused).expect("refus noté");
    configure(&bench, with_model("autre-modele")).await;
    let second = run(&bench).await.unwrap().last_run.expect("exécution notée");
    assert_eq!(second.error.as_deref(), Some("Le service a rendu une réponse inutilisable."));
    assert!(read_up_to(&bench).await.is_empty(), "repères avancés après un seul refus sous ces réglages");
    let note = progress(&bench).await.and_then(|progress| progress.refused).expect("refus noté");
    assert_ne!(note.settings, first.settings, "la note ne dit pas les nouveaux réglages");
    run(&bench).await.unwrap();
    assert_eq!(read_up_to(&bench).await, up_to("$m2"));
}

/// Une sortie dont tous les points sont mal formés est refusée en entier :
/// elle suit le repli du refus, au lieu de passer pour « rien à signaler ».
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn des_points_tous_mal_formes_suivent_le_repli_du_refus() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let point = json!({
        "title": "Jeudi", "summary": "La mise en production est jeudi.", "importance": "Important", "sources": ["m1"],
    });
    let output = json!({ "nothing": false, "title": "Mise en production", "points": [point] });
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &output));
    let done = run(&bench).await.unwrap();
    let last = done.last_run.expect("exécution notée");
    assert_eq!(last.error.as_deref(), Some("Le service a rendu une réponse inutilisable."));
    assert!(done.entries.is_empty() && read_up_to(&bench).await.is_empty(), "le lot passe pour rien à signaler");
    assert!(progress(&bench).await.and_then(|progress| progress.refused).is_some(), "le refus n'est pas noté");
}

/// Une remontée arrêtée avant le repère par une page d'événements anciens
/// tronque le lot ; le modèle n'a rien à signaler. Les repères avancent
/// au-dessus du message resté dehors, et la dernière exécution le dit à la
/// page (`truncated`), synthèse ou non. Une valeur rangée sans ce champ se
/// relit sans coupe.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_lot_tronque_sans_synthese_le_dit_dans_la_derniere_execution() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let mut events = vec![text("$neuf", 1, "Neuf")];
    events.extend((0..50).map(|rank| text(&format!("$vieux-{rank}"), 8 * 24 * 60 + rank, "Vieux message")));
    events.push(text("$milieu", 10, "Milieu : la réunion de demain est annulée."));
    events.push(text("$c", 20, "Repère"));
    history(&server, events).await;
    configure(&bench, config()).await;
    // Une dernière exécution rangée avant ce champ, avec le repère du canal.
    let before = json!({ "ts": 5, "error": null, "found": false, "cursors": { ROOM: { "eventId": "$c", "ts": 5 } } });
    put(&bench, LAST_RUN_KEY, &before).await;
    assert_eq!(read_state(&bench).await.last_run.map(|run| run.truncated), Some(false));
    let dir = Dir::new();
    let received = dir.0.join("recette.json");
    install(&bench, &dir, &keeping_recipe(&received, recipe::NODE, &nothing_output()));

    let done = run(&bench).await.unwrap();
    assert_eq!(recipe_texts(&received), ["Neuf"], "le lot n'est pas celui d'une remontée arrêtée");
    assert!(done.entries.is_empty());
    assert_eq!(read_up_to(&bench).await, up_to("$neuf"));
    let last = done.last_run.clone().expect("exécution notée");
    assert_eq!((last.error, last.found, last.truncated), (None, false, true));
    assert!(serde_json::to_string(&done).unwrap().contains("\"truncated\":true"), "la page ne voit pas la coupe");

    // L'exécution suivante, au complet, ne le dit plus.
    let done = run(&bench).await.unwrap();
    assert_eq!(done.last_run.map(|run| run.truncated), Some(false));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_derniere_execution_et_les_reperes_se_rangent_en_une_valeur() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &summary_output()));

    // Une dernière exécution rangée seule, sans repères : l'exécution suivante part, de zéro.
    put(&bench, LAST_RUN_KEY, &DigestRun { ts: 5, error: None, found: true, truncated: false }).await;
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
    assert_eq!(fields, ["cursors", "error", "found", "truncated", "ts"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_lot_vide_ne_lance_pas_iterion_et_avance_les_reperes() {
    let server = mock_server().await;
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
    let server = mock_server().await;
    let bench = session(&server).await;
    // Le serveur refuse l'historique du canal : il est sauté.
    Mock::given(method("GET"))
        .and(path(messages_path()))
        .respond_with(ResponseTemplate::new(404))
        .mount(server.server())
        .await;
    configure(&bench, config()).await;
    let before = Progress {
        run: DigestRun { ts: 5, error: None, found: false, truncated: false },
        cursors: Cursors::from([(ROOM.to_owned(), Cursor { event_id: "$m1".to_owned(), ts: 5 })]),
        refused: None,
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
async fn une_autre_adresse_ne_recoit_pas_la_cle_rangee() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
    let before = bench.emitted("digest").len();

    let models = bench.service.clone().digest_models(ELSEWHERE.to_owned(), String::new()).await;
    assert_eq!(refusal("liste des modèles d'une autre adresse", models), NO_CONFIRMED_KEY);
    let elsewhere =
        DigestConfig { service: DigestService { base_url: ELSEWHERE.to_owned(), ..config().service }, ..config() };
    let preview = bench.service.clone().digest_preview(elsewhere).await;
    assert_eq!(refusal("aperçu pour une autre adresse", preview), NO_CONFIRMED_KEY);
    assert!(NO_CONFIRMED_KEY.contains("fenêtre de confirmation"), "le refus renvoie à la fenêtre");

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
    let rejected = "Le service refuse la demande (code 400)\u{a0}: essayez un autre modèle, ou demandez à la personne qui gère ce service.";
    assert_eq!(phrase(Outcome::Rejected).as_deref(), Some(rejected));
    let long =
        "Les messages à résumer sont trop longs pour ce modèle\u{a0}: choisissez un autre modèle, ou moins de canaux.";
    assert_eq!(failed(Some("failed"), Some("CONTEXT_LENGTH_EXCEEDED")).as_deref(), Some(long));
    let budget = "Le budget de la clé est épuisé\u{a0}: demandez à la personne qui gère ce service.";
    assert_eq!(failed(Some("failed"), Some("USAGE_LIMIT_BLOCKED")).as_deref(), Some(budget));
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    let dir = Dir::new();
    install(&bench, &dir, &quoting_key());

    // La clé est rangée, sans réglages : l'aperçu n'en dépend pas.
    secret::keep(&bench.service.saved_store().await.unwrap(), SERVICE, KEY).await.unwrap();
    let preview = bench.service.clone().digest_preview(config());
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

    let (refused, journal) = with_journal(models_of(&local, "")).await;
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

fn names(models: &[DigestModel]) -> Vec<&str> {
    models.iter().map(|model| model.id.as_str()).collect()
}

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
    let models = models_of(&Service::local(service.uri(), KEY.to_owned()), "modele-1300").await.unwrap();
    assert_eq!(names(&models), ["modele-a", "fournisseur/modele-b=c"]);
}

/// Ce qu'envoie chaque connexion d'un faux service : son rang, et ce qu'elle a
/// lu (`None` : connexion fermée).
type Sent = tokio::sync::mpsc::UnboundedReceiver<(usize, Option<Vec<u8>>)>;

/// Un faux service https qui accepte la connexion, lit le ClientHello et ne
/// répond jamais : une demande qui s'y adresse se connecte encore. Rend son
/// adresse, et ce que chaque connexion lui envoie.
async fn silent_service() -> (String, Sent) {
    use tokio::io::AsyncReadExt;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        for rank in 1.. {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut read = vec![0u8; 65536];
                loop {
                    match socket.read(&mut read).await {
                        Ok(0) | Err(_) => {
                            let _ = tx.send((rank, None));
                            return;
                        }
                        Ok(count) => {
                            let _ = tx.send((rank, Some(read[..count].to_vec())));
                        }
                    }
                }
            });
        }
    });
    (format!("https://127.0.0.1:{port}/v1"), rx)
}

/// Les connexions d'une liste des modèles : `/v1/models` et `/v1/model/info`,
/// demandées ensemble.
const PER_LIST: usize = 2;

/// Attend que `lists` listes des modèles aient joint le service, et que chacune
/// de leurs connexions ait envoyé son ClientHello : une seule liste ne passe
/// pas pour deux.
async fn connecting(sent: &mut Sent, lists: usize) {
    let mut seen = Vec::new();
    while seen.len() < lists * PER_LIST {
        let (rank, read) = tokio::time::timeout(Duration::from_secs(10), sent.recv())
            .await
            .expect("une liste des modèles n'a pas joint le service")
            .expect("le faux service s'est arrêté");
        assert!(read.is_some(), "connexion fermée avant l'effacement");
        if !seen.contains(&rank) {
            seen.push(rank);
        }
    }
}

/// La phrase d'une liste des modèles arrêtée, 5 s au plus après l'effacement.
async fn stopped(list: tokio::task::JoinHandle<Result<DigestModels>>) -> String {
    let ended = tokio::time::timeout(Duration::from_secs(5), list)
        .await
        .expect("la liste attend encore le service après l'effacement")
        .unwrap();
    refusal("liste en cours à l'effacement", ended)
}

/// Les connexions de `lists` listes se ferment. Le faux service ne répond jamais au
/// ClientHello : la poignée de main TLS ne finit pas, et la demande, qui porte
/// la clé, ne peut pas partir. C'est la fermeture qui prouve que la clé ne
/// part pas ; le service ne lit que des débuts de poignée de main.
async fn closed(sent: &mut Sent, lists: usize) {
    let mut closed = Vec::new();
    while closed.len() < lists * PER_LIST {
        let (rank, read) = tokio::time::timeout(Duration::from_secs(5), sent.recv())
            .await
            .expect("une connexion au service reste ouverte")
            .expect("le faux service s'est arrêté");
        if read.is_none() && !closed.contains(&rank) {
            closed.push(rank);
        }
    }
}

/// Occupe la place de la synthèse et tient sa poignée comme le fait iterion.
/// Un descendant qui garde les sorties ouvertes ne suffit pas à retenir un
/// lancement : le moteur finit par les abandonner, même si le témoin dort.
async fn hold_run<'a>(bench: &Bench, handle: &'a Handle) -> impl Drop + 'a {
    let turn = hold(handle);
    let mut active = bench.service.active.lock().await;
    let previous = active.as_mut().expect("session ouverte").digest.current.replace(handle.clone());
    assert!(previous.is_none(), "une autre exécution occupe la place");
    turn
}

/// « Désactiver et effacer » arrête les listes des modèles en cours, demandées
/// par la commande elle-même : deux listes en pleine poignée de main TLS
/// rendent l'arrêt aussitôt, et leurs connexions se ferment avant la fin de
/// la poignée de main : la clé ne part pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desactiver_arrete_une_liste_des_modeles_en_cours() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let (base, mut sent) = silent_service().await;
    secret::keep(&bench.service.saved_store().await.unwrap(), &base, KEY).await.unwrap();
    let lists = [
        tokio::spawn(bench.service.clone().digest_models(base.clone(), String::new())),
        tokio::spawn(bench.service.clone().digest_models(base.clone(), String::new())),
    ];
    connecting(&mut sent, 2).await;

    bench.service.clone().digest_disable().await.expect("désactivée");
    for list in lists {
        assert_eq!(stopped(list).await, ERASED);
    }
    closed(&mut sent, 2).await;
}

/// La liste des modèles s'arrête pendant que la commande attend encore
/// la fin du lancement. La connexion se ferme sans réponse du service.
async fn stops_listing_before_iterion<T: Send + 'static>(
    ending: impl FnOnce(Arc<MatrixService>) -> JoinHandle<Result<T>>,
) {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let handle = Handle::new();
    let turn = hold_run(&bench, &handle).await;
    let (base, mut sent) = silent_service().await;
    secret::keep(&bench.service.saved_store().await.unwrap(), &base, KEY).await.unwrap();
    let list = tokio::spawn(bench.service.clone().digest_models(base, String::new()));
    connecting(&mut sent, 1).await;

    let ending = ending(bench.service.clone());
    assert_eq!(stopped(list).await, ERASED);
    until("arrêt demandé à iterion", || handle.stopped()).await;
    assert!(!ending.is_finished(), "la liste ne s'est arrêtée qu'à la fin de la commande");
    drop(turn);
    ended(ending).await.expect("effacement fini");
    closed(&mut sent, 1).await;
}

/// « Désactiver et effacer » arrête une liste des modèles en cours dès son
/// début, sans attendre l'arrêt d'iterion.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desactiver_arrete_la_liste_sans_attendre_iterion() {
    stops_listing_before_iterion(|service| tokio::spawn(service.digest_disable())).await;
}

/// La déconnexion efface la base, clé comprise : une liste des modèles en
/// cours s'arrête dès son début, sans attendre l'arrêt d'iterion ni
/// l'effacement de la base.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_deconnexion_arrete_une_liste_des_modeles_en_cours() {
    stops_listing_before_iterion(|service| tokio::spawn(service.logout())).await;
}

/// Un effacement de la clé en panne arrête quand même la liste des modèles en
/// cours : « Désactiver et effacer » rend l'erreur, la clé reste, et la phrase
/// d'arrêt ne dit pas qu'elle est effacée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_effacement_en_panne_arrete_quand_meme_la_liste() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let (base, mut sent) = silent_service().await;
    secret::keep(&bench.service.saved_store().await.unwrap(), &base, KEY).await.unwrap();
    let list = tokio::spawn(bench.service.clone().digest_models(base.clone(), String::new()));
    connecting(&mut sent, 1).await;

    let failure = crate::matrix::saved::failure::on(&bench.service, b"alpaga.digest.key");
    let refused = bench.service.clone().digest_disable().await;
    drop(failure);
    assert!(refused.is_err(), "l'effacement en panne est dit");
    let said = stopped(list).await;
    assert_eq!(said, ERASED);
    assert!(!said.contains("clé"), "la phrase d'arrêt parle de la clé, restée : {said}");
    closed(&mut sent, 1).await;
    let kept = secret::service(&bench.service.saved_store().await.unwrap(), &base).await.unwrap();
    assert!(kept.is_some(), "la clé devait rester : l'essai ne prouve rien");
}

/// Une liste des modèles s'abonne au signal avant de lire la clé : abonnée,
/// puis retenue par la base que l'essai tient, elle lit la clé après le
/// signal, et s'arrête sans joindre le service.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_liste_qui_lit_la_cle_apres_le_signal_ne_part_pas() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let (base, mut sent) = silent_service().await;
    secret::keep(&bench.service.saved_store().await.unwrap(), &base, KEY).await.unwrap();
    for turn in 0..3 {
        let held = bench.service.saved_store().await.unwrap();
        let list = tokio::spawn(bench.service.clone().digest_models(base.clone(), String::new()));
        // Abonnée, la liste attend la base. Abonnée après la lecture de la clé, elle ne
        // l'est pas encore : le signal part quand même, et l'essai le voit.
        let waited = Instant::now();
        while bench.service.digest_erasures.receiver_count() == 0 && waited.elapsed() < Duration::from_secs(1) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        bench.service.digest_erasures.send_modify(|erasures| *erasures += 1);
        drop(held);
        assert_eq!(stopped(list).await, ERASED, "tour {turn}");
        let joined = tokio::time::timeout(Duration::from_millis(300), sent.recv()).await;
        assert!(joined.is_err(), "tour {turn} : la liste a joint le service après le signal");
    }
}

/// `until_erased` regarde le signal avant la demande : un signal déjà là
/// l'emporte sur une demande déjà prête, à chaque fois.
#[tokio::test]
async fn un_signal_deja_la_passe_avant_une_demande_prete() {
    let (signal, _) = tokio::sync::watch::channel(0u64);
    for turn in 0..40 {
        let erased = signal.subscribe();
        signal.send_modify(|erasures| *erasures += 1);
        assert_eq!(refusal("demande prête", until_erased(erased, async { Ok(7u8) }).await), ERASED, "tour {turn}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_des_modeles_refuse_une_adresse_que_les_reglages_refusent() {
    let server = mock_server().await;
    let bench = session(&server).await;
    secret::keep(&bench.service.saved_store().await.unwrap(), SERVICE, KEY).await.unwrap();
    let models = |base_url: &str| bench.service.clone().digest_models(base_url.to_owned(), String::new());
    let refused = refusal("adresse en http", models("http://modeles.exemple.invalid/v1").await);
    assert_eq!(refused, "Adresse du service refusée\u{a0}: elle doit commencer par https://.");
    // Une adresse que seule la règle des réglages refuse ainsi : rien d'autre ne dit « illisible ».
    let refused = refusal("adresse sans schéma", models("modeles.exemple.invalid/v1").await);
    assert_eq!(refused, "Adresse du service illisible\u{a0}: elle doit commencer par https://.");
}

// ------------------------------------------------------------ le modèle choisi à la confirmation (#1670)

/// Un faux service qui annonce les modèles `ids`, et dit de chacun de `mute`
/// qu'il n'appelle pas d'outil ; la confirmation d'une clé s'adresse à lui.
async fn serving(bench: &Bench, ids: &[&str], mute: &[&str]) -> MockServer {
    let service = MockServer::start().await;
    let data: Vec<Value> = ids.iter().map(|id| json!({ "id": id })).collect();
    let info: Vec<Value> = mute
        .iter()
        .map(|id| json!({ "model_name": id, "model_info": { "supports_function_calling": false } }))
        .collect();
    for (route, data) in [("/v1/models", data), ("/v1/model/info", info)] {
        Mock::given(method("GET"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": data })))
            .mount(&service)
            .await;
    }
    stand_in(bench, &service.uri());
    service
}

/// La confirmation d'une clé demande ses modèles à `address`.
fn stand_in(bench: &Bench, address: &str) {
    *bench.service.digest_stand_in.lock().unwrap() = Some(address.to_owned());
}

/// Un faux service qui retient ses réponses : à chaque clé, le modèle qu'il
/// annonce, quand l'essai le dit (`answer`).
struct Holding {
    gates: Vec<(&'static str, tokio::sync::watch::Sender<bool>)>,
    asked: Arc<StdMutex<Vec<String>>>,
}

impl Holding {
    /// `models` : pour chaque clé, le modèle annoncé. La confirmation d'une clé s'adresse à lui.
    async fn new(bench: &Bench, models: &[(&'static str, &'static str)]) -> Self {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        stand_in(bench, &format!("http://{}", listener.local_addr().unwrap()));
        let gates: Vec<_> = models.iter().map(|(key, _)| (*key, tokio::sync::watch::Sender::new(false))).collect();
        let answers: Vec<_> =
            models.iter().zip(&gates).map(|((key, model), (_, gate))| (*key, *model, gate.subscribe())).collect();
        let asked = Arc::new(StdMutex::new(Vec::new()));
        let log = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let (answers, log) = (answers.clone(), log.clone());
                tokio::spawn(async move {
                    let (mut head, mut read) = (String::new(), [0u8; 4096]);
                    while !head.contains("\r\n\r\n") {
                        match socket.read(&mut read).await {
                            Ok(0) | Err(_) => return,
                            Ok(count) => head.push_str(&String::from_utf8_lossy(&read[..count])),
                        }
                    }
                    let Some((_, model, mut gate)) = answers.into_iter().find(|(key, ..)| head.contains(key)) else {
                        return;
                    };
                    let list = head.starts_with("GET /v1/models ");
                    log.lock().unwrap().push(head);
                    let _ = gate.wait_for(|open| *open).await;
                    let body = json!({ "data": if list { json!([{ "id": model }]) } else { json!([]) } }).to_string();
                    let head =
                        format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                    let _ = socket.write_all(format!("{head}{body}").as_bytes()).await;
                });
            }
        });
        Self { gates, asked }
    }

    /// Les modèles, puis ce que le service en dit, demandés avec `key`.
    async fn asked(&self, key: &str) {
        let count = || self.asked.lock().unwrap().iter().filter(|head| head.contains(key)).count();
        until("modèles demandés avec la clé", || count() == 2).await;
    }

    fn answer(&self, key: &str) {
        self.gates.iter().find(|(held, _)| *held == key).unwrap().1.send_replace(true);
    }
}

/// Active la synthèse sans modèle, puis confirme `key` : la décision, qui attend le service.
async fn deciding(bench: &Bench, key: &str) -> JoinHandle<Result<DigestState>> {
    bench.service.clone().digest_configure(without_model()).await.unwrap();
    redeciding(bench, key).await
}

/// Confirme `key` pour l'adresse qui attend.
async fn redeciding(bench: &Bench, key: &str) -> JoinHandle<Result<DigestState>> {
    let token = bench.service.clone().digest_pending().await.unwrap().unwrap().token;
    tokio::spawn(bench.service.clone().digest_decide(token, true, Some(key.to_owned())))
}

async fn stored_key(bench: &Bench) -> Option<String> {
    secret::stored(&bench.service.saved_store().await.unwrap()).await.map(|(key, _)| key)
}

/// Les demandes de la liste des modèles reçues avec la clé `key` : le faux
/// serveur est repris d'une réserve, une demande d'un autre essai peut y arriver.
async fn listings(service: &MockServer, key: &str) -> usize {
    let bearer = format!("Bearer {key}");
    let ours = |request: &&matrix_sdk::test_utils::wiremock::Request| {
        request.url.path().starts_with("/v1/model")
            && request.headers.get("authorization").is_some_and(|value| value.as_bytes() == bearer.as_bytes())
    };
    service.received_requests().await.unwrap().iter().filter(ours).count()
}

/// Les réglages que l'assistant envoie : aucun modèle n'y est choisi.
fn without_model() -> DigestConfig {
    DigestConfig { service: DigestService { model: String::new(), ..config().service }, ..config() }
}

fn model_of(state: &DigestState) -> &str {
    &state.config.as_ref().expect("synthèse activée").service.model
}

/// La clé et le modèle arrivent ensemble : la page ne voit jamais une clé
/// confirmée sans le modèle que le service propose.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_confirmee_range_le_deepseek_le_plus_recent() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let service =
        serving(&bench, &["mistral-large", "deepseek-v3.2", "deepseek-v5", "deepseek-v4"], &["deepseek-v5"]).await;
    let waiting = bench.service.clone().digest_configure(without_model()).await.expect("activée sans modèle");
    assert_eq!((model_of(&waiting), waiting.has_key), ("", false));
    assert_eq!(listings(&service, KEY).await, 0, "rien ne part avant la confirmation");
    let before = bench.emitted("digest").len();

    let state = confirm(&bench, KEY).await.unwrap();
    assert!(state.has_key && state.pending_address.is_none(), "{state:?}");
    assert_eq!(model_of(&state), "deepseek-v4", "le plus récent de ceux qui savent appeler un outil");
    assert_eq!(read_state(&bench).await, state, "le modèle est rangé");
    assert_eq!(listings(&service, KEY).await, 2, "les modèles, puis ce que le service en dit");
    let announced: Vec<(Value, Value)> = bench.emitted("digest")[before..]
        .iter()
        .map(|state| (state["hasKey"].clone(), state["config"]["service"]["model"].clone()))
        .collect();
    assert_eq!(announced, [(json!(true), json!("deepseek-v4"))]);
}

/// Sans DeepSeek, ou sans réponse du service : la clé est confirmée, aucun
/// modèle n'est pris au hasard, et aucune synthèse ne part.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_modele_choisi_aucune_synthese_ne_part() {
    for answers in [true, false] {
        let server = mock_server().await;
        let bench = session(&server).await;
        history(&server, two_messages()).await;
        let service = serving(&bench, &["mistral-large"], &[]).await;
        if !answers {
            service.reset().await;
        }
        let dir = Dir::new();
        let launched = dir.0.join("recette-recue.json");
        install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
        bench.service.clone().digest_configure(without_model()).await.unwrap();
        let state = confirm(&bench, KEY).await.expect("la clé se range quand même");
        assert_eq!((model_of(&state), state.has_key), ("", true), "le service répond : {answers}");
        assert!(listings(&service, KEY).await > 0, "le service n'a pas été interrogé");

        let done = run(&bench).await.unwrap();
        assert_eq!(done.last_run.and_then(|run| run.error).as_deref(), Some(NO_MODEL));
        let preview = bench.service.clone().digest_preview(without_model()).await;
        assert_eq!(refusal("aperçu sans modèle", preview), NO_MODEL);
        assert!(!launched.exists(), "iterion lancé sans modèle");
        assert_eq!(history_asked(&server).await, 0, "un canal est lu pour une synthèse sans modèle");
    }
}

/// Une nouvelle clé pour des réglages qui ont déjà leur modèle : il ne change
/// pas, et rien n'est demandé au service.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_nouvelle_cle_ne_change_pas_le_modele_choisi() {
    const NEW_KEY: &str = "sk-FACTICE-nouvelle-cle-1670-4c1d";
    let server = mock_server().await;
    let bench = session(&server).await;
    let service = serving(&bench, &["deepseek-v4"], &[]).await;
    configure(&bench, config()).await;
    bench.service.clone().digest_request_key().await.unwrap();
    let state = confirm(&bench, NEW_KEY).await.unwrap();
    assert_eq!(model_of(&state), "modele-essai");
    assert_eq!((listings(&service, KEY).await, listings(&service, NEW_KEY).await), (0, 0));
}

/// Une décision que le moteur refuse, ou qui refuse l'adresse : la clé saisie
/// ne part pas vers le service.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_decision_refusee_n_envoie_pas_la_cle() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let service = serving(&bench, &["deepseek-v4"], &[]).await;
    let quoting = DigestConfig { brief: format!("Écarte {KEY}."), ..without_model() };
    bench.service.clone().digest_configure(quoting).await.unwrap();
    let token = bench.service.clone().digest_pending().await.unwrap().unwrap().token;
    let decide = |token: &str, confirm: bool, key: Option<&str>| {
        bench.service.clone().digest_decide(token.to_owned(), confirm, key.map(str::to_owned))
    };
    assert_eq!(refusal("clé citée par la consigne", decide(&token, true, Some(KEY)).await), secret::SETTINGS_HOLD_KEY);
    bench.service.clone().digest_configure(without_model()).await.unwrap();
    assert!(refusal("affichage périmé", decide("perime", true, Some(KEY)).await).contains("a changé entre-temps"));
    assert!(refusal("clé avec un refus", decide(&token, false, Some(KEY)).await).contains("ne s'envoie qu'avec"));
    decide(&token, false, None).await.expect("adresse refusée");
    assert!(refusal("rien n'attend", decide(&token, true, Some(KEY)).await).contains("Aucune adresse"));
    assert_eq!(listings(&service, KEY).await, 0, "la clé est partie malgré le refus");
}

/// La décision est rangée avant que le service réponde : rouverte pendant
/// l'attente, la fenêtre n'a plus rien à décider, un second clic est refusé,
/// et la page ne reçoit l'état qu'une fois, avec le modèle.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_decision_est_rangee_avant_la_reponse_du_service() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let service = Holding::new(&bench, &[(KEY, "deepseek-v4")]).await;
    bench.service.clone().digest_configure(without_model()).await.unwrap();
    let token = bench.service.clone().digest_pending().await.unwrap().unwrap().token;
    let decide = redeciding(&bench, KEY).await;
    service.asked(KEY).await;

    let before = bench.emitted("digest").len();
    assert_eq!(stored_key(&bench).await.as_deref(), Some(KEY), "la clé attend le service pour se ranger");
    assert!(bench.service.clone().digest_pending().await.unwrap().is_none(), "l'adresse décidée attend encore");
    let refused = bench.service.clone().digest_decide(token, false, None).await;
    assert!(refusal("refus après la confirmation", refused).contains("Aucune adresse"));
    assert!(!decide.is_finished(), "la confirmation a fini avant : l'essai ne prouve rien");
    assert_eq!(bench.emitted("digest").len(), before, "une clé sans modèle est annoncée");

    service.answer(KEY);
    let state = ended(decide).await.unwrap();
    assert_eq!((model_of(&state), state.has_key, state.pending_address.as_deref()), ("deepseek-v4", true, None));
    assert_eq!(bench.emitted("digest").len(), before + 1);
}

/// Deux clés confirmées de suite, la seconde pendant que le service répond à
/// la première : la dernière reste, et le modèle vient de sa liste, même si
/// l'autre arrive avant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_derniere_cle_confirmee_reste_et_choisit_le_modele() {
    const NEW_KEY: &str = "sk-FACTICE-seconde-cle-1670-77ad";
    let server = mock_server().await;
    let bench = session(&server).await;
    let service = Holding::new(&bench, &[(KEY, "deepseek-v4"), (NEW_KEY, "deepseek-v3.2")]).await;
    let first = deciding(&bench, KEY).await;
    service.asked(KEY).await;
    bench.service.clone().digest_request_key().await.expect("« Changer la clé… » pendant l'attente");
    let second = redeciding(&bench, NEW_KEY).await;
    service.asked(NEW_KEY).await;

    service.answer(KEY);
    let state = ended(first).await.unwrap();
    assert_eq!((model_of(&state), state.has_key), ("", true), "le modèle vient d'une clé remplacée");
    service.answer(NEW_KEY);
    let state = ended(second).await.unwrap();
    assert_eq!((model_of(&state), state.has_key), ("deepseek-v3.2", true));
    assert_eq!(stored_key(&bench).await.as_deref(), Some(NEW_KEY));
}

/// « Désactiver et effacer » pendant que la confirmation demande ses modèles
/// au service : la demande s'arrête, et ni la clé ni le modèle ne reviennent,
/// même si les réglages et l'attente ne se sont pas effacés.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn effacer_pendant_le_choix_du_modele_ne_laisse_ni_cle_ni_modele() {
    for broken in [false, true] {
        let server = mock_server().await;
        let bench = session(&server).await;
        let (silent, mut sent) = silent_service().await;
        stand_in(&bench, &silent);
        let decide = deciding(&bench, KEY).await;
        connecting(&mut sent, 1).await;

        let failures = broken
            .then(|| [CONFIG_KEY, PENDING_KEY].map(|key| super::super::super::saved::failure::on(&bench.service, key)));
        let disabled = bench.service.clone().digest_disable().await;
        drop(failures);
        assert_eq!(disabled.is_err(), broken, "l'essai n'a pas joué sa panne");
        let state = tokio::time::timeout(Duration::from_secs(5), decide)
            .await
            .expect("la décision attend encore")
            .unwrap()
            .expect("la décision était rangée avant l'effacement");
        closed(&mut sent, 1).await;
        assert!(!state.has_key, "en panne : {broken}");
        assert_eq!(state.config.map(|config| config.service.model).unwrap_or_default(), "", "en panne : {broken}");
        assert!(stored_key(&bench).await.is_none(), "la clé est revenue, en panne : {broken}");
    }
}

/// Un modèle que l'agent enregistre pendant que la confirmation demande ceux
/// du service reste ; une autre adresse ne reçoit pas celui de la première.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn des_reglages_enregistres_pendant_le_choix_restent() {
    let elsewhere = DigestConfig {
        service: DigestService { base_url: ELSEWHERE.to_owned(), ..without_model().service },
        ..without_model()
    };
    for (saved, expected) in [(config(), ("modele-essai", true)), (elsewhere, ("", false))] {
        let server = mock_server().await;
        let bench = session(&server).await;
        let service = Holding::new(&bench, &[(KEY, "deepseek-v4")]).await;
        let decide = deciding(&bench, KEY).await;
        service.asked(KEY).await;
        bench.service.clone().digest_configure(saved.clone()).await.expect("réglages enregistrés pendant la demande");
        service.answer(KEY);
        let state = ended(decide).await.unwrap();
        assert_eq!((model_of(&state), state.has_key), expected);
        assert_eq!(state.config.unwrap().service.base_url, saved.service.base_url);
    }
}

/// Des réglages enregistrés sans modèle pendant que le service répond : la
/// page ne sait pas encore que la clé est là. Ils passent, et le modèle suit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn des_reglages_enregistres_sans_modele_pendant_le_choix_le_recoivent() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let service = Holding::new(&bench, &[(KEY, "deepseek-v4")]).await;
    let decide = deciding(&bench, KEY).await;
    service.asked(KEY).await;
    let edited = DigestConfig { brief: "Une autre consigne.".to_owned(), ..without_model() };
    bench.service.clone().digest_configure(edited).await.expect("sans modèle, comme avant");
    service.answer(KEY);
    let state = ended(decide).await.unwrap();
    assert_eq!(model_of(&state), "deepseek-v4");
    assert_eq!(state.config.unwrap().brief, "Une autre consigne.");
}

/// Le modèle du service qui ne se range pas : la clé, elle, est rangée, la
/// décision aboutit, l'état dit que le modèle manque, et le journal aussi.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_modele_qui_ne_se_range_pas_reste_a_choisir() {
    let server = mock_server().await;
    let bench = session(&server).await;
    serving(&bench, &["deepseek-v4"], &[]).await;
    bench.service.clone().digest_configure(without_model()).await.unwrap();
    let failure = super::super::super::saved::failure::on(&bench.service, CONFIG_KEY);
    let (decided, journal) = with_journal(confirm(&bench, KEY)).await;
    drop(failure);
    let state = decided.expect("la décision est rangée");
    assert_eq!((model_of(&state), state.has_key, state.pending_address.is_none()), ("", true, true));
    assert!(journal.contains("celui du service ne s'est pas rangé"), "{journal}");
    assert!(!journal.contains(KEY), "clé dans le journal");
}

/// Les fichiers de `dir` déjà effacés que l'app tient encore ouverts.
#[cfg(target_os = "linux")]
fn open_but_erased(dir: &std::path::Path) -> usize {
    let held = |fd: std::io::Result<fs::DirEntry>| fs::read_link(fd.ok()?.path()).ok();
    let erased =
        |target: &std::path::PathBuf| target.starts_with(dir) && target.to_string_lossy().ends_with(" (deleted)");
    fs::read_dir("/proc/self/fd").unwrap().filter_map(held).filter(erased).count()
}

/// Une déconnexion pendant que la confirmation attend le service : la base du
/// compte est fermée quand elle s'efface. Sous Windows, un seul fichier encore
/// ouvert empêche l'effacement (#1336) ; ici, `/proc` les montre.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn la_deconnexion_pendant_le_choix_du_modele_efface_une_base_fermee() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let service = Holding::new(&bench, &[(KEY, "deepseek-v4")]).await;
    let decide = deciding(&bench, KEY).await;
    service.asked(KEY).await;
    let dir = bench.service.active.lock().await.as_ref().unwrap().store_dir.clone();

    // La déconnexion s'arrête sur ce verrou, juste après l'effacement de la base. Aucune
    // tâche de fond ne le prend sans conversation ouverte : arrêtée dessus, elle garderait la base.
    // Hors des fils de tokio : figée sur l'un d'eux, elle y retiendrait le ménage du SDK, qui la garde aussi.
    let holder = bench.service.clone();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let (holding, held) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _kept = holder.replies_lost.lock().unwrap();
        holding.send(()).unwrap();
        let _ = released.recv();
    });
    held.recv().unwrap();
    let (handle, leaving) = (tokio::runtime::Handle::current(), bench.service.clone());
    let logout = tokio::task::spawn_blocking(move || handle.block_on(leaving.logout()));
    until("base effacée", || !dir.exists()).await;
    // Le ménage de la session finit de lui-même ; une base tenue par la décision, elle, reste ouverte.
    let waited = Instant::now();
    while open_but_erased(&dir) > 0 && waited.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let open = open_but_erased(&dir);
    let waiting = !decide.is_finished();
    release.send(()).unwrap();
    holder.join().unwrap();
    ended(logout).await.unwrap();
    assert!(refusal("décision après la déconnexion", ended(decide).await).contains("non connecté"));
    assert!(waiting, "la décision a fini avant la déconnexion : l'essai ne prouve rien");
    assert_eq!(open, 0, "la décision en attente garde la base ouverte pendant son effacement");
}

/// Un modèle rangé ne s'efface pas tant que la clé de son adresse est là,
/// même quand une autre clé attend sa fenêtre : celle d'avant sert encore.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_modele_range_ne_s_efface_pas_tant_que_sa_cle_est_la() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    for waiting in [false, true] {
        if waiting {
            bench.service.clone().digest_request_key().await.unwrap();
        }
        let refused = refusal("sans modèle", bench.service.clone().digest_configure(without_model()).await);
        assert_eq!(refused, "Modèle refusé\u{a0}: il est vide.", "une clé attend : {waiting}");
        assert_eq!(model_of(&read_state(&bench).await), "modele-essai", "un refus ne change rien");
    }
}

/// De retour à l'adresse confirmée, dont la page n'a pas pu lister les
/// modèles : les réglages passent sans modèle, et il reste à choisir. Une
/// fois choisi, il ne s'efface plus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn revenir_a_l_adresse_confirmee_ne_demande_pas_de_modele() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let mut moved = without_model();
    moved.service.base_url = "https://autre.exemple.fr".to_owned();
    let waiting = bench.service.clone().digest_configure(moved).await.unwrap();
    assert!(!waiting.has_key && waiting.pending_address.is_some(), "{waiting:?}");
    let back = bench.service.clone().digest_configure(without_model()).await.expect("l'adresse confirmée");
    assert_eq!((model_of(&back), back.has_key), ("", true));
    bench.service.clone().digest_configure(config()).await.expect("le modèle choisi");
    let refused = refusal("sans modèle", bench.service.clone().digest_configure(without_model()).await);
    assert_eq!(refused, "Modèle refusé\u{a0}: il est vide.");
}

// ------------------------------------------------------------ la place et l'annonce (P7)

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lancer_maintenant_rend_l_etat_une_fois_l_execution_finie() {
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let preview = bench.service.clone().digest_preview(config());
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
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;

    // Des réglages sans clé rangée, rangés sans annonce : la tâche de la liste
    // des salons les annonce, ici avant l'exécution (sous charge, elle peut
    // tomber avant, pendant ou après).
    put(&bench, CONFIG_KEY, &config()).await;
    rooms_listed(&bench).await;
    let without_key = run(&bench).await;
    let said = announced(&bench);
    assert_eq!(said.first(), Some(&false), "la liste des salons annonce les réglages : {said:?}");
    assert!(start_then_end(&said), "le départ, puis la fin de l'exécution, sont annoncés : {said:?}");
    assert!(!read_state(&bench).await.running, "la place est libre");
    let without_key = without_key.expect("un échec de l'exécution n'est pas une erreur de la commande");
    assert_eq!(without_key.last_run.and_then(|run| run.error).as_deref(), Some(NO_CONFIRMED_KEY));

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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let preview = bench.service.clone().digest_preview(config()).await.unwrap();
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
    assert_eq!(bench.service.clone().digest_preview(config()).await.unwrap(), None);
}

// ------------------------------------------------------------ le rangement (P4, P5)

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_ticket_d_une_autre_session_ne_range_rien() {
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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

/// Un reste que l'effacement ordinaire ne sait pas ouvrir : iterion l'a fermé à l'agent.
#[cfg(target_os = "linux")]
fn closed_leftover(store_dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let closed = store_dir.join(RUN_DIR).join("reste").join("fermé");
    fs::create_dir_all(&closed).unwrap();
    fs::write(closed.join("message"), "texte d'un message").unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    assert!(fs::read_dir(&closed).is_err(), "témoin : le dossier est fermé");
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_deconnexion_efface_la_base_malgre_un_reste_ferme() {
    let server = mock_server().await;
    let bench = session(&server).await;
    closed_leftover(&store_dir(&bench).await);
    bench.service.clone().logout().await.unwrap();
    assert!(bench.stores().is_empty(), "bases restées après la déconnexion : {:?}", bench.stores());
}

/// Au lancement, les bases qui ne resserviront pas : toutes sans session, les
/// seules marquées sans trousseau.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn une_vieille_base_part_au_lancement_malgre_un_reste_ferme() {
    let bench = Bench::new();
    bench.add_store("ancienne");
    closed_leftover(&bench.stores_dir().join("ancienne"));
    bench.service.clone().restore().await;
    assert!(bench.stores().is_empty(), "sans session : {:?}", bench.stores());

    let bench = Bench::new();
    bench.add_store("marquée");
    let store = bench.stores_dir().join("marquée");
    closed_leftover(&store);
    fs::write(store.join(crate::matrix::UNSAVED_MARK), b"").unwrap();
    bench.remove_keyring();
    bench.service.clone().restore().await;
    assert!(bench.stores().is_empty(), "sans trousseau : {:?}", bench.stores());
}

/// Un lien à la place du dossier des lancements part avec la base, sans être suivi.
#[cfg(unix)]
#[tokio::test]
async fn une_vieille_base_part_meme_si_le_dossier_des_lancements_est_un_lien() {
    let (bench, elsewhere) = (Bench::new(), Dir::new());
    let kept = elsewhere.0.join("reste").join("garde");
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    fs::write(&kept, "à l'agent").unwrap();
    bench.add_store("ancienne");
    std::os::unix::fs::symlink(&elsewhere.0, bench.stores_dir().join("ancienne").join(RUN_DIR)).unwrap();
    bench.service.clone().restore().await;
    assert!(bench.stores().is_empty(), "{:?}", bench.stores());
    assert!(kept.exists(), "le lien a été suivi");
}

/// Une base que l'agent ne peut plus ouvrir n'est pas une base effacée.
#[cfg(unix)]
#[tokio::test]
async fn une_base_fermee_a_l_agent_n_est_pas_dite_effacee() {
    use std::os::unix::fs::PermissionsExt;
    let bench = Bench::new();
    bench.add_store("fermée");
    let (stores, store) = (bench.stores_dir(), bench.stores_dir().join("fermée"));
    fs::set_permissions(&stores, fs::Permissions::from_mode(0o600)).unwrap();
    let erased = MatrixService::erase_store(store.clone()).await;
    fs::set_permissions(&stores, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(erased.is_err() && store.is_dir());
    MatrixService::erase_store(store.clone()).await.unwrap();
    MatrixService::erase_store(store).await.expect("déjà partie");
}

/// Pendant que la déconnexion attend iterion, son dossier existe encore
/// dans la base du compte. Il disparaît avec elle dès la fin du lancement.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_deconnexion_arrete_iterion_avant_d_effacer_la_base() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let work = runs_dir(&bench).await.join("en-cours");
    fs::create_dir_all(&work).unwrap();
    let handle = Handle::new();
    let turn = hold_run(&bench, &handle).await;

    let logout = tokio::spawn(bench.service.clone().logout());
    until("arrêt demandé à iterion", || handle.stopped()).await;
    assert!(work.is_dir(), "la base effacée avant l'arrêt d'iterion");
    assert!(!logout.is_finished(), "la déconnexion n'a pas attendu iterion");
    drop(turn);
    ended(logout).await.unwrap();
    assert!(bench.stores().is_empty(), "bases restées après la déconnexion : {:?}", bench.stores());
}

/// En complément de l'ordre des effacements, vérifier l'arrêt du processus
/// et ce que rend l'exécution qui perd sa session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_deconnexion_arrete_le_processus_sans_rien_annoncer_ensuite() {
    let server = mock_server().await;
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
    let server = mock_server().await;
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

/// Les restes d'un autre lancement ne sont effacés qu'après l'arrêt
/// de celui que la désactivation trouve en cours.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desactiver_arrete_iterion_avant_d_effacer_les_restes() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let runs = runs_dir(&bench).await;
    let left = runs.join("reste");
    fs::create_dir_all(&left).unwrap();
    let handle = Handle::new();
    let turn = hold_run(&bench, &handle).await;

    let disable = tokio::spawn(bench.service.clone().digest_disable());
    until("arrêt demandé à iterion", || handle.stopped()).await;
    assert!(left.is_dir(), "le ménage est passé avant l'arrêt d'iterion");
    assert!(!disable.is_finished(), "la désactivation n'a pas attendu iterion");
    drop(turn);
    ended(disable).await.unwrap();
    assert!(listed(&runs).is_empty(), "dossiers restés après la désactivation : {:?}", listed(&runs));
}

/// Un reste qui ne s'efface pas : la désactivation le dit, une fois tout le reste effacé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desactiver_dit_quand_un_reste_ne_s_efface_pas() {
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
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
    let server = mock_server().await;
    // Une session sans salon : aucun salon n'y ajoute de tâche en cours de route.
    let mut bench = open_session(&server).await;
    let every = |hours| DigestConfig { scope: all(), ..every(hours) };
    // Sans synthèse activée : pas de tâche du rythme, et treize tâches de session.
    assert!(rhythm(&bench).await.is_none(), "une tâche du rythme sans synthèse activée");
    assert_eq!(bench.service.session_tasks().await, 13);

    // Activée : une tâche, à part de celles de la session.
    kept_all(&bench, every(2)).await;
    configure(&bench, every(2)).await;
    let first = rhythm(&bench).await.expect("une tâche du rythme, la synthèse activée");
    assert!(!first.is_finished());
    assert_eq!(bench.service.session_tasks().await, 13);

    // De nouveaux réglages : la tâche précédente est abandonnée, une neuve la remplace.
    configure(&bench, every(4)).await;
    let second = rhythm(&bench).await.expect("une tâche du rythme, après de nouveaux réglages");
    until("tâche précédente abandonnée", || first.is_finished()).await;
    assert!(!second.is_finished());
    assert_eq!(bench.service.session_tasks().await, 13);

    // L'app se ferme : la tâche s'arrête. Elle repart à l'ouverture, la synthèse étant activée.
    bench.close_app().await;
    until("tâche arrêtée à la fermeture de l'app", || second.is_finished()).await;
    bench.reopen_app();
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    let third = rhythm(&bench).await.expect("une tâche du rythme, à l'ouverture de la session");
    assert!(!third.is_finished());
    assert_eq!(bench.service.session_tasks().await, 13);

    // Désactivée : plus de tâche.
    bench.service.clone().digest_disable().await.unwrap();
    assert!(rhythm(&bench).await.is_none(), "une tâche du rythme après la désactivation");
    until("tâche abandonnée à la désactivation", || third.is_finished()).await;
}

/// Un passage du rythme, fait à la main : le rythme est celui que l'essai donne.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_passage_du_rythme_lance_l_execution_due_et_elle_seule() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
    let service = &bench.service;

    // Sans réglages : rien, et le rythme n'est pas consulté.
    service.digest_tick(1_000, 2_000, |_, _, _| panic!("rythme consulté sans réglages")).await.unwrap();
    assert!(announced(&bench).is_empty());

    // Jamais exécutée : l'échéance compte depuis les réglages rangés. Pas due : rien ne part.
    let before = now_ms();
    configure(&bench, every(2)).await;
    let configured = since(&bench).await.expect("l'instant des réglages est rangé avec eux");
    assert!(configured >= before, "réglages rangés à {configured}, avant {before}");
    let mut asked = Vec::new();
    let mut not_due = |schedule: &DigestSchedule, after: u64, now: u64| {
        asked.push((schedule.clone(), after, now));
        Ok(false)
    };
    service.digest_tick(1_000, 2_000, &mut not_due).await.unwrap();
    // Des réglages rangés sans leur instant : il vaut le démarrage de la tâche, et se range.
    service.saved_store().await.unwrap().remove_value(SINCE_KEY).await.unwrap();
    service.digest_tick(1_000, 2_000, &mut not_due).await.unwrap();
    let every_two = DigestSchedule::Every { hours: 2 };
    assert_eq!(asked, [(every_two.clone(), configured, 2_000), (every_two, 1_000, 2_000)]);
    assert_eq!(since(&bench).await, Some(1_000));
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

// ------------------------------------------------------------ ce qui part

/// La garantie, par le chemin public : un corpus hostile, puis « Lancer
/// maintenant ». De tout ce que la recette donne à iterion, le seul
/// identifiant Matrix est celui qu'un membre a tapé lui-même dans son message.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_corpus_hostile_ne_fait_partir_aucun_identifiant_matrix() {
    const ALIASED: &str = "!budget:localhost";
    const HOLDING: &str = "!conseil:localhost";
    const DIRECT: &str = "!direct:localhost";
    /// L'identifiant qu'un membre tape lui-même : le témoin, qui part avec son texte.
    const TYPED: &str = "@collegue:localhost";
    let server = mock_server().await;
    rules_on_server(&server).await;
    let bench = open_session(&server).await;
    let me = user_id();
    let a_room = |tag: &str, name: &str, display: &str| {
        let named = json!({ "membership": "join", "displayname": display });
        joined(
            vec![
                state(
                    "m.room.create",
                    "",
                    OTHER,
                    &format!("$creation-{tag}"),
                    1,
                    json!({ "creator": OTHER, "room_version": "10" }),
                ),
                state("m.room.member", &me, &me, &format!("$arrivee-{tag}"), 2, json!({ "membership": "join" })),
                restricted(tag),
                state("m.room.name", "", OTHER, &format!("$nom-{tag}"), 3, json!({ "name": name })),
                state("m.room.member", OTHER, OTHER, &format!("$membre-{tag}"), 4, named),
            ],
            vec![],
        )
    };
    let rooms = json!({
        ROOM: a_room("atlas", "Projet Atlas", "Autre Membre"),
        ALIASED: a_room("budget", "#reconnaissable:localhost", STRANGER),
        HOLDING: a_room("conseil", "Suivi (!reconnaissable:localhost)", "Camille (@reconnaissable:localhost)"),
        DIRECT: a_room("direct", "@reconnaissable:localhost", "@reconnais\u{200b}sable:localhost"),
    });
    let direct = json!({ "events": [{ "type": "m.direct", "content": { OTHER: [DIRECT] } }] });
    sync(&bench, &server, json!({ "next_batch": "s1", "account_data": direct, "rooms": { "join": rooms } })).await;

    let quoted = |mark: &str, body: &str| format!("> {mark}<{STRANGER}> Texte cité\n> suite de {STRANGER}\n\n{body}");
    let mut replies = text("$reponse", 3, &quoted("", "Réponse à un message"));
    replies["content"]["m.relates_to"] = json!({ "m.in_reply_to": { "event_id": "$question-reconnaissable" } });
    let mut applauds = text("$reponse-action", 4, &quoted("* ", "Réponse à une action"));
    applauds["content"]["m.relates_to"] = json!({ "m.in_reply_to": { "event_id": "$action-reconnaissable" } });
    let mut edited = text("$retouche", 5, "* Réponse retouchée");
    edited["content"]["m.new_content"] = json!({ "msgtype": "m.text", "body": quoted("* ", "Réponse retouchée") });
    edited["content"]["m.relates_to"] = json!({ "rel_type": "m.replace", "event_id": "$a-retoucher" });
    let mut threaded = text("$dans-le-fil", 7, "Suite du fil");
    threaded["content"]["m.relates_to"] = json!({ "rel_type": "m.thread", "event_id": "$racine-reconnaissable" });
    let mut verifying =
        text_from(STRANGER, "$verification", 8, &format!("{STRANGER} is requesting to verify your key"));
    verifying["content"]["msgtype"] = json!("m.key.verification.request");
    let atlas = vec![
        text("$tape", 1, &format!("Voyez avec {TYPED} pour la suite.")),
        text_from(STRANGER, "$sans-fiche", 2, "Message d'un compte sans fiche"),
        replies,
        applauds,
        edited,
        text("$a-retoucher", 6, "Message à retoucher"),
        threaded,
        verifying,
    ];
    let elsewhere = |room: &str, body: &str| {
        let mut event = text(&format!("$message-{body}"), 1, body);
        event["room_id"] = json!(room);
        vec![event]
    };
    for (room, events) in [
        (ROOM, atlas),
        (ALIASED, elsewhere(ALIASED, "budget")),
        (HOLDING, elsewhere(HOLDING, "conseil")),
        (DIRECT, elsewhere(DIRECT, "direct")),
    ] {
        let messages = format!("/_matrix/client/v3/rooms/{room}/messages");
        Mock::given(method("GET")).and(path(messages)).respond_with(page(events)).mount(server.server()).await;
    }
    configure(&bench, DigestConfig { scope: all(), ..config() }).await;
    let dir = Dir::new();
    let received = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&received, recipe::NODE, &nothing_output()));

    run(&bench).await.unwrap();
    let recipe = fs::read_to_string(&received).expect("iterion a été lancé, et a reçu une recette");
    let sent: Value = serde_json::from_str(&recipe).unwrap();
    let messages = sent["preset_vars"]["messages_json"].as_array().expect("des messages").clone();
    let field = |name: &str| -> Vec<String> {
        messages.iter().map(|message| message[name].as_str().unwrap_or_default().to_owned()).collect()
    };
    // Ce qui doit partir est parti : chaque texte sans sa citation de repli, et le témoin avec son identifiant.
    let mut texts = field("text");
    texts.sort();
    assert_eq!(
        texts,
        [
            "Message d'un compte sans fiche",
            "Réponse retouchée",
            "Réponse à un message",
            "Réponse à une action",
            "Suite du fil",
            "Voyez avec @collegue:localhost pour la suite.",
            "budget",
            "conseil",
        ]
    );
    // Les noms : jamais un identifiant, ni rien qui en porte un.
    let channels: HashSet<String> = field("channel").into_iter().collect();
    let authors: HashSet<String> = field("author").into_iter().collect();
    let set = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<HashSet<String>>();
    assert_eq!(channels, set(&["Projet Atlas", "Canal sans nom"]));
    assert_eq!(authors, set(&["Autre Membre", "Membre"]));
    // Toute la recette : le serveur des identifiants n'y est nommé qu'une fois, par le témoin.
    assert_eq!(recipe.matches("localhost").count(), 1, "un identifiant Matrix dans la recette : {recipe}");
    assert_eq!(recipe.matches(TYPED).count(), 1, "le témoin est parti avec son texte : {recipe}");
    for (sigil, typed) in [('@', 1), ('!', 0), ('#', 0), ('$', 0)] {
        assert_eq!(recipe.matches(sigil).count(), typed, "«\u{a0}{sigil}\u{a0}» dans la recette : {recipe}");
    }
    assert!(!recipe.contains("reconnaissable"), "un identifiant cité dans la recette : {recipe}");
}

/// La liste des modèles rendue à la page est coupée à mille noms, dans l'ordre
/// du service, ceux qu'Alpaga peut retenir d'abord, et le journal dit la coupe
/// sans aucun nom.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_liste_des_modeles_est_coupee_a_mille_noms() {
    let service = MockServer::start().await;
    let listed = |count: usize| json!({ "data": (0..count).map(|n| json!({ "id": format!("modele-{n}") })).collect::<Vec<_>>() });
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listed(1_500)))
        .mount(&service)
        .await;
    let local = Service::local(service.uri(), KEY.to_owned());

    let (models, journal) = with_journal(models_of(&local, "")).await;
    let models = models.unwrap();
    assert_eq!(models.len(), 1_000);
    assert_eq!((models[0].id.as_str(), models[999].id.as_str()), ("modele-0", "modele-999"));
    assert!(journal.contains("1500 noms de modèles rendus, 1000 gardés"), "{journal}");
    assert!(!journal.contains("modele-"), "le journal cite le service : {journal}");

    // Un DeepSeek placé après le millième modèle n'est pas coupé, le modèle déjà choisi non plus.
    let service = MockServer::start().await;
    let mut late = listed(1_500);
    late["data"][1_200]["id"] = json!("deepseek-v4");
    late["data"][1_400]["id"] = json!("deepseek-v5");
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(late))
        .mount(&service)
        .await;
    let models = models_of(&Service::local(service.uri(), KEY.to_owned()), "modele-1300").await.unwrap();
    let names: Vec<&str> = models.iter().map(|model| model.id.as_str()).collect();
    assert_eq!((names.len(), &names[..4]), (1_000, &["deepseek-v4", "modele-1300", "deepseek-v5", "modele-0"][..]));
    assert_eq!(choice::suggested(&models, "").as_deref(), Some("deepseek-v5"));

    // Mille noms tout juste : aucun ne sort, et le journal ne dit rien.
    let service = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listed(1_000)))
        .mount(&service)
        .await;
    let (models, journal) = with_journal(models_of(&Service::local(service.uri(), KEY.to_owned()), "")).await;
    assert_eq!(models.unwrap().len(), 1_000);
    assert!(!journal.contains("liste des modèles coupée"), "{journal}");
}

// ------------------------------------------------------------ la clé dans un texte

fn with_model(model: &str) -> DigestConfig {
    DigestConfig { service: DigestService { model: model.to_owned(), ..config().service }, ..config() }
}

/// Un nom de modèle qui porte la clé du service est refusé, que la clé
/// arrive par la fenêtre de confirmation ou soit déjà rangée, et la clé
/// n'en est pas rangée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_modele_qui_porte_la_cle_est_refuse_par_les_reglages() {
    const REFUSED: &str = "Modèle refusé\u{a0}: il contient la clé du service.";
    let server = mock_server().await;
    let bench = session(&server).await;
    // La clé saisie dans la fenêtre, après les réglages.
    let given = configure_with(&bench, with_model(&format!("modele-{KEY}")), KEY).await;
    assert_eq!(refusal("modèle qui porte la clé saisie", given), REFUSED);
    let state = read_state(&bench).await;
    assert!(!state.has_key && state.pending_address.is_some(), "clé rangée malgré le refus");
    assert_eq!(secret::stored(&bench.service.saved_store().await.unwrap()).await, None);

    // La clé déjà rangée.
    configure(&bench, config()).await;
    let kept = bench.service.clone().digest_configure(with_model(KEY));
    assert_eq!(refusal("modèle qui porte la clé rangée", kept.await), REFUSED);
    let state = read_state(&bench).await;
    assert_eq!(state.config.map(|config| config.service.model).as_deref(), Some("modele-essai"));
}

/// La clé rangée pour une adresse, tapée comme nom de modèle avec une autre
/// adresse : refusée aussi. Acceptée, elle partirait à la page dans les
/// réglages, puis en argument d'iterion vers l'autre service.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_rangee_pour_une_adresse_ne_devient_pas_le_modele_d_une_autre() {
    const REFUSED: &str = "Modèle refusé\u{a0}: il contient la clé du service.";
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let elsewhere = DigestConfig {
        service: DigestService { base_url: ELSEWHERE.to_owned(), model: format!("modele-{KEY}"), effort: None },
        ..config()
    };
    let refused = bench.service.clone().digest_configure(elsewhere).await;
    assert_eq!(refusal("la clé de l'adresse rangée en nom de modèle d'une autre", refused), REFUSED);
    let state = read_state(&bench).await;
    assert_eq!(state.config.map(|config| config.service.model).as_deref(), Some("modele-essai"));
    assert!(!sent(&bench).contains(KEY), "la clé rangée part vers la page comme nom de modèle");
}

/// Une clé de moins de seize caractères ne fait refuser aucun modèle : « x »
/// est dans bien des noms. À seize, elle compte.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_courte_ne_fait_refuser_aucun_modele() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let on = &bench;
    let configured = |model: String, key: String| async move { configure_with(on, with_model(&model), &key).await };
    configured("mixtral-8x7b-instruct".to_owned(), "x".to_owned()).await.expect("une clé d'un caractère");
    let fifteen = "k".repeat(15);
    configured(format!("modele-{fifteen}"), fifteen).await.expect("une clé de quinze caractères");
    let sixteen = "k".repeat(16);
    let refused = refusal("modèle qui porte une clé de seize caractères", configured(sixteen.clone(), sixteen).await);
    assert!(refused.contains("il contient la clé du service"), "{refused}");
}

/// Deux points : le premier cite `$m1`, le second `$m2`.
fn two_points_output() -> Value {
    json!({
        "nothing": false,
        "title": "Mise en production",
        "points": [
            { "title": "Recette", "summary": "La recette est finie.", "importance": "info", "sources": ["m2"] },
            { "title": "Jeudi", "summary": "La mise en production est jeudi.", "importance": "act", "sources": ["m1"] },
        ],
    })
}

/// Ce qui redit la clé du service est écarté, jamais rangé, montré ni
/// journalisé : un point qui la porte (titre, résumé, extrait d'une source),
/// et le titre de la synthèse, qui redevient « Synthèse ». La synthèse n'est
/// pas refusée pour autant : les repères avancent, et le même lot ne repart
/// pas. La clé coupée par un caractère invisible, que le moteur retire,
/// compte aussi.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ce_qui_redit_la_cle_est_ecarte_sans_bloquer_le_lot() {
    let cut = format!("{}\u{200b}{}", &KEY[..10], &KEY[10..]);
    // (cas, champs modifiés et leur texte, message `$m2` qui porte la clé, titres des points gardés, titre gardé)
    type Case<'a> = (&'a str, Vec<(&'a str, String)>, bool, &'a [&'a str], &'a str);
    let cases: [Case; 6] = [
        (
            "dans le titre de la synthèse",
            vec![("/title", format!("Clé {KEY}"))],
            false,
            &["Recette", "Jeudi"],
            "Synthèse",
        ),
        (
            "dans le titre d'un point",
            vec![("/points/0/title", KEY.to_owned())],
            false,
            &["Jeudi"],
            "Mise en production",
        ),
        (
            "dans un résumé, coupée",
            vec![("/points/0/summary", format!("Voir {cut}."))],
            false,
            &["Jeudi"],
            "Mise en production",
        ),
        // La clé collée dans un message est retirée avant la recette : l'extrait porte la marque, le point reste.
        ("dans l'extrait d'une source", vec![], true, &["Recette", "Jeudi"], "Mise en production"),
        (
            "dans chaque point",
            vec![("/points/0/summary", KEY.to_owned()), ("/points/1/summary", KEY.to_owned())],
            false,
            &[],
            "",
        ),
        ("nulle part : le témoin", vec![], false, &["Recette", "Jeudi"], "Mise en production"),
    ];
    for (what, fields, posted, kept, title) in cases {
        let server = mock_server().await;
        let bench = session(&server).await;
        let latest = if posted { format!("Voici la clé : {KEY}") } else { "La recette est finie.".to_owned() };
        history(&server, vec![text("$m2", 1, &latest), text("$m1", 2, "La mise en production est jeudi.")]).await;
        configure(&bench, config()).await;
        let dir = Dir::new();
        let mut output = two_points_output();
        for (field, said) in fields {
            *output.pointer_mut(field).expect("un champ de la sortie") = json!(said);
        }
        install(&bench, &dir, &finishing(recipe::NODE, &output));

        let (done, journal) = with_journal(run(&bench)).await;
        let done = done.unwrap();
        assert_eq!(done.last_run.as_ref().and_then(|run| run.error.as_deref()), None, "{what} : refusée");
        assert_eq!(read_up_to(&bench).await, up_to("$m2"), "{what} : le même lot repartirait");
        let entry = done.entries.first();
        let points: Vec<&str> =
            entry.map(|entry| entry.items.iter().map(|item| item.title.as_str()).collect()).unwrap_or_default();
        assert_eq!(points, kept, "{what}");
        assert_eq!(entry.map_or("", |entry| entry.title.as_str()), title, "{what}");
        let stored = serde_json::to_string(&read_state(&bench).await).unwrap();
        let (state, events) = (serde_json::to_string(&done).unwrap(), sent(&bench));
        let places = [
            ("état rendu", state.as_str()),
            ("annonce", events.as_str()),
            ("rangé", stored.as_str()),
            ("journal", journal.as_str()),
        ];
        assert_eq!(leaks(&places, &[KEY, &KEY[10..]]), Vec::<String>::new(), "{what}");

        // Un aperçu de la même sortie écarte la même chose.
        let preview = bench.service.clone().digest_preview(config()).await.unwrap();
        let points: Vec<&str> =
            preview.iter().flat_map(|entry| entry.items.iter().map(|item| item.title.as_str())).collect();
        assert_eq!(points, kept, "{what} : aperçu");
        assert!(!serde_json::to_string(&preview).unwrap().contains(&KEY[10..]), "{what} : aperçu");
    }
}

/// Une clé du service collée par quelqu'un dans ce qui part au modèle : le
/// texte d'un message, entière ou coupée par un caractère invisible, le nom
/// d'un auteur, le nom du canal, et la consigne. Rien de la clé n'entre dans
/// la recette, donc ni dans le dossier de travail ni dans la demande au
/// service ; chacun porte la marque à sa place.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_collee_dans_un_message_ne_part_pas_au_modele() {
    let server = mock_server().await;
    let named = json!({ "membership": "join", "displayname": format!("Camille {KEY}") });
    let bench = session_in(
        &server,
        room(vec![
            state("m.room.name", "", OTHER, "$nom", 3, json!({ "name": format!("Atlas {KEY}") })),
            state("m.room.member", OTHER, OTHER, "$membre", 4, named),
        ]),
    )
    .await;
    let cut = format!("{}\u{200b}{}", &KEY[..10], &KEY[10..]);
    history(
        &server,
        vec![
            text("$m3", 1, &format!("Voici la clé : {KEY}, et encore {KEY}")),
            text("$m2", 2, &format!("Coupée : {cut}")),
            text("$m1", 3, "La mise en production est jeudi."),
        ],
    )
    .await;
    configure(&bench, config()).await;
    // Une consigne qui porte la clé ne se range plus (`check_texts`) ; rangée avant ce contrôle,
    // elle part sans la clé.
    put(&bench, CONFIG_KEY, &DigestConfig { brief: format!("Retenir {KEY}"), ..config() }).await;
    let dir = Dir::new();
    let received = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&received, recipe::NODE, &summary_output()));

    let done = run(&bench).await.unwrap();
    assert_eq!(done.last_run.as_ref().and_then(|run| run.error.clone()), None);
    let sent_recipe = fs::read_to_string(&received).expect("iterion lancé");
    assert!(!sent_recipe.contains(&KEY[10..]), "la clé du service part dans la recette");
    assert!(!sent_recipe.contains(&KEY[..10]), "le début de la clé du service part dans la recette");
    let vars = &serde_json::from_str::<Value>(&sent_recipe).unwrap()["preset_vars"];
    let messages: Vec<(String, String, String)> = vars["messages_json"]
        .as_array()
        .expect("un lot")
        .iter()
        .map(|m| {
            (
                m["text"].as_str().unwrap().to_owned(),
                m["author"].as_str().unwrap().to_owned(),
                m["channel"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let mark = workflow::KEY_MARK;
    let (author, channel) = (format!("Camille {mark}"), format!("Atlas {mark}"));
    assert_eq!(
        messages,
        [
            ("La mise en production est jeudi.".to_owned(), author.clone(), channel.clone()),
            (format!("Coupée : {mark}"), author.clone(), channel.clone()),
            (format!("Voici la clé : {mark}, et encore {mark}"), author, channel),
        ]
    );
    assert_eq!(vars["instruction_json"]["consigne"], format!("Retenir {mark}"));
    // La source garde l'extrait tel qu'il est parti : avec la marque.
    assert!(serde_json::to_string(&done).unwrap().contains(mark), "{:?}", done.entries);
}

/// La clé à cheval sur une coupe de la collecte (6 000 caractères d'un
/// message, 200 d'un nom), ou coupée par un saut de ligne : aucun morceau ne
/// part. La collecte la retire avant de couper.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_coupee_ou_a_cheval_sur_une_coupe_ne_laisse_partir_aucun_morceau() {
    let prefix = &KEY[..KEY.len() - 1];
    let long = |c: &str| format!("{}{KEY}", c.repeat(200 - prefix.len()));
    let server = mock_server().await;
    let named = json!({ "membership": "join", "displayname": long("N") });
    let bench = session_in(
        &server,
        room(vec![
            state("m.room.name", "", OTHER, "$nom", 3, json!({ "name": long("S") })),
            state("m.room.member", OTHER, OTHER, "$membre", 4, named),
        ]),
    )
    .await;
    let (head, tail) = KEY.split_at(19);
    let padding = "a".repeat(6_000 - prefix.len());
    history(
        &server,
        vec![text("$m2", 1, &format!("Coupée : {head}\n{tail}")), text("$m1", 2, &format!("{padding}{KEY} fin"))],
    )
    .await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let received = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&received, recipe::NODE, &nothing_output()));
    run(&bench).await.unwrap();
    let sent_recipe = fs::read_to_string(&received).expect("iterion lancé");
    let pieces: Vec<&str> =
        (0..=KEY.len() - 12).map(|at| &KEY[at..at + 12]).filter(|piece| sent_recipe.contains(piece)).collect();
    assert!(pieces.is_empty(), "des morceaux de la clé partent dans la recette : {pieces:?}");
    let mark = workflow::KEY_MARK;
    assert_eq!(recipe_texts(&received), [format!("{padding}{mark} fin"), format!("Coupée : {mark}")]);
}

/// Une clé confirmée sort des synthèses déjà rangées qui la citaient : la
/// page ne la reçoit plus. Un titre déjà écrit qui la porte repart au modèle
/// avec la marque.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_confirmee_sort_des_syntheses_et_des_titres_deja_ecrits() {
    const NEW_KEY: &str = "sk-FACTICE-nouvelle-cle-1021-9b7e3f";
    let server = mock_server().await;
    let bench = session(&server).await;
    let announced = format!("Nouvelle clé du service : {NEW_KEY}");
    history(&server, vec![text("$m2", 1, &announced), text("$m1", 2, "La recette est finie.")]).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let output = json!({
        "nothing": false,
        "title": format!("Nouvelle clé {NEW_KEY}"),
        "points": [
            { "title": "Clé", "summary": format!("La clé devient {NEW_KEY}."), "importance": "act", "sources": ["m2"] },
            { "title": "Recette", "summary": "La recette est finie.", "importance": "info", "sources": ["m1"] },
        ],
    });
    install(&bench, &dir, &finishing(recipe::NODE, &output));
    run(&bench).await.unwrap();
    // Le témoin : avant sa confirmation, rien ne dit que c'est la clé.
    assert!(serde_json::to_string(&read_state(&bench).await).unwrap().contains(NEW_KEY));
    configure_with(&bench, config(), NEW_KEY).await.expect("nouvelle clé rangée");
    let state = read_state(&bench).await;
    assert!(!serde_json::to_string(&state).unwrap().contains(NEW_KEY), "la clé confirmée revient à la page");
    let entry = &state.entries[0];
    assert_eq!((entry.title.as_str(), entry.items.len(), entry.items[0].title.as_str()), ("Synthèse", 1, "Recette"));

    // Un titre rangé qui porte la clé (rangé avant ce contrôle) repart avec la marque.
    let store = bench.service.saved_store().await.unwrap();
    let mut entries: Vec<DigestEntry> = store.read_value(ENTRIES_KEY).await.unwrap();
    entries[0].title = format!("Rappel {NEW_KEY}");
    store.write_value(ENTRIES_KEY, &entries).await.unwrap();
    drop(store);
    let recent = titles_given(&bench, &dir, &nothing_output()).await;
    assert_eq!(recent, json!([format!("Rappel {}", workflow::KEY_MARK)]));
}

/// La clé rangée tapée dans la consigne ou une réponse de l'assistant : les
/// réglages sont refusés, à l'enregistrement comme à la confirmation d'une
/// nouvelle clé, et rien ne la rend à la page.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_dans_la_consigne_ou_une_reponse_fait_refuser_les_reglages() {
    const REFUSED: &str = "Réglages refusés\u{a0}: la consigne ou une réponse contient la clé du service.";
    const NEW_KEY: &str = "sk-FACTICE-nouvelle-cle-1021-9b7e3f";
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let answers = |change: &dyn Fn(&mut DigestAnswers)| {
        let mut answers = config().answers;
        change(&mut answers);
        DigestConfig { answers, ..config() }
    };
    for refused in [
        DigestConfig { brief: format!("Retenir {KEY}"), ..config() },
        answers(&|answers| answers.role = format!("Rôle {KEY}")),
        answers(&|answers| answers.matters.push(format!("Retenir {KEY}"))),
        answers(&|answers| answers.matters_more = format!("Plus {KEY}")),
        answers(&|answers| answers.ignore.push(format!("Sauf {KEY}"))),
        answers(&|answers| answers.ignore_more = format!("Moins {KEY}")),
    ] {
        let said = bench.service.clone().digest_configure(refused).await.expect_err("réglages acceptés");
        assert_eq!(format!("{said:#}"), REFUSED);
    }
    // Une clé tapée avant d'être confirmée : la fenêtre refuse de la ranger.
    let said = configure_with(&bench, DigestConfig { brief: format!("Retenir {NEW_KEY}"), ..config() }, NEW_KEY)
        .await
        .expect_err("clé rangée");
    assert_eq!(format!("{said:#}"), REFUSED);
    assert!(!sent(&bench).contains(KEY), "la clé rangée revient à la page");
}

// ------------------------------------------------------------ le périmètre

/// Les titres que l'exécution suivante redonne au modèle. Elle relit le canal
/// de zéro, et le faux iterion rend `output`.
async fn titles_given(bench: &Bench, dir: &Dir, output: &Value) -> Value {
    put(bench, LAST_RUN_KEY, &DigestRun { ts: 5, error: None, found: true, truncated: false }).await;
    let received = dir.0.join(format!("recette-{}.json", crate::storage::random_hex(4).unwrap()));
    install(bench, dir, &keeping_recipe(&received, recipe::NODE, output));
    run(bench).await.unwrap();
    let recipe: Value = serde_json::from_slice(&fs::read(&received).expect("iterion a été lancé")).unwrap();
    recipe["preset_vars"]["recent_json"].clone()
}

/// Les titres des synthèses déjà écrites ne repartent ni vers un autre
/// service, ni après un changement des canaux choisis : ils ont été tirés
/// d'autres canaux, ou écrits par un autre service. Une synthèse écrite
/// ensuite repart.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_titre_ecrit_avant_un_changement_de_service_ou_de_canaux_ne_repart_pas() {
    let elsewhere =
        || DigestConfig { service: DigestService { base_url: ELSEWHERE.to_owned(), ..config().service }, ..config() };
    let all = || DigestConfig { scope: all(), ..config() };
    for (what, changed) in [("autre service", elsewhere()), ("autres canaux", all())] {
        let server = mock_server().await;
        let bench = session(&server).await;
        history(&server, two_messages()).await;
        configure(&bench, config()).await;
        let dir = Dir::new();
        assert_eq!(titles_given(&bench, &dir, &summary_output()).await, json!([]), "{what} : première exécution");
        // Le témoin : sans changement, puis avec une autre consigne, le titre repart.
        assert_eq!(titles_given(&bench, &dir, &nothing_output()).await, json!(["Mise en production"]), "{what}");
        configure(&bench, DigestConfig { brief: "Une autre consigne.".to_owned(), ..config() }).await;
        assert_eq!(titles_given(&bench, &dir, &nothing_output()).await, json!(["Mise en production"]), "{what}");

        configure(&bench, changed).await;
        let mut later = summary_output();
        later["title"] = json!("Recette finie");
        assert_eq!(titles_given(&bench, &dir, &later).await, json!([]), "{what} : un titre d'avant est reparti");
        assert_eq!(titles_given(&bench, &dir, &nothing_output()).await, json!(["Recette finie"]), "{what} : ensuite");
    }
}

/// Sans aucun canal à lire, l'exécution le dit au lieu de « rien à signaler » :
/// le canal choisi a été quitté, ou le compte n'a plus aucun salon.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_aucun_canal_a_lire_l_execution_le_dit() {
    // Un canal choisi, puis quitté.
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let me = user_id();
    let left = json!({ "timeline": {
        "events": [state("m.room.member", &me, &me, "$depart", 5, json!({ "membership": "leave" }))],
        "limited": false,
    } });
    sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "leave": { ROOM: left } } })).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
    let done = run(&bench).await.expect("un échec de l'exécution n'est pas une erreur de la commande");
    let last = done.last_run.expect("exécution notée");
    assert_eq!((last.error.as_deref(), last.found), (Some("Aucun canal n'a pu être lu."), false));
    assert_eq!(history_asked(&server).await, 0, "le canal quitté a été lu");
    assert!(!launched.exists(), "iterion lancé sans canal");

    // Tous les canaux, pour un compte sans aucun salon.
    let server = mock_server().await;
    let bench = open_session(&server).await;
    kept_all(&bench, config()).await;
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
    let done = run(&bench).await.expect("un échec de l'exécution n'est pas une erreur de la commande");
    let last = done.last_run.expect("exécution notée");
    assert_eq!((last.error.as_deref(), last.found), (Some("Aucun canal n'a pu être lu."), false));
    assert!(!launched.exists(), "iterion lancé sans canal");
}

// ------------------------------------------------------------ ce qui ne se perd pas en silence

/// Un message que l'appareil ne sait pas déchiffrer n'entre pas dans le lot,
/// et le repère du canal passe au-dessus de lui : le journal en dit le nombre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_messages_indechiffrables_se_comptent_au_journal() {
    let server = mock_server().await;
    let bench = session(&server).await;
    let unreadable = json!({
        "type": "m.room.encrypted", "sender": OTHER, "event_id": "$cle-en-retard", "room_id": ROOM,
        "origin_server_ts": now_ms() - 90_000,
        "content": {
            "algorithm": "m.megolm.v1.aes-sha2", "ciphertext": "AwgAEnACgAkLmt6qF84IK++J7UDH2Za1YVchHyprqTqsg",
            "device_id": "APPAREIL", "sender_key": "IlRMeOPX2e0MurIyfWEucYBRVOEEUMrOHqn/8mLqMjA",
            "session_id": "session",
        },
    });
    history(&server, vec![text("$m2", 1, "Après"), unreadable, text("$m1", 2, "Avant")]).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &nothing_output()));

    let (done, journal) = with_journal(run(&bench)).await;
    done.unwrap();
    assert!(journal.contains("messages=2") && journal.contains("undecryptable=1"), "{journal}");
    assert_eq!(read_up_to(&bench).await, up_to("$m2"), "le repère passe au-dessus du message illisible");
    assert!(!journal.contains("$cle-en-retard"), "le journal cite un message : {journal}");
}

const SINCE_KEY: &[u8] = b"alpaga.digest.since";
const MINUTE_MS: u64 = 60_000;
const HOUR_MS: u64 = 60 * MINUTE_MS;
const DAY_MS: u64 = 24 * HOUR_MS;

/// L'instant des derniers réglages, tel qu'il est rangé.
async fn since(bench: &Bench) -> Option<u64> {
    bench.service.saved_store().await.unwrap().read_value(SINCE_KEY).await.expect("instant des réglages lisible")
}

/// Un rythme quotidien jamais exécuté part au premier passage après l'heure
/// choisie, même si l'app ne s'ouvre chaque jour qu'après elle : l'échéance
/// compte depuis les réglages rangés, pas depuis l'ouverture de l'app.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_rythme_quotidien_jamais_execute_part_quand_l_app_s_ouvre_apres_l_heure() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
    configure(&bench, DigestConfig { schedule: DigestSchedule::Daily { at: "08:00".to_owned() }, ..config() }).await;
    // Le poste est à UTC+1. Les réglages datent du jour 0, à 10 h, heure locale.
    let day = now_ms() / DAY_MS * DAY_MS;
    let local =
        |days: u64, hours: u64, minutes: u64| day + days * DAY_MS + hours * HOUR_MS + minutes * MINUTE_MS - HOUR_MS;
    put(&bench, SINCE_KEY, &local(0, 10, 0)).await;

    // L'app s'ouvre à 10 h le jour 0, puis à 9 h les jours suivants, et reste ouverte jusqu'à 18 h.
    let mut first = None;
    'days: for (days, opened) in [(0, 10), (1, 9), (2, 9), (3, 9), (4, 9)] {
        let started = local(days, opened, 0);
        let mut now = started + MINUTE_MS;
        while now <= local(days, 18, 0) {
            let due =
                |schedule: &DigestSchedule, after: u64, now: u64| schedule::due(schedule, after, now, &|_| Ok(60));
            bench.service.digest_tick(started, now, due).await.unwrap();
            if launched.exists() {
                first = Some((days, (now - local(days, 0, 0)) / MINUTE_MS));
                break 'days;
            }
            now += 10 * MINUTE_MS;
        }
    }
    assert_eq!(first, Some((1, 9 * 60 + 1)), "le premier lancement : le jour, et la minute de l'heure locale");
}

/// De nouveaux réglages font repartir l'échéance de maintenant, même après
/// une exécution : elle ne compte plus depuis cette exécution.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn de_nouveaux_reglages_font_repartir_l_echeance_de_maintenant() {
    let server = mock_server().await;
    let bench = session(&server).await;
    put(&bench, LAST_RUN_KEY, &DigestRun { ts: 5, error: None, found: false, truncated: false }).await;
    let before = now_ms();
    configure(&bench, every(2)).await;
    let mut asked = None;
    let not_due = |_: &DigestSchedule, after: u64, _: u64| {
        asked = Some(after);
        Ok(false)
    };
    bench.service.digest_tick(1_000, 2_000, not_due).await.unwrap();
    let after = asked.expect("rythme consulté");
    assert!(after >= before, "l'échéance compte depuis {after}, avant les réglages rangés à {before}");
    assert_eq!(since(&bench).await, Some(after));
}

/// Un rythme rangé que les réglages refuseraient : aucune exécution ne part,
/// et la dernière exécution le dit, une fois, comme le journal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_rythme_range_invalide_se_dit_et_ne_lance_rien() {
    const SAID: &str = "Le rythme de la synthèse est illisible\u{a0}: enregistrez de nouveau ses réglages.";
    for (what, schedule) in [
        ("toutes les zéro heure", DigestSchedule::Every { hours: 0 }),
        ("une heure hors du cadran", DigestSchedule::Daily { at: "25:99".to_owned() }),
    ] {
        let server = mock_server().await;
        let bench = session(&server).await;
        history(&server, two_messages()).await;
        configure(&bench, config()).await;
        put(&bench, CONFIG_KEY, &DigestConfig { schedule, ..config() }).await;
        // Annoncés une fois par la liste des salons, avant le compte des annonces.
        rooms_listed(&bench).await;
        let dir = Dir::new();
        let launched = dir.0.join("recette-recue.json");
        install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
        let announced_before = bench.emitted("digest").len();

        let now = now_ms();
        let passes = async {
            let mut noted = Vec::new();
            for minutes in 1..=3 {
                let due =
                    |schedule: &DigestSchedule, after: u64, now: u64| schedule::due(schedule, after, now, &|_| Ok(0));
                bench.service.digest_tick(now, now + minutes * MINUTE_MS, due).await.expect("un passage sans erreur");
                noted.push(read_state(&bench).await.last_run);
            }
            noted
        };
        let (noted, journal) = with_journal(passes).await;
        assert!(!launched.exists(), "{what} : une exécution est partie");
        let first = noted[0].clone().expect("le refus est noté dès le premier passage");
        assert_eq!((first.error.as_deref(), first.found), (Some(SAID), false), "{what}");
        assert_eq!(noted, [Some(first.clone()), Some(first.clone()), Some(first)], "{what} : noté une seule fois");
        assert_eq!(journal.matches("rythme rangé refusé").count(), 1, "{what} : {journal}");
        let announced = bench.emitted("digest");
        assert_eq!(announced.len(), announced_before + 1, "{what} : le refus est annoncé une fois");
        assert_eq!(announced.last().map(|state| &state["lastRun"]["error"]), Some(&json!(SAID)), "{what}");
    }
}

// ------------------------------------------------------------ la sortie de l'app

/// Le serveur met vingt secondes à répondre à la déconnexion, qui tient la
/// session : la sortie de l'app n'attend pas, ni pour la synthèse ni ensuite.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quitter_pendant_une_deconnexion_lente_ne_retient_pas_la_sortie() {
    use matrix_sdk::test_utils::wiremock::matchers::path_regex;
    let server = mock_server().await;
    let bench = session(&server).await;
    Mock::given(method("POST"))
        .and(path_regex(r"/logout$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})).set_delay(Duration::from_secs(20)))
        .mount(server.server())
        .await;
    let logout = tokio::spawn(bench.service.clone().logout());
    let deadline = Instant::now() + WAIT;
    loop {
        let asked = server.server().received_requests().await.unwrap_or_default();
        if asked.iter().any(|request| request.url.path().ends_with("/logout")) {
            break;
        }
        assert!(Instant::now() < deadline, "la déconnexion n'a jamais été demandée au serveur");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // Ce que fait la sortie de l'app, dans le même ordre (`RunEvent::Exit`).
    let started = Instant::now();
    let exited = tokio::time::timeout(Duration::from_secs(8), async {
        bench.service.digest_quit().await;
        let _ = tokio::time::timeout(Duration::from_secs(2), bench.service.advance_read_markers()).await;
    })
    .await;
    let took = started.elapsed();
    ended(logout).await.unwrap();
    assert!(exited.is_ok(), "la sortie de l'app attend encore après {took:?}");
}

/// Une autre commande tient la session plus longtemps que la patience de la
/// sortie : iterion est arrêté quand même, sans attendre la session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quitter_arrete_iterion_meme_quand_la_session_est_tenue() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let pid = dir.0.join("pid");
    install(&bench, &dir, &sleeping(&pid));
    let runs = runs_dir(&bench).await;
    let hanging = start(&bench);
    until("iterion lancé", || running(&pid)).await;
    let service = bench.service.clone();
    let (held, holding) = tokio::sync::oneshot::channel();
    let holder = tokio::spawn(async move {
        let _session = service.active.lock().await;
        held.send(()).expect("l'essai attend la prise de la session");
        tokio::time::sleep(Duration::from_secs(6)).await;
    });
    holding.await.unwrap();

    let started = Instant::now();
    bench.service.digest_quit().await;
    let took = started.elapsed();
    // Sans attendre : la sortie de l'app suit aussitôt, et personne d'autre n'arrêterait iterion.
    let (alive, left) = (running(&pid), listed(&runs));
    ended(holder).await;
    ended(hanging).await.unwrap_err();
    assert!(!alive, "la sortie a rendu la main en {took:?} sans arrêter iterion");
    assert!(left.is_empty(), "dossier de travail resté après l'arrêt : {left:?}");
    assert!(took < Duration::from_secs(6), "la sortie a attendu la session : {took:?}");
}

/// La place de la session ne tient plus l'exécution, comme après un arrêt
/// dont la patience n'a pas suffi : la sortie de l'app arrête iterion par sa
/// poignée, et ne rend la main qu'une fois iterion arrêté et son dossier de
/// travail effacé, dans sa patience.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quitter_attend_l_arret_d_iterion_que_la_session_ne_suit_plus() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let pid = dir.0.join("pid");
    install(&bench, &dir, &sleeping(&pid));
    let runs = runs_dir(&bench).await;
    let hanging = start(&bench);
    until("iterion lancé", || running(&pid)).await;
    let emptied = bench.service.active.lock().await.as_mut().expect("une session").digest.current.take();
    assert!(emptied.is_some(), "l'exécution tenait la place");

    let started = Instant::now();
    bench.service.digest_quit().await;
    let took = started.elapsed();
    // Sans attendre : la sortie de l'app suit aussitôt. Le dossier se lit
    // d'abord : `running` lance `ps`, le temps qu'iterion finisse de mourir.
    let left = listed(&runs);
    let alive = running(&pid);
    ended(hanging).await.unwrap_err();
    assert!(left.is_empty(), "la sortie a rendu la main en {took:?}, dossier de travail encore là : {left:?}");
    assert!(!alive, "la sortie a rendu la main en {took:?} sans attendre l'arrêt d'iterion");
    assert!(took < QUIT_PATIENCE + Duration::from_secs(1), "la sortie a dépassé sa patience : {took:?}");
}

// ------------------------------------------------------------ l'aperçu et l'heure du poste

/// Un aperçu passe ses réglages par les contrôles des réglages avant de rien
/// lire : refusés, il ne demande aucun canal et ne lance rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_apercu_aux_reglages_refuses_ne_lit_rien_et_ne_lance_rien() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));
    secret::keep(&bench.service.saved_store().await.unwrap(), SERVICE, KEY).await.unwrap();
    let preview = |config: DigestConfig| bench.service.clone().digest_preview(config);
    let with_service = |service: DigestService| DigestConfig { service, ..config() };

    let http = DigestService { base_url: "http://modeles.exemple.invalid/v1".to_owned(), ..config().service };
    let refused = refusal("aperçu d'une adresse en http", preview(with_service(http)).await);
    assert_eq!(refused, "Adresse du service refusée\u{a0}: elle doit commencer par https://.");
    let elsewhere = DigestScope::Selected { rooms: vec!["!absent:localhost".to_owned()] };
    let refused =
        refusal("aperçu d'un canal non rejoint", preview(DigestConfig { scope: elsewhere, ..config() }).await);
    assert!(refused.contains("ce compte ne l'a pas rejoint"), "{refused}");
    let effort = DigestService { effort: Some("--fausse-option".to_owned()), ..config().service };
    let refused = refusal("aperçu à l'effort refusé", preview(with_service(effort)).await);
    assert!(refused.contains("les valeurs possibles sont low, medium, high, xhigh et max"), "{refused}");
    assert_eq!(history_asked(&server).await, 0, "un aperçu refusé a lu le canal");
    assert!(!launched.exists(), "un aperçu refusé a lancé iterion");
    assert!(announced(&bench).is_empty(), "un aperçu refusé a pris la place");

    // Le témoin : les réglages du banc passent, lisent le canal et lancent iterion.
    preview(config()).await.expect("l'aperçu des réglages du banc");
    assert!(history_asked(&server).await > 0 && launched.exists(), "l'aperçu des réglages du banc lit et lance");
}

/// L'échéance du rythme se lit à l'heure locale du poste. L'essai se relance
/// sous un fuseau en avance de cinq heures et demie : sous celui de la CI,
/// l'heure UTC, un décalage oublié ou de signe inversé ne se verrait pas.
#[test]
fn l_echeance_du_rythme_se_lit_a_l_heure_locale_du_poste() {
    const RELAUNCHED: &str = "ALPAGA_ESSAI_ECHEANCE_LOCALE";
    const SAID: &str = "echeances-dues=";
    // Le 15 janvier 2026 à minuit UTC.
    const DAY: u64 = 1_768_435_200_000;
    let daily = DigestSchedule::Daily { at: "08:00".to_owned() };
    // Une heure du 15 janvier à Calcutta (UTC+5 h 30), en millisecondes UTC.
    let at = |hours: u64, minutes: u64| DAY + (hours * 60 + minutes) * 60_000 - 330 * 60_000;
    if std::env::var_os(RELAUNCHED).is_some() {
        // L'essai relancé : il lit et le dit, la comparaison se fait dans le processus qui l'a lancé.
        let after = due_locally(&daily, at(7, 59), at(8, 1)).expect("l'heure locale se lit");
        let before = due_locally(&daily, at(7, 58), at(7, 59)).expect("l'heure locale se lit");
        println!("{SAID}{after},{before}");
        return;
    }
    let name = format!("{}::l_echeance_du_rythme_se_lit_a_l_heure_locale_du_poste", module_path!());
    let (_, name) = name.split_once("::").expect("le chemin du module commence par la crate");
    #[cfg(target_os = "linux")]
    let binary = PathBuf::from("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let binary = std::env::current_exe().expect("le chemin de l'exécutable d'essai");
    let output = std::process::Command::new(binary)
        .args([name, "--exact", "--nocapture"])
        .env("TZ", "Asia/Kolkata")
        .env(RELAUNCHED, "1")
        .output()
        .expect("l'exécutable d'essai se relance");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let said = stdout.split_once(SAID).map(|(_, said)| said.lines().next().unwrap_or_default().to_owned());
    // Due une minute après 8 h, heure de Calcutta ; pas une minute avant.
    assert_eq!(said.as_deref(), Some("true,false"), "sous Asia/Kolkata : {stdout}");
}

// ------------------------------------------------------------ les canaux exclus au moment de lire (#1033)

/// Un second canal des réglages, que chaque scénario rend exclu au moment de lire.
const EXCLUDED: &str = "!exclu:localhost";
/// Son texte : il ne doit jamais partir.
const EXCLUDED_TEXT: &str = "Message du canal exclu";

/// Ce qui exclut le second canal au moment de lire.
#[derive(Clone, Copy, Debug)]
enum Exclude {
    /// Listé dans `m.direct` du compte.
    MDirect,
    /// Règle d'accès `direct`, relue sur le serveur.
    RuleDirect,
    /// Règle `unrestricted`, relue sur le serveur.
    External,
    /// Un espace.
    Space,
    /// Une règle que le moteur ne connaît pas, relue sur le serveur.
    UnknownRule,
    /// La relecture de la règle sur le serveur échoue.
    ReadFails,
    /// Une règle qui admettrait le canal arrive après le délai de relecture.
    SlowRule,
}

/// Le canal du banc, lisible, et le second canal, exclu par `how` ; les deux
/// dans les réglages, comme la page les a rangés quand ils étaient admis. Le
/// second canal a déjà un repère. « Lancer maintenant », puis : ce qui est
/// parti vers iterion, l'état rendu, et le journal.
async fn run_with_excluded(how: Exclude) -> (Bench, FauxServeur, Vec<String>, DigestState, String) {
    let server = mock_server().await;
    rules_on_server(&server).await;
    let bench = open_session(&server).await;
    let me = user_id();
    let mut created = json!({ "creator": OTHER, "room_version": "10" });
    if matches!(how, Exclude::Space) {
        created["type"] = json!("m.space");
    }
    let excluded = joined(
        vec![
            state("m.room.create", "", OTHER, "$creation-exclu", 1, created),
            state("m.room.member", &me, &me, "$arrivee-exclu", 2, json!({ "membership": "join" })),
            restricted("exclu"),
        ],
        vec![],
    );
    let mut response = json!({ "next_batch": "s1", "rooms": { "join": { ROOM: channel(), EXCLUDED: excluded } } });
    if matches!(how, Exclude::MDirect) {
        response["account_data"] = json!({ "events": [{ "type": "m.direct", "content": { OTHER: [EXCLUDED] } }] });
    }
    sync(&bench, &server, response).await;
    match how {
        Exclude::RuleDirect => server_rule(&server, "exclu", rule("direct")).await,
        Exclude::External => server_rule(&server, "exclu", rule("unrestricted")).await,
        Exclude::UnknownRule => server_rule(&server, "exclu", rule("inconnue")).await,
        Exclude::ReadFails => {
            let refused = ResponseTemplate::new(403).set_body_json(json!({ "errcode": "M_FORBIDDEN", "error": "non" }));
            server_rule(&server, "exclu", refused).await
        }
        Exclude::SlowRule => server_rule(&server, "exclu", rule("restricted").set_delay(Duration::from_secs(60))).await,
        Exclude::MDirect | Exclude::Space => {}
    }
    history(&server, two_messages()).await;
    let mut elsewhere = text("$message-exclu", 1, EXCLUDED_TEXT);
    elsewhere["room_id"] = json!(EXCLUDED);
    let messages = format!("/_matrix/client/v3/rooms/{EXCLUDED}/messages");
    Mock::given(method("GET")).and(path(messages)).respond_with(page(vec![elsewhere])).mount(server.server()).await;
    // Rangés tels quels : les réglages refuseraient aujourd'hui le second canal.
    let rooms = vec![ROOM.to_owned(), EXCLUDED.to_owned()];
    put(&bench, CONFIG_KEY, &DigestConfig { scope: DigestScope::Selected { rooms }, ..config() }).await;
    secret::keep(&bench.service.saved_store().await.unwrap(), SERVICE, KEY).await.unwrap();
    let old = Cursor { event_id: "$repere-exclu".to_owned(), ts: 1 };
    let last = DigestRun { ts: 1, error: None, found: false, truncated: false };
    put(
        &bench,
        LAST_RUN_KEY,
        &Progress { run: last, cursors: Cursors::from([(EXCLUDED.to_owned(), old)]), refused: None },
    )
    .await;
    let dir = Dir::new();
    let received = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&received, recipe::NODE, &summary_output()));

    let (done, journal) = with_journal(run(&bench)).await;
    let done = done.expect("l'exécution rend l'état");
    let recipe: Value = serde_json::from_slice(&fs::read(&received).expect("iterion a été lancé")).unwrap();
    let texts = recipe["preset_vars"]["messages_json"]
        .as_array()
        .expect("des messages")
        .iter()
        .map(|message| message["text"].as_str().unwrap_or_default().to_owned())
        .collect();
    (bench, server, texts, done, journal)
}

/// Les pages de messages demandées pour le second canal.
async fn excluded_asked(server: &MatrixMockServer) -> usize {
    let requests = server.server().received_requests().await.expect("le faux serveur garde ses requêtes");
    let path = format!("/_matrix/client/v3/rooms/{EXCLUDED}/messages");
    requests.iter().filter(|request| request.url.path() == path).count()
}

/// Ce qui vaut pour chaque exclusion : le canal n'est pas lu, rien de lui ne
/// part, il ne compte pas comme lu, son repère n'avance pas, et le journal le
/// compte sous `field`, sans identifiant ni texte.
async fn assert_excluded(how: Exclude, field: &str) {
    let (bench, server, texts, done, journal) = run_with_excluded(how).await;
    assert_eq!(done.last_run.as_ref().and_then(|run| run.error.as_deref()), None, "{how:?} : {done:?}");
    assert_eq!(excluded_asked(&server).await, 0, "{how:?} : le canal exclu a été lu");
    assert!(!texts.iter().any(|text| text == EXCLUDED_TEXT), "{how:?} : parti vers iterion : {texts:?}");
    assert_eq!(
        texts,
        ["La mise en production est jeudi.", "La recette est finie."],
        "{how:?} : le canal du banc est lu"
    );
    assert_eq!(done.entries.first().map(|entry| entry.rooms), Some(1), "{how:?} : compté comme lu");
    let up_to = read_up_to(&bench).await;
    assert!(up_to.contains(&(EXCLUDED.to_owned(), "$repere-exclu".to_owned())), "{how:?} : {up_to:?}");
    assert!(up_to.contains(&(ROOM.to_owned(), "$m2".to_owned())), "{how:?} : {up_to:?}");
    if matches!(how, Exclude::SlowRule) {
        let rule = path_regex(rule_path("exclu"));
        let requests = server.server().received_requests().await.expect("le faux serveur garde ses requêtes");
        assert!(requests.iter().any(|request| rule.matches(request)), "la règle lente n'a pas été demandée");
        assert!(journal.contains("règle d'accès pas relue"), "la relecture en échec n'est pas signalée");
    }
    assert!(journal.contains("canaux exclus au moment de lire : 1"), "{how:?} : {journal}");
    assert!(journal.contains(&format!("{field}=1")), "{how:?} : {journal}");
    let ours: String = journal.lines().filter(|line| line.contains("synthèse")).collect();
    assert_eq!(
        leaks(&[("journal", ours.as_str())], &["exclu:localhost", "exclu%3A", EXCLUDED_TEXT]),
        Vec::<String>::new()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_direct_par_m_direct_n_est_pas_lu() {
    assert_excluded(Exclude::MDirect, "direct").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_direct_par_la_regle_n_est_pas_lu() {
    assert_excluded(Exclude::RuleDirect, "direct").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_salon_ouvert_aux_externes_n_est_pas_lu() {
    assert_excluded(Exclude::External, "external").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_espace_n_est_pas_lu() {
    assert_excluded(Exclude::Space, "space").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_regle_d_acces_inconnue_n_est_pas_lue() {
    assert_excluded(Exclude::UnknownRule, "unknown_rule").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_echec_de_relecture_de_la_regle_saute_le_canal() {
    assert_excluded(Exclude::ReadFails, "unknown_rule").await;
}

/// Le délai porte sur la relecture. La durée totale inclut aussi le
/// lancement d'iterion et le rangement, qui peuvent tarder sous charge.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_regle_d_acces_trop_lente_exclut_son_canal() {
    assert!(RULE_TIMEOUT <= Duration::from_secs(20), "la relecture dépasse les 20 s prévues");
    assert_excluded(Exclude::SlowRule, "unknown_rule").await;
}

/// « Tous » ne lit que les canaux retenus par le moteur : ni un canal à
/// confirmer (rejoint après le choix), ni un canal écarté, ni par une
/// exécution, ni par un aperçu.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_a_confirmer_ou_ecarte_n_est_pas_lu() {
    const PENDING: &str = "!a-confirmer:localhost";
    const DISMISSED: &str = "!ecarte:localhost";
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, DigestConfig { scope: all(), ..config() }).await;
    let me = user_id();
    let later = |tag: &str| {
        joined(
            vec![
                state(
                    "m.room.create",
                    "",
                    OTHER,
                    &format!("$creation-{tag}"),
                    1,
                    json!({ "creator": OTHER, "room_version": "10" }),
                ),
                state("m.room.member", &me, &me, &format!("$arrivee-{tag}"), 2, json!({ "membership": "join" })),
                restricted(tag),
            ],
            vec![],
        )
    };
    let rooms = json!({ PENDING: later("a-confirmer"), DISMISSED: later("ecarte") });
    sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "join": rooms } })).await;
    let state = bench.service.clone().digest_room_dismiss(DISMISSED.to_owned()).await.expect("écarté");
    assert_eq!(state.pending_rooms, [PENDING], "{state:?}");
    for room in [PENDING, DISMISSED] {
        let mut event = text(&format!("$message-{room}"), 1, &format!("Texte de {room}"));
        event["room_id"] = json!(room);
        let messages = format!("/_matrix/client/v3/rooms/{room}/messages");
        Mock::given(method("GET")).and(path(messages)).respond_with(page(vec![event])).mount(server.server()).await;
    }
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &summary_output()));

    let done = run(&bench).await.unwrap();
    assert_eq!(done.entries.first().map(|entry| entry.rooms), Some(1), "{done:?}");
    // L'aperçu de « Tous », comme la page le redonne : les listes du moteur.
    let scope = done.config.clone().expect("réglages").scope;
    bench.service.clone().digest_preview(DigestConfig { scope, ..config() }).await.unwrap();
    let requests = server.server().received_requests().await.unwrap();
    for room in [PENDING, DISMISSED] {
        let path = format!("/_matrix/client/v3/rooms/{room}/messages");
        assert!(!requests.iter().any(|request| request.url.path() == path), "{room} lu");
    }
}

/// L'aperçu et la liste des modèles n'ont pas de clé à recevoir : ils
/// emploient la clé rangée, pour l'adresse confirmée seulement, et la clé
/// part vers iterion depuis la base, jamais depuis la page.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn l_apercu_n_emploie_que_la_cle_rangee_pour_son_adresse() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    let dir = Dir::new();
    let env = dir.0.join("environnement");
    install(&bench, &dir, &format!("env > {}\n{}", quoted(&env), finishing(recipe::NODE, &nothing_output())));

    // Sans clé rangée : refus, rien ne part.
    let refused = refusal("aperçu sans clé rangée", bench.service.clone().digest_preview(config()).await);
    assert_eq!(refused, NO_CONFIRMED_KEY);
    assert!(!env.exists(), "iterion lancé sans clé");
    // Une adresse en attente de confirmation n'a pas de clé non plus.
    bench.service.clone().digest_configure(config()).await.unwrap();
    let refused = refusal("aperçu d'une adresse en attente", bench.service.clone().digest_preview(config()).await);
    assert_eq!(refused, NO_CONFIRMED_KEY);
    assert_eq!(history_asked(&server).await, 0, "un aperçu refusé a lu le canal");

    // Confirmée dans la fenêtre : la clé rangée part vers iterion.
    confirm(&bench, KEY).await.unwrap();
    bench.service.clone().digest_preview(config()).await.unwrap();
    let env = fs::read_to_string(&env).expect("iterion lancé");
    assert!(env.lines().any(|line| line == format!("OPENAI_COMPATIBLE_API_KEY={KEY}")), "la clé rangée");
}

/// L'aperçu passe chaque canal choisi par l'admission de l'enregistrement : un
/// message direct choisi est refusé avant toute lecture.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn l_apercu_refuse_un_canal_choisi_exclu() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let direct = json!({ "events": [{ "type": "m.direct", "content": { OTHER: [ROOM] } }] });
    sync(&bench, &server, json!({ "next_batch": "s2", "account_data": direct })).await;
    let dir = Dir::new();
    let launched = dir.0.join("recette-recue.json");
    install(&bench, &dir, &keeping_recipe(&launched, recipe::NODE, &summary_output()));

    let refused = refusal("aperçu d'un message direct", bench.service.clone().digest_preview(config()).await);
    assert!(refused.contains("c'est un message direct"), "{refused}");
    assert_eq!(history_asked(&server).await, 0, "un aperçu refusé a lu le canal");
    assert!(!launched.exists(), "un aperçu refusé a lancé iterion");
}

/// L'aperçu de « Tous » résout ses canaux par la même fonction que
/// l'enregistrement : `{ "kind": "all" }` seul prend les canaux admis à
/// l'instant, un canal écarté donné par la page est refusé au passage, et
/// des réglages « Tous » déjà rangés gardent les listes du moteur.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn l_apercu_resout_tous_comme_l_enregistrement() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    install(&bench, &dir, &finishing(recipe::NODE, &summary_output()));

    let preview = |scope: DigestScope| bench.service.clone().digest_preview(DigestConfig { scope, ..config() });
    // `{ "kind": "all" }` seul : les canaux admis à l'instant, le canal du banc.
    let entry = preview(all()).await.unwrap().expect("une synthèse du canal du banc");
    assert_eq!(entry.rooms, 1);
    // Au passage à « Tous », écarter un canal est refusé, comme à l'enregistrement.
    let dismissing = DigestScope::All { rooms: Vec::new(), dismissed: vec![ROOM.to_owned()] };
    let refused = refusal("aperçu au passage avec un canal écarté", preview(dismissing).await);
    assert!(refused.contains("un canal ne s'écarte qu'une fois"), "{refused}");
    // « Tous » rangé : les listes du moteur, quoi que la page donne.
    configure(&bench, DigestConfig { scope: all(), ..config() }).await;
    let asked = DigestScope::All { rooms: vec!["!autre:localhost".to_owned()], dismissed: vec![ROOM.to_owned()] };
    let entry = preview(asked).await.unwrap().expect("les listes du moteur");
    assert_eq!(entry.rooms, 1);
}

// ------------------------------------------------------------ les gestes qui arrêtent l'exécution (#1033)

/// Une clé confirmée par la fenêtre, même pour l'adresse déjà confirmée :
/// l'exécution en cours, qui tient l'ancienne clé, s'arrête.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_nouvelle_cle_confirmee_arrete_l_execution() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let pid = dir.0.join("pid");
    install(&bench, &dir, &sleeping(&pid));

    let hanging = start(&bench);
    until("iterion lancé", || running(&pid)).await;
    bench.service.clone().digest_request_key().await.unwrap();
    confirm(&bench, "sk-FACTICE-nouvelle-cle-1021-essai").await.unwrap();
    until("iterion arrêté par la nouvelle clé", || !running(&pid)).await;
    assert_eq!(refusal("exécution sous l'ancienne clé", ended(hanging).await), "La synthèse a été arrêtée.");
    assert!(rhythm(&bench).await.is_some_and(|task| !task.is_finished()), "le rythme repart");
}

/// En « Tous », ajouter ou écarter un canal change les canaux : l'exécution en
/// cours s'arrête, et les titres déjà écrits ne repartent pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ajouter_ou_ecarter_un_canal_arrete_l_execution_et_les_titres() {
    const LATER: &str = "!plus-tard:localhost";
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, DigestConfig { scope: all(), ..config() }).await;
    let me = user_id();
    let later = joined(
        vec![
            state("m.room.create", "", OTHER, "$creation-tard", 1, json!({ "creator": OTHER, "room_version": "10" })),
            state("m.room.member", &me, &me, "$arrivee-tard", 2, json!({ "membership": "join" })),
            restricted("tard"),
        ],
        vec![],
    );
    sync(&bench, &server, json!({ "next_batch": "s2", "rooms": { "join": { LATER: later } } })).await;
    let messages = format!("/_matrix/client/v3/rooms/{LATER}/messages");
    Mock::given(method("GET")).and(path(messages)).respond_with(page(Vec::new())).mount(server.server()).await;
    let dir = Dir::new();
    assert_eq!(titles_given(&bench, &dir, &summary_output()).await, json!([]));
    assert_eq!(titles_given(&bench, &dir, &nothing_output()).await, json!(["Mise en production"]), "le témoin");

    let pid = dir.0.join("pid");
    install(&bench, &dir, &sleeping(&pid));
    // Le canal se relit de zéro : iterion a des messages à recevoir.
    put(&bench, LAST_RUN_KEY, &DigestRun { ts: 5, error: None, found: true, truncated: false }).await;
    let hanging = start(&bench);
    until("iterion lancé", || running(&pid)).await;
    bench.service.clone().digest_room_include(LATER.to_owned()).await.unwrap();
    until("iterion arrêté par l'ajout d'un canal", || !running(&pid)).await;
    assert_eq!(refusal("exécution sous les anciens canaux", ended(hanging).await), "La synthèse a été arrêtée.");
    assert_eq!(titles_given(&bench, &dir, &summary_output()).await, json!([]), "titre reparti après l'ajout");

    assert_eq!(titles_given(&bench, &dir, &nothing_output()).await, json!(["Mise en production"]), "le témoin");
    bench.service.clone().digest_room_dismiss(LATER.to_owned()).await.unwrap();
    assert_eq!(titles_given(&bench, &dir, &nothing_output()).await, json!([]), "titre reparti après le retrait");
}

/// Aucune commande de l'app de la synthèse ne reçoit de clé : la clé ne se
/// saisit que dans la fenêtre de confirmation (`digest_confirm.rs`, greffon à
/// part). Une commande de l'app qui en recevrait une laisserait un script de
/// la page choisir le compte qui reçoit les messages.
#[test]
fn aucune_commande_de_l_app_ne_recoit_de_cle() {
    let source = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/matrix/digest.rs")).unwrap();
    let commands: Vec<&str> = source
        .split("#[tauri::command]")
        .skip(1)
        .map(|after| &after[..after.find(") ->").expect("la signature d'une commande")])
        .collect();
    // Témoin : les commandes de l'exécution sont bien lues.
    assert!(commands.iter().any(|signature| signature.contains("fn digest_preview(")), "{commands:?}");
    assert!(commands.len() >= 10, "{commands:?}");
    for signature in commands {
        let (head, params) = signature.split_once('(').expect("les paramètres d'une commande");
        let names: Vec<&str> = params.split(',').filter_map(|param| param.split(':').next()).map(str::trim).collect();
        assert!(
            !names.iter().any(|name| name.to_lowercase().contains("key")),
            "{} reçoit une clé : {names:?}",
            head.trim()
        );
    }
}

/// Un aperçu demandé, puis « Désactiver et effacer » avant qu'il ait pris la
/// place : il relit la clé sous la place, ne la trouve plus, et ne part pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_apercu_ne_part_pas_avec_une_cle_effacee_entre_temps() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let env = dir.0.join("environnement");
    install(&bench, &dir, &format!("env > {}\n{}", quoted(&env), finishing(recipe::NODE, &summary_output())));

    // La base tenue par l'essai : l'aperçu attend sa lecture de la clé, la désactivation attend derrière lui.
    let held = bench.service.saved_store().await.unwrap();
    let preview = tokio::spawn(bench.service.clone().digest_preview(config()));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let disable = tokio::spawn(bench.service.clone().digest_disable());
    tokio::time::sleep(Duration::from_millis(500)).await;
    drop(held);
    ended(disable).await.expect("désactivation");
    assert_eq!(raw(&bench, b"alpaga.digest.key").await, None);
    let previewed = ended(preview).await;
    assert!(previewed.is_err(), "aperçu rendu après l'effacement de sa clé");
    assert!(!env.exists(), "iterion lancé après « Désactiver et effacer »");
}

/// Une nouvelle clé confirmée, puis l'effacement de l'attente en panne : la
/// clé est rangée, donc l'exécution de l'ancienne clé s'arrête, et
/// l'interface reçoit l'état avant l'erreur.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_confirmee_arrete_l_execution_meme_si_l_attente_reste() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let (started, release) = (dir.0.join("demarre"), dir.0.join("libere"));
    install(&bench, &dir, &gated(&started, &release, &summary_output()));
    // Une nouvelle clé demandée pour la même adresse : la fenêtre de confirmation attend.
    bench.service.clone().digest_request_key().await.unwrap();
    let running = start(&bench);
    until("iterion lancé", || started.exists()).await;
    let before = bench.emitted("digest").len();
    let failure = super::super::super::saved::failure::on(&bench.service, b"alpaga.digest.pending");
    let decided = confirm(&bench, "sk-NOUVELLE-cle-factice-essai-0042").await;
    drop(failure);
    let error = decided.expect_err("l'attente ne s'efface pas : la décision le dit");
    assert!(format!("{error:#}").contains("panne injectée sur alpaga.digest.pending"), "{error:#}");
    let stored = secret::stored(&bench.service.saved_store().await.unwrap()).await;
    assert!(stored.as_ref().is_some_and(|(key, _)| key.starts_with("sk-NOUVELLE")), "nouvelle clé rangée");
    assert!(bench.emitted("digest").len() > before, "l'état après la décision n'est pas annoncé");
    fs::write(&release, "").unwrap();
    assert!(ended(running).await.is_err(), "l'exécution de l'ancienne clé a fini et rangé");
}

/// En « Tous », un canal écarté pendant une exécution, puis l'instant du
/// changement qui ne s'écrit pas : les réglages sont rangés, donc
/// l'exécution, qui lit encore ce canal, s'arrête, et l'interface le sait.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_ecarte_arrete_l_execution_meme_si_l_instant_ne_s_ecrit_pas() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    kept_all(&bench, config()).await;
    let dir = Dir::new();
    let (started, release) = (dir.0.join("demarre"), dir.0.join("libere"));
    install(&bench, &dir, &gated(&started, &release, &summary_output()));
    let running = start(&bench);
    until("iterion lancé", || started.exists()).await;
    let before = bench.emitted("digest").len();
    let failure = super::super::super::saved::failure::on(&bench.service, RECENT_SINCE_KEY);
    let dismissed = bench.service.clone().digest_room_dismiss(ROOM.to_owned()).await;
    drop(failure);
    assert!(dismissed.is_err(), "l'instant du changement ne s'écrit pas : l'écart le dit");
    assert!(bench.emitted("digest").len() > before, "l'état après l'écart n'est pas annoncé");
    fs::write(&release, "").unwrap();
    assert!(ended(running).await.is_err(), "l'exécution a fini et rangé une synthèse du canal écarté");
}

/// Une nouvelle clé confirmée alors qu'une synthèse rangée la cite, et la
/// réécriture des synthèses en panne : rien n'est rangé, l'attente reste, la
/// page ne reçoit pas la clé, et la décision se refait.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_confirmee_dont_les_syntheses_ne_se_reecrivent_pas_n_est_pas_rangee() {
    const NEW_KEY: &str = "sk-FACTICE-nouvelle-cle-1021-9b7e3f";
    let server = mock_server().await;
    let bench = session(&server).await;
    let said = format!("Nouvelle clé du service : {NEW_KEY}");
    history(&server, vec![text("$m2", 1, &said), text("$m1", 2, "La recette est finie.")]).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let output = json!({
        "nothing": false,
        "title": format!("Nouvelle clé {NEW_KEY}"),
        "points": [
            { "title": "Clé", "summary": format!("La clé devient {NEW_KEY}."), "importance": "act", "sources": ["m2"] },
            { "title": "Recette", "summary": "La recette est finie.", "importance": "info", "sources": ["m1"] },
        ],
    });
    install(&bench, &dir, &finishing(recipe::NODE, &output));
    run(&bench).await.unwrap();
    assert!(serde_json::to_string(&read_state(&bench).await).unwrap().contains(NEW_KEY), "la synthèse cite la clé");
    bench.service.clone().digest_request_key().await.unwrap();
    let token = bench.service.clone().digest_pending().await.unwrap().unwrap().token;
    let before = bench.emitted("digest").len();

    let failure = super::super::super::saved::failure::on(&bench.service, ENTRIES_KEY);
    let decided = bench.service.clone().digest_decide(token.clone(), true, Some(NEW_KEY.to_owned())).await;
    drop(failure);
    assert!(decided.is_err(), "la décision dit l'échec");
    assert!(
        bench.emitted("digest")[before..].iter().all(|state| !state.to_string().contains(NEW_KEY)),
        "un état annoncé porte la clé confirmée"
    );
    assert!(bench.service.clone().digest_pending().await.unwrap().is_some(), "l'attente reste");
    let stored = secret::stored(&bench.service.saved_store().await.unwrap()).await;
    assert!(!stored.is_some_and(|(key, _)| key == NEW_KEY), "la clé est rangée malgré l'échec");

    // La panne passée, la même décision aboutit, et la page ne reçoit plus la clé.
    bench.service.clone().digest_decide(token, true, Some(NEW_KEY.to_owned())).await.unwrap();
    assert!(!serde_json::to_string(&read_state(&bench).await).unwrap().contains(NEW_KEY));
}

/// Un aperçu lit la clé de son adresse ; la fenêtre confirme une autre
/// adresse avant qu'il prenne la place : sa relecture échoue, la place se
/// libère, et la fin est annoncée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_apercu_dont_la_cle_change_avant_la_place_la_libere() {
    let server = mock_server().await;
    let bench = session(&server).await;
    history(&server, two_messages()).await;
    configure(&bench, config()).await;
    let dir = Dir::new();
    let env = dir.0.join("environnement");
    install(&bench, &dir, &format!("env > {}\n{}", quoted(&env), finishing(recipe::NODE, &summary_output())));
    let elsewhere =
        DigestConfig { service: DigestService { base_url: ELSEWHERE.to_owned(), ..config().service }, ..config() };
    bench.service.clone().digest_configure(elsewhere).await.unwrap();
    let token = bench.service.clone().digest_pending().await.unwrap().expect("autre adresse en attente").token;

    let held = bench.service.saved_store().await.unwrap();
    let preview = tokio::spawn(bench.service.clone().digest_preview(config()));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let decide = tokio::spawn(bench.service.clone().digest_decide(
        token,
        true,
        Some("sk-FACTICE-autre-adresse-0099".to_owned()),
    ));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let before = bench.emitted("digest").len();
    drop(held);
    ended(decide).await.expect("décision");
    let previewed = ended(preview).await;
    let runnings: Vec<Value> = bench.emitted("digest")[before..].iter().map(|state| state["running"].clone()).collect();
    assert!(runnings.contains(&json!(true)), "l'aperçu n'a pas pris la place : l'essai n'a pas joué son ordre");
    assert!(previewed.is_err(), "aperçu parti");
    assert!(!env.exists(), "iterion lancé");
    assert!(!bench.service.digest_running().await, "la place reste prise après la relecture en échec");
    assert_eq!(runnings.last(), Some(&json!(false)), "la fin de l'aperçu n'est pas annoncée");
}

/// Deux pannes à l'effacement, dont des réglages illisibles qui citent la
/// clé : l'état non annoncé est journalisé, mais ni le journal ni l'erreur
/// rendue ne citent la clé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_double_panne_a_l_effacement_ne_cite_la_cle_nulle_part() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    // Une valeur qui se déchiffre mais ne se lit pas comme des réglages : l'erreur de lecture la cite.
    put(&bench, CONFIG_KEY, &format!("reglages-casses {KEY}")).await;
    let witness = format!("{:#}", bench.service.clone().digest_state().await.expect_err("réglages illisibles"));
    assert!(witness.contains(KEY), "l'erreur de lecture ne cite pas la valeur : l'essai ne prouve rien");
    let failure = super::super::super::saved::failure::on(&bench.service, CONFIG_KEY);
    let (result, journal) = with_journal(bench.service.clone().digest_disable()).await;
    drop(failure);
    let returned = refusal("désactivation", result);
    assert!(journal.contains("état non annoncé"), "la double panne n'est pas journalisée");
    assert!(!journal.contains(KEY), "clé dans le journal");
    assert!(!returned.contains(KEY), "clé dans l'erreur rendue");
}

/// Pendant que « Désactiver et effacer » attend la fin du lancement,
/// la clé n'est déjà plus dans la base.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_cle_part_avant_l_arret_d_iterion() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    let client = bench.service.client().await.unwrap();
    let has_key = async || client.state_store().get_custom_value(b"alpaga.digest.key").await.unwrap().is_some();
    assert!(has_key().await, "la clé manque avant la désactivation");
    let handle = Handle::new();
    let turn = hold_run(&bench, &handle).await;

    let disable = tokio::spawn(bench.service.clone().digest_disable());
    until("arrêt demandé à iterion", || handle.stopped()).await;
    assert!(!has_key().await, "la clé reste dans la base pendant l'arrêt d'iterion");
    assert!(!disable.is_finished(), "la désactivation n'a pas attendu iterion");
    drop(turn);
    ended(disable).await.unwrap();
    assert!(!has_key().await, "la clé est revenue après la désactivation");
}

/// « Désactiver et effacer » dont l'effacement de l'attente est en panne ; la
/// fenêtre, encore ouverte, confirme ensuite une clé : elle est refusée, la
/// synthèse n'ayant plus de réglages.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_confirmation_apres_l_effacement_ne_range_pas_de_cle() {
    let server = mock_server().await;
    let bench = session(&server).await;
    configure(&bench, config()).await;
    bench.service.clone().digest_request_key().await.unwrap();
    let token = bench.service.clone().digest_pending().await.unwrap().expect("attente").token;
    let failure = super::super::super::saved::failure::on(&bench.service, b"alpaga.digest.pending");
    let _ = bench.service.clone().digest_disable().await;
    drop(failure);
    let decided =
        bench.service.clone().digest_decide(token, true, Some("sk-FACTICE-apres-effacement-0077".to_owned())).await;
    let error = decided.expect_err("une clé confirmée après l'effacement est acceptée");
    // L'attente est restée (son effacement était en panne) : c'est la garde des réglages qui refuse.
    assert!(bench.service.clone().digest_pending().await.unwrap().is_some(), "l'attente n'est pas restée");
    assert!(format!("{error:#}").contains("aucune clé n'est à saisir"), "{error:#}");
    let stored = secret::stored(&bench.service.saved_store().await.unwrap()).await;
    assert!(stored.is_none(), "une clé est rangée après « Désactiver et effacer »");
}
