//! Ce qu'une page ne peut pas demander au système sur Mac, fermé dans WebKit lui-même.
//!
//! - **L'écran, toujours.** `wry` ne transmet à l'app que les demandes du micro et de la
//!   caméra. Pour l'écran, personne ne répond, et WebKit ouvre alors son propre sélecteur.
//! - **Le micro et la caméra**, si la page n'a droit ni à l'un ni à l'autre : tout
//!   `navigator.mediaDevices` disparaît. Un script posé dans la page (`micro.js`) laissait un
//!   détour par un cadre ; ces réglages valent aussi pour les cadres.
//! - **La dictée, toujours** (`webkitSpeechRecognition`) : elle écoute le micro sans passer par
//!   `mediaDevices`.
//! - **WebRTC** (`RTCPeerConnection`), si la page n'a aucun réseau : la politique servie avec elle
//!   ferme le reste (`connect-src`), mais pas cela.
//!
//! Ce sont des réglages privés de WebKit : rien ne promet qu'ils existent dans toute version de
//! macOS. Leur présence est donc vérifiée, puis leur valeur relue. S'il en manque un, ou s'il ne
//! prend pas, la page ne se charge pas. Une exception : la dictée, dont le réglage n'est annoncé
//! que depuis macOS 12. S'il manque, la page s'ouvre, et le journal le dit : l'app n'a pas de texte
//! d'explication pour la dictée (`NSSpeechRecognitionUsageDescription`, dans `Info.plist`), et
//! WebKit la refuse alors sans poser de question. **Le jour où l'app en déclare un, cette exception
//! doit tomber.**
//!
//! `examples/captures_onglet.rs` les éprouve dans une vraie vue.

use anyhow::ensure;
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, MessageReceiver, Sel},
    sel,
};
use wry::{WebView, WebViewExtMacOS};

/// Ferme ce que la page de cette vue ne doit pas demander. À faire avant tout chargement :
/// aucun de ses scripts ne passe alors avant. `devices` : elle a droit au micro ou à la caméra.
/// `network` : elle peut joindre un serveur. Sur le fil principal.
pub fn close_doors(view: &WebView, devices: bool, network: bool) -> anyhow::Result<()> {
    // Relus de la vue à chaque fois : la configuration qu'elle rend est une copie, ses réglages non.
    let preferences = || {
        let native = view.webview();
        // SAFETY : `configuration` est une propriété de WKWebView, `preferences` de
        // WKWebViewConfiguration ; aucune des deux n'est jamais nulle.
        unsafe {
            let configuration: Retained<AnyObject> = msg_send![&*native, configuration];
            msg_send![&*configuration, preferences]
        }
    };
    if !close(preferences, devices, network)? {
        tracing::warn!("coque : WebKit n'a pas de réglage pour la dictée ; il la refuse faute de texte d'explication");
    }
    Ok(())
}

/// Rend `false` si la dictée n'a pas de réglage : le seul qui puisse manquer.
fn close(preferences: impl Fn() -> Retained<AnyObject> + Copy, devices: bool, network: bool) -> anyhow::Result<bool> {
    let screen = turn_off(preferences, "écran", sel!(_setScreenCaptureEnabled:), sel!(_screenCaptureEnabled))?;
    ensure!(screen, "réglage absent (écran)");
    if !devices {
        let media =
            turn_off(preferences, "micro et caméra", sel!(_setMediaDevicesEnabled:), sel!(_mediaDevicesEnabled))?;
        ensure!(media, "réglage absent (micro et caméra)");
    }
    if !network {
        let peers = turn_off(preferences, "WebRTC", sel!(_setPeerConnectionEnabled:), sel!(_peerConnectionEnabled))?;
        ensure!(peers, "réglage absent (WebRTC)");
    }
    turn_off(preferences, "dictée", sel!(_setSpeechRecognitionEnabled:), sel!(_speechRecognitionEnabled))
}

