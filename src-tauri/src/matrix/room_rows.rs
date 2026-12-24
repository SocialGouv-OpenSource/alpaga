//! La liste des salons sans tout recalculer (#702).
//!
//! Chaque ligne de la liste coûte plusieurs lectures : étiquettes, fils non
//! lus (cache d'événements), mode de notification, mentions et accusés de
//! lecture, règle d'accès, dans la base chiffrée. Avant, un seul message
//! reçu les refaisait pour tous les salons. Désormais, une ligne n'est
//! recalculée que si son salon a changé :
//!
//! - son empreinte, tirée de ce que le SDK garde en mémoire (nom, sujet,
//!   avatar, compteurs de non-lus et de mentions, accusés, étiquettes
//!   notables, état…), n'est plus la même ;
//! - ou un événement l'a signalé ([`RoomsRefresh::room`], [`RoomsRefresh::mark`]) :
//!   ses fils, ses événements rangés dans le cache ;
//! - ou un changement qui touche tous les salons a tout redemandé
//!   ([`RoomsRefresh::notify_one`]) : réglages et sections, étiquettes,
//!   règles de notification, action de l'utilisateur.
//!
//! Ce qui dépend de toute la liste (équipes, ordre, règles d'accès lues
//! ensuite sur le serveur, @room ignoré) est refait à chaque fois, sans
//! lecture de la base.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    sync::Mutex,
};

use matrix_sdk::Room;
use tokio::sync::{Notify, futures::Notified};

use crate::model::Channel;

/// Les salons à recalculer au prochain passage.
#[derive(Debug)]
pub(super) struct Dirty {
    /// Tous.
    pub all: bool,
    /// Ceux-là, en plus de ceux dont l'empreinte a changé.
    pub rooms: HashSet<String>,
}

impl Dirty {
    /// Rien de signalé : seules les empreintes décident.
    pub fn none() -> Self {
        Self { all: false, rooms: HashSet::new() }
    }

    /// Tout à recalculer.
    pub fn all() -> Self {
        Self { all: true, rooms: HashSet::new() }
    }

    fn wants(&self, room_id: &str) -> bool {
        self.all || self.rooms.contains(room_id)
    }
}

/// Demande de recalcul de la liste : de tous les salons, ou de quelques-uns.
pub(super) struct RoomsRefresh {
    notify: Notify,
    dirty: Mutex<Dirty>,
    /// Demandes de recalcul de tous les salons, pour les essais.
    #[cfg(test)]
    pub all_requests: std::sync::atomic::AtomicUsize,
    /// Salons demandés par la tâche des canaux de la synthèse, pour les essais.
    #[cfg(test)]
    pub digest_marks: std::sync::atomic::AtomicUsize,
}

