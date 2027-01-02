//! Messages à envoyer plus tard (#1776). C'est l'app qui les envoie : elle doit être ouverte à
//! l'heure dite. Un message part dans les deux minutes qui suivent son heure ([`GRACE`]), ou ne
//! part pas : il est signalé, et l'agent décide. Il ne part jamais en retard sans lui.
//!
//! Le texte attend sur l'appareil, chiffré comme les rappels (`reminders.rs`), et disparaît avec la
//! base à la déconnexion.
//!
//! **Sans la file d'envoi du SDK.** Elle garde un message que le serveur n'a pas pris et le renvoie
//! à son retour, même des heures après, même après un redémarrage. Ici, la requête part directement,
//! et s'abandonne à la fin de la fenêtre : rien ne reste qui partirait plus tard. Le message sort de
//! la liste quand le serveur l'a accepté, pas avant.
//!
//! **Une seule fois.** Sa clé est l'identifiant de transaction de la requête : un nouvel essai d'un
//! message déjà reçu n'en crée pas un second. Sans réponse claire du serveur, il est `Retrying`, et
//! l'essai se refait dans la fenêtre. Passé celle-ci, ou l'app arrêtée entre-temps, il est peut-être
//! parti : il devient `Doubtful`, une bannière le dit, et il ne repart pas seul.

// La version terminal n'a pas encore ces commandes.
#![cfg_attr(sans_tauri, allow(dead_code))]

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use matrix_sdk::{
    HttpError, Room,
    config::RequestConfig,
    room::reply::EnforceThread,
    ruma::{
        EventId, RoomId, TransactionId,
        api::error::ErrorKind,
        events::room::message::{ReplyWithinThread, RoomMessageEventContent},
    },
};
use serde::{Deserialize, Serialize};

use super::{
    Arc, Context, MatrixService, Result,
    compose::{self, OutgoingMentions},
    reminders::now_ms,
};

/// Les messages en attente, chiffrés dans la base du compte.
const SCHEDULED_KEY: &[u8] = b"alpaga.scheduled";
/// Événement de l'interface : la liste a changé sans qu'elle l'ait demandé.
const SCHEDULED_CHANGED: &str = "scheduled-messages";
/// Intervalle entre deux regards sur les heures passées.
const TICK: Duration = Duration::from_secs(10);
/// Retard permis, en millisecondes. Au-delà, l'heure est manquée.
const GRACE: u64 = 2 * 60_000;
/// Au-delà, le serveur est tenu pour injoignable.
const ANSWER_LIMIT: Duration = Duration::from_secs(10);
/// Durée d'un essai, en millisecondes : les messages prévus à la même heure attendent derrière.
const ATTEMPT: u64 = 30_000;
/// À partir de ce nombre de membres, « @room » demande une confirmation : `ROOM_NOTICE_MIN` de la page.
pub(super) const ROOM_NOTICE_MIN: u64 = 20;

/// Où en est un message programmé.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fate {
    /// Il attend son heure.
    #[default]
    Waiting,
    /// Il part.
    Sending,
    /// Un essai n'a pas eu de réponse claire : il est peut-être parti. Un autre suit, dans la fenêtre.
    Retrying,
    /// L'heure est passée sans que l'app ait pu l'envoyer.
    Missed,
    /// Il n'a pas pu partir : `reason` dit pourquoi.
    Refused,
    /// Le serveur n'a pas confirmé l'envoi, ou l'app s'est arrêtée avant : il est peut-être parti.
    Doubtful,
}

/// Le message auquel celui-ci répond en le citant.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quoted {
    pub event_id: String,
    pub sender_name: String,
    pub excerpt: String,
}

