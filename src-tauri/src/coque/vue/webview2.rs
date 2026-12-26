//! La vue d'un onglet sous Windows, dans WebView2.
//!
//! Les règles communes sont posées par `commun` (`vue.rs`). Ici, ce que WebView2
//! ouvre de lui-même et que WebKit n'ouvre pas : chaque refus est écrit un par
//! un dans [`close_doors`], **avant** que la page ne se charge. Un WebView2 trop
//! ancien pour l'un d'eux n'ouvre pas d'onglet : pas de refus en moins.
//!
//! Le fil : créer une vue attend WebView2, qui répond par la boucle de messages.
//! Donc jamais depuis un rappel de WebView2 ni une commande synchrone. Un rappel
//! qui ferme la vue, ou change d'onglet, attend le tour suivant ([`later`]).

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
};

use anyhow::Context;
use tauri::{AppHandle, Manager};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, FocusChangedEventHandler, LaunchingExternalUriSchemeEventHandler,
    Microsoft::Web::WebView2::Win32::*, NavigationStartingEventHandler, PermissionRequestedEventHandler,
    ProcessFailedEventHandler, ScreenCaptureStartingEventHandler, WindowCloseRequestedEventHandler,
    ZoomFactorChangedEventHandler,
};
use windows::{
    Win32::UI::{
        Input::KeyboardAndMouse::{GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT},
        WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow},
    },
    core::{BOOL, Interface},
};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

use super::{
    Gone, Spec,
    commun::{guard, later, permission, rect},
};
use crate::coque::{
    chat_zoom, frame, menu,
    regles::{Asked, Rules},
    touches::{self, Zoom},
    zoomed,
};

/// Les options que `wry` passe à WebView2, plus ce qu'aucune page d'onglet n'a : ouvrir et
/// enregistrer des fichiers du poste ; la dictée du navigateur, sous ses deux noms
/// (`webkitSpeechRecognition`, puis `SpeechRecognition`), qui peut envoyer le son à un
/// serveur sans passer par la politique de la page. Elles ne valent que pour cet onglet : le
/// chat a son propre dossier, donc ses propres options. Leur effet se voit dans Chromium
/// (`e2e/coque/dictee.spec.ts`) ; dans WebView2, il a été mesuré dans l'app le 24 décembre 2026.
/// Une version à venir pourrait les ignorer : [`NO_DICTATION`] retire aussi la dictée.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
     --disable-blink-features=FileSystemAccessLocal,ScriptedSpeechRecognition,UnprefixedSpeechRecognition";

/// Posé avant la page, dans tous ses cadres.
const NO_DICTATION: &str = include_str!("../dictee.js");
/// De même, pour une page sans réseau.
const NO_WEBRTC: &str = include_str!("../webrtc.js");

thread_local! {
    /// Les vues des onglets, par la clé de leur intégration : elles n'existent
    /// et ne se touchent que sur le fil principal.
    static VIEWS: RefCell<HashMap<&'static str, WebView>> = RefCell::new(HashMap::new());
    /// L'onglet qui avait le focus quand la fenêtre l'a perdu.
    static HAD_FOCUS: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// La taille du texte du chat est écoutée ([`follow_chat_zoom`]).
    static CHAT_FOLLOWED: Cell<bool> = const { Cell::new(false) };
    /// Un onglet a réglé la taille du texte du chat, voir [`set_chat_zoom`].
    static CHAT_ZOOM_SET: Cell<bool> = const { Cell::new(false) };
}

fn with<T>(key: &str, then: impl FnOnce(&WebView) -> T) -> Option<T> {
    VIEWS.with(|views| views.borrow().get(key).map(then))
}

/// Le dossier de WebView2 pour cet onglet : le sien, jamais celui du chat, ni un
/// dossier à côté de l'exécutable.
fn folder(app: &AppHandle, key: &str) -> anyhow::Result<PathBuf> {
    Ok(app.path().app_local_data_dir().context("dossier des données introuvable")?.join("onglets").join(key))
}

