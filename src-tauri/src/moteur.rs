//! Le moteur d'Alpaga sans Tauri, pour la TUI (#635).
//!
//! Racine de la crate `alpaga-moteur` (`tui/moteur`), à côté de `lib.rs` pour
//! que les modules du moteur se trouvent là où ils sont : aucun fichier n'est
//! déplacé, et l'app ne compile pas ce fichier. `tui/moteur/build.rs` pose
//! `sans_tauri`, qui retire ce qui touche Tauri (commandes, `AppHandle`,
//! bannières et pastille), et `desktop` ou `mobile`, que pose d'habitude le
//! script de build de Tauri. Les appels à `tauri::async_runtime` du moteur
//! passent par `tui/tauri-tokio`, renommée `tauri` dans les dépendances de
//! `alpaga-moteur` seulement.
//!
//! Un nouvel usage de Tauri dans le moteur casse cette crate : le correctif est
//! un `#[cfg(not(sans_tauri))]` (workflow `tui.yml`).

// Le moteur est écrit pour l'app : une partie ne sert pas à la TUI.
#![allow(dead_code, unused_imports, unused_variables)]

pub mod identite;
#[cfg(desktop)]
pub mod logs;
pub mod matrix;
pub mod model;
pub mod notifications;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub mod open_files;
pub mod rapports;
pub mod sections;
pub mod sound;
pub mod storage;
pub mod texte;

pub use matrix::{Host, MatrixService};

/// Une erreur pour l'interface, comme dans `lib.rs`.
fn fail(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Ce que `notifications.rs` met à la place des alertes de l'app.
mod sans_tauri {
    use std::{collections::HashSet, time::Instant};

    use matrix_sdk::{Room, sync::Notification};

    use crate::{model::RoomsUpdate, notifications::DoNotDisturb};

    /// Les alertes de l'app (bannières, pastille, icône de la barre) : sans
    /// valeur possible. Le champ `alerts` du moteur reste `None`, et ses appels
    /// se compilent tels quels.
    pub enum Alerts {}

    impl Alerts {
        pub fn session_started(&self, _known: HashSet<String>) {
            match *self {}
        }

        pub fn set_catching_up(&self, _on: bool) {
            match *self {}
        }

        pub fn caught_up(&self) {
            match *self {}
        }

        pub fn session_ended(&self) {
            match *self {}
        }

        pub fn rooms_listed(&self, _update: &RoomsUpdate, _built: Instant) {
            match *self {}
        }

        pub async fn on_notification(&self, _notification: Notification, _room: Room) -> bool {
            match *self {}
        }

        /// Rappels (#667) : jamais en « Ne pas déranger », jamais de bannière.
        pub fn do_not_disturb(&self) -> Option<DoNotDisturb> {
            match *self {}
        }

        pub fn remind(&self, _title: &str, _body: &str, _room_id: &str) -> bool {
            match *self {}
        }
    }
}
