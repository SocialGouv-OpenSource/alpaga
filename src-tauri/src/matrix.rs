//! Moteur Matrix : connexion (SSO du serveur d'authentification Tchap),
//! synchronisation (sliding sync), salons regroupés par espace, timelines et
//! fils de discussion. Tout passe par matrix-rust-sdk, le moteur de l'appli
//! mobile Tchap.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        Arc, Mutex as StdMutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use futures_util::{Stream, StreamExt, pin_mut};
use matrix_sdk::{
    Client, Room, RoomState, SessionChange, ThreadingSupport,
    encryption::{
        BackupDownloadStrategy, EncryptionSettings, VerificationState,
        backups::BackupState,
        recovery::RecoveryState,
        verification::{
            CancelInfo, SasState, SasVerification, Verification, VerificationRequest,
            VerificationRequestState,
        },
    },
    ruma::{
        EventEncryptionAlgorithm, EventId, OwnedServerName, RoomId, RoomOrAliasId, RoomVersionId, ServerName,
        UserId,
        api::client::{
            discovery::get_capabilities,
            receipt::create_receipt::v3::ReceiptType,
            room::create_room::{self, v3::RoomPreset},
            state::get_state_event_for_key,
        },
        events::{
            InitialStateEvent, StateEventType,
            key::verification::{VerificationMethod, cancel::CancelCode},
            room::{
                encryption::RoomEncryptionEventContent,
                history_visibility::{HistoryVisibility, RoomHistoryVisibilityEventContent},
                join_rules::{AllowRule, JoinRule, RoomJoinRulesEventContent},
                message::{MessageType, RoomMessageEventContent},
            },
            space::{child::SpaceChildEventContent, parent::SpaceParentEventContent},
        },
        room::{JoinRuleSummary, RoomType},
        serde::Raw,
    },
    utils::UrlOrQuery,
};
use matrix_sdk_ui::{
    eyeball_im::Vector,
    room_list_service::{RoomListItem, filters::new_filter_non_left},
    spaces::{SpaceService, room_list::SpaceRoomListPaginationState},
    sync_service::SyncService,
    timeline::{
        EventSendState, EventTimelineItem, MembershipChange, MsgLikeKind, Profile, RoomExt,
        Timeline, TimelineDetails, TimelineEventItemId, TimelineFocus, TimelineItem,
        TimelineItemContent, VirtualTimelineItem,
    },
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{Mutex as AsyncMutex, Notify, oneshot};
use url::Url;

use crate::{
    model::*,
    storage::{self, StoredSession},
};

/// Schéma d'URL de l'application. À la fin de la connexion, le navigateur
/// renvoie vers `fr.gouv.social.causerie://sso?…`, comme l'appli Tchap de
/// bureau le fait avec son propre schéma. Le pare-feu de Tchap refuse les
/// retours vers une adresse locale (`http://127.0.0.1`).
pub const URL_SCHEME: &str = "fr.gouv.social.causerie";

/// Nombre maximal de salons suivis dans la liste (largement au-dessus d'un
/// usage normal).
const ROOM_LIMIT: usize = 5000;

/// Événement d'état Tchap qui dit si les externes sont autorisés.
const ACCESS_RULES_EVENT: &str = "im.vector.room.access_rules";

struct TimelineHandle {
    timeline: Arc<Timeline>,
    task: tauri::async_runtime::JoinHandle<()>,
}

struct Active {
    client: Client,
    sync: Arc<SyncService>,
    spaces: Arc<SpaceService>,
    tasks: Vec<tauri::async_runtime::JoinHandle<()>>,
    timelines: HashMap<String, TimelineHandle>,
    store_dir: PathBuf,
}

/// Connexion qui attend le retour du navigateur.
struct SsoWait {
    /// Valeur aléatoire que le serveur recopie dans le lien de retour. Un lien
    /// qui ne la porte pas ne vient pas de cette connexion : il est ignoré.
    state: String,
    callback: oneshot::Sender<Url>,
}

/// Étapes successives d'une comparaison d'emojis.
type SasChanges = Pin<Box<dyn Stream<Item = SasState> + Send>>;

/// Vérification en cours depuis un autre appareil.
#[derive(Default)]
struct Verifying {
    request: Option<VerificationRequest>,
    sas: Option<SasVerification>,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
}

#[derive(Clone)]
struct Me {
    user_id: String,
    display_name: String,
}

pub struct MatrixService {
    app: AppHandle,
    state: StdMutex<SessionState>,
    active: AsyncMutex<Option<Active>>,
    me: StdMutex<Option<Me>>,
    login_cancel: StdMutex<Option<Arc<Notify>>>,
    sso_wait: StdMutex<Option<SsoWait>>,
    rooms: StdMutex<RoomsUpdate>,
    access_rules: StdMutex<HashMap<String, Option<bool>>>,
    stop_asking_recovery: AtomicBool,
    /// Session vérifiée ici (clé ou emojis) : elle reste affichée comme
    /// vérifiée le temps que le serveur diffuse les signatures.
    verified_here: AtomicBool,
    verifying: StdMutex<Verifying>,
    /// Pendant une vérification par emojis, l'état de session ne bouge pas.
    verification_busy: AtomicBool,
}

impl MatrixService {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            state: StdMutex::new(SessionState::Loading),
            active: AsyncMutex::new(None),
            me: StdMutex::new(None),
            login_cancel: StdMutex::new(None),
            sso_wait: StdMutex::new(None),
            rooms: StdMutex::new(RoomsUpdate::default()),
            access_rules: StdMutex::new(HashMap::new()),
            stop_asking_recovery: AtomicBool::new(false),
            verified_here: AtomicBool::new(false),
            verifying: StdMutex::new(Verifying::default()),
            verification_busy: AtomicBool::new(false),
        }
    }

    // ---------------------------------------------------------------- session

    fn set_state(&self, state: SessionState) {
        *self.state.lock().unwrap() = state.clone();
        let _ = self.app.emit("session", state);
    }

    pub fn session_state(&self) -> SessionState {
        self.state.lock().unwrap().clone()
    }

    pub fn rooms_snapshot(&self) -> RoomsUpdate {
        self.rooms.lock().unwrap().clone()
    }

    fn stores_root(&self) -> Result<PathBuf> {
        Ok(self.app.path().app_data_dir().context("dossier de données introuvable")?.join("stores"))
    }

    async fn build_client(homeserver: &str, dir: &Path, passphrase: &str) -> Result<Client> {
        std::fs::create_dir_all(dir).context("création de la base locale")?;
        Client::builder()
            .homeserver_url(homeserver)
            .sqlite_store(dir, Some(passphrase))
            .with_encryption_settings(EncryptionSettings {
                auto_enable_cross_signing: false,
                backup_download_strategy: BackupDownloadStrategy::AfterDecryptionFailure,
                auto_enable_backups: false,
            })
            .with_threading_support(ThreadingSupport::Enabled { with_subscriptions: false })
            .build()
            .await
            .context("création du client Matrix")
    }

    /// Au démarrage : reprend la session enregistrée, s'il y en a une.
    pub async fn restore(self: Arc<Self>) {
        self.set_state(SessionState::Loading);
        let stored = match storage::load() {
            Ok(Some(stored)) => stored,
            Ok(None) => {
                self.cleanup_stores(None);
                self.set_state(SessionState::LoggedOut { error: None });
                return;
            }
            Err(e) => {
                tracing::warn!("trousseau illisible : {e:#}");
                self.set_state(SessionState::LoggedOut {
                    error: Some(format!("Impossible de lire le trousseau : {e}")),
                });
                return;
            }
        };
        self.cleanup_stores(Some(&stored.store_id));
        if let Err(e) = self.clone().resume(stored).await {
            tracing::warn!("reprise de session impossible : {e:#}");
            storage::clear();
            self.set_state(SessionState::LoggedOut {
                error: Some("Votre session a expiré. Reconnectez-vous.".into()),
            });
        }
    }

    /// Supprime les bases locales orphelines (anciennes sessions).
    fn cleanup_stores(&self, keep: Option<&str>) {
        let Ok(root) = self.stores_root() else { return };
        let Ok(entries) = std::fs::read_dir(&root) else { return };
        for entry in entries.flatten() {
            if keep != Some(entry.file_name().to_string_lossy().as_ref()) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    async fn resume(self: Arc<Self>, stored: StoredSession) -> Result<()> {
        let dir = self.stores_root()?.join(&stored.store_id);
        let client = Self::build_client(&stored.homeserver, &dir, &stored.passphrase).await?;
        client.restore_session(stored.session.clone()).await.context("restauration de la session")?;
        self.start(client, dir).await
    }

    /// Connexion : ouvre la page de connexion du serveur dans le navigateur,
    /// puis récupère la session quand le navigateur rouvre l'application par
    /// son lien (voir [`URL_SCHEME`]).
    pub async fn login(self: Arc<Self>, homeserver: String) -> Result<()> {
        if self.active.lock().await.is_some() {
            return Err(anyhow!("Une session est déjà ouverte."));
        }
        self.set_state(SessionState::LoggingIn { homeserver: homeserver.clone() });
        let cancel = Arc::new(Notify::new());
        *self.login_cancel.lock().unwrap() = Some(cancel.clone());
        let result = self.clone().login_inner(homeserver, cancel).await;
        *self.login_cancel.lock().unwrap() = None;
        if let Err(e) = &result {
            tracing::warn!("connexion échouée : {e:#}");
            self.set_state(SessionState::LoggedOut { error: Some(format!("{e:#}")) });
        }
        result
    }

    async fn login_inner(self: Arc<Self>, homeserver: String, cancel: Arc<Notify>) -> Result<()> {
        let store_id = storage::random_hex(8)?;
        let passphrase = storage::random_hex(32)?;
        let dir = self.stores_root()?.join(&store_id);
        let client = Self::build_client(&homeserver, &dir, &passphrase).await?;
        let outcome = self.sso_login(&client, &cancel).await;
        *self.sso_wait.lock().unwrap() = None;
        if let Err(e) = outcome {
            drop(client);
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
        let session = client.matrix_auth().session().context("session absente après la connexion")?;
        storage::save(&StoredSession { homeserver, session, passphrase, store_id })
            .context("enregistrement de la session dans le trousseau")?;
        self.start(client, dir).await
    }

    async fn sso_login(&self, client: &Client, cancel: &Notify) -> Result<()> {
        let state = storage::random_hex(16)?;
        let redirect = format!("{URL_SCHEME}://sso?state={state}");
        let url = client
            .matrix_auth()
            .get_sso_login_url(&redirect, None)
            .await
            .context("adresse de la page de connexion")?;
        let (callback, received) = oneshot::channel();
        *self.sso_wait.lock().unwrap() = Some(SsoWait { state, callback });
        self.app.opener().open_url(url, None::<&str>).context("ouverture du navigateur")?;
        let callback = tokio::select! {
            res = received => res.map_err(|_| anyhow!("Connexion interrompue."))?,
            _ = cancel.notified() => return Err(anyhow!("Connexion annulée.")),
        };
        client
            .matrix_auth()
            .login_with_sso_callback(UrlOrQuery::Url(callback))
            .context("lien de retour de connexion invalide")?
            .initial_device_display_name(&device_name())
            .await
            .context("connexion refusée par le serveur")?;
        Ok(())
    }

    /// Lien `fr.gouv.social.causerie://…` ouvert par le système : c'est le
    /// retour du navigateur à la fin de la connexion.
    pub fn open_url(&self, url: Url) {
        if url.scheme() != URL_SCHEME {
            return;
        }
        if url.host_str() != Some("sso") {
            tracing::warn!("lien ignoré : {}://{}", URL_SCHEME, url.host_str().unwrap_or_default());
            return;
        }
        let state = url.query_pairs().find(|(k, _)| k == "state").map(|(_, v)| v.into_owned());
        let mut wait = self.sso_wait.lock().unwrap();
        if wait.as_ref().is_none_or(|w| state.as_deref() != Some(w.state.as_str())) {
            tracing::warn!("lien de connexion ignoré : aucune connexion en attente ne lui correspond");
            return;
        }
        if let Some(w) = wait.take() {
            let _ = w.callback.send(url);
        }
    }

    pub fn cancel_login(&self) {
        if let Some(cancel) = self.login_cancel.lock().unwrap().as_ref() {
            cancel.notify_one();
        }
    }

    async fn start(self: Arc<Self>, client: Client, store_dir: PathBuf) -> Result<()> {
        let user_id = client.user_id().context("identifiant utilisateur inconnu")?.to_string();
        self.set_state(SessionState::Syncing { user_id: user_id.clone() });
        let sync = Arc::new(
            SyncService::builder(client.clone()).build().await.context("démarrage de la synchronisation")?,
        );
        let spaces = Arc::new(SpaceService::new(client.clone()).await);
        sync.start().await;
        let display_name = client
            .account()
            .get_display_name()
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| localpart(&user_id));
        *self.me.lock().unwrap() = Some(Me { user_id, display_name });
        let tasks = vec![
            tauri::async_runtime::spawn(self.clone().rooms_task(client.clone(), sync.clone(), spaces.clone())),
            tauri::async_runtime::spawn(self.clone().verification_task(client.clone())),
            tauri::async_runtime::spawn(self.clone().session_watch_task(client.clone())),
        ];
        *self.active.lock().await =
            Some(Active { client, sync, spaces, tasks, timelines: HashMap::new(), store_dir });
        Ok(())
    }

    /// Suit l'état de vérification de la session : sans vérification, les
    /// autres appareils n'envoient plus les clés des nouveaux messages.
    async fn verification_task(self: Arc<Self>, client: Client) {
        let encryption = client.encryption();
        encryption.wait_for_e2ee_initialization_tasks().await;
        let mut verification = encryption.verification_state();
        let recovery_states = encryption.recovery().state_stream();
        pin_mut!(recovery_states);
        if verification.get() == VerificationState::Unknown {
            let _ = tokio::time::timeout(Duration::from_secs(10), verification.next()).await;
        }
        loop {
            self.apply_verification(verification.get(), encryption.recovery().state());
            tokio::select! {
                next = verification.next() => if next.is_none() { break },
                next = recovery_states.next() => if next.is_none() { break },
            }
        }
    }

    fn apply_verification(&self, verification: VerificationState, recovery: RecoveryState) {
        if self.verification_busy.load(Ordering::Relaxed) {
            return;
        }
        let Some(me) = self.me.lock().unwrap().clone() else { return };
        let current = self.session_state();
        if !matches!(
            current,
            SessionState::Syncing { .. } | SessionState::Ready { .. } | SessionState::NeedsRecovery { .. }
        ) {
            return;
        }
        let needs_key = verification == VerificationState::Unverified
            && !self.stop_asking_recovery.load(Ordering::Relaxed)
            && matches!(recovery, RecoveryState::Enabled | RecoveryState::Incomplete);
        if needs_key {
            if !matches!(current, SessionState::NeedsRecovery { .. }) {
                self.set_state(SessionState::NeedsRecovery { user_id: me.user_id, error: None });
            }
        } else {
            self.set_state(SessionState::Ready {
                user_id: me.user_id,
                display_name: me.display_name,
                verified: verification == VerificationState::Verified
                    || self.verified_here.load(Ordering::Relaxed),
            });
        }
    }

    /// Déconnecte proprement si le serveur refuse le jeton.
    async fn session_watch_task(self: Arc<Self>, client: Client) {
        let mut changes = client.subscribe_to_session_changes();
        while let Ok(change) = changes.recv().await {
            if let SessionChange::UnknownToken { .. } = change {
                tracing::warn!("jeton refusé par le serveur : fin de session");
                tauri::async_runtime::spawn(self.clone().teardown(
                    Some("Votre session a été fermée (expirée ou déconnectée depuis un autre appareil). Reconnectez-vous.".into()),
                    false,
                ));
                break;
            }
        }
    }

    pub async fn recover(&self, key: String) -> Result<()> {
        let client = self.client().await?;
        let me = self.me.lock().unwrap().clone().context("non connecté")?;
        match client.encryption().recovery().recover(key.trim()).await {
            Ok(()) => {
                // Clé acceptée : on ne la redemande plus pendant cette session,
                // même si l'état de vérification met un instant à se mettre à jour.
                self.stop_asking_recovery.store(true, Ordering::Relaxed);
                self.verified_here.store(true, Ordering::Relaxed);
                self.set_state(SessionState::Ready {
                    user_id: me.user_id,
                    display_name: me.display_name,
                    verified: true,
                });
                Ok(())
            }
            Err(e) => {
                tracing::warn!("clé de récupération refusée : {e:#}");
                self.set_state(SessionState::NeedsRecovery {
                    user_id: me.user_id,
                    error: Some("Clé de récupération incorrecte. Vérifiez-la et réessayez.".into()),
                });
                Err(anyhow!("clé de récupération refusée"))
            }
        }
    }

    pub fn skip_recovery(&self) {
        self.stop_asking_recovery.store(true, Ordering::Relaxed);
        if let Some(me) = self.me.lock().unwrap().clone() {
            self.set_state(SessionState::Ready {
                user_id: me.user_id,
                display_name: me.display_name,
                verified: false,
            });
        }
    }

    // ----------------------------------------------------------- vérification

    fn emit_verification(&self, update: VerificationUpdate) {
        let _ = self.app.emit("verification", update);
    }

    /// Demande à un autre appareil déjà connecté (Tchap sur le téléphone, par
    /// exemple) de confirmer cette session, par comparaison d'emojis.
    pub async fn verification_start(self: Arc<Self>) -> Result<()> {
        let client = self.client().await?;
        self.verification_cancel().await;
        let user_id = client.user_id().context("non connecté")?.to_owned();
        let encryption = client.encryption();
        let identity = match encryption.get_user_identity(&user_id).await? {
            Some(identity) => Some(identity),
            None => encryption.request_user_identity(&user_id).await?,
        }
        .context("Votre compte n'a pas encore de clés de chiffrement : utilisez la clé de récupération.")?;
        let request = identity
            .request_verification_with_methods(vec![VerificationMethod::SasV1])
            .await
            .context("envoi de la demande de vérification")?;
        self.verification_busy.store(true, Ordering::Relaxed);
        *self.verifying.lock().unwrap() = Verifying { request: Some(request.clone()), ..Default::default() };
        self.emit_verification(VerificationUpdate::Requested);
        let task = tauri::async_runtime::spawn(self.clone().verification_flow(request));
        self.verifying.lock().unwrap().task = Some(task);
        Ok(())
    }

    /// Suit la demande, puis la comparaison d'emojis. Les deux appareils
    /// peuvent lancer la comparaison en même temps : le protocole n'en garde
    /// qu'une (celle de l'appareil à l'identifiant le plus petit) et la demande
    /// passe alors à celle-là, qu'il faut accepter si c'est celle de l'autre.
    async fn verification_flow(self: Arc<Self>, request: VerificationRequest) {
        enum Next {
            Request(Option<VerificationRequestState>),
            Sas(Option<SasState>),
        }
        let mut request_changes = Box::pin(request.changes());
        let mut request_state = Some(request.state());
        let mut sas: Option<SasVerification> = None;
        let mut sas_changes: Option<SasChanges> = None;
        let mut sas_state: Option<SasState> = None;
        let mut started = false;
        loop {
            match request_state.take() {
                Some(VerificationRequestState::Ready { .. }) if !started => {
                    started = true;
                    self.emit_verification(VerificationUpdate::Accepted);
                    match request.start_sas().await {
                        Ok(Some(ours)) => match self.follow_sas(&ours).await {
                            Ok((changes, state)) => (sas, sas_changes, sas_state) = (Some(ours), Some(changes), Some(state)),
                            Err(e) => return self.verification_failed(format!("La comparaison n'a pas pu démarrer ({e:#}).")),
                        },
                        Ok(None) => {}
                        Err(e) => return self.verification_failed(format!("La comparaison n'a pas pu démarrer ({e}).")),
                    }
                }
                Some(VerificationRequestState::Transitioned { verification, .. }) => match verification {
                    // Comparaison retenue : la nôtre, ou celle de l'autre appareil si
                    // les deux l'ont lancée en même temps. On la suit dans tous les
                    // cas (le SDK dit « lancée par nous » pour les deux, car c'est
                    // nous qui avons envoyé la demande).
                    Verification::SasV1(kept) => match self.follow_sas(&kept).await {
                        Ok((changes, state)) => (sas, sas_changes, sas_state) = (Some(kept), Some(changes), Some(state)),
                        Err(e) => {
                            return self.verification_failed(format!("La comparaison n'a pas pu démarrer ({e:#})."));
                        }
                    },
                    _ => {
                        let _ = request.cancel().await;
                        return self.verification_failed(
                            "L'autre appareil propose un QR code : choisissez plutôt la comparaison d'emojis.".into(),
                        );
                    }
                },
                Some(VerificationRequestState::Done) => return self.verification_succeeded().await,
                Some(VerificationRequestState::Cancelled(info)) => return self.verification_failed(cancel_reason(&info)),
                _ => {}
            }
            match sas_state.take() {
                Some(SasState::KeysExchanged { emojis: Some(sas_emojis), .. }) => {
                    let emojis = sas_emojis
                        .indices
                        .iter()
                        .zip(sas_emojis.emojis.iter())
                        .map(|(index, emoji)| SasEmoji {
                            index: *index,
                            symbol: emoji.symbol.to_owned(),
                            description: emoji.description.to_owned(),
                        })
                        .collect();
                    self.emit_verification(VerificationUpdate::Emojis { emojis });
                }
                Some(SasState::KeysExchanged { emojis: None, .. }) => {
                    if let Some(current) = &sas {
                        let _ = current.cancel().await;
                    }
                    return self.verification_failed("L'autre appareil ne propose pas la comparaison d'emojis.".into());
                }
                Some(SasState::Confirmed) => self.emit_verification(VerificationUpdate::Confirmed),
                Some(SasState::Done { .. }) => return self.verification_succeeded().await,
                Some(SasState::Cancelled(info)) => return self.verification_failed(cancel_reason(&info)),
                _ => {}
            }
            let next = tokio::select! {
                next = request_changes.next() => Next::Request(next),
                next = async {
                    match sas_changes.as_mut() {
                        Some(changes) => changes.next().await,
                        None => std::future::pending().await,
                    }
                } => Next::Sas(next),
            };
            match next {
                Next::Request(Some(state)) => request_state = Some(state),
                Next::Request(None) => return,
                Next::Sas(Some(state)) => sas_state = Some(state),
                Next::Sas(None) => sas_changes = None,
            }
        }
    }

    /// Suit une comparaison d'emojis et l'accepte si elle attend notre accord,
    /// c'est-à-dire si l'autre appareil l'a lancée (sans effet sinon).
    async fn follow_sas(&self, sas: &SasVerification) -> Result<(SasChanges, SasState)> {
        self.verifying.lock().unwrap().sas = Some(sas.clone());
        let changes: SasChanges = Box::pin(sas.changes());
        sas.accept().await?;
        Ok((changes, sas.state()))
    }

    async fn verification_succeeded(&self) {
        self.stop_asking_recovery.store(true, Ordering::Relaxed);
        self.verified_here.store(true, Ordering::Relaxed);
        self.emit_verification(VerificationUpdate::Done);
        // L'autre appareil envoie aussitôt la clé de la sauvegarde des messages.
        // On l'attend un peu avant d'ouvrir les canaux : l'historique se
        // déchiffre alors dès l'ouverture.
        if let Ok(client) = self.client().await
            && matches!(client.encryption().recovery().state(), RecoveryState::Enabled | RecoveryState::Incomplete)
        {
            let backups = client.encryption().backups();
            let states = backups.state_stream();
            pin_mut!(states);
            let _ = tokio::time::timeout(Duration::from_secs(20), async {
                while !matches!(backups.state(), BackupState::Enabled) {
                    if states.next().await.is_none() {
                        break;
                    }
                }
            })
            .await;
        }
        *self.verifying.lock().unwrap() = Verifying::default();
        self.verification_busy.store(false, Ordering::Relaxed);
        if let Some(me) = self.me.lock().unwrap().clone() {
            self.set_state(SessionState::Ready { user_id: me.user_id, display_name: me.display_name, verified: true });
        }
    }

    fn verification_failed(&self, reason: String) {
        tracing::warn!("vérification interrompue : {reason}");
        *self.verifying.lock().unwrap() = Verifying::default();
        self.verification_busy.store(false, Ordering::Relaxed);
        self.emit_verification(VerificationUpdate::Cancelled { reason });
    }

    /// « Ils correspondent ».
    pub async fn verification_confirm(&self) -> Result<()> {
        let sas = self.verifying.lock().unwrap().sas.clone().context("aucune comparaison en cours")?;
        sas.confirm().await.context("confirmation de la vérification")?;
        Ok(())
    }

    /// « Ils ne correspondent pas » : la vérification est annulée par sécurité.
    pub async fn verification_mismatch(&self) -> Result<()> {
        let sas = self.verifying.lock().unwrap().sas.clone().context("aucune comparaison en cours")?;
        sas.mismatch().await.context("refus de la vérification")?;
        Ok(())
    }

    /// Abandon par l'utilisateur (ou nouvelle demande).
    pub async fn verification_cancel(&self) {
        let verifying = std::mem::take(&mut *self.verifying.lock().unwrap());
        if let Some(task) = verifying.task {
            task.abort();
        }
        self.verification_busy.store(false, Ordering::Relaxed);
        if let Some(sas) = verifying.sas {
            let _ = sas.cancel().await;
        } else if let Some(request) = verifying.request {
            let _ = request.cancel().await;
        }
    }

    pub async fn logout(self: Arc<Self>) -> Result<()> {
        self.teardown(None, true).await;
        Ok(())
    }

    async fn teardown(self: Arc<Self>, error: Option<String>, server_logout: bool) {
        self.verification_cancel().await;
        if let Some(active) = self.active.lock().await.take() {
            for task in &active.tasks {
                task.abort();
            }
            for handle in active.timelines.values() {
                handle.task.abort();
            }
            active.sync.stop().await;
            if server_logout {
                let _ = active.client.logout().await;
            }
            let dir = active.store_dir.clone();
            drop(active);
            let _ = std::fs::remove_dir_all(&dir);
        }
        storage::clear();
        *self.me.lock().unwrap() = None;
        *self.rooms.lock().unwrap() = RoomsUpdate::default();
        self.access_rules.lock().unwrap().clear();
        self.stop_asking_recovery.store(false, Ordering::Relaxed);
        self.verified_here.store(false, Ordering::Relaxed);
        self.set_state(SessionState::LoggedOut { error });
    }

    async fn client(&self) -> Result<Client> {
        Ok(self.active.lock().await.as_ref().context("non connecté")?.client.clone())
    }

    // ----------------------------------------------------------------- salons

    async fn rooms_task(self: Arc<Self>, client: Client, sync: Arc<SyncService>, spaces: Arc<SpaceService>) {
        let service = sync.room_list_service();
        let all = match service.all_rooms().await {
            Ok(list) => list,
            Err(e) => {
                tracing::error!("liste des salons indisponible : {e:#}");
                return;
            }
        };
        let (stream, controller) = all.entries_with_dynamic_adapters(ROOM_LIMIT);
        controller.set_filter(Box::new(new_filter_non_left()));
        pin_mut!(stream);
        let mut rooms: Vector<RoomListItem> = Vector::new();
        while let Some(diffs) = stream.next().await {
            for diff in diffs {
                diff.apply(&mut rooms);
            }
            // Regroupe les mises à jour rapprochées avant de recalculer.
            let pause = tokio::time::sleep(Duration::from_millis(250));
            pin_mut!(pause);
            loop {
                tokio::select! {
                    _ = &mut pause => break,
                    more = stream.next() => match more {
                        Some(diffs) => for diff in diffs { diff.apply(&mut rooms); },
                        None => break,
                    },
                }
            }
            let update = self.build_rooms_update(&client, &spaces, &rooms).await;
            *self.rooms.lock().unwrap() = update.clone();
            let _ = self.app.emit("rooms", update);
        }
        drop(controller);
    }

    async fn build_rooms_update(&self, client: &Client, spaces: &SpaceService, rooms: &Vector<RoomListItem>) -> RoomsUpdate {
        let filters = spaces.space_filters().await;
        let mut teams = Vec::new();
        let mut membership: HashMap<String, Vec<String>> = HashMap::new();
        // Les filtres de niveau 0 (équipes) ne listent que leurs enfants directs ;
        // ceux de niveau 1 (sous-espaces, placés juste après leur équipe) listent
        // tous leurs descendants : on les rattache à l'équipe qui les contient.
        let mut team_of_subspaces: Option<String> = None;
        for filter in &filters {
            let team_id = if filter.level == 0 {
                let space_id = filter.space_room.room_id.to_string();
                teams.push(Team {
                    id: space_id.clone(),
                    name: filter.space_room.display_name.clone(),
                    member_count: filter.space_room.num_joined_members,
                    can_add_channels: can_add_channels(client, &filter.space_room.room_id).await,
                });
                team_of_subspaces = Some(space_id.clone());
                space_id
            } else if let Some(team_id) = &team_of_subspaces {
                team_id.clone()
            } else {
                continue;
            };
            for room_id in &filter.descendants {
                let teams_of_room = membership.entry(room_id.to_string()).or_default();
                if !teams_of_room.contains(&team_id) {
                    teams_of_room.push(team_id.clone());
                }
            }
        }
        let access = self.access_rules.lock().unwrap().clone();
        let mut channels = Vec::new();
        for (order, item) in rooms.iter().enumerate() {
            let room: &Room = item;
            if room.is_space() {
                continue;
            }
            let id = room.room_id().to_string();
            let targets = room.direct_targets();
            let kind = if !targets.is_empty() {
                if targets.len() > 1 { "group" } else { "dm" }
            } else {
                match room.join_rule() {
                    Some(JoinRule::Restricted(_)) | Some(JoinRule::KnockRestricted(_)) => "team",
                    Some(JoinRule::Public) => "forum",
                    _ => "invite",
                }
            };
            let counts = room.unread_notification_counts();
            let name = room
                .cached_display_name()
                .map(|n| n.to_string())
                .or_else(|| room.name())
                .unwrap_or_else(|| id.clone());
            let peer = if targets.len() == 1 {
                targets.iter().next().map(|t| t.as_str().to_owned())
            } else {
                None
            };
            channels.push(Channel {
                peer,
                team_ids: membership.get(&id).cloned().unwrap_or_default(),
                external: access.get(&id).copied().flatten(),
                name,
                kind,
                encrypted: room.encryption_state().is_encrypted(),
                topic: room.topic().unwrap_or_default(),
                member_count: room.joined_members_count(),
                unread: room.num_unread_messages() > 0
                    || counts.notification_count > 0
                    || room.is_marked_unread(),
                mentions: room.num_unread_mentions().max(counts.highlight_count),
                favourite: room.is_favourite(),
                low_priority: room.is_low_priority(),
                invited: room.state() == RoomState::Invited,
                order: order as u32,
                id,
            });
        }
        RoomsUpdate { teams, channels }
    }

    /// Lit la règle d'accès Tchap d'un salon (externes autorisés ou non).
    async fn fetch_access_rule(self: Arc<Self>, room: Room) {
        let room_id = room.room_id().to_string();
        let request = get_state_event_for_key::v3::Request::new(
            room.room_id().to_owned(),
            StateEventType::from(ACCESS_RULES_EVENT),
            String::new(),
        );
        let external = match room.client().send(request).await {
            Ok(response) => serde_json::from_str::<serde_json::Value>(response.event_or_content.get())
                .ok()
                .and_then(|v| v.get("rule").and_then(|r| r.as_str()).map(|r| r == "unrestricted")),
            Err(_) => None,
        };
        self.access_rules.lock().unwrap().insert(room_id.clone(), external);
        let _ = self.app.emit("room-meta", RoomMeta { room_id, external });
    }

    pub async fn browse(&self, space_id: String) -> Result<Vec<BrowseItem>> {
        let spaces = self.active.lock().await.as_ref().context("non connecté")?.spaces.clone();
        let list = spaces.space_room_list(RoomId::parse(&space_id)?).await;
        for _ in 0..20 {
            if matches!(list.pagination_state(), SpaceRoomListPaginationState::Idle { end_reached: true }) {
                break;
            }
            list.paginate().await.context("lecture de l'espace")?;
        }
        Ok(list
            .rooms()
            .await
            .into_iter()
            .filter(|r| r.room_id.as_str() != space_id)
            .map(|r| BrowseItem {
                kind: if matches!(r.room_type, Some(RoomType::Space)) {
                    "space"
                } else {
                    match r.join_rule {
                        Some(JoinRuleSummary::Restricted(_))
                        | Some(JoinRuleSummary::KnockRestricted(_))
                        | Some(JoinRuleSummary::Public) => "team",
                        _ => "invite",
                    }
                },
                id: r.room_id.to_string(),
                name: r.display_name.clone(),
                topic: r.topic.clone().unwrap_or_default(),
                member_count: r.num_joined_members,
                joined: r.state == Some(RoomState::Joined),
                via: r.via.iter().map(|s| s.to_string()).collect(),
            })
            .collect())
    }

    pub async fn join(&self, room_id: String, via: Vec<String>) -> Result<()> {
        let client = self.client().await?;
        let room_id = RoomId::parse(&room_id)?;
        let servers: Vec<OwnedServerName> = via.iter().filter_map(|s| ServerName::parse(s).ok()).collect();
        let target: &RoomOrAliasId = <&RoomOrAliasId>::from(&*room_id);
        client.join_room_by_id_or_alias(target, &servers).await.context("impossible de rejoindre ce canal")?;
        Ok(())
    }

    /// Crée un canal avec les réglages du client officiel Tchap (tchap-web-v4,
    /// `createTchapRoom.ts`) : chiffré, historique visible à partir de l'arrivée,
    /// règle d'accès Tchap (externes ou non), rangé dans l'équipe et ouvert à ses
    /// membres, ou sur invitation.
    pub async fn create_channel(&self, input: NewChannel) -> Result<String> {
        let client = self.client().await?;
        let name = input.name.trim();
        if name.is_empty() {
            return Err(anyhow!("Donnez un nom au canal."));
        }
        let me = client.user_id().context("non connecté")?.to_owned();
        let server = me.server_name().to_owned();
        let space = match &input.team_id {
            Some(id) => {
                let space = client.get_room(&RoomId::parse(id)?).context("équipe introuvable")?;
                if !can_add_channels(&client, space.room_id()).await {
                    return Err(anyhow!("Seuls les administrateurs de l'équipe peuvent y ajouter un canal."));
                }
                Some(space)
            }
            None => None,
        };
        let team_only = space.is_some() && input.access == "team";

        // Règle d'accès Tchap : « restricted » ferme le canal aux externes,
        // « unrestricted » le leur ouvre (le serveur interdit ensuite de revenir en arrière).
        let rule = if input.external { "unrestricted" } else { "restricted" };
        let mut initial_state = vec![
            Raw::from_json(serde_json::value::to_raw_value(&serde_json::json!({
                "type": ACCESS_RULES_EVENT,
                "state_key": "",
                "content": { "rule": rule },
            }))?),
            InitialStateEvent::with_empty_state_key(RoomEncryptionEventContent::new(
                EventEncryptionAlgorithm::MegolmV1AesSha2,
            ))
            .to_raw_any(),
            InitialStateEvent::with_empty_state_key(RoomHistoryVisibilityEventContent::new(HistoryVisibility::Invited))
                .to_raw_any(),
        ];
        let mut room_version = None;
        if let Some(space) = &space {
            let mut parent = SpaceParentEventContent::new(vec![server.clone()]);
            parent.canonical = true;
            initial_state.push(InitialStateEvent::new(space.room_id().to_owned(), parent).to_raw_any());
            if team_only {
                let allow = vec![AllowRule::room_membership(space.room_id().to_owned())];
                initial_state
                    .push(InitialStateEvent::with_empty_state_key(RoomJoinRulesEventContent::restricted(allow)).to_raw_any());
                room_version = restricted_room_version(&client).await?;
            }
        }
        if !team_only {
            initial_state
                .push(InitialStateEvent::with_empty_state_key(RoomJoinRulesEventContent::new(JoinRule::Invite)).to_raw_any());
        }

        let mut request = create_room::v3::Request::new();
        request.name = Some(name.to_owned());
        request.topic = Some(input.topic.trim().to_owned()).filter(|t| !t.is_empty());
        request.preset = Some(RoomPreset::PrivateChat);
        request.creation_content =
            Some(Raw::from_json(serde_json::value::to_raw_value(&serde_json::json!({ "m.federate": true }))?));
        request.initial_state = initial_state;
        request.room_version = room_version;
        let room = client.create_room(request).await.context("le serveur a refusé la création du canal")?;
        let room_id = room.room_id().to_owned();

        if let Some(space) = space {
            space
                .send_state_event_for_key(&room_id, SpaceChildEventContent::new(vec![server]))
                .await
                .with_context(|| format!("le canal « {name} » a été créé, mais n'a pas pu être rangé dans l'équipe"))?;
        }
        Ok(room_id.to_string())
    }

    pub async fn leave(&self, room_id: String) -> Result<()> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        room.leave().await.context("impossible de quitter ce canal")?;
        Ok(())
    }

    // -------------------------------------------------------------- timelines

    fn key(room_id: &str, thread: Option<&str>) -> String {
        thread.map_or_else(|| room_id.to_owned(), |t| format!("{room_id}|{t}"))
    }

    pub async fn timeline_open(self: Arc<Self>, room_id: String, thread_root: Option<String>) -> Result<()> {
        let key = Self::key(&room_id, thread_root.as_deref());
        let mut guard = self.active.lock().await;
        let active = guard.as_mut().context("non connecté")?;
        if let Some(handle) = active.timelines.get(&key) {
            let items = handle.timeline.items().await;
            let own = handle.timeline.room().own_user_id().to_owned();
            self.emit_timeline(&room_id, thread_root.as_deref(), &items, &own);
            return Ok(());
        }
        let room = active.client.get_room(&RoomId::parse(&room_id)?).context("salon introuvable")?;
        let focus = match &thread_root {
            Some(root) => TimelineFocus::Thread { thread_id: EventId::parse(root)? },
            None => TimelineFocus::Live { hide_threaded_events: true },
        };
        let timeline =
            Arc::new(room.timeline_builder().with_focus(focus).build().await.context("ouverture du canal")?);
        let task = tauri::async_runtime::spawn(self.clone().timeline_task(
            timeline.clone(),
            room_id.clone(),
            thread_root.clone(),
        ));
        active.timelines.insert(key, TimelineHandle { timeline, task });
        if thread_root.is_none() && !self.access_rules.lock().unwrap().contains_key(&room_id) {
            tauri::async_runtime::spawn(self.clone().fetch_access_rule(room));
        }
        Ok(())
    }

    pub async fn timeline_close(&self, room_id: String, thread_root: Option<String>) {
        let key = Self::key(&room_id, thread_root.as_deref());
        if let Some(active) = self.active.lock().await.as_mut() {
            if let Some(handle) = active.timelines.remove(&key) {
                handle.task.abort();
            }
        }
    }

    async fn timeline(self: &Arc<Self>, room_id: &str, thread: Option<&str>) -> Result<Arc<Timeline>> {
        let key = Self::key(room_id, thread);
        let existing = |guard: &Option<Active>| {
            guard.as_ref().and_then(|a| a.timelines.get(&key).map(|h| h.timeline.clone()))
        };
        if let Some(timeline) = existing(&*self.active.lock().await) {
            return Ok(timeline);
        }
        self.clone().timeline_open(room_id.to_owned(), thread.map(str::to_owned)).await?;
        existing(&*self.active.lock().await).context("timeline indisponible")
    }

    async fn timeline_task(
        self: Arc<Self>,
        timeline: Arc<Timeline>,
        room_id: String,
        thread: Option<String>,
    ) {
        let own = timeline.room().own_user_id().to_owned();
        let (mut items, stream) = timeline.subscribe().await;
        pin_mut!(stream);
        self.emit_timeline(&room_id, thread.as_deref(), &items, &own);
        if items.len() < 30 {
            let timeline = timeline.clone();
            tauri::async_runtime::spawn(async move {
                let _ = timeline.paginate_backwards(50).await;
            });
        }
        while let Some(diffs) = stream.next().await {
            for diff in diffs {
                diff.apply(&mut items);
            }
            let pause = tokio::time::sleep(Duration::from_millis(40));
            pin_mut!(pause);
            loop {
                tokio::select! {
                    _ = &mut pause => break,
                    more = stream.next() => match more {
                        Some(diffs) => for diff in diffs { diff.apply(&mut items); },
                        None => break,
                    },
                }
            }
            self.emit_timeline(&room_id, thread.as_deref(), &items, &own);
        }
    }

    fn emit_timeline(&self, room_id: &str, thread: Option<&str>, items: &Vector<Arc<TimelineItem>>, own: &UserId) {
        let mut messages = Vec::with_capacity(items.len());
        let mut at_start = false;
        for item in items.iter() {
            if let Some(virtual_item) = item.as_virtual() {
                if matches!(virtual_item, VirtualTimelineItem::TimelineStart) {
                    at_start = true;
                }
                continue;
            }
            if let Some(event) = item.as_event() {
                if let Some(message) = map_event(&item.unique_id().0, event, own) {
                    messages.push(message);
                }
            }
        }
        let _ = self.app.emit(
            "timeline",
            TimelineUpdate {
                room_id: room_id.to_owned(),
                thread_root: thread.map(str::to_owned),
                items: messages,
                at_start,
            },
        );
    }

    pub async fn timeline_paginate(self: Arc<Self>, room_id: String, thread_root: Option<String>) -> Result<bool> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        Ok(timeline.paginate_backwards(40).await.context("chargement de l'historique")?)
    }

    pub async fn send_message(self: Arc<Self>, room_id: String, thread_root: Option<String>, body: String) -> Result<()> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        timeline
            .send(RoomMessageEventContent::text_markdown(body).into())
            .await
            .context("envoi du message")?;
        Ok(())
    }

    pub async fn toggle_reaction(
        self: Arc<Self>,
        room_id: String,
        thread_root: Option<String>,
        event_id: String,
        key: String,
    ) -> Result<()> {
        let timeline = self.timeline(&room_id, thread_root.as_deref()).await?;
        timeline
            .toggle_reaction(&TimelineEventItemId::EventId(EventId::parse(&event_id)?), &key)
            .await
            .context("réaction impossible")?;
        Ok(())
    }

    pub async fn mark_read(self: Arc<Self>, room_id: String) -> Result<()> {
        let timeline = self.timeline(&room_id, None).await?;
        timeline.mark_as_read(ReceiptType::Read).await.context("accusé de lecture")?;
        Ok(())
    }
}

