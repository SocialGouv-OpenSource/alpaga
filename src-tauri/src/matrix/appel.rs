//! Les appels, à l'essai : la part du moteur.
//!
//! Tchap passe ses appels par Element Call : une page web qui ne parle pas au
//! serveur elle-même, mais à l'app qui l'embarque, par l'« API des widgets ».
//! Le SDK sait tenir ce rôle (`matrix_sdk::widget`, le pilote d'Element X) :
//! il lit et envoie pour la page les seuls événements qu'on lui accorde, et lui
//! obtient son jeton LiveKit. La page n'a donc ni le jeton d'accès du compte,
//! ni les clés des salons.
//!
//! Ici : dire si un appel est en cours dans un salon, préparer le pilote et
//! l'adresse de la page, et décider de ce que la page a le droit de lire et
//! d'envoyer ([`grant`]). La fenêtre et le pont avec la page sont dans
//! `appel.rs`, à la racine.

use anyhow::{Context, Result};
use matrix_sdk::{
    Room,
    deserialized_responses::RawAnySyncOrStrippedState,
    reqwest,
    ruma::{
        DeviceId, OwnedUserId, RoomId, UserId, api::client::account::request_openid_token::v3::Response as OpenIdToken,
        events::StateEventType,
    },
    widget::{
        Capabilities, CapabilitiesProvider, ClientProperties, EncryptionSystem, Filter, Intent, MessageLikeEventFilter,
        StateEventFilter, VirtualElementCallWidgetConfig, VirtualElementCallWidgetProperties, WidgetDriver,
        WidgetDriverHandle, WidgetSettings,
    },
};
use serde::Serialize;
use url::Url;

use super::MatrixService;

/// Ce que l'en-tête du canal affiche.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CallState {
    /// Un appel est en cours dans ce salon : quelqu'un y a une présence
    /// d'appel (`org.matrix.msc3401.call.member`) encore valable.
    pub en_cours: bool,
    pub participants: usize,
}

/// Tout ce qu'il faut pour ouvrir la fenêtre d'appel d'un salon.
pub struct PreparedCall {
    /// Adresse de la page, avec ses réglages après le `#`.
    pub url: Url,
    pub widget_id: String,
    pub driver: WidgetDriver,
    pub handle: WidgetDriverHandle,
    pub room: Room,
    pub permissions: Permissions,
}

/// Temps laissé au service de jetons pour répondre.
const TOKEN_SERVICE_DELAY: std::time::Duration = std::time::Duration::from_secs(10);
/// Taille la plus grande lue de sa réponse : une adresse et un jeton.
const TOKEN_ANSWER_LIMIT: usize = 32 * 1024;

/// Ce qui part au service de jetons : le salon, l'appareil, et le jeton OpenID
/// du compte. Jamais son jeton d'accès. Sans `Debug` : il ne s'écrit nulle part.
struct TokenRequest {
    endpoint: Url,
    body: String,
}

impl TokenRequest {
    /// `/sfu/get` : le chemin qu'Element Call 0.30 emploie pour publier.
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
/// (`matrix/http.rs` : son nom, TLS 1.2 au moins, certificats et proxys du
/// système), et aucun renvoi suivi : sur un 307 ou un 308, un client qui suit
/// les renvois redonnerait le jeton OpenID au serveur indiqué. Il ne porte ni
/// session, ni en-tête d'autorisation, ni cookie.
fn token_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("matrix-rust-sdk")
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .timeout(TOKEN_SERVICE_DELAY)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("client HTTP")
}

/// Demande au service de jetons l'adresse du serveur LiveKit, et ne rend
/// qu'elle. Un renvoi est un échec ; une réponse trop longue aussi. Les
/// erreurs ne répètent ni l'adresse demandée, ni rien de la réponse.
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

/// Ce qu'une présence d'appel déclare comme service de jetons LiveKit.
#[derive(Debug, PartialEq)]
enum Declared {
    /// Aucun : ancienne présence, ou autre forme. Elle n'est pas comptée.
    Nothing,
    Ours,
    Other,
}

