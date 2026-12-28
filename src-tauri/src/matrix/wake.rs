//! Sortie de veille et changement de réseau, au bureau (#700).
//!
//! Après la veille, la requête de synchronisation en cours attend sur une
//! connexion morte. Les serveurs des agents ne parlent que HTTP/1.1 : seule la
//! sonde TCP la voit, en une minute environ, et l'app a l'air à jour pendant ce
//! temps (`http.rs`). Le passage du Wi-Fi au partage de connexion fait de même.
//!
//! Toutes les 5 s, le moteur regarde deux choses :
//! - l'horloge murale : un saut bien plus long que 5 s veut dire que
//!   l'ordinateur dormait (l'horloge des minuteries de tokio, elle, s'arrête
//!   pendant la veille) ;
//! - l'adresse locale de la route par défaut : `connect` d'un socket UDP vers
//!   une adresse de documentation choisit la route sans rien envoyer.
//!
//! L'un ou l'autre change : la synchronisation est arrêtée puis relancée. La
//! requête bloquée est abandonnée, la suivante part sur une connexion neuve. La
//! page montre « Mise à jour des messages… » jusqu'à la première réponse du
//! serveur. Au réveil, les mentions et les messages directs reçus pendant la
//! veille ont leur bannière (`notifications.rs`).

use std::{
    net::{IpAddr, UdpSocket},
    sync::Arc,
    time::Duration,
};

use matrix_sdk_ui::{room_list_service::State as RoomListState, sync_service::SyncService};
use serde::Serialize;

use super::{MatrixService, sending::stop_sync};

/// Rythme de la surveillance.
pub(super) const TICK: Duration = Duration::from_secs(5);
/// Saut de l'horloge murale, au-delà du rythme, qui dit une mise en veille.
const SLEPT: Duration = Duration::from_secs(30);
/// Attente de la première réponse du serveur après la relance. Au-delà, le
/// bandeau de panne prend le relais (#563).
const RESUME_LIMIT: Duration = Duration::from_secs(60);

/// Adresses de documentation (RFC 5737, RFC 3849) : jamais jointes, seulement
/// routées.
const PROBE_V4: &str = "203.0.113.1:9";
const PROBE_V6: &str = "[2001:db8::1]:9";

/// Adresses locales des routes par défaut, IPv4 et IPv6 : `None` sans route.
pub(super) type Route = (Option<IpAddr>, Option<IpAddr>);

pub(super) fn route() -> Route {
    (local_address("0.0.0.0:0", PROBE_V4), local_address("[::]:0", PROBE_V6))
}

fn local_address(bind: &str, probe: &str) -> Option<IpAddr> {
    let socket = UdpSocket::bind(bind).ok()?;
    socket.connect(probe).ok()?;
    socket.local_addr().ok().map(|address| address.ip())
}

/// Pourquoi la synchronisation repart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    /// Sortie de veille ; l'heure (ms) du dernier passage avant elle.
    Wake { slept_at: u64 },
    /// Nouveau réseau.
    Network,
}

/// Ce que la page affiche pendant la reprise.
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Resuming {
    Veille,
    Reseau,
}

/// Le dernier passage de la surveillance.
pub(super) struct Watch {
    last_ms: u64,
    route: Route,
}

impl Watch {
    pub(super) fn new(now_ms: u64, route: Route) -> Self {
        Self { last_ms: now_ms, route }
    }

