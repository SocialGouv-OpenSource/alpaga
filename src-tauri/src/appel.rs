//! Essai d'appel (jamais fusionné) : la fenêtre d'Element Call et son pont.
//!
//! Element Call embarqué (le paquet `@element-hq/element-call-embedded`, sous
//! AGPL) est une page web d'un autre éditeur. Elle tourne dans sa propre
//! fenêtre, tenue à l'écart de l'app :
//!
//! - **son origine** : `alpaga-appel://localhost`, servie par [`serve`] depuis
//!   les ressources de l'app, à cette fenêtre seulement. Ni le stockage ni les
//!   pages de la fenêtre principale ne lui sont visibles ;
//! - **une seule commande** : [`appel_message`]. `lib.rs` refuse toute autre
//!   commande du moteur à cette fenêtre, et les capacités de Tauri ne lui
//!   donnent aucun greffon ;
//! - **sa CSP** : ses propres fichiers, plus le réseau en `https:` et `wss:`
//!   (service de jetons et serveur LiveKit) ;
//! - **le micro et la caméra** : accordés à cette fenêtre, refusés à toutes les
//!   autres ([`permission`]) ;
//! - **aucune autre page** : la fenêtre ne navigue pas hors de son origine.
//!
//! Ce que la page lit et envoie dans le salon passe par le pilote de widget du
//! SDK, avec les droits de `matrix/appel.rs`. Les messages vont de la page au
//! pilote par [`appel_message`], et du pilote à la page par `postMessage`.

use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use matrix_sdk::widget::WidgetDriverHandle;
use serde_json::{Value, json};
use tauri::{
    AppHandle, Manager, Runtime, State, UriSchemeContext, UriSchemeResponder, Webview, WebviewUrl,
    WebviewWindowBuilder,
    http::{Request, Response, StatusCode, header},
    webview::{PermissionKind, PermissionResponse},
};

use crate::matrix::{MatrixService, appel::CallState};

/// Étiquette de la fenêtre d'appel, et de sa seule vue web.
pub const WINDOW: &str = "appel";
pub const SCHEME: &str = "alpaga-appel";
/// La seule commande ouverte à la fenêtre d'appel.
pub const MESSAGE_COMMAND: &str = "appel_message";
const ORIGIN: &str = "alpaga-appel://localhost";
/// Dossier d'Element Call dans les ressources de l'app.
const RESOURCES: &str = "element-call";

/// Actions de l'app hôte, que le pilote du SDK ne connaît pas (`src/widget.ts`
/// et `src/HostBridge.ts` d'Element Call) : appel rejoint, raccroché, fenêtre
/// à fermer, à garder à l'écran, état du micro.
const JOIN: &str = "io.element.join";
const HANGUP: &str = "im.vector.hangup";
const CLOSE: &str = "io.element.close";
const ALWAYS_ON_SCREEN: &str = "set_always_on_screen";
const DEVICE_MUTE: &str = "io.element.device_mute";
/// Début des identifiants de nos propres demandes à la page.
const OWN_REQUEST: &str = "alpaga-";

/// Le script posé dans la page avant le sien (`appel-pont.js`).
const BRIDGE: &str = include_str!("appel-pont.js");

/// Lignes de journal acceptées de la page, par fenêtre.
const JOURNAL_LIMIT: usize = 600;

struct Call {
    room_id: String,
    widget_id: String,
    handle: Arc<WidgetDriverHandle>,
    tasks: Vec<tauri::async_runtime::JoinHandle<()>>,
    /// La fermeture est demandée : on raccroche, puis la fenêtre se ferme.
    closing: bool,
    /// Les messages de la page arrivent par des appels séparés, qui peuvent se
    /// doubler : ils sont remis dans l'ordre de leur numéro.
    next: u64,
    waiting: BTreeMap<u64, String>,
    journal: usize,
    livekit_service_url: Option<String>,
}

/// L'appel ouvert, s'il y en a un.
#[derive(Default)]
pub struct Calls(Mutex<Option<Call>>);

