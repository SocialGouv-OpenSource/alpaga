//! Les vues natives des onglets, sur Mac et sous Windows : une par onglet dont
//! la page est chargée.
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
/// La page a fini d'elle-même : son moteur s'est arrêté, ou elle s'est fermée
/// (`window.close()`). Ce dernier cas n'est dit que par WebView2 : sur Mac, wry
/// n'en rend pas compte, et l'onglet reste.
pub type Gone = Box<dyn Fn(&AppHandle, &'static str) + Send + Sync>;

/// Ce qu'il faut pour poser la vue d'un onglet.
pub struct Spec {
    pub url: String,
    /// Scripts posés avant ceux de la page.
    pub script: String,
    pub rules: Arc<Rules>,
    pub accepted: Accepted,
    pub refused: Refused,
    pub gone: Gone,
    /// Bas de la barre d'onglets, en points.
    pub top: f64,
}

/// Ce que toute vue d'onglet refuse ou accorde, le même sur chaque système : ses
/// fichiers, son canal, sa navigation, ses fenêtres et ses téléchargements.
#[cfg(any(target_os = "macos", windows))]
mod commun {
    use std::{borrow::Cow, sync::Arc};

    use tauri::AppHandle;
    use wry::{
        NewWindowResponse, PageLoadEvent, Rect, WebViewBuilder,
        dpi::{LogicalPosition, LogicalSize},
    };

    use super::Spec;
    use crate::coque::{
        fichiers, page_ready,
        regles::{Asked, Rules},
    };

    /// Une place dans la fenêtre, en points : `(x, y, largeur, hauteur)`.
    pub fn rect((x, y, width, height): (f64, f64, f64, f64)) -> Rect {
        Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(width, height).into() }
    }

    /// Au prochain tour de la boucle, sur le fil principal, hors de tout rappel.
    pub fn later(app: &AppHandle, then: impl FnOnce(&AppHandle) + Send + 'static) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || then(&handle));
        });
    }

    /// La page peut-elle avoir ceci à l'instant ? La réponse va au journal.
    pub fn permission(rules: &Rules, asked: Asked, name: &str) -> bool {
        let integration = rules.integration;
        let allowed =
            rules.permission(asked) && (asked != Asked::Microphone || crate::coque::microphone_open(integration));
        tracing::info!(
            "coque : {name} {} à l'onglet «\u{a0}{}\u{a0}»",
            if allowed { "accordé" } else { "refusé" },
            integration.key
        );
        allowed
    }

    pub fn guard<'a>(
        builder: WebViewBuilder<'a>,
        app: &AppHandle,
        place: (f64, f64, f64, f64),
        spec: Spec,
    ) -> WebViewBuilder<'a> {
        let Spec { script, rules, accepted, refused, .. } = spec;
        let (files, channel, navigation, windows, downloads): (Arc<Rules>, _, _, _, _) =
            (rules.clone(), rules.clone(), rules.clone(), rules.clone(), rules.clone());
        let (ipc, loaded, key) = (app.clone(), app.clone(), rules.integration.key);
        builder
            .with_bounds(rect(place))
            .with_initialization_script(script)
            // Ses fichiers, et rien d'autre : ni `tauri://`, ni `ipc://`, ni `alpaga-media://`.
            .with_asynchronous_custom_protocol(rules.integration.scheme.into(), move |_id, request, responder| {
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
            // Une page neuve ne sait rien de ce que la coque a dit à la précédente.
            .with_on_page_load_handler(move |event, _| {
                if matches!(event, PageLoadEvent::Finished) {
                    later(&loaded, move |app| page_ready(app, key));
                }
            })
            .with_devtools(false)
            .with_clipboard(false)
            .with_back_forward_navigation_gestures(false)
            // La taille du texte est celle du chat (`coque::zoomed`), jamais une autre.
            .with_hotkeys_zoom(false)
    }

    /// Le schéma d'une adresse refusée : assez pour le journal, sans l'adresse.
    pub fn scheme_of(url: &str) -> &str {
        url.split(':').next().filter(|scheme| scheme.len() <= 24).unwrap_or("?")
    }
}

#[cfg(target_os = "macos")]
mod webkit;

#[cfg(target_os = "macos")]
mod native {
    use std::{cell::RefCell, collections::HashMap};

