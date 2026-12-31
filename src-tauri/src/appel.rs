//! L'appel de groupe dans un onglet (#1161) : ce que la coque d'onglets
//! (`coque.rs`) lui accorde, et ce que l'app fait de cet onglet.
//!
//! La page qui montre l'appel est la nôtre, et elle est traitée comme une page
//! étrangère : elle embarque des bibliothèques tierces. Elle ne reçoit que ce
//! que dit sa déclaration ([`CALL_TAB`]) : le micro, la caméra, et trois adresses
//! lues avant l'ouverture. Ce qu'elle lit et envoie dans le salon passe par le
//! pilote de widget du SDK, avec les droits de `matrix/appel/droits.rs`.
//!
//! - **On rejoint, on ne lance pas.** Rien ne s'ouvre sans appel en cours ; et une
//!   entrée de la page ne part que si le serveur montre à cet instant quelqu'un
//!   d'autre dans l'appel, ou notre présence qu'elle ne fait que redire
//!   ([`Progress::writes`]).
//! - **Un salon chiffré seulement.** En clair, ou de chiffrement encore inconnu,
//!   rien ne s'ouvre et rien ne part (`matrix/appel.rs`).
//! - **Fermer, c'est raccrocher.** Onglet fermé, fenêtre fermée, session finie, app
//!   quittée ou pilote arrêté : la vue est détruite, donc le micro et la caméra
//!   relâchés, en deux secondes au plus ; et le compte n'est plus dans l'appel.
//!
//! Ce qui est propre à cette page est dans `appel/page.rs` et `matrix/appel/page.rs`.
//! Le reste sert à tout écran qui parle l'« API des widgets » de Matrix.
//!
//! **Éteint par défaut** (ADR 0002) : sur Mac, l'onglet est au registre de la coque
//! (`coque/registre.rs`), réservé. Sans sa clé dans le fichier du poste, ni case
//! dans les réglages, ni onglet, et [`join`] refuse.

#[cfg(test)]
mod banc;
#[cfg(test)]
mod essais;
mod page;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::Duration,
};

use matrix_sdk::{HttpError, Room, ruma, widget::WidgetDriverHandle};
use page as ecran;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    sync::{Notify, mpsc},
    time::Instant,
};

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
        appel::{
            CALL_MEMBER, CallNow, NO_CALL,
            appareils::{Devices, Discarded, Inbox, Judged},
            arrivants::{ARRIVAL_REQUEST, Arrivals},
            call_now, call_presence, own_member_key,
        },
    },
};

/// La première version de macOS où un appel a été vu en vrai. En dessous, comme hors du Mac, rien
/// n'est proposé, et le bandeau mène à Tchap web. À abaisser quand une version plus ancienne aura
/// été essayée.
const MACOS_MIN: isize = 27;

/// Un appel se rejoint-il sur ce système ? `macos` : sa version majeure, ou rien hors du Mac.
fn opens_on(macos: Option<isize>) -> bool {
    macos.is_some_and(|major| major >= MACOS_MIN)
}

/// Un appel se rejoint-il sur ce poste ?
pub fn here() -> bool {
    #[cfg(target_os = "macos")]
    let macos = Some(objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion().majorVersion);
    #[cfg(not(target_os = "macos"))]
    let macos = None;
    opens_on(macos)
}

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
    tab.reserved = true;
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

/// Temps laissé au serveur pour dire où en est l'appel.
const CHECK_DELAY: Duration = Duration::from_secs(10);

/// Les actions que le pilote du SDK connaît (`FromWidgetRequest`, dans
/// `matrix-sdk/src/widget/machine/from_widget.rs`) : les seules que le journal nomme.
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
    /// Les clés dont le serveur a accepté une entrée : la page peut y redire sa
    /// présence, tant que le serveur la montre et qu'aucun départ n'en est parti.
    held: BTreeSet<String>,
    /// Les départs partis et pas encore acceptés, par numéro de demande : la clé
    /// qu'ils libèrent.
    leaving: BTreeMap<String, String>,
    /// Les départs programmés que le serveur a rendus à la page pendant cet appel, par
    /// leur numéro : la clé qu'ils libéreraient.
    delayed: BTreeMap<String, Option<String>>,
    /// Où la file des demandes apprend les réponses du pilote : le numéro de la demande.
    heard: Option<mpsc::UnboundedSender<String>>,
    /// Notre dernière entrée neuve, dont on attend le retour à la page.
    returning: Option<Return>,
    /// Les destinataires pas relus d'un envoi de clés parti aux autres, par numéro de
    /// demande : à ajouter à la réponse du pilote.
    unread: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

/// Par où notre présence revient du serveur à la page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// Avec les messages du salon : la bibliothèque de la page n'en change pas l'état.
    Timeline,
    /// Avec l'état du salon : le seul chemin par lequel la page se voit entrée.
    State,
}

/// Le retour d'une entrée neuve à la page. Le journal en dit les durées depuis son envoi,
/// sans rien qui désigne le salon ni le compte.
#[derive(Debug)]
struct Return {
    request: String,
    key: String,
    since: Instant,
    /// L'événement que le serveur dit avoir accepté.
    accepted: Option<String>,
    /// Les présences sous notre clé que le pilote a portées à la page : le chemin,
    /// l'événement, le temps mis.
    seen: Vec<(Way, String, Duration)>,
    /// Les chemins dont la durée est déjà au journal.
    noted: Vec<Way>,
}

impl Return {
    /// Écrit au journal les chemins par lesquels l'événement accepté est revenu.
    fn note(&mut self) {
        for (way, event, after) in &self.seen {
            if self.accepted.as_ref() != Some(event) || self.noted.contains(way) {
                continue;
            }
            self.noted.push(*way);
            let by = match way {
                Way::Timeline => "la chronologie",
                Way::State => "l'état",
            };
            tracing::info!("appel : entrée : notre présence vue par {by} en {} ms", after.as_millis());
        }
    }

    /// L'événement accepté, tant que la page ne l'a pas reçu dans l'état du salon.
    fn missing(&self) -> Option<&str> {
        let accepted = self.accepted.as_deref()?;
        let known = self.seen.iter().any(|(way, event, _)| *way == Way::State && event == accepted);
        (!known).then_some(accepted)
    }
}

