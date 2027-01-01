//! Le salon de l'appel reste abonné à la synchronisation tant que dure l'appel (#1161), même
//! quand on regarde un autre canal. Sans abonnement, le serveur ne donne que le dernier
//! événement du salon, et d'une réponse tronquée le SDK n'apprend que les membres qui y
//! écrivent : quelqu'un qui entre dans le canal pendant l'appel pouvait rester inconnu.
//!
//! Poser des abonnements remplace les précédents : ouvrir un canal, le quitter ou vérifier
//! les salons quittés ailleurs les redemande avec celui de l'appel (`matrix.rs`,
//! `left_rooms.rs`). Ils finissent avec la session.

#[cfg(test)]
mod essais;

use std::{sync::Arc, time::Duration};

use matrix_sdk::{Room, ruma::RoomId};
use matrix_sdk_ui::room_list_service::State;
use tokio::sync::oneshot;

use crate::matrix::{Active, MatrixService, left_rooms::open_rooms, sync_loops::Synchro};

/// Le temps laissé à la relecture des membres : un serveur lent ne retient pas « Rejoindre ».
const MEMBERS_PATIENCE: Duration = Duration::from_secs(5);

/// Se résout quand la session qui suit l'appel finit, quelle qu'en soit la cause : toutes
/// arrêtent ses tâches (`teardown`). Une panne du réseau ou du serveur n'en est pas une.
pub(crate) type SessionOver = oneshot::Receiver<()>;

impl MatrixService {
    /// Garde abonné le salon de cet appel (`widget_id`) jusqu'à [`Self::call_unfollow`].
    /// `held` : l'appel est-il toujours celui qu'on ouvre ? Faux : raccroché, ou session finie,
    /// pendant l'attente ; rien ne reste abonné, et rien ne doit s'ouvrir.
    pub(crate) async fn call_follow(
        self: &Arc<Self>,
        widget_id: &str,
        room: &Room,
        held: impl Fn() -> bool,
    ) -> Option<SessionOver> {
        let (alive, over) = oneshot::channel::<()>();
        {
            let mut guard = self.active.lock().await;
            let active = guard.as_mut()?;
            active.call = Some((widget_id.to_owned(), room.room_id().to_owned()));
            follow(active).await;
            // Sous le verrou, pour que ce soit bien la session de l'appel qui les arrête.
            let mut alive = alive;
            self.spawn_in_session(async move { alive.closed().await });
            self.spawn_in_session(self.clone().keep_call_followed(widget_id.to_owned(), active.sync.clone()));
        };
        // Un abonnement neuf donne les membres à relire : qui est entré avant qu'il ne soit
        // en place n'est peut-être dans aucune réponse.
        if !matches!(tokio::time::timeout(MEMBERS_PATIENCE, room.sync_members()).await, Ok(Ok(()))) {
            tracing::warn!("appel : membres du salon pas relus après l'abonnement");
        }
        // Une session finie a emporté l'appel avec elle.
        let guard = self.active.lock().await;
        let followed =
            guard.as_ref().and_then(|active| active.call.as_ref()).is_some_and(|(current, _)| current == widget_id);
        drop(guard);
        if followed && held() {
            return Some(over);
        }
        self.call_unfollow(widget_id).await;
        None
    }

    /// L'appel est fini : son salon ne reste abonné que si un canal ouvert le demande. La
    /// fin d'un appel précédent ne touche pas celui en cours.
    pub(crate) async fn call_unfollow(&self, widget_id: &str) {
        let mut guard = self.active.lock().await;
        let Some(active) = guard.as_mut() else { return };
        let Some((_, room)) = active.call.take_if(|(current, _)| current == widget_id) else { return };
        if !open_rooms(active).contains(&room) {
            active.sync.room_list_service().remove_room_subscriptions(&[&room]);
        }
    }

    /// Une position oubliée par le serveur vide les abonnements du SDK : ils sont redemandés
    /// à chaque reprise, tant que dure l'appel.
    async fn keep_call_followed(self: Arc<Self>, widget_id: String, sync: Arc<Synchro>) {
        let mut states = sync.room_list_service().state();
        while let Some(state) = states.next().await {
            if !matches!(state, State::Running) {
                continue;
            }
            let guard = self.active.lock().await;
            let current = |active: &&Active| active.call.as_ref().is_some_and(|(current, _)| *current == widget_id);
            let Some(active) = guard.as_ref().filter(current) else { return };
            follow(active).await;
        }
    }
}

/// Demande les canaux ouverts et le salon de l'appel. Sans effet quand rien ne change.
async fn follow(active: &Active) {
    let rooms = open_rooms(active);
    let rooms: Vec<&RoomId> = rooms.iter().map(|room| &**room).collect();
    active.sync.room_list_service().set_room_subscriptions(&rooms).await;
}