/// L'utilisateur peut-il ranger un canal dans cet espace (droit d'y envoyer
/// `m.space.child`) ? Sur Tchap, seuls les administrateurs le peuvent par défaut.
/// Droits pas encore connus : on laisse essayer, le serveur tranchera.
async fn can_add_channels(client: &Client, space_id: &RoomId) -> bool {
    let (Some(space), Some(me)) = (client.get_room(space_id), client.user_id()) else {
        return true;
    };
    match space.power_levels().await {
        Ok(levels) => levels.user_can_send_state(me, StateEventType::SpaceChild),
        Err(_) => true,
    }
}

/// Version de salon à demander pour un canal ouvert aux membres d'une équipe
/// (règle d'entrée « restricted », versions 8 et suivantes). `None` : la version
/// par défaut du serveur convient.
async fn restricted_room_version(client: &Client) -> Result<Option<RoomVersionId>> {
    let versions = client
        .send(get_capabilities::v3::Request::new())
        .await
        .context("lecture des capacités du serveur")?
        .capabilities
        .room_versions;
    let supports_restricted = |v: &RoomVersionId| v.as_str().parse::<u32>().is_ok_and(|n| n >= 8);
    if supports_restricted(&versions.default) {
        return Ok(None);
    }
    [RoomVersionId::V10, RoomVersionId::V9, RoomVersionId::V8]
        .into_iter()
        .find(|v| versions.available.contains_key(v))
        .map(Some)
        .context("ce serveur ne permet pas d'ouvrir un canal aux membres d'une équipe")
}

