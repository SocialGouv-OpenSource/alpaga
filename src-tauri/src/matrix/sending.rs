//! File d'envoi des salons (#159). Après une erreur réseau ou serveur (5xx),
//! trois essais passés, le SDK met en pause la file du salon : plus rien n'en
//! part, ni message, ni modification, ni suppression, ni réaction. Il compte sur
//! l'app pour la relancer. Le moteur la relance :
//! - quand la synchronisation tourne de nouveau sans erreur depuis 2 s : au
//!   démarrage, ce qui renvoie aussi ce qui restait en file, et au retour du
//!   serveur après une coupure (mode hors ligne de la synchronisation). Les 2 s
//!   écartent une synchronisation qui échoue et repart en boucle ;
//! - après un délai qui double à chaque nouvel échec (5 s, puis jusqu'à 1 min),
//!   pour une coupure trop courte pour arrêter la synchronisation ;
//! - à chaque envoi de l'utilisateur dans le salon.

use std::time::Duration;

use matrix_sdk::{
    Client, Room,
    send_queue::{RoomSendQueueUpdate, SendQueueUpdate},
};
use matrix_sdk_ui::sync_service::{State, SyncService};
use tokio::{sync::broadcast::error::RecvError, time::Instant};

use super::{Arc, MatrixService};

/// Premier délai avant de relancer une file en pause.
const FIRST_RETRY: Duration = Duration::from_secs(5);
/// Délai le plus long entre deux relances.
const LAST_RETRY: Duration = Duration::from_secs(60);
/// Synchronisation sans erreur depuis ce temps : le serveur répond de nouveau.
const SYNC_STABLE: Duration = Duration::from_secs(2);

/// Relance la file du salon, si elle est en pause, avant un envoi de l'utilisateur.
pub(super) fn wake(room: &Room) {
    let queue = room.send_queue();
    if !queue.is_enabled() {
        queue.set_enabled(true);
    }
}

impl MatrixService {
    /// Relance les files en pause : voir le haut du module.
    pub(super) async fn send_queue_task(self: Arc<Self>, client: Client, sync: Arc<SyncService>) {
        let mut errors = client.send_queue().subscribe_errors();
        let mut updates = client.send_queue().subscribe();
        let mut states = sync.state();
        let mut state = Some(states.get());
        // Fin des 2 s de synchronisation sans erreur, tant qu'elle tourne.
        let mut stable_at: Option<Instant> = None;
        let mut running = false;
        let mut delay = FIRST_RETRY;
        let mut retry: Option<Instant> = None;
        loop {
            if let Some(current) = state.take() {
                let now_running = matches!(current, State::Running);
                if now_running && !running {
                    stable_at = Some(Instant::now() + SYNC_STABLE);
                } else if !now_running {
                    stable_at = None;
                }
                running = now_running;
            }
            let retry_at = retry;
            let stable = stable_at;
            tokio::select! {
                next = states.next() => match next {
                    Some(next) => state = Some(next),
                    None => return,
                },
                error = errors.recv() => match error {
                    // Une file vient de se mettre en pause.
                    Ok(error) if error.is_recoverable => schedule(&mut retry, &mut delay),
                    Ok(_) => {}
                    Err(RecvError::Lagged(_)) => schedule(&mut retry, &mut delay),
                    Err(RecvError::Closed) => return,
                },
                update = updates.recv() => match update {
                    // Un envoi est passé : la prochaine coupure repart du premier délai.
                    Ok(SendQueueUpdate { update: RoomSendQueueUpdate::SentEvent { .. }, .. }) => delay = FIRST_RETRY,
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return,
                },
                () = wait_until(stable) => {
                    stable_at = None;
                    delay = FIRST_RETRY;
                    retry = None;
                    client.send_queue().set_enabled(true).await;
                }
                () = wait_until(retry_at) => {
                    retry = None;
                    client.send_queue().set_enabled(true).await;
                }
            }
        }
    }
}

/// Attend l'instant donné ; sans instant, jamais.
async fn wait_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Programme une relance, si aucune ne l'est déjà ; le délai suivant double.
fn schedule(retry: &mut Option<Instant>, delay: &mut Duration) {
    if retry.is_none() {
        *retry = Some(Instant::now() + *delay);
        *delay = (*delay * 2).min(LAST_RETRY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_delay_doubles_up_to_one_minute() {
        let mut retry = None;
        let mut delay = FIRST_RETRY;
        let mut delays = Vec::new();
        for _ in 0..6 {
            let before = Instant::now();
            schedule(&mut retry, &mut delay);
            delays.push((retry.unwrap() - before).as_secs());
            // Une seule relance à la fois : un second échec ne la repousse pas.
            let planned = retry;
            schedule(&mut retry, &mut delay);
            assert_eq!(retry, planned);
            retry = None;
        }
        assert_eq!(delays, [5, 10, 20, 40, 60, 60]);
    }
}
