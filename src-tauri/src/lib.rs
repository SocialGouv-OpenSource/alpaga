//! Alpaga : client desktop pour Tchap, à l'ergonomie de Mattermost.

#[cfg(target_os = "ios")]
mod app_group;
#[cfg(target_os = "macos")]
mod app_menu;
#[cfg(target_os = "ios")]
mod appearance;
#[cfg(desktop)]
mod appel;
mod autofill;
mod autostart;
mod autre_serveur;
// Mac : seulement pour ses tests, le Mac ayant la même marque de sauvegarde.
#[cfg(any(target_os = "ios", all(test, target_os = "macos")))]
mod backup;
mod browser;
mod capture;
mod coque;
mod digest_confirm;
mod essai_demarrage;
#[cfg(desktop)]
mod essai_relance;
mod heure_locale;
mod heures;
#[cfg(desktop)]
mod icons;
mod identite;
mod iterion;
#[cfg(test)]
mod journal_tests;
mod launches;
#[cfg(desktop)]
mod logs;
mod matrix;
mod media;
mod model;
mod navigation;
mod notifications;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod open_files;
mod parc;
mod rapports;
#[cfg(target_os = "ios")]
mod refresh;
mod sections;
#[cfg(target_os = "ios")]
mod share;
mod sound;
mod storage;
mod texte;
mod toast;
#[cfg(test)]
mod typographie_tests;
mod updates;
#[cfg(desktop)]
mod window_state;
mod zoom;

use std::{sync::Arc, time::Duration};

use launches::Launches;
use matrix::{MatrixService, compose::OutgoingMentions};
use model::{
    Account, BrowseItem, CreatedChannel, Members, NewChannel, NotifyMode, Person, RoomSettings, RoomsUpdate,
    SessionState, SharedRooms,
};
use notifications::{Alerts, NotificationPrefs};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_deep_link::DeepLinkExt;

type Service<'a> = State<'a, Arc<MatrixService>>;
type Notifications<'a> = State<'a, Arc<Alerts>>;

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

/// Ce que l'écran de connexion propose hors Tchap (#1179) : rien, sauf si le
/// fichier du poste le demande, ou dans une version d'essai.
#[tauri::command]
fn other_server(app: AppHandle) -> Option<autre_serveur::OtherServer> {
    autre_serveur::current(&app)
}

/// Connexion par mot de passe à un serveur hors Tchap (#1179).
#[tauri::command]
async fn login_password(
    app: AppHandle,
    service: Service<'_>,
    address: String,
    user: String,
    password: String,
) -> Result<(), String> {
    autre_serveur::require(autre_serveur::current(&app))?;
    service.inner().clone().login_password(address, user, password).await.map_err(fail)
}

/// Connexion par le navigateur à un serveur hors Tchap (#1856).
#[tauri::command]
async fn login_browser(app: AppHandle, service: Service<'_>, address: String) -> Result<(), String> {
    autre_serveur::require(autre_serveur::current(&app))?;
    service.inner().clone().login_browser(address).await.map_err(fail)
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

/// « Accepter » une demande partie d'un autre appareil (#1725).
#[tauri::command]
fn verification_accept(service: Service<'_>) -> Result<(), String> {
    service.verification_accept().map_err(fail)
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

/// « Quitter Alpaga », depuis le menu du compte ou Ctrl+Q (#557) : comme
/// l'icône de la zone de notification. Le canal ouvert est lu en sortant
/// (`RunEvent::Exit`).
/// Essai de démarrage (#816, #817) : l'app est-elle lancée pour lui ? La page
/// passe alors en mode démo (`essai_demarrage.rs`).
#[tauri::command]
fn startup_probe() -> bool {
    essai_demarrage::marker().is_some()
}

/// La page de l'essai de démarrage est prête : le résultat s'écrit, l'app se ferme.
#[tauri::command]
fn startup_probe_done(app: AppHandle, channels: u32, messages: u32) {
    // La fenêtre est-elle à l'écran ? Une page prête dans une fenêtre cachée n'est pas un démarrage réussi.
    let window = app.get_webview_window("main").is_some_and(|window| window.is_visible().unwrap_or(false));
    essai_demarrage::done(&app.package_info().version.to_string(), channels, messages, window);
}

/// Rapports d'erreur (`rapports.rs`, #1693) : ce que montre l'écran des réglages.
#[tauri::command(async)]
fn error_reports() -> rapports::Status {
    rapports::status()
}

/// L'agent accepte ou coupe les rapports d'erreur. Couper efface ceux qui attendent.
#[tauri::command(async)]
fn set_error_reports(send: bool) -> Result<rapports::Status, String> {
    rapports::choose(send).map_err(fail)
}

/// Une erreur de la page : son type et sa place, jamais son message. Faux si elle n'est
/// pas gardée (rapports éteints, déjà relevée, plafond atteint) : la page n'a rien à en faire.
#[tauri::command(async)]
fn report_page_error(app: AppHandle, error: rapports::PageError) -> bool {
    rapports::record_page(error, |name| {
        let path = format!("/assets/{name}");
        app.asset_resolver().iter().any(|(asset, _)| asset == path)
    })
}

/// Android : la page a planté (`MainActivity.onRenderProcessGone`, #1696). Le moteur, lui, n'a
/// pas bougé : il relève un code, sans rien recevoir d'autre. Le nom est celui que JNI cherche.
#[cfg(target_os = "android")]
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
extern "C" fn Java_fr_gouv_social_alpaga_MainActivity_pageCrashed(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
) {
    rapports::record(rapports::Kind::WebviewCrash);
}

/// Écran de secours, « Ouvrir quand même » (#1186, `launches.rs`) : la session
/// s'ouvre comme au lancement. Un second appel ne fait rien.
#[tauri::command]
fn session_open_anyway(app: AppHandle, launches: State<'_, Launches>, service: Service<'_>) {
    if launches.release() {
        tracing::info!("session ouverte à la demande");
        open_session(&app, service.inner().clone());
    }
}

/// Reprend la session. Au bout d'un temps de marche normale, l'ouverture s'est
/// bien passée (`launches.rs`).
fn open_session(app: &AppHandle, service: Arc<MatrixService>) {
    // Lu par l'essai de l'app construite (`outils/essai-ouvertures.sh`, #1189).
    tracing::info!("moteur lancé");
    tauri::async_runtime::spawn(service.restore());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(launches::STEADY).await;
        app.state::<Launches>().settle();
    });
}