/// Ce que devient une demande de la page au pilote.
#[derive(Debug, PartialEq, Eq)]
enum Gate {
    Send,
    /// Elle ne part pas, et la page reçoit cette erreur.
    Refuse(&'static str),
    /// Elle lancerait un appel : elle ne part pas, et la page apprend qu'il est terminé.
    Launches,
}

impl Progress {
    fn hear(&mut self, fact: Fact) -> Next {
        match fact {
            Fact::Joined => self.stage = Stage::Joined,
            Fact::Left => (self.stage, self.microphone) = (Stage::Left, None),
            Fact::Microphone(open) => self.microphone = Some(open),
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

    /// Une demande de la page, avant le pilote. `now` : ce que le serveur dit de
    /// l'appel, lu pour une entrée seulement.
    fn gate(&mut self, written: Written, now: &CallNow) -> Gate {
        match written {
            Written::Other | Written::Keys => Gate::Send,
            // On n'arrive à l'onglet que si le serveur a montré un appel, et un événement
            // d'état ne disparaît pas, il se vide : sans aucun, la lecture est ratée.
            Written::Presence(presence) if presence.enters && now.seen.events == 0 => Gate::Refuse(UNREAD),
            Written::Presence(presence) if self.writes(&presence, now) => Gate::Send,
            Written::Presence(_) => Gate::Launches,
            Written::Delayed { request, id, now } => match self.delayed.get(&id) {
                // Le numéro finit dans l'adresse de la demande : jamais un texte de la page.
                None => Gate::Refuse("Alpaga ne connaît pas ce départ programmé."),
                Some(key) => {
                    if let Some(key) = key.clone().filter(|_| now) {
                        self.leaving.insert(request, key);
                    }
                    Gate::Send
                }
            },
            // Elle partirait plus tard, l'appel peut-être fini.
            Written::DelayedEntry => Gate::Refuse("Alpaga n’envoie pas d’entrée programmée."),
            Written::Unreadable => Gate::Refuse("Alpaga ne sait pas lire cet envoi."),
        }
    }

    /// La page écrit une présence. Faux : elle ne part pas, car elle lancerait un
    /// appel. `now` : ce que le serveur dit de l'appel à cet instant.
    ///
    /// Une entrée ne passe que s'il y a quelqu'un d'autre dans l'appel, ou si elle
    /// redit une présence que le serveur a acceptée et qu'il montre encore. Notre
    /// seule présence, laissée par un appel d'avant, ne suffit pas ; et un départ
    /// programmé, que le serveur exécute sans nous le dire, se voit à sa lecture.
    fn writes(&mut self, presence: &Presence, now: &CallNow) -> bool {
        let Presence { request, key, enters } = presence.clone();
        if !enters {
            if let Some(key) = key {
                self.leaving.insert(request, key);
            }
            return true;
        }
        if self.launches(presence, now) {
            return false;
        }
        // On y entre de nouveau : un départ d'avant, resté sans réponse, ne la lâche plus.
        self.leaving.retain(|_, gone| Some(gone.as_str()) != key.as_deref());
        self.seats.extend(key);
        true
    }

    /// Cette entrée lancerait-elle un appel, d'après ce que dit `now` ? Déjà entrée, la
    /// page redit sa présence de temps en temps, même restée seule : ce n'en est pas un.
    fn launches(&self, presence: &Presence, now: &CallNow) -> bool {
        presence.enters && !now.others && !self.again(presence.key.as_deref(), now)
    }

    /// Cette entrée redit-elle une présence qu'on tient encore ? Un départ parti la
    /// lâche, avant même sa réponse : ce que le serveur montre peut dater d'avant lui.
    fn again(&self, key: Option<&str>, now: &CallNow) -> bool {
        key.is_some_and(|key| {
            self.held.contains(key) && now.ours.contains(key) && !self.leaving.values().any(|gone| gone == key)
        })
    }

    /// Une entrée neuve part : on suit son retour.
    fn awaits(&mut self, request: String, key: String) {
        let (accepted, seen, noted) = (None, Vec::new(), Vec::new());
        self.returning = Some(Return { request, key, since: Instant::now(), accepted, seen, noted });
    }

    /// La réponse du pilote à un envoi de clés : les destinataires qu'on n'a pas pu relire
    /// s'ajoutent à ses manqués, et la page leur renvoie la clé. Une réponse en erreur les
    /// fait déjà tous renvoyer. Vrai quand la réponse a changé.
    fn add_unread(&mut self, message: &mut Value) -> bool {
        if message.get("response").is_none() {
            return false;
        }
        let Some(unread) = message["requestId"].as_str().and_then(|id| self.unread.remove(id)) else { return false };
        let response = &mut message["response"];
        if response.get("error").is_some() {
            return false;
        }
        for (user, devices) in unread {
            let missed = &mut response["failures"][user.as_str()];
            match missed.as_array_mut() {
                Some(list) => list.extend(devices.into_iter().map(Value::from)),
                None => *missed = json!(devices),
            }
        }
        true
    }

    /// Un message du pilote pour la page : la réponse à une de ses demandes, ou des
    /// événements du salon.
    fn driver_says(&mut self, message: &Value) -> Next {
        if message.get("response").is_some() {
            return self.answered(message);
        }
        self.shows(message);
        Next::Nothing
    }

    /// Le pilote porte des événements à la page : notre présence y est-elle ?
    fn shows(&mut self, message: &Value) {
        let Some(returning) = &mut self.returning else { return };
        let (way, events) = match message["action"].as_str() {
            Some(SEND_EVENT) => (Way::Timeline, std::slice::from_ref(&message["data"])),
            Some(UPDATE_STATE) => (Way::State, message["data"]["state"].as_array().map_or(&[][..], Vec::as_slice)),
            _ => return,
        };
        for event in events {
            if event["type"] == CALL_MEMBER
                && event["state_key"] == returning.key.as_str()
                && let Some(id) = event["event_id"].as_str()
            {
                returning.seen.push((way, id.to_owned(), returning.since.elapsed()));
            }
        }
        returning.note();
    }

    /// La réponse à l'entrée suivie : l'événement que le serveur a accepté, ou rien à
    /// attendre.
    fn returns(&mut self, answer: &Value) {
        let Some(returning) = &mut self.returning else { return };
        if answer["requestId"].as_str() != Some(&returning.request) {
            return;
        }
        let Some(event) = answer["response"]["event_id"].as_str() else {
            self.returning = None;
            return;
        };
        let after = returning.since.elapsed().as_millis();
        tracing::info!("appel : entrée : réponse du serveur en {after} ms");
        returning.accepted = Some(event.to_owned());
        returning.note();
    }

    /// La clé et l'événement d'une entrée acceptée que la page n'a pas encore reçue dans
    /// l'état du salon.
    fn missing(&self) -> Option<(String, String)> {
        let returning = self.returning.as_ref()?;
        Some((returning.key.clone(), returning.missing()?.to_owned()))
    }

    /// Le pilote a répondu à une demande de la page : sa réponse recopie la demande.
    fn answered(&mut self, answer: &Value) -> Next {
        let next = self.settle(answer);
        self.returns(answer);
        // Une fois l'appel à jour : la file juge la demande suivante sur ce qu'il dit.
        if let (Some(heard), Some(id)) = (&self.heard, answer["requestId"].as_str()) {
            let _ = heard.send(id.to_owned());
        }
        next
    }

    fn settle(&mut self, answer: &Value) -> Next {
        let accepted = answer["response"].get("error").is_none();
        let refused = refused_for_sure(&answer["response"]);
        // Le serveur ne donne ce numéro qu'à un envoi programmé, donc à un départ.
        if answer["action"] == SEND_EVENT
            && let Some(id) = answer["response"]["delay_id"].as_str()
        {
            self.delayed.insert(id.to_owned(), answer["data"]["state_key"].as_str().map(str::to_owned));
        }
        let written = presence(answer);
        if let Some(Presence { key: Some(key), enters: true, .. }) = written {
            if accepted {
                // Un refus arrivé entre-temps a pu l'oublier.
                self.seats.insert(key.clone());
                self.held.insert(key);
            } else if refused && !self.held.contains(&key) {
                // Elle n'est pas entrée : rien à retirer en fin d'appel.
                self.seats.remove(&key);
            }
        }
        let id = answer["requestId"].as_str().unwrap_or_default();
        let Some(key) = self.leaving.get(id).cloned() else { return Next::Nothing };
        // Refusé à coup sûr, le départ n'a pas eu lieu : la place est toujours tenue.
        // Sans le savoir, elle reste lâchée, et la présence à retirer.
        if accepted || refused {
            self.leaving.remove(id);
        }
        if accepted {
            self.seats.remove(&key);
            self.held.remove(&key);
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
    /// Des messages d'appareil à appareil : leurs destinataires se jugent.
    Keys,
    Presence(Presence),
    /// Une entrée que le serveur n'enverrait que plus tard.
    DelayedEntry,
    /// Un départ programmé que la page relance, annule, ou fait partir tout de suite
    /// (`now`).
    Delayed {
        request: String,
        id: String,
        now: bool,
    },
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
        // La réponse à un message du moteur : le pilote n'a rien demandé.
        (Some("toWidget"), true)
            if [BACK_REQUEST, DISCARD_REQUEST, ARRIVAL_REQUEST].iter().any(|own| message["requestId"] == *own) =>
        {
            Route::Dropped
        }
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
    if message["action"] == UPDATE_DELAYED {
        // Un texte, et rien d'autre : le pilote lit aussi un tableau à la place.
        return match (message["data"]["delay_id"].as_str(), message["data"]["action"].as_str()) {
            (Some(id), Some(action)) => Written::Delayed {
                request: message["requestId"].as_str().unwrap_or_default().to_owned(),
                id: id.to_owned(),
                now: action == "send",
            },
            _ => Written::Unreadable,
        };
    }
    if message["action"] == SEND_TO_DEVICE {
        // Des objets, et rien d'autre : le pilote lit aussi un tableau à la place.
        return match message["data"]["messages"].as_object() {
            Some(users) if users.values().all(Value::is_object) => Written::Keys,
            _ => Written::Unreadable,
        };
    }
    if message["action"] != SEND_EVENT {
        return Written::Other;
    }
    if message["data"]["type"].as_str().is_none() {
        return Written::Unreadable;
    }
    match presence(message) {
        Some(Presence { enters: true, .. }) if !message["data"]["delay"].is_null() => Written::DelayedEntry,
        Some(presence) => Written::Presence(presence),
        None => Written::Other,
    }
}

const SEND_EVENT: &str = "send_event";
const UPDATE_STATE: &str = "update_state";
/// La demande par laquelle le moteur remet à la page sa présence, à la place du pilote.
const BACK_REQUEST: &str = "alpaga-presence";
/// Le numéro des messages du moteur sur les clés écartées.
const DISCARD_REQUEST: &str = "alpaga-ecart";
const SEND_TO_DEVICE: &str = "send_to_device";
const UPDATE_DELAYED: &str = "org.matrix.msc4157.update_delayed_event";

/// La présence que ce message écrit, s'il en écrit une. Un départ programmé
/// (`delay`) n'est pas encore un départ.
fn presence(message: &Value) -> Option<Presence> {
    const FORMS: &[&str] = &[CALL_MEMBER, "m.call.member", "org.matrix.msc4143.rtc.member", "m.rtc.member"];
    let data = &message["data"];
    let written = message["action"] == SEND_EVENT && data["type"].as_str().is_some_and(|form| FORMS.contains(&form));
    let enters = data["content"].as_object().is_some_and(|content| !content.is_empty());
    (written && (enters || data.get("delay").is_none_or(Value::is_null))).then(|| Presence {
        request: message["requestId"].as_str().unwrap_or_default().to_owned(),
        key: data["state_key"].as_str().map(str::to_owned),
        enters,
    })
}

/// Un refus, dans le journal : l'action et le code d'erreur du serveur. Aucun texte de
/// la page, qui choisit l'action et que le message d'erreur peut citer ; ni le contenu
/// d'une demande, qui porte des jetons et des clés d'appel.
fn note_failure(message: &Value) {
    let Some(error) = message["response"].get("error") else { return };
    let action = message["action"].as_str().and_then(|action| DRIVER_ACTIONS.iter().find(|known| **known == action));
    let server = &error["matrix_api_error"];
    let code = server["response"]["errcode"].as_str().filter(|code| is_code(code));
    tracing::warn!(
        "appel : {} refusé (HTTP {}, {})",
        action.copied().unwrap_or("action inconnue"),
        server["http_status"].as_u64().map_or_else(|| "?".to_owned(), |status| status.to_string()),
        code.unwrap_or("sans code"),
    );
}

// ------------------------------------------------------ ce qui se dit d'une erreur

// Une erreur du SDK cite l'adresse de sa demande, qui porte le salon et le compte :
// ni le journal ni l'écran ne la recopient.

/// Cette erreur est-elle du SDK ? Alors, la réponse du serveur, s'il en a donné une.
fn from_sdk<'a>(error: &'a (dyn std::error::Error + 'static)) -> Option<Option<&'a ruma::api::error::Error>> {
    if let Some(error) = error.downcast_ref::<matrix_sdk::Error>() {
        return Some(error.as_client_api_error());
    }
    error.downcast_ref::<HttpError>().map(HttpError::as_client_api_error)
}

/// Ce que le journal dit d'une erreur : du SDK, le statut et le code du serveur ;
/// sinon nos phrases, qui ne citent rien.
fn cause(error: &anyhow::Error) -> String {
    match error.chain().find_map(from_sdk) {
        None => error.to_string(),
        Some(None) => "échange avec le serveur raté".to_owned(),
        Some(Some(answer)) => {
            let code = answer.error_kind().map(|kind| kind.errcode().to_string()).filter(|code| is_code(code));
            format!("HTTP {}, {}", answer.status_code.as_u16(), code.as_deref().unwrap_or("sans code"))
        }
    }
}

/// La phrase montrée à la personne : la nôtre, sans la cause.
fn shown(error: &anyhow::Error) -> String {
    match error.chain().next().and_then(from_sdk) {
        None => error.to_string(),
        Some(_) => "L’appel n’a pas pu s’ouvrir.".to_owned(),
    }
}

/// Un code d'erreur Matrix, et non un texte libre.
fn is_code(code: &str) -> bool {
    code.len() <= 64 && code.chars().all(|c| c.is_ascii_uppercase() || c == '_')
}

// ------------------------------------------------------ l'onglet ouvert

struct Call {
    room: Room,
    widget_id: String,
    handle: Arc<WidgetDriverHandle>,
    tasks: Vec<tauri::async_runtime::JoinHandle<()>>,
    order: Order,
    progress: Progress,
    /// Les messages de la page qui attendent leur tour, dans l'ordre.
    outbox: mpsc::UnboundedSender<Queued>,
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
    /// Rien n'est ouvert : le serveur du compte n'annonce aucun service d'appel
    /// que Alpaga connaisse.
    SansService,
}

/// Ce que le chat sait de l'appel ouvert : son salon, et si l'on y est entré.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Current {
    pub room_id: String,
    pub joined: bool,
}

/// L'événement qui le dit au chat : [`Current`], ou rien quand il n'y a plus d'appel.
const EVENT: &str = "appel";

fn current() -> Option<Current> {
    CALL.lock()
        .unwrap()
        .as_ref()
        .map(|call| Current { room_id: call.room.room_id().to_string(), joined: call.progress.stage == Stage::Joined })
}

fn publish(app: &AppHandle) {
    let _ = app.emit(EVENT, current());
}

#[tauri::command]
pub async fn call_join(
    app: AppHandle,
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
    anyway: bool,
) -> Result<Joining, String> {
    join(app, service.inner().clone(), room_id, anyway).await
}

/// Quitte l'appel ouvert : avant d'en rejoindre un autre.
#[tauri::command]
pub async fn call_hang_up(app: AppHandle) {
    hang_up(&app).await;
}

/// L'appel ouvert, pour une page du chat qui arrive après son événement.
#[tauri::command]
pub fn call_current() -> Option<Current> {
    current()
}

/// Rejoint l'appel de ce salon, dans un onglet de la fenêtre. C'est le seul geste
/// qui lit le serveur d'appel. `anyway` : la personne a été prévenue qu'elle ne verra
/// pas certains participants, et entre quand même.
pub async fn join(
    app: AppHandle,
    service: Arc<MatrixService>,
    room_id: String,
    anyway: bool,
) -> Result<Joining, String> {
    let fail = |error: anyhow::Error| {
        tracing::warn!("appel : non ouvert : {}", cause(&error));
        shown(&error)
    };
    if !here() {
        return Err(format!(
            "Les appels de groupe ne se rejoignent que dans Alpaga pour Mac, à partir de macOS {MACOS_MIN}."
        ));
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

    // Avant tout onglet et toute demande au réseau.
    service.call_own_device().await.map_err(fail)?;

    // Le réseau de la page se lit avant de l'ouvrir. Sans lui, pas d'onglet : il
    // n'y a pas de page ouverte à tout le réseau en repli.
    let Some(service_url) = service.call_token_service(&room_id).await.map_err(fail)? else {
        tracing::warn!("appel : non ouvert : le serveur n'annonce aucun service d'appel");
        return Ok(Joining::SansService);
    };
    let service_host = token_service(&service_url)?;
    if !anyway {
        let participants = service.call_elsewhere(&room_id, &service_url).await.map_err(fail)?;
        if participants > 0 {
            return Ok(Joining::AutreService { participants });
        }
    }
    let video = service.call_server(&room_id, &service_url).await.map_err(|error| {
        tracing::warn!("appel : serveur d'appel non lu : {}", cause(&error));
        "Le serveur d’appel n’a pas pu être lu\u{a0}: l’appel ne s’ouvre pas. Réessayez dans un instant.".to_owned()
    })?;
    let hosts = hosts(&service_host, &video)?;
    tracing::info!(
        "appel : réseau de la page limité à {}",
        hosts.iter().map(Host::source).collect::<Vec<_>>().join(", ")
    );

    let page = format!("{}/index.html", CALL_TAB.origin());
    let prepared = service.call_page(&room_id, &page).await.map_err(fail)?;
    let (widget_id, handle) = (prepared.widget_id, Arc::new(prepared.handle));
    // Avant le pilote : les clés qu'il donnera à la page, le moteur les aura reçues aussi.
    let keys = Inbox::new(prepared.room.clone());
    let arrivals = Arrivals::new(prepared.room.clone(), widget_id.clone());
    let (outbox, inbox) = mpsc::unbounded_channel();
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
            outbox,
        });
    }

    // Avant que la page ne lise le salon : un arrivant doit y être connu.
    // Raccrochée ou déconnectée pendant l'attente : la personne n'est plus dans cet appel,
    // aucun onglet ne s'ouvre.
    let Some(session_over) = service.call_follow(&widget_id, &prepared.room, || held(&widget_id)).await else {
        take(&widget_id);
        tracing::info!("appel : non ouvert : quitté pendant son ouverture");
        return Err("L’appel a été quitté pendant son ouverture.".into());
    };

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
        service.call_unfollow(&widget_id).await;
        return match error {
            OpenError::AlreadyOpen => Ok(Joining::DejaOuvert),
            error => Err(format!("L’onglet d’appel ne s’est pas ouvert\u{a0}: {error}")),
        };
    }
    tell(&app);

    // Du pilote à la page.
    let to_page = tauri::async_runtime::spawn({
        let (app, widget_id) = (app.clone(), widget_id.clone());
        relay(handle, keys, arrivals, move |message| from_driver(&app, &widget_id, message))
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
    // De la page au pilote : une demande à la fois, une entrée attendant le serveur.
    let tab = Tab { app: app.clone(), widget_id: widget_id.clone() };
    let from_page = tauri::async_runtime::spawn(to_driver(tab, inbox));
    // Toute fin de session raccroche. Posée en dernier : finie avant, elle est déjà dite.
    let session = tauri::async_runtime::spawn({
        let (app, widget_id) = (app.clone(), widget_id.clone());
        async move {
            // Rien ne s'envoie sur ce canal : il se ferme avec la session.
            let _ = session_over.await;
            tracing::info!("appel : session finie, on raccroche");
            finish(&app, &widget_id);
        }
    });
    let mut guard = CALL.lock().unwrap();
    match guard.as_mut().filter(|call| call.widget_id == widget_id) {
        Some(call) => call.tasks = vec![to_page, driver, from_page, session],
        // Onglet déjà refermé.
        None => {
            to_page.abort();
            driver.abort();
            from_page.abort();
            session.abort();
            // Raccroché entre l'attente et l'ouverture : l'onglet ne reste pas sans appel.
            if guard.is_none() {
                drop(guard);
                coque::close(&app, CALL_TAB.key);
            }
        }
    }
    Ok(Joining::Ouvert)
}

/// L'appel de ce widget est-il toujours celui qui est ouvert ?
fn held(widget_id: &str) -> bool {
    CALL.lock().unwrap().as_ref().is_some_and(|call| call.widget_id == widget_id)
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
    publish(app);
}

/// Envoie un message de l'API des widgets à la page. Faux si elle n'est plus là.
fn post(app: &AppHandle, message: &str) -> bool {
    // Un texte JSON est aussi une expression JavaScript.
    coque::eval(app, CALL_TAB.key, format!("window.postMessage({message}, '*')"))
}

/// Le pilote, côté page : ce qu'il a à lui dire, et ce qu'on lui répond à sa place.
trait Source: Send + Sync {
    fn next(&self) -> impl Future<Output = Option<String>> + Send;
    fn answer(&self, message: String);
}

impl Source for Arc<WidgetDriverHandle> {
    async fn next(&self) -> Option<String> {
        self.recv().await
    }

    fn answer(&self, message: String) {
        self.send(message);
    }
}

/// Clés d'appel en attente d'un verdict, au plus. Au-delà, la lecture du pilote attend
/// une place : rien n'est jeté.
const KEYS_WAITING: usize = 256;

/// Passe à la page ce que dit le pilote, tant que `deliver` la trouve là. Une clé d'appel
/// attend le verdict sur son appareil dans une file à part, dans l'ordre d'arrivée des
/// clés ; tout le reste passe tout de suite. Le pilote a une réponse vide dès que la clé
/// est dans la file ; écartée, elle ne va pas à la page, qui apprend seulement de qui elle
/// venait et pourquoi ([`discard_notice`]). Celle d'un compte pas encore membre attend à
/// part, sans retenir les autres ([`Inbox::receive`]) ; la file fermée, elle est jetée.
/// Après un message du pilote, l'adhésion qui manquerait à la page lui est remise ([`Arrivals`]),
/// sans retenir non plus les suivants.
async fn relay(driver: impl Source, mut keys: Inbox, mut arrivals: Arrivals, deliver: impl FnMut(&str) -> bool + Send) {
    let deliver = Mutex::new(deliver);
    let (queue, mut waiting) = mpsc::channel::<(String, Value)>(KEYS_WAITING);
    let (driver, deliver) = (&driver, &deliver);
    // Ce que la page a reçu du pilote, pour le filet des arrivants ; et ce qu'il lui a remis :
    // la liste des membres qu'il relit n'est dans aucune réponse de la synchronisation.
    let (shown, mut showing) = mpsc::unbounded_channel::<String>();
    let learnt = Notify::new();
    let learnt = &learnt;
    let others = async move {
        while let Some(raw) = driver.next().await {
            let Some(mut message) = key_for_page(&raw) else {
                if !deliver.lock().unwrap()(&raw) {
                    break;
                }
                let _ = shown.send(raw);
                continue;
            };
            if queue.send((raw, message["data"].clone())).await.is_err() {
                break;
            }
            // La réponse que la page donnera ensuite, le pilote ne l'attend plus : il
            // l'ignore.
            message["response"] = json!({});
            driver.answer(message.to_string());
        }
    };
    // Faux : la page n'est plus là.
    let hand = move |judged: Vec<Judged>| {
        judged.into_iter().all(|Judged { raw, data, verdict }| {
            let said = match verdict {
                Ok(()) => Some(raw),
                Err(why) => discard_notice(&raw, &data, why),
            };
            said.is_none_or(|said| deliver.lock().unwrap()(&said))
        })
    };
    let judged = async move {
        loop {
            let first = tokio::select! {
                first = waiting.recv() => match first {
                    Some(first) => Some(first),
                    None => return,
                },
                () = keys.stirred() => None,
                () = learnt.notified() => None,
            };
            let Some(first) = first else {
                if !hand(keys.release(None).await) {
                    return;
                }
                continue;
            };
            // Les clés arrivées pendant qu'on jugeait les précédentes.
            let mut batch = vec![first];
            while let Ok(next) = waiting.try_recv() {
                batch.push(next);
            }
            keys.read_ahead(batch.iter().map(|(_, data)| data)).await;
            for (raw, data) in batch {
                if !hand(keys.receive(raw, data).await) {
                    return;
                }
            }
        }
    };
    let followed = async move {
        while let Some(raw) = showing.recv().await {
            for said in arrivals.follow(&raw).await {
                if !deliver.lock().unwrap()(&said) {
                    return;
                }
                learnt.notify_one();
            }
        }
    };
    tokio::join!(others, judged, followed);
}

/// Ce que la page apprend d'une clé écartée, pour que la vignette ne reste pas en attente :
/// le compte, l'appareil que la clé annonce et un motif fermé. Rien de la clé elle-même.
fn discard_notice(raw: &str, data: &Value, why: Discarded) -> Option<String> {
    let motif = why.told()?;
    let widget_id = serde_json::from_str::<Value>(raw).ok()?.get("widgetId")?.clone();
    let notice = json!({
        "api": "toWidget",
        "widgetId": widget_id,
        "requestId": DISCARD_REQUEST,
        "action": ecran::DISCARDED,
        "data": {
            "user": data["sender"].as_str()?,
            "device": data["content"]["member"]["claimed_device_id"].as_str()?,
            "motif": motif,
        },
    });
    Some(notice.to_string())
}

/// La demande du pilote qui porte à la page un message d'appareil : une clé d'appel,
/// les droits n'en laissent pas passer d'autre.
fn key_for_page(raw: &str) -> Option<Value> {
    let message: Value = serde_json::from_str(raw).ok()?;
    let key = message["api"] == "toWidget" && message["action"] == SEND_TO_DEVICE && message.get("response").is_none();
    key.then_some(message)
}

/// Un message du pilote, pour la page. Faux si elle n'est plus là.
fn from_driver(app: &AppHandle, widget_id: &str, raw: &str) -> bool {
    let Ok(mut message) = serde_json::from_str::<Value>(raw) else { return post(app, raw) };
    note_failure(&message);
    let mut completed = false;
    update(app, widget_id, |call| {
        completed = call.progress.add_unread(&mut message);
        call.progress.driver_says(&message)
    });
    if completed { post(app, &message.to_string()) } else { post(app, raw) }
}

/// Un message de la page : pour l'app, ou pour le pilote.
fn from_page(app: &AppHandle, widget_id: &str, raw: &str) {
    let Ok(mut message) = serde_json::from_str::<Value>(raw) else { return };
    match route(widget_id, &message) {
        Route::Dropped => {}
        // À la suite : la réponse à « raccrocher » ne double pas le départ qui la précède.
        Route::HungUp => queue(app, widget_id, Queued::HungUp),
        Route::App { fact, response } => {
            message["response"] = response;
            post(app, &message.to_string());
            if let Some(fact) = fact {
                update(app, widget_id, |call| call.progress.hear(fact));
            }
        }
        Route::Driver(written) => queue(app, widget_id, Queued::Driver(message, written)),
    }
}

/// Un message de la page qui attend son tour : pour le pilote, ou la réponse à
/// « raccrocher ».
enum Queued {
    Driver(Value, Written),
    HungUp,
}

fn queue(app: &AppHandle, widget_id: &str, item: Queued) {
    update(app, widget_id, |call| {
        // La tâche ne s'arrête qu'avec l'appel : un envoi raté n'a plus de destinataire.
        let _ = call.outbox.send(item);
        Next::Nothing
    });
}

/// Ce que le serveur dit de l'appel, s'il faut le savoir pour juger cette demande :
/// une entrée. Une autre ne demande rien au réseau.
async fn call_state(room: &Room, written: &Written, patience: Duration) -> Result<CallNow, &'static str> {
    if !matches!(written, Written::Presence(Presence { enters: true, .. })) {
        return Ok(CallNow::default());
    }
    match tokio::time::timeout(patience, call_now(room)).await {
        Ok(Ok(now)) => Ok(now),
        _ => Err(UNREAD),
    }
}

/// Ce que le serveur dit de l'appel pour juger cette demande. Quand il n'y reste personne
/// (`launches`), il est relu avant de conclure ; sans seconde réponse, on ne sait pas.
async fn settled_state(
    room: &Room,
    written: &Written,
    patience: Patience,
    launches: impl FnOnce(&CallNow) -> bool,
) -> Result<CallNow, &'static str> {
    let now = call_state(room, written, patience.read).await?;
    if !matches!(written, Written::Presence(Presence { enters: true, .. })) || !launches(&now) {
        return Ok(now);
    }
    tokio::time::sleep(patience.again).await;
    call_state(room, written, patience.read).await
}

/// Avant de conclure qu'il n'y a plus personne, le serveur est relu après cette attente : une
/// présence retirée par son départ programmé se remet. matrix-js-sdk 45.4.0, quand il voit la
/// sienne manquer, rentre aussitôt, en deux demandes (départ programmé, puis présence), et
/// réessaie une demande perdue au bout de 3 s. D'ordinaire les deux lectures tiennent sous les
/// dix secondes que la page laisse à une réponse. Sur un serveur lent, chacune peut prendre
/// [`CHECK_DELAY`] : la page redemande alors, et la file garde l'ordre.
const AGAIN: Duration = Duration::from_secs(4);

/// Les patiences de la file.
#[derive(Clone, Copy, Debug)]
struct Patience {
    /// Au plus, pour la réponse du pilote à une demande : il n'en rend aucune quand le
    /// serveur a mis plus de dix secondes.
    answer: Duration,
    /// Passé ce temps, la réponse à une entrée est dite tardive.
    late: Duration,
    /// Au plus, pour lire les présences avant une entrée.
    read: Duration,
    /// Attendu avant la seconde lecture d'un appel où il ne reste personne.
    again: Duration,
    /// Au plus, pour relire notre présence après une entrée : la file attend.
    back: Duration,
}

/// Au plus, pour retirer les présences à la fin d'un appel.
const LEAVE_DELAY: Duration = Duration::from_secs(5);

const PATIENCE: Patience = Patience {
    answer: Duration::from_secs(12),
    late: Duration::from_secs(5),
    read: CHECK_DELAY,
    again: AGAIN,
    back: Duration::from_secs(3),
};

/// Ce que la file des demandes fait à l'app. Les essais la font tourner sans fenêtre.
trait Desk: Send + Sync {
    /// Le salon de l'appel, tant qu'il est ouvert.
    fn room(&self) -> Option<Room>;
    /// Change l'appel ouvert ; `handle` passe un message au pilote.
    fn update(&self, change: impl FnOnce(&mut Progress, &WidgetDriverHandle) -> Next);
    /// Envoie un message à la page.
    fn post(&self, message: &str);
    /// Ferme l'onglet : l'appel est fini.
    fn close(&self);
    fn patience(&self) -> Patience {
        PATIENCE
    }
}

/// L'onglet d'appel de ce widget.
struct Tab {
    app: AppHandle,
    widget_id: String,
}

impl Desk for Tab {
    fn room(&self) -> Option<Room> {
        CALL.lock().unwrap().as_ref().filter(|call| call.widget_id == self.widget_id).map(|call| call.room.clone())
    }

