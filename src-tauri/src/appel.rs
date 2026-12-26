//! L'appel de groupe dans un onglet (#1161) : ce que la coque d'onglets
//! (`coque.rs`) lui accorde, et ce que l'app fait de cet onglet.
//!
//! La page qui montre l'appel est celle d'un autre éditeur. Elle ne reçoit que ce
//! que dit sa déclaration ([`CALL_TAB`]) : le micro, la caméra, et trois adresses
//! lues avant l'ouverture. Ce qu'elle lit et envoie dans le salon passe par le
//! pilote de widget du SDK, avec les droits de `matrix/appel/droits.rs`.
//!
//! - **On rejoint, on ne lance pas.** Rien ne s'ouvre sans appel en cours ; et si
//!   l'appel se finit pendant que la page attend, elle n'en écrit pas un autre
//!   ([`Progress::writes`]).
//! - **Fermer, c'est raccrocher.** Onglet fermé, fenêtre fermée, session finie, app
//!   quittée ou pilote arrêté : la vue est détruite, donc le micro et la caméra
//!   relâchés, en deux secondes au plus ; et le compte n'est plus dans l'appel.
//!
//! Ce qui est propre à Element Call est dans `appel/element_call.rs` et
//! `matrix/appel/element_call.rs`. Le reste sert à tout écran qui parle l'« API
//! des widgets » de Matrix : pour en changer, il suffit de remplacer [`ecran`].
//!
//! **Éteint** : l'onglet n'est pas au registre de la coque (`coque/registre.rs`),
//! et aucune commande n'y mène. L'interface viendra avec sa propre PR.

mod element_call;
#[cfg(test)]
mod essais;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

use element_call as ecran;
use matrix_sdk::{Room, widget::WidgetDriverHandle};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{
    coque::{
        self, Behaviour, EmptyState, Followup, OpenError, Opening, Pending, Status,
        declaration::{Closing, Empty, Icon, Integration, MAX_CLOSING, Network, Permission, Setting},
        reglage,
        regles::Message,
        reseau::Host,
    },
    matrix::{
        MatrixService,
        appel::{CALL_MEMBER, NO_CALL},
    },
};

/// Rejoindre un appel n'existe que sur Mac : c'est le seul système où un appel a
/// été essayé.
pub const HERE: bool = cfg!(target_os = "macos");

/// Ce que l'onglet d'appel reçoit de la coque, et ce qu'il lui doit. On part de
/// la déclaration vide, qui n'a droit à rien : chaque ligne ouvre une chose.
pub const CALL_TAB: Integration = {
    let mut tab = Integration::new("appel", "alpaga-appel");
    tab.folder = Some(ecran::FOLDER);
    tab.generated = ecran::GENERATED;
    tab.page = ecran::PAGE;
    tab.permissions = &[Permission::Microphone, Permission::Camera];
    // Lues avant l'ouverture, trois au plus ([`hosts`]).
    tab.network = Network::ReadBeforeOpening { max: 3 };
    tab.messages = &[WIDGET, REFUSAL];
    // Le plus long est l'envoi des clés de l'appel : quelques centaines d'octets par appareil. Les
    // réponses de la page ne recopient pas la demande (`pont.js`) : elle porterait tout l'état du salon.
    tab.longest_message = 256 * 1024;
    // Sans profil : la page ne garde rien d'un appel à l'autre.
    tab.title = "Appel";
    tab.icon = Icon::Video;
    tab.setting = Setting {
        title: "Appels de groupe dans Alpaga",
        description: "Quand un appel de groupe est en cours dans un canal, vous pouvez le rejoindre dans un onglet d’Alpaga. Alpaga ne lance pas d’appel.",
    };
    tab.empty = Empty { phrase: "Aucun appel ouvert.", actions: &[] };
    tab.busy_closing = Some(Closing { gesture: "et raccrocher", done: "appel raccroché" });
    tab.closing = MAX_CLOSING;
    tab
};

/// Les genres de messages de la page : l'API des widgets, et les serveurs que sa
/// politique de contenu lui a refusés. Aucun texte libre pour le journal : une
/// erreur de connexion peut porter un jeton.
const WIDGET: &str = "widget";
const REFUSAL: &str = "refus";

/// Le script posé dans la page avant les siens : le pont vers le pilote. Le partage d'écran, lui,
/// est coupé par la coque.
const BRIDGE: &str = include_str!("appel/pont.js");

