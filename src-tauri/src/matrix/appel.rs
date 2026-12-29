//! Rejoindre un appel de groupe (#1161) : la part du moteur qui parle au serveur.
//!
//! L'écran d'un appel est une page web posée dans un onglet (`appel.rs`, à la
//! racine). Elle ne parle pas au serveur Matrix elle-même, mais à l'app, par
//! l'« API des widgets » ; le pilote du SDK (`matrix_sdk::widget`) lit et envoie
//! pour elle les seuls événements qu'on lui accorde. Elle n'a donc ni le jeton
//! d'accès du compte, ni les clés des salons.
//!
//! **On rejoint, on ne lance pas** : tout ce qui prépare un appel refuse un salon
//! sans appel en cours ([`NO_CALL`]), avant la moindre demande au réseau.
//!
//! **Un salon chiffré seulement** : de même pour un salon en clair
//! ([`NOT_ENCRYPTED`]), et pour un salon dont le chiffrement n'est pas encore connu
//! ([`ENCRYPTION_UNKNOWN`]).
//!
//! Ici, ce qui vaut pour tout écran d'appel de Tchap : le service de jetons, le
//! serveur vidéo, la présence du compte dans l'appel. Ce que la page peut lire et
//! envoyer est dans `droits.rs`. L'appareil de chaque clé d'appel se juge dans
//! `appareils.rs`. Ce qui est propre à la page d'Alpaga est dans `page.rs`, et là
//! seulement.
//!
//! **D'un appareil signé** par son compte seulement ([`UNVERIFIED`]).

pub mod appareils;
pub mod droits;
#[cfg(test)]
pub(crate) mod essais;
pub mod page;

use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use anyhow::{Context, Result};
use matrix_sdk::{
    EncryptionState, Room,
    deserialized_responses::RawAnySyncOrStrippedState,
    reqwest,
    ruma::{
        DeviceId, MilliSecondsSinceUnixEpoch, OwnedUserId, RoomId, UserId,
        api::client::{
            account::request_openid_token::v3::Response as OpenIdToken, sync::sync_events::msc4186 as sliding,
        },
        events::{AnySyncStateEvent, StateEventType, call::member::CallMemberEventContent},
        serde::Raw,
    },
    widget::{WidgetDriver, WidgetDriverHandle},
};
use url::Url;

use super::MatrixService;

/// Présence d'une personne dans un appel : un événement d'état par appareil.
pub const CALL_MEMBER: &str = "org.matrix.msc3401.call.member";

/// Ce qui se dit quand il n'y a rien à rejoindre.
pub const NO_CALL: &str = "Aucun appel en cours dans cette conversation.";

/// Alpaga ne rejoint que les appels chiffrés.
pub const NOT_ENCRYPTED: &str =
    "Cette conversation n’est pas chiffrée\u{a0}: Alpaga n’y rejoint pas l’appel. Rejoignez-le dans Tchap web.";

/// Un état pas encore reçu n'est pas « chiffré ».
pub const ENCRYPTION_UNKNOWN: &str = "Alpaga ne sait pas encore si cette conversation est chiffrée\u{a0}: l’appel ne s’ouvre pas. Réessayez dans un instant.";

/// Un appel se rejoint d'un appareil que son compte a signé.
pub const UNVERIFIED: &str = "Cet appareil n’est pas vérifié\u{a0}: l’appel ne s’ouvre pas. Utilisez «\u{a0}Vérifier cette session\u{a0}», avec un autre de vos appareils ou votre clé de récupération, puis réessayez. Sans l’un ni l’autre, activez d’abord la sauvegarde des messages dans Tchap web\u{a0}: il vous donne une clé de récupération.";

/// Tout ce qu'il faut pour ouvrir l'écran d'appel d'un salon.
pub struct PreparedCall {
    /// Adresse de la page, avec ses réglages après le `#`.
    pub url: Url,
    pub widget_id: String,
    pub driver: WidgetDriver,
    pub handle: WidgetDriverHandle,
    pub room: Room,
    pub permissions: droits::Permissions,
}

