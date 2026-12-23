//! Les vues natives des onglets, sur Mac : une par onglet dont la page est chargée.
//!
//! Posée avec `wry` directement, sans la feature `unstable` de Tauri : ce n'est
//! pas une vue de Tauri. Elle n'a ni commandes, ni greffons, ni capacités, ni
//! les protocoles du chat. Tout ce qu'elle demande passe par les règles de son
//! onglet (`regles.rs`), et par elles seulement.

use std::sync::Arc;

use tauri::AppHandle;

use super::regles::{Message, Rules};

/// Un message accepté par le canal. Sur le fil principal.
pub type Accepted = Box<dyn Fn(&AppHandle, Message) + Send + Sync>;
/// Un message refusé par le canal.
pub type Refused = Box<dyn Fn() + Send + Sync>;

/// Ce qu'il faut pour poser la vue d'un onglet.
pub struct Spec {
    pub url: String,
    /// Scripts posés avant ceux de la page.
    pub script: String,
    pub rules: Arc<Rules>,
    pub accepted: Accepted,
    pub refused: Refused,
    /// Bas de la barre d'onglets, en points.
    pub top: f64,
}

#[cfg(target_os = "macos")]
mod native {
    use std::{borrow::Cow, cell::RefCell, collections::HashMap};

    use anyhow::Context;
    use objc2::msg_send;
    use tauri::{AppHandle, Manager};
    use wry::{
        NewWindowResponse, PermissionKind, PermissionResponse, Rect, WebView, WebViewBuilder, WebViewBuilderExtDarwin,
        WebViewExtMacOS,
        dpi::{LogicalPosition, LogicalSize},
    };

    use super::Spec;
    use crate::coque::{fichiers, frame, regles::Asked};

    thread_local! {
        /// Les vues des onglets, par la clé de leur intégration : elles n'existent
        /// et ne se touchent que sur le fil principal.
        static VIEWS: RefCell<HashMap<&'static str, WebView>> = RefCell::new(HashMap::new());
    }

    fn with<T>(key: &str, then: impl FnOnce(&WebView) -> T) -> Option<T> {
        VIEWS.with(|views| views.borrow().get(key).map(then))
    }

    fn macos_major() -> isize {
        objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion().majorVersion
    }

    pub fn build(app: &AppHandle, spec: Spec) -> anyhow::Result<()> {
        let key = spec.rules.integration.key;
        anyhow::ensure!(with(key, |_| ()).is_none(), "cet onglet a déjà sa page");
        let window = app.get_webview_window("main").context("fenêtre du chat introuvable")?;
        let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
        let (x, y, width, height) = frame((size.width, size.height), spec.top, true);

        let Spec { url, script, rules, accepted, refused, .. } = spec;
        let integration = rules.integration;
        let (files, channel, navigation, windows, downloads, permissions) =
            (rules.clone(), rules.clone(), rules.clone(), rules.clone(), rules.clone(), rules.clone());
        let ipc = app.clone();
        let builder = WebViewBuilder::new()
            .with_url(url)
            .with_bounds(Rect {
                position: LogicalPosition::new(x, y).into(),
                size: LogicalSize::new(width, height).into(),
            })
            .with_initialization_script(script)
            // Ses fichiers, et rien d'autre : ni `tauri://`, ni `ipc://`, ni `alpaga-media://`.
            .with_asynchronous_custom_protocol(integration.scheme.into(), move |_id, request, responder| {
                let response = fichiers::serve(&files, request.uri().path(), fichiers::nonce());
                responder.respond(response.map(Cow::Owned));
            })
            // Le seul canal vers le moteur.
            .with_ipc_handler(move |request| {
                let source = request.uri().to_string();
                match channel.message(&source, request.body()) {
                    Some(message) => accepted(&ipc, message),
                    None => refused(),
                }
            })
            .with_navigation_handler(move |url| {
                let allowed = navigation.navigation(&url);
                if !allowed {
                    tracing::warn!("coque : navigation refusée ({})", scheme_of(&url));
                }
                allowed
            })
            .with_new_window_req_handler(move |url, _features| {
                if windows.new_window(&url) {
                    return NewWindowResponse::Allow;
                }
                tracing::warn!("coque : nouvelle fenêtre refusée ({})", scheme_of(&url));
                NewWindowResponse::Deny
            })
            .with_download_started_handler(move |url, _path| {
                let allowed = downloads.download(&url);
                if !allowed {
                    tracing::warn!("coque : téléchargement refusé ({})", scheme_of(&url));
                }
                allowed
            })
            .with_permission_handler(move |kind| {
                let asked = match kind {
                    PermissionKind::Microphone => Asked::Microphone,
                    PermissionKind::Camera => Asked::Camera,
                    _ => Asked::Other,
                };
                let allowed = permissions.permission(asked)
                    && (asked != Asked::Microphone || crate::coque::microphone_open(permissions.integration));
                tracing::info!(
                    "coque : {kind:?} {} à l'onglet «\u{a0}{key}\u{a0}»",
                    if allowed { "accordé" } else { "refusé" }
                );
                if allowed { PermissionResponse::Allow } else { PermissionResponse::Deny }
            })
            .with_devtools(false)
            .with_clipboard(false)
            .with_back_forward_navigation_gestures(false)
            .with_hotkeys_zoom(false)
            .with_focused(true);
        // Ses données à part de celles du chat, si elle a un profil ; sinon, et
        // avant macOS 14, rien n'est gardé.
        let builder = match integration.profile {
            Some(profile) if macos_major() >= 14 => builder.with_data_store_identifier(profile),
            _ => builder.with_incognito(true),
        };
        // La fenêtre de Tauri annonce sa vue de contenu du moment (tao la relit à
        // chaque demande) : celle où wry a posé le chat. La vue de l'onglet s'y
        // ajoute, par-dessus.
        let view = builder.build_as_child(&window).context("vue de l'onglet impossible à poser")?;
        VIEWS.with(|views| views.borrow_mut().insert(key, view));
        tracing::info!(
            "coque : vue de l'onglet «\u{a0}{key}\u{a0}» créée à x={x:.0} y={y:.0}, {width:.0}×{height:.0} points (macOS {})",
            macos_major(),
        );
        Ok(())
    }