/// WebView2 demande son accord à l'app avant de donner le micro ou la caméra.
pub fn asks_before_capture() -> bool {
    true
}

/// Un appel au contrôleur du chat, qui n'est pas à la coque : rien n'en est retenu.
/// Sur le fil principal, où Tauri passe la fonction tout de suite.
fn with_chat<T: Send + 'static>(
    app: &AppHandle,
    then: impl FnOnce(&ICoreWebView2Controller) -> windows::core::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    let window = app.get_webview_window("main").context("fenêtre du chat introuvable")?;
    let (done, result) = std::sync::mpsc::channel();
    window.with_webview(move |webview| {
        let _ = done.send(then(&webview.controller()));
    })?;
    Ok(result.try_recv().context("vue du chat occupée")??)
}

/// Suit la taille du texte du chat, que WebView2 règle lui-même (Ctrl++, Ctrl+molette).
/// Écoutée une fois, à la première page d'onglet : tant qu'aucune ne s'ouvre, rien ne l'est.
fn follow_chat_zoom(app: &AppHandle) {
    if !CHAT_FOLLOWED.replace(true) {
        let handle = app.clone();
        // SAFETY : sur le fil principal, à un contrôleur vivant.
        if let Err(error) = with_chat(app, move |chat| unsafe { listen_chat_zoom(&handle, chat) }) {
            tracing::warn!("coque : les onglets ne suivront pas la taille du texte du chat : {error:#}");
        }
    }
    read_chat_zoom(app);
}

unsafe fn listen_chat_zoom(app: &AppHandle, chat: &ICoreWebView2Controller) -> windows::core::Result<()> {
    let mut token = 0i64;
    unsafe {
        let handle = app.clone();
        chat.add_ZoomFactorChanged(
            &ZoomFactorChangedEventHandler::create(Box::new(move |_, _| {
                later(&handle, read_chat_zoom);
                Ok(())
            })),
            &mut token,
        )?;
        // Tant qu'aucun onglet n'a réglé le chat, Ctrl+0 reste à lui : voir [`set_chat_zoom`].
        let handle = app.clone();
        chat.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args.filter(|_| CHAT_ZOOM_SET.get()) else { return Ok(()) };
                let Some(key) = pressed(&args)? else { return Ok(()) };
                if touches::zoom(key.code, key.ctrl, key.shift, key.other) == Some(Zoom::Reset) {
                    args.SetHandled(true)?;
                    later(&handle, |app| set_chat_zoom(app, Zoom::Reset));
                }
                Ok(())
            })),
            &mut token,
        )
    }
}

/// La taille du texte du chat a pu changer : les onglets la prennent.
fn read_chat_zoom(app: &AppHandle) {
    let read = with_chat(app, |chat| {
        let mut current = 0.0;
        // SAFETY : une lecture, sur le fil principal.
        unsafe { chat.ZoomFactor(&mut current) }.map(|()| current)
    });
    match read {
        Ok(current) => {
            // Le raccourci suivant du chat (`zoom.rs`) part de cette taille.
            crate::zoom::note(current);
            zoomed(current)
        }
        Err(error) => tracing::warn!("coque : taille du texte du chat inconnue : {error:#}"),
    }
}

/// Règle la taille du texte du chat depuis un onglet. WebView2 fait alors de cette taille
/// celle où Ctrl+0 ramène le chat : jusqu'au prochain retour à 100 %, Ctrl+0 passe par ici.
/// Il n'annonce que ses propres changements, donc on relit après le nôtre.
fn set_chat_zoom(app: &AppHandle, zoom: Zoom) {
    let set = with_chat(app, move |chat| {
        let mut current = 1.0;
        // SAFETY : une lecture puis un réglage, sur le fil principal.
        unsafe { chat.ZoomFactor(&mut current).and_then(|()| chat.SetZoomFactor(zoom.after(current))) }
    });
    match set {
        Ok(()) => {
            CHAT_ZOOM_SET.set(zoom != Zoom::Reset);
            read_chat_zoom(app);
        }
        Err(error) => tracing::warn!("coque : taille du texte du chat non réglée : {error:#}"),
    }
}

