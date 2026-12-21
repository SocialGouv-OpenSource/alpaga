//! Essai d'appel (jamais fusionné) : la part du moteur.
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
    ruma::{RoomId, UserId},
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
    /// Service de jetons LiveKit annoncé par le serveur, s'il y en a un.
    pub livekit_service_url: Option<String>,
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

    /// `page` : l'adresse d'Element Call embarqué. `client_id` dit à la page
    /// quelle app l'embarque.
    pub async fn call_prepare(&self, room_id: &str, page: &str, client_id: &str, dark: bool) -> Result<PreparedCall> {
        let room = self.call_room(room_id).await?;
        // Rejoindre seulement. Sans appel en cours, Element Call en lancerait
        // un et préviendrait tout le salon (`rtc.notification`) : au premier
        // essai, un bouton de secours l'a fait dans une conversation directe.
        if !room.has_active_room_call() {
            anyhow::bail!("Aucun appel en cours dans cette conversation.");
        }
        let client = room.client();
        let user_id = client.user_id().context("non connecté")?.to_owned();

        // Ce que le serveur annonce pour les appels : dans le journal, et en
        // secours pour la page si elle ne l'obtient pas par le pilote.
        let livekit_service_url = match client.discover_rtc_transports().await {
            Ok(Some(transports)) => {
                let described: Vec<serde_json::Value> =
                    transports.iter().filter_map(|transport| serde_json::to_value(transport).ok()).collect();
                tracing::info!("appel : transports annoncés par le serveur : {}", serde_json::Value::from(described.clone()));
                described
                    .iter()
                    .filter(|transport| transport["type"] == "livekit")
                    .find_map(|transport| transport["livekit_service_url"].as_str().map(str::to_owned))
            }
            Ok(None) => {
                tracing::warn!("appel : le serveur n'annonce aucun transport d'appel");
                None
            }
            Err(error) => {
                tracing::warn!("appel : transports d'appel illisibles : {error}");
                None
            }
        };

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
        Ok(PreparedCall {
            url,
            widget_id,
            driver,
            handle,
            room,
            permissions: Permissions { user_id },
            livekit_service_url,
        })
    }
}

fn random_hex() -> Result<String> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("pas d'aléa : {e}"))?;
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
        Filter::State(StateEventFilter::WithType(event_type) | StateEventFilter::WithTypeAndStateKey(event_type, _)) => {
            READABLE_STATE.contains(&event_type.to_string().as_str())
        }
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
        Filter::MessageLike(MessageLikeEventFilter::RoomMessageWithMsgtype(msgtype)) => format!("m.room.message#{msgtype}"),
        Filter::State(StateEventFilter::WithType(event_type) | StateEventFilter::WithTypeAndStateKey(event_type, _)) => {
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
        let own_keys = ["@camille:exemple.fr", "_@camille:exemple.fr_APPAREIL_m.call", "@camille:exemple.fr_APPAREIL_m.call"];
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
}
