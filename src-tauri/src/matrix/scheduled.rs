//! Messages à envoyer plus tard (#1776). C'est l'app qui les envoie : elle doit être ouverte à
//! l'heure dite. Une heure passée, app fermée, Mac en veille ou serveur injoignable, ne se
//! rattrape pas : le message est signalé, et l'agent décide. Il ne part jamais en retard sans lui.
//!
//! Le texte attend sur l'appareil, chiffré comme les rappels (`reminders.rs`), et disparaît avec la
//! base à la déconnexion.
//!
//! **Une seule fois.** Un message est noté `Sending` dans la base avant de partir, et n'en sort
//! qu'une fois pris par la file d'envoi du SDK, qui survit à un redémarrage. Retrouvé `Sending` à
//! l'ouverture de la session, il est peut-être parti : il devient `Doubtful` et ne repart pas seul.

// La version terminal n'a pas encore ces commandes.
#![cfg_attr(sans_tauri, allow(dead_code))]

use std::time::Duration;

use matrix_sdk::{config::RequestConfig, ruma::TransactionId};
use serde::{Deserialize, Serialize};

use super::{Arc, Context, MatrixService, Result, compose::OutgoingMentions, reminders::now_ms};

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

/// Où en est un message programmé.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fate {
    /// Il attend son heure.
    #[default]
    Waiting,
    /// Il part.
    Sending,
    /// L'heure est passée sans que l'app ait pu l'envoyer.
    Missed,
    /// Il n'a pas pu partir : `reason` dit pourquoi.
    Refused,
    /// L'app s'est arrêtée pendant l'envoi : il est peut-être parti.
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
pub async fn scheduled_send_now(service: Service<'_>, key: String) -> Result<Vec<Scheduled>, String> {
    service.inner().clone().scheduled_send_now(&key).await.map_err(crate::fail)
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
        let key = TransactionId::new().to_string();
        let message = Scheduled { key, fate: Fate::Waiting, reason: None, untold: false, ..message };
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
            if list[place].fate == Fate::Sending {
                anyhow::bail!("Ce message est en train de partir.");
            }
            list.remove(place);
            Ok(())
        })
        .await
    }

    /// Envoie un message sans attendre son heure, ou après l'avoir manquée. Rend la liste.
    pub async fn scheduled_send_now(self: Arc<Self>, key: &str) -> Result<Vec<Scheduled>> {
        let message = self.take_scheduled(key, |fate| fate != Fate::Sending).await?;
        let message = message.context("Ce message est déjà parti, ou en train de partir.")?;
        self.clone().deliver(message).await?;
        self.scheduled_list().await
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
        if self.scheduled_list().await?.iter().all(|kept| kept.fate != Fate::Sending) {
            return Ok(());
        }
        let list = self
            .change_scheduled(|list| {
                for kept in list.iter_mut().filter(|kept| kept.fate == Fate::Sending) {
                    kept.fate = Fate::Doubtful;
                }
                Ok(())
            })
            .await?;
        let _ = self.app.emit(SCHEDULED_CHANGED, &list);
        Ok(())
    }

    /// Envoie les messages dont l'heure est venue à `now`, et signale ceux qui l'ont manquée. Le
    /// serveur injoignable, ils attendent encore, le temps du retard permis : la file du SDK les
    /// enverrait sinon à son retour, des heures après.
    pub(super) async fn fire_scheduled(self: Arc<Self>, now: u64) -> Result<()> {
        let waiting = |kept: &&Scheduled| kept.fate == Fate::Waiting && kept.at <= now;
        let list = self.scheduled_list().await?;
        let (late, due): (Vec<&Scheduled>, Vec<&Scheduled>) =
            list.iter().filter(waiting).partition(|kept| kept.at + GRACE < now);
        for message in late {
            self.give_up(message, Fate::Missed, None).await?;
        }
        self.tell_failures().await?;
        if due.is_empty() || !self.server_answers().await {
            return Ok(());
        }
        for message in due {
            // Repris dans la base : il a pu être retiré, ou envoyé, entre-temps.
            if let Some(message) = self.take_scheduled(&message.key, |fate| fate == Fate::Waiting).await? {
                self.clone().deliver(message).await?;
            }
        }
        Ok(())
    }

    /// Note que le message part, et le rend ; rien s'il n'est plus là, ou plus dans un état permis.
    async fn take_scheduled(&self, key: &str, allowed: fn(Fate) -> bool) -> Result<Option<Scheduled>> {
        let mut taken = None;
        self.change_scheduled(|list| {
            if let Some(kept) = list.iter_mut().find(|kept| kept.key == key && allowed(kept.fate)) {
                kept.fate = Fate::Sending;
                kept.reason = None;
                kept.untold = false;
                taken = Some(kept.clone());
            }
            Ok(())
        })
        .await?;
        Ok(taken)
    }

    /// Confie un message noté `Sending` à la file d'envoi, puis le retire ; refusé, il le dit.
    async fn deliver(self: Arc<Self>, message: Scheduled) -> Result<()> {
        let Scheduled { room_id, thread_root, markdown, mentions, reply, .. } = message.clone();
        let reply = reply.map(|quoted| quoted.event_id);
        let sent = self.clone().send_message(room_id, thread_root, markdown, mentions, Vec::new(), reply).await;
        if let Err(e) = sent {
            tracing::warn!("message programmé refusé : {e:#}");
            return self.give_up(&message, Fate::Refused, Some(format!("{e:#}"))).await;
        }
        let list = self
            .change_scheduled(|list| {
                list.retain(|kept| kept.key != message.key);
                Ok(())
            })
            .await?;
        let _ = self.app.emit(SCHEDULED_CHANGED, &list);
        Ok(())
    }

    /// Le message ne partira pas seul : la liste le garde, et une bannière le dira.
    async fn give_up(&self, message: &Scheduled, fate: Fate, reason: Option<String>) -> Result<()> {
        let list = self
            .change_scheduled(|list| {
                if let Some(kept) = list.iter_mut().find(|kept| kept.key == message.key) {
                    kept.fate = fate;
                    kept.reason = reason;
                    kept.untold = true;
                }
                Ok(())
            })
            .await?;
        let _ = self.app.emit(SCHEDULED_CHANGED, &list);
        self.tell_failures().await
    }

    /// Une bannière pour chaque message qui n'est pas parti. Refusée pendant un silence, elle est
    /// redemandée au regard suivant : comme les rappels, elle attend sa fin.
    async fn tell_failures(&self) -> Result<()> {
        let Some(alerts) = &self.alerts else { return Ok(()) };
        self.tell_untold(|message| {
            alerts.remind("Message programmé non envoyé", &banner_text(message), &message.room_id)
        })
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

    async fn server_answers(&self) -> bool {
        let Ok(client) = self.client().await else { return false };
        let once = RequestConfig::new().disable_retry().timeout(ANSWER_LIMIT);
        client.fetch_server_versions(Some(once)).await.is_ok()
    }
}

/// Le texte de la bannière : où, et le début du message.
fn banner_text(message: &Scheduled) -> String {
    format!("Pour {}\u{a0}: {}", message.room_name, super::excerpt(&message.text).unwrap_or_default())
}