    use anyhow::Context;
    use objc2::{msg_send, runtime::AnyClass, sel};
    use tauri::{AppHandle, Manager};
    use wry::{PermissionKind, PermissionResponse, WebView, WebViewBuilder, WebViewBuilderExtDarwin, WebViewExtMacOS};

    use super::{
        Spec,
        commun::{guard, later, permission, rect},
        webkit,
    };
    use crate::coque::{chat_zoom, frame, regles::Asked};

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

    /// À partir de macOS 12, WebKit demande son accord à l'app avant de donner le
    /// micro ou la caméra. Avant, la déclaration d'un onglet ne pourrait rien refuser.
    pub fn asks_before_capture() -> bool {
        macos_major() >= 12
    }

    pub fn build(app: &AppHandle, mut spec: Spec) -> anyhow::Result<()> {
        let gone = std::sync::Arc::new(std::mem::replace(&mut spec.gone, Box::new(|_, _| {})));
        let handle = app.clone();
        let (key, profile) = (spec.rules.integration.key, spec.rules.integration.profile);
        anyhow::ensure!(with(key, |_| ()).is_none(), "cet onglet a déjà sa page");
        let window = app.get_webview_window("main").context("fenêtre du chat introuvable")?;
        let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
        let (x, y, width, height) = frame((size.width, size.height), spec.top, true);

        let (url, rules) = (spec.url.clone(), spec.rules.clone());
        // Une page qui n'a que le micro ne doit pas faire poser la question de la caméra, ni
        // l'inverse (`micro.js`) : le système la pose avant que notre filtre soit consulté.
        let builder = match rules.capture_script() {
            Some(script) => WebViewBuilder::new().with_initialization_script_for_main_only(script, false),
            None => WebViewBuilder::new(),
        };
        let (devices, network) = (rules.media_devices(), rules.has_network());
        // Sans adresse : la page ne se charge qu'une fois ces portes fermées.
        let builder = guard(builder, app, (x, y, width, height), spec)
            .with_permission_handler(move |kind| {
                let asked = match kind {
                    PermissionKind::Microphone => Asked::Microphone,
                    PermissionKind::Camera => Asked::Camera,
                    _ => Asked::Other,
                };
                match permission(&rules, asked, &format!("{kind:?}")) {
                    true => PermissionResponse::Allow,
                    false => PermissionResponse::Deny,
                }
            })
            // WebKit laisserait la page blanche, et l'onglet « ouvert ».
            .with_on_web_content_process_terminate_handler(move || {
                let tell = gone.clone();
                later(&handle, move |app| tell(app, "le moteur de la page s'est arrêté"));
            })
            .with_focused(true);
        // Ses données à part de celles du chat, si elle a un profil ; sinon, et
        // avant macOS 14, rien n'est gardé.
        let builder = match profile {
            Some(profile) if macos_major() >= 14 => builder.with_data_store_identifier(profile),
            _ => builder.with_incognito(true),
        };
        // La fenêtre de Tauri annonce sa vue de contenu du moment (tao la relit à
        // chaque demande) : celle où wry a posé le chat. La vue de l'onglet s'y
        // ajoute, par-dessus.
        let view = builder.build_as_child(&window).context("vue de l'onglet impossible à poser")?;
        if let Err(error) = webkit::close_doors(&view, devices, network) {
            tracing::error!("coque : un refus n'a pas pu être posé dans WebKit (macOS {}) : {error:#}", macos_major());
            anyhow::bail!(
                "sur cette version de macOS, Alpaga ne peut pas lui fermer l'écran, le micro, la caméra ou le réseau"
            );
        }
        if view.zoom(chat_zoom()).is_err() {
            tracing::warn!("coque : taille du texte non réglée dans l'onglet «\u{a0}{key}\u{a0}»");
        }
        view.load_url(&url).context("page de l'onglet non chargée")?;
        VIEWS.with(|views| views.borrow_mut().insert(key, view));
        tracing::info!(
            "coque : vue de l'onglet «\u{a0}{key}\u{a0}» créée à x={x:.0} y={y:.0}, {width:.0}×{height:.0} points (macOS {})",
            macos_major(),
        );
        Ok(())
    }

    pub fn eval(key: &str, script: &str) {
        if let Some(Err(error)) = with(key, |view| view.evaluate_script(script)) {
            tracing::warn!("coque : script non exécuté dans la page de l'onglet : {error}");
        }
    }

