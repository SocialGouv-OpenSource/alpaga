//! Après une coupure (#159) : la synchronisation et la file d'envoi repartent.
//!
//! La synchronisation est en mode hors ligne : quand une requête échoue, elle
//! attend que le serveur réponde de nouveau (`/versions`), puis repart. Si elle
//! retombe aussitôt (moins de 2 s), le serveur répond mais refuse la
//! synchronisation : le SDK la relancerait sans délai, en boucle, des
//! centaines de fois par seconde. Le moteur l'arrête alors, et la relance après
//! un délai qui double (5 s, puis jusqu'à 1 min).
//! L'interface n'apprend le retour qu'une fois la reprise stable (2 s, #1544) et
//! une réponse du serveur reçue (#1591) : une passerelle peut mettre plus de temps
//! à refuser. Les délais et le compte des reprises ratées attendent de même.
//!
//! Après une erreur réseau ou serveur (5xx), trois essais passés, le SDK met
//! en pause la file d'envoi du salon : plus rien n'en part, ni message, ni
//! modification, ni suppression, ni réaction. Il compte sur l'app pour la
//! relancer. Le moteur la relance :
//! - quand la synchronisation tourne depuis 2 s sans erreur : au démarrage, ce
//!   qui renvoie aussi ce qui restait en file, et au retour du serveur. Sans
//!   attendre sa réponse : il peut prendre les envois et tarder sur le reste ;
//! - après un délai qui double à chaque nouvel échec (5 s, puis jusqu'à 1 min),
//!   pour une coupure trop courte pour arrêter la synchronisation ;
//! - à chaque envoi de l'utilisateur dans le salon.
//!
//! Un refus du serveur (droits retirés, message trop long…) ne se relance pas : le
//! message reste dans le canal avec « Échec de l'envoi », et laisse passer les suivants
//! (`unsent.rs`, #1940). Le moteur le dit aussi dans un
//! bandeau, avec le nom du canal (#1919) : l'utilisateur a pu en ouvrir un autre, et un
//! lecteur d'écran ne lit pas une ligne qui change dans le fil.
//!
//! Une reprise qui rate deux fois de suite peut venir du cache d'événements
//! (#562) : repris d'une ancienne version, il a renvoyé une erreur de sa base
//! à chaque synchronisation (`QueryReturnedNoRows`), et l'app est restée hors
//! ligne jusqu'au redémarrage. Elle vient plus souvent du réseau ou du serveur,
//! et vider le cache priverait alors l'agent des messages gardés au moment où
//! rien ne peut les rendre (#1551). L'état `Offline` ne dit pas l'erreur : la
//! synchronisation arrêtée, le moteur fait lui-même un tour pour la lire. Si elle
//! vient du cache, il le vide, une fois par session, et relance la
//! synchronisation aussitôt : les messages récents reviennent avec elle, les plus
//! anciens à la demande.
//!
//! Chaque changement d'état de la synchronisation laisse une ligne
//! d'information dans le journal (#345) : un incident comme #253 s'y lit sans
//! relancer l'app avec plus de détails.

use std::time::Duration;

use futures_util::{StreamExt, pin_mut};
use matrix_sdk::{
    Client, Room,
    event_cache::EventCacheError,
    ruma::{OwnedTransactionId, RoomId},
    send_queue::{LocalEchoContent, RoomSendQueueUpdate, SendQueueUpdate},
};
use matrix_sdk_ui::{
    room_list_service,
    sync_service::{State, SyncService},
};
use tokio::{sync::broadcast::error::RecvError, time::Instant};

use super::{Arc, MatrixService, saved::LocalBase, sync_loops::Synchro};
use crate::notifications;