/// Raison d'annulation d'une vérification, en clair.
fn cancel_reason(info: &CancelInfo) -> String {
    match info.cancel_code() {
        CancelCode::User if info.cancelled_by_us() => "Vérification annulée.".into(),
        CancelCode::User => "Vérification refusée sur l'autre appareil.".into(),
        CancelCode::Timeout => "Délai dépassé : l'autre appareil n'a pas répondu à temps.".into(),
        CancelCode::MismatchedSas => {
            "Les emojis ne correspondaient pas : par sécurité, la vérification est annulée.".into()
        }
        CancelCode::Accepted => "La demande a été prise en charge par un autre de vos appareils.".into(),
        _ => format!("La vérification a échoué ({}).", info.reason()),
    }
}

fn device_name() -> String {
    let os = match std::env::consts::OS {
        "macos" => "Mac",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };
    format!("Causerie ({os})")
}

fn localpart(user_id: &str) -> String {
    user_id.trim_start_matches('@').split(':').next().unwrap_or(user_id).to_owned()
}

fn profile_name(profile: &TimelineDetails<Profile>, user: &UserId) -> String {
    match profile {
        TimelineDetails::Ready(p) => p.display_name.clone(),
        _ => None,
    }
    .filter(|name| !name.is_empty())
    .unwrap_or_else(|| localpart(user.as_str()))
}

