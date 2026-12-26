//! Ni micro, ni caméra, ni partage d'écran pour une page de la fenêtre (#875),
//! sauf le micro, pendant un message vocal demandé par l'agent (#964).
//!
//! Sans gestionnaire, la WebView du Mac accordait le micro et la caméra à toute
//! page qui les demandait (`getUserMedia`), sans rien montrer. Par défaut, la
//! demande est refusée sur toutes les plateformes, et la page reçoit une erreur
//! `NotAllowedError`.
//!
//! Message vocal (#964) : un clic sur le bouton du micro appelle d'abord la
//! commande `allow_microphone_once`, puis `getUserMedia`. La décision accorde
//! alors une seule demande de micro, dans les `MICRO_WINDOW` qui suivent : une
//! demande plus tardive, une seconde demande, la caméra et le partage d'écran
//! restent refusés. L'enregistrement fini, envoyé ou jeté, la page appelle
//! `microphone_done`.
//!
//! WebKit peut garder un accord donné pour toute la page, sans redemander : la
//! fenêtre d'Alpaga ne recharge jamais la sienne. Le moteur reprend donc la main :
//! hors d'un enregistrement (`Micro::recording`), toute capture du micro par la
//! WebView est arrêtée (`setMicrophoneCaptureState`, macOS 12 et plus), aussitôt
//! à `microphone_done`, puis par un relevé toutes les `WATCH_EVERY`. Un
//! enregistrement sans `microphone_done` s'achève de lui-même après `RECORDING_MAX`.
//!
//! Sur Mac seulement, et à partir de macOS 12 (`granted`) :
//! - sur macOS 11, le moteur ne saurait pas arrêter une capture : rien n'est accordé ;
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
/// Au-delà, un enregistrement est fini, même sans `microphone_done` : la page
/// s'arrête à 5 minutes (`VOICE_MAX_MS`), avec une marge.
const RECORDING_MAX: Duration = Duration::from_secs(5 * 60 + 15);

/// L'accord du micro : la demande attendue, et l'enregistrement en cours.
struct Micro {
    /// Jusqu'à quand une demande de micro est accordée, s'il y en a une d'attendue.
    grant_until: Option<Instant>,
    /// Jusqu'à quand l'enregistrement en cours peut durer, s'il y en a un.
    recording_until: Option<Instant>,
}

impl Micro {
    const fn new() -> Self {
        Self { grant_until: None, recording_until: None }
    }

    /// Le clic de l'agent : une demande attendue, et un enregistrement qui commence.
    fn allow(&mut self, now: Instant) {
        self.grant_until = Some(now + MICRO_WINDOW);
        self.recording_until = Some(now + RECORDING_MAX);
    }

    /// L'enregistrement est fini (envoyé, jeté, refusé) : plus rien d'accordé.
    fn done(&mut self) {
        self.grant_until = None;
        self.recording_until = None;
    }

    /// L'accord attendu, consommé : vrai une seule fois, et seulement à temps.
    fn take(&mut self, now: Instant) -> bool {
        self.grant_until.take().is_some_and(|until| now <= until)
    }

    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    fn recording(&self, now: Instant) -> bool {
        self.recording_until.is_some_and(|until| now <= until)
    }

    /// Une capture du micro en cours hors d'un enregistrement : le moteur l'arrête.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    fn must_stop(&self, capturing: bool, now: Instant) -> bool {
        capturing && !self.recording(now)
    }
}

static MICRO: Mutex<Micro> = Mutex::new(Micro::new());

/// L'agent vient de demander un enregistrement : la prochaine demande de micro passe.
pub fn allow_microphone_once() {
    MICRO.lock().unwrap().allow(Instant::now());
}

/// L'enregistrement est fini : le micro est refusé, et une capture restée ouverte s'arrête.
pub fn microphone_done() {
    MICRO.lock().unwrap().done();
}

/// Un message vocal s'enregistre-t-il ? Un onglet n'ouvre pas le micro pendant ce temps.
#[cfg_attr(not(feature = "voix"), allow(dead_code))]
pub fn is_recording() -> bool {
    MICRO.lock().unwrap().recording(Instant::now())
}

/// Ce que reçoit une demande d'accès de la page. Les autres permissions
/// gardent le comportement de la WebView.
pub fn decide(kind: PermissionKind) -> PermissionResponse {
    decide_for(kind, Instant::now(), granted())
}

/// Le micro peut-il être accordé ici : sur Mac, si le moteur sait arrêter une capture.
fn granted() -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::can_stop_capture()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// La décision, la plateforme en paramètre (`granted`) : la CI n'essaie le moteur que sous
/// Linux, où le micro n'est jamais accordé ; les essais jouent aussi le cas du Mac.
fn decide_for(kind: PermissionKind, now: Instant, granted: bool) -> PermissionResponse {
    match kind {
        PermissionKind::Microphone if granted && MICRO.lock().unwrap().take(now) => PermissionResponse::Allow,
        PermissionKind::Microphone | PermissionKind::Camera | PermissionKind::DisplayCapture => {
            PermissionResponse::Deny
        }
        _ => PermissionResponse::Default,
    }
}

#[cfg(target_os = "macos")]
pub use mac::{release, watch};