/// Temps laissé au service de jetons pour répondre.
const TOKEN_SERVICE_DELAY: Duration = Duration::from_secs(10);
/// Taille la plus grande lue de sa réponse : une adresse et un jeton.
const TOKEN_ANSWER_LIMIT: usize = 32 * 1024;

/// Ce qui part au service de jetons : le salon, l'appareil, et le jeton OpenID
/// du compte. Jamais son jeton d'accès. Sans `Debug` : il ne s'écrit nulle part.
struct TokenRequest {
    endpoint: Url,
    body: String,
}

impl TokenRequest {
    /// `/sfu/get` : le chemin que les clients de Tchap emploient aujourd'hui.
    fn new(service: &str, room_id: &RoomId, device_id: &DeviceId, openid: &OpenIdToken) -> Result<Self> {
        let endpoint = Url::parse(&format!("{}/sfu/get", service.trim_end_matches('/')))?;
        let body = serde_json::json!({
            "room": room_id,
            "openid_token": {
                "access_token": openid.access_token,
                "token_type": openid.token_type,
                "matrix_server_name": openid.matrix_server_name,
                "expires_in": openid.expires_in.as_secs(),
            },
            "device_id": device_id,
        });
        Ok(Self { endpoint, body: body.to_string() })
    }
}

/// Le client HTTP de cette seule demande. Les réglages de celui du chat
/// (`matrix/http.rs`), et aucun renvoi suivi : sur un 307 ou un 308, un client
/// qui suit les renvois redonnerait le jeton OpenID au serveur indiqué. Il ne
/// porte ni session, ni en-tête d'autorisation, ni cookie.
fn token_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("matrix-rust-sdk")
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .timeout(TOKEN_SERVICE_DELAY)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("client HTTP")
}

/// Demande au service de jetons l'adresse du serveur vidéo, et ne rend qu'elle.
/// Un renvoi est un échec ; une réponse trop longue aussi. Les erreurs ne
/// répètent ni l'adresse demandée, ni rien de la réponse.
async fn ask_server(http: &reqwest::Client, asked: TokenRequest) -> Result<String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        url: String,
    }
    let mut response = http
        .post(asked.endpoint)
        .header("Content-Type", "application/json")
        .body(asked.body)
        .send()
        .await
        // Sans l'adresse : l'erreur du client HTTP la porte.
        .map_err(|error| anyhow::anyhow!("service de jetons injoignable ({})", error.without_url()))?;
    let status = response.status();
    anyhow::ensure!(!status.is_redirection(), "le service de jetons renvoie ailleurs");
    anyhow::ensure!(status.is_success(), "le service de jetons répond {}", status.as_u16());
    let mut bytes = Vec::new();
    while let Some(chunk) =
        response.chunk().await.map_err(|error| anyhow::anyhow!("réponse illisible ({})", error.without_url()))?
    {
        anyhow::ensure!(bytes.len() + chunk.len() <= TOKEN_ANSWER_LIMIT, "réponse du service de jetons trop longue");
        bytes.extend_from_slice(&chunk);
    }
    let answer: Answer = serde_json::from_slice(&bytes)
        .map_err(|_| anyhow::anyhow!("réponse du service de jetons sans adresse de serveur"))?;
    Ok(answer.url)
}

/// Ce qu'une présence d'appel déclare comme service de jetons.
#[derive(Debug, PartialEq)]
enum Declared {
    /// Aucun : ancienne présence, ou autre forme. Elle n'est pas comptée.
    Nothing,
    Ours,
    Other,
}

