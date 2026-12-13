//! iPhone : la fenêtre suit le thème choisi dans Alpaga, qui peut différer de
//! celui du téléphone. La barre d'état (heure, batterie), le clavier et les
//! menus du système prennent alors ses couleurs. tao ne règle pas le thème
//! sur iOS : on pose `overrideUserInterfaceStyle` sur la fenêtre UIKit.
//! Android règle sa barre d'état par son pont avec `MainActivity.kt`.

use objc2::{msg_send, runtime::AnyObject};
use tauri::{AppHandle, Manager, Theme};

/// Valeurs de `UIUserInterfaceStyle`.
const UNSPECIFIED: isize = 0;
const LIGHT: isize = 1;
const DARK: isize = 2;

/// `None` : l'apparence du téléphone.
pub fn apply(app: &AppHandle, theme: Option<Theme>) {
    let style = match theme {
        Some(Theme::Light) => LIGHT,
        Some(Theme::Dark) => DARK,
        _ => UNSPECIFIED,
    };
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    // `with_webview` passe par le fil principal, comme tout appel à UIKit.
    let applied = window.with_webview(move |webview| {
        let controller = webview.view_controller().cast::<AnyObject>();
        if controller.is_null() {
            return;
        }
        // SAFETY : le contrôleur de vue de tao vit autant que la fenêtre ;
        // `overrideUserInterfaceStyle` (iOS 13) est un NSInteger.
        unsafe {
            let view: *mut AnyObject = msg_send![controller, view];
            let window: *mut AnyObject = if view.is_null() { view } else { msg_send![view, window] };
            // Toute la fenêtre (clavier et menus compris), sinon le contrôleur seul.
            let target = if window.is_null() { controller } else { window };
            let _: () = msg_send![target, setOverrideUserInterfaceStyle: style];
            let _: () = msg_send![controller, setNeedsStatusBarAppearanceUpdate];
        }
    });
    if let Err(e) = applied {
        tracing::warn!("thème de la fenêtre non appliqué : {e}");
    }
}