/// Notre seule demande à la page.
const HANGUP_REQUEST: &str = "alpaga-raccrocher";

// ------------------------------------------------------- le réseau de la page

/// Les serveurs que la page d'appel peut joindre : ceux-là, et aucun autre.
///
/// - le service de jetons que le serveur du compte annonce, en `https` : la page y
///   échange son jeton OpenID contre un jeton du serveur vidéo ;
/// - le serveur vidéo que ce service donne pour l'appel, en `wss` : le son et
///   l'image passent par lui ;
/// - ce même serveur vidéo en `https` : la page y vérifie pourquoi une connexion a
///   échoué.
fn hosts(token_service: &Host, video: &str) -> Result<Vec<Host>, String> {
    let refused =
        |why| format!("L’adresse du serveur d’appel n’est pas acceptée ({why})\u{a0}: l’appel ne s’ouvre pas.");
    let source = Host::parse(video).map_err(refused)?.source();
    let name = source.split_once("://").map_or(source.as_str(), |(_, name)| name);
    let with = |scheme: &str| Host::parse(&format!("{scheme}://{name}")).map_err(refused);
    Ok(vec![token_service.clone(), with("wss")?, with("https")?])
}

/// L'adresse du service de jetons : `https` seulement, le jeton OpenID du compte y
/// est envoyé.
fn token_service(address: &str) -> Result<Host, String> {
    let refused =
        |why: String| format!("L’adresse du service d’appel n’est pas acceptée ({why})\u{a0}: l’appel ne s’ouvre pas.");
    let host = Host::parse(address).map_err(|why| refused(why.to_string()))?;
    if !host.source().starts_with("https://") {
        return Err(refused("pas en https".into()));
    }
    Ok(host)
}

// ------------------------------------------------------ où en est l'appel

/// Ce que la page fait savoir de l'appel. Rien d'autre n'en vient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fact {
    Joined,
    /// La personne a raccroché, ou l'appel s'est coupé. La page reste ouverte : elle
    /// peut avoir une erreur à montrer.
    Left,
    Microphone(bool),
    /// La page a fini : elle demande à être fermée.
    Done,
    /// Elle a répondu à [`HANGUP_REQUEST`].
    HungUp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Waiting,
    Joined,
    Left,
}

/// Ce que l'app fait ensuite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Nothing,
    /// L'onglet dit autre chose.
    Tell,
    Close,
}

/// Une présence d'appel que la page écrit dans le salon.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Presence {
    request: String,
    /// Sa clé d'état ; aucune pour la nouvelle forme, qui n'est pas un état.
    key: Option<String>,
    /// Elle entre dans l'appel, ou elle le quitte.
    enters: bool,
}

/// L'appel ouvert, tel que l'app le suit.
#[derive(Debug, Default)]
struct Progress {
    stage: Stage,
    microphone: Option<bool>,
    /// La politique de contenu a refusé un serveur à la page pendant l'appel.
    unreachable: bool,
    /// La page a répondu à « raccrocher ».
    hung_up: bool,
    /// Les présences du compte encore dans le salon, par clé d'état. Une présence
    /// n'en sort que quand le serveur a accepté son retrait.
    seats: BTreeSet<String>,
    /// Les retraits partis, par numéro de demande : la clé qu'ils libèrent.
    leaving: BTreeMap<String, String>,
    /// Les événements que la page a envoyés pendant cet appel, selon le serveur.
    /// Elle ne peut supprimer que ceux-là.
    sent: BTreeSet<String>,
}

/// Ce que devient une demande de la page au pilote.
#[derive(Debug, PartialEq, Eq)]
enum Gate {
    Send,
    /// Elle ne part pas, et la page reçoit cette erreur.
    Refuse(&'static str),
    /// Elle lancerait un appel : elle ne part pas, et l'onglet se ferme.
    Launches,
}

impl Progress {
    fn hear(&mut self, fact: Fact) -> Next {
        match fact {
            Fact::Joined => self.stage = Stage::Joined,
            Fact::Left => (self.stage, self.microphone) = (Stage::Left, None),
            Fact::Microphone(open) => self.microphone = Some(open),
            Fact::Done => return Next::Close,
            Fact::HungUp => {
                self.hung_up = true;
                return self.over();
            }
        }
        Next::Tell
    }

