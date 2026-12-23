//! Ce que l'écran d'un appel a le droit de lire et d'envoyer dans le salon.
//!
//! La page demande une liste de droits au pilote du SDK ; [`grant`] n'en garde
//! que ce qui sert à un appel déjà en cours. Ni les messages du salon, ni ses
//! réglages, ni ses clés. Les noms d'événements sont ceux que les clients de
//! Tchap s'échangent pendant un appel : ils ne dépendent pas de l'écran.

use matrix_sdk::{
    ruma::{OwnedUserId, UserId},
    widget::{Capabilities, CapabilitiesProvider, Filter, MessageLikeEventFilter, StateEventFilter},
};

use super::{CALL_MEMBER, own_member_key};

/// Les droits de la page d'appel de ce compte.
pub struct Permissions {
    pub user_id: OwnedUserId,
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
/// l'appel, réactions pendant l'appel (main levée, et la baisser). Ni les
/// messages du salon, ni ses réglages.
fn call_event(event_type: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "m.call.",
        "org.matrix.call.",
        "io.element.call.",
        "m.rtc.",
        // Présence MatrixRTC, appel décliné.
        "org.matrix.msc4143.",
        "org.matrix.msc4310.",
    ];
    const EXACT: &[&str] = &["m.reaction", "m.room.redaction", "org.matrix.rageshake_request"];
    !rings(event_type) && (EXACT.contains(&event_type) || PREFIXES.iter().any(|prefix| event_type.starts_with(prefix)))
}

/// Les événements qui font sonner un appel chez les membres du salon. Jamais
/// accordés : on rejoint un appel, on n'en lance pas. Même si l'appel s'est fini
/// pendant que la page chargeait, personne n'est prévenu.
fn rings(event_type: &str) -> bool {
    event_type.starts_with("org.matrix.msc4075.")
        || matches!(event_type, "m.call.notify" | "m.rtc.notification" | "m.call.ring")
}

/// États du salon que la page peut lire : qui est là, le nom du salon, s'il est
/// chiffré, et les présences d'appel.
pub const READABLE_STATE: &[&str] = &[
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
        // Le seul état que la page peut écrire : la présence d'appel de ce compte.
        Filter::State(StateEventFilter::WithTypeAndStateKey(event_type, state_key)) => {
            event_type.to_string() == CALL_MEMBER && own_member_key(state_key, user_id)
        }
        // Un état sans clé précise vaudrait pour tout le salon.
        Filter::State(StateEventFilter::WithType(_)) => false,
        Filter::ToDevice(filter) => call_event(&filter.event_type.to_string()),
    }
}

/// Le nom d'un droit refusé, pour le journal. Sans clé d'état : elle contient
/// un identifiant de compte.
fn name(filter: &Filter) -> String {
    match filter {
        Filter::MessageLike(MessageLikeEventFilter::WithType(event_type)) => event_type.to_string(),
        Filter::MessageLike(MessageLikeEventFilter::RoomMessageWithMsgtype(msgtype)) => {
            format!("m.room.message#{msgtype}")
        }
        Filter::State(
            StateEventFilter::WithType(event_type) | StateEventFilter::WithTypeAndStateKey(event_type, _),
        ) => format!("état {event_type}"),
        Filter::ToDevice(filter) => format!("vers l'appareil {}", filter.event_type),
    }
}

/// Garde de la demande ce qui sert à un appel ; rend aussi ce qui est refusé.
pub fn grant(requested: Capabilities, user_id: &UserId) -> (Capabilities, Vec<String>) {
    let mut refused = Vec::new();
    let mut keep = |filters: Vec<Filter>, verb: &str, allowed: &dyn Fn(&Filter) -> bool| -> Vec<Filter> {
        let (kept, denied): (Vec<_>, Vec<_>) = filters.into_iter().partition(|filter| allowed(filter));
        refused.extend(denied.iter().map(|filter| format!("{verb} {}", name(filter))));
        kept
    };
    let read = keep(requested.read, "lire", &may_read);
    let send = keep(requested.send, "envoyer", &|filter| may_send(filter, user_id));
    // Un par un, sans valeur par défaut : un droit que le SDK ajouterait demain
    // arrête la compilation, il ne s'ouvre pas en silence.
    let granted = Capabilities {
        read,
        send,
        requires_client: requested.requires_client,
        // Le départ programmé : le serveur retire la présence d'un appareil disparu.
        send_delayed_event: requested.send_delayed_event,
        update_delayed_event: requested.update_delayed_event,
        rtc_livekit_delegate_delayed_leave: requested.rtc_livekit_delegate_delayed_leave,
        // Les photos de profil des participants.
        download_file: requested.download_file,
        rtc_transports: requested.rtc_transports,
        rtc_livekit_get_token: requested.rtc_livekit_get_token,
    };
    (granted, refused)
}

#[cfg(test)]
mod tests {
    use matrix_sdk::{
        ruma::{
            events::{MessageLikeEventType, StateEventType, ToDeviceEventType},
            user_id,
        },
        widget::ToDeviceEventFilter,
    };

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

    /// La demande réelle d'Element Call 0.30.2, relevée en chargeant la page
    /// avec le pont (compte `@essai:exemple.org`, appareil `APPAREIL`) : tout est
    /// accordé, sauf de quoi faire sonner l'appel chez les membres du salon.
    #[test]
    fn la_demande_relevee_sur_element_call_0_30_2_est_accordee_sauf_la_sonnerie() {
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
        assert_eq!(refused, ["envoyer org.matrix.msc4075.call.notify", "envoyer org.matrix.msc4075.rtc.notification"]);
        assert_eq!((granted.read.len(), granted.send.len()), (read, send - 2));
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
            read: vec![
                message("m.room.message"),
                message("m.room.encrypted"),
                state("m.room.power_levels"),
                to_device("m.room_key"),
            ],
            send: vec![
                message("m.room.message"),
                Filter::MessageLike(MessageLikeEventFilter::RoomMessageWithMsgtype("m.text".into())),
                state("m.room.name"),
                state(CALL_MEMBER),
                state_key(CALL_MEMBER, "@leo:exemple.fr"),
                state_key(CALL_MEMBER, "_@leo:exemple.fr_@camille:exemple.fr_APPAREIL_m.call"),
                state_key("m.room.power_levels", ""),
                to_device("m.room_key"),
                to_device("m.forwarded_room_key"),
                to_device("m.secret.send"),
                message("m.call.notify"),
                message("m.rtc.notification"),
            ],
            ..Default::default()
        };
        let (granted, refused) = grant(requested, me);
        assert!(granted.read.is_empty() && granted.send.is_empty());
        assert_eq!(refused.len(), 16);
    }
}