    fn update(&self, change: impl FnOnce(&mut Progress, &WidgetDriverHandle) -> Next) {
        update(&self.app, &self.widget_id, |call| change(&mut call.progress, &call.handle));
    }

    fn post(&self, message: &str) {
        post(&self.app, message);
    }

    fn close(&self) {
        coque::request_close(&self.app, CALL_TAB.key, coque::Close::Page, "appel fini avant d'y entrer");
    }
}

/// Les demandes parties au pilote et encore sans réponse.
struct Unanswered {
    heard: mpsc::UnboundedReceiver<String>,
    asked: Vec<String>,
}

impl Unanswered {
    /// La prochaine réponse avant cette échéance, retirée de l'attente. Aucune : on
    /// n'attend plus rien de ce qui reste.
    async fn next(&mut self, deadline: Instant) -> Option<String> {
        let Ok(Some(id)) = tokio::time::timeout_at(deadline, self.heard.recv()).await else { return None };
        if let Some(found) = self.asked.iter().position(|asked| *asked == id) {
            self.asked.remove(found);
        }
        Some(id)
    }

    /// Vrai quand plus rien n'attend ; faux si une réponse n'est pas venue à temps.
    async fn settle(&mut self, patience: Duration) -> bool {
        let deadline = Instant::now() + patience;
        while !self.asked.is_empty() {
            if self.next(deadline).await.is_none() {
                self.asked.clear();
                return false;
            }
        }
        true
    }