/// Premier délai avant une relance.
const FIRST_RETRY: Duration = Duration::from_secs(5);
/// Délai le plus long entre deux relances.
const LAST_RETRY: Duration = Duration::from_secs(60);
/// Synchronisation sans erreur depuis ce temps : la reprise tient. Que le serveur
/// ait répondu se vérifie à part (#1591).
const SYNC_STABLE: Duration = Duration::from_secs(2);
/// Reprises ratées d'affilée avant de chercher si le cache d'événements est en
/// cause (#562).
const CACHE_CHECK_AFTER: u32 = 2;
/// L'ordre d'arrêt se redonne à ce rythme (#1609).
const STOP_AGAIN: Duration = Duration::from_millis(500);
/// Une erreur du cache vient avec la réponse du serveur. Au-delà, la
/// synchronisation attend des nouveautés : elle marche.
const CACHE_CHECK_LIMIT: Duration = Duration::from_secs(10);

/// La liste des salons ne prend ces états qu'après une réponse réussie du serveur.
fn answered(state: &room_list_service::State) -> bool {
    use room_list_service::State;
    matches!(state, State::SettingUp | State::Recovering | State::Running)
}

/// L'erreur vient du cache d'événements ou de sa base. Tout le reste, réseau et
/// serveur compris, le laisse intact.
fn cache_at_fault(error: &room_list_service::Error) -> bool {
    use matrix_sdk::Error;
    let error = match error {
        room_list_service::Error::EventCache(error) => error,
        room_list_service::Error::SlidingSync(Error::EventCache(error)) => error.as_ref(),
        room_list_service::Error::SlidingSync(Error::EventCacheStore(_)) => return true,
        _ => return false,
    };
    matches!(
        error,
        EventCacheError::Storage(_)
            | EventCacheError::LinkedChunkLoader(_)
            | EventCacheError::InvalidLinkedChunkMetadata { .. }
    )
}

/// Un tour de synchronisation, la synchronisation arrêtée : l'erreur du cache
/// d'événements qui la fait rater, s'il est en cause (#1551).
async fn cache_error(sync: &SyncService) -> Option<room_list_service::Error> {
    let rooms = sync.room_list_service();
    // Le SDK cache `RoomListService::sync` de sa documentation et la réserve aux essais. On s'en
    // sert quand même : `SyncService` passe à `Offline` sans rendre l'erreur d'origine, et rien
    // d'autre ne la donne. À revoir à chaque montée de matrix-sdk-ui.
    let rounds = rooms.sync();
    pin_mut!(rounds);
    match tokio::time::timeout(CACHE_CHECK_LIMIT, rounds.next()).await {
        Ok(Some(Err(error))) if cache_at_fault(&error) => Some(error),
        _ => None,
    }
}

/// Vide le cache d'événements de tous les salons (#562).
async fn clear_event_cache(client: &Client) -> anyhow::Result<()> {
    let event_cache = client.event_cache().ok_or_else(|| anyhow::anyhow!("pas de cache d'événements"))?;
    event_cache.clear_all_rooms().await?;
    Ok(())
}

/// Le nom du salon dans un bandeau, comme dans la liste.
pub(super) fn named(room: &Room) -> String {
    let name = room.cached_display_name().map(|n| n.to_string()).or_else(|| room.name());
    let direct: Vec<String> = room.direct_targets().iter().map(|target| target.as_str().to_owned()).collect();
    notifications::room_label(name.unwrap_or_else(|| room.room_id().to_string()), false, &direct)
}

impl MatrixService {
    /// Relance la file du salon, si elle est en pause, avant un envoi de l'utilisateur.
    pub(super) async fn wake(&self, room: &Room) {
        // Relancée pendant un déplacement, elle renverrait le message refusé (#2020).
        let _still = self.queue_pause.lock().await;
        let queue = room.send_queue();
        if !queue.is_enabled() {
            queue.set_enabled(true);
        }
    }

    /// Relance toutes les files. Même attente que `wake`.
    pub(super) async fn wake_all(&self, client: &Client) {
        let _still = self.queue_pause.lock().await;
        client.send_queue().set_enabled(true).await;
    }

    /// La synchronisation marche (`true`) ou est en panne (#563).
    fn emit_sync_status(&self, online: bool) {
        let _ = self.app.emit("sync-status", online);
    }

