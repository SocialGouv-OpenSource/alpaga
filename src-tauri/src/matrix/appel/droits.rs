//! Ce que la page d'un appel a le droit de lire et d'envoyer dans le salon.
//!
//! La page demande une liste de droits au pilote du SDK ; [`grant`] n'en garde
//! que ce que la page d'Alpaga demande pour un appel déjà en cours : la présence
//! d'appel de cet appareil, les clés de l'appel et le départ programmé. Ni les
//! messages du salon, ni ses réglages, ni ses clés.

use matrix_sdk::{
    ruma::{OwnedDeviceId, OwnedUserId},
    widget::{Capabilities, CapabilitiesProvider, Filter, MessageLikeEventFilter, StateEventFilter},
};

use super::{CALL_MEMBER, own_device_keys};

/// Les droits de la page d'appel de cet appareil.
pub struct Permissions {
    pub user_id: OwnedUserId,
    pub device_id: OwnedDeviceId,
}

impl CapabilitiesProvider for Permissions {
    async fn acquire_capabilities(&self, requested: Capabilities) -> Capabilities {
        let (granted, refused) = grant(requested, &own_device_keys(&self.user_id, &self.device_id));
        // Le nombre seulement : la page choisit les noms de ce qu'elle demande.
        tracing::info!(
            "appel : droits accordés à la page : lire {}, envoyer {} (refusés : {})",
            granted.read.len(),
            granted.send.len(),
            refused.len(),
        );
        granted
    }
}

/// Les clés de l'appel, d'un appareil à l'autre : le nom d'aujourd'hui, et celui de
/// la version stable.
pub const CALL_KEYS: &[&str] = &["io.element.call.encryption_keys", "m.rtc.encryption_key"];

/// États du salon que la page peut lire : qui est là, le nom du salon, s'il est
/// chiffré, et les présences d'appel.
pub const READABLE_STATE: &[&str] =
    &["m.room.create", "m.room.name", "m.room.member", "m.room.encryption", CALL_MEMBER];

fn may_read(filter: &Filter) -> bool {
    match filter {
        // Aucun message du salon, d'aucun type.
        Filter::MessageLike(_) => false,
        Filter::State(
            StateEventFilter::WithType(event_type) | StateEventFilter::WithTypeAndStateKey(event_type, _),
        ) => READABLE_STATE.contains(&event_type.to_string().as_str()),
        Filter::ToDevice(filter) => CALL_KEYS.contains(&filter.event_type.to_string().as_str()),
    }
}

fn may_send(filter: &Filter, keys: &[String]) -> bool {
    match filter {
        // Rien qui s'affiche, qui sonne ou qui supprime.
        Filter::MessageLike(_) => false,
        // Le seul état que la page peut écrire : la présence d'appel de cet appareil.
        Filter::State(StateEventFilter::WithTypeAndStateKey(event_type, state_key)) => {
            event_type.to_string() == CALL_MEMBER && keys.contains(state_key)
        }
        // Un état sans clé précise vaudrait pour tout le salon.
        Filter::State(StateEventFilter::WithType(_)) => false,
        Filter::ToDevice(filter) => CALL_KEYS.contains(&filter.event_type.to_string().as_str()),
    }
}

/// Le nom d'un droit refusé, pour les essais. Sans clé d'état : elle contient un
/// identifiant de compte.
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

/// Garde de la demande ce qui sert à un appel ; rend aussi ce qui est refusé. `keys` :
/// les clés d'état de cet appareil.
pub fn grant(requested: Capabilities, keys: &[String]) -> (Capabilities, Vec<String>) {
    let mut refused = Vec::new();
    let mut keep = |filters: Vec<Filter>, verb: &str, allowed: &dyn Fn(&Filter) -> bool| -> Vec<Filter> {
        let (kept, denied): (Vec<_>, Vec<_>) = filters.into_iter().partition(|filter| allowed(filter));
        refused.extend(denied.iter().map(|filter| format!("{verb} {}", name(filter))));
        kept
    };
    let read = keep(requested.read, "lire", &may_read);
    let send = keep(requested.send, "envoyer", &|filter| may_send(filter, keys));
    // Un par un, sans valeur par défaut : un droit que le SDK ajouterait demain
    // arrête la compilation, il ne s'ouvre pas en silence.
    let granted = Capabilities {
        read,
        send,
        requires_client: false,
        // Le départ programmé : le serveur retire la présence d'un appareil disparu.
        send_delayed_event: requested.send_delayed_event,
        update_delayed_event: requested.update_delayed_event,
        // Ce que la page d'Alpaga ne demande pas.
        rtc_livekit_delegate_delayed_leave: false,
        download_file: false,
        rtc_transports: false,
        rtc_livekit_get_token: false,
    };
    (granted, refused)
}