    /// « Raccrocher » a eu sa réponse, et le compte n'est plus dans l'appel : la page
    /// n'a plus rien à faire. Sinon elle a encore le délai de la coque.
    fn over(&self) -> Next {
        if self.hung_up && self.seats.is_empty() { Next::Close } else { Next::Nothing }
    }

    /// Une demande de la page, avant le pilote. `in_progress` : un appel est en cours
    /// dans le salon à cet instant.
    fn gate(&mut self, written: Written, in_progress: bool) -> Gate {
        match written {
            Written::Other => Gate::Send,
            Written::Presence(presence) if self.writes(&presence, in_progress) => Gate::Send,
            Written::Presence(_) => Gate::Launches,
            Written::Redaction(Some(id)) if self.sent.contains(&id) => Gate::Send,
            Written::Redaction(_) => Gate::Refuse("Alpaga ne laisse supprimer que ce que cette page a envoyé."),
            Written::Unreadable => Gate::Refuse("Alpaga ne sait pas lire cet envoi."),
        }
    }

    /// La page écrit une présence. Faux : elle ne part pas, car elle lancerait un
    /// appel. `in_progress` : un appel est en cours dans le salon à cet instant.
    fn writes(&mut self, presence: &Presence, in_progress: bool) -> bool {
        let Presence { request, key, enters } = presence.clone();
        if !enters {
            if let Some(key) = key {
                self.leaving.insert(request, key);
            }
            return true;
        }
        // Déjà entré, la page redit sa présence de temps en temps, même restée seule.
        if self.seats.is_empty() && !in_progress {
            return false;
        }
        self.seats.extend(key);
        true
    }

    /// Le pilote a répondu à une demande de la page.
    fn answered(&mut self, request: &str, accepted: bool) -> Next {
        let Some(key) = self.leaving.remove(request) else { return Next::Nothing };
        if accepted {
            self.seats.remove(&key);
        }
        self.over()
    }

    /// Un serveur refusé à la page pendant l'appel : un participant qu'on ne voit ni
    /// n'entend.
    fn refused(&mut self) -> Next {
        if self.stage != Stage::Joined || self.unreachable {
            return Next::Nothing;
        }
        self.unreachable = true;
        Next::Tell
    }

    /// Ce que l'onglet dit de l'appel, en mots du moteur.
    fn describe(&self) -> Status {
        let still = |detail: &str| Status { busy: false, detail: Some(detail.into()), alert: None };
        match self.stage {
            Stage::Waiting => still("salle d’attente"),
            Stage::Left => still("appel quitté"),
            Stage::Joined => {
                let mut detail = vec!["en cours"];
                detail.extend(self.microphone.map(|open| if open { "micro ouvert" } else { "micro coupé" }));
                let alert = self.unreachable.then_some("un participant injoignable");
                detail.extend(alert);
                Status { busy: true, detail: Some(detail.join(", ")), alert: alert.map(str::to_owned) }
            }
        }
    }
}

/// Les messages de la page, remis dans l'ordre de leur numéro.
#[derive(Debug, Default)]
struct Order {
    next: u64,
    waiting: BTreeMap<u64, String>,
}

impl Order {
    /// Messages gardés, au plus, pour attendre celui qui manque.
    const PATIENCE: usize = 32;