    /// Attend la réponse à cette demande. Faux : elle n'est pas venue à temps.
    async fn answer(&mut self, wanted: &str, patience: Duration) -> bool {
        let deadline = Instant::now() + patience;
        while let Some(id) = self.next(deadline).await {
            if id == wanted {
                return true;
            }
        }
        self.asked.retain(|asked| asked != wanted);
        false
    }
}

/// La synchronisation de l'app peut mettre plusieurs secondes à rendre à la page sa
/// présence, et la page ne se croit entrée qu'en la voyant. Une entrée acceptée est donc
/// relue, et la présence remise telle que le serveur la tient : l'événement accepté, et
/// aucun autre.
async fn hand_back(desk: &impl Desk, room: &Room, widget_id: &Value, patience: Duration) {
    let awaited = || {
        let mut missing = None;
        desk.update(|progress, _| {
            missing = progress.missing();
            Next::Nothing
        });
        missing
    };
    let Some((key, accepted)) = awaited() else { return };
    let read = tokio::time::timeout(patience, call_presence(room, &key, &accepted)).await;
    let Ok(Ok(Some(event))) = read else {
        tracing::warn!("appel : entrée : notre présence pas relue");
        return;
    };
    // Arrivée pendant la lecture : la page l'a.
    if awaited().is_none() {
        return;
    }
    let message = json!({
        "api": "toWidget",
        "widgetId": widget_id,
        "requestId": BACK_REQUEST,
        "action": UPDATE_STATE,
        "data": { "state": [event] },
    });
    desk.post(&message.to_string());
    tracing::info!("appel : entrée : notre présence remise à la page");
}

/// Retire cette présence, entrée dans un appel que plus personne ne tient. Faux : elle y
/// est peut-être encore.
async fn withdraw(desk: &impl Desk, room: &Room, key: Option<&str>) -> bool {
    let Some(key) = key.filter(|key| own_member_key(key, room.own_user_id())) else { return false };
    let empty = room.send_state_event_raw(CALL_MEMBER, key, json!({}));
    if !matches!(tokio::time::timeout(LEAVE_DELAY, empty).await, Ok(Ok(_))) {
        return false;
    }
    desk.update(|progress, _| {
        progress.seats.remove(key);
        progress.held.remove(key);
        Next::Nothing
    });
    true
}

/// Le serveur dit-il qu'il n'y a plus personne d'autre dans l'appel ? Sans réponse, ou
/// sans aucun événement alors que le nôtre vient de partir, on ne le sait pas : faux.
async fn alone(room: &Room, again: Duration) -> bool {
    let nobody = async || {
        let read = tokio::time::timeout(CHECK_DELAY, call_now(room)).await;
        matches!(read, Ok(Ok(now)) if !now.others && now.seen.events > 0)
    };
    if !nobody().await {
        return false;
    }
    tokio::time::sleep(again).await;
    nobody().await
}

/// L'appel est terminé : la page le reconnaît à cette phrase, et le dit avec les siennes
/// (`page-appel/network.ts`).
const OVER: &str = "Alpaga n’entre pas dans un appel terminé.";

// Deux attentes, et non des refus : la page tient pour définitif ce qui commence par
// « Alpaga », et réessaie le reste comme après une coupure.

/// Les présences n'ont pas pu être lues : délai dépassé, réseau coupé, serveur en panne.
const UNREAD: &str = "L’appel n’a pas pu être vérifié auprès du serveur Matrix.";

/// Une demande précédente est encore sans réponse.
const WAITING: &str = "Le serveur Matrix n’a pas encore répondu à une demande précédente.";

/// Passe les demandes de la page au pilote, dans leur ordre. Le pilote les exécute une
/// à une ; la file, elle, ne juge une entrée qu'une fois les précédentes répondues, et
/// ne passe rien d'autre avant la réponse à une entrée.
async fn to_driver(desk: impl Desk, mut inbox: mpsc::UnboundedReceiver<Queued>) {
    let (heard, answers) = mpsc::unbounded_channel();
    desk.update(|progress, _| {
        progress.heard = Some(heard);
        Next::Nothing
    });
    let mut unanswered = Unanswered { heard: answers, asked: Vec::new() };
    let patience = desk.patience();
    let mut devices = None;
    while let Some(item) = inbox.recv().await {
        let Queued::Driver(mut message, written) = item else {
            desk.update(|progress, _| progress.hear(Fact::HungUp));
            continue;
        };
        let Some(room) = desk.room() else { break };
        if written == Written::Keys {
            let devices = devices.get_or_insert_with(|| Devices::new(room.clone()));
            let some = devices.recipients(&mut message["data"]["messages"]).await;
            let unread = devices.unread();
            if !some {
                // Personne à qui écrire : la page a sa réponse, et rien ne part.
                message["response"] = if unread.is_empty() { json!({}) } else { json!({ "failures": unread }) };
                desk.post(&message.to_string());
                continue;
            }
            if !unread.is_empty()
                && let Some(id) = message["requestId"].as_str()
            {
                desk.update(|progress, _| {
                    progress.unread.insert(id.to_owned(), unread);
                    Next::Nothing
                });
            }
        }
        // La clé d'une entrée : ce que le serveur dit d'elle doit être à jour.
        let entry = match &written {
            Written::Presence(Presence { key, enters: true, .. }) => Some(key.clone()),
            _ => None,
        };
        let state = if entry.is_none() || unanswered.settle(patience.answer).await {
            let launches = |now: &CallNow| {
                let mut launches = false;
                desk.update(|progress, _| {
                    let Written::Presence(presence) = &written else { return Next::Nothing };
                    launches = progress.launches(presence, now);
                    Next::Nothing
                });
                launches
            };
            settled_state(&room, &written, patience, launches).await
        } else {
            Err(WAITING)
        };
        // Une demande au pilote a une réponse ; une réponse à une des siennes, non.
        let asked = message["requestId"].as_str().filter(|_| message["api"] == "fromWidget").map(str::to_owned);
        let mut gate = Gate::Send;
        // Une entrée neuve, et non la présence redite.
        let mut newcomer = false;
        desk.update(|progress, handle| {
            gate = match &state {
                Ok(now) => {
                    newcomer = entry.as_ref().is_some_and(|key| !progress.again(key.as_deref(), now));
                    progress.gate(written, now)
                }
                Err(why) => Gate::Refuse(why),
            };
            if gate == Gate::Send {
                if newcomer && let Some(Some(key)) = &entry {
                    progress.awaits(asked.clone().unwrap_or_default(), key.clone());
                }
                // Ce qu'on a lu, réécrit : le pilote ne peut pas y lire autre chose.
                handle.send(message.to_string());
                unanswered.asked.extend(asked.clone());
            }
            Next::Nothing
        });
        match gate {
            Gate::Send => {
                let Some(id) = asked.filter(|_| entry.is_some()) else { continue };
                let since = Instant::now();
                let answered = unanswered.answer(&id, patience.answer).await;
                // Le SDK redemande de lui-même : une entrée lente a pu arriver après le
                // départ des autres, et lancer un appel.
                if newcomer && (!answered || since.elapsed() >= patience.late) && alone(&room, patience.again).await {
                    tracing::warn!("appel : entrée tardive, et plus personne : la présence ne reste pas");
                    // Répondue, la présence se retire : la page voit l'appel vide, et le dit.
                    // Sans réponse, le pilote peut encore l'envoyer : seul son arrêt, avec
                    // l'onglet, l'en empêche.
                    let key = entry.flatten().filter(|_| answered);
                    if !withdraw(&desk, &room, key.as_deref()).await {
                        desk.close();
                    }
                } else if newcomer && answered {
                    hand_back(&desk, &room, &message["widgetId"], patience.back).await;
                }
            }
            // Sans réponse, la page resterait en attente.
            Gate::Refuse(why) => {
                message["response"] = refusal(why);
                note_failure(&message);
                desk.post(&message.to_string());
            }
            // L'onglet reste : la page dit que l'appel est terminé, et coupe micro et caméra.
            Gate::Launches => {
                tracing::warn!("appel : l'appel est fini, la page n'en lance pas un autre");
                message["response"] = refusal(OVER);
                desk.post(&message.to_string());
            }
        }
    }
}

/// Le serveur, ou le pilote avant lui, a-t-il refusé à coup sûr ? La demande n'a alors
/// rien changé. Une coupure, un délai, une panne du serveur ou une demande de patienter
/// (429) ne le disent pas : la réponse perdue a pu être un oui.
fn refused_for_sure(response: &Value) -> bool {
    let error = &response["error"];
    match error["matrix_api_error"]["http_status"].as_u64() {
        Some(status) => (400..500).contains(&status) && ![408, 429].contains(&status),
        // Le pilote, qui n'a alors rien envoyé.
        None => error["message"].as_str().is_some_and(|why| why.starts_with("Not allowed")),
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
    publish(app);
    tauri::async_runtime::spawn(close(app.clone(), call));
}

/// Raccroche à la place de la page, et n'en revient qu'une fois la présence retirée :
/// avant une déconnexion, qui ne laisserait plus de session pour le faire.
pub async fn hang_up(app: &AppHandle) {
    let Some(call) = open_widget().and_then(|widget_id| take(&widget_id)) else { return };
    publish(app);
    close(app.clone(), call).await;
}

/// Ferme l'onglet de cet appel, déjà retiré, puis le termine.
async fn close(app: AppHandle, call: Call) {
    tracing::info!("appel : fin (présences à retirer par le moteur : {})", call.progress.seats.len());
    coque::close(&app, CALL_TAB.key);
    let service = app.state::<Arc<MatrixService>>().inner().clone();
    end(&service, call.room.room_id().as_str(), &call.progress.seats, call.tasks, LEAVE_DELAY).await;
    // En dernier : une session qui finit tient son verrou, les tâches ne l'attendent pas.
    service.call_unfollow(&call.widget_id).await;
}

type Tasks = Vec<tauri::async_runtime::JoinHandle<()>>;

/// Arrête ce qui relie la page au salon, puis retire les présences, le tout en `limit` au
/// plus. Dans cet ordre : une demande restée en file arriverait sinon après le retrait, et
/// remettrait la présence.
async fn end(service: &MatrixService, room_id: &str, seats: &BTreeSet<String>, tasks: Tasks, limit: Duration) {
    for task in &tasks {
        task.abort();
    }
    let stopped_then_left = async {
        for task in tasks {
            // Arrêtée pour de bon : son erreur ne dit que cela.
            let _ = task.await;
        }
        leave(service, room_id, seats).await;
    };
    if tokio::time::timeout(limit, stopped_then_left).await.is_err() {
        tracing::warn!("appel : présences pas retirées en {limit:?}");
    }
}

async fn leave(service: &MatrixService, room_id: &str, seats: &BTreeSet<String>) {
    for key in seats {
        if let Err(error) = service.call_leave(room_id, key).await {
            tracing::warn!("appel : présence non retirée : {}", cause(&error));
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
            end(&service, call.room.room_id().as_str(), &call.progress.seats, call.tasks, CALL_TAB.closing).await;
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