#[cfg(test)]
mod tests {
    use matrix_sdk::{
        ruma::{
            device_id,
            events::{MessageLikeEventType, StateEventType, ToDeviceEventType},
            user_id,
        },
        widget::ToDeviceEventFilter,
    };

    use super::*;
    use crate::matrix::appel::own_member_key;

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

    fn keys() -> [String; 2] {
        own_device_keys(user_id!("@camille:exemple.fr"), device_id!("APPAREIL"))
    }

    /// Ce que demande la page d'Alpaga (les droits que `matrix-js-sdk` lui fait
    /// demander) : tout est accordé, et rien d'autre ne l'est.
    #[test]
    fn la_demande_de_la_page_est_accordee() {
        let mut names: Vec<String> = [
            "org.matrix.msc2762.send.state_event:org.matrix.msc3401.call.member#@camille:exemple.fr_APPAREIL_m.call",
            "org.matrix.msc2762.send.state_event:org.matrix.msc3401.call.member#_@camille:exemple.fr_APPAREIL_m.call",
            "org.matrix.msc4157.send.delayed_event",
            "org.matrix.msc4157.update_delayed_event",
        ]
        .map(str::to_owned)
        .into();
        for event_type in READABLE_STATE {
            names.push(format!("org.matrix.msc2762.receive.state_event:{event_type}"));
        }
        for event_type in CALL_KEYS {
            names.push(format!("org.matrix.msc3819.send.to_device:{event_type}"));
            names.push(format!("org.matrix.msc3819.receive.to_device:{event_type}"));
        }
        let requested: Capabilities = serde_json::from_value(serde_json::json!(names)).unwrap();
        let (read, send) = (requested.read.len(), requested.send.len());
        assert_eq!((read, send), (5 + 2, 2 + 2));
        let (granted, refused) = grant(requested, &keys());
        assert_eq!(refused, Vec::<String>::new());
        assert_eq!((granted.read.len(), granted.send.len()), (read, send));
        assert!(granted.send_delayed_event && granted.update_delayed_event);
    }

    /// Ce que la page d'Alpaga ne demande pas reste fermé, même demandé : les
    /// réactions, les suppressions, les autres appareils du compte.
    #[test]
    fn ce_que_la_page_ne_demande_pas_est_refuse() {
        let requested = Capabilities {
            read: vec![message("m.reaction"), message("m.call.invite"), state("io.element.functional_members")],
            send: vec![
                message("m.reaction"),
                message("m.room.redaction"),
                message("m.call.member"),
                message("org.matrix.msc4143.rtc.member"),
                to_device("m.call.invite"),
                state_key(CALL_MEMBER, "@camille:exemple.fr"),
                state_key(CALL_MEMBER, "_@camille:exemple.fr_TELEPHONE_m.call"),
            ],
            rtc_transports: true,
            rtc_livekit_get_token: true,
            rtc_livekit_delegate_delayed_leave: true,
            download_file: true,
            requires_client: true,
            ..Default::default()
        };
        let (granted, _) = grant(requested, &keys());
        assert!(granted.read.is_empty() && granted.send.is_empty());
        assert!(!granted.rtc_transports && !granted.rtc_livekit_get_token && !granted.download_file);
        assert!(!granted.rtc_livekit_delegate_delayed_leave && !granted.requires_client);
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
            "@camille:exemple.fr.ailleurs.test",
            "@camille:exemple.frx.test_APPAREIL_m.call",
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
        let (granted, refused) = grant(requested, &keys());
        assert!(granted.read.is_empty() && granted.send.is_empty());
        assert_eq!(refused.len(), 16);
    }
}