fn fail(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[tauri::command]
pub async fn appel_etat(service: State<'_, Arc<MatrixService>>, room_id: String) -> Result<CallState, String> {
    service.call_state(&room_id).await.map_err(fail)
}

/// Ouvre Element Call sur l'appel de ce salon, dans sa fenêtre.
#[tauri::command]
pub async fn appel_rejoindre(
    app: AppHandle,
    service: State<'_, Arc<MatrixService>>,
    calls: State<'_, Calls>,
    room_id: String,
    dark: bool,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        let same = calls.0.lock().unwrap().as_ref().is_some_and(|call| call.room_id == room_id);
        if !same {
            return Err("Un appel est déjà ouvert\u{a0}: fermez d’abord sa fenêtre.".into());
        }
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let root = resources(&app).map_err(fail)?;
    if !root.join("index.html").is_file() {
        return Err("Element Call n’est pas dans cette version (ressources absentes).".into());
    }
    let page = format!("{ORIGIN}/index.html");
    let prepared = service.call_prepare(&room_id, &page, &app.config().identifier, dark).await.map_err(fail)?;
    let handle = Arc::new(prepared.handle);
    *calls.0.lock().unwrap() = Some(Call {
        room_id,
        widget_id: prepared.widget_id,
        handle: handle.clone(),
        tasks: Vec::new(),
        closing: false,
        next: 0,
        waiting: BTreeMap::new(),
        journal: 0,
        livekit_service_url: prepared.livekit_service_url,
    });

    let window = WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::CustomProtocol(prepared.url))
        .title("Appel – Alpaga (essai)")
        .inner_size(1000.0, 700.0)
        .min_inner_size(480.0, 360.0)
        .initialization_script(BRIDGE)
        // La fenêtre reste sur sa page.
        .on_navigation(|url| {
            let own = (url.scheme() == SCHEME && url.host_str() == Some("localhost")) || url.as_str() == "about:blank";
            if !own {
                tracing::warn!("appel : navigation refusée vers {}://{}", url.scheme(), url.host_str().unwrap_or_default());
            }
            own
        })
        .build();
    let window = match window {
        Ok(window) => window,
        Err(error) => {
            calls.0.lock().unwrap().take();
            return Err(format!("fenêtre d’appel impossible à ouvrir : {error}"));
        }
    };
    tracing::info!("appel : fenêtre ouverte");

    // Du pilote à la page.
    let to_page = tauri::async_runtime::spawn({
        let app = app.clone();
        async move {
            while let Some(message) = handle.recv().await {
                trace("pilote → page", &message);
                if !post(&app, &message) {
                    break;
                }
            }
        }
    });
    // Le pilote : il vit tant que la fenêtre est là.
    let driver = tauri::async_runtime::spawn(async move {
        let result = prepared.driver.run(prepared.room, prepared.permissions).await;
        tracing::info!("appel : pilote arrêté ({})", if result.is_ok() { "fin normale" } else { "erreur" });
    });
    match calls.0.lock().unwrap().as_mut() {
        Some(call) => call.tasks = vec![to_page, driver],
        // Fenêtre déjà refermée.
        None => {
            to_page.abort();
            driver.abort();
        }
    }
    let _ = window.set_focus();
    Ok(())
}

/// La seule commande de la fenêtre d'appel. `genre` : `widget` (un message de
/// l'API des widgets, numéroté par `rang`) ou `journal` (une ligne de
/// diagnostic de la page).
#[tauri::command]
pub fn appel_message(
    app: AppHandle,
    webview: Webview,
    calls: State<'_, Calls>,
    genre: String,
    rang: u64,
    contenu: String,
) -> Result<(), String> {
    if webview.label() != WINDOW {
        return Err("réservé à la fenêtre d’appel".into());
    }
    let mut guard = calls.0.lock().unwrap();
    let Some(call) = guard.as_mut() else { return Ok(()) };
    match genre.as_str() {
        "journal" => {
            call.journal += 1;
            if call.journal <= JOURNAL_LIMIT {
                let line: String = contenu.chars().filter(|c| !c.is_control()).take(700).collect();
                tracing::info!("appel (page) : {line}");
            }
        }
        "widget" => {
            call.waiting.insert(rang, contenu);
            // Un message perdu ne bloque pas les suivants.
            if call.waiting.len() > 32
                && let Some(first) = call.waiting.keys().next().copied()
            {
                tracing::warn!("appel : message {} de la page jamais arrivé", call.next);
                call.next = first;
            }
            let mut ready = Vec::new();
            while let Some(message) = call.waiting.remove(&call.next) {
                call.next += 1;
                ready.push(message);
            }
            let (handle, widget_id) = (call.handle.clone(), call.widget_id.clone());
            drop(guard);
            for message in ready {
                from_page(&app, &handle, &widget_id, message);
            }
        }
        _ => {}
    }
    Ok(())
}