/// Coupe un réglage, et ne croit que ce qu'il en relit. Rend `false` s'il n'existe pas.
fn turn_off(preferences: impl Fn() -> Retained<AnyObject>, name: &str, set: Sel, get: Sel) -> anyhow::Result<bool> {
    let object = preferences();
    if !object.class().responds_to(set) || !object.class().responds_to(get) {
        return Ok(false);
    }
    // SAFETY : l'objet répond à ces deux méthodes, un accès en écriture et un en lecture d'un BOOL.
    let on: Bool = unsafe {
        let _: () = object.send_message(set, (Bool::NO,));
        preferences().send_message(get, ())
    };
    ensure!(on.is_false(), "réglage sans effet ({name})");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use objc2::{ClassType, define_class, runtime::NSObject};

    use super::*;

    define_class!(
        // SAFETY : NSObject n'attend rien de ses sous-classes.
        #[unsafe(super(NSObject))]
        #[name = "AlpagaReglagesSansDictee"]
        /// Un WebKit qui sait tout couper, mais n'a rien pour la dictée.
        struct Old;

        impl Old {
            #[unsafe(method(_setScreenCaptureEnabled:))]
            fn set_screen(&self, _on: bool) {}
            #[unsafe(method(_screenCaptureEnabled))]
            fn screen(&self) -> bool {
                false
            }
            #[unsafe(method(_setMediaDevicesEnabled:))]
            fn set_media(&self, _on: bool) {}
            #[unsafe(method(_mediaDevicesEnabled))]
            fn media(&self) -> bool {
                false
            }
            #[unsafe(method(_setPeerConnectionEnabled:))]
            fn set_peers(&self, _on: bool) {}
            #[unsafe(method(_peerConnectionEnabled))]
            fn peers(&self) -> bool {
                false
            }
        }
    );

    define_class!(
        // SAFETY : comme ci-dessus.
        #[unsafe(super(Old))]
        #[name = "AlpagaReglageEcranSourd"]
        /// Le nom est resté, sans plus rien faire.
        struct DeafScreen;

        impl DeafScreen {
            #[unsafe(method(_screenCaptureEnabled))]
            fn screen(&self) -> bool {
                true
            }
        }
    );

    define_class!(
        // SAFETY : comme ci-dessus.
        #[unsafe(super(Old))]
        #[name = "AlpagaReglageMicroSourd"]
        struct DeafMedia;

        impl DeafMedia {
            #[unsafe(method(_mediaDevicesEnabled))]
            fn media(&self) -> bool {
                true
            }
        }
    );

    define_class!(
        // SAFETY : comme ci-dessus.
        #[unsafe(super(Old))]
        #[name = "AlpagaReglageWebrtcSourd"]
        struct DeafPeers;

        impl DeafPeers {
            #[unsafe(method(_peerConnectionEnabled))]
            fn peers(&self) -> bool {
                true
            }
        }
    );

    define_class!(
        // SAFETY : comme ci-dessus.
        #[unsafe(super(Old))]
        #[name = "AlpagaReglageDicteeSourd"]
        struct DeafSpeech;

        impl DeafSpeech {
            #[unsafe(method(_setSpeechRecognitionEnabled:))]
            fn set_speech(&self, _on: bool) {}
            #[unsafe(method(_speechRecognitionEnabled))]
            fn speech(&self) -> bool {
                true
            }
        }
    );

    fn closed<T: ClassType>(devices: bool, network: bool) -> Result<bool, String> {
        // SAFETY : `new` rend un objet neuf.
        close(|| unsafe { msg_send![T::class(), new] }, devices, network).map_err(|error| error.to_string())
    }

    /// Sans le réglage, ou s'il ne prend pas, la page ne s'ouvre pas.
    #[test]
    fn un_reglage_absent_ou_sans_effet_est_un_refus() {
        assert_eq!(closed::<NSObject>(false, true), Err("réglage absent (écran)".into()));
        assert_eq!(closed::<DeafScreen>(true, true), Err("réglage sans effet (écran)".into()));
        assert_eq!(closed::<DeafMedia>(false, true), Err("réglage sans effet (micro et caméra)".into()));
        assert_eq!(closed::<DeafMedia>(true, true), Ok(false), "une page qui a le micro ne coupe pas ce réglage");
        assert_eq!(closed::<DeafPeers>(true, false), Err("réglage sans effet (WebRTC)".into()));
        assert_eq!(closed::<DeafPeers>(true, true), Ok(false), "une page qui a un réseau garde WebRTC");
    }

    /// Le réglage de la dictée peut manquer, pas mentir. Il vaut avec ou sans micro.
    #[test]
    fn la_dictee_peut_manquer_mais_pas_rester() {
        for devices in [true, false] {
            assert_eq!(closed::<Old>(devices, false), Ok(false));
            assert_eq!(closed::<DeafSpeech>(devices, false), Err("réglage sans effet (dictée)".into()));
        }
    }

    /// Tant que WebKit la refuse faute de ce texte, le réglage peut manquer. Plus après.
    #[test]
    fn l_app_mac_ne_declare_pas_la_dictee() {
        assert!(!include_str!("../../../Info.plist").contains("NSSpeechRecognitionUsageDescription"));
    }
}