/// Lit, dans le contenu d'une présence d'appel, les services que le participant
/// déclare (`livekit_service_url`, à tout niveau), et les compare à celui du
/// compte.
fn declares(content: &serde_json::Value, service: &str) -> Declared {
    fn collect<'a>(value: &'a serde_json::Value, found: &mut Vec<&'a str>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, value) in map {
                    match value.as_str() {
                        Some(address) if key == "livekit_service_url" => found.push(address),
                        _ => collect(value, found),
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|item| collect(item, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    collect(content, &mut found);
    if found.is_empty() {
        Declared::Nothing
    } else if found.iter().any(|address| same_service(address, service)) {
        Declared::Ours
    } else {
        Declared::Other
    }
}

/// Deux adresses du même service : même schéma, même serveur, même port, même
/// chemin à la barre finale près.
fn same_service(a: &str, b: &str) -> bool {
    let key = |address: &str| {
        let url = Url::parse(address).ok()?;
        Some((
            url.scheme().to_owned(),
            url.host_str()?.to_owned(),
            url.port_or_known_default(),
            url.path().trim_end_matches('/').to_owned(),
        ))
    };
    matches!((key(a), key(b)), (Some(a), Some(b)) if a == b)
}

impl MatrixService {
    async fn call_room(&self, room_id: &str) -> Result<Room> {
        let client = self.client().await?;
        client.get_room(&RoomId::parse(room_id)?).context("salon introuvable")
    }

    /// Le salon, si un appel y est en cours et qu'il est chiffré. Lu dans l'état
    /// local, sans réseau : tout ce qui prépare un appel passe par ici.
    async fn room_in_call(&self, room_id: &str) -> Result<Room> {
        let room = self.call_room(room_id).await?;
        anyhow::ensure!(room.has_active_room_call(), NO_CALL);
        match room.encryption_state() {
            state if state.is_encrypted() => Ok(room),
            EncryptionState::Unknown => anyhow::bail!(ENCRYPTION_UNKNOWN),
            _ => anyhow::bail!(NOT_ENCRYPTED),
        }
    }

    /// Refuse si cet appareil n'est pas signé par son compte. Lu dans la base locale,
    /// sans réseau.
    pub async fn call_own_device(&self) -> Result<()> {
        let device = self.client().await?.encryption().get_own_device().await?;
        anyhow::ensure!(device.is_some_and(|device| device.is_cross_signed_by_owner()), UNVERIFIED);
        Ok(())
    }

    /// Retire du salon la présence d'appel écrite sous cette clé d'état, comme
    /// la page le fait en raccrochant. Pour quand elle ne peut plus le faire :
    /// app quittée, page sans réponse.
    ///
    /// Le moteur ne retire que la propre présence d'appel de ce compte
    /// ([`own_member_key`]), et n'écrit rien d'autre dans le salon.
    pub async fn call_leave(&self, room_id: &str, state_key: &str) -> Result<()> {
        let room = self.call_room(room_id).await?;
        anyhow::ensure!(own_member_key(state_key, room.own_user_id()), "présence d'appel d'un autre compte");
        room.send_state_event_raw(CALL_MEMBER, state_key, serde_json::json!({})).await?;
        Ok(())
    }

    /// Le service de jetons que le serveur du compte annonce pour les appels.
    /// Sans lui, pas d'appel dans Alpaga.
    pub async fn call_token_service(&self, room_id: &str) -> Result<String> {
        let room = self.room_in_call(room_id).await?;
        let transports = room
            .client()
            .discover_rtc_transports()
            .await
            .context("Les services d’appel du serveur n’ont pas pu être lus.")?
            .context("Le serveur n’annonce aucun service d’appel.")?;
        transports
            .iter()
            .filter_map(|transport| serde_json::to_value(transport).ok())
            .filter(|transport| transport["type"] == "livekit")
            .find_map(|transport| transport["livekit_service_url"].as_str().map(str::to_owned))
            .context("Le serveur n’annonce aucun service d’appel que Alpaga connaisse.")
    }

    /// Combien de participants de l'appel passent par un autre service d'appel
    /// que `service`, celui du compte. La page ne pourra ni les voir ni les
    /// entendre : son réseau se limite au service du compte. Le nombre
    /// seulement : aucun identifiant ne sort d'ici.
    pub async fn call_elsewhere(&self, room_id: &str, service: &str) -> Result<usize> {
        let room = self.call_room(room_id).await?;
        let active = room.active_room_call_participants();
        let own = room.own_user_id();
        // Par participant : (une présence par notre service, une par un autre).
        let mut seen: BTreeMap<OwnedUserId, (bool, bool)> = BTreeMap::new();
        for event in room.get_state_events(StateEventType::CallMember).await? {
            let RawAnySyncOrStrippedState::Sync(raw) = event else { continue };
            let Ok(Some(sender)) = raw.get_field::<OwnedUserId>("sender") else { continue };
            let Ok(Some(content)) = raw.get_field::<serde_json::Value>("content") else { continue };
            if sender == own || !active.contains(&sender) {
                continue;
            }
            let entry = seen.entry(sender).or_default();
            match declares(&content, service) {
                Declared::Ours | Declared::Nothing => entry.0 = true,
                Declared::Other => entry.1 = true,
            }
        }
        Ok(seen.values().filter(|(ours, other)| *other && !*ours).count())
    }

    /// L'adresse du serveur vidéo de l'appel de ce salon, lue auprès du service
    /// de jetons avant d'ouvrir la page : c'est elle qui borne le réseau de la
    /// page. Le moteur fait ici ce que la page fera en rejoignant (un jeton
    /// OpenID du compte contre un jeton du serveur vidéo), n'en garde que
    /// l'adresse du serveur, et jette le jeton.
    ///
    /// Seulement sur le geste « Rejoindre », jamais pour afficher un état,
    /// ouvrir un salon ou lancer l'app.
    ///
    /// `service` : une adresse `https` déjà vérifiée par l'appelant.
    pub async fn call_server(&self, room_id: &str, service: &str) -> Result<String> {
        let room = self.room_in_call(room_id).await?;
        let client = room.client();
        let device_id = client.device_id().context("non connecté")?.to_owned();
        let openid = client.account().request_openid_token().await.context("jeton OpenID refusé")?;
        let asked = TokenRequest::new(service, room.room_id(), &device_id, &openid)?;
        ask_server(&token_client()?, asked).await
    }
}

/// Cette clé d'état est-elle une présence d'appel de ce compte ? Les trois
/// formes en usage : le compte seul, ou le compte suivi de l'appareil et de
/// l'application, avec ou sans `_` devant. Jamais le compte d'un autre, même
/// s'il commence pareil.
pub fn own_member_key(state_key: &str, user_id: &UserId) -> bool {
    let rest = state_key.strip_prefix('_').unwrap_or(state_key);
    match rest.strip_prefix(user_id.as_str()) {
        Some("") => true,
        // Après le compte : `_<appareil>_<application>`, sans autre compte dedans.
        Some(suffix) => suffix.starts_with('_') && suffix.len() > 1 && !suffix.contains('@') && !suffix.contains(':'),
        None => false,
    }
}

/// Les clés d'état sous lesquelles cet appareil écrit sa présence : la forme dépend
/// de la version du salon, avec ou sans « _ ».
pub fn own_device_keys(user_id: &UserId, device_id: &DeviceId) -> [String; 2] {
    let key = format!("{user_id}_{device_id}_m.call");
    [format!("_{key}"), key]
}

/// Ce que le serveur dit de l'appel à l'instant où la page veut y entrer.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CallNow {
    /// Une présence d'appel active sous une autre clé que celles de cet appareil.
    pub others: bool,
    /// Les clés de cet appareil qui portent encore une présence active.
    pub ours: BTreeSet<String>,
    /// Ce que la réponse contenait.
    pub seen: Seen,
}

/// Le compte des événements d'appel d'une réponse, sans rien qui les désigne : pour le
/// journal, et pour distinguer un appel vide d'une lecture ratée.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// Tous ceux que le serveur a rendus.
    pub events: usize,
    /// Contenu vide : la personne est partie.
    pub empty: usize,
    pub unreadable: usize,
    /// Sans présence encore active.
    pub expired: usize,
    /// Présences actives sous les clés de cet appareil.
    pub ours: usize,
    /// Présences actives sous d'autres clés.
    pub others: usize,
}