/// Un message de la page : pour l'app (raccrocher, fermer), ou pour le pilote.
fn from_page(app: &AppHandle, handle: &WidgetDriverHandle, widget_id: &str, raw: String) {
    trace("page → pilote", &raw);
    let Ok(message) = serde_json::from_str::<Value>(&raw) else { return };
    if message["widgetId"].as_str() != Some(widget_id) {
        return;
    }
    let action = message["action"].as_str().unwrap_or_default();
    let response = message.get("response").is_some();
    match (message["api"].as_str(), response) {
        // La réponse à l'une de nos demandes : après « raccrocher », on ferme.
        (Some("toWidget"), true) if message["requestId"].as_str().is_some_and(|id| id.starts_with(OWN_REQUEST)) => {
            if action == HANGUP {
                close(app);
            }
        }
        // Les demandes faites à l'app hôte.
        (Some("fromWidget"), false) if [JOIN, HANGUP, CLOSE, ALWAYS_ON_SCREEN, DEVICE_MUTE].contains(&action) => {
            if action == JOIN {
                tracing::info!("appel : la page a rejoint l'appel");
            }
            let mut reply = message.clone();
            reply["response"] = match action {
                ALWAYS_ON_SCREEN => json!({ "success": true }),
                DEVICE_MUTE => message["data"].clone(),
                _ => json!({}),
            };
            post(app, &reply.to_string());
            if action == CLOSE {
                close(app);
            }
        }
        _ => {
            handle.send(raw);
        }
    }
}

/// Dans le journal : le sens, l'action et l'erreur d'un message de l'API des
/// widgets. Jamais son contenu, qui porte des jetons et des clés d'appel.
fn trace(direction: &str, raw: &str) {
    let Ok(message) = serde_json::from_str::<Value>(raw) else {
        tracing::warn!("appel : {direction} : message illisible");
        return;
    };
    let action = message["action"].as_str().unwrap_or("?");
    let detail = match message.get("data").and_then(|data| data.get("type")).and_then(Value::as_str) {
        Some(event_type) => format!(" ({event_type})"),
        None => String::new(),
    };
    match message.get("response") {
        None => tracing::info!("appel : {direction} : {action}{detail}"),
        Some(response) => match response.get("error") {
            None => tracing::info!("appel : {direction} : réponse à {action}{detail}"),
            Some(error) => {
                let text: String = error["message"].as_str().unwrap_or("erreur").chars().take(400).collect();
                tracing::warn!("appel : {direction} : {action}{detail} en erreur : {text}");
            }
        },
    }
}

/// Envoie un message de l'API des widgets à la page. Faux si la fenêtre n'est
/// plus là.
fn post(app: &AppHandle, message: &str) -> bool {
    let Some(window) = app.get_webview_window(WINDOW) else { return false };
    // Un texte JSON est aussi une expression JavaScript.
    window.eval(format!("window.postMessage({message}, '*')")).is_ok()
}

fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.destroy();
    }
}

/// Fermeture de la fenêtre d'appel : la page raccroche d'abord (elle retire sa
/// présence du salon), puis la fenêtre se ferme, au plus tard deux secondes
/// après. Un second clic ferme tout de suite.
pub fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if window.label() != WINDOW {
        return;
    }
    let calls = window.state::<Calls>();
    match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            let mut guard = calls.0.lock().unwrap();
            let Some(call) = guard.as_mut() else { return };
            if call.closing {
                return;
            }
            call.closing = true;
            api.prevent_close();
            let hangup = json!({
                "api": "toWidget",
                "widgetId": call.widget_id,
                "requestId": format!("{OWN_REQUEST}raccrocher"),
                "action": HANGUP,
                "data": {},
            });
            drop(guard);
            let app = window.app_handle().clone();
            post(&app, &hangup.to_string());
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                close(&app);
            });
        }
        tauri::WindowEvent::Destroyed => {
            if let Some(call) = calls.0.lock().unwrap().take() {
                for task in call.tasks {
                    task.abort();
                }
                tracing::info!("appel : fenêtre fermée");
            }
        }
        _ => {}
    }
}