    /// Le serveur a refusé un envoi : le dire, si c'est un nouveau message (#1919). Une
    /// modification et une suppression ont leur propre suivi (`edits.rs`) ; une réaction
    /// n'est pas un message.
    async fn tell_refused(
        &self,
        client: &Client,
        room_id: &RoomId,
        refused: OwnedTransactionId,
        error: Arc<matrix_sdk::Error>,
    ) {
        // Un message en cours de déplacement (`unsent.rs`) manquerait à la file.
        let _one = self.unsent_moves.lock().await;
        let Some(room) = client.get_room(room_id) else { return };
        let Ok((waiting, _)) = room.send_queue().subscribe().await else { return };
        let Some(echo) = waiting.into_iter().find(|echo| echo.transaction_id == refused) else { return };
        let LocalEchoContent::Event { serialized_event, .. } = echo.content else { return };
        let (content, kind) = serialized_event.raw();
        if !new_message(kind, content.json().get()) {
            return;
        }
        self.notice(&not_sent(&named(&room), &error));
    }

    /// Après une coupure : voir le haut du module.
    /// `held` : ce qu'un refus retenait avant le lancement (#1940), à dire à l'agent.
    pub(super) async fn recovery_task(self: Arc<Self>, base: LocalBase, sync: Arc<Synchro>, mut held: Option<String>) {
        let client = base.client.clone();
        let mut errors = client.send_queue().subscribe_errors();
        let mut updates = client.send_queue().subscribe();
        let mut states = sync.state();
        let mut state = Some(states.get());
        // Depuis quand la synchronisation tourne ; fin de ses 2 premières secondes.
        let mut running_since: Option<Instant> = None;
        let mut stable_at: Option<Instant> = None;
        // Le serveur a répondu depuis la dernière panne ; retour encore à annoncer,
        // au plus tôt à cet instant (#1591).
        let mut answers = sync.room_list_service().state();
        let mut has_answered = answered(&answers.next_now());
        let mut back_at: Option<Instant> = None;
        // Relance de la synchronisation arrêtée après une reprise ratée.
        let mut sync_delay = FIRST_RETRY;
        let mut sync_restart: Option<Instant> = None;
        // Reprises ratées d'affilée, et cache d'événements déjà vidé (#562).
        let mut quick_failures = 0;
        let mut cache_cleared = false;
        // Relance des files d'envoi en pause.
        let mut queue_delay = FIRST_RETRY;
        let mut queue_retry: Option<Instant> = None;
        loop {
            if let Some(current) = &state {
                tracing::info!("synchronisation : {}", describe(current));
                // La page montre un bandeau quand elle reste en panne (#563).
                match current {
                    State::Offline | State::Error(_) => self.emit_sync_status(false),
                    // Le retour se dit plus bas, la reprise stable et le serveur
                    // entendu : un refus ferait clignoter le bandeau (#1544).
                    State::Running | State::Idle | State::Terminated => {}
                }
            }
            match state.take() {
                Some(State::Running) => {
                    if running_since.is_none() {
                        running_since = Some(Instant::now());
                        stable_at = Some(Instant::now() + SYNC_STABLE);
                        back_at = stable_at;
                    }
                }
                Some(State::Offline) if running_since.is_some_and(|since| since.elapsed() < SYNC_STABLE) => {
                    // Reprise ratée aussitôt : arrêt, puis relance après un délai.
                    running_since = None;
                    stable_at = None;
                    back_at = None;
                    has_answered = false;
                    stop_sync(sync.clone()).await;
                    quick_failures += 1;
                    let fault = match quick_failures >= CACHE_CHECK_AFTER && !cache_cleared {
                        true => cache_error(&sync).await,
                        false => None,
                    };
                    // La réponse au tour fait ici ne dit rien de la reprise à venir.
                    let _ = answers.next_now();
                    if let Some(fault) = fault {
                        cache_cleared = true;
                        match clear_event_cache(&client).await {
                            Ok(()) => tracing::warn!(
                                "synchronisation refusée {quick_failures} fois dès sa reprise par le cache d'événements : cache vidé, relance ({fault:?})"
                            ),
                            Err(e) => tracing::warn!("cache d'événements impossible à vider : {e:#}"),
                        }
                        sync_restart = Some(Instant::now());
                    } else {
                        tracing::warn!("synchronisation refusée dès sa reprise : nouvel essai dans {sync_delay:?}");
                        schedule(&mut sync_restart, &mut sync_delay);
                    }
                }
                Some(_) => {
                    running_since = None;
                    stable_at = None;
                    back_at = None;
                    has_answered = false;
                }
                None => {}
            }
            let (stable, queue_at, restart_at) = (stable_at, queue_retry, sync_restart);
            let back = back_at.filter(|_| has_answered);
            tokio::select! {
                next = states.next() => match next {
                    Some(next) => state = Some(next),
                    None => return,
                },
                answer = answers.next() => match answer {
                    Some(answer) => has_answered |= answered(&answer),
                    None => return,
                },
                error = errors.recv() => match error {
                    // Une file vient de se mettre en pause.
                    Ok(error) if error.is_recoverable => schedule(&mut queue_retry, &mut queue_delay),
                    Ok(_) => {}
                    Err(RecvError::Lagged(_)) => schedule(&mut queue_retry, &mut queue_delay),
                    Err(RecvError::Closed) => return,
                },
                update = updates.recv() => match update {
                    // Un envoi est passé : la prochaine coupure repart du premier délai.
                    Ok(SendQueueUpdate { update: RoomSendQueueUpdate::SentEvent { .. }, .. }) => {
                        queue_delay = FIRST_RETRY;
                        // Écrit hors ligne dans un fil que l'on ne suivait plus (#1773).
                        self.spawn_in_session(self.clone().follow_written());
                    }
                    Ok(SendQueueUpdate {
                        room_id,
                        update: RoomSendQueueUpdate::SendError { transaction_id, error, is_recoverable: false },
                    }) => {
                        let (this, base) = (self.clone(), base.clone());
                        self.spawn_in_session(async move {
                            this.tell_refused(&base.client, &room_id, transaction_id, error).await;
                            this.unblock(&base, &room_id).await;
                        });
                    }
                    // Un nouvel envoi, ou un refusé de moins : un autre refusé peut rester devant (#1940).
                    Ok(SendQueueUpdate {
                        room_id,
                        update:
                            RoomSendQueueUpdate::NewLocalEvent(_)
                            | RoomSendQueueUpdate::CancelledLocalEvent { .. }
                            | RoomSendQueueUpdate::RetryEvent { .. },
                    }) => {
                        let (this, base) = (self.clone(), base.clone());
                        self.spawn_in_session(async move { this.unblock(&base, &room_id).await });
                    }
                    Ok(_) => {}
                    Err(RecvError::Lagged(_)) => {
                        self.spawn_in_session(self.clone().unblock_all(base.clone()));
                    }
                    Err(RecvError::Closed) => return,
                },
                () = wait_until(stable) => {
                    stable_at = None;
                    if let Some(held) = held.take() {
                        self.notice(&held);
                    }
                    queue_delay = FIRST_RETRY;
                    queue_retry = None;
                    self.wake_all(&client).await;
                }
                () = wait_until(back) => {
                    back_at = None;
                    self.emit_sync_status(true);
                    quick_failures = 0;
                    sync_delay = FIRST_RETRY;
                }
                () = wait_until(queue_at) => {
                    queue_retry = None;
                    self.wake_all(&client).await;
                }
                () = wait_until(restart_at) => {
                    sync_restart = None;
                    // Pas relancée entre-temps (retour au premier plan du téléphone).
                    if matches!(sync.state().get(), State::Idle) {
                        sync.start().await;
                    }
                }
            }
        }
    }
}