/// Traduit un élément de timeline du SDK en message pour l'interface.
fn map_event(id: &str, event: &EventTimelineItem, own: &UserId) -> Option<Message> {
    let mut thread = None;
    let mut edited = false;
    let (kind, body): (&'static str, String) = match event.content() {
        TimelineItemContent::MsgLike(msg) => {
            thread = msg.thread_summary.as_ref().map(|summary| {
                let latest = match &summary.latest_event {
                    TimelineDetails::Ready(latest) => Some(latest),
                    _ => None,
                };
                ThreadInfo {
                    count: summary.num_replies,
                    latest_ts: latest.map(|e| u64::from(e.timestamp.0)),
                    latest_sender: latest.map(|e| profile_name(&e.sender_profile, &e.sender)),
                }
            });
            match &msg.kind {
                MsgLikeKind::Message(message) => {
                    edited = message.is_edited();
                    let kind = match message.msgtype() {
                        MessageType::Notice(_) => "notice",
                        MessageType::Emote(_) => "emote",
                        MessageType::Image(_) => "image",
                        MessageType::File(_) => "file",
                        MessageType::Video(_) => "video",
                        MessageType::Audio(_) => "audio",
                        _ => "text",
                    };
                    (kind, message.body().to_owned())
                }
                MsgLikeKind::Redacted => ("redacted", "Message supprimé".to_owned()),
                MsgLikeKind::UnableToDecrypt(_) => (
                    "utd",
                    "Message chiffré : la clé n’est pas encore disponible sur cet appareil.".to_owned(),
                ),
                MsgLikeKind::Sticker(_) => ("other", "Autocollant".to_owned()),
                MsgLikeKind::Poll(_) => ("other", "Sondage (bientôt pris en charge)".to_owned()),
                _ => return None,
            }
        }
        TimelineItemContent::MembershipChange(change) => {
            let who = change
                .display_name()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| localpart(change.user_id().as_str()));
            let what = match change.change()? {
                MembershipChange::Joined | MembershipChange::InvitationAccepted => "a rejoint le canal",
                MembershipChange::Left => "a quitté le canal",
                MembershipChange::Invited => "a été invité",
                MembershipChange::Kicked => "a été retiré du canal",
                MembershipChange::Banned | MembershipChange::KickedAndBanned => "a été banni",
                _ => return None,
            };
            ("membership", format!("{who} {what}"))
        }
        _ => return None,
    };
    let send_state = match event.send_state() {
        Some(EventSendState::NotSentYet { .. }) => Some("sending"),
        Some(EventSendState::SendingFailed { .. }) => Some("failed"),
        _ => None,
    };
    Some(Message {
        id: id.to_owned(),
        event_id: event.event_id().map(|e| e.to_string()),
        sender: event.sender().to_string(),
        sender_name: profile_name(event.sender_profile(), event.sender()),
        ts: u64::from(event.timestamp().0),
        body,
        kind,
        own: event.is_own(),
        highlighted: event.is_highlighted(),
        edited,
        reactions: event
            .reactions()
            .iter()
            .map(|(key, senders)| Reaction {
                key: key.clone(),
                count: senders.len(),
                mine: senders.contains_key(own),
            })
            .collect(),
        thread,
        send_state,
    })
}