/// Un message à envoyer plus tard.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scheduled {
    /// Donnée par le moteur.
    #[serde(default)]
    pub key: String,
    pub room_id: String,
    /// Nom du canal, pour la bannière.
    pub room_name: String,
    pub thread_root: Option<String>,
    /// Le texte tapé et ses mentions, comme un brouillon (`drafts.rs`), pour le modifier.
    pub text: String,
    pub html: Option<String>,
    /// Ce qui part : voir `MatrixService::send_message`.
    pub markdown: String,
    pub mentions: Option<OutgoingMentions>,
    pub reply: Option<Quoted>,
    /// Heure de l'envoi (ms).
    pub at: u64,
    #[serde(default)]
    pub fate: Fate,
    #[serde(default)]
    pub reason: Option<String>,
    /// Il n'est pas parti, et aucune bannière ne l'a encore dit : un silence la retient.
    #[serde(default)]
    pub untold: bool,
    /// L'agent a confirmé que « @room » préviendrait tout un grand canal (#1827).
    #[serde(default)]
    pub room_confirmed: bool,
    /// « @room » préviendrait le canal, la dernière fois que l'agent l'a su. Posé par le moteur.
    #[serde(default)]
    pub could_notify: bool,
    /// « @room » préviendrait un grand canal sans que l'agent l'ait confirmé : la page le demande
    /// avant de l'envoyer. Posé par le moteur, seul à connaître les droits et les membres du moment.
    #[serde(default)]
    pub asks_room: bool,
}

/// Ce qu'a donné un essai.
enum Outcome {
    /// Le serveur l'a accepté.
    Sent,
    /// Il n'est pas parti, c'est sûr ; un autre essai peut passer.
    NotSent,
    /// Il est peut-être parti.
    Unsure,
    /// Un autre essai ne passerait pas.
    Refused(String),
    /// « @room » préviendrait tous ces membres, et l'agent ne l'a pas confirmé.
    AsksRoom(u64),
    /// « @room » ne prévient plus le canal : l'agent l'apprend avant l'envoi.
    RightLost,
}

