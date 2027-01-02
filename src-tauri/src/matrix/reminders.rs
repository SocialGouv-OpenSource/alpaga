//! Rappels (#661) : « Me le rappeler » sur un message, comme dans Mattermost
//! et Slack. À l'heure dite, une bannière ramène au message. Le rappel échu reste
//! dans la liste (#2004) jusqu'à ce qu'on l'ouvre, le retire ou le reporte : une
//! bannière manquée ne le perd pas.
//!
//! Les rappels restent sur l'appareil, chiffrés comme les détails des messages
//! enregistrés (`saved.rs`), et disparaissent avec la base à la déconnexion.
//! Une tâche du moteur regarde toutes les 20 secondes ceux qui sont échus.
//! Pendant « Ne pas déranger » (#645), ils attendent sa fin.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{Arc, MatrixService, Result};

/// Les rappels, chiffrés dans la base du compte.
const REMINDERS_KEY: &[u8] = b"alpaga.reminders";
/// Événement de l'interface : la liste des rappels a changé.
const REMINDERS_CHANGED: &str = "reminders";
/// Événement de l'interface : un rappel vient d'échoir ; un clic sur sa bannière
/// ouvre son salon, et l'interface va au message.
const REMINDER_DUE: &str = "reminder-due";
/// Intervalle entre deux regards sur les rappels échus.
const TICK: Duration = Duration::from_secs(20);

