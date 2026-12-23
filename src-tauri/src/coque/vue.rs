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
    #[cfg_attr(not(windows), allow(dead_code))]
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
        NewWindowResponse, Rect, WebViewBuilder,
        dpi::{LogicalPosition, LogicalSize},
    };

    use super::Spec;
    use crate::coque::{
        fichiers,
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
        let ipc = app.clone();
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
            .with_devtools(false)
            .with_clipboard(false)
            .with_back_forward_navigation_gestures(false)
            .with_hotkeys_zoom(false)
    }

    /// Le schéma d'une adresse refusée : assez pour le journal, sans l'adresse.
    pub fn scheme_of(url: &str) -> &str {
        url.split(':').next().filter(|scheme| scheme.len() <= 24).unwrap_or("?")
    }
}

#[cfg(target_os = "macos")]
mod native {
    use std::{cell::RefCell, collections::HashMap};

    use anyhow::Context;
    use objc2::msg_send;
    use tauri::{AppHandle, Manager};
    use wry::{PermissionKind, PermissionResponse, WebView, WebViewBuilder, WebViewBuilderExtDarwin, WebViewExtMacOS};

    use super::{
        Spec,
        commun::{guard, later, permission, rect},
    };
    use crate::coque::{frame, regles::Asked};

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

    /// Ce qui ouvre le micro dans la page qui l'écoute sur demande (`micro.js`) : tiré au
    /// lancement, il n'est dit à la page qu'à la première ouverture.
    fn microphone_key() -> anyhow::Result<String> {
        static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        if let Some(key) = KEY.get() {
            return Ok(key.clone());
        }
        let key = crate::coque::fichiers::nonce().map_err(|error| anyhow::anyhow!("pas d'aléa : {error}"))?;
        Ok(KEY.get_or_init(|| key).clone())
    }