/// Nom de cette lecture pour le serveur, à part de la synchronisation de l'app.
pub(crate) const CALL_READ: &str = "alpaga-appel";
/// Nom de la relecture qui suit une entrée (voir [`call_presence`]), à part de la première.
pub(crate) const CALL_BACK: &str = "alpaga-appel-retour";

/// L'état d'appel du salon, lu sur le serveur sous le nom de connexion `connection`.
async fn call_events(room: &Room, connection: &str) -> Result<Vec<Raw<AnySyncStateEvent>>> {
    let mut subscription = sliding::request::RoomSubscription::default();
    subscription.required_state = vec![(StateEventType::from(CALL_MEMBER), "*".to_owned())];
    let mut request = sliding::Request::new();
    request.conn_id = Some(connection.to_owned());
    request.room_subscriptions.insert(room.room_id().to_owned(), subscription);
    let answer = room.client().send(request).await?.rooms.remove(room.room_id());
    // Sans un mot du salon, on ne sait rien : ce n'est pas un appel vide.
    Ok(answer.context("le serveur ne dit rien de ce salon")?.required_state)
}

/// La présence sous la clé `key`, telle que le serveur la tient, si c'est l'événement
/// `accepted`, celui qu'il a dit avoir accepté ; avec son salon, comme le pilote les porte
/// à la page. Rien d'autre ne se remet à elle.
pub async fn call_presence(room: &Room, key: &str, accepted: &str) -> Result<Option<serde_json::Value>> {
    let events = call_events(room, CALL_BACK).await?;
    let found = events
        .iter()
        .filter_map(|event| event.deserialize_as_unchecked::<serde_json::Value>().ok())
        .find(|event| event["type"] == CALL_MEMBER && event["state_key"] == key && event["event_id"] == accepted);
    Ok(found.map(|mut event| {
        event["room_id"] = room.room_id().as_str().into();
        event
    }))
}