    fn push(&mut self, rank: u64, message: String) -> Vec<String> {
        if rank < self.next {
            return Vec::new();
        }
        self.waiting.insert(rank, message);
        // Un message perdu ne bloque pas les suivants.
        if self.waiting.len() > Self::PATIENCE
            && let Some(first) = self.waiting.keys().next().copied()
        {
            tracing::warn!("appel : message {} de la page jamais arrivé", self.next);
            self.next = first;
        }
        let mut ready = Vec::new();
        while let Some(message) = self.waiting.remove(&self.next) {
            self.next += 1;
            ready.push(message);
        }
        ready
    }
}

// ------------------------------------------------------ l'API des widgets

/// Où va un message de la page.
#[derive(Debug, PartialEq)]
enum Route {
    /// Illisible, pas pour ce widget, ou pas de la page : laissé de côté.
    Dropped,
    /// La réponse à notre demande de raccrocher.
    HungUp,
    /// Une demande à l'app, parmi celles que l'écran connaît, et sa réponse.
    App { fact: Option<Fact>, response: Value },
    /// Pour le pilote du SDK, qui ne connaît que l'API des widgets, après
    /// [`Progress::gate`].
    Driver(Written),
}

/// Ce qu'une demande au pilote écrirait dans le salon.
#[derive(Debug, PartialEq, Eq)]
enum Written {
    /// Rien, ou un événement que les droits du pilote suffisent à juger.
    Other,
    Presence(Presence),
    /// Une suppression, et l'événement visé. Aucun : d'une forme qu'on ne connaît pas.
    Redaction(Option<String>),
    /// Un envoi qui n'est pas de la forme prévue. Le pilote en lit d'autres, comme un
    /// tableau à la place d'un objet : elles éviteraient nos règles.
    Unreadable,
}

fn route(widget_id: &str, message: &Value) -> Route {
    if message["widgetId"].as_str() != Some(widget_id) {
        return Route::Dropped;
    }
    match (message["api"].as_str(), message.get("response").is_some()) {
        (Some("toWidget"), true) if message["requestId"] == HANGUP_REQUEST => Route::HungUp,
        (Some("toWidget"), true) => Route::Driver(Written::Other),
        (Some("fromWidget"), false) => {
            match ecran::app_action(message["action"].as_str().unwrap_or_default(), &message["data"]) {
                Some((fact, response)) => Route::App { fact, response },
                None => Route::Driver(written(message)),
            }
        }
        _ => Route::Dropped,
    }
}

fn written(message: &Value) -> Written {
    if message["action"] != SEND_EVENT {
        return Written::Other;
    }
    match message["data"]["type"].as_str() {
        None => Written::Unreadable,
        Some(REDACTION) => Written::Redaction(redacted(&message["data"])),
        Some(_) => presence(message).map_or(Written::Other, Written::Presence),
    }
}

const SEND_EVENT: &str = "send_event";
const REDACTION: &str = "m.room.redaction";

/// L'événement visé par une suppression. Le pilote ne le lit que dans le contenu, et
/// ne tient alors compte ni d'un délai, ni d'une clé d'état : une suppression
/// « différée » partirait tout de suite. Tout ce qui n'est pas la forme simple est
/// donc refusé. Il ignore `room_id` : il n'écrit que dans le salon de l'appel.
fn redacted(data: &Value) -> Option<String> {
    let known =
        |(name, value): (&String, &Value)| matches!(name.as_str(), "type" | "content" | "room_id") || value.is_null();
    data.as_object()?.iter().all(known).then(|| data["content"]["redacts"].as_str().map(str::to_owned))?
}

/// L'événement que le pilote vient d'envoyer pour la page. Ni un état du salon, ni
/// une suppression : la page n'a pas à revenir dessus.
fn sent(answer: &Value) -> Option<String> {
    let data = &answer["data"];
    let counts = answer["api"] == "fromWidget"
        && answer["action"] == SEND_EVENT
        && data["state_key"].is_null()
        && data["type"] != REDACTION;
    counts.then(|| answer["response"]["event_id"].as_str().map(str::to_owned))?
}

/// La présence que ce message écrit, s'il en écrit une. Un départ programmé
/// (`delay`) n'est pas encore un départ.
fn presence(message: &Value) -> Option<Presence> {
    const FORMS: &[&str] = &[CALL_MEMBER, "org.matrix.msc4143.rtc.member", "m.rtc.member"];
    let data = &message["data"];
    let written = message["action"] == SEND_EVENT && data["type"].as_str().is_some_and(|form| FORMS.contains(&form));
    let enters = data["content"].as_object().is_some_and(|content| !content.is_empty());
    (written && (enters || data.get("delay").is_none_or(Value::is_null))).then(|| Presence {
        request: message["requestId"].as_str().unwrap_or_default().to_owned(),
        key: data["state_key"].as_str().map(str::to_owned),
        enters,
    })
}

/// Un refus du pilote, dans le journal : l'action et l'erreur. Jamais le contenu
/// d'un message, qui porte des jetons et des clés d'appel.
fn note_failure(message: &Value) {
    if let Some(error) = message["response"].get("error") {
        let short = |text: &Value, most: usize| -> String {
            text.as_str().unwrap_or("?").chars().filter(|c| !c.is_control()).take(most).collect()
        };
        tracing::warn!("appel : {} refusé : {}", short(&message["action"], 80), short(&error["message"], 200));
    }
}

// ------------------------------------------------------ l'onglet ouvert

struct Call {
    room: Room,
    widget_id: String,
    handle: Arc<WidgetDriverHandle>,
    tasks: Vec<tauri::async_runtime::JoinHandle<()>>,
    order: Order,
    progress: Progress,
}

/// L'appel ouvert, s'il y en a un : un seul à la fois, un micro, une caméra.
static CALL: Mutex<Option<Call>> = Mutex::new(None);

/// Ce que « Rejoindre » a donné.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(tag = "suite", rename_all = "camelCase")]
pub enum Joining {
    /// L'onglet d'appel est ouvert.
    Ouvert,
    /// Rien n'est ouvert : des participants passent par un autre service d'appel
    /// que celui du compte, et la personne doit le savoir avant d'entrer. Le nombre
    /// seulement.
    AutreService { participants: usize },
    /// Rien n'est ouvert : un appel l'est déjà, dans un autre salon.
    DejaOuvert,
}

/// Rejoint l'appel de ce salon, dans un onglet de la fenêtre. C'est le seul geste
/// qui lit le serveur d'appel. `dark` : le thème du chat. `anyway` : la personne a
/// été prévenue qu'elle ne verra pas certains participants, et entre quand même.
pub async fn join(
    app: AppHandle,
    service: Arc<MatrixService>,
    room_id: String,
    dark: bool,
    anyway: bool,
) -> Result<Joining, String> {
    let fail = |error: anyhow::Error| format!("{error:#}");
    if !HERE {
        return Err("Les appels de groupe ne se rejoignent que dans Alpaga pour Mac.".into());
    }
    reglage::current(&app).require(CALL_TAB.key)?;
    if let Some(call) = CALL.lock().unwrap().as_ref() {
        if call.room.room_id() != room_id.as_str() {
            return Ok(Joining::DejaOuvert);
        }
        coque::activate(&app, CALL_TAB.key);
        return Ok(Joining::Ouvert);
    }
    let root = app.path().resource_dir().map_err(|e| e.to_string())?.join(ecran::FOLDER);
    if !root.join("index.html").is_file() {
        return Err("L’écran d’appel n’est pas dans cette version d’Alpaga.".into());
    }

    // Le réseau de la page se lit avant de l'ouvrir. Sans lui, pas d'onglet : il
    // n'y a pas de page ouverte à tout le réseau en repli.
    let service_url = service.call_token_service(&room_id).await.map_err(fail)?;
    let service_host = token_service(&service_url)?;
    if !anyway {
        let participants = service.call_elsewhere(&room_id, &service_url).await.map_err(fail)?;
        if participants > 0 {
            return Ok(Joining::AutreService { participants });
        }
    }
    let video = service.call_server(&room_id, &service_url).await.map_err(|error| {
        tracing::warn!("appel : serveur d'appel non lu : {error:#}");
        "Le serveur d’appel n’a pas pu être lu\u{a0}: l’appel ne s’ouvre pas. Réessayez dans un instant.".to_owned()
    })?;
    let hosts = hosts(&service_host, &video)?;
    tracing::info!(
        "appel : réseau de la page limité à {}",
        hosts.iter().map(Host::source).collect::<Vec<_>>().join(", ")
    );

    let page = format!("{}/index.html", CALL_TAB.origin());
    let prepared = service.element_call(&room_id, &page, &app.config().identifier, dark).await.map_err(fail)?;
    let (widget_id, handle) = (prepared.widget_id, Arc::new(prepared.handle));
    {
        let mut guard = CALL.lock().unwrap();
        if guard.is_some() {
            return Ok(Joining::DejaOuvert);
        }
        *guard = Some(Call {
            room: prepared.room.clone(),
            widget_id: widget_id.clone(),
            handle: handle.clone(),
            tasks: Vec::new(),
            order: Order::default(),
            progress: Progress::default(),
        });
    }

    let opening = Opening {
        integration: &CALL_TAB,
        url: prepared.url.to_string(),
        bridge: BRIDGE,
        hosts,
        root: Some(root),
        generated: ecran::files(&service_url),
        behaviour: behaviour(),
    };
    if let Err(error) = coque::open(&app, opening) {
        take(&widget_id);
        return match error {
            OpenError::AlreadyOpen => Ok(Joining::DejaOuvert),
            error => Err(format!("L’onglet d’appel ne s’est pas ouvert\u{a0}: {error}")),
        };
    }
    tell(&app);

    // Du pilote à la page.
    let to_page = tauri::async_runtime::spawn({
        let (app, widget_id) = (app.clone(), widget_id.clone());
        async move {
            while let Some(message) = handle.recv().await {
                if !from_driver(&app, &widget_id, &message) {
                    break;
                }
            }
        }
    });
    // Le pilote : il vit tant que l'onglet est là. S'il s'arrête avant, la page n'est
    // plus reliée au salon : l'appel se ferme.
    let driver = tauri::async_runtime::spawn({
        let (app, widget_id) = (app.clone(), widget_id.clone());
        async move {
            let result = prepared.driver.run(prepared.room, prepared.permissions).await;
            tracing::info!("appel : pilote arrêté ({})", if result.is_ok() { "fin normale" } else { "erreur" });
            finish(&app, &widget_id);
        }
    });
    let mut guard = CALL.lock().unwrap();
    match guard.as_mut().filter(|call| call.widget_id == widget_id) {
        Some(call) => call.tasks = vec![to_page, driver],
        // Onglet déjà refermé.
        None => {
            to_page.abort();
            driver.abort();
        }
    }
    Ok(Joining::Ouvert)
}

/// L'appel de ce widget, retiré : il n'y en a plus d'ouvert.
fn take(widget_id: &str) -> Option<Call> {
    CALL.lock().unwrap().take_if(|call| call.widget_id == widget_id)
}

/// Change l'appel ouvert, puis fait ce qui en découle, sans tenir le verrou.
fn update(app: &AppHandle, widget_id: &str, change: impl FnOnce(&mut Call) -> Next) {
    let next = {
        let mut guard = CALL.lock().unwrap();
        let Some(call) = guard.as_mut().filter(|call| call.widget_id == widget_id) else { return };
        change(call)
    };
    match next {
        Next::Nothing => {}
        Next::Tell => tell(app),
        Next::Close => finish(app, widget_id),
    }
}

/// Dit à la coque où en est l'appel.
fn tell(app: &AppHandle) {
    let status = CALL.lock().unwrap().as_ref().map(|call| call.progress.describe());
    if let Some(status) = status {
        coque::status(app, CALL_TAB.key, status);
    }
}

/// Envoie un message de l'API des widgets à la page. Faux si elle n'est plus là.
fn post(app: &AppHandle, message: &str) -> bool {
    // Un texte JSON est aussi une expression JavaScript.
    coque::eval(app, CALL_TAB.key, format!("window.postMessage({message}, '*')"))
}

/// Un message du pilote, pour la page. Faux si elle n'est plus là.
fn from_driver(app: &AppHandle, widget_id: &str, raw: &str) -> bool {
    if let Ok(message) = serde_json::from_str::<Value>(raw)
        && let Some(response) = message.get("response")
    {
        note_failure(&message);
        let accepted = response.get("error").is_none();
        let request = message["requestId"].as_str().unwrap_or_default();
        update(app, widget_id, |call| {
            call.progress.sent.extend(sent(&message));
            call.progress.answered(request, accepted)
        });
    }
    post(app, raw)
}

/// Un message de la page : pour l'app, ou pour le pilote.
fn from_page(app: &AppHandle, widget_id: &str, raw: &str) {
    let Ok(mut message) = serde_json::from_str::<Value>(raw) else { return };
    match route(widget_id, &message) {
        Route::Dropped => {}
        Route::HungUp => update(app, widget_id, |call| call.progress.hear(Fact::HungUp)),
        Route::App { fact, response } => {
            message["response"] = response;
            post(app, &message.to_string());
            if let Some(fact) = fact {
                update(app, widget_id, |call| call.progress.hear(fact));
            }
        }
        Route::Driver(written) => {
            let mut gate = Gate::Send;
            update(app, widget_id, |call| {
                gate = call.progress.gate(written, call.room.has_active_room_call());
                if gate == Gate::Send {
                    // Ce qu'on a lu, réécrit : le pilote ne peut pas y lire autre chose.
                    call.handle.send(message.to_string());
                }
                Next::Nothing
            });
            match gate {
                Gate::Send => {}
                // Sans réponse, la page resterait en attente.
                Gate::Refuse(why) => {
                    message["response"] = refusal(why);
                    note_failure(&message);
                    post(app, &message.to_string());
                }
                Gate::Launches => {
                    tracing::warn!("appel : l'appel est fini, la page n'en lance pas un autre");
                    coque::request_close(app, CALL_TAB.key, coque::Close::Page, "appel fini avant d'y entrer");
                }
            }
        }
    }
}

/// Une réponse d'erreur, de la même forme que celles du pilote.
fn refusal(why: &str) -> Value {
    json!({ "error": { "message": why } })
}

/// Fin de l'appel : la vue est détruite, donc le micro et la caméra relâchés, puis
/// le moteur retire du salon les présences du compte qui y seraient encore.
fn finish(app: &AppHandle, widget_id: &str) {
    let Some(call) = take(widget_id) else { return };
    tracing::info!("appel : fin (présences à retirer par le moteur : {})", call.progress.seats.len());
    coque::close(app, CALL_TAB.key);
    let service = app.state::<Arc<MatrixService>>().inner().clone();
    tauri::async_runtime::spawn(async move {
        leave(&service, &call).await;
        // Le pilote s'arrête après le départ : ses derniers envois sont partis.
        for task in call.tasks {
            task.abort();
        }
    });
}

async fn leave(service: &MatrixService, call: &Call) {
    for key in &call.progress.seats {
        if let Err(error) = service.call_leave(call.room.room_id().as_str(), key).await {
            tracing::warn!("appel : présence non retirée : {error:#}");
        }
    }
}

/// Le serveur nommé par un refus de la politique de contenu, si c'en est un que la
/// page a voulu joindre : la directive du réseau, vers `https` ou `wss`. Les
/// protocoles de l'app (`ipc`, `tauri`) n'en sont pas.
fn server_refused(refusal: &str) -> Option<String> {
    Host::parse(refusal.strip_prefix("connect-src ")?).ok().map(|host| host.source())
}

/// Ce que l'app fait de l'onglet d'appel.
struct CallTab;

pub fn behaviour() -> Arc<dyn Behaviour> {
    Arc::new(CallTab)
}

/// Le widget de l'appel ouvert.
fn open_widget() -> Option<String> {
    CALL.lock().unwrap().as_ref().map(|call| call.widget_id.clone())
}

impl Behaviour for CallTab {
    fn message(&self, app: &AppHandle, message: Message) {
        let Some(widget_id) = open_widget() else { return };
        match message.genre {
            WIDGET => {
                let mut ready = Vec::new();
                update(app, &widget_id, |call| {
                    ready = call.order.push(message.rang, message.contenu);
                    Next::Nothing
                });
                for message in ready {
                    from_page(app, &widget_id, &message);
                }
            }
            REFUSAL => {
                if let Some(server) = server_refused(&message.contenu) {
                    tracing::warn!("appel : serveur refusé à la page : {server}");
                    update(app, &widget_id, |call| call.progress.refused());
                }
            }
            _ => {}
        }
    }

