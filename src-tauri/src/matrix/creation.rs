//! Ce qu'Alpaga demande au serveur pour créer un canal : les réglages du client officiel Tchap
//! (tchap-web-v4, `createTchapRoom.ts`, relu le 01/01/2027).
//!
//! - **Canal** (ouvert à l'équipe, ou sur invitation) : chiffré, historique visible à partir de
//!   l'arrivée, hors de l'annuaire, ouvert ou non aux externes.
//! - **Forum** (#1750) : ouvert à tous les agents, donc **non chiffré**. Il est dans l'annuaire de
//!   Tchap, son historique entier se lit en arrivant, et les externes n'y entrent jamais.
//!
//! Un forum n'existe que sur Tchap. Sur un autre serveur Matrix, rien ne dit qui pourrait entrer
//! dans un salon public, ni que le serveur accepte de le publier : la demande est refusée ici.

use anyhow::{Result, anyhow};
use matrix_sdk::ruma::{
    EventEncryptionAlgorithm, RoomId, ServerName,
    api::client::room::{
        Visibility,
        create_room::v3::{Request, RoomPreset},
    },
    events::{
        InitialStateEvent,
        room::{
            encryption::RoomEncryptionEventContent,
            history_visibility::{HistoryVisibility, RoomHistoryVisibilityEventContent},
            join_rules::{AllowRule, JoinRule, RoomJoinRulesEventContent},
        },
        space::parent::SpaceParentEventContent,
    },
    serde::Raw,
};
use serde_json::{json, value::to_raw_value};

use super::ACCESS_RULES_EVENT;
use crate::model::NewChannel;

/// Serveur dont les forums restent entre ses agents, sauf choix contraire dans Tchap : le client
/// officiel y coupe la fédération par défaut (`getRoomFederationOptions`, `TchapUtils.ts`).
const CLOSED_FORUMS: &str = "agent.intradef.tchap.gouv.fr";

/// Le canal s'ouvre aux membres de son équipe, et à eux seuls.
pub(super) fn team_only(input: &NewChannel) -> bool {
    input.team_id.is_some() && input.access == "team"
}

/// La demande de création. `team` : l'équipe où le canal sera rangé ; `server` : celui de l'agent ;
/// `tchap` : ce serveur est Tchap. Un accès inconnu donne le plus fermé, sur invitation.
pub(super) fn request(
    input: &NewChannel,
    name: &str,
    team: Option<&RoomId>,
    server: &ServerName,
    tchap: bool,
) -> Result<Request> {
    let forum = input.access == "forum";
    if forum && !tchap {
        return Err(anyhow!("Un forum ne se crée que sur Tchap."));
    }

    let history = if forum { HistoryVisibility::Shared } else { HistoryVisibility::Invited };
    let mut state =
        vec![InitialStateEvent::with_empty_state_key(RoomHistoryVisibilityEventContent::new(history)).to_raw_any()];
    if !forum {
        let encryption = RoomEncryptionEventContent::new(EventEncryptionAlgorithm::MegolmV1AesSha2);
        state.push(InitialStateEvent::with_empty_state_key(encryption).to_raw_any());
    }
    // Règle d'accès Tchap : « restricted » ferme le canal aux externes, « unrestricted » le leur
    // ouvre (le serveur interdit ensuite de revenir en arrière). Un forum leur est toujours fermé.
    if tchap {
        let rule = if input.external && !forum { "unrestricted" } else { "restricted" };
        state.push(Raw::from_json(to_raw_value(&json!({
            "type": ACCESS_RULES_EVENT,
            "state_key": "",
            "content": { "rule": rule },
        }))?));
    }
    if let Some(team) = team {
        let mut parent = SpaceParentEventContent::new(vec![server.to_owned()]);
        parent.canonical = true;
        state.push(InitialStateEvent::new(team.to_owned(), parent).to_raw_any());
    }
    let join = match team {
        _ if forum => RoomJoinRulesEventContent::new(JoinRule::Public),
        Some(team) if team_only(input) => {
            RoomJoinRulesEventContent::restricted(vec![AllowRule::room_membership(team.to_owned())])
        }
        _ => RoomJoinRulesEventContent::new(JoinRule::Invite),
    };
    state.push(InitialStateEvent::with_empty_state_key(join).to_raw_any());

    let federate = !(forum && server == CLOSED_FORUMS);
    let mut request = Request::new();
    request.name = Some(name.to_owned());
    request.topic = Some(input.topic.trim().to_owned()).filter(|topic| !topic.is_empty());
    request.visibility = if forum { Visibility::Public } else { Visibility::Private };
    request.preset = Some(if forum { RoomPreset::PublicChat } else { RoomPreset::PrivateChat });
    request.creation_content = Some(Raw::from_json(to_raw_value(&json!({ "m.federate": federate }))?));
    request.initial_state = state;
    Ok(request)
}

#[cfg(test)]
#[path = "creation_tests.rs"]
mod tests;
