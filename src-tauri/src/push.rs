//! Notifications push sur iPhone.
//!
//! Quelques secondes après qu'on quitte une app, iOS la met en pause : Alpaga
//! ne reçoit plus rien du serveur et ne peut plus prévenir de lui-même. Le
//! téléphone s'abonne donc auprès d'Apple (APNs), et Alpaga déclare ce jeton au
//! serveur Tchap comme « pusher ». À chaque message qui concerne la personne,
//! le serveur appelle la passerelle d'Alpaga (dossier `push-gateway`), qui
//! réveille le téléphone par Apple.
//!
//! Le serveur n'envoie à la passerelle que les identifiants du salon et du
//! message (format `event_id_only`) : ni le texte ni l'auteur ne sortent de Tchap.

use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

use anyhow::Result;
use matrix_sdk::{
    Client,
    ruma::{
        api::client::push::{PusherIds, PusherInit, PusherKind},
        push::{HttpPusherData, PushFormat},
    },
};
use tokio::sync::watch;

/// Adresse de la passerelle (Worker Cloudflare du dossier `push-gateway`).
/// Vide : pas d'abonnement.
pub const GATEWAY_URL: &str = "https://alpaga-push.alpaga.workers.dev/_matrix/push/v1/notify";

/// Identifiant de l'app pour la passerelle : il désigne le serveur d'Apple à
/// joindre, celui de production pour TestFlight et l'App Store, le bac à sable
/// pour une app installée depuis Xcode.
const APP_ID: &str = if cfg!(debug_assertions) { "fr.gouv.social.alpaga.ios.dev" } else { "fr.gouv.social.alpaga.ios" };

static TOKEN: OnceLock<watch::Sender<Option<String>>> = OnceLock::new();
static FOREGROUND: AtomicBool = AtomicBool::new(true);
static DELIVERS: AtomicBool = AtomicBool::new(false);

fn token_sender() -> &'static watch::Sender<Option<String>> {
    TOKEN.get_or_init(|| watch::channel(None).0)
}

/// Jeton APNs de l'appareil, dès qu'Apple l'a donné.
pub fn token() -> watch::Receiver<Option<String>> {
    token_sender().subscribe()
}

/// L'app passe au premier plan ou le quitte.
pub fn set_foreground(foreground: bool) {
    FOREGROUND.store(foreground, Ordering::Relaxed);
}

/// Hors du premier plan, une fois l'abonnement déclaré, c'est le push qui
/// prévient : les bannières d'Alpaga feraient doublon.
pub fn delivers_in_background() -> bool {
    DELIVERS.load(Ordering::Relaxed) && !FOREGROUND.load(Ordering::Relaxed)
}

/// Fin de session : le serveur oublie l'abonnement avec l'appareil.
pub fn session_ended() {
    DELIVERS.store(false, Ordering::Relaxed);
}

/// Déclare l'abonnement de cet appareil au serveur.
pub async fn set_pusher(client: &Client, pushkey: String, device_name: String) -> Result<()> {
    let mut data = HttpPusherData::new(GATEWAY_URL.to_owned());
    data.format = Some(PushFormat::EventIdOnly);
    let pusher = PusherInit {
        ids: PusherIds::new(pushkey, APP_ID.to_owned()),
        kind: PusherKind::Http(data),
        app_display_name: "Alpaga".to_owned(),
        device_display_name: device_name,
        profile_tag: None,
        lang: "fr".to_owned(),
    };
    client.pusher().set(pusher.into(), false).await?;
    DELIVERS.store(true, Ordering::Relaxed);
    Ok(())
}

/// Demande à Apple le jeton de l'appareil ; il arrive par [`token`].
pub fn register(app: &tauri::AppHandle) {
    ios::register(app);
}

mod ios {
    use objc2::{
        MainThreadMarker, ffi,
        runtime::{AnyClass, AnyObject, Imp, Sel},
        sel,
    };
    use objc2_foundation::{NSData, NSError};
    use objc2_ui_kit::UIApplication;

    extern "C-unwind" fn did_register(_this: &AnyObject, _cmd: Sel, _app: &AnyObject, token: &NSData) {
        let hex: String = token.to_vec().iter().map(|byte| format!("{byte:02x}")).collect();
        tracing::info!("jeton de notifications reçu d'Apple");
        super::token_sender().send_replace(Some(hex));
    }

    extern "C-unwind" fn did_fail(_this: &AnyObject, _cmd: Sel, _app: &AnyObject, error: &NSError) {
        tracing::warn!("abonnement aux notifications refusé par Apple : {}", error.localizedDescription());
    }

    /// L'AppDelegate est déclaré par tao sans les méthodes qui reçoivent le
    /// jeton : on les lui ajoute, une fois.
    unsafe fn add_methods() {
        let Some(class) = AnyClass::get(c"AppDelegate") else {
            tracing::warn!("AppDelegate introuvable : pas de notifications push");
            return;
        };
        let class = class as *const AnyClass as *mut AnyClass;
        unsafe {
            let imp: Imp =
                std::mem::transmute(did_register as extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSData));
            ffi::class_addMethod(
                class,
                sel!(application:didRegisterForRemoteNotificationsWithDeviceToken:),
                imp,
                c"v@:@@".as_ptr(),
            );
            let imp: Imp =
                std::mem::transmute(did_fail as extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSError));
            ffi::class_addMethod(
                class,
                sel!(application:didFailToRegisterForRemoteNotificationsWithError:),
                imp,
                c"v@:@@".as_ptr(),
            );
        }
    }

    pub fn register(app: &tauri::AppHandle) {
        let asked = app.run_on_main_thread(|| {
            static ADDED: std::sync::Once = std::sync::Once::new();
            ADDED.call_once(|| unsafe { add_methods() });
            if let Some(mtm) = MainThreadMarker::new() {
                UIApplication::sharedApplication(mtm).registerForRemoteNotifications();
            }
        });
        if let Err(e) = asked {
            tracing::warn!("abonnement aux notifications non demandé : {e}");
        }
    }
}