/// Micro et caméra : pour la fenêtre d'appel seulement. Sans ce filtre, la vue
/// web de macOS les accorde à toute page de l'app. Le système demande encore
/// son accord à l'utilisateur, une fois, pour l'app entière.
pub fn permission(webview: Webview, kind: PermissionKind) -> PermissionResponse {
    match kind {
        PermissionKind::Microphone | PermissionKind::Camera => {
            let call = webview.label() == WINDOW;
            tracing::info!(
                "appel : {kind:?} {} à la fenêtre «\u{a0}{}\u{a0}»",
                if call { "accordé" } else { "refusé" },
                webview.label()
            );
            if call { PermissionResponse::Allow } else { PermissionResponse::Deny }
        }
        // Pas de partage d'écran dans l'essai, nulle part.
        PermissionKind::DisplayCapture => PermissionResponse::Deny,
        _ => PermissionResponse::Default,
    }
}

fn resources(app: &AppHandle<impl Runtime>) -> anyhow::Result<PathBuf> {
    Ok(app.path().resource_dir()?.join(RESOURCES))
}

/// Sert Element Call à la fenêtre d'appel, et à elle seule.
pub fn serve<R: Runtime>(ctx: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    if ctx.webview_label() != WINDOW {
        responder.respond(plain(StatusCode::FORBIDDEN));
        return;
    }
    let Ok(root) = resources(ctx.app_handle()) else {
        responder.respond(plain(StatusCode::NOT_FOUND));
        return;
    };
    let config = ctx
        .app_handle()
        .try_state::<Calls>()
        .and_then(|calls| calls.0.lock().unwrap().as_ref().and_then(|call| call.livekit_service_url.clone()));
    let path = request.uri().path().to_owned();
    tauri::async_runtime::spawn_blocking(move || responder.respond(file(&root, &path, config.as_deref())));
}

fn plain(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(status).body(Vec::new()).expect("réponse vide valide")
}