/// Un rappel : le message, tel que la liste « Rappels » le montre, et l'heure.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    /// Identifiant du message (`$…`).
    pub key: String,
    pub room_id: String,
    /// Nom du canal, pour la bannière.
    pub room_name: String,
    pub thread_root: Option<String>,
    pub sender: String,
    pub sender_name: String,
    #[serde(default)]
    pub sender_avatar: Option<String>,
    pub body: String,
    /// Heure du message (ms).
    pub ts: u64,
    /// Heure du rappel (ms).
    pub at: u64,
    /// Échu (#2004) : sa bannière a été montrée, une seule fois, même après un
    /// redémarrage. Absent d'un rappel gardé par une version d'avant.
    #[serde(default)]
    pub due: bool,
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn reminders_list(service: tauri::State<'_, Arc<MatrixService>>) -> Result<Vec<Reminder>, String> {
    service.inner().clone().reminders_list().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn reminder_add(
    service: tauri::State<'_, Arc<MatrixService>>,
    reminder: Reminder,
) -> Result<Vec<Reminder>, String> {
    service.inner().clone().reminder_add(reminder).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn reminder_remove(
    service: tauri::State<'_, Arc<MatrixService>>,
    key: String,
) -> Result<Vec<Reminder>, String> {
    service.inner().clone().reminder_remove(key).await.map_err(crate::fail)
}

impl MatrixService {
    /// Les rappels échus, puis ceux à venir, du plus proche au plus lointain.
    pub async fn reminders_list(self: Arc<Self>) -> Result<Vec<Reminder>> {
        self.saved_store().await?.read_value(REMINDERS_KEY).await
    }

    /// Ajoute un rappel, ou en reporte un ; un message n'en a qu'un, le dernier
    /// choisi. Rend la liste.
    pub async fn reminder_add(self: Arc<Self>, reminder: Reminder) -> Result<Vec<Reminder>> {
        if !reminder.key.starts_with('$') {
            return Err(anyhow::anyhow!("Message pas encore envoyé\u{a0}: réessayez dans un instant."));
        }
        let store = self.saved_store().await?;
        let list = with(store.read_value(REMINDERS_KEY).await?, reminder);
        store.write_value(REMINDERS_KEY, &list).await?;
        Ok(list)
    }

    /// Retire le rappel d'un message, échu ou à venir. Rend la liste.
    pub async fn reminder_remove(self: Arc<Self>, key: String) -> Result<Vec<Reminder>> {
        let store = self.saved_store().await?;
        let mut list: Vec<Reminder> = store.read_value(REMINDERS_KEY).await?;
        list.retain(|kept| kept.key != key);
        store.write_value(REMINDERS_KEY, &list).await?;
        Ok(list)
    }

    /// Tant que la session est ouverte : les rappels échus, toutes les 20 secondes.
    pub(super) async fn reminders_task(self: Arc<Self>) {
        loop {
            tokio::time::sleep(TICK).await;
            if let Err(e) = self.fire_due_reminders(now_ms()).await {
                tracing::warn!("rappels pas vérifiés : {e:#}");
            }
        }
    }

    /// Montre la bannière des rappels échus à `now`, une seule fois : ils restent dans
    /// la liste, marqués avant la bannière.
    /// Pendant « Ne pas déranger » ou hors des heures choisies (#1813), rien : ils
    /// attendent la reprise. Rend ceux montrés.
    pub(super) async fn fire_due_reminders(&self, now: u64) -> Result<Vec<Reminder>> {
        if self.alerts.as_ref().is_some_and(|alerts| alerts.quiet()) {
            return Ok(Vec::new());
        }
        let store = self.saved_store().await?;
        let mut list: Vec<Reminder> = store.read_value(REMINDERS_KEY).await?;
        let due = mark_due(&mut list, now);
        if due.is_empty() {
            return Ok(due);
        }
        store.write_value(REMINDERS_KEY, &list).await?;
        drop(store);
        for reminder in &due {
            if let Some(alerts) = &self.alerts {
                alerts.remind("Rappel", &banner_text(reminder), &reminder.room_id);
            }
            let _ = self.app.emit(REMINDER_DUE, reminder);
        }
        let _ = self.app.emit(REMINDERS_CHANGED, &list);
        Ok(due)
    }
}

/// Maintenant, en millisecondes depuis 1970.
pub(super) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// La liste avec ce rappel, à venir, à la place de celui du même message, du plus
/// proche au plus lointain.
fn with(mut list: Vec<Reminder>, reminder: Reminder) -> Vec<Reminder> {
    list.retain(|kept| kept.key != reminder.key);
    list.push(Reminder { due: false, ..reminder });
    list.sort_by_key(|kept| kept.at);
    list
}

/// Marque les rappels qui viennent d'échoir à `now`, et les rend.
fn mark_due(list: &mut [Reminder], now: u64) -> Vec<Reminder> {
    let fresh = list.iter_mut().filter(|reminder| !reminder.due && reminder.at <= now);
    fresh
        .map(|reminder| {
            reminder.due = true;
            reminder.clone()
        })
        .collect()
}

/// Le texte de la bannière : qui, où, et le début du message.
fn banner_text(reminder: &Reminder) -> String {
    let excerpt = super::excerpt(&reminder.body).unwrap_or_default();
    format!("Message de {} dans {}\u{a0}: {excerpt}", reminder.sender_name, reminder.room_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reminder(key: &str, at: u64) -> Reminder {
        Reminder {
            key: key.to_owned(),
            room_id: "!salon:exemple.fr".to_owned(),
            room_name: "#atlas".to_owned(),
            thread_root: None,
            sender: "@camille:exemple.fr".to_owned(),
            sender_name: "Camille".to_owned(),
            sender_avatar: None,
            body: "Peux-tu relire\nle compte rendu ?".to_owned(),
            ts: 1,
            at,
            due: false,
        }
    }

    #[test]
    fn un_message_n_a_qu_un_rappel_et_la_liste_va_du_plus_proche_au_plus_lointain() {
        let list = with(Vec::new(), reminder("$b", 200));
        let list = with(list, reminder("$a", 100));
        let list = with(list, reminder("$b", 50));
        let keys: Vec<(&str, u64)> = list.iter().map(|r| (r.key.as_str(), r.at)).collect();
        assert_eq!(keys, [("$b", 50), ("$a", 100)]);
    }

    #[test]
    fn un_rappel_echu_est_marque_une_seule_fois() {
        let mut list = vec![reminder("$a", 100), reminder("$b", 200)];
        assert_eq!(mark_due(&mut list, 150).iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["$a"]);
        assert_eq!(list.iter().map(|r| r.due).collect::<Vec<_>>(), [true, false]);
        assert_eq!(mark_due(&mut list, 150), []);
    }

    /// Gardé par une version d'avant (#2004), sans `due` : il se relit, et sa bannière l'attend.
    #[test]
    fn un_rappel_d_une_version_d_avant_se_relit() {
        let mut old = serde_json::to_value(reminder("$a", 100)).unwrap();
        old.as_object_mut().unwrap().remove("due").unwrap();
        let mut list: Vec<Reminder> = serde_json::from_value(serde_json::json!([old])).unwrap();
        assert_eq!(list, [reminder("$a", 100)]);
        assert_eq!(mark_due(&mut list, 150).len(), 1);
    }

    #[test]
    fn la_banniere_dit_qui_ou_et_le_debut_du_message() {
        assert_eq!(
            banner_text(&reminder("$a", 1)),
            "Message de Camille dans #atlas\u{a0}: Peux-tu relire le compte rendu ?"
        );
    }
}