    /// La coque écoute cette page : elle peut demander le micro, si la personne y a fait un geste.
    pub fn open_microphone(key: &str) {
        match microphone_key() {
            Ok(secret) => eval(key, &format!("window.dispatchEvent(new Event('alpaga-micro-{secret}'))")),
            Err(error) => tracing::error!("coque : micro non ouvert dans la page : {error}"),
        }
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
        // Le système poserait sa question avant que notre filtre soit consulté (`micro.js`).
        let script = rules.capture_script(&microphone_key()?);
        #[cfg(feature = "essai-onglets")]
        let script = script.filter(|_| !crate::essai::BARE.load(std::sync::atomic::Ordering::Relaxed));
        let builder = match script {
            Some(script) => WebViewBuilder::new().with_initialization_script_for_main_only(script, false),
            None => WebViewBuilder::new(),
        };
        let builder = guard(builder, app, (x, y, width, height), spec)
            .with_url(url)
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
    pub fn mute(key: &str) -> bool {
        with(key, |view| {
            let native = view.webview();
            // SAFETY : sur le fil principal ; `setMicrophoneCaptureState:completionHandler:`
            // est une méthode de WKWebView depuis macOS 12. L'état 0 est
            // `WKMediaCaptureStateNone`, et le bloc de fin peut être nul.
            unsafe {
                let nothing: *const block2::Block<dyn Fn()> = std::ptr::null();
                let _: () = msg_send![&*native, setMicrophoneCaptureState: 0isize, completionHandler: nothing];
            }
        })
        .is_some()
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

    #[cfg(feature = "essai-onglets")]
    pub use essai::{capture, desk, engines, seen};

    /// Version d'essai : ce que le parcours automatique demande à la vue.
    #[cfg(feature = "essai-onglets")]
    mod essai {
        use std::{cell::Cell, path::PathBuf};

        use block2::RcBlock;
        use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
        use objc2_foundation::{NSData, NSDictionary, NSPoint, NSRect, NSString};
        use tauri::{AppHandle, Manager};
        use wry::WebViewExtMacOS;

        use super::with;
        use crate::coque::SHELL;

        /// La vue est-elle montrée, au-dessus du chat, et remplit-elle la fenêtre sous la
        /// barre ? Sinon, pourquoi. On demande à la fenêtre ce qu'un clic toucherait, en
        /// cinq points.
        pub fn seen(key: &str) -> Result<(), String> {
            let top = SHELL.0.lock().unwrap().top;
            with(key, |view| {
                let native = view.webview();
                // SAFETY : des lectures d'AppKit, sur le fil principal, d'objets tenus ici.
                unsafe {
                    let nil: *const AnyObject = std::ptr::null();
                    let window: Option<Retained<AnyObject>> = msg_send![&*native, window];
                    let content: Option<Retained<AnyObject>> = window.and_then(|window| msg_send![&*window, contentView]);
                    let Some(content) = content else { return Err("vue hors de la fenêtre".into()) };
                    let root: Option<Retained<AnyObject>> = msg_send![&*content, superview];
                    let Some(root) = root else { return Err("fenêtre sans cadre".into()) };
                    let hidden: bool = msg_send![&*native, isHiddenOrHasHiddenAncestor];
                    let (own, all): (NSRect, NSRect) = (msg_send![&*native, bounds], msg_send![&*content, bounds]);
                    // Dans la fenêtre : l'origine est en bas à gauche.
                    let own: NSRect = msg_send![&*native, convertRect: own, toView: nil];
                    let all: NSRect = msg_send![&*content, convertRect: all, toView: nil];
                    let (left, bottom) = (own.origin.x + 20., own.origin.y + 20.);
                    let (right, high) = (left + own.size.width - 40., bottom + own.size.height - 40.);
                    let points = [
                        ((left + right) / 2., (bottom + high) / 2.),
                        (left, bottom),
                        (right, bottom),
                        (left, high),
                        (right, high),
                    ];
                    let mut covered = Vec::new();
                    for (x, y) in points {
                        let hit: Option<Retained<AnyObject>> = msg_send![&*root, hitTest: NSPoint::new(x, y)];
                        let ours = match hit {
                            Some(hit) => msg_send![&*hit, isDescendantOf: &*native],
                            None => false,
                        };
                        if !ours {
                            covered.push((x, y));
                        }
                    }
                    let near = |a: f64, b: f64| (a - b).abs() <= 1.;
                    let fits = near(own.origin.x, all.origin.x)
                        && near(own.origin.y, all.origin.y)
                        && near(own.size.width, all.size.width)
                        && near(own.size.height, all.size.height - top);
                    if !hidden && fits && covered.is_empty() {
                        return Ok(());
                    }
                    Err(format!(
                        "vue {own:?}, fenêtre {all:?}, barre de {top} points, cachée {hidden}, points couverts {covered:?}"
                    ))
                }
            })
            .unwrap_or_else(|| Err("aucune vue".into()))
        }

        /// Pourquoi le Dock est là, ou pas : le pointeur (depuis le bas de l'écran), l'app
        /// active, devant ou non, et ce que le système garde du plein écran demandé. Sur le
        /// fil principal.
        pub fn desk() -> String {
            // SAFETY : lectures seules d'AppKit, sur le fil principal.
            unsafe {
                let pointer: NSPoint = msg_send![class!(NSEvent), mouseLocation];
                let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
                let active: bool = msg_send![&*app, isActive];
                let asked: usize = msg_send![&*app, presentationOptions];
                let shown: usize = msg_send![&*app, currentSystemPresentationOptions];
                let space: Retained<AnyObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
                let first: Option<Retained<AnyObject>> = msg_send![&*space, frontmostApplication];
                let first: Option<i32> = first.map(|first| msg_send![&*first, processIdentifier]);
                format!(
                    "pointeur à {:.0}, {:.0} ; app active {active}, devant {} ; options demandées {asked:#x}, du système {shown:#x} (0x1 : Dock masqué au repos, 0x2 : Dock masqué, 0x4 : barre des menus masquée au repos)",
                    pointer.x,
                    pointer.y,
                    first == i32::try_from(std::process::id()).ok(),
                )
            }
        }

        /// L'image d'une page, rendue par WebKit lui-même : ni le bureau, ni une autre
        /// fenêtre. `key` : l'onglet, ou rien pour la page du chat. Sur le fil principal ;
        /// `done` dit si le fichier est écrit.
        pub fn capture(app: &AppHandle, key: Option<&str>, file: PathBuf, done: impl FnOnce(bool) + Send + 'static) {
            let Some(key) = key else {
                if let Some(window) = app.get_webview_window("main") {
                    // SAFETY : `inner` est la WKWebView du chat, vivante pendant l'appel.
                    let _ = window.with_webview(move |view| unsafe { draw(&*view.inner().cast(), file, done) });
                }
                return;
            };
            // SAFETY : sur le fil principal, la vue de l'onglet est tenue par la table.
            with(key, |view| unsafe { draw(&*Retained::as_ptr(&view.webview()).cast(), file, done) });
        }

        /// SAFETY : `web` est une WKWebView, sur le fil principal.
        unsafe fn draw(web: &AnyObject, file: PathBuf, done: impl FnOnce(bool) + 'static) {
            let done = Cell::new(Some(done));
            let told = RcBlock::new(move |image: *mut AnyObject, _error: *mut AnyObject| {
                // SAFETY : l'image est à nous le temps du bloc, ou nulle.
                let good = unsafe { image.as_ref() }.is_some_and(|image| unsafe { write(image, &file) });
                if let Some(done) = done.take() {
                    done(good);
                }
            });
            let whole: *const AnyObject = std::ptr::null();
            // SAFETY : une méthode publique de WKWebView ; sans réglage, toute la page visible.
            unsafe {
                let _: () = msg_send![web, takeSnapshotWithConfiguration: whole, completionHandler: &*told];
            }
        }

        /// SAFETY : `image` est une NSImage.
        unsafe fn write(image: &AnyObject, file: &std::path::Path) -> bool {
            /// `NSBitmapImageFileTypePNG`.
            const PNG: usize = 4;
            // SAFETY : des méthodes publiques d'AppKit, avec les types qu'elles attendent.
            unsafe {
                let tiff: Option<Retained<NSData>> = msg_send![image, TIFFRepresentation];
                let Some(tiff) = tiff else { return false };
                let points: Option<Retained<AnyObject>> = msg_send![class!(NSBitmapImageRep), imageRepWithData: &*tiff];
                let Some(points) = points else { return false };
                let none: Retained<NSDictionary> = NSDictionary::new();
                let png: Option<Retained<NSData>> =
                    msg_send![&*points, representationUsingType: PNG, properties: &*none];
                let path = NSString::from_str(&file.to_string_lossy());
                png.is_some_and(|png| msg_send![&*png, writeToFile: &*path, atomically: true])
            }
        }

        /// Les processus qui font tourner la page de l'onglet, puis ceux du chat. WebKit en
        /// donne un par vue, par une propriété privée : jamais une recherche par nom.
        pub fn engines(app: &AppHandle, key: &str, done: impl FnOnce(Vec<u32>, Vec<u32>) + Send + 'static) {
            /// SAFETY : `web` est une WKWebView, sur le fil principal.
            unsafe fn engine(web: &AnyObject) -> Vec<u32> {
                // SAFETY : `_webProcessIdentifier` rend un `pid_t`, 0 sans processus.
                let process: i32 = unsafe { msg_send![web, _webProcessIdentifier] };
                u32::try_from(process).ok().filter(|process| *process > 0).into_iter().collect()
            }
            // SAFETY : sur le fil principal, les deux vues vivent pendant l'appel.
            let ours = with(key, |view| unsafe { engine(&*Retained::as_ptr(&view.webview()).cast()) });
            if let Some(window) = app.get_webview_window("main") {
                let ours = ours.unwrap_or_default();
                let _ = window.with_webview(move |view| done(ours, unsafe { engine(&*view.inner().cast()) }));
            }
        }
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
    pub fn focus(_key: &str) -> bool {
        false
    }
    pub fn had_focus(_key: &str) -> bool {
        false
    }
    pub fn set_accessible(_key: &str, _accessible: bool) -> Option<bool> {
        None
    }
    pub fn mute(_key: &str) -> bool {
        false
    }
    pub fn destroy(_key: &str) {}
    pub fn destroy_all() {}
}

pub use native::{build, destroy, destroy_all, eval, focus, had_focus, mute, place, set_accessible};

#[cfg(all(target_os = "macos", feature = "essai-onglets"))]
pub use native::desk;
#[cfg(target_os = "macos")]
pub use native::open_microphone;
#[cfg(all(any(target_os = "macos", windows), feature = "essai-onglets"))]
pub use native::{capture, engines, seen};
#[cfg(all(not(target_os = "macos"), feature = "essai-onglets"))]
pub fn desk() -> String {
    String::new()
}
#[cfg(all(not(any(target_os = "macos", windows)), feature = "essai-onglets"))]
pub fn engines(_app: &tauri::AppHandle, _key: &str, _done: impl FnOnce(Vec<u32>, Vec<u32>) + Send + 'static) {}
#[cfg(all(not(any(target_os = "macos", windows)), feature = "essai-onglets"))]
pub fn seen(_key: &str) -> Result<(), String> {
    Ok(())
}
#[cfg(all(not(any(target_os = "macos", windows)), feature = "essai-onglets"))]
pub fn capture(
    _app: &tauri::AppHandle,
    _key: Option<&str>,
    _file: std::path::PathBuf,
    _done: impl FnOnce(bool) + Send + 'static,
) {
}

/// Couper le micro recharge-t-il la page ? WebView2 n'a pas d'autre moyen sûr.
pub const MUTE_RELOADS: bool = cfg!(windows);

/// Une vue d'onglet peut-elle exister sur cette plateforme ?
pub const AVAILABLE: bool = cfg!(any(target_os = "macos", windows));