/// Arrête la synchronisation, et redonne l'ordre tant qu'elle ne s'arrête pas (#1609).
/// Le SDK l'envoie à une boucle qui ne l'écoute qu'à son premier passage : donné juste
/// après le départ, l'ordre se perd, et le SDK attend une boucle qui continue. L'ordre
/// attend donc que les deux boucles écoutent : à celle du chiffrement, il ne se redonne pas
/// (#1636).
pub(super) async fn stop_sync(sync: Arc<Synchro>) {
    sync.listening().await;
    let mut stop = std::pin::pin!(sync.stop());
    loop {
        tokio::select! {
            () = &mut stop => break,
            () = tokio::time::sleep(STOP_AGAIN) => {
                // Sans boucle en marche, l'ordre est refusé : rien à arrêter.
                if sync.room_list_service().stop_sync().is_ok() {
                    tracing::info!("synchronisation toujours en marche : ordre d'arrêt redonné");
                }
            }
        }
    }
    // Un arrêt interrompu plus tôt, sa tâche abandonnée, laisse le SDK croire que tout est
    // arrêté : l'ordre repart une fois pour la boucle qui tournerait encore.
    let _ = sync.room_list_service().stop_sync();
}

/// État de la synchronisation, pour le journal.
fn describe(state: &State) -> String {
    match state {
        State::Idle => "à l'arrêt".to_owned(),
        State::Running => "en marche".to_owned(),
        State::Offline => "hors ligne, en attente du serveur".to_owned(),
        State::Terminated => "terminée".to_owned(),
        State::Error(error) => format!("en erreur\u{a0}: {error}"),
    }
}