/// Lit les présences d'appel du salon sur le serveur, et non dans la base locale : au
/// retour d'une coupure, elle montre encore des participants partis depuis.
///
/// Par une synchronisation glissante d'une seule réponse, limitée à ces présences : le
/// reste de l'état d'un grand salon pèserait trop. Elle ne demande aucune extension,
/// donc ni les messages d'un appareil à l'autre ni rien de ce que la synchronisation
/// de l'app attend, et sa réponse ne va pas dans la base locale.
pub async fn call_now(room: &Room) -> Result<CallNow> {
    let device = room.client().device_id().context("non connecté")?.to_owned();
    let keys = own_device_keys(room.own_user_id(), &device);
    let events = call_events(room, CALL_READ).await?;
    let mut now = CallNow::default();
    for event in events {
        if event.get_field::<String>("type")?.as_deref() != Some(CALL_MEMBER) {
            continue;
        }
        now.seen.events += 1;
        // Parti : un contenu vide, ou qui ne dit que la raison du départ.
        let raw = event.get_field::<serde_json::Map<String, serde_json::Value>>("content");
        if raw.is_ok_and(|raw| raw.is_some_and(|raw| raw.keys().all(|field| field == "leave_reason"))) {
            now.seen.empty += 1;
            continue;
        }
        let Some(key) = event.get_field::<String>("state_key")? else {
            now.seen.unreadable += 1;
            continue;
        };
        let since = event.get_field::<MilliSecondsSinceUnixEpoch>("origin_server_ts")?;
        // Une présence illisible ne compte pas : elle ne fait pas un appel à rejoindre.
        let Ok(Some(content)) = event.get_field::<CallMemberEventContent>("content") else {
            now.seen.unreadable += 1;
            continue;
        };
        // Un contenu que ruma ne connaît pas se lit comme un départ.
        if matches!(content, CallMemberEventContent::Empty(_)) {
            now.seen.unreadable += 1;
            continue;
        }
        if content.active_memberships(since).is_empty() {
            now.seen.expired += 1;
            continue;
        }
        if keys.contains(&key) {
            now.seen.ours += 1;
            now.ours.insert(key);
        } else {
            now.seen.others += 1;
            now.others = true;
        }
    }
    let Seen { events, empty, unreadable, expired, ours, others } = now.seen;
    tracing::info!(
        "appel : présences lues : {events} événement(s), {empty} vide(s), {unreadable} illisible(s), \
         {expired} expiré(s), {ours} à cet appareil, {others} à d'autres"
    );
    Ok(now)
}

/// Un identifiant de widget neuf : la page et le moteur s'y reconnaissent.
fn widget_id() -> Result<String> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("pas d'aléa\u{a0}: {e}"))?;
    Ok(format!("alpaga-appel-{}", bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>()))
}