    /// Le schéma d'une adresse refusée : assez pour le journal, sans l'adresse.
    fn scheme_of(url: &str) -> &str {
        url.split(':').next().filter(|scheme| scheme.len() <= 24).unwrap_or("?")
    }

    pub fn eval(key: &str, script: &str) {
        if let Some(Err(error)) = with(key, |view| view.evaluate_script(script)) {
            tracing::warn!("coque : script non exécuté dans la page de l'onglet : {error}");
        }
    }

    pub fn place(key: &str, x: f64, y: f64, width: f64, height: f64) -> bool {
        with(key, |view| {
            view.set_bounds(Rect {
                position: LogicalPosition::new(x, y).into(),
                size: LogicalSize::new(width, height).into(),
            })
            .is_ok()
        })
        .unwrap_or(false)
    }

    pub fn focus(key: &str) -> bool {
        with(key, |view| view.focus().is_ok()).unwrap_or(false)
    }

    /// Montre ou cache la vue aux lecteurs d'écran (`accessibilityHidden` de
    /// NSView), sans la masquer à l'écran. Rend ce que la vue en dit ensuite :
    /// vrai si elle est cachée. Rien si la vue n'existe pas.
    pub fn set_accessible(key: &str, accessible: bool) -> Option<bool> {
        with(key, |view| {
            let native = view.webview();
            // SAFETY : sur le fil principal ; `setAccessibilityHidden:` et
            // `isAccessibilityHidden` sont des méthodes de NSView (NSAccessibility).
            unsafe {
                let _: () = msg_send![&*native, setAccessibilityHidden: !accessible];
                let hidden: bool = msg_send![&*native, isAccessibilityHidden];
                hidden
            }
        })
    }

    /// Coupe le micro de la vue, au niveau de WebKit : la capture s'arrête, quoi
    /// que fasse la page.
    pub fn mute(key: &str) {
        with(key, |view| {
            let native = view.webview();
            // SAFETY : sur le fil principal ; `setMicrophoneCaptureState:completionHandler:`
            // est une méthode de WKWebView depuis macOS 12. L'état 0 est
            // `WKMediaCaptureStateNone`, et le bloc de fin peut être nul.
            unsafe {
                let nothing: *const block2::Block<dyn Fn()> = std::ptr::null();
                let _: () = msg_send![&*native, setMicrophoneCaptureState: 0isize, completionHandler: nothing];
            }
        });
    }

    pub fn destroy(key: &str) {
        VIEWS.with(|views| views.borrow_mut().remove(key));
    }

    pub fn destroy_all() {
        VIEWS.with(|views| views.borrow_mut().clear());
    }
}

/// Hors du Mac, il n'y a pas encore de vue d'onglet : la coque compile, avec des
/// fonctions vides, et n'ouvre aucune page.
#[cfg(not(target_os = "macos"))]
mod native {
    use tauri::AppHandle;

    pub fn build(_app: &AppHandle, _spec: super::Spec) -> anyhow::Result<()> {
        anyhow::bail!("les onglets n'existent pour l'instant que sur Mac")
    }
    pub fn eval(_key: &str, _script: &str) {}
    pub fn place(_key: &str, _x: f64, _y: f64, _width: f64, _height: f64) -> bool {
        false
    }
    pub fn focus(_key: &str) -> bool {
        false
    }
    pub fn set_accessible(_key: &str, _accessible: bool) -> Option<bool> {
        None
    }
    pub fn mute(_key: &str) {}
    pub fn destroy(_key: &str) {}
    pub fn destroy_all() {}
}

pub use native::{build, destroy, destroy_all, eval, focus, mute, place, set_accessible};

/// Une vue d'onglet peut-elle exister sur cette plateforme ?
pub const AVAILABLE: bool = cfg!(target_os = "macos");
