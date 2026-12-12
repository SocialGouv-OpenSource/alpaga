//! Causerie : client desktop pour Tchap, à l'ergonomie de Mattermost.

mod matrix;
mod model;
mod storage;

use std::sync::Arc;

use matrix::MatrixService;
use model::{BrowseItem, NewChannel, RoomsUpdate, SessionState};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_deep_link::DeepLinkExt;

type Service<'a> = State<'a, Arc<MatrixService>>;

fn fail(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[tauri::command]
fn session_state(service: Service<'_>) -> SessionState {
    service.session_state()
}

#[tauri::command]
fn rooms_snapshot(service: Service<'_>) -> RoomsUpdate {
    service.rooms_snapshot()
}

#[tauri::command]
async fn login(service: Service<'_>, homeserver: String) -> Result<(), String> {
    service.inner().clone().login(homeserver).await.map_err(fail)
}

#[tauri::command]
fn cancel_login(service: Service<'_>) {
    service.cancel_login();
}

#[tauri::command]
async fn recover(service: Service<'_>, key: String) -> Result<(), String> {
    service.recover(key).await.map_err(fail)
}

#[tauri::command]
fn skip_recovery(service: Service<'_>) {
    service.skip_recovery();
}

#[tauri::command]
async fn verification_start(service: Service<'_>) -> Result<(), String> {
    service.inner().clone().verification_start().await.map_err(fail)
}

#[tauri::command]
async fn verification_confirm(service: Service<'_>) -> Result<(), String> {
    service.verification_confirm().await.map_err(fail)
}

#[tauri::command]
async fn verification_mismatch(service: Service<'_>) -> Result<(), String> {
    service.verification_mismatch().await.map_err(fail)
}

#[tauri::command]
async fn verification_cancel(service: Service<'_>) -> Result<(), String> {
    service.verification_cancel().await;
    Ok(())
}

#[tauri::command]
async fn logout(service: Service<'_>) -> Result<(), String> {
    service.inner().clone().logout().await.map_err(fail)
}

#[tauri::command]
async fn timeline_open(service: Service<'_>, room_id: String, thread_root: Option<String>) -> Result<(), String> {
    service.inner().clone().timeline_open(room_id, thread_root).await.map_err(fail)
}

#[tauri::command]
async fn timeline_close(service: Service<'_>, room_id: String, thread_root: Option<String>) -> Result<(), String> {
    service.timeline_close(room_id, thread_root).await;
    Ok(())
}

#[tauri::command]
async fn timeline_paginate(
    service: Service<'_>,
    room_id: String,
    thread_root: Option<String>,
) -> Result<bool, String> {
    service.inner().clone().timeline_paginate(room_id, thread_root).await.map_err(fail)
}

#[tauri::command]
async fn send_message(
    service: Service<'_>,
    room_id: String,
    thread_root: Option<String>,
    body: String,
) -> Result<(), String> {
    service.inner().clone().send_message(room_id, thread_root, body).await.map_err(fail)
}

#[tauri::command]
async fn toggle_reaction(
    service: Service<'_>,
    room_id: String,
    thread_root: Option<String>,
    event_id: String,
    key: String,
) -> Result<(), String> {
    service.inner().clone().toggle_reaction(room_id, thread_root, event_id, key).await.map_err(fail)
}

#[tauri::command]
async fn mark_read(service: Service<'_>, room_id: String) -> Result<(), String> {
    service.inner().clone().mark_read(room_id).await.map_err(fail)
}

#[tauri::command]
async fn browse(service: Service<'_>, space_id: String) -> Result<Vec<BrowseItem>, String> {
    service.browse(space_id).await.map_err(fail)
}

#[tauri::command]
async fn join(service: Service<'_>, room_id: String, via: Vec<String>) -> Result<(), String> {
    service.join(room_id, via).await.map_err(fail)
}

#[tauri::command]
async fn create_channel(service: Service<'_>, input: NewChannel) -> Result<String, String> {
    service.create_channel(input).await.map_err(fail)
}

#[tauri::command]
async fn leave(service: Service<'_>, room_id: String) -> Result<(), String> {
    service.leave(room_id).await.map_err(fail)
}

/// Remet la fenêtre au premier plan (retour du navigateur, second lancement).
fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("causerie_lib=info,matrix_sdk=warn")),
        )
        .init();

    let mut builder = tauri::Builder::default();
    // Une seule instance : un second lancement, ou sous Windows le lien de
    // retour de connexion, est transmis à l'instance déjà ouverte.
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| show_main(app)));
    }
    builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let service = Arc::new(MatrixService::new(app.handle().clone()));
            app.manage(service.clone());
            // Les installateurs déclarent le lien ; on le redéclare au lancement
            // pour une app copiée à la main ou lancée en développement.
            #[cfg(any(windows, target_os = "linux"))]
            if let Err(e) = app.deep_link().register_all() {
                tracing::warn!("déclaration du lien {}:// impossible : {e}", matrix::URL_SCHEME);
            }
            let links = service.clone();
            let handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    links.open_url(url);
                }
                show_main(&handle);
            });
            tauri::async_runtime::spawn(service.restore());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            session_state,
            rooms_snapshot,
            login,
            cancel_login,
            recover,
            skip_recovery,
            verification_start,
            verification_confirm,
            verification_mismatch,
            verification_cancel,
            logout,
            timeline_open,
            timeline_close,
            timeline_paginate,
            send_message,
            toggle_reaction,
            mark_read,
            browse,
            join,
            create_channel,
            leave,
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de l'application");
}