    pub fn place(key: &str, x: f64, y: f64, width: f64, height: f64) -> bool {
        with(key, |view| view.set_bounds(rect((x, y, width, height))).is_ok()).unwrap_or(false)
    }

    pub fn zoom(key: &str, zoom: f64) -> bool {
        with(key, |view| view.zoom(zoom).is_ok()).unwrap_or(false)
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

    /// WebKit a-t-il de quoi couper le micro d'une page, et dire s'il est coupé ? Depuis
    /// macOS 12.
    pub fn can_mute() -> bool {
        AnyClass::get(c"WKWebView").is_some_and(|class| {
            class.responds_to(sel!(setMicrophoneCaptureState:completionHandler:))
                && class.responds_to(sel!(microphoneCaptureState))
        })
    }

    /// Coupe le micro de la vue, au niveau de WebKit : la capture s'arrête, quoi
    /// que fasse la page. Faux s'il peut être resté ouvert ; sans vue, il ne l'est pas.
    pub fn mute(key: &str) -> bool {
        with(key, |view| {
            if !can_mute() {
                return false;
            }
            let native = view.webview();
            // SAFETY : sur le fil principal ; la vue répond à
            // `setMicrophoneCaptureState:completionHandler:`. L'état 0 est
            // `WKMediaCaptureStateNone`, et le bloc de fin peut être nul.
            unsafe {
                let nothing: *const block2::Block<dyn Fn()> = std::ptr::null();
                let _: () = msg_send![&*native, setMicrophoneCaptureState: 0isize, completionHandler: nothing];
            }
            true
        })
        .unwrap_or(true)
    }

    /// Le micro de la vue est-il encore ouvert ? Ce qu'en dit WebKit.
    pub fn captures(key: &str) -> bool {
        with(key, |view| {
            // SAFETY : sur le fil principal ; la vue répond à `microphoneCaptureState`, qui
            // rend un entier : 0, `WKMediaCaptureStateNone`, si rien n'est pris.
            let state: isize =
                if can_mute() { unsafe { msg_send![&*view.webview(), microphoneCaptureState] } } else { 0 };
            state != 0
        })
        .unwrap_or(false)
    }

    /// Au retour dans la fenêtre, AppKit rend le focus à la vue qui l'avait.
    pub fn had_focus(_key: &str) -> bool {
        false
    }

    pub fn destroy(key: &str) {
        VIEWS.with(|views| views.borrow_mut().remove(key));
    }

    pub fn destroy_all() {
        VIEWS.with(|views| views.borrow_mut().clear());
    }
}

#[cfg(windows)]
#[path = "vue/webview2.rs"]
mod native;

/// Ailleurs, il n'y a pas encore de vue d'onglet : la coque compile, avec des
/// fonctions vides, et n'ouvre aucune page.
#[cfg(not(any(target_os = "macos", windows)))]
mod native {
    use tauri::AppHandle;

    pub fn build(_app: &AppHandle, _spec: super::Spec) -> anyhow::Result<()> {
        anyhow::bail!("les onglets n'existent pour l'instant que sur Mac et sous Windows")
    }
    pub fn eval(_key: &str, _script: &str) {}
    pub fn place(_key: &str, _x: f64, _y: f64, _width: f64, _height: f64) -> bool {
        false
    }
    pub fn zoom(_key: &str, _zoom: f64) -> bool {
        false
    }
    pub fn focus(_key: &str) -> bool {
        false
    }
    pub fn had_focus(_key: &str) -> bool {
        false
    }
    pub fn set_accessible(_key: &str, _accessible: bool) -> Option<bool> {
        None
    }
    pub fn asks_before_capture() -> bool {
        false
    }
    pub fn can_mute() -> bool {
        false
    }
    pub fn mute(_key: &str) -> bool {
        false
    }
    pub fn captures(_key: &str) -> bool {
        false
    }
    pub fn destroy(_key: &str) {}
    pub fn destroy_all() {}
}

pub use native::{
    asks_before_capture, build, can_mute, captures, destroy, destroy_all, eval, focus, had_focus, mute, place,
    set_accessible, zoom,
};

/// Couper le micro recharge-t-il la page ? WebView2 n'a pas d'autre moyen sûr.
pub const MUTE_RELOADS: bool = cfg!(windows);

#[cfg(windows)]
pub use native::ask;

/// Une vue d'onglet peut-elle exister sur cette plateforme ?
pub const AVAILABLE: bool = cfg!(any(target_os = "macos", windows));
