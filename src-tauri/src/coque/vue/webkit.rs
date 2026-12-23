//! Ce qu'une page ne peut pas demander au système sur Mac, fermé dans WebKit lui-même.
//!
//! - **L'écran, toujours.** `wry` ne transmet à l'app que les demandes du micro et de la
//!   caméra. Pour l'écran, personne ne répond, et WebKit ouvre alors son propre sélecteur.
//! - **Le micro et la caméra**, si la page n'a droit ni à l'un ni à l'autre : tout
//!   `navigator.mediaDevices` disparaît. Un script posé dans la page (`micro.js`) laissait un
//!   détour par un cadre ; ces réglages valent aussi pour les cadres.
//!
//! Ce sont des réglages privés de WebKit : rien ne promet qu'ils existent dans toute version de
//! macOS. Leur présence est donc vérifiée, puis leur valeur relue. S'il en manque un, la page ne
//! se charge pas. `examples/captures_onglet.rs` les éprouve dans une vraie vue.

use anyhow::ensure;
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, MessageReceiver, Sel},
    sel,
};
use wry::{WebView, WebViewExtMacOS};

/// Ferme ce que la page de cette vue ne doit pas demander. À faire avant tout chargement :
/// aucun de ses scripts ne passe alors avant. `devices` : elle a droit au micro ou à la caméra. Sur le
/// fil principal.
pub fn close_captures(view: &WebView, devices: bool) -> anyhow::Result<()> {
    // Relus de la vue à chaque fois : la configuration qu'elle rend est une copie, ses réglages non.
    let preferences = || -> Retained<AnyObject> {
        let native = view.webview();
        // SAFETY : `configuration` est une propriété de WKWebView, `preferences` de
        // WKWebViewConfiguration ; aucune des deux n'est jamais nulle.
        unsafe {
            let configuration: Retained<AnyObject> = msg_send![&*native, configuration];
            msg_send![&*configuration, preferences]
        }
    };
    turn_off(preferences, "écran", sel!(_setScreenCaptureEnabled:), sel!(_screenCaptureEnabled))?;
    if !devices {
        turn_off(preferences, "micro et caméra", sel!(_setMediaDevicesEnabled:), sel!(_mediaDevicesEnabled))?;
    }
    Ok(())
}

/// Coupe un réglage, et ne croit que ce qu'il en relit.
fn turn_off(preferences: impl Fn() -> Retained<AnyObject>, name: &str, set: Sel, get: Sel) -> anyhow::Result<()> {
    let object = preferences();
    ensure!(object.class().responds_to(set) && object.class().responds_to(get), "réglage absent ({name})");
    // SAFETY : l'objet répond à ces deux méthodes, un accès en écriture et un en lecture d'un BOOL.
    let on: Bool = unsafe {
        let _: () = object.send_message(set, (Bool::NO,));
        preferences().send_message(get, ())
    };
    ensure!(on.is_false(), "réglage sans effet ({name})");
    Ok(())
}

#[cfg(test)]
mod tests {
    use objc2::{ClassType, define_class, runtime::NSObject};

    use super::*;

    define_class!(
        // SAFETY : NSObject n'attend rien de ses sous-classes.
        #[unsafe(super(NSObject))]
        #[name = "AlpagaReglageSourd"]
        /// Un WebKit qui aurait gardé les noms, sans plus rien en faire.
        struct Deaf;

        impl Deaf {
            #[unsafe(method(_setScreenCaptureEnabled:))]
            fn set(&self, _on: bool) {}
            #[unsafe(method(_screenCaptureEnabled))]
            fn get(&self) -> bool {
                true
            }
        }
    );

    fn screen(object: impl Fn() -> Retained<AnyObject>) -> String {
        turn_off(object, "écran", sel!(_setScreenCaptureEnabled:), sel!(_screenCaptureEnabled)).unwrap_err().to_string()
    }

    /// Sans le réglage, ou s'il ne prend pas, la page ne s'ouvre pas.
    #[test]
    fn un_reglage_absent_ou_sans_effet_est_un_refus() {
        // SAFETY : `new` rend un objet neuf.
        assert_eq!(screen(|| unsafe { msg_send![NSObject::class(), new] }), "réglage absent (écran)");
        assert_eq!(screen(|| unsafe { msg_send![Deaf::class(), new] }), "réglage sans effet (écran)");
    }
}