/// La CSP de la page d'appel. `nonce` : pour les deux petits scripts écrits
/// dans `index.html`. Le réseau est ouvert en `https:` et `wss:` sans liste de
/// serveurs : le serveur LiveKit n'est connu qu'à la réponse du service de
/// jetons. Une vraie fonction le lirait d'abord, pour n'ouvrir que lui.
fn csp(nonce: &str) -> String {
    [
        "default-src 'none'",
        &format!("script-src 'self' 'nonce-{nonce}' 'wasm-unsafe-eval'"),
        "style-src 'self' 'unsafe-inline'",
        "img-src 'self' data: blob:",
        "media-src 'self' data: blob:",
        "font-src 'self' data:",
        "worker-src 'self' blob:",
        // Sans `ipc:` : Tauri passe alors par le canal de messages de la vue
        // web, qui garde l'ordre des messages et ne dépend pas de l'origine
        // que WebKit donne à une page à schéma propre.
        "connect-src 'self' data: blob: https: wss:",
        "frame-src 'none'",
        "object-src 'none'",
        "base-uri 'none'",
        "form-action 'none'",
    ]
    .join("; ")
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

/// Un fichier d'Element Call. `config.json` n'est pas dans le paquet : la page
/// le demande, et reçoit le service de jetons que le serveur annonce.
fn file(root: &Path, path: &str, livekit_service_url: Option<&str>) -> Response<Vec<u8>> {
    let relative = match path.trim_start_matches('/') {
        "" => "index.html",
        other => other,
    };
    let respond = |content_type: &str, body: Vec<u8>| {
        Response::builder()
            .header(header::CONTENT_TYPE, content_type)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, ORIGIN)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CACHE_CONTROL, "no-store")
            .body(body)
            .expect("réponse valide")
    };
    if relative == "config.json" {
        let config = match livekit_service_url {
            Some(url) => json!({ "livekit": { "livekit_service_url": url } }),
            None => json!({}),
        };
        return respond(mime(relative), config.to_string().into_bytes());
    }
    // Rien hors du dossier, et pas les cartes de sources.
    let inside = Path::new(relative).components().all(|part| matches!(part, Component::Normal(_)));
    if !inside || relative.ends_with(".map") {
        return plain(StatusCode::NOT_FOUND);
    }
    let Ok(bytes) = std::fs::read(root.join(relative)) else {
        return plain(StatusCode::NOT_FOUND);
    };
    if relative != "index.html" {
        return respond(mime(relative), bytes);
    }
    let nonce = match nonce() {
        Ok(nonce) => nonce,
        Err(error) => {
            tracing::error!("appel : pas d'aléa pour la page : {error}");
            return plain(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };
    let html = String::from_utf8_lossy(&bytes).replace("<script>", &format!("<script nonce=\"{nonce}\">"));
    Response::builder()
        .header(header::CONTENT_TYPE, mime(relative))
        .header(header::CONTENT_SECURITY_POLICY, csp(&nonce))
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .body(html.into_bytes())
        .expect("réponse valide")
}

fn nonce() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("alpaga-appel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("index.html"), "<html><script>window.global = window;</script><script type=\"module\" src=\"./assets/a.js\"></script></html>").unwrap();
        std::fs::write(dir.join("assets/a.js"), "1").unwrap();
        std::fs::write(dir.join("assets/a.js.map"), "{}").unwrap();
        dir
    }

    fn header_of(response: &Response<Vec<u8>>, name: header::HeaderName) -> String {
        response.headers().get(name).map(|value| value.to_str().unwrap().to_owned()).unwrap_or_default()
    }

    /// La page sort avec sa CSP, et ses scripts écrits dans le HTML portent le
    /// nonce de cette CSP ; le script du paquet reste chargé par `'self'`.
    #[test]
    fn la_page_porte_sa_csp_et_son_nonce() {
        let root = folder("page");
        for path in ["/", "/index.html"] {
            let response = file(&root, path, None);
            assert_eq!(response.status(), StatusCode::OK);
            let policy = header_of(&response, header::CONTENT_SECURITY_POLICY);
            let nonce = policy.split("'nonce-").nth(1).and_then(|rest| rest.split('\'').next()).unwrap();
            assert_eq!(nonce.len(), 32);
            let html = String::from_utf8(response.body().clone()).unwrap();
            assert!(html.contains(&format!("<script nonce=\"{nonce}\">window.global")));
            assert!(html.contains("<script type=\"module\" src=\"./assets/a.js\">"));
            assert!(policy.contains("default-src 'none'") && !policy.contains("unsafe-eval' ") && !policy.contains(" http: "));
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// Rien ne sort du dossier d'Element Call, ni ses cartes de sources.
    #[test]
    fn rien_hors_du_dossier() {
        let root = folder("dossier");
        assert_eq!(file(&root, "/assets/a.js", None).status(), StatusCode::OK);
        assert_eq!(header_of(&file(&root, "/assets/a.js", None), header::CONTENT_TYPE), "text/javascript; charset=utf-8");
        for path in ["/assets/a.js.map", "/../index.html", "/assets/../../etc/passwd", "//etc/passwd", "/absent.js"] {
            assert_eq!(file(&root, path, None).status(), StatusCode::NOT_FOUND, "{path}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// `config.json` : le service de jetons annoncé par le serveur, ou rien.
    #[test]
    fn la_configuration_donne_le_service_de_jetons() {
        let root = folder("config");
        let body = |url| String::from_utf8(file(&root, "/config.json", url).body().clone()).unwrap();
        assert_eq!(body(None), "{}");
        assert_eq!(body(Some("https://jetons.exemple.fr")), r#"{"livekit":{"livekit_service_url":"https://jetons.exemple.fr"}}"#);
        let _ = std::fs::remove_dir_all(root);
    }
}