/// Une touche qu'on vient d'enfoncer, ou qu'on tient.
struct Pressed {
    code: u32,
    ctrl: bool,
    shift: bool,
    /// Alt ou la touche Windows, donc AltGr aussi.
    other: bool,
}

/// La touche de cet événement ; rien si on la relâche, ou si elle va avec Alt.
unsafe fn pressed(args: &ICoreWebView2AcceleratorKeyPressedEventArgs) -> windows::core::Result<Option<Pressed>> {
    unsafe {
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        args.KeyEventKind(&mut kind)?;
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
            return Ok(None);
        }
        let mut code = 0;
        args.VirtualKey(&mut code)?;
        let down = |key: VIRTUAL_KEY| GetKeyState(i32::from(key.0)) < 0;
        let other = down(VK_MENU) || down(VK_LWIN) || down(VK_RWIN);
        Ok(Some(Pressed { code, ctrl: down(VK_CONTROL), shift: down(VK_SHIFT), other }))
    }
}

pub fn build(app: &AppHandle, spec: Spec) -> anyhow::Result<()> {
    let integration = spec.rules.integration;
    let key = integration.key;
    anyhow::ensure!(with(key, |_| ()).is_none(), "cet onglet a déjà sa page");
    let window = app.get_webview_window("main").context("fenêtre du chat introuvable")?;
    let size = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
    let place = frame((size.width, size.height), spec.top, true);

    let url = spec.url.clone();
    let rules = spec.rules.clone();
    let mut spec = spec;
    let gone = std::mem::replace(&mut spec.gone, Box::new(|_, _| {}));
    let mut context = WebContext::new(Some(folder(app, key)?));
    // Sans adresse : la page ne se charge qu'une fois toutes les portes fermées.
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_initialization_script_for_main_only(NO_DICTATION, false);
    let builder = match rules.has_network() {
        true => builder,
        false => builder.with_initialization_script_for_main_only(NO_WEBRTC, false),
    };
    let view = guard(builder, app, place, spec)
        .with_https_scheme(true)
        .with_incognito(integration.profile.is_none())
        .with_additional_browser_args(BROWSER_ARGS)
        .with_default_context_menus(false)
        .with_browser_accelerator_keys(false)
        .with_browser_extensions_enabled(false)
        .with_general_autofill_enabled(false)
        .with_focused(false)
        .build_as_child(&window)
        .context("vue de l'onglet impossible à poser")?;
    // SAFETY : sur le fil principal, celui qui vient de créer la vue.
    let version = wry::webview_version().unwrap_or_else(|_| "inconnue".into());
    if let Err(error) = unsafe { close_doors(app, &view, rules, gone) } {
        tracing::error!("coque : un refus n'a pas pu être posé (WebView2 {version}) : {error:#}");
        anyhow::bail!(
            "il demande une version plus récente de WebView2, le composant de Microsoft qui affiche les pages \
             (ce poste a la version {version}). Il se met à jour avec Microsoft Edge\u{a0}: voyez avec votre support \
             informatique."
        );
    }
    follow_chat_zoom(app);
    if view.zoom(chat_zoom()).is_err() {
        tracing::warn!("coque : taille du texte non réglée dans l'onglet «\u{a0}{key}\u{a0}»");
    }
    view.load_url(&url).context("page de l'onglet non chargée")?;
    VIEWS.with(|views| views.borrow_mut().insert(key, view));
    let (x, y, width, height) = place;
    tracing::info!(
        "coque : vue de l'onglet «\u{a0}{key}\u{a0}» créée à x={x:.0} y={y:.0}, {width:.0}×{height:.0} points (WebView2 {version})",
    );
    Ok(())
}