/// Mac : l'état de capture du micro de la WKWebView, relevé et arrêté par le moteur.
#[cfg(target_os = "macos")]
mod mac {
    use std::{
        sync::{
            OnceLock,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };

    use block2::Block;
    use objc2::{class, msg_send, runtime::AnyObject, sel};
    use tauri::{AppHandle, Manager};

    use super::MICRO;

    /// `WKMediaCaptureStateNone` : pas de capture.
    const CAPTURE_NONE: isize = 0;
    /// Relevé de l'état de capture, hors d'un enregistrement.
    const WATCH_EVERY: Duration = Duration::from_millis(500);

    /// `microphoneCaptureState` et son contraire existent à partir de macOS 12.
    pub fn can_stop_capture() -> bool {
        static CAN: OnceLock<bool> = OnceLock::new();
        *CAN.get_or_init(|| {
            // SAFETY : message de classe à WKWebView, chargée avec la WebView.
            unsafe { msg_send![class!(WKWebView), instancesRespondToSelector: sel!(microphoneCaptureState)] }
        })
    }

    /// Relève la capture du micro de la fenêtre, et l'arrête hors d'un enregistrement ;
    /// `force` : l'arrête sans la relever, à la fin d'un enregistrement.
    fn check(app: &AppHandle, force: bool) {
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        // `with_webview` passe par le fil principal, comme tout appel à WebKit.
        let _ = window.with_webview(move |webview| {
            let wk = webview.inner().cast::<AnyObject>();
            if wk.is_null() || !can_stop_capture() {
                return;
            }
            // SAFETY : la WKWebView de wry vit autant que la fenêtre ; `microphoneCaptureState`
            // est un `WKMediaCaptureState` (NSInteger), présent d'après `can_stop_capture`.
            unsafe {
                let state: isize = msg_send![wk, microphoneCaptureState];
                let stray = MICRO.lock().unwrap().must_stop(state != CAPTURE_NONE, Instant::now());
                if stray && !force {
                    tracing::warn!("capture du micro hors d'un message vocal : arrêtée par le moteur");
                }
                if stray || force {
                    let done: Option<&Block<dyn Fn()>> = None;
                    let _: () = msg_send![wk, setMicrophoneCaptureState: CAPTURE_NONE, completionHandler: done];
                }
            }
        });
    }

    /// Fin d'un enregistrement : la capture est arrêtée, qu'elle paraisse ouverte ou non.
    pub fn release(app: &AppHandle) {
        check(app, true);
    }

    /// Relève aussitôt ; au premier appel, lance aussi le relevé régulier.
    pub fn watch(app: &AppHandle) {
        static STARTED: AtomicBool = AtomicBool::new(false);
        check(app, false);
        if STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(WATCH_EVERY).await;
                check(&app, false);
            }
        });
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
        microphone_done();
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
        microphone_done();
    }

    /// Un onglet n'écoute pas pendant un message vocal, et le peut dès qu'il est fini.
    #[test]
    fn un_enregistrement_se_sait_jusqu_a_sa_fin() {
        let _serial = SERIAL.lock().unwrap();
        microphone_done();
        assert!(!is_recording());
        allow_microphone_once();
        assert!(is_recording());
        microphone_done();
        assert!(!is_recording());
    }

    #[test]
    fn hors_du_mac_le_micro_reste_refuse_meme_apres_le_clic() {
        let _serial = SERIAL.lock().unwrap();
        allow_microphone_once();
        assert_eq!(decide_for(PermissionKind::Microphone, Instant::now(), false), PermissionResponse::Deny);
        microphone_done();
    }

    #[test]
    fn un_accord_trop_ancien_ne_vaut_plus() {
        let _serial = SERIAL.lock().unwrap();
        allow_microphone_once();
        let later = Instant::now() + MICRO_WINDOW + Duration::from_secs(1);
        assert_eq!(decide_for(PermissionKind::Microphone, later, true), PermissionResponse::Deny);
        // Et il est consommé : même à temps, la demande suivante est refusée.
        assert_eq!(decide_for(PermissionKind::Microphone, Instant::now(), true), PermissionResponse::Deny);
        microphone_done();
    }

    #[test]
    fn la_fin_de_l_enregistrement_retire_l_accord_non_utilise() {
        let _serial = SERIAL.lock().unwrap();
        allow_microphone_once();
        microphone_done();
        assert_eq!(decide_for(PermissionKind::Microphone, Instant::now(), true), PermissionResponse::Deny);
    }

    /// Ce que décide le relevé du Mac, sans WebKit : une capture n'est permise que
    /// pendant un enregistrement, même si WebKit a gardé l'accord.
    #[test]
    fn une_capture_hors_d_un_enregistrement_est_arretee() {
        let now = Instant::now();
        let mut micro = Micro::new();
        // Avant tout message vocal : une capture est arrêtée, l'absence de capture laissée.
        assert!(micro.must_stop(true, now));
        assert!(!micro.must_stop(false, now));
        // Pendant l'enregistrement, après l'accord consommé : la capture continue.
        micro.allow(now);
        assert!(micro.take(now));
        assert!(!micro.must_stop(true, now + Duration::from_secs(60)));
        // Fini, envoyé ou jeté : une capture rouverte sans clic est arrêtée aussitôt.
        micro.done();
        assert!(micro.must_stop(true, now + Duration::from_secs(61)));
        // Sans `microphone_done` (page arrêtée en route) : l'enregistrement s'achève seul.
        micro.allow(now);
        assert!(!micro.must_stop(true, now + RECORDING_MAX));
        assert!(micro.must_stop(true, now + RECORDING_MAX + Duration::from_secs(1)));
    }
}
