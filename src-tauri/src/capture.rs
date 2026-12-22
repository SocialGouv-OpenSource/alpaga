//! Ni micro, ni caméra, ni partage d'écran pour une page de la fenêtre (#875),
//! sauf le micro, une fois, pour un message vocal demandé par l'agent (#964).
//!
//! Sans gestionnaire, la WebView du Mac accordait le micro et la caméra à toute
//! page qui les demandait (`getUserMedia`), sans rien montrer. Par défaut, la
//! demande est refusée sur toutes les plateformes, et la page reçoit une erreur
//! `NotAllowedError`.
//!
//! Message vocal (#964) : un clic sur le bouton du micro appelle d'abord la
//! commande `allow_microphone_once`, puis `getUserMedia`. La décision accorde
//! alors une seule demande de micro, et seulement dans les `MICRO_WINDOW` qui
//! suivent : une demande plus tardive, une seconde demande, la caméra et le
//! partage d'écran restent refusés. macOS garde son propre accord, qu'il demande
//! à l'agent la première fois.
//!
//! Sur Mac seulement (`MICRO_GRANTED`) :
//! - sous Windows, wry répond à WebView2 sans `SetSavesInProfile(false)` : l'accord
//!   resterait dans le profil, et cette décision ne serait plus consultée ;
//! - sous Linux, wry n'active pas le micro de WebKitGTK ;
//! - sur iPhone et Android, le micro attend ses réglages (`NSMicrophoneUsageDescription`,
//!   `RECORD_AUDIO`) : iOS arrête une app qui y touche sans eux.
//!
//! Le moteur ne voit pas le clic : il croit la page, qui ne peut être qu'une page de
//! l'app (navigation gardée, `navigation.rs` ; CSP `script-src 'self'`).

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use tauri::webview::{PermissionKind, PermissionResponse};

/// Délai entre le clic sur le micro et la demande de la page.
const MICRO_WINDOW: Duration = Duration::from_secs(5);

/// Les plateformes où l'accord est donné : voir plus haut.
const MICRO_GRANTED: bool = cfg!(target_os = "macos");

/// Jusqu'à quand une demande de micro est accordée, s'il y en a une d'attendue.
static MICRO_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

/// L'agent vient de demander un enregistrement : la prochaine demande de micro passe.
pub fn allow_microphone_once() {
    *MICRO_UNTIL.lock().unwrap() = Some(Instant::now() + MICRO_WINDOW);
}

/// L'accord attendu, consommé : vrai une seule fois, et seulement à temps.
fn take_microphone(now: Instant) -> bool {
    MICRO_UNTIL.lock().unwrap().take().is_some_and(|until| now <= until)
}

/// Ce que reçoit une demande d'accès de la page. Les autres permissions
/// gardent le comportement de la WebView.
pub fn decide(kind: PermissionKind) -> PermissionResponse {
    decide_for(kind, Instant::now(), MICRO_GRANTED)
}

/// La décision, la plateforme en paramètre (`granted`) : la CI n'essaie le moteur que sous
/// Linux, où le micro n'est jamais accordé ; les essais jouent aussi le cas du Mac.
fn decide_for(kind: PermissionKind, now: Instant, granted: bool) -> PermissionResponse {
    match kind {
        PermissionKind::Microphone if granted && take_microphone(now) => PermissionResponse::Allow,
        PermissionKind::Microphone | PermissionKind::Camera | PermissionKind::DisplayCapture => {
            PermissionResponse::Deny
        }
        _ => PermissionResponse::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'accord du micro est global : les essais qui y touchent passent l'un après l'autre.
    static SERIAL: Mutex<()> = Mutex::new(());

    #[test]
    fn micro_camera_et_ecran_sont_refuses() {
        let _serial = SERIAL.lock().unwrap();
        MICRO_UNTIL.lock().unwrap().take();
        for kind in [PermissionKind::Microphone, PermissionKind::Camera, PermissionKind::DisplayCapture] {
            assert_eq!(decide(kind), PermissionResponse::Deny, "{kind}");
        }
    }

    #[test]
    fn les_autres_demandes_restent_a_la_webview() {
        for kind in [PermissionKind::Geolocation, PermissionKind::Notifications, PermissionKind::Other] {
            assert_eq!(decide(kind), PermissionResponse::Default, "{kind}");
        }
    }

    #[test]
    fn le_micro_passe_une_fois_apres_le_clic_de_l_agent() {
        let _serial = SERIAL.lock().unwrap();
        let now = Instant::now();
        allow_microphone_once();
        // L'accord n'ouvre ni la caméra ni l'écran, et ne se perd pas pour eux.
        assert_eq!(decide_for(PermissionKind::Camera, now, true), PermissionResponse::Deny);
        assert_eq!(decide_for(PermissionKind::DisplayCapture, now, true), PermissionResponse::Deny);
        assert_eq!(decide_for(PermissionKind::Microphone, now, true), PermissionResponse::Allow);
        // Une seconde demande, sans nouveau clic : refusée.
        assert_eq!(decide_for(PermissionKind::Microphone, now, true), PermissionResponse::Deny);
    }

    #[test]
    fn hors_du_mac_le_micro_reste_refuse_meme_apres_le_clic() {
        let _serial = SERIAL.lock().unwrap();
        allow_microphone_once();
        assert_eq!(decide_for(PermissionKind::Microphone, Instant::now(), false), PermissionResponse::Deny);
        MICRO_UNTIL.lock().unwrap().take();
    }

    #[test]
    fn un_accord_trop_ancien_ne_vaut_plus() {
        let _serial = SERIAL.lock().unwrap();
        allow_microphone_once();
        let later = Instant::now() + MICRO_WINDOW + Duration::from_secs(1);
        assert_eq!(decide_for(PermissionKind::Microphone, later, true), PermissionResponse::Deny);
        // Et il est consommé : même à temps, la demande suivante est refusée.
        assert_eq!(decide_for(PermissionKind::Microphone, Instant::now(), true), PermissionResponse::Deny);
    }
}