/// Ferme ce que WebView2 laisse ouvert. Le jeton que rend chaque abonnement ne
/// sert qu'à le retirer : ils durent autant que la vue.
unsafe fn close_doors(app: &AppHandle, view: &WebView, rules: std::sync::Arc<Rules>, gone: Gone) -> anyhow::Result<()> {
    let key = rules.integration.key;
    let (web, controller, hwnd) = (view.webview(), view.controller(), view.hwnd());
    let mut token = 0i64;
    unsafe {
        // Ni boîte de dialogue de la page, ni objet du moteur, ni page d'erreur du
        // navigateur, ni mot de passe retenu, ni zone qui déplace la fenêtre.
        let settings = web.Settings()?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetIsBuiltInErrorPageEnabled(false)?;
        settings.cast::<ICoreWebView2Settings4>()?.SetIsPasswordAutosaveEnabled(false)?;
        settings.cast::<ICoreWebView2Settings9>()?.SetIsNonClientRegionSupportEnabled(false)?;
        // `wry` pose ces deux-là sans rien dire si WebView2 ne les a pas : on les exige.
        settings.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;
        settings.cast::<ICoreWebView2Settings6>()?.SetIsSwipeNavigationEnabled(false)?;
        // Un fichier déposé sur la page n'y entre pas.
        controller.cast::<ICoreWebView2Controller4>()?.SetAllowExternalDrop(false)?;

        // Aucun cadre : la règle de navigation de `wry` ne voit que la page.
        web.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                tracing::warn!("coque : cadre refusé à l'onglet «\u{a0}{key}\u{a0}»");
                args.map_or(Ok(()), |args| args.SetCancel(true))
            })),
            &mut token,
        )?;

        // Aucun autre programme ouvert par une adresse (`ms-settings:`, `mailto:`).
        web.cast::<ICoreWebView2_18>()?.add_LaunchingExternalUriScheme(
            &LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
                tracing::warn!("coque : programme refusé à l'onglet «\u{a0}{key}\u{a0}»");
                args.map_or(Ok(()), |args| args.SetCancel(true))
            })),
            &mut token,
        )?;

        // Permissions : ce que dit la règle, jamais la question de WebView2 à la
        // personne. La réponse n'est pas retenue : chaque demande repasse ici, et un
        // micro accordé une fois ne l'est pas pour la suivante.
        web.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                // D'abord le refus : si la suite échoue, c'est lui qui reste.
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                args.PermissionKind(&mut kind)?;
                args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?.SetSavesInProfile(false)?;
                let (asked, name) = match kind {
                    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => (Asked::Microphone, "micro".to_owned()),
                    COREWEBVIEW2_PERMISSION_KIND_CAMERA => (Asked::Camera, "caméra".to_owned()),
                    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => (Asked::Other, "presse-papiers".to_owned()),
                    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => (Asked::Other, "position".to_owned()),
                    other => (Asked::Other, format!("permission {}", other.0)),
                };
                if permission(&rules, asked, &name) {
                    args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)?;
                }
                Ok(())
            })),
            &mut token,
        )?;

        // Capture de l'écran : fermée par `Permissions-Policy` ; ici, si WebView2 sait
        // aussi le dire à l'app.
        if let Ok(web) = web.cast::<ICoreWebView2_27>() {
            web.add_ScreenCaptureStarting(
                &ScreenCaptureStartingEventHandler::create(Box::new(move |_, args| {
                    tracing::warn!("coque : capture d'écran refusée à l'onglet «\u{a0}{key}\u{a0}»");
                    args.map_or(Ok(()), |args| args.SetCancel(true))
                })),
                &mut token,
            )?;
        } else {
            tracing::warn!(
                "coque : ce WebView2 ne dit pas les captures d'écran à l'app ; seule la politique de la page les ferme"
            );
        }

        // `window.close()` : `wry` détruit la fenêtre de la vue sans rien dire. L'onglet
        // finit alors comme si la page l'avait demandé.
        let gone = std::sync::Arc::new(gone);
        let (handle, tell) = (app.clone(), gone.clone());
        web.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let tell = tell.clone();
                later(&handle, move |app| tell(app, "la page s'est fermée"));
                Ok(())
            })),
            &mut token,
        )?;
        let handle = app.clone();
        web.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(args) = args {
                    args.ProcessFailedKind(&mut kind)?;
                }
                // Les autres (affichage, son) repartent seuls.
                if matches!(
                    kind,
                    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                        | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                ) {
                    let tell = gone.clone();
                    later(&handle, move |app| tell(app, "le moteur de la page s'est arrêté"));
                }
                Ok(())
            })),
            &mut token,
        )?;

        // Les gestes d'onglets, quand le focus est dans la page. Windows les donne à
        // l'app avant la page : elle ne peut ni les retenir, ni les imiter.
        let handle = app.clone();
        controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let Some(key) = pressed(&args)? else { return Ok(()) };
                // La taille du texte : celle du chat. Tenue, la touche continue, comme chez lui.
                if let Some(zoom) = touches::zoom(key.code, key.ctrl, key.shift, key.other) {
                    args.SetHandled(true)?;
                    later(&handle, move |app| set_chat_zoom(app, zoom));
                    return Ok(());
                }
                let Some(id) = touches::gesture(key.code, key.ctrl, key.shift, key.other) else { return Ok(()) };
                args.SetHandled(true)?;
                let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                args.PhysicalKeyStatus(&mut status)?;
                // Une touche tenue ne ferme pas un onglet après l'autre.
                if !status.WasKeyDown.as_bool() {
                    later(&handle, move |app| menu(app, id));
                }
                Ok(())
            })),
            &mut token,
        )?;

        // La fenêtre perd le focus pendant que la page l'a : on s'en souvient, car
        // `wry` le rend toujours au chat quand elle revient.
        controller.add_LostFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                let left = GetForegroundWindow() != GetAncestor(hwnd, GA_ROOT);
                HAD_FOCUS.set(left.then_some(key));
                Ok(())
            })),
            &mut token,
        )?;
    }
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
    HAD_FOCUS.set(None);
    with(key, |view| view.focus().is_ok()).unwrap_or(false)
}

