//! Les appels, à l'essai : la visio, première intégration de la coque
//! d'onglets.
//!
//! Element Call embarqué (le paquet `@element-hq/element-call-embedded`, sous
//! AGPL) est une page web d'un autre éditeur. Elle tourne dans un onglet de la
//! fenêtre, posé par la coque (`coque.rs`), qui ne lui accorde que ce que sa
//! déclaration dit ([`VISIO`]).
//!
//! Ici : la déclaration, et ce que l'appel fait de son canal. Ce que la page
//! lit et envoie dans le salon passe par le pilote de widget du SDK, avec les
//! droits de `matrix/appel.rs`. Les messages vont de la page au pilote par
//! [`Visio::message`], et du pilote à la page par `postMessage`.
//!
//! On rejoint seulement : aucun chemin d'ici ne lance un appel. Fermer
//! l'onglet, fermer la fenêtre ou quitter l'app raccroche.
//!
//! Sur Mac seulement ([`HERE`]) : c'est le seul système où un appel a été
//! essayé.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use matrix_sdk::widget::WidgetDriverHandle;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State};

use crate::{
    coque::{
        self, ActionState, Behaviour, EmptyState, Followup, OpenError, Opening, Pending, Status,
        declaration::{Closing, Empty, Icon, Integration, MAX_CLOSING, Network, Page, Permission, Setting},
        reglage,
        regles::{Generated, Message},
        reseau::Host,
    },
    matrix::{MatrixService, appel::CallState},
};

/// Les appels n'existent que sur Mac. Ailleurs, la visio n'est pas dans le
/// registre (`coque/registre.rs`) : ni case, ni bouton, et ses commandes
/// refusent, même si le fichier des réglages l'allume. L'onglet s'ouvrirait
/// sous Windows aussi, mais aucun appel n'y a jamais été essayé.
pub const HERE: bool = cfg!(target_os = "macos");

/// Ce que la visio reçoit de la coque, et ce qu'elle lui doit. Elle part de la
/// déclaration vide, qui n'a droit à rien : chaque ligne ouvre une chose.
pub const VISIO: Integration = {
    let mut visio = Integration::new("visio", "alpaga-appel");
    // Element Call, posé dans les ressources de l'app par `outils/essai-appel.sh`.
    visio.folder = Some("element-call");
    // La page demande sa configuration à côté d'elle : le moteur l'écrit.
    visio.generated = &[CONFIG];
    // Le chiffrement de l'appel est en WebAssembly ; la page écrit ses styles,
    // fabrique ses fils de travail et ses images. `local_data` laisse aussi
    // `data:` et `blob:` dans `connect-src` : ce ne sont pas des sorties vers
    // un serveur, mais c'est à resserrer après un appel réel.
    visio.page = Page { wasm: true, inline_styles: true, local_data: true };
    visio.permissions = &[Permission::Microphone, Permission::Camera];
    // Trois adresses au plus, lues avant l'ouverture ([`hosts`]).
    visio.network = Network::ReadBeforeOpening { max: 3 };
    visio.messages = &[WIDGET, JOURNAL, REFUS];
    visio.profile = Some(*b"alpaga-appel-001");
    visio.title = "Appel";
    visio.icon = Icon::Video;
    visio.setting = Setting {
        title: "Appels dans Alpaga (essai)",
        description: "Quand un appel est en cours dans un canal, vous pouvez le rejoindre sans quitter Alpaga\u{a0}: il s’ouvre dans un onglet de la fenêtre. Alpaga ne lance pas d’appel. Fonction à l’essai\u{a0}: décochée, rien ne change.",
    };
    visio.pinnable = true;
    visio.single = true;
    // Aucune action de sa déclaration : on rejoint un appel en cours, on n'en
    // lance pas. Les appels à rejoindre viennent de l'état du moment ([`empty_state`]).
    visio.empty = Empty { phrase: NO_CALL, actions: &[] };
    visio.busy_closing = Some(Closing { gesture: "et raccrocher", done: "appel raccroché" });
    visio.closing = MAX_CLOSING;
    visio
};

/// Les genres de messages de la page : l'API des widgets, son journal, et les
/// refus de sa politique de contenu (un serveur qu'elle n'a pas le droit de joindre).
const WIDGET: &str = "widget";
const JOURNAL: &str = "journal";
const REFUS: &str = "refus";
/// Ce que l'onglet vide dit quand aucun appel n'est en cours dans les salons.
const NO_CALL: &str = "Aucun appel en cours.";
const CONFIG: &str = "config.json";

/// Actions de l'app hôte, que le pilote du SDK ne connaît pas (`src/widget.ts`
/// et `src/HostBridge.ts` d'Element Call) : appel rejoint, raccroché, page à
/// fermer, à garder à l'écran, état du micro.
const JOIN: &str = "io.element.join";
const HANGUP: &str = "im.vector.hangup";
const CLOSE: &str = "io.element.close";
const ALWAYS_ON_SCREEN: &str = "set_always_on_screen";
const DEVICE_MUTE: &str = "io.element.device_mute";
const HOST_ACTIONS: &[&str] = &[JOIN, HANGUP, CLOSE, ALWAYS_ON_SCREEN, DEVICE_MUTE];
/// Début des identifiants de nos propres demandes à la page.
const OWN_REQUEST: &str = "alpaga-";
/// Présence dans un appel : la page l'écrit, et la retire en raccrochant.
const CALL_MEMBER: &str = "org.matrix.msc3401.call.member";

/// Le script posé dans la page avant le sien (`appel-pont.js`).
const BRIDGE: &str = include_str!("appel-pont.js");

/// Lignes de journal acceptées de la page, par appel.
const JOURNAL_LIMIT: usize = 600;