/// La note de ce lancement (`launches.rs`). Rien dans une compilation de
/// développement, que l'on arrête et relance sans cesse.
fn launch_note(app: &AppHandle) -> Option<std::path::PathBuf> {
    if cfg!(debug_assertions) {
        return None;
    }
    app.path().app_data_dir().ok().map(|dir| dir.join(launches::FILE))
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

/// Aperçu d'un lien que l'utilisateur écrit (#16) : la page lue par le moteur,
/// avec ses garde-fous (`matrix/opengraph.rs`). Rien si elle n'en a pas.
#[tauri::command]
async fn link_preview(url: String) -> Result<Option<matrix::opengraph::PagePreview>, String> {
    matrix::opengraph::fetch(&url).await.map_err(fail)
}

#[tauri::command]
async fn logout(app: tauri::AppHandle, service: Service<'_>) -> Result<(), String> {
    // Tant qu'il y a une session : la page d'appel ne se ferme qu'après la déconnexion.
    #[cfg(desktop)]
    appel::hang_up(&app).await;
    #[cfg(not(desktop))]
    let _ = app;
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

/// Message vocal (#964) : l'agent vient de cliquer sur le micro ; la prochaine
/// demande de micro de la page passe, une fois (`capture.rs`).
#[tauri::command]
fn allow_microphone_once(app: AppHandle) {
    capture::allow_microphone_once();
    #[cfg(target_os = "macos")]
    capture::watch(&app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Message vocal (#964) : l'enregistrement est fini, envoyé ou jeté. Le micro est
/// refusé, et le moteur arrête aussitôt une capture restée ouverte (`capture.rs`).
#[tauri::command]
fn microphone_done(app: AppHandle) {
    capture::microphone_done();
    #[cfg(target_os = "macos")]
    capture::release(&app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Canal ouvert sur un message (#614) : résultat de recherche, lien ou citation.
#[tauri::command]
async fn timeline_focus(service: Service<'_>, room_id: String, event_id: String) -> Result<(), String> {
    // Le détail, en anglais, va au journal ; l'agent lit la raison.
    service.inner().clone().timeline_focus(room_id, event_id).await.map_err(|e| {
        tracing::warn!("aller au message : {e:#}");
        e.to_string()
    })
}

/// Le fil où est un message, pour un lien qui n'en dit rien (#1646).
#[tauri::command]
async fn thread_of(service: Service<'_>, room_id: String, event_id: String) -> Result<Option<String>, String> {
    service.thread_of(room_id, event_id).await.map_err(fail)
}

/// Aller à une date (#968) : le premier événement du salon à partir de `ts` (ms).
#[tauri::command]
async fn event_at(service: Service<'_>, room_id: String, ts: u64) -> Result<String, String> {
    service.event_at(room_id, ts).await.map_err(fail)
}

/// Canal ouvert sur un message (#614) : la suite, vers le dernier message.
#[tauri::command]
async fn timeline_paginate_forward(service: Service<'_>, room_id: String) -> Result<bool, String> {
    service.inner().clone().timeline_paginate_forward(room_id).await.map_err(fail)
}

#[tauri::command]
async fn timeline_paginate(service: Service<'_>, room_id: String, thread_root: Option<String>) -> Result<bool, String> {
    service.inner().clone().timeline_paginate(room_id, thread_root).await.map_err(fail)
}

#[tauri::command]
async fn poll_create(
    service: Service<'_>,
    room_id: String,
    question: String,
    answers: Vec<String>,
    disclosed: bool,
    max_selections: u64,
) -> Result<(), String> {
    service.inner().clone().poll_create(room_id, question, answers, disclosed, max_selections).await.map_err(fail)
}

#[tauri::command]
async fn poll_end(
    service: Service<'_>,
    room_id: String,
    thread_root: Option<String>,
    poll_id: String,
) -> Result<(), String> {
    service.inner().clone().poll_end(room_id, thread_root, poll_id).await.map_err(fail)
}

#[tauri::command]
async fn forward_message(
    service: Service<'_>,
    room_id: String,
    thread_root: Option<String>,
    event_id: String,
    to_room_id: String,
) -> Result<(), String> {
    service.inner().clone().forward_message(room_id, thread_root, event_id, to_room_id).await.map_err(fail)
}

/// Signale un message à la modération du serveur (#784).
#[tauri::command]
async fn report_message(service: Service<'_>, room_id: String, event_id: String, reason: String) -> Result<(), String> {
    service.report_message(room_id, event_id, reason).await.map_err(fail)
}

#[tauri::command]
async fn poll_vote(
    service: Service<'_>,
    room_id: String,
    thread_root: Option<String>,
    poll_id: String,
    answers: Vec<String>,
) -> Result<(), String> {
    service.inner().clone().poll_vote(room_id, thread_root, poll_id, answers).await.map_err(fail)
}

/// Fichiers d'un canal (#671) ; `more` : remonter une page d'historique de plus.
#[tauri::command]
async fn room_files(service: Service<'_>, room_id: String, more: bool) -> Result<model::RoomFiles, String> {
    service.inner().clone().room_files(room_id, more).await.map_err(fail)
}

/// « /me » (#742) : une action, à la troisième personne.
#[tauri::command]
async fn send_emote(
    service: Service<'_>,
    room_id: String,
    thread_root: Option<String>,
    body: String,
    mentions: Option<OutgoingMentions>,
) -> Result<(), String> {
    service.inner().clone().send_emote(room_id, thread_root, body, mentions).await.map_err(fail)
}

#[tauri::command]
async fn send_message(
    service: Service<'_>,
    room_id: String,
    thread_root: Option<String>,
    body: String,
    mentions: Option<OutgoingMentions>,
    link_previews: Option<Vec<matrix::previews::OutgoingPreview>>,
    reply_to: Option<String>,
) -> Result<(), String> {
    service
        .inner()
        .clone()
        .send_message(room_id, thread_root, body, mentions, link_previews.unwrap_or_default(), reply_to)
        .await
        .map_err(fail)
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

/// Verdict de l'antivirus de Tchap sur la pièce jointe d'un message.
#[tauri::command]
async fn media_scan(service: Service<'_>, event_id: String) -> Result<matrix::antivirus::Verdict, String> {
    service.inner().clone().media_scan(event_id).await.map_err(fail)
}

/// Hors Tchap (#1724) : la personne a cliqué pour avoir la pièce jointe d'un
/// message, que nul antivirus n'a analysée. Refusé sur Tchap.
#[tauri::command]
fn media_accept(service: Service<'_>, event_id: String) -> Result<matrix::antivirus::Verdict, String> {
    service.media_accept(event_id).map_err(fail)
}

/// Image entière d'un message, après le feu vert de l'antivirus, pour la
/// copier dans le presse-papiers. Octets bruts : la page reçoit un ArrayBuffer.
#[tauri::command]
async fn media_image(service: Service<'_>, event_id: String) -> Result<tauri::ipc::Response, String> {
    service.inner().clone().message_image(&event_id, true).await.map(tauri::ipc::Response::new).map_err(fail)
}

/// Son ou vidéo d'un message (#779), après le feu vert de l'antivirus, pour le
/// lire dans la conversation. Octets bruts : la page en fait un Blob, en mémoire.
#[tauri::command]
async fn media_play(service: Service<'_>, event_id: String) -> Result<tauri::ipc::Response, String> {
    service.inner().clone().media_play(event_id).await.map(tauri::ipc::Response::new).map_err(fail)
}

/// Enregistre la pièce jointe d'un message dans Téléchargements, après le feu
/// vert de l'antivirus ; rend le nom du fichier écrit.
#[tauri::command]
async fn media_save(service: Service<'_>, event_id: String) -> Result<String, String> {
    service.inner().clone().media_save(event_id).await.map_err(fail)
}

/// Plus grande pièce jointe que le serveur accepte, en octets.
#[tauri::command]
async fn media_upload_limit(service: Service<'_>) -> Result<u64, String> {
    service.upload_limit().await.map_err(fail)
}

/// Envoie un fichier joint (#146). Ses octets arrivent tels quels dans le corps
/// de la requête, sans passer par du JSON ; sa description, en JSON, dans
/// l'en-tête `alpaga-upload` (la page y échappe tout caractère non ASCII).
#[tauri::command]
async fn media_send(
    service: Service<'_>,
    request: tauri::ipc::Request<'_>,
) -> Result<matrix::uploads::SendOutcome, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("octets du fichier absents".into());
    };
    let upload = request
        .headers()
        .get("alpaga-upload")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| serde_json::from_str(value).ok())
        .ok_or("description du fichier absente")?;
    service.inner().clone().send_file(upload, bytes.clone()).await.map_err(fail)
}

/// Montre dans son dossier le fichier enregistré pour ce message. L'appel attend
/// le Finder, l'Explorateur ou D-Bus : il passe hors du fil principal, comme la
/// commande d'opener.
#[tauri::command]
async fn media_reveal(service: Service<'_>, event_id: String) -> Result<(), String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.media_reveal(event_id))
        .await
        .map_err(|e| fail(e.into()))?
        .map_err(fail)
}

/// Téléphone : dossier des copies à partager (#336), dans le cache de l'app,
/// hors des sauvegardes. Vidé au lancement, à la fin de la session (le moteur
/// le retient) et avant chaque nouvelle copie.
fn export_dir(app: &AppHandle) -> anyhow::Result<std::path::PathBuf> {
    Ok(app.path().app_cache_dir()?.join("partage"))
}

/// Android : copie déchiffrée de la pièce jointe d'un message (#336). La page
/// passe son chemin au pont de `MainActivity`, qui la partage ou l'enregistre
/// dans Téléchargements.
#[tauri::command]
async fn media_export(app: AppHandle, service: Service<'_>, event_id: String) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        let dir = export_dir(&app).map_err(fail)?;
        let path = service.inner().clone().media_export(event_id, &dir).await.map_err(fail)?;
        Ok(path.to_string_lossy().into_owned())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, service, event_id);
        Err("copie à partager réservée à Android".into())
    }
}

/// iPhone : la feuille de partage d'iOS pour la pièce jointe d'un message
/// (#336) : « Enregistrer l'image », « Enregistrer dans Fichiers », Mail…
#[tauri::command]
async fn media_share(app: AppHandle, service: Service<'_>, event_id: String) -> Result<(), String> {
    #[cfg(target_os = "ios")]
    {
        let dir = export_dir(&app).map_err(fail)?;
        let path = service.inner().clone().media_export(event_id, &dir).await.map_err(fail)?;
        share::present(&app, path).map_err(fail)
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (app, service, event_id);
        Err("feuille de partage réservée à l'iPhone".into())
    }
}

#[tauri::command]
async fn mark_read(service: Service<'_>, room_id: String, thread_root: Option<String>) -> Result<(), String> {
    service.inner().clone().mark_read(room_id, thread_root).await.map_err(fail)
}

#[tauri::command]
async fn pin_link(
    service: Service<'_>,
    room_id: String,
    url: String,
    title: Option<String>,
    replace: Option<String>,
) -> Result<String, String> {
    service.pin_link(room_id, url, title, replace).await.map_err(fail)
}

#[tauri::command]
async fn set_pinned(service: Service<'_>, room_id: String, event_id: String, pinned: bool) -> Result<(), String> {
    service.set_pinned(room_id, event_id, pinned).await.map_err(fail)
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
async fn create_channel(service: Service<'_>, input: NewChannel) -> Result<CreatedChannel, String> {
    service.create_channel(input).await.map_err(fail)
}

#[tauri::command]
async fn direct_room(service: Service<'_>, user_id: String) -> Result<Option<String>, String> {
    service.direct_room(user_id).await.map_err(fail)
}

#[tauri::command]
async fn group_room(service: Service<'_>, user_ids: Vec<String>) -> Result<Option<String>, String> {
    service.group_room(user_ids).await.map_err(fail)
}

#[tauri::command]
async fn mark_group(service: Service<'_>, room_id: String, user_ids: Vec<String>) -> Result<(), String> {
    service.mark_group(room_id, user_ids).await.map_err(fail)
}

#[tauri::command]
async fn start_direct(service: Service<'_>, user_id: String, body: String) -> Result<String, String> {
    service.inner().clone().start_direct(user_id, body).await.map_err(fail)
}

#[tauri::command]
async fn create_section(
    service: Service<'_>,
    name: String,
    team_id: Option<String>,
    room_ids: Vec<String>,
) -> Result<String, String> {
    service.create_section(name, team_id, room_ids).await.map_err(fail)
}

#[tauri::command]
async fn rename_section(service: Service<'_>, id: String, name: String) -> Result<(), String> {
    service.rename_section(id, name).await.map_err(fail)
}

#[tauri::command]
async fn delete_section(service: Service<'_>, id: String) -> Result<(), String> {
    service.delete_section(id).await.map_err(fail)
}

/// Ordre des équipes dans la colonne de gauche (#1816), gardé dans le compte.
#[tauri::command]
async fn set_team_order(service: Service<'_>, team_ids: Vec<String>) -> Result<(), String> {
    service.set_team_order(team_ids).await.map_err(fail)
}

#[tauri::command]
async fn set_section_order(service: Service<'_>, order: Vec<String>) -> Result<(), String> {
    service.set_section_order(order).await.map_err(fail)
}

#[tauri::command]
async fn set_channel_section(service: Service<'_>, room_id: String, target: String) -> Result<(), String> {
    service.set_channel_section(room_id, target).await.map_err(fail)
}

/// Masque une conversation privée de la liste, ou l'y remet (#1825).
#[tauri::command]
async fn set_conversation_hidden(service: Service<'_>, room_id: String, hidden: bool) -> Result<(), String> {
    service.set_conversation_hidden(room_id, hidden).await.map_err(fail)
}

#[tauri::command]
async fn set_notify_mode(service: Service<'_>, room_id: String, mode: Option<NotifyMode>) -> Result<bool, String> {
    service.set_notify_mode(room_id, mode).await.map_err(fail)
}

/// Mots-clés de notification du compte (#785).
#[tauri::command]
async fn notify_keywords(service: Service<'_>) -> Result<Vec<String>, String> {
    service.notify_keywords().await.map_err(fail)
}

#[tauri::command]
async fn add_notify_keyword(service: Service<'_>, keyword: String) -> Result<Vec<String>, String> {
    service.add_notify_keyword(keyword).await.map_err(fail)
}

#[tauri::command]
async fn remove_notify_keyword(service: Service<'_>, keyword: String) -> Result<Vec<String>, String> {
    service.remove_notify_keyword(keyword).await.map_err(fail)
}

#[tauri::command]
async fn set_room_mention_ignored(service: Service<'_>, room_id: String, ignored: bool) -> Result<(), String> {
    service.set_room_mention_ignored(room_id, ignored).await.map_err(fail)
}

#[tauri::command]
async fn members(service: Service<'_>, room_id: String) -> Result<Members, String> {
    service.members(room_id).await.map_err(fail)
}

#[tauri::command]
async fn search_people(service: Service<'_>, term: String) -> Result<Vec<Person>, String> {
    service.search_people(term).await.map_err(fail)
}

/// Membres des canaux donnés, d'après la base locale (#1582) : aucune requête.
#[tauri::command]
async fn known_people(service: Service<'_>, room_ids: Vec<String>) -> Result<Vec<Person>, String> {
    service.known_people(room_ids).await.map_err(fail)
}

/// Canaux en commun avec une personne (#1815) ; sans `ask`, aucune requête.
#[tauri::command]
async fn shared_rooms(
    service: Service<'_>,
    user_id: String,
    room_ids: Vec<String>,
    ask: bool,
) -> Result<SharedRooms, String> {
    service.shared_rooms(user_id, room_ids, ask).await.map_err(fail)
}

/// Personnes ignorées d'après la base locale (#1582) : aucune requête.
#[tauri::command]
async fn known_ignored(service: Service<'_>) -> Result<Vec<String>, String> {
    service.known_ignored().await.map_err(fail)
}

#[tauri::command]
async fn person_email(service: Service<'_>, user_id: String) -> Result<Option<String>, String> {
    service.person_email(user_id).await.map_err(fail)
}

#[tauri::command]
async fn invite(
    service: Service<'_>,
    room_id: String,
    user_id: Option<String>,
    email: Option<String>,
) -> Result<(), String> {
    service.invite(room_id, user_id, email).await.map_err(fail)
}

#[tauri::command]
async fn open_to_externals(service: Service<'_>, room_id: String) -> Result<(), String> {
    service.inner().clone().open_to_externals(room_id).await.map_err(fail)
}

#[tauri::command]
async fn set_role(service: Service<'_>, room_id: String, user_id: String, role: String) -> Result<(), String> {
    service.set_role(room_id, user_id, role).await.map_err(fail)
}

#[tauri::command]
async fn remove_member(service: Service<'_>, room_id: String, user_id: String) -> Result<(), String> {
    service.remove_member(room_id, user_id).await.map_err(fail)
}

#[tauri::command]
async fn room_settings(service: Service<'_>, room_id: String) -> Result<RoomSettings, String> {
    service.room_settings(room_id).await.map_err(fail)
}

#[tauri::command]
async fn update_room_settings(
    service: Service<'_>,
    room_id: String,
    name: String,
    topic: String,
) -> Result<(), String> {
    service.update_room_settings(room_id, name, topic).await.map_err(fail)
}

#[tauri::command]
async fn account(service: Service<'_>) -> Result<Account, String> {
    service.account().await.map_err(fail)
}

/// Photo déjà recadrée par l'interface (JPEG, PNG ou WebP).
#[tauri::command]
async fn set_avatar(service: Service<'_>, data: Vec<u8>, mime: String) -> Result<String, String> {
    service.set_avatar(data, mime).await.map_err(fail)
}

#[tauri::command]
async fn remove_avatar(service: Service<'_>) -> Result<(), String> {
    service.remove_avatar().await.map_err(fail)
}

#[tauri::command]
async fn set_red_list(service: Service<'_>, hidden: bool) -> Result<(), String> {
    service.set_red_list(hidden).await.map_err(fail)
}

/// Salon marqué non lu, ou rendu lu, à la main (#498).
#[tauri::command]
async fn set_marked_unread(service: Service<'_>, room_id: String, unread: bool) -> Result<(), String> {
    service.set_marked_unread(room_id, unread).await.map_err(fail)
}

/// Personnes ignorées par le compte (#783).
#[tauri::command]
async fn ignored_users(service: Service<'_>) -> Result<Vec<String>, String> {
    service.ignored_users().await.map_err(fail)
}

#[tauri::command]
async fn set_user_ignored(service: Service<'_>, user_id: String, ignored: bool) -> Result<Vec<String>, String> {
    service.set_user_ignored(user_id, ignored).await.map_err(fail)
}

#[tauri::command]
async fn leave(service: Service<'_>, room_id: String) -> Result<(), String> {
    service.leave(room_id).await.map_err(fail)
}

#[tauri::command]
async fn typing(service: Service<'_>, room_id: String, typing: bool) -> Result<(), String> {
    service.typing(room_id, typing).await.map_err(fail)
}

/// Les réglages des notifications, avec le son choisi pour les bannières (#993).
#[tauri::command]
fn notification_prefs(alerts: Notifications<'_>) -> notifications::PrefsView {
    alerts.prefs_view()
}

/// Les octets du son choisi pour les bannières, que la page joue (#993).
#[tauri::command]
async fn notification_sound(alerts: Notifications<'_>) -> Result<tauri::ipc::Response, String> {
    alerts.custom_sound().map(tauri::ipc::Response::new).map_err(fail)
}

/// Linux (#1293) : la page n'a pas pu jouer le son d'une bannière ; le journal
/// le dit, avec sa raison.
#[tauri::command]
fn notification_sound_failed(reason: String) {
    tracing::warn!("son de la bannière non joué par la page : {}", page_reason(&reason));
}

/// La raison donnée par la page, pour le journal : sans caractère de contrôle
/// ni du sens d'écriture, qui couperaient ou maquilleraient la ligne, et coupée
/// à 200 caractères.
fn page_reason(reason: &str) -> String {
    notifications::without_direction_controls(reason).chars().filter(|c| !c.is_control()).take(200).collect()
}

/// Retient le son choisi pour les bannières (#993). Ses octets arrivent tels
/// quels dans le corps de la requête ; son nom et son type, en JSON, dans
/// l'en-tête `alpaga-sound` (la page y échappe tout caractère non ASCII).
#[tauri::command]
async fn set_notification_sound(
    alerts: Notifications<'_>,
    request: tauri::ipc::Request<'_>,
) -> Result<notifications::PrefsView, String> {
    #[derive(serde::Deserialize)]
    struct Described {
        name: String,
        #[serde(rename = "type")]
        mime: String,
    }
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("octets du son absents".into());
    };
    let described: Described = request
        .headers()
        .get("alpaga-sound")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| serde_json::from_str(value).ok())
        .ok_or("nom et type du son absents")?;
    alerts.set_custom_sound(&described.name, &described.mime, bytes).map_err(fail)
}

/// Revient au son d'Alpaga pour les bannières (#993).
#[tauri::command]
async fn reset_notification_sound(alerts: Notifications<'_>) -> Result<notifications::PrefsView, String> {
    alerts.reset_custom_sound().map_err(fail)
}

#[tauri::command]
fn set_notification_prefs(alerts: Notifications<'_>, prefs: NotificationPrefs) {
    alerts.set_prefs(prefs);
}

/// « Ne pas déranger » en cours sur cet appareil (#645), ou rien.
#[tauri::command]
fn do_not_disturb(alerts: Notifications<'_>) -> Option<notifications::DoNotDisturb> {
    alerts.do_not_disturb()
}

#[tauri::command]
fn set_do_not_disturb(
    alerts: Notifications<'_>,
    quiet: Option<notifications::DoNotDisturb>,
) -> Option<notifications::DoNotDisturb> {
    alerts.set_do_not_disturb(quiet)
}

#[tauri::command]
fn test_notification(alerts: Notifications<'_>) {
    alerts.test();
}

/// Canal affiché à l'écran (aucun hors de la vue des canaux), et fil ouvert à côté.
#[tauri::command]
fn set_active_room(alerts: Notifications<'_>, room_id: Option<String>, thread: Option<notifications::OpenThread>) {
    alerts.set_active_room(room_id);
    alerts.set_active_thread(thread);
}

/// La fenêtre qui appelle suit le thème choisi dans Alpaga (`None` : celui
/// du système) : barre de titre de Windows, menus et boîtes du système ; sur
/// Mac, toute l'application ; sur iPhone, barre d'état et clavier. Android
/// règle sa barre d'état par son pont avec `MainActivity`. Une commande de
/// l'app, qui ne vise que l'appelant : la capacité de la fenêtre principale
/// n'a pas `set_theme`, qui viserait aussi une autre fenêtre (#1033).
#[tauri::command]
fn set_window_theme(window: tauri::Window, theme: Option<tauri::Theme>) -> Result<(), String> {
    #[cfg(target_os = "ios")]
    appearance::apply(window.app_handle(), theme);
    #[cfg(desktop)]
    window.set_theme(theme).map_err(|e| format!("thème de la fenêtre inchangé\u{a0}: {e}"))?;
    #[cfg(target_os = "android")]
    let _ = (window, theme);
    Ok(())
}

/// Windows et Linux : la taille du texte au clavier (Ctrl + = − 0) et à la
/// molette, comme le script de Tauri (`zoomHotkeysEnabled`), mais par une
/// commande de l'app qui ne règle que la fenêtre qui l'appelle
/// ([`zoom::window_zoom`]) (#1033).
#[cfg(all(desktop, not(target_os = "macos")))]
const ZOOM_KEYS: &str = include_str!("zoom-clavier.js");
/// Mac : seulement ⌘ Maj = et le « + » du pavé numérique, que le menu
/// Présentation ne prend pas (#1395).
#[cfg(target_os = "macos")]
const ZOOM_KEYS: &str = include_str!("zoom-clavier-mac.js");

/// Fenêtre principale, décrite dans tauri.conf.json avec `create: false` :
/// créée ici comme Tauri l'aurait fait, pour lui ajouter un gestionnaire. Sur
/// le bureau, elle reprend le titre de la page, qui dit l'écran affiché
/// (« #général – Alpaga ») : la barre des tâches, Alt+Tab, le menu Fenêtre et
/// les lecteurs d'écran le lisent (#206, RGAA 8.6).
fn main_window(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .ok_or("fenêtre «\u{a0}main\u{a0}» absente de tauri.conf.json")?;
    // Jamais hors de l'app (#364).
    let builder = navigation::guard(tauri::WebviewWindowBuilder::from_config(app, config)?, app);
    // Mac : la taille du texte passe par le menu Présentation (#636), qui a les
    // mêmes raccourcis, sauf ⌘ +. Le reste passe par `ZOOM_KEYS`.
    #[cfg(desktop)]
    let builder = builder.initialization_script(ZOOM_KEYS);
    #[cfg(desktop)]
    let builder = builder.on_document_title_changed(|window, title| {
        if let Err(e) = window.set_title(&window_title(&title)) {
            tracing::debug!("titre de la fenêtre inchangé : {e}");
        }
    });
    // Bureau : créée cachée. Le greffon lui rend sa taille et sa place pendant
    // `build` (#777, `window_state.rs`) ; elle s'affiche ensuite, sans passer
    // d'abord par le centre de l'écran. Ouvert à l'ouverture de session (#778),
    // Alpaga reste caché dans la barre des menus.
    #[cfg(desktop)]
    let builder = builder.visible(false);
    // Windows : créée avec le focus, la page le prend même dans une fenêtre
    // cachée (`MoveFocus`, wry), et ce que la personne tape ailleurs se perd
    // (#1380). `show_main` le lui donne quand la fenêtre s'ouvre.
    #[cfg(windows)]
    let builder = builder.focused(!autostart::at_login());
    let _window = builder.build()?;
    #[cfg(desktop)]
    if !autostart::at_login() {
        _window.show()?;
        let _ = _window.set_focus();
    }
    Ok(())
}

/// Titre de la fenêtre native : celui de la page (#231), sans les caractères
/// de contrôle du sens d'écriture (#360). Il contient le nom du salon ouvert,
/// choisi par un autre compte, et le système ne sait pas l'isoler du reste.
#[cfg(desktop)]
fn window_title(page_title: &str) -> String {
    notifications::without_direction_controls(page_title)
}

/// La raison d'un son non joué arrive de la page : le journal la garde sur
/// une ligne, sans contrôle, et bornée (#1293).
#[cfg(test)]
mod page_reason_tests {
    #[test]
    fn la_raison_venue_de_la_page_tient_sur_une_ligne_bornee() {
        assert_eq!(
            super::page_reason("NotAllowedError:\nplay()\r\u{1b}[31m refusé\u{202E}"),
            "NotAllowedError:play()[31m refusé"
        );
        let long = "é".repeat(250);
        assert_eq!(super::page_reason(&long), "é".repeat(200));
    }
}

#[cfg(all(test, desktop))]
mod tests {
    /// Un nom de salon qui contient des caractères de contrôle du sens
    /// d'écriture n'en garde aucun dans le titre de la fenêtre (#360). Le
    /// titre de la page est « <écran> – Alpaga » (`pageTitle`, `src/lib/a11y.ts`).
    #[test]
    fn titre_de_la_fenetre_sans_controles_du_sens_d_ecriture() {
        assert_eq!(super::window_title("\u{202E}canal-projet\u{2069} – Alpaga"), "canal-projet – Alpaga");
        assert_eq!(super::window_title("\u{200F}\u{2067}فريق العمل\u{2069} – Alpaga"), "فريق العمل – Alpaga");
        assert_eq!(super::window_title("Alpaga"), "Alpaga");
    }
}

/// Remet la fenêtre au premier plan (retour du navigateur, second lancement,
/// clic sur une notification ou sur l'icône de la barre des menus).
pub(crate) fn show_main(app: &AppHandle) {
    // Téléphone : le système ramène lui-même l'app au premier plan.
    #[cfg(mobile)]
    let _ = app;
    #[cfg(desktop)]
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        #[cfg(target_os = "linux")]
        if let Err(e) = app.run_on_main_thread(move || raise_on_x11(&window)) {
            tracing::warn!("fenêtre pas remise au premier plan : {e}");
        }
    }
}

/// Linux, X11 : affiche la fenêtre et l'active avec l'heure du serveur X, sur
/// le fil principal (#1291). Un gestionnaire de fenêtres qui empêche le vol
/// de focus, comme Muffin sous Cinnamon, compare l'heure d'une fenêtre qui
/// s'affiche ou demande le focus à celle du dernier geste dans une autre
/// fenêtre : plus ancienne, elle reste dessous. Or `set_focus` (tao) passe
/// l'horodatage 0, que GTK remplace par l'heure du dernier geste dans Alpaga ;
/// un clic sur l'icône de la zone de notification arrive par D-Bus, sans
/// événement GTK, et ne la rafraîchit pas. D'où, dans cet ordre :
/// - l'heure du serveur posée comme heure du dernier geste sur la fenêtre,
///   avant de l'afficher : Muffin la lit à l'affichage ;
/// - la fenêtre affichée, puis activée et remontée : cachée,
///   `present_with_time` ne fait que l'afficher, sans transmettre l'heure.
///
/// Sous Wayland, la fenêtre n'est pas une fenêtre X11 : `set_focus` fait ce
/// que permet le compositeur.
#[cfg(target_os = "linux")]
fn raise_on_x11(window: &tauri::WebviewWindow) {
    use gtk::prelude::*;
    let gtk_window = match window.gtk_window() {
        Ok(gtk_window) => gtk_window,
        Err(e) => {
            tracing::warn!("fenêtre GTK introuvable, pas de premier plan : {e}");
            return;
        }
    };
    if gtk_window.window().is_none() {
        gtk_window.realize();
    }
    let Some(surface) = gtk_window.window() else {
        tracing::warn!("fenêtre GTK sans fenêtre GDK, pas de premier plan");
        return;
    };
    let Ok(x11) = surface.downcast::<gdkx11::X11Window>() else { return };
    let now = gdkx11::x11_get_server_time(&x11);
    x11.set_user_time(now);
    gtk_window.deiconify();
    gtk_window.show_all();
    gtk_window.present_with_time(now);
    // Muffin active sans remonter quand « remonter au clic » est décoché :
    // la fenêtre déjà à l'écran, derrière une autre, resterait dessous.
    x11.upcast_ref::<gtk::gdk::Window>().raise();
}

/// Range la fenêtre sans quitter : Alpaga continue de prévenir des nouveaux
/// messages (bouton de fermeture, clic sur l'icône de la zone de notification).
fn hide_main(app: &AppHandle) {
    #[cfg(desktop)]
    window_state::save(app);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    app.state::<Arc<Alerts>>().closed_to_background();
    advance_read_markers(app);
}

/// Clic sur l'icône près de l'horloge (Windows) ou dans la zone de
/// notification (Linux) : ouvre la fenêtre, ou la range si elle est à l'écran.
#[cfg(all(desktop, not(target_os = "macos")))]
pub(crate) fn toggle_main(app: &AppHandle) {
    let on_screen = app
        .get_webview_window("main")
        .is_some_and(|window| window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false));
    if on_screen { hide_main(app) } else { show_main(app) }
}

/// Android : reqwest vérifie les certificats avec `rustls-platform-verifier`,
/// qui interroge le système en Java. Il doit connaître la machine virtuelle et
/// le contexte de l'app avant la première connexion ; sans quoi la connexion
/// au serveur échoue. Le composant Java est ajouté par Gradle
/// (`org.rustls:rustls-platform-verifier`, dans `gen/android/app/build.gradle.kts`).
#[cfg(target_os = "android")]
fn init_android_tls() {
    let ctx = ndk_context::android_context();
    // SAFETY : tao a rempli ndk-context au lancement de l'activité, avec la
    // machine virtuelle et une référence globale au contexte de l'application,
    // valables tant que le processus vit. `JObject` ne libère pas la référence.
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
    let result = vm.attach_current_thread(|env| {
        let context = unsafe { jni::objects::JObject::from_raw(env, ctx.context().cast()) };
        rustls_platform_verifier::android::init_with_env(env, context)
    });
    if let Err(e) = result {
        tracing::error!("vérification des certificats indisponible : {e}");
    }
}

/// Sous Linux, le rendu DMA-BUF de WebKitGTK fuit environ cinq descripteurs `sync_file` par
/// caractère saisi sous X11 avec un pilote NVIDIA ; vers 190 caractères, le processus WebKit
/// atteint sa limite de descripteurs et la fenêtre gèle (#759). Le couper avant la création de
/// la fenêtre, pour l'AppImage comme pour le .deb.
#[cfg(target_os = "linux")]
fn desactiver_dmabuf_webkit() {
    // SAFETY: appelée à l'entrée de `run`, avant la création des fils de Tauri et de WebKit.
    unsafe {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

/// Les fils du moteur sur le bureau, avec une pile de 8 Mio au lieu de 2 : une
/// marge pour les bibliothèques. Le système n'attribue que la mémoire utilisée.
/// Pas au téléphone, où l'adressage et le cycle de vie de l'app diffèrent. À
/// appeler avant tout usage du moteur.
#[cfg(desktop)]
fn engine_threads() {
    match tokio::runtime::Builder::new_multi_thread().enable_all().thread_stack_size(8 << 20).build() {
        // Gardé jusqu'à la fin de l'app, comme celui de Tauri.
        Ok(runtime) => tauri::async_runtime::set(Box::leak(Box::new(runtime)).handle().clone()),
        // Tauri crée alors le sien.
        Err(e) => eprintln!("fils du moteur avec la pile par défaut\u{a0}: {e}"),
    }
}

/// Ce que le journal garde, sans `RUST_LOG`. La réindexation des messages de l'appareil (#1068) :
/// ses durées, sans identifiant. Rien du pilote de widget : ses erreurs citent ce que la page
/// d'appel lui a écrit (#1161).
const JOURNAL_PAR_DEFAUT: &str =
    "alpaga_lib=info,matrix_sdk=warn,matrix_sdk::widget=off,matrix_sdk::event_cache::search_backfill=info";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Avant d'ouvrir quoi que ce soit : la limite des fichiers ouverts (#858).
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let open_files = open_files::raise();
    #[cfg(target_os = "linux")]
    desactiver_dmabuf_webkit();
    #[cfg(desktop)]
    engine_threads();
    // Origine des durées du démarrage, dans le journal (#703).
    matrix::startup::launched();
    // Essai de démarrage (#816, #817) : sa durée part d'ici.
    essai_demarrage::marker();
    // Niveau par défaut des journaux, que la variable RUST_LOG remplace.
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(JOURNAL_PAR_DEFAUT));
    // iPhone : la sortie standard va dans le journal du système.
    #[cfg(target_os = "ios")]
    tracing_subscriber::fmt().with_env_filter(filter).init();
    // Android : la sortie standard n'est lue par personne ; les journaux vont dans logcat.
    #[cfg(target_os = "android")]
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(paranoid_android::AndroidLogMakeWriter::new("alpaga".into()))
        .init();

    #[cfg_attr(mobile, allow(unused_mut))]
    let mut builder = tauri::Builder::default();
    // Une seule instance : un second lancement, ou sous Windows le lien de
    // retour de connexion, est transmis à l'instance déjà ouverte.
    #[cfg(desktop)]
    {
        // Pas pendant l'essai de démarrage (#816) : il ne doit jamais se terminer en
        // ramenant devant une app déjà ouverte.
        if essai_demarrage::marker().is_none() {
            builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| show_main(app)));
        }
        // Mise à jour de l'app (#10), par le moteur seulement (`updates.rs`) :
        // aucune permission ne l'ouvre à l'interface.
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build()).manage(updates::Pending::default());
        // La fenêtre rouvre à sa taille et à sa place (#777).
        builder = builder.plugin(window_state::plugin());
        // Ouvrir Alpaga à l'ouverture de session, au choix (#778).
        builder = builder.plugin(autostart::plugin());
    }
    // Mac : la barre des menus en français, et ses raccourcis (#636).
    #[cfg(target_os = "macos")]
    {
        builder = builder.menu(app_menu::build).on_menu_event(app_menu::on_event);
    }
    builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        // La confirmation de l'adresse de la synthèse, réservée à sa fenêtre (#1033).
        .plugin(digest_confirm::plugin())
        .register_asynchronous_uri_scheme_protocol(media::SCHEME, media::handle)
        .setup(move |app| {
            // Bureau : la sortie standard, et un fichier dans le dossier des
            // journaux de l'app, connu seulement ici (#345, `logs.rs`).
            // Essai de démarrage (#816, #817) : rien dans les dossiers de l'app, ni journal
            // ni ménage ; la sortie standard suffit.
            let probing = essai_demarrage::marker().is_some();
            #[cfg(desktop)]
            logs::init(filter, if probing { None } else { app.path().app_log_dir().ok() });
            // Rapports d'erreur (#1693) : éteints sans adresse de serveur à la construction.
            if !probing && let Ok(dir) = app.path().app_data_dir() {
                rapports::start(&dir);
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            open_files.log();
            // Les installateurs des mises à jour précédentes, laissés dans le dossier temporaire (#747).
            #[cfg(desktop)]
            if !probing {
                let name = app.package_info().name.clone();
                std::thread::spawn(move || updates::clear_leftovers(&name));
            }
            // Ce lancement est noté avant la fenêtre et la session (#1186, `launches.rs`).
            let note = if probing { None } else { launch_note(app.handle()) };
            let launches = Launches::begin(note, &app.package_info().version.to_string());
            let held = launches.held();
            // Au téléphone, il compte quand l'app arrive au premier plan (#1187).
            #[cfg(desktop)]
            launches.count();
            app.manage(launches);
            #[cfg(target_os = "ios")]
            {
                let app = app.handle().clone();
                refresh::on_active(move || app.state::<Launches>().count());
            }
            main_window(app.handle())?;
            // Les mots tapés que WebView2 avait gardés (#1129). Pas pendant l'essai de
            // démarrage, qui n'écrit rien dans les dossiers de l'app.
            #[cfg(windows)]
            if !probing {
                autofill::clear_once(app.handle());
            }
            let alerts = Arc::new(Alerts::new(app.handle().clone()));
            app.manage(alerts.clone());
            alerts.listen_clicks();
            #[cfg(desktop)]
            if let Err(e) = notifications::tray(app.handle()) {
                tracing::warn!("icône de la barre des menus indisponible : {e}");
            }
            // Android : la session est chiffrée dans le dossier privé de l'app,
            // et les certificats des serveurs sont vérifiés par le système.
            #[cfg(target_os = "android")]
            {
                storage::set_dir(app.path().app_data_dir()?);
                init_android_tls();
            }
            let service = Arc::new(MatrixService::new(app.handle().clone(), alerts));
            app.manage(service.clone());
            // Téléphone : une copie partagée avant ce lancement ne sert plus (#336).
            if let Ok(dir) = export_dir(app.handle()) {
                matrix::antivirus::clear_exports(&dir);
            }
            // iPhone : iOS réveillera l'app de temps en temps pour les nouveaux messages.
            #[cfg(target_os = "ios")]
            refresh::register(app.handle());
            // Les installateurs déclarent le lien ; on le redéclare au lancement
            // pour une app copiée à la main ou lancée en développement.
            // Pas pendant l'essai de démarrage : il ne change rien aux réglages du système.
            #[cfg(any(windows, target_os = "linux"))]
            if !probing && let Err(e) = app.deep_link().register_all() {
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
            // Essai de démarrage (#816, #817) : aucune session relue, ni trousseau ni
            // réseau ; la page passe en démo, et l'app se ferme d'elle-même.
            if probing {
                tracing::info!("essai de démarrage : mode démo, sans session");
                essai_demarrage::watch(app.package_info().version.to_string());
                return Ok(());
            }
            // Plusieurs ouvertures mal finies (#1186) : le moteur attend, et la fenêtre se montre
            // pour le dire, même quand le système a ouvert Alpaga.
            if held {
                service.wait_for_choice();
                show_main(app.handle());
            } else {
                open_session(app.handle(), service);
            }
            // Essai de la relance (#1901) : rien, hors de la CI.
            #[cfg(desktop)]
            essai_relance::watch(app.handle());
            Ok(())
        })
        // Fermer la fenêtre ne quitte pas Alpaga : il continue de prévenir.
        // On le quitte par le menu (⌘Q) ou par l'icône de la barre des menus.
        .on_window_event(|window, event| {
            coque::on_window_event(window, event);
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                api.prevent_close();
                hide_main(window.app_handle());
            }
            // Android : l'app est devant l'agent, ce lancement compte (#1187). Pour
            // l'iPhone, voir `refresh::on_active`.
            #[cfg(target_os = "android")]
            if let tauri::WindowEvent::Focused(true) = event {
                window.state::<Launches>().count();
            }
            // Téléphone : en arrière-plan (Android onPause, iOS), le canal
            // ouvert est lu jusqu'ici (#390). Une fermeture par le système n'est
            // alors plus une ouverture mal finie (#1187).
            #[cfg(mobile)]
            if let tauri::WindowEvent::Suspended = event {
                window.state::<Launches>().settle();
                advance_read_markers(window.app_handle());
            }
            // iPhone : en arrière-plan, ce qui précède est vu ; les messages
            // suivants attendent un réveil (`refresh.rs`).
            #[cfg(target_os = "ios")]
            if let tauri::WindowEvent::Suspended = event {
                window.state::<Arc<Alerts>>().mark_seen();
                refresh::schedule();
            }
        })
        .invoke_handler(tauri::generate_handler![
            coque::coque_reglages,
            coque::coque_regler,
            coque::coque_ouvrir,
            coque::coque_etat,
            coque::coque_placer,
            coque::coque_activer,
            coque::coque_entrer,
            coque::coque_fermer,
            coque::coque_epingler,
            coque::coque_agir,
            #[cfg(desktop)]
            appel::call_join,
            #[cfg(desktop)]
            appel::call_hang_up,
            #[cfg(desktop)]
            appel::call_current,
            session_state,
            session_open_anyway,
            rooms_snapshot,
            login,
            other_server,
            login_password,
            login_browser,
            cancel_login,
            recover,
            skip_recovery,
            verification_start,
            verification_accept,
            verification_confirm,
            verification_mismatch,
            verification_cancel,
            logout,
            link_preview,
            quit,
            error_reports,
            set_error_reports,
            report_page_error,
            startup_probe,
            startup_probe_done,
            timeline_open,
            timeline_close,
            timeline_paginate,
            timeline_focus,
            event_at,
            thread_of,
            allow_microphone_once,
            microphone_done,
            timeline_paginate_forward,
            send_message,
            send_emote,
            room_files,
            forward_message,
            report_message,
            poll_vote,
            poll_create,
            poll_end,
            toggle_reaction,
            media_scan,
            media_accept,
            media_image,
            media_play,
            media_save,
            media_export,
            media_share,
            media_reveal,
            media_upload_limit,
            media_send,
            mark_read,
            set_marked_unread,
            pin_link,
            set_pinned,
            browse,
            join,
            create_channel,
            direct_room,
            group_room,
            mark_group,
            start_direct,
            create_section,
            rename_section,
            delete_section,
            set_section_order,
            set_team_order,
            set_channel_section,
            set_conversation_hidden,
            set_notify_mode,
            set_room_mention_ignored,
            notify_keywords,
            add_notify_keyword,
            remove_notify_keyword,
            members,
            search_people,
            known_people,
            shared_rooms,
            known_ignored,
            person_email,
            invite,
            open_to_externals,
            set_role,
            remove_member,
            room_settings,
            update_room_settings,
            leave,
            ignored_users,
            set_user_ignored,
            typing,
            account,
            set_avatar,
            remove_avatar,
            set_red_list,
            notification_prefs,
            set_notification_prefs,
            notification_sound,
            notification_sound_failed,
            set_notification_sound,
            reset_notification_sound,
            do_not_disturb,
            set_do_not_disturb,
            test_notification,
            set_active_room,
            set_window_theme,
            zoom::window_zoom,
            navigation::open_link,
            updates::update_check,
            updates::update_install,
            updates::update_mode,
            iterion::iterion_state,
            iterion::iterion_install,
            autostart::autostart_enabled,
            autostart::set_autostart,
            matrix::followed::thread_follows,
            matrix::followed::thread_follow,
            matrix::threads::threads_participated,
            matrix::threads::threads_all,
            matrix::threads::threads_refresh,
            matrix::drafts::draft_load,
            matrix::drafts::draft_save,
            matrix::drafts::direct_drafts,
            matrix::drafts::direct_draft_save,
            matrix::digest::digest_state,
            matrix::digest::digest_configure,
            matrix::digest::digest_request_key,
            matrix::digest::digest_disable,
            matrix::digest::digest_seen,
            matrix::digest::digest_run_now,
            matrix::digest::digest_preview,
            matrix::digest::digest_models,
            matrix::digest::digest_room_include,
            matrix::digest::digest_room_dismiss,
            matrix::edits::message_edit,
            matrix::edits::message_redact,
            matrix::unsent::message_resend,
            matrix::unsent::message_discard,
            matrix::edits::room_rights,
            matrix::history::message_versions,
            matrix::linked::linked_message,
            matrix::search::search_messages,
            matrix::search::search_index_state,
            matrix::mentions::mentions_list,
            matrix::pushers::pushers_list,
            matrix::reminders::reminders_list,
            matrix::reminders::reminder_add,
            matrix::reminders::reminder_remove,
            matrix::scheduled::scheduled_list,
            matrix::scheduled::scheduled_add,
            matrix::scheduled::scheduled_remove,
            matrix::scheduled::scheduled_send_now,
            matrix::saved::saved_list,
            matrix::saved::saved_add,
            matrix::saved::saved_remove,
            matrix::saved::saved_import,
        ])
        .build(tauri::generate_context!())
        .expect("erreur au lancement de l'application")
        .run(|_app, _event| {
            // En quittant Alpaga, le canal ouvert est lu jusqu'ici (#390) : deux
            // secondes au plus, pour ne pas retenir la sortie sans réseau.
            if let tauri::RunEvent::Exit = _event {
                // Une sortie normale n'est pas une ouverture mal finie (#1186).
                if let Some(launches) = _app.try_state::<Launches>() {
                    launches.settle();
                }
                coque::on_exit(_app);
                let service = _app.state::<Arc<MatrixService>>().inner().clone();
                tauri::async_runtime::block_on(async move {
                    // Bureau : iterion, s'il écrit une synthèse, est arrêté d'abord
                    // (#1021). Il tient la clé du service dans son environnement.
                    #[cfg(desktop)]
                    service.digest_quit().await;
                    let _ = tokio::time::timeout(Duration::from_secs(2), service.advance_read_markers()).await;
                    // Essai de la relance (#1901) : rien, hors de la CI.
                    #[cfg(desktop)]
                    essai_relance::silent_server().await;
                });
                // Après une mise à jour, une seule relance (#1899).
                #[cfg(desktop)]
                updates::quitting();
            }
            // Mac : un clic sur l'icône du Dock rouvre la fenêtre fermée.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show_main(_app);
            }
            // Téléphone : au retour au premier plan, la synchronisation reprend.
            #[cfg(mobile)]
            if let tauri::RunEvent::Resumed = _event {
                let service = _app.state::<Arc<MatrixService>>().inner().clone();
                tauri::async_runtime::spawn(async move { service.resume_sync().await });
            }
            // Android : retiré des apps récentes, Alpaga garde son moteur tant que
            // le service de premier plan tourne (`SyncService.kt`, #205) : la
            // synchronisation et les notifications continuent. À la réouverture,
            // une nouvelle fenêtre se rattache à la nouvelle activité.
            #[cfg(target_os = "android")]
            match _event {
                tauri::RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
                tauri::RunEvent::ActivityRequested { activity_id, .. } => reopen_main(_app, activity_id),
                _ => {}
            }
        });
}

/// Les canaux ouverts : leur dernière position lue avance (#390), sans attendre.
fn advance_read_markers(app: &AppHandle) {
    let service = app.state::<Arc<MatrixService>>().inner().clone();
    tauri::async_runtime::spawn(async move { service.advance_read_markers().await });
}

/// Android : fenêtre principale recréée pour une activité ouverte alors que le
/// moteur tournait encore.
#[cfg(target_os = "android")]
fn reopen_main(app: &AppHandle, activity_id: i32) {
    let Some(config) = app.config().app.windows.iter().find(|window| window.label == "main").cloned() else {
        return;
    };
    let window = tauri::WebviewWindowBuilder::from_config(app, &config)
        .and_then(|builder| navigation::guard(builder, app).activity_id(activity_id).build());
    if let Err(e) = window {
        tracing::warn!("fenêtre non recréée : {e}");
    }
}
