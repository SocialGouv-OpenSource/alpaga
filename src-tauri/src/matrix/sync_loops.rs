//! Service de synchronisation dont on sait quand les deux boucles écoutent (#1636).
//!
//! Le SDK mène deux boucles : la liste des salons et le chiffrement. Chacune ne s'abonne à
//! l'ordre d'arrêt qu'à son premier passage. À l'arrêt, le SDK donne l'ordre au chiffrement
//! une seule fois, par une fonction qui n'est pas publique : donné trop tôt, il se perd, et
//! l'arrêt ne finit jamais. [`Synchro::listening`] attend donc que les deux soient passées.
//!
//! Le SDK ne dit pas quand une boucle est partie, mais il attache à chacune le « span » de
//! journal qu'on lui donne (`with_parent_span`) : il y entre et en sort à chaque passage.
//! Ce span a ici son propre observateur, [`Watcher`], qui n'écrit rien au journal. Pour
//! savoir de quelle boucle il s'agit, il numérote les copies du span, que le SDK fait
//! toujours dans le même ordre : une par départ, une pour le chiffrement, une pour la liste.
//! Une version du SDK qui changerait cet ordre ferait échouer
//! `ordre_d_arret_attend_la_boucle_du_chiffrement`.

#[cfg(test)]
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::{ops::Deref, time::Duration};

use anyhow::{Context, Result};
use matrix_sdk::Client;
use matrix_sdk_ui::sync_service::SyncService;
use tokio::sync::watch;
use tracing::{
    Dispatch, Event, Metadata, Subscriber,
    level_filters::LevelFilter,
    span::{Attributes, Id, Record},
};

const SPAN_NAME: &str = "boucles de synchronisation";

/// Filet, si le SDK change : l'ordre part quand même, comme avant #1636.
const LISTENING_LIMIT: Duration = Duration::from_secs(2);

/// Numéros des copies du span, dans l'ordre où le SDK les fait.
const ROOT: u64 = 1;
const START: u64 = 2;
const ENCRYPTION: u64 = 3;
const ROOM_LIST: u64 = 4;

/// Boucles du dernier départ qui ont fait leur premier passage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Listening {
    pub(super) room_list: bool,
    pub(super) encryption: bool,
}

/// Le service du SDK, et ce qu'on sait de ses boucles.
pub(super) struct Synchro {
    service: SyncService,
    listening: watch::Receiver<Listening>,
    /// Essais : retard, en millisecondes, du premier passage de la boucle du chiffrement,
    /// comme sur une machine chargée.
    #[cfg(test)]
    pub(super) encryption_delay: Arc<AtomicU64>,
}

impl Synchro {
    pub(super) async fn new(client: Client) -> Result<Self> {
        // Jamais partie : rien à attendre.
        let (sender, listening) = watch::channel(Listening { room_list: true, encryption: true });
        #[cfg(test)]
        let encryption_delay = Arc::<AtomicU64>::default();
        let watcher = Dispatch::new(Watcher {
            listening: sender,
            #[cfg(test)]
            encryption_delay: encryption_delay.clone(),
        });
        let span = tracing::dispatcher::with_default(&watcher, || tracing::error_span!(SPAN_NAME));
        // Mode hors ligne : après une coupure, la synchronisation attend le retour
        // du serveur puis repart d'elle-même. Sans lui, elle s'arrêtait jusqu'au
        // redémarrage de l'app (#159).
        let service = SyncService::builder(client)
            .with_offline_mode()
            .with_parent_span(span)
            .build()
            .await
            .context("démarrage de la synchronisation")?;
        Ok(Self {
            service,
            listening,
            #[cfg(test)]
            encryption_delay,
        })
    }

    /// Attend que les deux boucles du dernier départ écoutent l'ordre d'arrêt.
    pub(super) async fn listening(&self) {
        let mut listening = self.listening.clone();
        let both = listening.wait_for(|loops| loops.room_list && loops.encryption);
        if tokio::time::timeout(LISTENING_LIMIT, both).await.is_err() {
            tracing::warn!(
                "boucles de synchronisation pas parties après {LISTENING_LIMIT:?} : arrêt demandé quand même"
            );
        }
    }

    /// Essais : l'état des boucles, pour choisir l'instant de l'arrêt.
    #[cfg(test)]
    pub(super) fn loops(&self) -> watch::Receiver<Listening> {
        self.listening.clone()
    }
}

impl Deref for Synchro {
    type Target = SyncService;

    fn deref(&self) -> &SyncService {
        &self.service
    }
}

/// Observe le seul span de [`Synchro`] ; tout le reste du journal lui est étranger.
struct Watcher {
    listening: watch::Sender<Listening>,
    #[cfg(test)]
    encryption_delay: Arc<AtomicU64>,
}

impl Subscriber for Watcher {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.is_span() && metadata.name() == SPAN_NAME
    }

    // Sans elle, le journal de toute l'app préparerait aussi ses lignes de détail.
    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(LevelFilter::ERROR)
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(ROOT)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, _: &Event<'_>) {}

    fn clone_span(&self, id: &Id) -> Id {
        let copy = id.into_u64() + 1;
        // Un départ, ou une reprise après une coupure : deux boucles neuves. Entre le retour du
        // serveur et cette copie, l'état est encore celui d'avant la coupure. Un ordre d'arrêt
        // donné là peut se perdre pour la liste des salons : `stop_sync` le redonne après
        // 500 ms, et la boucle du chiffrement est alors partie.
        if matches!(copy, START | ENCRYPTION) {
            self.listening.send_replace(Listening { room_list: false, encryption: false });
        }
        Id::from_u64(copy)
    }

    #[cfg_attr(not(test), allow(unused_variables))]
    fn enter(&self, id: &Id) {
        #[cfg(test)]
        if id.into_u64() == ENCRYPTION && !self.listening.borrow().encryption {
            std::thread::sleep(Duration::from_millis(self.encryption_delay.load(Ordering::Relaxed)));
        }
    }

    /// Fin d'un passage : la boucle s'est abonnée pendant le premier.
    fn exit(&self, id: &Id) {
        self.listening.send_if_modified(|loops| {
            let passed = match id.into_u64() {
                ENCRYPTION => &mut loops.encryption,
                ROOM_LIST => &mut loops.room_list,
                _ => return false,
            };
            !std::mem::replace(passed, true)
        });
    }
}