#[cfg(not(sans_tauri))]
type Service<'a> = tauri::State<'a, Arc<MatrixService>>;

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn scheduled_list(service: Service<'_>) -> Result<Vec<Scheduled>, String> {
    service.scheduled_list().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn scheduled_add(service: Service<'_>, message: Scheduled) -> Result<Vec<Scheduled>, String> {
    service.scheduled_add(message, now_ms()).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn scheduled_remove(service: Service<'_>, key: String) -> Result<Vec<Scheduled>, String> {
    service.scheduled_remove(&key).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn scheduled_send_now(
    service: Service<'_>,
    key: String,
    resend: bool,
    notify_room: bool,
) -> Result<Vec<Scheduled>, String> {
    service.inner().clone().scheduled_send_now(&key, resend, notify_room).await.map_err(crate::fail)
}

impl MatrixService {
    /// Les messages programmés, du plus proche au plus lointain.
    pub async fn scheduled_list(&self) -> Result<Vec<Scheduled>> {
        self.saved_store().await?.read_value(SCHEDULED_KEY).await
    }

    /// Programme un message. Rend la liste.
    pub async fn scheduled_add(&self, message: Scheduled, now: u64) -> Result<Vec<Scheduled>> {
        if message.at <= now {
            anyhow::bail!("Cette heure est déjà passée.");
        }
        if message.markdown.trim().is_empty() {
            anyhow::bail!("Écrivez un message.");
        }
        let could_notify = says_room(&message) && self.notifies_room(&message.room_id).await == Some(true);
        let key = TransactionId::new().to_string();
        let message = Scheduled {
            key,
            fate: Fate::Waiting,
            reason: None,
            untold: false,
            could_notify,
            asks_room: false,
            ..message
        };
        self.change_scheduled(|list| {
            list.push(message);
            list.sort_by_key(|kept| kept.at);
            Ok(())
        })
        .await
    }

    /// Retire un message, pour l'annuler ou le modifier. Refusé s'il part ou s'il est parti : il
    /// reviendrait dans la zone de saisie alors que les autres le lisent. Rend la liste.
    pub async fn scheduled_remove(&self, key: &str) -> Result<Vec<Scheduled>> {
        self.change_scheduled(|list| {
            let place = list.iter().position(|kept| kept.key == key).context("Ce message est déjà parti.")?;
            if matches!(list[place].fate, Fate::Sending | Fate::Retrying) {
                anyhow::bail!("Ce message est en train de partir.");
            }
            list.remove(place);
            Ok(())
        })
        .await
    }

    /// Envoie un message sans attendre son heure, ou après l'avoir manquée. Rend la liste ; une
    /// erreur dit pourquoi il n'est pas parti, à l'agent qui vient de le demander. `resend` : il
    /// le renvoie, sachant qu'il est peut-être déjà parti. `notify_room` : il confirme « @room ».
    pub async fn scheduled_send_now(
        self: Arc<Self>,
        key: &str,
        resend: bool,
        notify_room: bool,
    ) -> Result<Vec<Scheduled>> {
        let doubtful = |kept: &Scheduled| kept.key == key && kept.fate == Fate::Doubtful;
        if !resend && self.scheduled_list().await?.iter().any(doubtful) {
            anyhow::bail!("Ce message est peut-être déjà parti\u{a0}: confirmez avant de le renvoyer.");
        }
        // Redemandé dans le même tour de la base : il a pu devenir douteux entre-temps.
        let allowed: fn(Fate) -> bool = match resend {
            true => |fate| fate != Fate::Sending,
            false => |fate| !matches!(fate, Fate::Sending | Fate::Doubtful),
        };
        let message = self.take_scheduled(key, allowed).await?;
        let mut message = message.context("Ce message est déjà parti, ou en train de partir.")?;
        message.room_confirmed |= notify_room;
        let outcome = match self.server_answers().await {
            true => self.clone().attempt(&message, now_ms() + ATTEMPT).await,
            false => Outcome::NotSent,
        };
        let list = self.settle(message, &outcome, true).await?;
        match outcome {
            Outcome::Sent => Ok(list),
            Outcome::NotSent => anyhow::bail!("Message non envoyé\u{a0}: le serveur ne répond pas."),
            Outcome::Unsure => {
                anyhow::bail!(
                    "Envoi pas confirmé par le serveur\u{a0}: vérifiez dans la conversation avant de renvoyer."
                )
            }
            Outcome::Refused(reason) => anyhow::bail!("Message non envoyé\u{a0}: {reason}"),
            Outcome::AsksRoom(members) => anyhow::bail!("Message non envoyé\u{a0}: {}", asks_room(members)),
            Outcome::RightLost => anyhow::bail!("Message non envoyé\u{a0}: {}", right_lost()),
        }
    }

    /// Tant que la session est ouverte : les messages dont l'heure est venue.
    pub(super) async fn scheduled_task(self: Arc<Self>) {
        if let Err(e) = self.doubt_interrupted().await {
            tracing::warn!("messages programmés pas relus : {e:#}");
        }
        loop {
            if let Err(e) = self.clone().fire_scheduled(now_ms()).await {
                tracing::warn!("messages programmés pas vérifiés : {e:#}");
            }
            tokio::time::sleep(TICK).await;
        }
    }

    /// Ceux qui partaient quand l'app s'est arrêtée : à l'agent de voir s'ils sont partis.
    pub(super) async fn doubt_interrupted(&self) -> Result<()> {
        let interrupted = |kept: &Scheduled| matches!(kept.fate, Fate::Sending | Fate::Retrying);
        if !self.scheduled_list().await?.iter().any(interrupted) {
            return Ok(());
        }
        let list = self
            .change_scheduled(|list| {
                for kept in list.iter_mut().filter(|kept| interrupted(kept)) {
                    kept.fate = Fate::Doubtful;
                    kept.untold = true;
                }
                Ok(())
            })
            .await?;
        let _ = self.app.emit(SCHEDULED_CHANGED, &list);
        Ok(())
    }

    /// Envoie les messages dont l'heure est venue à `now`, et signale ceux dont la fenêtre est
    /// passée. Le serveur injoignable, ils attendent encore, jusqu'à sa fin.
    pub(super) async fn fire_scheduled(self: Arc<Self>, now: u64) -> Result<()> {
        let began = now_ms();
        let on_its_way = |fate: Fate| matches!(fate, Fate::Waiting | Fate::Retrying);
        let list = self.scheduled_list().await?;
        let (late, due): (Vec<&Scheduled>, Vec<&Scheduled>) =
            list.iter().filter(|kept| on_its_way(kept.fate) && kept.at <= now).partition(|kept| kept.at + GRACE < now);
        if !late.is_empty() {
            let late: Vec<&str> = late.iter().map(|kept| kept.key.as_str()).collect();
            let list = self
                .change_scheduled(|list| {
                    for kept in list.iter_mut() {
                        if late.contains(&kept.key.as_str()) && on_its_way(kept.fate) {
                            kept.fate = if kept.fate == Fate::Retrying { Fate::Doubtful } else { Fate::Missed };
                            kept.untold = true;
                        }
                    }
                    Ok(())
                })
                .await?;
            let _ = self.app.emit(SCHEDULED_CHANGED, &list);
        }
        self.tell_failures().await?;
        if due.is_empty() || !self.server_answers().await {
            return Ok(());
        }
        for message in due {
            // La fin de sa fenêtre, à l'horloge du poste.
            let end = (began + (message.at + GRACE - now)).min(now_ms() + ATTEMPT);
            // Repris dans la base : il a pu être retiré, ou envoyé, entre-temps.
            if let Some(message) = self.take_scheduled(&message.key, on_its_way).await? {
                let outcome = self.clone().attempt(&message, end).await;
                self.settle(message, &outcome, false).await?;
            }
        }
        self.tell_failures().await
    }

    /// Note que le message part, et le rend tel qu'il était ; rien s'il n'est plus là, ou plus dans
    /// un état permis.
    async fn take_scheduled(&self, key: &str, allowed: fn(Fate) -> bool) -> Result<Option<Scheduled>> {
        let mut taken = None;
        let list = self
            .change_scheduled(|list| {
                if let Some(kept) = list.iter_mut().find(|kept| kept.key == key && allowed(kept.fate)) {
                    taken = Some(kept.clone());
                    kept.fate = Fate::Sending;
                    kept.reason = None;
                    kept.untold = false;
                }
                Ok(())
            })
            .await?;
        if taken.is_some() {
            let _ = self.app.emit(SCHEDULED_CHANGED, &list);
        }
        Ok(taken)
    }

    /// Un essai, abandonné à `end`, à l'horloge du poste : elle avance pendant une veille, pas celle
    /// des minuteurs.
    async fn attempt(self: Arc<Self>, message: &Scheduled, end: u64) -> Outcome {
        if says_room(message) {
            match self.notifies_room(&message.room_id).await {
                Some(false) if message.could_notify => return Outcome::RightLost,
                Some(false) => {}
                _ => {
                    let members = self.members_of(&message.room_id).await;
                    if members >= ROOM_NOTICE_MIN && !message.room_confirmed {
                        return Outcome::AsksRoom(members);
                    }
                }
            }
        }
        // La requête est partie : sans réponse, le message est peut-être arrivé.
        let asked = Arc::new(AtomicBool::new(false));
        // Hors de la pile : ouvrir la conversation, chiffrer et envoyer font une très grosse tâche.
        let send = Box::pin(self.clone().send_directly(message.clone(), end, asked.clone()));
        let sent = tokio::select! {
            biased;
            () = past(end) => None,
            sent = self.in_turn(&message.room_id, send) => Some(sent),
        };
        let asked = asked.load(Ordering::Relaxed);
        match sent {
            Some(Ok(())) => Outcome::Sent,
            None if asked => Outcome::Unsure,
            None => Outcome::NotSent,
            Some(Err(e)) => {
                tracing::warn!("message programmé pas envoyé : {e:#}");
                match e.downcast_ref::<matrix_sdk::Error>() {
                    Some(error) if asked => verdict(error),
                    _ => Outcome::Refused(format!("{e:#}")),
                }
            }
        }
    }

    /// Le message, au serveur, sans la file d'envoi du SDK : rend la main quand il l'a accepté.
    async fn send_directly(self: Arc<Self>, message: Scheduled, end: u64, asked: Arc<AtomicBool>) -> Result<()> {
        let Scheduled { key, room_id, thread_root, markdown, mentions, reply, .. } = message;
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        let room = timeline.room();
        let content = compose::message_content(markdown, mentions)?;
        // Comme `send_message` : la réponse à un message, sinon la suite du fil.
        let content: RoomMessageEventContent = match (reply, &thread_root) {
            (Some(quoted), root) => {
                let thread = match root {
                    Some(_) => EnforceThread::Threaded(ReplyWithinThread::Yes),
                    None => EnforceThread::MaybeThreaded,
                };
                compose::replying(room, content, EventId::parse(&quoted.event_id)?, thread).await?
            }
            (None, Some(root)) => {
                let last = match timeline.latest_event_id().await {
                    Some(last) => last,
                    None => EventId::parse(root)?,
                };
                compose::replying(room, content, last, EnforceThread::Threaded(ReplyWithinThread::No)).await?
            }
            (None, None) => content.with_relation(None),
        };
        // Le poste a pu se mettre en veille depuis.
        let left = end.saturating_sub(now_ms());
        anyhow::ensure!(left > 0, "l'heure est passée pendant la préparation du message.");
        let once = RequestConfig::new().disable_retry().timeout(Duration::from_millis(left));
        asked.store(true, Ordering::Relaxed);
        room.send(content).with_transaction_id(key.into()).with_request_config(once).await?;
        if let Some(root) = thread_root {
            self.wrote_in_thread(&room_id, &root);
        }
        Ok(())
    }

    /// Range ce qu'a donné l'essai d'un message, `message` étant ce qu'il était avant. Rend la liste.
    /// `by_hand` : l'agent est là, et la page lui dit l'échec ; sinon, une bannière le dira.
    async fn settle(&self, message: Scheduled, outcome: &Outcome, by_hand: bool) -> Result<Vec<Scheduled>> {
        let list = self
            .change_scheduled(|list| {
                if matches!(outcome, Outcome::Sent) {
                    list.retain(|kept| kept.key != message.key);
                    return Ok(());
                }
                let Some(kept) = list.iter_mut().find(|kept| kept.key == message.key) else { return Ok(()) };
                // Peut-être arrivé lors d'un essai d'avant : un refus n'y change rien.
                let refused = match message.fate {
                    Fate::Doubtful | Fate::Retrying => Fate::Doubtful,
                    _ => Fate::Refused,
                };
                *kept = Scheduled { untold: false, ..message };
                match outcome {
                    Outcome::Sent | Outcome::NotSent => {}
                    Outcome::Unsure => kept.fate = if by_hand { Fate::Doubtful } else { Fate::Retrying },
                    Outcome::Refused(reason) => {
                        kept.fate = refused;
                        kept.reason = Some(reason.clone());
                        kept.untold = !by_hand;
                    }
                    // L'agent là, rien d'autre ne change : il répond, ou le message garde son heure.
                    Outcome::AsksRoom(members) => {
                        kept.asks_room = true;
                        kept.could_notify = true;
                        if !by_hand {
                            kept.fate = refused;
                            kept.reason = Some(asks_room(*members));
                            kept.untold = true;
                        }
                    }
                    Outcome::RightLost => {
                        // Il le sait, maintenant : le prochain envoi part.
                        kept.could_notify = false;
                        kept.asks_room = false;
                        if !by_hand {
                            kept.fate = refused;
                            kept.reason = Some(right_lost());
                            kept.untold = true;
                        }
                    }
                }
                Ok(())
            })
            .await?;
        let _ = self.app.emit(SCHEDULED_CHANGED, &list);
        Ok(list)
    }

    /// Une bannière pour chaque message qui n'est pas parti. Refusée pendant un silence, elle est
    /// redemandée au regard suivant : comme les rappels, elle attend sa fin.
    async fn tell_failures(&self) -> Result<()> {
        let Some(alerts) = &self.alerts else { return Ok(()) };
        self.tell_untold(|message| alerts.remind(banner_title(message.fate), &banner_text(message), &message.room_id))
            .await
    }

    /// Montre par `show` les échecs pas encore annoncés ; ceux qu'il a montrés ne le seront plus.
    pub(super) async fn tell_untold(&self, show: impl Fn(&Scheduled) -> bool) -> Result<()> {
        let mut told = self.scheduled_list().await?;
        told.retain(|kept| kept.untold && show(kept));
        if told.is_empty() {
            return Ok(());
        }
        self.change_scheduled(|list| {
            for kept in list.iter_mut().filter(|kept| told.iter().any(|told| told.key == kept.key)) {
                kept.untold = false;
            }
            Ok(())
        })
        .await?;
        Ok(())
    }

    /// Change la liste en un seul tour de la base. Une erreur de `change` n'écrit rien.
    async fn change_scheduled(
        &self,
        change: impl FnOnce(&mut Vec<Scheduled>) -> Result<()> + Send,
    ) -> Result<Vec<Scheduled>> {
        let store = self.saved_store().await?;
        let mut list = store.read_value(SCHEDULED_KEY).await?;
        change(&mut list)?;
        store.write_value(SCHEDULED_KEY, &list).await?;
        Ok(list)
    }

    /// Comme si l'app s'était arrêtée pendant l'envoi de tous les messages.
    #[cfg(test)]
    pub(super) async fn leave_sending(&self) {
        let sending = |list: &mut Vec<Scheduled>| {
            list.iter_mut().for_each(|kept| kept.fate = Fate::Sending);
            Ok(())
        };
        self.change_scheduled(sending).await.unwrap();
    }

    async fn room_of(&self, room_id: &str) -> Option<Room> {
        self.client().await.ok()?.get_room(&RoomId::parse(room_id).ok()?)
    }

    /// Membres du salon, comme la page les compte ; zéro s'il est inconnu.
    async fn members_of(&self, room_id: &str) -> u64 {
        self.room_of(room_id).await.map_or(0, |room| room.joined_members_count())
    }

    /// « @room » de l'agent prévient-il ce salon ? Rien si ses droits ne se lisent pas.
    async fn notifies_room(&self, room_id: &str) -> Option<bool> {
        let room = self.room_of(room_id).await?;
        let levels = room.power_levels().await.ok()?;
        Some(levels.user_can_trigger_room_notification(room.own_user_id()))
    }

    async fn server_answers(&self) -> bool {
        let Ok(client) = self.client().await else { return false };
        let once = RequestConfig::new().disable_retry().timeout(ANSWER_LIMIT);
        client.fetch_server_versions(Some(once)).await.is_ok()
    }
}

/// « @room » est dans le message.
fn says_room(message: &Scheduled) -> bool {
    message.mentions.as_ref().is_some_and(|mentions| mentions.room)
}

fn asks_room(members: u64) -> String {
    format!(
        "«\u{a0}@room\u{a0}» préviendrait maintenant les {members}\u{a0}membres du canal. \
         «\u{a0}Envoyer maintenant\u{a0}» vous demandera de confirmer."
    )
}

fn right_lost() -> String {
    "vous n'avez plus le droit de prévenir tout le canal avec «\u{a0}@room\u{a0}». \
     «\u{a0}Envoyer maintenant\u{a0}» l'enverra sans prévenir le canal."
        .to_owned()
}

/// Attend cette heure (ms). Par petits pas : un minuteur s'arrête pendant la veille du poste.
async fn past(end: u64) {
    loop {
        let left = end.saturating_sub(now_ms());
        if left == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(left.min(1_000))).await;
    }
}

/// Ce que dit l'échec d'une requête partie. Dans le doute, le message est peut-être arrivé : une
/// passerelle peut perdre la réponse du serveur.
fn verdict(error: &matrix_sdk::Error) -> Outcome {
    let refused = || Outcome::Refused(error.to_string());
    let http = match error {
        matrix_sdk::Error::Http(http) => http.as_ref(),
        // Le partage de la clé du canal a échoué : rien n'est parti.
        matrix_sdk::Error::ConcurrentRequestFailed => return Outcome::NotSent,
        _ => return refused(),
    };
    match http {
        HttpError::Reqwest(e) if e.is_connect() => Outcome::NotSent,
        HttpError::RefreshToken(_) => Outcome::NotSent,
        HttpError::IntoHttp(_) => refused(),
        HttpError::Api(_) => match http.as_client_api_error() {
            Some(answer) if matches!(answer.error_kind(), Some(ErrorKind::LimitExceeded(_))) => Outcome::NotSent,
            Some(answer) if answer.status_code.is_client_error() => refused(),
            _ => Outcome::Unsure,
        },
        HttpError::Reqwest(_) | HttpError::Cached(_) => Outcome::Unsure,
    }
}

/// Le titre de la bannière : pas parti, ou peut-être.
pub(super) fn banner_title(fate: Fate) -> &'static str {
    match fate {
        Fate::Doubtful => "Message programmé peut-être envoyé",
        _ => "Message programmé non envoyé",
    }
}

/// Le texte de la bannière : où, et le début du message.
fn banner_text(message: &Scheduled) -> String {
    format!("Pour {}\u{a0}: {}", message.room_name, super::excerpt(&message.text).unwrap_or_default())
}