/// La phrase du bandeau. Le SDK range avec les refus ce qui échoue sur le poste, chiffrement ou
/// base locale : le serveur n'est nommé que s'il a répondu.
fn not_sent(name: &str, error: &matrix_sdk::Error) -> String {
    let why = match error.as_ruma_api_error() {
        Some(_) => "\u{a0}: le serveur l’a refusé.",
        None => ".",
    };
    format!("Message non envoyé dans «\u{a0}{name}\u{a0}»{why}")
}

/// Un message ou un sondage de plus dans le canal, et pas la modification d'un autre.
pub(super) fn new_message(kind: &str, content: &str) -> bool {
    if !matches!(kind, "m.room.message" | "m.sticker" | "m.poll.start" | "org.matrix.msc3381.poll.start") {
        return false;
    }
    let content: serde_json::Value = serde_json::from_str(content).unwrap_or_default();
    content["m.relates_to"]["rel_type"] != "m.replace"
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

    /// Un échec sur le poste n'accuse pas le serveur (#1919). Son refus, lui, est joué en entier
    /// dans `messages_tests`.
    #[test]
    fn a_local_failure_does_not_blame_the_server() {
        let said = not_sent("général", &matrix_sdk::Error::InsufficientData);
        assert_eq!(said, "Message non envoyé dans «\u{a0}général\u{a0}».");
    }

    /// Ce qu'un refus fait dire (#1919) : les messages nouveaux, pas ce qui change un autre message.
    #[test]
    fn only_a_new_message_counts() {
        let reply = r#"{"m.relates_to":{"m.in_reply_to":{"event_id":"$a"},"rel_type":"m.thread","event_id":"$a"}}"#;
        assert!(new_message("m.room.message", "{}"));
        assert!(new_message("m.room.message", reply));
        assert!(new_message("org.matrix.msc3381.poll.start", "{}"));
        assert!(!new_message("m.room.message", r#"{"m.relates_to":{"rel_type":"m.replace","event_id":"$a"}}"#));
        assert!(!new_message("m.reaction", "{}"));
    }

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

    #[test]
    fn each_state_has_a_journal_line() {
        let lines: Vec<String> =
            [State::Idle, State::Running, State::Offline, State::Terminated].iter().map(describe).collect();
        assert_eq!(lines, ["à l'arrêt", "en marche", "hors ligne, en attente du serveur", "terminée"]);
    }
}