/// Lit, dans le contenu d'une présence d'appel, les services LiveKit que le
/// participant déclare (`foci_preferred`, à tout niveau : Element Call y publie
/// depuis qu'il annonce `multi_sfu`), et les compare à celui du compte.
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

    pub async fn call_state(&self, room_id: &str) -> Result<CallState> {
        let room = self.call_room(room_id).await?;
        Ok(CallState {
            en_cours: room.has_active_room_call(),
            participants: room.active_room_call_participants().len(),
        })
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

    /// Le service de jetons LiveKit que le serveur du compte annonce pour les
    /// appels. Sans lui, pas d'appel dans Alpaga. Rejoindre seulement : rien
    /// n'est lu sans appel en cours.
    pub async fn call_token_service(&self, room_id: &str) -> Result<String> {
        let room = self.call_room(room_id).await?;
        if !room.has_active_room_call() {
            anyhow::bail!("Aucun appel en cours dans cette conversation.");
        }
        let transports = room
            .client()
            .discover_rtc_transports()
            .await
            .context("Les services d’appel du serveur n’ont pas pu être lus.")?
            .context("Le serveur n’annonce aucun service d’appel.")?;
        let described: Vec<serde_json::Value> =
            transports.iter().filter_map(|transport| serde_json::to_value(transport).ok()).collect();
        tracing::info!("appel : transports annoncés par le serveur : {}", serde_json::Value::from(described.clone()));
        described
            .iter()
            .filter(|transport| transport["type"] == "livekit")
            .find_map(|transport| transport["livekit_service_url"].as_str().map(str::to_owned))
            .context("Le serveur n’annonce aucun service d’appel LiveKit.")
    }

    /// Les appels en cours dans les salons du compte : pour chacun,
    /// l'identifiant du salon et son nom. Lu dans l'état local, sans réseau.
    pub async fn calls_in_progress(&self) -> Vec<(String, String)> {
        let Ok(client) = self.client().await else { return Vec::new() };
        let mut calls = Vec::new();
        for room in client.joined_rooms() {
            if room.has_active_room_call() {
                let name = match room.display_name().await {
                    Ok(name) => name.to_string(),
                    Err(_) => "ce salon".to_owned(),
                };
                calls.push((room.room_id().to_string(), name));
            }
        }
        calls
    }

    /// Combien de participants de l'appel passent par un autre service
    /// d'appel que `service`, celui du compte. La page ne pourra ni les voir
    /// ni les entendre : son réseau se limite au service du compte. Le nombre
    /// seulement : aucun identifiant ne sort d'ici.
    pub async fn call_elsewhere(&self, room_id: &str, service: &str) -> Result<usize> {
        let room = self.call_room(room_id).await?;
        let active = room.active_room_call_participants();
        let own = room.own_user_id();
        // Par participant : (une présence par notre service, une par un autre).
        let mut seen: std::collections::BTreeMap<OwnedUserId, (bool, bool)> = Default::default();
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

    /// L'adresse du serveur LiveKit de l'appel de ce salon, lue auprès du
    /// service de jetons avant d'ouvrir la page : c'est elle qui borne le
    /// réseau de la page. Le moteur fait ici ce que la page fera en rejoignant
    /// (un jeton OpenID du compte contre un jeton LiveKit), n'en garde que
    /// l'adresse du serveur, et jette le jeton.
    ///
    /// Seulement sur le geste « Rejoindre », et seulement pour un appel en
    /// cours : jamais pour afficher un état, ouvrir un salon ou lancer l'app.
    ///
    /// `service` : une adresse `https` déjà vérifiée par l'appelant.
    pub async fn call_server(&self, room_id: &str, service: &str) -> Result<String> {
        let room = self.call_room(room_id).await?;
        if !room.has_active_room_call() {
            anyhow::bail!("Aucun appel en cours dans cette conversation.");
        }
        let client = room.client();
        let device_id = client.device_id().context("non connecté")?.to_owned();
        let openid = client.account().request_openid_token().await.context("jeton OpenID refusé")?;
        let asked = TokenRequest::new(service, room.room_id(), &device_id, &openid)?;
        ask_server(&token_client()?, asked).await
    }

    /// `page` : l'adresse d'Element Call embarqué. `client_id` dit à la page
    /// quelle app l'embarque.
    pub async fn call_prepare(&self, room_id: &str, page: &str, client_id: &str, dark: bool) -> Result<PreparedCall> {
        let room = self.call_room(room_id).await?;
        // Rejoindre seulement. Sans appel en cours, Element Call en lancerait
        // un et préviendrait tout le salon (`rtc.notification`).
        if !room.has_active_room_call() {
            anyhow::bail!("Aucun appel en cours dans cette conversation.");
        }
        let client = room.client();
        let user_id = client.user_id().context("non connecté")?.to_owned();

        // Comme Element X : des clés par participant dans un salon chiffré.
        let encrypted = room.encryption_state().is_encrypted();
        let direct = room.is_direct().await.unwrap_or(false);
        let widget_id = format!("alpaga-appel-{}", random_hex()?);
        let properties = VirtualElementCallWidgetProperties {
            element_call_url: page.to_owned(),
            widget_id: widget_id.clone(),
            encryption: if encrypted { EncryptionSystem::PerParticipantKeys } else { EncryptionSystem::Unencrypted },
            ..Default::default()
        };
        let config = VirtualElementCallWidgetConfig {
            // Rejoindre seulement : la page montre sa salle d'attente (aperçu
            // du micro et de la caméra), puis « Rejoindre ».
            intent: Some(if direct { Intent::JoinExistingDm } else { Intent::JoinExisting }),
            confine_to_room: Some(true),
            app_prompt: Some(false),
            // Pas de partage d'écran dans l'essai.
            hide_screensharing: Some(true),
            ..Default::default()
        };
        let settings = WidgetSettings::new_virtual_element_call_widget(properties, config)?;
        let language = language_tags::LanguageTag::parse("fr").ok();
        let theme = if dark { "dark" } else { "light" }.to_owned();
        let url = settings.generate_webview_url(&room, ClientProperties::new(client_id, language, Some(theme))).await?;
        let (driver, handle) = WidgetDriver::new(settings);
        tracing::info!("appel : pilote prêt (salon chiffré : {encrypted}, conversation directe : {direct})");
        Ok(PreparedCall { url, widget_id, driver, handle, room, permissions: Permissions { user_id } })
    }
}

/// Cette clé d'état est-elle une présence d'appel de ce compte ? Les trois
/// formes qu'Element Call écrit : le compte seul, ou le compte suivi de
/// l'appareil et de l'application, avec ou sans `_` devant. Jamais le compte
/// d'un autre, même s'il commence pareil.
pub fn own_member_key(state_key: &str, user_id: &UserId) -> bool {
    let rest = state_key.strip_prefix('_').unwrap_or(state_key);
    match rest.strip_prefix(user_id.as_str()) {
        Some("") => true,
        // Après le compte : `_<appareil>_<application>`, sans autre compte dedans.
        Some(suffix) => suffix.starts_with('_') && suffix.len() > 1 && !suffix.contains('@') && !suffix.contains(':'),
        None => false,
    }
}

fn random_hex() -> Result<String> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("pas d'aléa\u{a0}: {e}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Ce que la page d'appel a le droit de lire et d'envoyer dans le salon.
pub struct Permissions {
    user_id: matrix_sdk::ruma::OwnedUserId,
}

impl CapabilitiesProvider for Permissions {
    async fn acquire_capabilities(&self, requested: Capabilities) -> Capabilities {
        let (granted, refused) = grant(requested, &self.user_id);
        tracing::info!(
            "appel : droits accordés à la page : lire {}, envoyer {} (refusés : {})",
            granted.read.len(),
            granted.send.len(),
            if refused.is_empty() { "aucun".to_owned() } else { refused.join(", ") },
        );
        granted
    }
}

/// Types d'événements d'un appel : signalisation, présence MatrixRTC, clés de
/// l'appel, réactions pendant l'appel (main levée). Ni les messages du salon,
/// ni ses réglages.
fn call_event(event_type: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "m.call.",
        "org.matrix.call.",
        "io.element.call.",
        "m.rtc.",
        // Sonnerie et notification d'appel, présence MatrixRTC, appel décliné.
        "org.matrix.msc4075.",
        "org.matrix.msc4143.",
        "org.matrix.msc4310.",
    ];
    const EXACT: &[&str] = &["m.reaction", "m.room.redaction", "org.matrix.rageshake_request"];
    EXACT.contains(&event_type) || PREFIXES.iter().any(|prefix| event_type.starts_with(prefix))
}

/// Présence dans un appel : le seul état que la page peut écrire, et pour ce
/// compte seulement.
const CALL_MEMBER: &str = "org.matrix.msc3401.call.member";

/// États du salon que la page peut lire : qui est là, le nom du salon, s'il
/// est chiffré, et les présences d'appel. C'est la liste que demande Element
/// Call 0.30 (`src/widget.ts`).
const READABLE_STATE: &[&str] = &[
    "m.room.create",
    "m.room.name",
    "m.room.member",
    "m.room.encryption",
    "io.element.functional_members",
    CALL_MEMBER,
];

fn may_read(filter: &Filter) -> bool {
    match filter {
        Filter::MessageLike(MessageLikeEventFilter::WithType(event_type)) => call_event(&event_type.to_string()),
        Filter::MessageLike(MessageLikeEventFilter::RoomMessageWithMsgtype(_)) => false,
        Filter::State(
            StateEventFilter::WithType(event_type) | StateEventFilter::WithTypeAndStateKey(event_type, _),
        ) => READABLE_STATE.contains(&event_type.to_string().as_str()),
        Filter::ToDevice(filter) => call_event(&filter.event_type.to_string()),
    }
}

fn may_send(filter: &Filter, user_id: &UserId) -> bool {
    match filter {
        Filter::MessageLike(MessageLikeEventFilter::WithType(event_type)) => call_event(&event_type.to_string()),
        Filter::MessageLike(MessageLikeEventFilter::RoomMessageWithMsgtype(_)) => false,
        Filter::State(StateEventFilter::WithTypeAndStateKey(event_type, state_key)) => {
            event_type.to_string() == CALL_MEMBER && state_key.contains(user_id.as_str())
        }
        // Un état sans clé précise vaudrait pour tout le salon.
        Filter::State(StateEventFilter::WithType(_)) => false,
        Filter::ToDevice(filter) => call_event(&filter.event_type.to_string()),
    }
}

/// Garde de la demande ce qui sert à un appel ; rend aussi les types refusés,
/// pour le journal (sans clé d'état : elle contient un identifiant de compte).
pub fn grant(mut requested: Capabilities, user_id: &UserId) -> (Capabilities, Vec<String>) {
    let mut refused = Vec::new();
    let name = |filter: &Filter| match filter {
        Filter::MessageLike(MessageLikeEventFilter::WithType(event_type)) => event_type.to_string(),
        Filter::MessageLike(MessageLikeEventFilter::RoomMessageWithMsgtype(msgtype)) => {
            format!("m.room.message#{msgtype}")
        }
        Filter::State(
            StateEventFilter::WithType(event_type) | StateEventFilter::WithTypeAndStateKey(event_type, _),
        ) => {
            format!("état {event_type}")
        }
        Filter::ToDevice(filter) => format!("vers l'appareil {}", filter.event_type),
    };
    requested.read.retain(|filter| {
        let ok = may_read(filter);
        if !ok {
            refused.push(format!("lire {}", name(filter)));
        }
        ok
    });
    requested.send.retain(|filter| {
        let ok = may_send(filter, user_id);
        if !ok {
            refused.push(format!("envoyer {}", name(filter)));
        }
        ok
    });
    (requested, refused)
}

#[cfg(test)]
mod tests {
    use matrix_sdk::ruma::{
        events::{MessageLikeEventType, StateEventType, ToDeviceEventType},
        user_id,
    };
    use matrix_sdk::widget::ToDeviceEventFilter;
    use serde_json::Value;

    use super::*;

    fn message(event_type: &str) -> Filter {
        Filter::MessageLike(MessageLikeEventFilter::WithType(MessageLikeEventType::from(event_type)))
    }

    fn state(event_type: &str) -> Filter {
        Filter::State(StateEventFilter::WithType(StateEventType::from(event_type)))
    }

    fn state_key(event_type: &str, key: &str) -> Filter {
        Filter::State(StateEventFilter::WithTypeAndStateKey(StateEventType::from(event_type), key.to_owned()))
    }

    fn to_device(event_type: &str) -> Filter {
        Filter::ToDevice(ToDeviceEventFilter::new(ToDeviceEventType::from(event_type)))
    }

    /// Ce qu'Element Call 0.30 demande (`src/widget.ts`) est accordé en entier.
    #[test]
    fn la_demande_d_element_call_est_accordee() {
        let me = user_id!("@camille:exemple.fr");
        let own_keys =
            ["@camille:exemple.fr", "_@camille:exemple.fr_APPAREIL_m.call", "@camille:exemple.fr_APPAREIL_m.call"];
        let exchanged = [
            "org.matrix.rageshake_request",
            "io.element.call.encryption_keys",
            "m.reaction",
            "m.room.redaction",
            "io.element.call.reaction",
            "org.matrix.msc4310.rtc.decline",
            "org.matrix.msc4143.rtc.member",
            "m.rtc.member",
        ];
        let devices = ["m.call.invite", "m.call.candidates", "io.element.call.encryption_keys", "m.rtc.encryption_key"];
        let requested = Capabilities {
            read: exchanged
                .iter()
                .map(|t| message(t))
                .chain(READABLE_STATE.iter().map(|t| state(t)))
                .chain(devices.iter().map(|t| to_device(t)))
                .collect(),
            send: ["org.matrix.msc4075.call.notify", "org.matrix.msc4075.rtc.notification"]
                .iter()
                .chain(exchanged.iter())
                .map(|t| message(t))
                .chain(own_keys.iter().map(|key| state_key(CALL_MEMBER, key)))
                .chain(devices.iter().map(|t| to_device(t)))
                .collect(),
            rtc_transports: true,
            rtc_livekit_get_token: true,
            ..Default::default()
        };
        let (read, send) = (requested.read.len(), requested.send.len());
        let (granted, refused) = grant(requested, me);
        assert_eq!(refused, Vec::<String>::new());
        assert_eq!((granted.read.len(), granted.send.len()), (read, send));
        assert!(granted.rtc_transports && granted.rtc_livekit_get_token);
    }

    /// La demande réelle d'Element Call 0.30.2, relevée en chargeant la page
    /// avec le pont (compte `@essai:exemple.org`, appareil `APPAREIL`) : rien
    /// n'est refusé.
    #[test]
    fn la_demande_relevee_sur_element_call_0_30_2_est_accordee() {
        let me = user_id!("@essai:exemple.org");
        let mut names: Vec<String> = [
            "m.always_on_screen",
            "org.matrix.msc4039.download_file",
            "org.matrix.msc2762.timeline:!salon:exemple.org",
            "org.matrix.msc2762.send.event:org.matrix.msc4075.call.notify",
            "org.matrix.msc2762.send.event:org.matrix.msc4075.rtc.notification",
            "org.matrix.msc2762.send.state_event:org.matrix.msc3401.call.member#@essai:exemple.org",
            "org.matrix.msc2762.send.state_event:org.matrix.msc3401.call.member#_@essai:exemple.org_APPAREIL_m.call",
            "org.matrix.msc2762.send.state_event:org.matrix.msc3401.call.member#@essai:exemple.org_APPAREIL_m.call",
            "org.matrix.msc4157.send.delayed_event",
            "org.matrix.msc4157.update_delayed_event",
            "org.matrix.msc4407.send.sticky_event",
            "org.matrix.msc4407.receive.sticky_event",
            "org.matrix.msc4515.rtc_transports",
            "org.matrix.msc4533.rtc_livekit_get_token",
            "org.matrix.msc4533.rtc_livekit_delegate_delayed_leave",
        ]
        .map(str::to_owned)
        .into();
        let exchanged = [
            "org.matrix.rageshake_request",
            "io.element.call.encryption_keys",
            "m.reaction",
            "m.room.redaction",
            "io.element.call.reaction",
            "org.matrix.msc4310.rtc.decline",
            "org.matrix.msc4143.rtc.member",
            "m.rtc.member",
        ];
        for event_type in exchanged {
            names.push(format!("org.matrix.msc2762.send.event:{event_type}"));
            names.push(format!("org.matrix.msc2762.receive.event:{event_type}"));
        }
        for event_type in READABLE_STATE {
            names.push(format!("org.matrix.msc2762.receive.state_event:{event_type}"));
        }
        let devices = [
            "m.call.invite",
            "m.call.candidates",
            "m.call.answer",
            "m.call.hangup",
            "m.call.reject",
            "m.call.select_answer",
            "m.call.negotiate",
            "m.call.sdp_stream_metadata_changed",
            "org.matrix.call.sdp_stream_metadata_changed",
            "m.call.replaces",
            "io.element.call.encryption_keys",
            "m.rtc.encryption_key",
        ];
        for event_type in devices {
            names.push(format!("org.matrix.msc3819.send.to_device:{event_type}"));
            names.push(format!("org.matrix.msc3819.receive.to_device:{event_type}"));
        }
        let requested: Capabilities = serde_json::from_value(serde_json::json!(names)).unwrap();
        let (read, send) = (requested.read.len(), requested.send.len());
        assert_eq!((read, send), (8 + 6 + 12, 2 + 8 + 3 + 12));
        let (granted, refused) = grant(requested, me);
        assert_eq!(refused, Vec::<String>::new());
        assert_eq!((granted.read.len(), granted.send.len()), (read, send));
        assert!(granted.rtc_transports && granted.rtc_livekit_get_token && granted.send_delayed_event);
    }

    /// Le moteur ne retire que la présence d'appel de son propre compte.
    #[test]
    fn le_moteur_ne_retire_que_sa_propre_presence() {
        let me = user_id!("@camille:exemple.fr");
        for key in
            ["@camille:exemple.fr", "_@camille:exemple.fr_APPAREIL_m.call", "@camille:exemple.fr_APPAREIL_m.call"]
        {
            assert!(own_member_key(key, me), "{key}");
        }
        for key in [
            "",
            "@leo:exemple.fr",
            "_@leo:exemple.fr_APPAREIL_m.call",
            // Un autre compte qui commence pareil, ou un autre serveur.
            "@camille:exemple.fr.ailleurs.org",
            "@camille:exemple.frx_APPAREIL_m.call",
            "@camille2:exemple.fr",
            // Le compte au milieu, ou suivi d'un autre compte.
            "x@camille:exemple.fr",
            "_@leo:exemple.fr_@camille:exemple.fr_APPAREIL_m.call",
            "@camille:exemple.fr_@leo:exemple.fr",
            "@camille:exemple.fr_",
            "__@camille:exemple.fr",
        ] {
            assert!(!own_member_key(key, me), "{key}");
        }
    }

    /// Les messages du salon, ses réglages et la présence d'appel d'un autre
    /// compte ne sont jamais accordés, même demandés.
    #[test]
    fn rien_au_dela_de_l_appel() {
        let me = user_id!("@camille:exemple.fr");
        let requested = Capabilities {
            read: vec![message("m.room.message"), message("m.room.encrypted"), state("m.room.power_levels")],
            send: vec![
                message("m.room.message"),
                Filter::MessageLike(MessageLikeEventFilter::RoomMessageWithMsgtype("m.text".into())),
                state("m.room.name"),
                state(CALL_MEMBER),
                state_key(CALL_MEMBER, "@leo:exemple.fr"),
                state_key("m.room.power_levels", ""),
                to_device("m.room_key"),
            ],
            ..Default::default()
        };
        let (granted, refused) = grant(requested, me);
        assert!(granted.read.is_empty() && granted.send.is_empty());
        assert_eq!(refused.len(), 10);
    }

    // ------------------------------------------- le service de jetons
    //
    // Sur le banc d'essai du moteur : faux serveur Matrix, faux service de
    // jetons, sans réseau.

    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use matrix_sdk::{
        ruma::{authentication::TokenType, device_id, room_id, server_name},
        test_utils::{
            mocks::MatrixMockServer,
            wiremock::{
                Mock, MockServer, ResponseTemplate,
                matchers::{method, path, path_regex},
            },
        },
    };
    use serde_json::json;

    use crate::matrix::{
        rooms_tests::{joined, open_session, state as event, sync},
        session_tests::user_id as own_id,
    };

    const ROOM: &str = "!salon:localhost";
    const OTHER: &str = "@autre:localhost";
    const OPENID: &str = "JETON-OPENID-A-NE-PAS-ECRIRE";
    const LIVEKIT: &str = "JETON-LIVEKIT-A-NE-PAS-ECRIRE";

    fn now() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
    }

    /// La présence d'appel d'un participant, telle qu'Element Call 0.30
    /// l'écrit : il publie par le service qu'il déclare.
    fn presence(user: &str, device: &str, service: &str) -> Value {
        event(
            CALL_MEMBER,
            &format!("_{user}_{device}_m.call"),
            user,
            &format!("$appel-{device}"),
            now(),
            json!({
                "application": "m.call",
                "call_id": "",
                "scope": "m.room",
                "device_id": device,
                "expires": 14_400_000,
                "focus_active": { "type": "livekit", "focus_selection": "multi_sfu" },
                "foci_preferred": [{ "type": "livekit", "livekit_service_url": service, "livekit_alias": ROOM }],
            }),
        )
    }

    /// Un salon rejoint, avec ces présences d'appel.
    fn room(presences: Vec<Value>) -> Value {
        let me = own_id();
        let mut events = vec![
            event("m.room.create", "", OTHER, "$creation", 1, json!({ "creator": OTHER, "room_version": "10" })),
            event("m.room.member", OTHER, OTHER, "$autre", 2, json!({ "membership": "join" })),
            event(
                "m.room.member",
                "@tiers:localhost",
                "@tiers:localhost",
                "$tiers",
                3,
                json!({ "membership": "join" }),
            ),
            event("m.room.member", &me, &me, "$moi", 4, json!({ "membership": "join" })),
        ];
        events.extend(presences);
        json!({ "next_batch": "s1", "rooms": { "join": { ROOM: joined(events, vec![]) } } })
    }

    /// Le serveur Matrix donne un jeton OpenID ; `times` : combien de fois au plus.
    async fn openid(server: &MatrixMockServer, times: u64) {
        Mock::given(method("POST"))
            .and(path_regex("^/_matrix/client/v3/user/.+/openid/request_token$"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": OPENID,
                "token_type": "Bearer",
                "matrix_server_name": "localhost",
                "expires_in": 3600,
            })))
            .expect(times)
            .mount(server.server())
            .await;
    }

    /// Un service de jetons qui répond ceci à `/sfu/get`.
    async fn token_service(answer: ResponseTemplate) -> MockServer {
        let service = MockServer::start().await;
        Mock::given(method("POST")).and(path("/sfu/get")).respond_with(answer).mount(&service).await;
        service
    }

    /// Les demandes de jeton reçues. Elles seules : les faux serveurs viennent
    /// d'une réserve commune, où peut arriver la requête tardive d'un essai voisin.
    async fn token_requests(service: &MockServer) -> Vec<matrix_sdk::test_utils::wiremock::Request> {
        let mut received = service.received_requests().await.unwrap();
        received.retain(|request| request.url.path() == "/sfu/get");
        received
    }

    fn good_answer() -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({ "url": "wss://appels.exemple.fr", "jwt": LIVEKIT }))
    }

    fn asked(service: &str) -> TokenRequest {
        let token = OpenIdToken::new(
            OPENID.into(),
            TokenType::Bearer,
            server_name!("localhost").to_owned(),
            Duration::from_secs(3600),
        );
        TokenRequest::new(service, room_id!("!salon:localhost"), device_id!("APPAREIL"), &token).unwrap()
    }

    /// Sans appel en cours, rien ne part : ni demande de jeton OpenID au
    /// serveur, ni demande au service de jetons. Afficher l'état d'un salon ne
    /// demande rien non plus.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn sans_appel_en_cours_rien_ne_part() {
        let server = MatrixMockServer::new().await;
        openid(&server, 0).await;
        let bench = open_session(&server).await;
        sync(&bench, &server, room(vec![])).await;
        let service = token_service(good_answer()).await;

        assert_eq!(bench.service.call_state(ROOM).await.unwrap(), CallState { en_cours: false, participants: 0 });
        assert!(bench.service.calls_in_progress().await.is_empty());
        let refused = bench.service.call_server(ROOM, &service.uri()).await.unwrap_err();
        assert_eq!(refused.to_string(), "Aucun appel en cours dans cette conversation.");
        let refused = bench.service.call_token_service(ROOM).await.unwrap_err();
        assert_eq!(refused.to_string(), "Aucun appel en cours dans cette conversation.");
        assert!(bench.service.call_prepare(ROOM, "alpaga-appel://localhost/index.html", "essai", false).await.is_err());
        assert_eq!(token_requests(&service).await.len(), 0);
    }

    /// Un appel est en cours : l'afficher ne demande rien ; rejoindre envoie une
    /// seule demande au service de jetons, avec le jeton OpenID et sans le jeton
    /// d'accès du compte ni en-tête d'autorisation. Du jeton LiveKit reçu, il ne
    /// reste que l'adresse du serveur.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ce_qui_part_au_service_de_jetons() {
        let server = MatrixMockServer::new().await;
        openid(&server, 1).await;
        let bench = open_session(&server).await;
        let service = token_service(good_answer()).await;
        sync(&bench, &server, room(vec![presence(OTHER, "AUTRE", &service.uri())])).await;

        assert_eq!(bench.service.call_state(ROOM).await.unwrap(), CallState { en_cours: true, participants: 1 });
        assert_eq!(bench.service.call_elsewhere(ROOM, &service.uri()).await.unwrap(), 0);
        assert_eq!(token_requests(&service).await.len(), 0, "afficher l'état ne demande rien");

        assert_eq!(bench.service.call_server(ROOM, &service.uri()).await.unwrap(), "wss://appels.exemple.fr");
        let requests = token_requests(&service).await;
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.url.path(), "/sfu/get");
        for forbidden in ["authorization", "cookie", "proxy-authorization"] {
            assert!(!request.headers.contains_key(forbidden), "{forbidden}");
        }
        assert_eq!(request.headers["user-agent"], "matrix-rust-sdk");
        let client = bench.service.client().await.unwrap();
        let access_token = client.access_token().unwrap();
        let body = String::from_utf8(request.body.clone()).unwrap();
        assert!(!body.contains(&access_token), "le jeton d'accès du compte est parti");
        let headers = format!("{:?}", request.headers);
        assert!(!headers.contains(&access_token) && !request.url.as_str().contains(&access_token));
        let sent: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            sent,
            json!({
                "room": ROOM,
                "device_id": client.device_id().unwrap(),
                "openid_token": {
                    "access_token": OPENID,
                    "token_type": "Bearer",
                    "matrix_server_name": "localhost",
                    "expires_in": 3600,
                },
            })
        );
    }

    /// L'onglet vide liste les appels en cours des salons du compte sans rien
    /// demander : ni jeton OpenID, ni service de jetons.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn les_appels_en_cours_se_lisent_sans_reseau() {
        let server = MatrixMockServer::new().await;
        openid(&server, 0).await;
        let bench = open_session(&server).await;
        let service = token_service(good_answer()).await;
        sync(&bench, &server, room(vec![presence(OTHER, "AUTRE", &service.uri())])).await;
        let calls = bench.service.calls_in_progress().await;
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, ROOM);
        assert!(!calls[0].1.is_empty());
        assert_eq!(token_requests(&service).await.len(), 0);
    }

    /// Un participant qui déclare un autre service d'appel que celui du compte
    /// est compté, une fois, quel que soit le nombre de ses appareils ; pas
    /// celui qui a un appareil sur le service du compte ; jamais soi-même.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn les_participants_d_un_autre_service_sont_comptes() {
        let server = MatrixMockServer::new().await;
        let bench = open_session(&server).await;
        let ours = "https://jetons.exemple.fr";
        let presences = vec![
            presence(OTHER, "A1", "https://jetons.ailleurs.example"),
            presence(OTHER, "A2", "https://jetons.ailleurs.example/"),
            presence("@tiers:localhost", "T1", "https://jetons.ailleurs.example"),
            presence("@tiers:localhost", "T2", "https://jetons.exemple.fr/"),
            presence(&own_id(), "M1", "https://jetons.ailleurs.example"),
        ];
        sync(&bench, &server, room(presences)).await;
        assert_eq!(bench.service.call_elsewhere(ROOM, ours).await.unwrap(), 1);
        assert_eq!(bench.service.call_elsewhere(ROOM, "https://jetons.ailleurs.example").await.unwrap(), 0);
    }

    /// Un renvoi est un échec, et le jeton OpenID n'est pas redonné au serveur
    /// indiqué : il ne reçoit aucune demande.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_renvoi_n_est_jamais_suivi() {
        let elsewhere = token_service(good_answer()).await;
        for status in [301, 302, 303, 307, 308] {
            let location = format!("{}/sfu/get", elsewhere.uri());
            let service =
                token_service(ResponseTemplate::new(status).insert_header("location", location.as_str())).await;
            let refused = ask_server(&token_client().unwrap(), asked(&service.uri())).await.unwrap_err();
            assert_eq!(refused.to_string(), "le service de jetons renvoie ailleurs", "{status}");
            assert_eq!(token_requests(&service).await.len(), 1);
        }
        assert_eq!(token_requests(&elsewhere).await.len(), 0, "le jeton OpenID a suivi un renvoi");
    }

    /// La réponse est bornée, et aucune erreur ne répète ce qui est parti ou
    /// revenu : ni jeton, ni adresse.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn la_reponse_est_bornee_et_les_erreurs_ne_repetent_rien() {
        let http = token_client().unwrap();
        let long = json!({ "url": "wss://appels.exemple.fr", "jwt": "j".repeat(TOKEN_ANSWER_LIMIT) });
        let answers = [
            (ResponseTemplate::new(200).set_body_json(long), "réponse du service de jetons trop longue"),
            (
                ResponseTemplate::new(200).set_body_string(format!("pas du json {LIVEKIT}")),
                "réponse du service de jetons sans adresse de serveur",
            ),
            (
                ResponseTemplate::new(200).set_body_json(json!({ "jwt": LIVEKIT })),
                "réponse du service de jetons sans adresse de serveur",
            ),
            (
                ResponseTemplate::new(200).set_body_json(json!({ "url": 3, "jwt": LIVEKIT })),
                "réponse du service de jetons sans adresse de serveur",
            ),
            (
                ResponseTemplate::new(403).set_body_string(format!("{OPENID} {LIVEKIT}")),
                "le service de jetons répond 403",
            ),
            (ResponseTemplate::new(500).set_body_string(LIVEKIT), "le service de jetons répond 500"),
        ];
        for (answer, expected) in answers {
            let service = token_service(answer).await;
            let refused = format!("{:#}", ask_server(&http, asked(&service.uri())).await.unwrap_err());
            assert_eq!(refused, expected);
        }
        // Un service qui coupe toute connexion : l'erreur ne dit ni l'adresse, ni le jeton.
        // Son port reste tenu jusqu'à la fin de l'essai : libéré, il pourrait être repris
        // par le faux service d'un essai voisin, qui recevrait alors cette demande.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gone = format!("http://{}", listener.local_addr().unwrap());
        let cutting = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                drop(stream);
            }
        });
        let refused = format!("{:#}", ask_server(&http, asked(&gone)).await.unwrap_err());
        assert!(refused.starts_with("service de jetons injoignable"), "{refused}");
        assert!(
            !refused.contains(OPENID) && !refused.contains("127.0.0.1") && !refused.contains("sfu/get"),
            "{refused}"
        );
        cutting.abort();
        // Une réponse juste sous la borne passe.
        let fits = json!({ "url": "wss://appels.exemple.fr", "jwt": "j".repeat(TOKEN_ANSWER_LIMIT - 64) });
        let service = token_service(ResponseTemplate::new(200).set_body_json(fits)).await;
        assert_eq!(ask_server(&http, asked(&service.uri())).await.unwrap(), "wss://appels.exemple.fr");
    }

    /// Le client de cette demande a les réglages de celui du chat (nom, proxys,
    /// en-têtes par défaut), sauf deux : il ne suit aucun renvoi, et son délai
    /// est plus court.
    #[test]
    fn le_client_des_jetons_ressemble_a_celui_du_chat() {
        let ours = format!("{:?}", token_client().unwrap());
        let chat = format!("{:?}", crate::matrix::http::client().unwrap());
        assert!(ours.contains("redirect_policy: \"Policy(None)\""), "{ours}");
        assert!(ours.contains("\"user-agent\": \"matrix-rust-sdk\""), "{ours}");
        assert!(!ours.contains("authorization") && !ours.contains("cookie"), "{ours}");
        let common = |text: &str| {
            let kept = text.split(", ").filter(|part| !part.contains("Timeout") && !part.contains("redirect_policy"));
            kept.collect::<Vec<_>>().join(", ")
        };
        assert_eq!(common(&ours), common(&chat));
    }

    /// Ce qu'une présence d'appel déclare.
    #[test]
    fn ce_qu_une_presence_d_appel_declare() {
        let ours = "https://jetons.exemple.fr";
        let with = |service: &str| json!({ "foci_preferred": [{ "type": "livekit", "livekit_service_url": service }] });
        assert_eq!(declares(&with("https://jetons.exemple.fr"), ours), Declared::Ours);
        assert_eq!(declares(&with("https://jetons.exemple.fr/"), ours), Declared::Ours);
        assert_eq!(declares(&with("https://JETONS.exemple.fr:443"), ours), Declared::Ours);
        assert_eq!(declares(&with("https://jetons.ailleurs.example"), ours), Declared::Other);
        assert_eq!(declares(&with("http://jetons.exemple.fr"), ours), Declared::Other);
        assert_eq!(declares(&with("https://jetons.exemple.fr/autre"), ours), Declared::Other);
        assert_eq!(declares(&with("https://jetons.exemple.fr.ailleurs.example"), ours), Declared::Other);
        assert_eq!(declares(&with("pas une adresse"), ours), Declared::Other);
        // Ancienne forme, sous `memberships` : lue de même.
        let legacy =
            json!({ "memberships": [{ "foci_active": [{ "type": "livekit", "livekit_service_url": ours }] }] });
        assert_eq!(declares(&legacy, ours), Declared::Ours);
        // Rien de déclaré, présence retirée, autre transport : pas compté.
        for content in [
            json!({}),
            json!({ "foci_preferred": [] }),
            json!({ "foci_preferred": [{ "type": "autre" }] }),
            json!(null),
        ] {
            assert_eq!(declares(&content, ours), Declared::Nothing, "{content}");
        }
    }

    /// La demande ne s'écrit nulle part : son type n'a pas de forme de débogage,
    /// et son corps ne porte que le salon, l'appareil et le jeton OpenID.
    #[test]
    fn la_demande_ne_porte_que_le_necessaire() {
        let request = asked("https://jetons.exemple.fr/");
        assert_eq!(request.endpoint.as_str(), "https://jetons.exemple.fr/sfu/get");
        let body: Value = serde_json::from_str(&request.body).unwrap();
        let mut keys: Vec<&str> = body.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["device_id", "openid_token", "room"]);
    }
}
