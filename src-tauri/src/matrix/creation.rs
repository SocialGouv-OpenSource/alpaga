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
//!
//! La réponse peut se perdre alors que le canal est créé (#1830). Un second essai cherche donc
//! d'abord le premier canal : même nom, créé par ce compte, depuis le premier clic. Une création
//! sans essai en suspens part aussitôt, sans rien demander de plus au serveur.

use std::{collections::HashSet, time::Duration};

use anyhow::{Result, anyhow};
use matrix_sdk::{
    Client, Error, HttpError,
    ruma::{
        EventEncryptionAlgorithm, MilliSecondsSinceUnixEpoch, OwnedRoomId, OwnedUserId, RoomId, ServerName, UserId,
        api::client::{
            membership::joined_rooms,
            room::{
                Visibility,
                create_room::v3::{Request, RoomPreset},
            },
            state::get_state_events,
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
    },
};
use serde_json::{Value, json, value::to_raw_value};
use tokio::time::timeout;

use super::{ACCESS_RULES_EVENT, outage::NO_ANSWER};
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

/// Une création partie sans que sa réponse revienne : le canal existe peut-être.
pub(super) struct Unanswered {
    me: OwnedUserId,
    input: NewChannel,
    /// Les canaux que l'appareil connaissait au premier clic : celui qu'on cherche n'y est pas.
    before: HashSet<OwnedRoomId>,
    /// L'heure du premier clic, sur cet appareil.
    since: MilliSecondsSinceUnixEpoch,
}

/// Écart admis entre l'heure de l'appareil et celle du serveur. Large : la liste d'avant écarte déjà
/// les canaux plus anciens que l'appareil connaît.
const CLOCK_GAP: u64 = 60 * 60 * 1000;

/// Temps laissé au serveur pour dire si le canal existe.
const LOOKUP: Duration = Duration::from_secs(10);

/// Crée le canal, sauf si un essai précédent l'a déjà fait sans qu'on en ait la réponse (#1830).
/// Rend son identifiant, et vrai si c'est celui d'un essai précédent.
///
/// Limite : si le serveur finit de créer le premier canal après la recherche du second essai, celui-ci
/// en crée un deuxième. « Réessayez dans un moment » réduit ce risque, sans l'annuler.
pub(super) async fn create_once(
    client: &Client,
    unanswered: &mut Option<Unanswered>,
    me: &UserId,
    input: &NewChannel,
    request: Request,
) -> Result<(OwnedRoomId, bool)> {
    let what = if input.access == "forum" { "forum" } else { "canal" };
    let name = input.name.trim();
    let earlier = unanswered
        .take_if(|lost| lost.me == me && lost.input.name.trim() == name && lost.input.team_id == input.team_id);
    let (before, since) = match earlier {
        Some(lost) => match find(client, &lost).await {
            Ok(Some(id)) if lost.input == *input => return Ok((id, true)),
            // Il n'a pas les réglages demandés maintenant : ne pas le faire passer pour l'autre.
            Ok(Some(_)) => {
                return Err(anyhow!(
                    "« {name} » a déjà été créé à votre essai précédent, avec les réglages d'alors : il est dans \
                     votre liste. Validez de nouveau pour en créer un autre."
                ));
            }
            Ok(None) => (lost.before, lost.since),
            Err(e) => {
                *unanswered = Some(lost);
                return Err(e.context(format!("Impossible de savoir si le {what} a déjà été créé")));
            }
        },
        None => {
            let known = client.joined_rooms().iter().map(|room| room.room_id().to_owned()).collect();
            (known, MilliSecondsSinceUnixEpoch::now())
        }
    };
    let error = match client.create_room(request).await {
        Ok(room) => return Ok((room.room_id().to_owned(), false)),
        Err(error) => error,
    };
    if refused(&error) {
        return Err(anyhow!(error).context("le serveur a refusé la création du canal"));
    }
    if unsent(&error) {
        return Err(anyhow!(NO_ANSWER).context(format!("Le {what} n'a pas été créé")));
    }
    tracing::warn!("création d'un canal sans réponse : {error}");
    let lost = Unanswered { me: me.to_owned(), input: input.clone(), before, since };
    if let Ok(Some(id)) = find(client, &lost).await {
        return Ok((id, false));
    }
    *unanswered = Some(lost);
    Err(anyhow!(
        "Le serveur n'a pas répondu : le {what} a peut-être été créé. Réessayez dans un moment : s'il existe, \
         Alpaga l'ouvrira au lieu d'en créer un autre."
    ))
}

/// Le serveur a dit non : rien n'est créé. Toute autre erreur laisse un doute.
fn refused(error: &Error) -> bool {
    matches!(error, Error::Http(error)
        if error.as_client_api_error().is_some_and(|api| api.status_code.is_client_error()))
}

/// Le serveur n'a pas pu être joint : la demande n'est pas partie, rien n'est créé.
fn unsent(error: &Error) -> bool {
    matches!(error, Error::Http(error) if matches!(&**error, HttpError::Reqwest(error) if error.is_connect()))
}

/// Le canal de cet essai, s'il existe : un salon que l'appareil ne connaissait pas, créé par ce
/// compte depuis le premier clic, et de ce nom.
async fn find(client: &Client, lost: &Unanswered) -> Result<Option<OwnedRoomId>> {
    let search = async {
        let name = lost.input.name.trim();
        let since = u64::from(lost.since.0).saturating_sub(CLOCK_GAP);
        let config = client.request_config().disable_retry();
        // Au serveur : la liste de l'appareil peut être en retard.
        let asked = client.send(joined_rooms::v3::Request::new()).with_request_config(config);
        let joined = asked.await.map_err(|_| anyhow!(NO_ANSWER))?.joined_rooms;
        for id in joined.iter().filter(|id| !lost.before.contains(*id)) {
            // Arrivé depuis sur l'appareil, sous un autre nom : inutile de demander son état.
            if client.get_room(id).and_then(|room| room.name()).is_some_and(|known| known != name) {
                continue;
            }
            let request = get_state_events::v3::Request::new(id.clone());
            let state = match client.send(request).with_request_config(config).await {
                Ok(response) => response.room_state,
                // Quitté entre-temps, par exemple. Un autre refus, « trop de demandes » (429) compris,
                // ne dit pas si c'est le canal cherché : le doute reste.
                Err(e) if e.as_client_api_error().is_some_and(|api| matches!(api.status_code.as_u16(), 403 | 404)) => {
                    continue;
                }
                Err(_) => return Err(anyhow!(NO_ANSWER)),
            };
            let state: Vec<Value> = state.iter().filter_map(|event| event.deserialize_as_unchecked().ok()).collect();
            let event = |kind: &str| state.iter().find(|event| event["type"] == kind && event["state_key"] == "");
            let mine = event("m.room.create").is_some_and(|event| {
                event["sender"] == lost.me.as_str()
                    && event["content"]["type"].is_null()
                    && event["origin_server_ts"].as_u64().is_some_and(|created| created >= since)
            });
            if mine && event("m.room.name").is_some_and(|event| event["content"]["name"] == name) {
                return Ok(Some(id.clone()));
            }
        }
        Ok(None)
    };
    timeout(LOOKUP, search).await.unwrap_or_else(|_| Err(anyhow!(NO_ANSWER)))
}

#[cfg(test)]
#[path = "creation_tests.rs"]
mod tests;