    /// Raccroche : la page retire sa présence du salon et quitte le serveur vidéo.
    /// L'onglet se ferme dès que c'est fait, deux secondes plus tard au plus.
    fn closing(&self, app: &AppHandle, why: &str) {
        let Some(widget_id) = open_widget() else { return };
        tracing::info!("appel : on raccroche ({why})");
        let hangup = json!({
            "api": "toWidget",
            "widgetId": widget_id,
            "requestId": HANGUP_REQUEST,
            "action": ecran::HANGUP,
            "data": {},
        });
        post(app, &hangup.to_string());
    }

    /// La vue est détruite, avec ou sans réponse de la page.
    fn closed(&self, app: &AppHandle) {
        if let Some(widget_id) = open_widget() {
            finish(app, &widget_id);
        }
    }

    /// On quitte l'app pendant un appel : le moteur retire lui-même la présence du
    /// salon, la page n'ayant plus le temps de le faire.
    fn exit(&self, app: &AppHandle) {
        let Some(call) = CALL.lock().unwrap().take() else { return };
        let service = app.state::<Arc<MatrixService>>().inner().clone();
        tauri::async_runtime::block_on(async move {
            let _ = tokio::time::timeout(CALL_TAB.closing, leave(&service, &call)).await;
        });
    }

    /// L'onglet ne reste pas sans page : il ne s'épingle pas.
    fn empty(&self, _app: &AppHandle) -> Pending<EmptyState> {
        Box::pin(async { EmptyState { phrase: CALL_TAB.empty.phrase.into(), actions: Vec::new() } })
    }

    fn act(&self, _app: &AppHandle, _action: String, _dark: bool) -> Pending<Result<Followup, String>> {
        Box::pin(async { Err(NO_CALL.into()) })
    }
}