    /// Un passage : la raison de relancer la synchronisation, s'il y en a une.
    /// Sans route, rien ne sert de relancer : le retour d'une route le fera.
    pub(super) fn tick(&mut self, now_ms: u64, route: Route) -> Option<Reason> {
        let slept_at = self.last_ms;
        let gap = now_ms.saturating_sub(slept_at);
        self.last_ms = now_ms;
        let changed = route != self.route;
        self.route = route;
        if gap >= (TICK + SLEPT).as_millis() as u64 {
            Some(Reason::Wake { slept_at })
        } else if changed && route != (None, None) {
            Some(Reason::Network)
        } else {
            None
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

impl MatrixService {
    /// Surveillance de la veille et du réseau, le temps de la session.
    #[cfg_attr(test, allow(dead_code))]
    pub(super) async fn wake_task(self: Arc<Self>, sync: Arc<SyncService>) {
        let mut watch = Watch::new(now_ms(), route());
        loop {
            tokio::time::sleep(TICK).await;
            if let Some(reason) = watch.tick(now_ms(), route()) {
                self.resume_sync_after(&sync, reason).await;
                // Le temps de la reprise ne compte pas comme une veille.
                watch = Watch::new(now_ms(), route());
            }
        }
    }

    /// Arrête puis relance la synchronisation, et attend la réponse du serveur.
    #[cfg_attr(test, allow(dead_code))]
    async fn resume_sync_after(&self, sync: &Arc<SyncService>, reason: Reason) {
        tracing::info!("synchronisation relancée : {reason:?}");
        let shown = match reason {
            Reason::Wake { .. } => Resuming::Veille,
            Reason::Network => Resuming::Reseau,
        };
        let _ = self.app.emit("sync-resuming", Some(shown));
        #[cfg(not(sans_tauri))]
        if let (Reason::Wake { slept_at }, Some(alerts)) = (reason, &self.alerts) {
            // Une marge d'un passage : un message arrivé juste avant la veille
            // n'était peut-être pas encore reçu.
            alerts.catch_up_since(slept_at.saturating_sub(TICK.as_millis() as u64));
        }
        let mut states = sync.room_list_service().state();
        stop_sync(sync.clone()).await;
        sync.start().await;
        let answered = tokio::time::timeout(RESUME_LIMIT, async {
            while let Some(state) = states.next().await {
                if state == RoomListState::Running {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        if !answered {
            tracing::warn!("synchronisation sans réponse {RESUME_LIMIT:?} après sa relance");
        }
        #[cfg(not(sans_tauri))]
        if let Some(alerts) = &self.alerts {
            // Les bannières partent hors de la synchronisation : un temps pour
            // qu'elles soient toutes passées avant de clore le rattrapage.
            if answered {
                tokio::time::sleep(crate::notifications::SETTLE).await;
            }
            alerts.caught_up_after_wake();
        }
        let _ = self.app.emit("sync-resuming", None::<Resuming>);
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    const WIFI: Route = (Some(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20))), None);
    const PARTAGE: Route = (Some(IpAddr::V4(Ipv4Addr::new(172, 20, 10, 3))), None);
    const AUCUNE: Route = (None, None);

    #[test]
    fn un_passage_ordinaire_ne_relance_rien() {
        let mut watch = Watch::new(1_000_000, WIFI);
        assert_eq!(watch.tick(1_005_000, WIFI), None);
        assert_eq!(watch.tick(1_011_000, WIFI), None);
    }

    #[test]
    fn un_saut_de_l_horloge_dit_la_sortie_de_veille() {
        let mut watch = Watch::new(1_000_000, WIFI);
        assert_eq!(watch.tick(1_000_000 + 45 * 60_000, WIFI), Some(Reason::Wake { slept_at: 1_000_000 }));
        // Le passage suivant repart de l'heure du réveil.
        assert_eq!(watch.tick(1_000_000 + 45 * 60_000 + 5_000, WIFI), None);
    }

    #[test]
    fn un_nouveau_reseau_relance_mais_pas_sa_perte() {
        let mut watch = Watch::new(0, WIFI);
        assert_eq!(watch.tick(5_000, PARTAGE), Some(Reason::Network));
        assert_eq!(watch.tick(10_000, AUCUNE), None);
        assert_eq!(watch.tick(15_000, AUCUNE), None);
        assert_eq!(watch.tick(20_000, WIFI), Some(Reason::Network));
    }

    #[test]
    fn la_veille_l_emporte_sur_le_changement_de_reseau() {
        let mut watch = Watch::new(0, WIFI);
        assert_eq!(watch.tick(3_600_000, PARTAGE), Some(Reason::Wake { slept_at: 0 }));
    }

    #[test]
    fn la_route_se_lit_sans_rien_envoyer() {
        // Sans réseau dans l'essai, `None` ; avec, une adresse locale.
        let (v4, _) = route();
        assert!(v4.is_none_or(|ip| !ip.is_unspecified()));
    }
}