/// Cet onglet avait-il le focus quand la fenêtre l'a perdu ? À lire une fois, au
/// retour dans la fenêtre.
pub fn had_focus(key: &str) -> bool {
    HAD_FOCUS.take() == Some(key)
}

/// Montre la vue, ou la masque tout à fait : masquée, elle ne prend plus le
/// focus et sort de l'arbre d'accessibilité. Rend ce que Windows en dit ensuite :
/// vrai si elle est cachée.
pub fn set_accessible(key: &str, accessible: bool) -> Option<bool> {
    with(key, |view| {
        view.set_visible(accessible).ok()?;
        let mut shown = BOOL::default();
        // SAFETY : une lecture, sur le fil principal.
        unsafe { view.controller().IsVisible(&mut shown) }.ok()?;
        Some(!shown.as_bool())
    })
    .flatten()
}

/// Version d'essai : exécute un script dans la page de l'onglet, et rend sa valeur en
/// JSON à `answer` ; une chaîne vide s'il a échoué. Rien ne passe par la page.
#[cfg(feature = "essai-onglets")]
pub fn ask(key: &str, script: &str, answer: impl Fn(String) + Send + 'static) {
    with(key, |view| view.evaluate_script_with_callback(script, answer));
}

/// Version d'essai : la vue est-elle au-dessus du chat, en son centre et près de
/// ses coins, et va-t-elle jusqu'au coin de la fenêtre ? Les coins sont ceux de sa
/// part visible : la barre des tâches passe devant toute fenêtre. L'erreur mesure.
/// Là où une autre app est devant la nôtre, c'est l'ordre dans notre fenêtre qui
/// répond : la question reste la même, et la réponse ne dépend pas du poste.
#[cfg(feature = "essai-onglets")]
pub fn seen(key: &str) -> Result<(), String> {
    use windows::Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::ScreenToClient,
        Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        UI::WindowsAndMessaging::{
            CWP_SKIPINVISIBLE, ChildWindowFromPointEx, GetClientRect, GetWindowRect, IsChild, WindowFromPoint,
        },
    };
    with(key, |view| {
        let hwnd = view.hwnd();
        let (mut own, mut client, mut corner) = (RECT::default(), RECT::default(), POINT::default());
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY : des lectures, sur le fil principal, dans des variables d'ici.
        unsafe {
            let root = GetAncestor(hwnd, GA_ROOT);
            GetWindowRect(hwnd, &mut own).map_err(|error| error.to_string())?;
            GetClientRect(root, &mut client).map_err(|error| error.to_string())?;
            (corner.x, corner.y) = (client.right, client.bottom);
            let placed = ClientToScreen(root, &mut corner).as_bool()
                && GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool();
            let work = monitor.rcWork;
            let (left, top) = (own.left.max(work.left) + 20, own.top.max(work.top) + 20);
            let (right, bottom) = (own.right.min(work.right) - 20, own.bottom.min(work.bottom) - 20);
            let points =
                [((left + right) / 2, (top + bottom) / 2), (left, top), (right, top), (left, bottom), (right, bottom)];
            let covered: Vec<_> = points
                .into_iter()
                .filter(|&(x, y)| {
                    let mut there = WindowFromPoint(POINT { x, y });
                    if GetAncestor(there, GA_ROOT) != root {
                        let mut inside = POINT { x, y };
                        let _ = ScreenToClient(root, &mut inside);
                        there = ChildWindowFromPointEx(root, inside, CWP_SKIPINVISIBLE);
                    }
                    there != hwnd && !IsChild(hwnd, there).as_bool()
                })
                .collect();
            let fits = (own.right - corner.x).abs() <= 2 && (own.bottom - corner.y).abs() <= 2;
            if placed && left < right && top < bottom && covered.is_empty() && fits {
                return Ok(());
            }
            Err(format!("vue {own:?}, coin de la fenêtre {corner:?}, bureau {work:?}, points couverts {covered:?}"))
        }
    })
    .unwrap_or_else(|| Err("aucune vue".into()))
}