impl Default for RoomsRefresh {
    fn default() -> Self {
        // La première liste se calcule en entier.
        Self {
            notify: Notify::new(),
            dirty: Mutex::new(Dirty::all()),
            #[cfg(test)]
            all_requests: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            digest_marks: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

impl RoomsRefresh {
    /// Tous les salons sont à recalculer (le nom reste celui de `Notify`).
    pub fn notify_one(&self) {
        #[cfg(test)]
        self.all_requests.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.dirty.lock().unwrap().all = true;
        self.notify.notify_one();
    }

    /// Ce salon est à recalculer, tout de suite.
    pub fn room(&self, room_id: &str) {
        self.mark(room_id);
        self.notify.notify_one();
    }

    /// Ce salon est à recalculer, au prochain passage.
    pub fn mark(&self, room_id: &str) {
        self.dirty.lock().unwrap().rooms.insert(room_id.to_owned());
    }

    pub fn notified(&self) -> Notified<'_> {
        self.notify.notified()
    }

    /// Ce qui est à recalculer ; la suite repart de rien.
    pub fn take(&self) -> Dirty {
        std::mem::replace(&mut *self.dirty.lock().unwrap(), Dirty::none())
    }
}

/// Une ligne calculée, et ce qui permet de la reprendre telle quelle.
pub(super) struct Row {
    fingerprint: u64,
    /// La règle d'accès lue dans l'état du salon, s'il la porte.
    pub local_rule: Option<super::AccessRule>,
    pub channel: Channel,
}

/// Les lignes du dernier calcul, par salon.
#[derive(Default)]
pub(super) struct RowCache {
    rows: HashMap<String, Row>,
}

impl RowCache {
    /// La ligne gardée pour ce salon, si rien ne demande de la recalculer.
    pub fn reusable(&self, room_id: &str, fingerprint: u64, dirty: &Dirty) -> Option<&Row> {
        if dirty.wants(room_id) {
            return None;
        }
        self.rows.get(room_id).filter(|row| row.fingerprint == fingerprint)
    }

    pub fn keep(&mut self, room_id: String, fingerprint: u64, local_rule: Option<super::AccessRule>, channel: Channel) {
        self.rows.insert(room_id, Row { fingerprint, local_rule, channel });
    }

    /// La règle d'accès de la copie locale du salon, telle que le dernier
    /// calcul l'a lue ; `None` si elle ne la porte pas, ou s'il n'est pas dans
    /// la liste.
    pub fn local_rule(&self, room_id: &str) -> Option<super::AccessRule> {
        self.rows.get(room_id).and_then(|row| row.local_rule)
    }

    /// Oublie les salons qui ne sont plus dans la liste.
    pub fn retain(&mut self, present: &HashSet<String>) {
        self.rows.retain(|room_id, _| present.contains(room_id));
    }
}

/// Empreinte d'un salon : ce que le SDK en garde en mémoire et dont dépend
/// sa ligne, sans lecture de la base.
pub(super) fn fingerprint(room: &Room) -> u64 {
    let mut h = DefaultHasher::new();
    room.cached_display_name().map(|name| name.to_string()).hash(&mut h);
    room.name().hash(&mut h);
    room.topic().hash(&mut h);
    room.avatar_url().map(|url| url.to_string()).hash(&mut h);
    format!("{:?}", room.join_rule()).hash(&mut h);
    let mut targets: Vec<String> = room.direct_targets().iter().map(|target| target.as_str().to_owned()).collect();
    targets.sort();
    targets.hash(&mut h);
    let counts = room.unread_notification_counts();
    (counts.notification_count, counts.highlight_count).hash(&mut h);
    (room.num_unread_messages(), room.num_unread_mentions(), room.num_unread_notifications()).hash(&mut h);
    (room.is_marked_unread(), room.is_favourite(), room.is_low_priority()).hash(&mut h);
    format!("{:?}", room.state()).hash(&mut h);
    room.canonical_alias().map(|alias| alias.to_string()).hash(&mut h);
    room.alt_aliases().iter().map(|alias| alias.to_string()).collect::<Vec<_>>().hash(&mut h);
    room.encryption_state().is_encrypted().hash(&mut h);
    room.joined_members_count().hash(&mut h);
    room.latest_event_timestamp().map(|ts| u64::from(ts.0)).hash(&mut h);
    call_participants(room).hash(&mut h);
    h.finish()
}

/// Personnes dans l'appel de groupe du salon (#1160), d'après l'état que le
/// SDK garde en mémoire : une par compte, même entrée depuis deux appareils.
/// 0 sans appel, ou quand tous les participants sont périmés (partis sans
/// raccrocher).
pub(super) fn call_participants(room: &Room) -> u64 {
    room.active_room_call_participants().into_iter().collect::<HashSet<_>>().len() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_salon_signale_ou_tous() {
        let none = Dirty::none();
        assert!(!none.wants("!a:exemple.fr"));
        let all = Dirty::all();
        assert!(all.wants("!a:exemple.fr"));
        let refresh = RoomsRefresh::default();
        // La première liste : tout.
        assert!(refresh.take().all);
        refresh.mark("!a:exemple.fr");
        let dirty = refresh.take();
        assert!(!dirty.all && dirty.wants("!a:exemple.fr") && !dirty.wants("!b:exemple.fr"));
        refresh.notify_one();
        assert!(refresh.take().all);
        assert!(!refresh.take().all);
    }
}