struct Call {
    room_id: String,
    widget_id: String,
    handle: Arc<WidgetDriverHandle>,
    tasks: Vec<tauri::async_runtime::JoinHandle<()>>,
    /// Les messages de la page sont remis dans l'ordre de leur numéro.
    next: u64,
    waiting: BTreeMap<u64, String>,
    journal: usize,
    /// Clés d'état sous lesquelles la page a écrit sa présence d'appel : de
    /// quoi la retirer nous-mêmes si elle ne répond plus.
    member_keys: Vec<String>,
    /// La page a rejoint l'appel ; son micro, tel qu'elle l'annonce ; et sa
    /// politique de contenu lui a refusé un serveur pendant l'appel.
    joined: bool,
    microphone: Option<bool>,
    unreachable: bool,
}

/// L'appel ouvert, s'il y en a un : un seul à la fois, un micro, une caméra.
static CALL: Mutex<Option<Call>> = Mutex::new(None);

fn fail(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Les appels existent ici, et la personne les a allumés dans les réglages.
fn allowed(app: &AppHandle) -> Result<(), String> {
    if !HERE {
        return Err("Les appels n’existent que dans Alpaga pour Mac.".into());
    }
    reglage::current(app).require(VISIO.key)
}

// -------------------------------------------------------------- commandes

#[tauri::command]
pub async fn appel_etat(
    app: AppHandle,
    service: State<'_, Arc<MatrixService>>,
    room_id: String,
) -> Result<CallState, String> {
    allowed(&app)?;
    service.call_state(&room_id).await.map_err(fail)
}

/// Les serveurs que la page d'appel peut joindre : ceux-là, et aucun autre.
///
/// - le service de jetons que le serveur du compte annonce, en `https` : la
///   page y échange son jeton OpenID contre un jeton LiveKit (vu dans un appel
///   réel ; à retirer d'ici si le pilote du SDK finit par obtenir ce jeton
///   pour elle) ;
/// - le serveur LiveKit que ce service donne pour l'appel, en `wss` : le son
///   et l'image passent par lui ;
/// - ce même serveur LiveKit en `https` : sa page y vérifie pourquoi une
///   connexion a échoué.
fn hosts(token_service: &Host, livekit: &str) -> Result<Vec<Host>, String> {
    let livekit = Host::parse(livekit).map_err(|why| {
        format!("L’adresse du serveur d’appel n’est pas acceptée ({why})\u{a0}: l’appel ne s’ouvre pas.")
    })?;
    Ok(vec![token_service.clone(), livekit.in_wss(), livekit.in_https()])
}

/// L'adresse du service de jetons : `https` seulement, le jeton OpenID du
/// compte y est envoyé.
fn token_service(address: &str) -> Result<Host, String> {
    match Host::parse(address) {
        Ok(host) if host.is_https() => Ok(host),
        Ok(_) => {
            Err("L’adresse du service d’appel n’est pas acceptée (pas en https)\u{a0}: l’appel ne s’ouvre pas.".into())
        }
        Err(why) => {
            Err(format!("L’adresse du service d’appel n’est pas acceptée ({why})\u{a0}: l’appel ne s’ouvre pas."))
        }
    }
}

/// Ce que « Rejoindre » a donné.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(tag = "suite", rename_all = "camelCase")]
pub enum Joining {
    /// L'onglet d'appel est ouvert.
    Ouvert,
    /// Rien n'est ouvert : des participants passent par un autre service
    /// d'appel que celui du compte, et la personne doit le savoir avant
    /// d'entrer. Le nombre seulement.
    AutreService { participants: usize },
    /// Rien n'est ouvert : un appel l'est déjà, dans un autre salon. Un seul à
    /// la fois.
    DejaOuvert,
}

/// Rejoint l'appel de ce salon, dans un onglet de la fenêtre. C'est le seul
/// geste qui lit le serveur d'appel. `malgre_tout` : la personne a été
/// prévenue qu'elle ne verra pas certains participants, et entre quand même.
#[tauri::command]
pub async fn appel_rejoindre(
    app: AppHandle,
    service: State<'_, Arc<MatrixService>>,
    room_id: String,
    dark: bool,
    malgre_tout: bool,
) -> Result<Joining, String> {
    join(app, service.inner().clone(), room_id, dark, malgre_tout).await
}

/// Le geste « Rejoindre », depuis le bouton d'un canal ou depuis l'onglet vide.
async fn join(
    app: AppHandle,
    service: Arc<MatrixService>,
    room_id: String,
    dark: bool,
    malgre_tout: bool,
) -> Result<Joining, String> {
    allowed(&app)?;
    if let Some(call) = CALL.lock().unwrap().as_ref() {
        // Un seul appel à la fois.
        if call.room_id != room_id {
            return Ok(Joining::DejaOuvert);
        }
        coque::activate(&app, VISIO.key);
        return Ok(Joining::Ouvert);
    }
    let root = app.path().resource_dir().map_err(|e| e.to_string())?.join(VISIO.folder.unwrap_or_default());
    if !root.join("index.html").is_file() {
        return Err("Element Call n’est pas dans cette version (ressources absentes).".into());
    }

    // Le réseau de la page se lit avant de l'ouvrir. Sans lui, pas d'onglet :
    // il n'y a pas de page ouverte à tout le réseau en repli.
    let service_url = service.call_token_service(&room_id).await.map_err(fail)?;
    let service_host = token_service(&service_url)?;
    // Un participant qui publie par un autre service d'appel resterait
    // invisible et muet, sans que rien ne le dise : on prévient avant d'entrer.
    if !malgre_tout {
        let participants = service.call_elsewhere(&room_id, &service_url).await.map_err(fail)?;
        if participants > 0 {
            tracing::info!("appel : {participants} participants passent par un autre service d'appel");
            return Ok(Joining::AutreService { participants });
        }
    }
    let livekit = service.call_server(&room_id, &service_url).await.map_err(|error| {
        tracing::warn!("appel : serveur d'appel non lu : {error:#}");
        "Le serveur d’appel n’a pas pu être lu\u{a0}: l’appel ne s’ouvre pas. Réessayez dans un instant.".to_owned()
    })?;
    let hosts = hosts(&service_host, &livekit)?;
    tracing::info!(
        "appel : réseau de la page limité à {}",
        hosts.iter().map(Host::source).collect::<Vec<_>>().join(", ")
    );

    let page = format!("{}/index.html", VISIO.origin());
    let prepared = service.call_prepare(&room_id, &page, &app.config().identifier, dark).await.map_err(fail)?;
    let handle = Arc::new(prepared.handle);
    {
        let mut guard = CALL.lock().unwrap();
        if guard.is_some() {
            return Ok(Joining::DejaOuvert);
        }
        *guard = Some(Call {
            room_id,
            widget_id: prepared.widget_id,
            handle: handle.clone(),
            tasks: Vec::new(),
            next: 0,
            waiting: BTreeMap::new(),
            journal: 0,
            member_keys: Vec::new(),
            joined: false,
            microphone: None,
            unreachable: false,
        });
    }

    let opening = Opening {
        integration: &VISIO,
        url: prepared.url.to_string(),
        bridge: BRIDGE,
        hosts,
        root: Some(root),
        generated: vec![Generated { path: CONFIG, body: config(&service_url) }],
        behaviour: behaviour(),
    };
    match coque::open(&app, opening) {
        Ok(()) => {}
        // La règle de la coque : un seul exemplaire.
        Err(OpenError::AlreadyOpen) => {
            CALL.lock().unwrap().take();
            return Ok(Joining::DejaOuvert);
        }
        Err(error) => {
            CALL.lock().unwrap().take();
            return Err(format!("onglet d’appel impossible à ouvrir\u{a0}: {error}"));
        }
    }
    tracing::info!("appel : onglet ouvert");
    tell(&app);

    // Du pilote à la page.
    let to_page = tauri::async_runtime::spawn({
        let app = app.clone();
        async move {
            while let Some(message) = handle.recv().await {
                trace("pilote → page", &message);
                if !post(&app, &message) {
                    break;
                }
            }
        }
    });
    // Le pilote : il vit tant que l'onglet est là.
    let driver = tauri::async_runtime::spawn(async move {
        let result = prepared.driver.run(prepared.room, prepared.permissions).await;
        tracing::info!("appel : pilote arrêté ({})", if result.is_ok() { "fin normale" } else { "erreur" });
    });
    match CALL.lock().unwrap().as_mut() {
        Some(call) => call.tasks = vec![to_page, driver],
        // Onglet déjà refermé.
        None => {
            to_page.abort();
            driver.abort();
        }
    }
    Ok(Joining::Ouvert)
}

/// `config.json` n'est pas dans le paquet d'Element Call : la page le demande,
/// et reçoit le service de jetons que le serveur annonce.
fn config(token_service: &str) -> Vec<u8> {
    json!({ "livekit": { "livekit_service_url": token_service } }).to_string().into_bytes()
}

// ------------------------------------------------- ce que la visio fait

/// Ce que la visio fait de son onglet.
struct Visio;

pub fn behaviour() -> Arc<dyn Behaviour> {
    Arc::new(Visio)
}

/// Ce que l'onglet dit de l'appel, en mots du moteur : la page ne donne que
/// trois faits (appel rejoint, micro ouvert ou coupé, serveur refusé).
fn describe(joined: bool, microphone: Option<bool>, unreachable: bool) -> Status {
    if !joined {
        return Status { busy: false, detail: Some("salle d’attente".into()), alert: None };
    }
    let mut detail = String::from("en cours");
    match microphone {
        Some(true) => detail.push_str(", micro ouvert"),
        Some(false) => detail.push_str(", micro coupé"),
        None => {}
    }
    let alert = unreachable.then(|| "un participant injoignable".to_owned());
    if let Some(alert) = &alert {
        detail.push_str(", ");
        detail.push_str(alert);
    }
    Status { busy: true, detail: Some(detail), alert }
}

/// Dit à la coque où en est l'appel.
fn tell(app: &AppHandle) {
    let status = {
        let guard = CALL.lock().unwrap();
        let Some(call) = guard.as_ref() else { return };
        describe(call.joined, call.microphone, call.unreachable)
    };
    coque::status(app, VISIO.key, status);
}

/// Un refus de la politique de contenu qui coupe la page d'un serveur d'appel :
/// la directive du réseau, vers un serveur en `https` ou `wss`. Un refus vers
/// les protocoles de l'app (`ipc`, `tauri`) n'en est pas un.
fn server_refused(refusal: &str) -> bool {
    refusal
        .strip_prefix("connect-src ")
        .is_some_and(|target| target.starts_with("https://") || target.starts_with("wss://"))
}

/// Ce que l'onglet vide propose : les appels en cours dans les salons du
/// compte, à rejoindre. `calls` : pour chacun, l'identifiant du salon et son nom.
fn empty_state(calls: &[(String, String)]) -> EmptyState {
    const WORDS: [&str; 8] = ["Deux", "Trois", "Quatre", "Cinq", "Six", "Sept", "Huit", "Neuf"];
    let phrase = match calls.len() {
        0 => NO_CALL.to_owned(),
        1 => "Aucun appel ouvert. Un appel est en cours dans vos salons.".to_owned(),
        count => {
            let said = WORDS.get(count - 2).map_or_else(|| count.to_string(), |word| (*word).to_owned());
            format!("Aucun appel ouvert. {said} appels sont en cours dans vos salons.")
        }
    };
    let actions = calls
        .iter()
        .map(|(room_id, name)| {
            // « de Budget », « d’Accueil ».
            let elided = name
                .chars()
                .next()
                .is_some_and(|c| "aeiouyhàâäéèêëîïôöùûü".contains(c.to_lowercase().next().unwrap_or(c)));
            let of = if elided { "d’" } else { "de " };
            ActionState { id: format!("{JOIN_ACTION}:{room_id}"), libelle: format!("Rejoindre l’appel {of}{name}") }
        })
        .collect();
    EmptyState { phrase, actions }
}

/// Les actions de l'onglet vide : rejoindre l'appel d'un salon, le rejoindre
/// après avoir été prévenu, ou y renoncer.
const JOIN_ACTION: &str = "rejoindre";
const JOIN_ANYWAY: &str = "rejoindre-quand-meme";
const GIVE_UP: &str = "renoncer";

/// Ce que la personne doit savoir avant d'entrer, quand des participants
/// passent par un autre service d'appel. Le nombre seulement.
fn warning(participants: usize) -> String {
    if participants == 1 {
        "1 participant passe par un autre service d’appel\u{a0}: vous ne le verrez pas et ne l’entendrez pas.".into()
    } else {
        format!(
            "{participants} participants passent par un autre service d’appel\u{a0}: vous ne les verrez pas et ne les entendrez pas."
        )
    }
}

/// Ce que l'onglet vide répond après « Rejoindre » : rien si l'appel s'ouvre,
/// sinon ce qui retient d'entrer, avec ses réponses.
fn followup(room_id: &str, joining: Joining) -> Followup {
    match joining {
        Joining::Ouvert => Followup::default(),
        Joining::AutreService { participants } => Followup {
            phrase: Some(warning(participants)),
            actions: vec![
                ActionState { id: format!("{JOIN_ANYWAY}:{room_id}"), libelle: "Rejoindre quand même".into() },
                ActionState { id: GIVE_UP.into(), libelle: "Ne pas rejoindre".into() },
            ],
        },
        Joining::DejaOuvert => {
            Followup { phrase: Some("Un appel est déjà ouvert. Raccrochez d’abord.".into()), actions: Vec::new() }
        }
    }
}

impl Behaviour for Visio {
    /// Un message de la page d'appel, déjà trié par la coque : un message de
    /// l'API des widgets, ou une ligne de diagnostic.
    fn message(&self, app: &AppHandle, message: Message) {
        let mut guard = CALL.lock().unwrap();
        let Some(call) = guard.as_mut() else { return };
        if message.genre == JOURNAL {
            call.journal += 1;
            if call.journal <= JOURNAL_LIMIT {
                let line: String = message.contenu.chars().filter(|c| !c.is_control()).take(700).collect();
                tracing::info!("appel (page) : {line}");
            }
            return;
        }
        if message.genre == REFUS {
            // Pendant l'appel, un serveur refusé est un participant qu'on ne
            // voit ni n'entend : l'onglet le dit, le journal seul ne suffit pas.
            if call.joined && !call.unreachable && server_refused(&message.contenu) {
                call.unreachable = true;
                drop(guard);
                tracing::warn!("appel : un serveur d'appel est refusé à la page, un participant est injoignable");
                tell(app);
            }
            return;
        }
        if message.genre != WIDGET {
            return;
        }
        call.waiting.insert(message.rang, message.contenu);
        // Un message perdu ne bloque pas les suivants.
        if call.waiting.len() > 32
            && let Some(first) = call.waiting.keys().next().copied()
        {
            tracing::warn!("appel : message {} de la page jamais arrivé", call.next);
            call.next = first;
        }
        let mut ready = Vec::new();
        while let Some(message) = call.waiting.remove(&call.next) {
            call.next += 1;
            ready.push(message);
        }
        let (handle, widget_id) = (call.handle.clone(), call.widget_id.clone());
        drop(guard);
        for message in ready {
            from_page(app, &handle, &widget_id, message);
        }
    }

    /// Raccroche : la page retire sa présence du salon et quitte le serveur
    /// d'appel. L'onglet se ferme à sa réponse, deux secondes plus tard au plus.
    fn closing(&self, app: &AppHandle, why: &str) {
        let hangup = {
            let guard = CALL.lock().unwrap();
            let Some(call) = guard.as_ref() else { return };
            json!({
                "api": "toWidget",
                "widgetId": call.widget_id,
                "requestId": format!("{OWN_REQUEST}raccrocher"),
                "action": HANGUP,
                "data": {},
            })
        };
        tracing::info!("appel : on raccroche ({why})");
        post(app, &hangup.to_string());
    }

    /// L'onglet est fermé sans que la page ait dit avoir raccroché.
    fn closed(&self, app: &AppHandle) {
        finish(app, false);
    }

    /// On quitte l'app pendant un appel : le moteur retire lui-même la présence
    /// du salon, la page n'ayant plus le temps de le faire. Deux secondes au plus.
    fn exit(&self, app: &AppHandle) {
        let Some(call) = CALL.lock().unwrap().take() else { return };
        tracing::info!("appel : on quitte pendant un appel");
        let service = app.state::<Arc<MatrixService>>().inner().clone();
        tauri::async_runtime::block_on(async move {
            let _ = tokio::time::timeout(VISIO.closing, leave(&service, &call.room_id, &call.member_keys)).await;
        });
    }

    /// L'onglet vide : les appels en cours dans les salons du compte. Lu dans
    /// l'état local du moteur, sans rien demander au réseau ni au service de
    /// jetons : cette demande-là ne part que sur « Rejoindre ».
    fn empty(&self, app: &AppHandle) -> Pending<EmptyState> {
        let service = app.state::<Arc<MatrixService>>().inner().clone();
        Box::pin(async move { empty_state(&service.calls_in_progress().await) })
    }

    fn act(&self, app: &AppHandle, action: String, dark: bool) -> Pending<Result<Followup, String>> {
        let (app, service) = (app.clone(), app.state::<Arc<MatrixService>>().inner().clone());
        Box::pin(async move {
            // L'identifiant d'un salon porte lui-même un « : ».
            let (verb, room_id) = action.split_once(':').unwrap_or((action.as_str(), ""));
            match verb {
                JOIN_ACTION | JOIN_ANYWAY if !room_id.is_empty() => {
                    let joining = join(app, service, room_id.to_owned(), dark, verb == JOIN_ANYWAY).await?;
                    Ok(followup(room_id, joining))
                }
                GIVE_UP => Ok(Followup::default()),
                _ => Err("Action inconnue.".into()),
            }
        })
    }
}

/// Où va un message de l'API des widgets venu de la page.
#[derive(Debug, PartialEq)]
enum Route {
    /// Illisible, ou pas pour ce widget : laissé de côté.
    Dropped,
    /// La réponse de la page à l'une de nos demandes.
    OwnReply { action: String },
    /// Une demande à l'app hôte, parmi les cinq que l'on connaît.
    Host { action: &'static str },
    /// Tout le reste : pour le pilote du SDK, qui ne connaît que l'API des
    /// widgets. `member_key` : la page écrit sa présence d'appel sous cette clé.
    Driver { member_key: Option<String> },
}

fn route(widget_id: &str, message: &Value) -> Route {
    if message["widgetId"].as_str() != Some(widget_id) {
        return Route::Dropped;
    }
    let action = message["action"].as_str().unwrap_or_default();
    let response = message.get("response").is_some();
    match (message["api"].as_str(), response) {
        (Some("toWidget"), true) if message["requestId"].as_str().is_some_and(|id| id.starts_with(OWN_REQUEST)) => {
            Route::OwnReply { action: action.to_owned() }
        }
        (Some("fromWidget"), false) => match HOST_ACTIONS.iter().copied().find(|known| *known == action) {
            Some(action) => Route::Host { action },
            None => Route::Driver {
                member_key: (action == "send_event" && message["data"]["type"] == CALL_MEMBER)
                    .then(|| message["data"]["state_key"].as_str().map(str::to_owned))
                    .flatten(),
            },
        },
        _ => Route::Driver { member_key: None },
    }
}

/// Un message de la page : pour l'app (raccroché, à fermer), ou pour le pilote.
fn from_page(app: &AppHandle, handle: &WidgetDriverHandle, widget_id: &str, raw: String) {
    trace("page → pilote", &raw);
    let Ok(message) = serde_json::from_str::<Value>(&raw) else { return };
    match route(widget_id, &message) {
        Route::Dropped => {}
        // Après « raccrocher », on ferme.
        Route::OwnReply { action } => {
            if action == HANGUP {
                finish(app, true);
            }
        }
        Route::Host { action } => {
            if action == JOIN {
                tracing::info!("appel : la page a rejoint l'appel");
                if let Some(call) = CALL.lock().unwrap().as_mut() {
                    call.joined = true;
                }
                tell(app);
            }
            // La page dit l'état de son micro à chaque changement.
            if action == DEVICE_MUTE
                && let Some(open) = message["data"]["audio_enabled"].as_bool()
            {
                if let Some(call) = CALL.lock().unwrap().as_mut() {
                    call.microphone = Some(open);
                }
                tell(app);
            }
            let mut reply = message.clone();
            reply["response"] = match action {
                ALWAYS_ON_SCREEN => json!({ "success": true }),
                DEVICE_MUTE => message["data"].clone(),
                _ => json!({}),
            };
            post(app, &reply.to_string());
            // La personne a raccroché dans la page : l'onglet se ferme.
            if action == CLOSE {
                finish(app, true);
            }
        }
        Route::Driver { member_key } => {
            // La page écrit sa présence d'appel : on retient sous quelle clé.
            if let Some(key) = member_key
                && let Some(call) = CALL.lock().unwrap().as_mut()
                && !call.member_keys.contains(&key)
            {
                call.member_keys.push(key);
            }
            handle.send(raw);
        }
    }
}

/// Dans le journal : le sens, l'action et l'erreur d'un message de l'API des
/// widgets. Jamais son contenu, qui porte des jetons et des clés d'appel.
fn trace(direction: &str, raw: &str) {
    let Ok(message) = serde_json::from_str::<Value>(raw) else {
        tracing::warn!("appel : {direction} : message illisible");
        return;
    };
    let action: String =
        message["action"].as_str().unwrap_or("?").chars().filter(|c| !c.is_control()).take(80).collect();
    let detail = match message.get("data").and_then(|data| data.get("type")).and_then(Value::as_str) {
        Some(event_type) => {
            format!(" ({})", event_type.chars().filter(|c| !c.is_control()).take(80).collect::<String>())
        }
        None => String::new(),
    };
    match message.get("response") {
        None => tracing::info!("appel : {direction} : {action}{detail}"),
        Some(response) => match response.get("error") {
            None => tracing::info!("appel : {direction} : réponse à {action}{detail}"),
            Some(error) => {
                let text: String = error["message"].as_str().unwrap_or("erreur").chars().take(400).collect();
                tracing::warn!("appel : {direction} : {action}{detail} en erreur : {text}");
            }
        },
    }
}

/// Envoie un message de l'API des widgets à la page. Faux si l'onglet n'est
/// plus là.
fn post(app: &AppHandle, message: &str) -> bool {
    // Un texte JSON est aussi une expression JavaScript.
    coque::eval(app, VISIO.key, format!("window.postMessage({message}, '*')"))
}

/// Fin de l'appel : l'onglet se ferme, le pilote s'arrête. `confirmed` : la
/// page a dit avoir raccroché ; sinon le moteur retire sa présence du salon.
fn finish(app: &AppHandle, confirmed: bool) {
    let Some(call) = CALL.lock().unwrap().take() else { return };
    tracing::info!(
        "appel : onglet fermé ({})",
        if confirmed { "la page a raccroché" } else { "sans réponse de la page" }
    );
    coque::close(app, VISIO.key);
    let service = app.state::<Arc<MatrixService>>().inner().clone();
    tauri::async_runtime::spawn(async move {
        if !confirmed {
            leave(&service, &call.room_id, &call.member_keys).await;
        }
        // Le pilote s'arrête après le départ : ses derniers envois sont partis.
        for task in call.tasks {
            task.abort();
        }
    });
}

async fn leave(service: &MatrixService, room_id: &str, member_keys: &[String]) {
    for key in member_keys {
        match service.call_leave(room_id, key).await {
            Ok(()) => tracing::info!("appel : présence retirée par le moteur"),
            Err(error) => tracing::warn!("appel : présence non retirée : {error:#}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coque::{commandes, declaration::Form, regles::Rules};

    /// Les actions que le pilote du SDK connaît (`FromWidgetRequest`, dans
    /// `matrix-sdk/src/widget/machine/from_widget.rs`). Il refuse les autres.
    const DRIVER_ACTIONS: &[&str] = &[
        "supported_api_versions",
        "content_loaded",
        "get_openid",
        "org.matrix.msc2876.read_events",
        "send_event",
        "send_to_device",
        "org.matrix.msc4157.update_delayed_event",
        "org.matrix.msc4039.download_file",
        "org.matrix.msc4515.get_rtc_transports",
        "org.matrix.msc4533.rtc_livekit_get_token",
        "org.matrix.msc4533.rtc_livekit_delegate_delayed_leave",
    ];

    fn rules() -> Rules {
        let hosts = hosts(&token_service("https://jetons.exemple.fr").unwrap(), "wss://appels.exemple.fr").unwrap();
        let generated = vec![Generated { path: CONFIG, body: config("https://jetons.exemple.fr") }];
        Rules::new(&VISIO, hosts, Some(std::path::PathBuf::from("/absent")), generated).unwrap()
    }

    /// Hors du Mac, rien ne donne de bouton ni de case : la visio n'est pas dans le registre.
    #[test]
    fn les_appels_n_existent_que_sur_mac() {
        let known = crate::coque::registre::all().iter().any(|(integration, _)| integration.key == VISIO.key);
        assert_eq!((HERE, known), (cfg!(target_os = "macos"), cfg!(target_os = "macos")));
    }

    /// La déclaration de la visio est complète, et ne demande que ce qu'elle dit.
    #[test]
    fn la_declaration_de_la_visio_est_complete() {
        assert_eq!(VISIO.faults(), Vec::<String>::new());
        assert_eq!(VISIO.origin_in(Form::Scheme), "alpaga-appel://localhost");
        assert_eq!(VISIO.permissions, [Permission::Microphone, Permission::Camera]);
        assert_eq!(VISIO.messages, ["widget", "journal", "refus"]);
        let visio = VISIO;
        assert!(visio.pinnable && visio.single);
        // On rejoint, on ne lance pas : l'état vide n'offre aucune action.
        assert!(VISIO.empty.actions.is_empty());
        assert!(VISIO.closing <= std::time::Duration::from_secs(2));
    }

    /// Le réseau de la page : le service de jetons, le serveur LiveKit sous ses
    /// deux schémas, et rien d'autre.
    #[test]
    fn le_reseau_de_la_page_se_limite_aux_serveurs_lus() {
        let policy = rules().csp("abc");
        let connect = policy.split("; ").find_map(|directive| directive.strip_prefix("connect-src ")).unwrap();
        assert_eq!(
            connect,
            "'self' data: blob: https://jetons.exemple.fr wss://appels.exemple.fr https://appels.exemple.fr"
        );
        // Le serveur LiveKit donné en `https` ouvre les deux mêmes adresses.
        let service = token_service("https://jetons.exemple.fr/").unwrap();
        assert_eq!(hosts(&service, "https://appels.exemple.fr/rtc?x=1"), hosts(&service, "wss://appels.exemple.fr"));
    }

    /// Une adresse illisible, ou hors du moule : pas de serveurs, donc pas
    /// d'onglet. Jamais de repli sur un réseau ouvert.
    #[test]
    fn sans_adresse_lisible_pas_d_onglet() {
        for address in [
            "",
            "wss://jetons.exemple.fr",
            "http://jetons.exemple.fr",
            "https://moi@jetons.exemple.fr",
            "https://jetons.exemple.fr:8443",
            "https://127.0.0.1",
        ] {
            assert!(token_service(address).is_err(), "{address}");
        }
        let service = token_service("https://jetons.exemple.fr").unwrap();
        for address in [
            "",
            "ws://appels.exemple.fr",
            "wss://appels.exemple.fr:7880",
            "wss://moi:secret@appels.exemple.fr",
            "wss://10.0.0.1",
            "appels.exemple.fr",
        ] {
            let refused = hosts(&service, address).unwrap_err();
            assert!(refused.contains("l’appel ne s’ouvre pas"), "{address}");
        }
        // Un message d'erreur ne répète jamais l'adresse refusée.
        assert!(!hosts(&service, "wss://moi:secret@appels.exemple.fr").unwrap_err().contains("secret"));
    }

    /// `config.json` : le service de jetons annoncé par le serveur.
    #[test]
    fn la_configuration_donne_le_service_de_jetons() {
        assert_eq!(
            String::from_utf8(config("https://jetons.exemple.fr")).unwrap(),
            r#"{"livekit":{"livekit_service_url":"https://jetons.exemple.fr"}}"#
        );
    }

    fn request(widget_id: &str, action: &str, data: Value) -> Value {
        json!({ "api": "fromWidget", "widgetId": widget_id, "requestId": "r1", "action": action, "data": data })
    }

    /// Où va un message de l'API des widgets.
    #[test]
    fn un_message_va_a_l_hote_au_pilote_ou_nulle_part() {
        for action in HOST_ACTIONS.iter().copied() {
            assert_eq!(route("w", &request("w", action, json!({}))), Route::Host { action });
        }
        assert_eq!(route("w", &request("w", "get_openid", json!({}))), Route::Driver { member_key: None });
        let presence = json!({ "type": CALL_MEMBER, "state_key": "cle", "content": {} });
        assert_eq!(route("w", &request("w", "send_event", presence)), Route::Driver { member_key: Some("cle".into()) });
        assert_eq!(route("w", &request("autre", JOIN, json!({}))), Route::Dropped);
        assert_eq!(route("w", &json!({ "action": JOIN })), Route::Dropped);
        let reply = json!({ "api": "toWidget", "widgetId": "w", "requestId": "alpaga-raccrocher", "action": HANGUP, "response": {} });
        assert_eq!(route("w", &reply), Route::OwnReply { action: HANGUP.into() });
    }

    /// Toutes les commandes du moteur, présentées au canal de l'onglet d'appel
    /// sous toutes les formes plausibles : zéro acceptée.
    ///
    /// La liste est lue dans `lib.rs` : une commande ajoutée demain est
    /// couverte sans rien toucher ici.
    #[test]
    fn aucune_commande_du_moteur_ne_passe_par_le_canal_de_l_appel() {
        let commands = commandes::commands(include_str!("lib.rs"));
        assert!(commands.len() >= 100, "{} commandes lues dans lib.rs", commands.len());
        for known in ["send_message", "session_state", "appel_rejoindre", "coque_fermer"] {
            assert!(commands.contains(&known), "{known}");
        }
        let rules = rules();
        let page = &format!("{}/index.html#?roomId=x", VISIO.origin());
        let mut tried = 0;
        for name in &commands {
            // Un genre de message à son nom, un appel à la façon de Tauri (nu,
            // ou glissé dans un message) : le canal les refuse.
            let refused = [
                json!({ "genre": name, "rang": 0, "contenu": "{}" }),
                json!({ "genre": "commande", "rang": 0, "contenu": name }),
                json!({ "genre": format!("plugin:{name}"), "rang": 0, "contenu": "{}" }),
                json!({ "cmd": name, "callback": 1, "error": 2, "payload": {} }),
                json!({ "cmd": name, "callback": 1, "error": 2, "payload": {}, "options": {}, "__TAURI_INVOKE_KEY__": "x" }),
                json!({ "genre": "widget", "rang": 0, "contenu": "{}", "cmd": name }),
                json!({ "genre": "widget", "rang": 0, "contenu": { "cmd": name } }),
                json!([name]),
                json!(name),
            ];
            for body in refused {
                tried += 1;
                assert_eq!(rules.message(page, &body.to_string()), None, "{name} : {body}");
            }
            // Un message « widget » qui l'enveloppe : le canal le prend pour ce
            // qu'il est, un texte de l'API des widgets. Il ne mène à aucune
            // commande : pas pour notre widget il est laissé de côté ; pour le
            // nôtre il va au pilote du SDK, qui ne connaît pas ce nom.
            let wrapped = [
                json!({ "cmd": name, "callback": 1, "error": 2, "payload": {} }),
                request("autre", name, json!({})),
                request("w", name, json!({})),
                json!({ "api": "toWidget", "widgetId": "w", "requestId": format!("alpaga-{name}"), "action": name, "response": {} }),
            ];
            for inner in wrapped {
                tried += 1;
                let body = json!({ "genre": "widget", "rang": 0, "contenu": inner.to_string() });
                let message = rules.message(page, &body.to_string()).expect("un message de widget bien formé");
                assert_eq!(message.genre, WIDGET);
                let inner: Value = serde_json::from_str(&message.contenu).unwrap();
                match route("w", &inner) {
                    Route::Dropped => {}
                    Route::Driver { member_key: None } => {}
                    // Une réponse à une demande que nous n'avons pas faite : seul
                    // « raccrocher » a un effet, et aucune commande ne porte ce nom.
                    Route::OwnReply { action } => assert_ne!(action, HANGUP, "{name}"),
                    other => panic!("{name} : {other:?}"),
                }
            }
            assert!(
                !HOST_ACTIONS.contains(name) && !DRIVER_ACTIONS.contains(name),
                "{name} est aussi une action de widget"
            );
        }
        assert_eq!(tried, commands.len() * 13);
    }

    /// Le serveur d'appel ne se lit que sur le geste « Rejoindre » : une seule
    /// demande dans le code, dans `appel_rejoindre`, après le réglage, l'appel
    /// en cours (`call_token_service` le vérifie) et l'avertissement ; jamais
    /// pour afficher l'état d'un salon, ni depuis la coque ou le lancement.
    #[test]
    fn seul_rejoindre_lit_le_serveur_d_appel() {
        let source = include_str!("appel.rs").split("#[cfg(test)]").next().unwrap();
        assert_eq!(source.matches(".call_server(").count(), 1);
        let join = source.split("pub async fn appel_rejoindre").nth(1).unwrap();
        let steps = [
            "allowed(&app)",
            ".call_token_service(",
            ".call_elsewhere(",
            ".call_server(",
            ".call_prepare(",
            "coque::open(",
        ];
        let places: Vec<usize> = steps.iter().map(|step| join.find(step).unwrap_or_else(|| panic!("{step}"))).collect();
        assert!(places.is_sorted(), "{places:?}");
        let state = source.split("pub async fn appel_etat").nth(1).unwrap().split("\n}\n").next().unwrap();
        assert!(
            state.contains(".call_state(") && !state.contains("call_server") && !state.contains("call_token_service")
        );
        for other in [
            include_str!("coque.rs"),
            include_str!("lib.rs"),
            include_str!("coque/regles.rs"),
            include_str!("coque/vue.rs"),
        ] {
            assert!(!other.contains("call_server") && !other.contains("call_token_service"));
        }
    }

    /// Ce que l'onglet dit de l'appel : la salle d'attente n'occupe pas, un
    /// appel rejoint oui ; le micro et le participant injoignable se disent en mots.
    #[test]
    fn ce_que_l_onglet_dit_de_l_appel() {
        let waiting = describe(false, Some(true), true);
        assert_eq!(waiting, Status { busy: false, detail: Some("salle d’attente".into()), alert: None });
        assert_eq!(describe(true, None, false).detail.as_deref(), Some("en cours"));
        assert_eq!(describe(true, Some(true), false).detail.as_deref(), Some("en cours, micro ouvert"));
        assert_eq!(describe(true, Some(false), false).detail.as_deref(), Some("en cours, micro coupé"));
        let unreachable = describe(true, Some(true), true);
        assert!(unreachable.busy);
        assert_eq!(unreachable.detail.as_deref(), Some("en cours, micro ouvert, un participant injoignable"));
        assert_eq!(unreachable.alert.as_deref(), Some("un participant injoignable"));
    }

    /// Un participant est injoignable quand la page se voit refuser un serveur,
    /// pas quand elle essaie les protocoles de l'app.
    #[test]
    fn un_serveur_refuse_n_est_pas_un_protocole_de_l_app() {
        for refusal in ["connect-src https://autre.exemple.fr", "connect-src wss://autre.exemple.fr"] {
            assert!(server_refused(refusal), "{refusal}");
        }
        for refusal in [
            "connect-src ipc",
            "connect-src tauri",
            "connect-src alpaga-media",
            "img-src https://exemple.fr",
            "img-src alpaga-media",
            "",
            "https://exemple.fr",
        ] {
            assert!(!server_refused(refusal), "{refusal}");
        }
    }

    /// L'onglet vide : « Aucun appel en cours », ou les appels à rejoindre, un
    /// par salon. Jamais d'action qui lance un appel.
    #[test]
    fn l_onglet_vide_propose_les_appels_en_cours() {
        let none = empty_state(&[]);
        assert_eq!((none.phrase.as_str(), none.actions.len()), ("Aucun appel en cours.", 0));
        let one = empty_state(&[("!a:exemple.fr".into(), "Budget 2027".into())]);
        assert_eq!(one.phrase, "Aucun appel ouvert. Un appel est en cours dans vos salons.");
        assert_eq!(
            one.actions,
            [ActionState {
                id: "rejoindre:!a:exemple.fr".into(), libelle: "Rejoindre l’appel de Budget 2027".into()
            }]
        );
        let two = empty_state(&[
            ("!a:exemple.fr".into(), "Budget 2027".into()),
            ("!b:exemple.fr".into(), "Accueil des arrivants".into()),
        ]);
        assert_eq!(two.phrase, "Aucun appel ouvert. Deux appels sont en cours dans vos salons.");
        assert_eq!(two.actions[1].libelle, "Rejoindre l’appel d’Accueil des arrivants");
        let many: Vec<(String, String)> =
            (0..12).map(|i| (format!("!s{i}:exemple.fr"), format!("Salon {i}"))).collect();
        assert_eq!(empty_state(&many).phrase, "Aucun appel ouvert. 12 appels sont en cours dans vos salons.");
        assert!(
            empty_state(&many)
                .actions
                .iter()
                .all(|action| action.id.starts_with("rejoindre:") && action.libelle.starts_with("Rejoindre l’appel d"))
        );
        assert_eq!(VISIO.empty.phrase, none.phrase);
    }

    /// Ce que l'onglet vide répond après « Rejoindre ».
    #[test]
    fn ce_qui_retient_d_entrer_depuis_l_onglet_vide() {
        assert_eq!(followup("!a:exemple.fr", Joining::Ouvert), Followup::default());
        let asked = followup("!a:exemple.fr", Joining::AutreService { participants: 2 });
        assert_eq!(
            asked.phrase.as_deref(),
            Some(
                "2 participants passent par un autre service d’appel\u{a0}: vous ne les verrez pas et ne les entendrez pas."
            )
        );
        assert_eq!(
            asked.actions.iter().map(|action| action.id.as_str()).collect::<Vec<_>>(),
            ["rejoindre-quand-meme:!a:exemple.fr", "renoncer"]
        );
        assert!(warning(1).starts_with("1 participant passe par un autre service d’appel"));
        let refused = followup("!a:exemple.fr", Joining::DejaOuvert);
        assert_eq!(
            (refused.phrase.as_deref(), refused.actions.len()),
            (Some("Un appel est déjà ouvert. Raccrochez d’abord."), 0)
        );
        // Ce que le bouton d'un canal reçoit, sous ces noms-là.
        assert_eq!(serde_json::to_value(Joining::DejaOuvert).unwrap(), json!({ "suite": "dejaOuvert" }));
        assert_eq!(serde_json::to_value(Joining::Ouvert).unwrap(), json!({ "suite": "ouvert" }));
        assert_eq!(
            serde_json::to_value(Joining::AutreService { participants: 3 }).unwrap(),
            json!({ "suite": "autreService", "participants": 3 })
        );
    }

    /// Le pont de la page ne parle au moteur que par les deux genres déclarés.
    #[test]
    fn le_pont_n_emploie_que_les_genres_declares() {
        let said: Vec<&str> = BRIDGE.split("tell(\"").skip(1).filter_map(|rest| rest.split('"').next()).collect();
        assert!(!said.is_empty());
        for genre in said {
            assert!(VISIO.messages.contains(&genre), "{genre}");
        }
    }
}