/// Version d'essai : l'image d'une page, rendue par WebView2 lui-même. Elle ne montre
/// que cette page : ni le bureau, ni une autre fenêtre. `key` : l'onglet, ou rien pour
/// la page du chat. Sur le fil principal ; `done` dit si le fichier est écrit.
#[cfg(feature = "essai-onglets")]
pub fn capture(app: &AppHandle, key: Option<&str>, file: PathBuf, done: impl FnOnce(bool) + Send + 'static) {
    let Some(key) = key else {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.with_webview(move |view| {
                // SAFETY : sur le fil principal, celui de la page du chat.
                if let Ok(web) = unsafe { view.controller().CoreWebView2() } {
                    draw(&web, &file, done);
                }
            });
        }
        return;
    };
    with(key, |view| draw(&view.webview(), &file, done));
}

#[cfg(feature = "essai-onglets")]
fn draw(web: &ICoreWebView2, file: &std::path::Path, done: impl FnOnce(bool) + 'static) {
    use webview2_com::CapturePreviewCompletedHandler;
    use windows::{Win32::UI::Shell::SHCreateStreamOnFileEx, core::HSTRING};
    /// Écrire dans un fichier neuf (`STGM_CREATE | STGM_READWRITE`), sans attribut à part.
    const NEW: (u32, u32) = (0x1002, 0x80);
    // SAFETY : sur le fil principal ; le flux vit jusqu'à la réponse, qui le ferme.
    let asked = unsafe {
        SHCreateStreamOnFileEx(&HSTRING::from(file), NEW.0, NEW.1, true, None).and_then(|stream| {
            let kept = stream.clone();
            let told = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                drop(kept);
                done(result.is_ok());
                Ok(())
            }));
            web.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &told)
        })
    };
    if let Err(error) = asked {
        tracing::warn!("auto | image de la page impossible : {error}");
    }
}

pub fn destroy(key: &str) {
    // Sortie de la table d'abord : la détruire peut faire tourner des rappels.
    let view = VIEWS.with(|views| views.borrow_mut().remove(key));
    drop(view);
}

pub fn destroy_all() {
    let views = VIEWS.with(|views| std::mem::take(&mut *views.borrow_mut()));
    drop(views);
}
