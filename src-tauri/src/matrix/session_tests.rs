//! Cycle de la session contre un faux serveur Matrix (`MatrixMockServer`, de
//! l'option `testing` de matrix-sdk, en dépendance de test seulement) :
//! connexion et lien de retour, annulation, reprise, jeton refusé,
//! déconnexion. Sans réseau ni navigateur, et jamais le vrai trousseau : le
//! faux hôte garde la session en mémoire, et chaque test a son propre dossier
//! de bases, temporaire. Le banc d'essai sert aussi aux tests de l'envoi des
//! messages (`messages_tests`).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow};
use matrix_sdk::{
    authentication::matrix::MatrixSession,
    ruma::{UInt, event_id, mxc_uri, room_id},
    test_utils::{
        client::{mock_session_meta, mock_session_tokens},
        mocks::MatrixMockServer,
        wiremock::{
            Mock, MockServer, ResponseTemplate,
            matchers::{any, body_bytes, header, method, path, path_regex},
        },
    },
};
use serde_json::{Value, json};
use tokio::{sync::Notify, task::JoinHandle};
use url::Url;

use super::{
    Host, MatrixService, URL_SCHEME,
    antivirus::Verdict,
    uploads::{SendOutcome, Upload},
};
#[cfg(not(sans_tauri))]
use crate::notifications::{Alerts, TestDesk};
use crate::{
    model::SessionState,
    notifications::Unread,
    storage::{StoredSession, random_hex},
};

/// Garde-fou des attentes sur un événement : au-delà, l'essai échoue au lieu
/// de rester bloqué. Ce n'est pas une durée attendue. Chaque attente finit
/// sur l'événement qu'elle guette, en quelques millisecondes d'habitude, en
/// quelques secondes sur une machine saturée (#405).
pub(super) const PATIENCE: Duration = Duration::from_secs(120);

/// Ce que le faux hôte a vu passer.
#[derive(Default)]
struct Seen {
    /// Événements envoyés à l'interface : nom et contenu.
    events: Mutex<Vec<(String, Value)>>,
    /// Réveille ceux qui attendent un événement, à chaque envoi.
    event_sent: Notify,
    /// Pages ouvertes dans le « navigateur ».
    pages: Mutex<Vec<String>>,
    page_opened: Notify,
    /// La session « dans le trousseau ».
    session: Mutex<Option<StoredSession>>,
    /// Trousseau illisible (verrouillé, accès refusé).
    locked: AtomicBool,
    /// Pas de trousseau du tout (#540) : Linux sans Secret Service.
    no_keyring: AtomicBool,
    /// Fichiers montrés dans leur dossier.
    revealed: Mutex<Vec<PathBuf>>,
    /// Non-lus reçus par la pastille, dans l'ordre.
    badges: Mutex<Vec<Unread>>,
    /// Pastille bloquée, comme un fil principal occupé : elle attend qu'on la libère.
    badge_held: (Mutex<bool>, Condvar),
    /// Le binaire d'iterion « installé » (#1021) : un faux, posé par l'essai.
    #[cfg(all(desktop, not(sans_tauri)))]
    engine: Mutex<Option<PathBuf>>,
    /// Ouvertures de la fenêtre de confirmation de l'adresse de la synthèse.
    confirm_windows: AtomicUsize,
}

/// L'app autour du service, tout en mémoire.
struct FakeHost {
    root: PathBuf,
    seen: Arc<Seen>,
}

impl Host for FakeHost {
    fn emit_json(&self, event: &str, json: String) -> Result<()> {
        self.seen.events.lock().unwrap().push((event.to_owned(), serde_json::from_str(&json)?));
        self.seen.event_sent.notify_waiters();
        Ok(())
    }

    fn data_dir(&self) -> Result<PathBuf> {
        Ok(self.root.clone())
    }

    fn open_browser(&self, url: &str) -> Result<()> {
        self.seen.pages.lock().unwrap().push(url.to_owned());
        self.seen.page_opened.notify_one();
        Ok(())
    }

    fn load_session(&self) -> Result<Option<StoredSession>> {
        if self.seen.no_keyring.load(Ordering::Relaxed) {
            return Err(keyring::Error::PlatformFailure("DBus error: service not provided".into()).into());
        }
        if self.seen.locked.load(Ordering::Relaxed) {
            return Err(anyhow!("accès refusé"));
        }
        Ok(self.seen.session.lock().unwrap().clone())
    }

    fn save_session(&self, session: &StoredSession) -> Result<()> {
        *self.seen.session.lock().unwrap() = Some(session.clone());
        Ok(())
    }

    fn clear_session(&self) {
        *self.seen.session.lock().unwrap() = None;
    }

    fn download_dir(&self) -> Result<PathBuf> {
        Ok(self.root.join("Téléchargements"))
    }

    fn reveal(&self, path: &Path) -> Result<()> {
        self.seen.revealed.lock().unwrap().push(path.to_owned());
        Ok(())
    }

    fn set_badge(&self, unread: Unread) {
        let (held, released) = &self.seen.badge_held;
        let _held = released.wait_while(held.lock().unwrap(), |held| *held).unwrap();
        self.seen.badges.lock().unwrap().push(unread);
    }

    #[cfg(all(desktop, not(sans_tauri)))]
    fn engine(&self) -> Result<PathBuf> {
        self.seen.engine.lock().unwrap().clone().ok_or_else(|| anyhow!("iterion n'est pas installé sur le banc"))
    }

    fn confirm_address(&self) -> Result<()> {
        self.seen.confirm_windows.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

/// Limite du fil guetteur de fermeture (#1604) : au-delà, un banc dont la
/// fermeture ne finit pas nomme l'étape bloquée et arrête le processus en
/// échec, au lieu de laisser la suite se figer. L'essai le plus long prend
/// 13 s ; 3 min laissent une large marge. L'essai de la garde la raccourcit,
/// dans son propre processus.
static GARDE_FERMETURE_MS: AtomicU64 = AtomicU64::new(180_000);

/// Un service neuf, ce que voit son faux hôte, et son dossier de données.
pub(super) struct Bench {
    pub(super) service: Arc<MatrixService>,
    seen: Arc<Seen>,
    /// Dossier de données temporaire, supprimé à la fin du test.
    root: PathBuf,
    /// Dossier donné par l'essai (`Bench::sur`) : il reste après lui.
    kept: bool,
    /// Garde contre le figeage de la fermeture (#1604) : en se détruisant à la
    /// toute fin du Drop, ce `Sender` réveille le fil guetteur. `None` pour les
    /// bancs gardés et les essais `reel_`.
    guetteur: Option<std::sync::mpsc::Sender<()>>,
}

impl Bench {
    pub(super) fn new() -> Self {
        let root = std::env::temp_dir().join(format!("alpaga-essai-{}", random_hex(8).unwrap()));
        fs::create_dir_all(root.join("stores")).unwrap();
        let seen = Arc::new(Seen::default());
        let host = FakeHost { root: root.clone(), seen: seen.clone() };
        let mut bench = Self {
            service: Arc::new(MatrixService::with_host(Box::new(host), None)),
            seen,
            root,
            kept: false,
            guetteur: None,
        };
        bench.arme_guetteur();
        bench
    }

    /// Un service avec les notifications de l'app, sur le bureau d'un essai :
    /// les bannières qu'elle demande au système s'y lisent (#575).
    #[cfg(not(sans_tauri))]
    pub(super) fn with_alerts() -> (Self, Arc<TestDesk>) {
        let mut bench = Self::new();
        let desk = Arc::new(TestDesk::default());
        let host = FakeHost { root: bench.root.clone(), seen: bench.seen.clone() };
        let alerts = Arc::new(Alerts::for_test(desk.clone()));
        bench.service = Arc::new(MatrixService::with_host(Box::new(host), Some(alerts)));
        // Le service a changé : le guetteur de `new` suivait l'ancien. On le
        // réarme sur le nouveau (l'ancien `Sender` se détruit, son fil sort).
        bench.arme_guetteur();
        (bench, desk)
    }

    /// Un service sur un dossier de données donné, qui reste après l'essai : le
    /// profil qu'une version laisse à la suivante (#910).
    pub(super) fn sur(root: PathBuf) -> Self {
        fs::create_dir_all(root.join("stores")).unwrap();
        let seen = Arc::new(Seen::default());
        let host = FakeHost { root: root.clone(), seen: seen.clone() };
        // Banc gardé : pas de guetteur, il ne se ferme pas à la fin de l'essai.
        Self {
            service: Arc::new(MatrixService::with_host(Box::new(host), None)),
            seen,
            root,
            kept: true,
            guetteur: None,
        }
    }

    /// Un fil système surveille la fermeture du banc (#1604). À la toute fin du
    /// Drop, le `Sender` gardé dans `guetteur` se détruit et le réveille (canal
    /// fermé) ; sans nouvelle avant la limite, c'est que la fermeture ne finit
    /// pas. Il écrit alors l'essai, l'étape bloquée et depuis quand sur la vraie
    /// sortie d'erreur, puis arrête le processus en échec. Un fil système, et
    /// non `tokio::time::timeout` : si le seul fil du runtime est bloqué, une
    /// limite tokio ne se déclencherait jamais. L'essai de fermeture capturé
    /// suit le fil guetteur ; un `eprintln!` serait perdu à l'arrêt du processus.
    fn arme_guetteur(&mut self) {
        let essai = std::thread::current().name().unwrap_or("?").to_owned();
        // Pas de guetteur pour un banc gardé (il ne se ferme pas) ni un essai
        // reel_ (plus long) : même relancé, il n'en reçoit pas.
        if self.kept || essai.contains("reel_") {
            return;
        }
        let (fin, recu) = std::sync::mpsc::channel::<()>();
        let etape = self.service.fermeture_etape.clone();
        std::thread::spawn(move || {
            let limite = Duration::from_millis(GARDE_FERMETURE_MS.load(Ordering::Relaxed));
            // Timeout = figé. Canal fermé (fin du Drop) ou valeur reçue = sain.
            if !matches!(recu.recv_timeout(limite), Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
                return;
            }
            let (bloquee, depuis) = *etape.lock().unwrap();
            // Le compte part de la création du banc : « inactif » veut dire que
            // c'est le corps de l'essai, pas la fermeture, qui ne finit pas.
            let message = format!(
                "\nGARDE DE FERMETURE (#1604) : l'essai {essai} n'a pas rendu son banc en {} s ; \
                 dernière étape de fermeture « {bloquee} » il y a {} s. Arrêt du processus.\n",
                limite.as_secs(),
                depuis.elapsed().as_secs(),
            );
            use std::io::Write;
            let mut err = std::io::stderr();
            let _ = err.write_all(message.as_bytes());
            let _ = err.flush();
            std::process::exit(101);
        });
        self.guetteur = Some(fin);
    }

    /// Range une session « dans le trousseau », telle quelle.
    pub(super) fn set_stored(&self, stored: StoredSession) {
        *self.seen.session.lock().unwrap() = Some(stored);
    }

    /// Fermeture de l'app (#703) : le moteur s'arrête sans se déconnecter.
    pub(super) async fn close_app(&self) {
        self.service.close_for_relaunch().await;
    }

    /// Relance de l'app (#703) : un nouveau moteur sur les mêmes données et la
    /// même session du trousseau. Il reste à la reprendre (`restore`).
    pub(super) fn reopen_app(&mut self) {
        let host = FakeHost { root: self.root.clone(), seen: self.seen.clone() };
        self.service = Arc::new(MatrixService::with_host(Box::new(host), None));
        // Service remplacé : le guetteur doit suivre le nouveau, sinon il lirait
        // l'étape de l'ancien et dirait « fini » sur une fin figée (#1604).
        self.arme_guetteur();
    }

    /// « Installe » un faux iterion (#1021) : la synthèse du banc le lance.
    #[cfg(all(unix, desktop, not(sans_tauri)))]
    pub(super) fn set_engine(&self, engine: PathBuf) {
        *self.seen.engine.lock().unwrap() = Some(engine);
    }

    /// Dossier des bases locales, comme dans l'app.
    pub(super) fn stores_dir(&self) -> PathBuf {
        self.root.join("stores")
    }

    /// Bases locales présentes, par ordre alphabétique.
    pub(super) fn stores(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.stores_dir())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    pub(super) fn add_store(&self, name: &str) {
        fs::create_dir_all(self.stores_dir().join(name)).unwrap();
    }

    pub(super) fn stored(&self) -> Option<StoredSession> {
        self.seen.session.lock().unwrap().clone()
    }

    /// Le trousseau refuse de rendre ce qu'il a.
    pub(super) fn lock_keyring(&self) {
        self.seen.locked.store(true, Ordering::Relaxed);
    }

    /// Une session « dans le trousseau », pour l'utilisateur du faux serveur.
    pub(super) fn store_session(&self, homeserver: &str, store_id: &str) {
        *self.seen.session.lock().unwrap() = Some(StoredSession {
            homeserver: homeserver.to_owned(),
            session: MatrixSession { meta: mock_session_meta(), tokens: mock_session_tokens() },
            passphrase: random_hex(32).unwrap(),
            store_id: store_id.to_owned(),
            other_server: false,
        });
    }

    /// Attend que la connexion `login` ouvre sa page, et la rend.
    ///
    /// Sans délai (#405) : avant la page, la connexion crée une base locale
    /// chiffrée, dont la clé est dérivée à grand prix. Sur une machine
    /// saturée, cela prend plus de 10 s. L'attente s'arrête donc sur l'un des
    /// deux seuls cas possibles : la page s'ouvre, ou la connexion se termine
    /// sans l'avoir ouverte, en échec.
    pub(super) async fn login_page(&self, login: &mut JoinHandle<Result<()>>) -> Url {
        let opened = async {
            loop {
                if let Some(page) = self.seen.pages.lock().unwrap().last() {
                    return Url::parse(page).unwrap();
                }
                self.seen.page_opened.notified().await;
            }
        };
        tokio::select! {
            page = opened => page,
            ended = login => panic!("connexion terminée sans ouvrir de page : {ended:?}"),
        }
    }

    /// Combien de pages l'app a ouvertes dans le navigateur.
    pub(super) fn pages_opened(&self) -> usize {
        self.seen.pages.lock().unwrap().len()
    }

    /// Bloque la pastille (`true`), comme un fil principal occupé, ou la libère.
    pub(super) fn hold_badge(&self, hold: bool) {
        let (held, released) = &self.seen.badge_held;
        *held.lock().unwrap() = hold;
        released.notify_all();
    }

    /// Non-lus reçus par la pastille, dans l'ordre.
    pub(super) fn badges(&self) -> Vec<Unread> {
        self.seen.badges.lock().unwrap().clone()
    }

    /// Attend un état de session : le moteur y arrive par ses tâches de fond.
    async fn wait_state(&self, what: &str, expected: impl Fn(&SessionState) -> bool) -> SessionState {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let state = self.service.session_state();
            if expected(&state) {
                return state;
            }
            assert!(Instant::now() < deadline, "{what} : état toujours {state:?}, après {:?}", self.session_kinds());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Attend que `check` réussisse, en le reposant à chaque événement envoyé à
    /// l'interface. Au bout de [`PATIENCE`], l'essai échoue avec son dernier
    /// constat.
    pub(super) async fn until_emitted<T>(&self, mut check: impl FnMut() -> Result<T, String>) -> T {
        let deadline = tokio::time::Instant::now() + PATIENCE;
        loop {
            // Inscrit avant le constat : un événement envoyé entre les deux
            // réveille quand même l'attente.
            let next = self.seen.event_sent.notified();
            tokio::pin!(next);
            next.as_mut().enable();
            let last = match check() {
                Ok(found) => return found,
                Err(last) => last,
            };
            if tokio::time::timeout_at(deadline, next).await.is_err() {
                panic!("rien de tel au bout de {PATIENCE:?} : {last}");
            }
        }
    }

    /// Ce que le moteur a envoyé à l'interface sous ce nom, dans l'ordre.
    pub(super) fn emitted(&self, event: &str) -> Vec<Value> {
        let events = self.seen.events.lock().unwrap();
        events.iter().filter(|(name, _)| name == event).map(|(_, payload)| payload.clone()).collect()
    }

    /// Combien de fois la fenêtre de confirmation de l'adresse s'est ouverte.
    pub(super) fn confirm_windows(&self) -> usize {
        self.seen.confirm_windows.load(Ordering::Relaxed)
    }

    /// Tout ce que le moteur a envoyé à l'interface, quel que soit le nom.
    pub(super) fn all_emitted(&self) -> Vec<(String, Value)> {
        self.seen.events.lock().unwrap().clone()
    }

    /// États de session envoyés à l'interface, dans l'ordre.
    fn session_kinds(&self) -> Vec<String> {
        let events = self.seen.events.lock().unwrap();
        events
            .iter()
            .filter(|(event, _)| event == "session")
            .map(|(_, state)| state["kind"].as_str().unwrap_or_default().to_owned())
            .collect()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        // Une pastille restée bloquée retiendrait la fin de l'essai.
        self.hold_badge(false);
        if self.kept {
            return;
        }
        // Les tâches de fond tournent sur le runtime global de Tauri, qui
        // survit à l'essai : sans arrêt, l'app d'un banc libéré continue
        // d'interroger son serveur et lui prend les réponses de l'essai
        // suivant (#1428). Elles s'arrêtent comme à la fermeture de l'app,
        // avant d'effacer le dossier ; un banc gardé (`kept`) continue de
        // marcher. Le Drop est synchrone et l'essai vit dans son runtime : le
        // blocage passe par un fil, hors de tout runtime.
        //
        // Un Drop ne panique jamais : pendant le déroulement d'une autre
        // panique, ce serait l'arrêt brutal du binaire d'essais. Un fil qui
        // aurait paniqué laisse les tâches vivre, et
        // `liberer_le_banc_arrete_les_taches_de_fond` le voit alors.
        let service = self.service.clone();
        let _ = std::thread::spawn(move || tauri::async_runtime::block_on(service.close_for_relaunch())).join();
        // Une tâche de fond du moteur peut encore écrire dans une base pendant
        // la suppression, et y recréer un fichier : on recommence jusqu'à ce
        // que le dossier ait disparu.
        for _ in 0..20 {
            if fs::remove_dir_all(&self.root).is_ok() || !self.root.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Le lancement de l'app sur une base locale abîmée, dans ce dossier de données, et l'état où
/// elle arrive : ce que les rapports d'erreur relèvent (`rapports/preuve_tests.rs`, #1699).
pub(crate) async fn resume_unreadable_store(root: PathBuf, stored: StoredSession) -> SessionState {
    let bench = Bench::sur(root);
    bench.add_store(&stored.store_id);
    fs::write(bench.stores_dir().join(&stored.store_id).join("matrix-sdk-state.sqlite3"), "pas une base").unwrap();
    bench.set_stored(stored);
    bench.service.clone().restore().await;
    bench.service.session_state()
}

/// Utilisateur des sessions du faux serveur.
pub(super) fn user_id() -> String {
    mock_session_meta().user_id.to_string()
}

/// Session ouverte pour cet utilisateur : synchronisation lancée.
pub(super) fn open_for(state: &SessionState, user: &str) -> bool {
    matches!(
        state,
        SessionState::Syncing { user_id } | SessionState::Ready { user_id, .. } | SessionState::NeedsRecovery { user_id, .. }
            if user_id == user
    )
}

/// Un faux serveur Matrix pour un essai, qui **ne reprend pas** le serveur d'un
/// essai fini, et qui répond à la synchronisation glissante de l'app.
///
/// `MatrixMockServer::new` tire un serveur du lot partagé de wiremock : il
/// reprend donc, à coup sûr, le port d'un essai déjà terminé. Si l'app de cet
/// essai ne s'est pas arrêtée — ses tâches de fond tournent sur le runtime global
/// de Tauri, qui survit à l'essai —, elle interroge encore ce port et vole les
/// réponses de l'essai suivant, ou gonfle le compte de ses requêtes : d'où des
/// essais instables, seulement en suite complète ou sous charge. `builder().start()`
/// ouvre un serveur neuf ; le système peut encore redonner un port tout juste
/// libéré, mais rarement, et jamais le serveur encore interrogé.
///
/// La synchronisation glissante de l'app y reçoit une réponse sans rien de neuf.
/// Refusée deux fois, elle ferait vider le cache d'événements au bout de 5 s
/// (`sending.rs`), et l'essai perdrait ses messages (#1125, #1126, #1298,
/// #1425). Posée une fois ici, la réponse vaut pour tous les essais.
///
/// Elle est montée en premier, à la priorité par défaut de wiremock : à priorité
/// égale, le premier monté gagne, et aucun essai ne peut s'en plaindre par une
/// priorité. Une priorité différente est interdite ici : wiremock 0.6.5 retrie
/// ses mocks à chaque requête, mais les désigne par leur position
/// d'enregistrement ; le premier décalage fait tomber la chute d'une garde
/// scopée sur un autre mock, la réponse commune la première. Un essai qui veut
/// autre chose sur cette adresse remet le serveur à zéro (`sans_reponse_commune`)
/// et monte le sien, visible chez lui.
///
/// Même règle pour tout mock scopé d'un essai (`mount_as_scoped`) : tant que sa
/// garde vit, son serveur ne porte aucune réponse moins prioritaire qu'elle, et
/// on n'en monte aucune plus prioritaire. Une garde désactive « sa » position
/// d'enregistrement : une réponse moins prioritaire, montée avant elle, passe au
/// tri derrière elle et prend sa place ; une réponse plus prioritaire, montée
/// après elle, la décale d'un rang. Une réponse prioritaire montée avant la garde
/// la laisse en place : c'est le cas des aides partagées (`unread_tests::sync`,
/// `rooms_tests::sync`) appelées après une réponse en priorité 1.
///
/// Tous les essais passent par ici : la garde `aucun_serveur_du_lot_partage`
/// échoue si l'un rappelle `MatrixMockServer::new` directement.
pub(crate) async fn mock_server() -> FauxServeur {
    let server = MatrixMockServer::from_server(MockServer::builder().start().await);
    Mock::given(method("POST"))
        .and(path("/_matrix/client/unstable/org.matrix.simplified_msc3575/sync"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "pos": "1", "lists": {}, "rooms": {}, "extensions": {} }))
                .set_delay(Duration::from_millis(300)),
        )
        .mount(server.server())
        .await;
    FauxServeur(Some(server))
}

/// Retire la réponse commune à la synchronisation glissante, et tout ce que le
/// faux serveur portait : l'essai monte ensuite ce qu'il veut sur cette
/// adresse. À appeler juste après `mock_server()`, avant tout autre mock.
pub(crate) async fn sans_reponse_commune(server: &FauxServeur) {
    server.server().reset().await;
}

/// Un faux serveur d'essai, détruit hors du budget de coopération de tokio
/// (#1427).
///
/// À la fin d'un essai, le serveur est libéré dans le dernier sondage de
/// l'essai, sur un fil de runtime. Le `Drop` de wiremock y appelle
/// `futures::executor::block_on(verify)` : `verify` prend deux fois le verrou
/// de l'état du serveur, et chaque prise demande une unité du budget de
/// coopération du fil. S'il en reste une, la seconde prise échoue ; s'il n'en
/// reste aucune, la première. `poll_proceed` rend alors `Pending` en
/// réveillant aussitôt : c'est le signal d'un rendement au runtime. Mais la
/// boucle de `futures` n'est pas celle de tokio, elle ne renouvelle jamais ce
/// budget, et elle resonde sans fin : l'essai ne se termine plus. Sur un fil
/// neuf, ce budget est sans contrainte.
pub(crate) struct FauxServeur(Option<MatrixMockServer>);

impl std::ops::Deref for FauxServeur {
    type Target = MatrixMockServer;

    fn deref(&self) -> &MatrixMockServer {
        self.0.as_ref().expect("le faux serveur n'est libéré qu'à la destruction")
    }
}

impl std::ops::DerefMut for FauxServeur {
    fn deref_mut(&mut self) -> &mut MatrixMockServer {
        self.0.as_mut().expect("le faux serveur n'est libéré qu'à la destruction")
    }
}

impl Drop for FauxServeur {
    fn drop(&mut self) {
        let Some(serveur) = self.0.take() else { return };
        // En se détruisant, le serveur vérifie ses attentes (`.expect`) : l'une
        // qui n'est pas tenue panique. Lancée dans le fil neuf, cette panique
        // est rendue à l'essai telle quelle — sinon toute attente non tenue
        // deviendrait muette. Si l'essai panique déjà, elle n'est pas relancée :
        // deux paniques arrêteraient le processus, et le message d'origine
        // serait perdu.
        match std::thread::spawn(move || drop(serveur)).join() {
            Ok(()) => {}
            Err(panique) if !std::thread::panicking() => std::panic::resume_unwind(panique),
            Err(_) => {}
        }
    }
}

/// Garde des essais instables : aucun essai ne doit tirer un serveur du lot
/// partagé de wiremock, qui ramène celui d'un essai fini. Tous passent par
/// `mock_server()`.
#[test]
fn aucun_serveur_du_lot_partage() {
    // Construit à l'exécution, pour que ce fichier-ci ne se dénonce pas lui-même.
    let interdit = format!("MatrixMockServer::{}()", "new");
    let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut pile = vec![racine.clone()];
    let mut fautifs: Vec<String> = Vec::new();
    while let Some(dossier) = pile.pop() {
        for entree in fs::read_dir(&dossier).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() {
                pile.push(chemin);
            } else if chemin.extension().is_some_and(|e| e == "rs")
                && fs::read_to_string(&chemin).unwrap().contains(&interdit)
            {
                fautifs.push(chemin.strip_prefix(&racine).unwrap_or(&chemin).to_string_lossy().into_owned());
            }
        }
    }
    fautifs.sort();
    assert!(
        fautifs.is_empty(),
        "Ces essais ramènent le serveur d'un essai fini, d'où des essais instables : {fautifs:?}. \
         Utiliser le serveur partagé « crate::matrix::session_tests::mock_server() » à la place."
    );
}

/// Ce que devient un essai fille : sa sortie, et s'il a fallu le tuer.
struct FinFille {
    sortie: std::process::Output,
    tuee: bool,
}

impl FinFille {
    /// Ses sorties standard et d'erreur, bout à bout.
    fn texte(&self) -> String {
        format!("{}{}", String::from_utf8_lossy(&self.sortie.stdout), String::from_utf8_lossy(&self.sortie.stderr))
    }

    /// Elle s'est terminée normalement, et un essai a passé : zéro essai trouvé
    /// ne prouve rien.
    fn a_passe(&self) -> bool {
        self.sortie.status.success() && String::from_utf8_lossy(&self.sortie.stdout).contains("1 passed")
    }
}

/// Lance l'essai fille `nom` de ce fichier dans un processus à part, et attend
/// sa fin au plus `PATIENCE`. Ce qui ne finit pas est tué : un blocage devient
/// un échec, jamais une suite arrêtée. Les filles sont ignorées : elles ne
/// tournent qu'ici.
fn fille(nom: &str) -> FinFille {
    // Le nom que libtest donne à l'essai : sans celui de la caisse.
    let exact = format!("matrix::session_tests::{nom}");
    let mut processus = std::process::Command::new(std::env::current_exe().expect("chemin de l'essai"))
        .args(["--exact", &exact, "--ignored", "--nocapture", "--test-threads=1"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("essai fille lancé");
    let debut = Instant::now();
    let tuee = loop {
        if processus.try_wait().expect("fille interrogée").is_some() {
            break false;
        }
        if debut.elapsed() >= PATIENCE {
            processus.kill().expect("fille tuée");
            break true;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    FinFille { sortie: processus.wait_with_output().expect("sortie de la fille lue"), tuee }
}

/// Preuve de #1427 : le faux serveur se détruit même quand le fil de l'essai
/// n'a plus de budget de coopération. L'essai fille épuise ce budget avant de
/// libérer son serveur ; sans la parade, cette destruction ne finit jamais, et
/// rien ne peut l'observer depuis son propre fil.
#[test]
fn faux_serveur_detruit_meme_budget_epuise() {
    let fin = fille("faux_serveur_budget_epuise_fille");
    assert!(!fin.tuee, "la destruction du faux serveur ne finit pas (#1427)");
    assert!(fin.a_passe(), "l'essai fille n'a pas passé :\n{}", fin.texte());
}

/// L'essai fille de la preuve de #1427. Ignoré : il ne tourne qu'à sa demande.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn faux_serveur_budget_epuise_fille() {
    // Le budget d'un sondage vaut 128 unités, et une prise de verrou en coûte
    // une. Juste après un rendement, le sondage est neuf : 128 prises y laissent
    // zéro unité, 127 en laissent une. L'une des deux met le fil dans le cas
    // qui bloquait, selon ce que coûte le rendement dans cette version de tokio.
    for prises in [128, 127] {
        let server = mock_server().await;
        tokio::task::yield_now().await;
        let mutex = tokio::sync::Mutex::new(0usize);
        for _ in 0..prises {
            *mutex.lock().await += 1;
        }
        drop(server);
    }
}

/// La garde de fermeture (#1604) arrête le processus elle-même, en nommant
/// l'essai et l'étape bloquée, quand une fermeture ne finit pas — au lieu de
/// laisser la suite se figer. Lancée dans un processus à part, avec une limite
/// courte, pour qu'elle parle avant le délai du parent.
#[test]
fn la_garde_de_fermeture_arrete_un_banc_fige() {
    let fin = fille("banc_dont_la_fermeture_ne_finit_pas_fille");
    let texte = fin.texte();
    assert!(!fin.tuee, "la garde aurait dû arrêter le processus, pas le délai du parent :\n{texte}");
    assert!(!fin.a_passe(), "l'essai fille aurait dû échouer :\n{texte}");
    assert!(texte.contains("GARDE DE FERMETURE"), "la garde n'a pas écrit son diagnostic :\n{texte}");
    // Le chemin complet prouve aussi que le nom du fil est bon, dont dépend
    // l'exception reel_ ; libtest l'écrit déjà de son côté.
    assert!(
        texte.contains("l'essai matrix::session_tests::banc_dont_la_fermeture_ne_finit_pas_fille"),
        "le diagnostic ne nomme pas l'essai par son chemin complet :\n{texte}"
    );
    // « blocage d'essai » vient du service d'après reopen_app : le prouver, c'est
    // prouver que le guetteur suit bien le service relancé, pas l'ancien.
    assert!(texte.contains("blocage d'essai"), "le diagnostic ne nomme pas l'étape bloquée :\n{texte}");
}

/// L'essai fille de la garde. Ignoré : il ne tourne qu'à sa demande, et sa
/// fermeture ne finit jamais. Il raccourcit la limite du guetteur, dans son
/// propre processus, relance l'app (service remplacé), puis force le blocage de
/// la fermeture : la garde doit nommer le service relancé, pas l'ancien.
#[tokio::test]
#[ignore]
async fn banc_dont_la_fermeture_ne_finit_pas_fille() {
    GARDE_FERMETURE_MS.store(1_000, Ordering::Relaxed);
    let mut bench = Bench::new();
    bench.reopen_app();
    bench.service.bloquer_la_fermeture();
    drop(bench);
    unreachable!("la garde aurait dû arrêter le processus");
}

/// Une attente que rien ne tiendra. Montée sans garde, elle vit jusqu'au
/// serveur, qui la vérifie en se détruisant.
async fn attente_jamais_tenue(server: &FauxServeur) {
    Mock::given(path("/jamais-demande"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(server.server())
        .await;
}

/// Preuve que l'enveloppe ne rend aucune attente muette : une attente non
/// tenue panique dans le `Drop` du serveur, sur le fil neuf, et l'essai doit
/// échouer, avec le message de wiremock. La relance de la panique retirée du
/// `Drop`, cette garde échoue.
#[test]
fn attente_non_tenue_fait_echouer_l_essai() {
    let fin = fille("attente_non_tenue_fille");
    let texte = fin.texte();
    assert!(!fin.tuee, "la fille ne finit pas :\n{texte}");
    assert!(
        !fin.sortie.status.success() && texte.contains("Verifications failed"),
        "une attente non tenue n'a pas fait échouer l'essai :\n{texte}"
    );
}

/// L'essai fille de la preuve des attentes. Ignoré : il ne tourne qu'à sa
/// demande.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn attente_non_tenue_fille() {
    let server = mock_server().await;
    attente_jamais_tenue(&server).await;
}

/// Preuve qu'il n'y a pas de double panique : l'essai panique alors qu'une
/// attente n'est pas tenue. L'enveloppe ne relance rien pendant que l'essai
/// se déroule : le processus s'arrête sur la panique d'origine (code 101), non
/// sur un arrêt brutal, et c'est son message qui reste. La garde du `Drop`
/// retirée (relance même en panique), celle-ci échoue : le processus est tué
/// par un signal.
#[test]
fn pas_de_double_panique_a_la_destruction() {
    let fin = fille("panique_et_attente_non_tenue_fille");
    let texte = fin.texte();
    assert!(!fin.tuee, "la fille ne finit pas :\n{texte}");
    assert_eq!(
        fin.sortie.status.code(),
        Some(101),
        "la fille ne s'est pas arrêtée sur la panique d'origine :\n{texte}"
    );
    assert!(texte.contains("panique d'origine de l'essai"), "le message d'origine est absent :\n{texte}");
}

/// L'essai fille de la preuve de la double panique. Ignoré : il ne tourne qu'à
/// sa demande.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn panique_et_attente_non_tenue_fille() {
    let server = mock_server().await;
    attente_jamais_tenue(&server).await;
    panic!("panique d'origine de l'essai");
}

/// Preuve de #1428 : libérer un banc arrête ses tâches de fond, avant
/// d'effacer son dossier. Elles tournent sur le runtime global de Tauri, qui
/// survit à l'essai : sans cet arrêt, l'app d'un essai fini continue
/// d'interroger son serveur et lui prend les réponses que l'essai suivant
/// attend (#1124, #1125, #1126). L'état observable du moteur le dit sans
/// délai ni hasard : une session vivante garde ses tâches de fond, un banc
/// libéré n'en a plus aucune.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn liberer_le_banc_arrete_les_taches_de_fond() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    assert!(bench.service.session_tasks().await > 0, "une session relancée a des tâches de fond");

    // Le banc est libéré, mais son service reste observable : l'essai garde
    // sa propre référence.
    let service = bench.service.clone();
    drop(bench);
    assert_eq!(service.session_tasks().await, 0, "l'app libérée garde ses tâches de fond");
}

/// Un banc gardé pour une relance (`Bench::sur`, #910) ne s'arrête pas à sa
/// libération : c'est l'essai lui-même qui ferme l'app (`close_app`) avant de
/// rouvrir le profil. La preuve est côté serveur, sans délai ni hasard : après
/// la libération, la réponse différée de la synchronisation est suivie d'une
/// nouvelle requête — un fait qui ne peut arriver que si une tâche de fond
/// vit encore.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_banc_garde_continue_de_marcher_apres_sa_liberation() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    let root = std::env::temp_dir().join(format!("alpaga-essai-{}", random_hex(8).unwrap()));
    let bench = Bench::sur(root.clone());
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    let vivantes = bench.service.session_tasks().await;
    assert!(vivantes > 0, "une session relancée a des tâches de fond");
    let service = bench.service.clone();

    let vues = server.server().received_requests().await.unwrap_or_default().len();
    drop(bench);
    assert_eq!(service.session_tasks().await, vivantes, "le banc gardé a perdu ses tâches de fond");
    // L'app gardée vit encore : deux requêtes de plus qu'avant la libération.
    // La première réponse n'arrive qu'au bout de 300 ms, la seconde requête ne
    // part donc qu'une fois la libération faite.
    let attendues = vues + 2;
    let deadline = Instant::now() + PATIENCE;
    loop {
        let recues = server.server().received_requests().await.unwrap_or_default().len();
        if recues >= attendues {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "l'app gardée n'interroge plus son serveur : {recues} requêtes, attendues {attendues}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Un banc gardé se range lui-même : l'app se ferme, puis le dossier part.
    service.close_for_relaunch().await;
    assert!(fs::remove_dir_all(&root).is_ok() || !root.exists(), "dossier gardé : {}", root.display());
}

fn link(url: &str) -> Url {
    Url::parse(url).unwrap()
}

fn query(url: &Url, key: &str) -> Option<String> {
    url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned())
}

/// Le `state` que le serveur devra recopier dans le lien de retour.
pub(super) fn sso_state(page: &Url) -> String {
    let redirect = query(page, "redirectUrl").expect("lien de retour absent de la page de connexion");
    let redirect = link(&redirect);
    assert_eq!((redirect.scheme(), redirect.host_str()), (URL_SCHEME, Some("sso")), "{redirect}");
    query(&redirect, "state").expect("state absent du lien de retour")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connexion_par_le_lien_de_retour_puis_deconnexion() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    server.mock_login().ok().expect(1).named("connexion").mount().await;
    server.mock_logout().ok().expect(1).named("déconnexion").mount().await;
    let bench = Bench::new();
    let mut login = tokio::spawn(bench.service.clone().login(server.uri()));

    // La page de connexion du serveur, avec un lien de retour vers l'app.
    let page = bench.login_page(&mut login).await;
    assert!(page.as_str().starts_with(&server.uri()), "{page}");
    let state = sso_state(&page);
    assert_eq!(state.len(), 32, "state de 128 bits");
    // L'écran d'attente a le lien, à copier si le navigateur ne s'ouvre pas (#501).
    let opened = bench.seen.pages.lock().unwrap().last().cloned();
    assert!(
        matches!(bench.service.session_state(), SessionState::LoggingIn { url: Some(url), .. } if Some(&url) == opened.as_ref())
    );
    assert_eq!(bench.stores().len(), 1, "base neuve");

    // Liens forgés : ignorés, la connexion attend toujours le sien.
    let other = "0".repeat(32);
    for forged in [
        format!("https://sso?state={state}&loginToken=jeton"),
        format!("{URL_SCHEME}://autre?state={state}&loginToken=jeton"),
        format!("{URL_SCHEME}://sso?state={other}&loginToken=jeton"),
        format!("{URL_SCHEME}://sso?loginToken=jeton"),
    ] {
        bench.service.open_url(link(&forged));
    }
    // Sans pause (#405) : `open_url` décide sur-le-champ. Un lien accepté
    // retire l'attente pour envoyer son adresse à la connexion ; elle est
    // donc toujours là, avec son state, et la connexion en tient l'autre bout.
    {
        let wait = bench.service.sso_wait.lock().unwrap();
        let wait = wait.as_ref().expect("un lien forgé a fait avancer la connexion");
        assert_eq!(wait.state, state);
        assert!(!wait.callback.is_closed(), "la connexion n'attend plus son lien de retour");
    }
    assert!(!login.is_finished());

    // Le bon lien, qui ne sert qu'une fois.
    bench.service.open_url(link(&format!("{URL_SCHEME}://sso?state={state}&loginToken=jeton")));
    assert!(bench.service.sso_wait.lock().unwrap().is_none(), "le state resterait utilisable");
    login.await.unwrap().unwrap();

    let stored = bench.stored().expect("session enregistrée");
    assert_eq!(stored.homeserver, server.uri());
    assert_eq!(stored.session.meta.user_id.as_str(), user_id());
    assert_eq!(stored.passphrase.len(), 64, "phrase secrète de 256 bits");
    assert_eq!(bench.stores(), [stored.store_id.as_str()]);
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    let again = bench.service.clone().login(server.uri()).await;
    assert_eq!(again.unwrap_err().to_string(), "Une session est déjà ouverte.");

    // Déconnexion : le serveur en est prévenu, la base et la session sont effacées.
    bench.service.clone().logout().await.unwrap();
    assert!(matches!(
        bench.service.session_state(),
        SessionState::LoggedOut { error: None, kept: false, notice: None }
    ));
    assert!(bench.stored().is_none());
    assert!(bench.stores().is_empty());
    let kinds = bench.session_kinds();
    assert_eq!(kinds.first().map(String::as_str), Some("loggingIn"), "{kinds:?}");
    assert!(kinds.iter().any(|kind| kind == "syncing"), "{kinds:?}");
    assert_eq!(kinds.last().map(String::as_str), Some("loggedOut"), "{kinds:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn annulation_de_la_connexion() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    server.mock_login().ok().never().named("connexion").mount().await;
    let bench = Bench::new();
    let mut login = tokio::spawn(bench.service.clone().login(server.uri()));
    let state = sso_state(&bench.login_page(&mut login).await);
    assert_eq!(bench.stores().len(), 1, "base neuve");

    bench.service.cancel_login();
    let error = login.await.unwrap().unwrap_err();
    assert_eq!(error.to_string(), "Connexion annulée.");
    assert!(bench.stores().is_empty(), "la base neuve reste");
    assert!(bench.stored().is_none());
    assert!(
        matches!(bench.service.session_state(), SessionState::LoggedOut { error: Some(ref e), kept: false, notice: None } if e == "Connexion annulée."),
        "{:?}",
        bench.service.session_state()
    );

    // Le lien de retour qui arriverait après coup ne mène à rien.
    bench.service.open_url(link(&format!("{URL_SCHEME}://sso?state={state}&loginToken=jeton")));
    assert!(bench.service.sso_wait.lock().unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reprise_de_la_session_puis_deconnexion() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    server.mock_logout().ok().expect(1).named("déconnexion").mount().await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    bench.add_store("ancienne-base");

    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    assert_eq!(bench.stores(), ["base-actuelle"], "seule la base de la session reste");
    assert!(bench.stored().is_some());

    bench.service.clone().logout().await.unwrap();
    assert!(matches!(
        bench.service.session_state(),
        SessionState::LoggedOut { error: None, kept: false, notice: None }
    ));
    assert!(bench.stored().is_none());
    assert!(bench.stores().is_empty());
}

#[tokio::test]
async fn sans_session_enregistree() {
    let bench = Bench::new();
    bench.add_store("ancienne-base");
    bench.add_store("autre-base");

    bench.service.clone().restore().await;
    assert!(matches!(
        bench.service.session_state(),
        SessionState::LoggedOut { error: None, kept: false, notice: None }
    ));
    assert!(bench.stores().is_empty(), "bases orphelines gardées");
}

#[tokio::test]
async fn trousseau_illisible() {
    let bench = Bench::new();
    bench.store_session("https://matrix.exemple.invalid", "base-actuelle");
    bench.add_store("base-actuelle");
    bench.lock_keyring();

    bench.service.clone().restore().await;
    match bench.service.session_state() {
        SessionState::LoggedOut { error: Some(error), kept: true, notice: None } => {
            assert!(error.starts_with("Impossible de lire le trousseau"), "{error}")
        }
        state => panic!("{state:?}"),
    }
    assert_eq!(bench.stores(), ["base-actuelle"], "rien n'est effacé");
    assert!(bench.stored().is_some(), "la session reste dans le trousseau");
}

/// Sans trousseau (#547) : au lancement, les bases des sessions qui n'ont pas
/// pu y être rangées partent ; les autres restent, pour un trousseau qui
/// démarrerait en retard. Linux seulement : ailleurs, le trousseau est là.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn sans_trousseau_les_bases_non_rangees_partent() {
    let bench = Bench::new();
    bench.add_store("rangee-ailleurs");
    bench.add_store("non-rangee");
    fs::write(bench.stores_dir().join("non-rangee").join(super::UNSAVED_MARK), b"").unwrap();
    bench.seen.no_keyring.store(true, Ordering::Relaxed);

    bench.service.clone().restore().await;
    // Une information, pas une erreur (#589).
    assert!(matches!(bench.service.session_state(), SessionState::LoggedOut { error: None, notice: Some(_), .. }));
    assert_eq!(bench.stores(), ["rangee-ailleurs"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reprise_impossible_base_illisible() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    let bench = Bench::new();
    // Base chiffrée avec une autre phrase secrète que celle du trousseau.
    let dir = bench.stores_dir().join("base-actuelle");
    drop(MatrixService::build_client(&server.uri(), &dir, "autre-phrase").await.unwrap());
    bench.store_session(&server.uri(), "base-actuelle");

    bench.service.clone().restore().await;
    match bench.service.session_state() {
        SessionState::LoggedOut { error: Some(error), kept: false, notice: None } => {
            assert_eq!(error, "Votre session a expiré. Reconnectez-vous.")
        }
        state => panic!("{state:?}"),
    }
    assert!(bench.stored().is_none(), "session effacée");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn jeton_refuse_par_le_serveur() {
    let server = mock_server().await;
    // Le refus vient du fourre-tout ci-dessous, sur cette adresse aussi.
    sans_reponse_commune(&server).await;
    server.mock_versions().ok().mount().await;
    // Fin de session décidée par le serveur : pas de déconnexion à lui demander.
    server.mock_logout().ok().never().named("déconnexion").mount().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "errcode": "M_UNKNOWN_TOKEN",
            "error": "Jeton inconnu",
            "soft_logout": false,
        })))
        .mount(server.server())
        .await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    // Téléphone (#336) : une copie à partager de cette session, en clair.
    let exports = bench.root.join("cache").join("partage");
    fs::create_dir_all(&exports).unwrap();
    fs::write(exports.join("plan.png"), b"image").unwrap();
    bench.service.antivirus.remember_exports(&exports);

    bench.service.clone().restore().await;
    let state = bench.wait_state("fin de session", |state| matches!(state, SessionState::LoggedOut { .. })).await;
    match state {
        SessionState::LoggedOut { error: Some(error), kept: false, notice: None } => {
            assert!(error.starts_with("Votre session a été fermée"), "{error}")
        }
        state => panic!("{state:?}"),
    }
    assert!(bench.stored().is_none(), "session gardée");
    assert!(bench.stores().is_empty(), "base gardée");
    // Fermée par le serveur (téléphone perdu, session close depuis Tchap web) :
    // la copie part aussi.
    assert!(!exports.exists(), "copie à partager gardée");
}

/// Une pièce jointe passe par l'antivirus avant tout téléchargement : saine,
/// sa vignette et l'image entière sont téléchargées une fois, puis servies
/// depuis le cache du SDK ; infectée, elle n'est jamais téléchargée. Un
/// fichier n'est jamais servi comme image. La déconnexion oublie tout.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn piece_jointe_analysee_avant_tout_telechargement() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    server.mock_logout().ok().mount().await;
    let scan = |media_id: &str| {
        Mock::given(method("GET")).and(path(format!("/_matrix/media_proxy/unstable/scan/example.org/{media_id}")))
    };
    scan("sain")
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "clean": true, "info": "File is clean" })))
        .mount(server.server())
        .await;
    scan("virus")
        .respond_with(
            ResponseTemplate::new(403).set_body_json(json!({ "reason": "MCS_MEDIA_NOT_CLEAN", "info": "***VIRUS***" })),
        )
        .mount(server.server())
        .await;
    let image = b"\x89PNG\r\n\x1a\nimage".to_vec();
    Mock::given(method("GET"))
        .and(path_regex(r"^/_matrix/client/v1/media/thumbnail/example\.org/sain$"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(image.clone()))
        .expect(1)
        .named("vignette téléchargée une fois")
        .mount(server.server())
        .await;
    let full = b"\x89PNG\r\n\x1a\nimage entiere".to_vec();
    Mock::given(method("GET"))
        .and(path_regex(r"^/_matrix/client/v1/media/download/example\.org/sain$"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(full.clone()))
        .expect(1)
        .named("image entière téléchargée une fois")
        .mount(server.server())
        .await;
    Mock::given(path_regex(r"/media/.*/example\.org/virus"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"EICAR".to_vec()))
        .expect(0)
        .named("fichier infecté téléchargé")
        .mount(server.server())
        .await;
    Mock::given(path_regex(r"example\.org/fichier"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"%PDF".to_vec()))
        .expect(0)
        .named("fichier demandé comme image")
        .mount(server.server())
        .await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    let antivirus = &bench.service.antivirus;
    antivirus.remember_file("$sain:example.org", "mxc://example.org/sain", "sain.png", true);
    antivirus.remember_file("$virus:example.org", "mxc://example.org/virus", "virus.png", true);
    antivirus.remember_file("$fichier:example.org", "mxc://example.org/fichier", "fichier.pdf", false);
    let service = &bench.service;

    assert_eq!(service.media_scan("$sain:example.org".to_owned()).await.unwrap(), Verdict::Clean);
    assert_eq!(service.message_image("$sain:example.org", false).await.unwrap(), image);
    assert_eq!(service.message_image("$sain:example.org", false).await.unwrap(), image, "depuis le cache");
    assert_eq!(service.message_image("$sain:example.org", true).await.unwrap(), full);
    assert_eq!(service.message_image("$sain:example.org", true).await.unwrap(), full, "depuis le cache");
    assert_eq!(service.media_scan("$virus:example.org".to_owned()).await.unwrap(), Verdict::Blocked);
    assert!(service.message_image("$virus:example.org", false).await.is_err());
    assert!(service.message_image("$virus:example.org", true).await.is_err());
    assert!(service.message_image("$fichier:example.org", true).await.is_err(), "fichier servi comme image");
    // Un message jamais affiché, ou un identifiant invalide : rien.
    assert!(service.media_scan("$autre:example.org".to_owned()).await.is_err());
    assert!(service.media_scan("pas-un-identifiant".to_owned()).await.is_err());

    service.clone().logout().await.unwrap();
    assert!(service.media_scan("$sain:example.org".to_owned()).await.is_err(), "pièce jointe oubliée");
}

/// Sur Tchap, sans verdict de l'antivirus, rien ne se télécharge : le proxy ne
/// répond pas, et le clic qui suffit hors Tchap (#1724) est refusé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn piece_jointe_refusee_sans_verdict_sur_tchap() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    Mock::given(path_regex(r"/media_proxy/.*/example\.org/"))
        .respond_with(ResponseTemplate::new(404))
        .mount(server.server())
        .await;
    Mock::given(path_regex(r"/media/(download|thumbnail)/example\.org/"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"EICAR".to_vec()))
        .expect(0)
        .named("fichier téléchargé sans verdict")
        .mount(server.server())
        .await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    bench.service.clone().restore().await;
    assert!(open_for(&bench.service.session_state(), &user_id()), "{:?}", bench.service.session_state());
    let service = &bench.service;
    service.antivirus.remember_file("$photo:example.org", "mxc://example.org/photo", "photo.png", true);
    service.antivirus.remember_playable("$vocal:example.org", "mxc://example.org/vocal", "vocal.ogg");

    for id in ["$photo:example.org", "$vocal:example.org"] {
        assert!(service.media_scan(id.to_owned()).await.is_err(), "verdict rendu sans antivirus : {id}");
        assert!(service.media_accept(id.to_owned()).is_err(), "clic accepté sur Tchap : {id}");
        assert!(service.media_save(id.to_owned()).await.is_err(), "enregistré sans verdict : {id}");
    }
    assert!(service.message_image("$photo:example.org", false).await.is_err());
    assert!(service.message_image("$photo:example.org", true).await.is_err());
    assert!(service.media_play("$vocal:example.org".to_owned()).await.is_err());
}

/// Une pièce jointe saine s'enregistre dans Téléchargements, sans écraser un
/// fichier existant ; une pièce jointe refusée, jamais. « Afficher dans le
/// dossier » ne connaît que les fichiers enregistrés pendant la session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn piece_jointe_enregistree_dans_telechargements() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    server.mock_logout().ok().mount().await;
    let scan = |media_id: &str| {
        Mock::given(method("GET")).and(path(format!("/_matrix/media_proxy/unstable/scan/example.org/{media_id}")))
    };
    scan("rapport")
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "clean": true, "info": "File is clean" })))
        .mount(server.server())
        .await;
    scan("virus")
        .respond_with(
            ResponseTemplate::new(403).set_body_json(json!({ "reason": "MCS_MEDIA_NOT_CLEAN", "info": "***VIRUS***" })),
        )
        .mount(server.server())
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/_matrix/client/v1/media/download/example\.org/rapport$"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"%PDF-1.7 rapport".to_vec()))
        .expect(1)
        .named("fichier téléchargé une fois")
        .mount(server.server())
        .await;
    Mock::given(path_regex(r"/media/.*/example\.org/virus"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"EICAR".to_vec()))
        .expect(0)
        .named("fichier infecté téléchargé")
        .mount(server.server())
        .await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    bench.service.clone().restore().await;
    let service = &bench.service;
    service.antivirus.remember_file(
        "$rapport:example.org",
        "mxc://example.org/rapport",
        "../Rapport annuel.pdf",
        false,
    );
    service.antivirus.remember_file("$virus:example.org", "mxc://example.org/virus", "facture.pdf", false);
    service.antivirus.remember_playable("$vocal:example.org", "mxc://example.org/rapport", "vocal.ogg");
    service.antivirus.remember_playable("$video-virus:example.org", "mxc://example.org/virus", "video.mp4");
    let downloads = bench.root.join("Téléchargements");

    // Le nom perd son chemin ; le second enregistrement n'écrase pas le premier
    // (et le fichier vient alors du cache du SDK).
    assert_eq!(service.media_save("$rapport:example.org".to_owned()).await.unwrap(), "Rapport annuel.pdf");
    assert_eq!(service.media_save("$rapport:example.org".to_owned()).await.unwrap(), "Rapport annuel (1).pdf");
    assert_eq!(fs::read(downloads.join("Rapport annuel.pdf")).unwrap(), b"%PDF-1.7 rapport");
    assert_eq!(fs::read(downloads.join("Rapport annuel (1).pdf")).unwrap(), b"%PDF-1.7 rapport");
    assert!(!bench.root.join("Rapport annuel.pdf").exists(), "écrit hors de Téléchargements");
    // Refusé par l'antivirus : rien de téléchargé, rien d'écrit.
    assert!(service.media_save("$virus:example.org".to_owned()).await.is_err());
    assert!(!downloads.join("facture.pdf").exists());
    // « Afficher dans le dossier » : le dernier fichier enregistré pour ce message.
    service.media_reveal("$rapport:example.org".to_owned()).unwrap();
    assert_eq!(*bench.seen.revealed.lock().unwrap(), vec![downloads.join("Rapport annuel (1).pdf")]);
    assert!(service.media_reveal("$virus:example.org".to_owned()).is_err());

    // Son ou vidéo à lire dans la conversation (#779) : servi à la page après
    // l'antivirus, depuis le cache du SDK ici ; un autre fichier, jamais.
    assert_eq!(service.media_play("$vocal:example.org".to_owned()).await.unwrap(), b"%PDF-1.7 rapport");
    assert!(service.media_play("$rapport:example.org".to_owned()).await.is_err(), "fichier servi comme son");
    assert!(service.media_play("$video-virus:example.org".to_owned()).await.is_err(), "vidéo refusée servie");

    // Téléphone (#336) : la copie à partager perd son chemin, elle aussi, et
    // remplace la précédente : une seule à la fois dans le dossier.
    let exports = bench.root.join("cache").join("partage");
    let copy = service.media_export("$rapport:example.org".to_owned(), &exports).await.unwrap();
    assert_eq!(copy, exports.join("Rapport annuel.pdf"));
    fs::write(exports.join("ancienne copie.pdf"), b"ancienne").unwrap();
    let copy = service.media_export("$rapport:example.org".to_owned(), &exports).await.unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"%PDF-1.7 rapport");
    assert_eq!(fs::read_dir(&exports).unwrap().count(), 1, "copie précédente gardée");
    // Refusé par l'antivirus : aucune copie.
    assert!(service.media_export("$virus:example.org".to_owned(), &exports).await.is_err());
    assert!(!exports.join("facture.pdf").exists());

    service.clone().logout().await.unwrap();
    assert!(service.media_reveal("$rapport:example.org".to_owned()).is_err(), "chemin oublié");
    // La copie à partager part avec la session (#336).
    assert!(!exports.exists(), "copie à partager gardée après la déconnexion");
}

/// Un fichier joint part en événement à part, avec son nom (sans caractère de
/// contrôle du sens d'écriture, #371), son type et sa taille, et une image
/// avec ses dimensions ; l'avancée arrive à la page. Un
/// fichier plus gros que la limite du serveur n'est même pas téléversé. Un
/// SVG part en fichier quelconque, et une photo sans ses métadonnées (#365),
/// même HEIC, envoyée en fichier (#370). Une photo brute (DNG), que le moteur
/// ne sait pas nettoyer, ne part qu'avec l'accord de l'agent (#450).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fichier_joint_envoye_dans_le_salon() {
    let server = mock_server().await;
    server.mock_versions().ok().mount().await;
    server.mock_logout().ok().mount().await;
    server.mock_authenticated_media_config().ok(UInt::from(1000u32)).mount().await;
    server.mock_media_config().ok(UInt::from(1000u32)).mount().await;
    server.mock_room_state_encryption().plain().mount().await;
    server
        .mock_upload()
        .expect_mime_type("application/pdf")
        .ok(mxc_uri!("mxc://example.org/rapport"))
        .mock_once()
        .named("fichier téléversé une fois")
        .mount()
        .await;
    server
        .mock_upload()
        .expect_mime_type("image/png")
        .ok(mxc_uri!("mxc://example.org/plan"))
        .mock_once()
        .named("image téléversée une fois")
        .mount()
        .await;
    server
        .mock_room_send()
        .body_matches_partial_json(json!({
            "msgtype": "m.file",
            "body": "rapport_fdp.exe",
            "url": "mxc://example.org/rapport",
            "info": { "mimetype": "application/pdf", "size": 16 },
        }))
        .ok(event_id!("$rapport"))
        .mock_once()
        .named("événement du fichier")
        .mount()
        .await;
    server
        .mock_room_send()
        .body_matches_partial_json(json!({
            "msgtype": "m.image",
            "body": "plan.png",
            "url": "mxc://example.org/plan",
            "info": { "mimetype": "image/png", "size": 20, "w": 1200, "h": 540 },
        }))
        .ok(event_id!("$plan"))
        .mock_once()
        .named("événement de l'image")
        .mount()
        .await;
    server
        .mock_upload()
        .expect_mime_type("application/octet-stream")
        .ok(mxc_uri!("mxc://example.org/logo"))
        .mock_once()
        .named("SVG téléversé comme fichier")
        .mount()
        .await;
    server
        .mock_room_send()
        .body_matches_partial_json(json!({
            "msgtype": "m.file",
            "body": "logo.svg",
            "url": "mxc://example.org/logo",
            "info": { "mimetype": "application/octet-stream" },
        }))
        .ok(event_id!("$logo"))
        .mock_once()
        .named("événement du SVG, en fichier")
        .mount()
        .await;
    // Une photo avec son EXIF, position comprise : elle part sans lui.
    let segment = |marker: u8, payload: &[u8]| {
        let len = u16::try_from(payload.len() + 2).unwrap();
        [[0xFF, marker].as_slice(), &len.to_be_bytes(), payload].concat()
    };
    let photo = [
        vec![0xFF, 0xD8],
        segment(0xE1, b"Exif\0\0MM\0\x2a\0\0\0\x08\0\0\0\0\0\0 GPS48N"),
        segment(0xDA, b"\0\x01\x01\0"),
        b"image".to_vec(),
        vec![0xFF, 0xD9],
    ]
    .concat();
    let cleaned = super::photos::without_metadata("image/jpeg", photo.clone());
    assert!(!cleaned.windows(6).any(|w| w == b"GPS48N") && cleaned.len() < photo.len());
    Mock::given(method("POST"))
        .and(path("/_matrix/media/v3/upload"))
        .and(header("content-type", "image/jpeg"))
        .and(body_bytes(cleaned.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "content_uri": "mxc://example.org/photo" })))
        .expect(1)
        .named("photo téléversée sans ses métadonnées")
        .mount(server.server())
        .await;
    server
        .mock_room_send()
        .body_matches_partial_json(json!({
            "msgtype": "m.image",
            "body": "photo.jpg",
            "url": "mxc://example.org/photo",
            "info": { "mimetype": "image/jpeg", "size": cleaned.len() },
        }))
        .ok(event_id!("$photo"))
        .mock_once()
        .named("événement de la photo")
        .mount()
        .await;
    // Une photo HEIC, sans type annoncé (Windows) : reconnue à ses premiers
    // octets, elle part en fichier, mais sans sa position (#370).
    let heic = super::photos::tests::phone_heic(false);
    let heic_sent = super::photos::without_metadata("image/heic", heic.clone());
    assert!(!heic_sent.windows(6).any(|w| w == b"GPS48N") && heic_sent.len() == heic.len());
    Mock::given(method("POST"))
        .and(path("/_matrix/media/v3/upload"))
        .and(header("content-type", "application/octet-stream"))
        .and(body_bytes(heic_sent.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "content_uri": "mxc://example.org/heic" })))
        .with_priority(1)
        .expect(1)
        .named("HEIC téléversé sans sa position")
        .mount(server.server())
        .await;
    server
        .mock_room_send()
        .body_matches_partial_json(json!({
            "msgtype": "m.file",
            "body": "IMG_0001.HEIC",
            "url": "mxc://example.org/heic",
            "info": { "mimetype": "application/octet-stream", "size": heic_sent.len() },
        }))
        .ok(event_id!("$heic"))
        .mock_once()
        .named("événement du HEIC, en fichier")
        .mount()
        .await;
    let dng = b"II*\0\x08\0\0\0 GPS48N".to_vec();
    Mock::given(method("POST"))
        .and(path("/_matrix/media/v3/upload"))
        .and(header("content-type", "application/octet-stream"))
        .and(body_bytes(dng.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "content_uri": "mxc://example.org/dng" })))
        .with_priority(1)
        .expect(1)
        .named("DNG téléversé une fois, avec l'accord de l'agent")
        .mount(server.server())
        .await;
    server
        .mock_room_send()
        .body_matches_partial_json(json!({
            "msgtype": "m.file",
            "body": "photo.dng",
            "url": "mxc://example.org/dng",
            "info": { "mimetype": "application/octet-stream", "size": dng.len() },
        }))
        .ok(event_id!("$dng"))
        .mock_once()
        .named("événement du DNG, en fichier")
        .mount()
        .await;
    Mock::given(method("POST"))
        .and(path("/_matrix/media/v3/upload"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .named("téléversement de trop")
        .mount(server.server())
        .await;
    let bench = Bench::new();
    bench.store_session(&server.uri(), "base-actuelle");
    bench.add_store("base-actuelle");
    bench.service.clone().restore().await;
    let client = bench.service.client().await.unwrap();
    let room_id = room_id!("!salon:example.org");
    server.sync_joined_room(&client, room_id).await;
    let upload = |id: &str, name: &str, mimetype: &str, size: Option<(u32, u32)>| Upload {
        id: id.to_owned(),
        room_id: room_id.to_string(),
        thread_root: None,
        name: name.to_owned(),
        mimetype: mimetype.to_owned(),
        width: size.map(|(width, _)| width),
        height: size.map(|(_, height)| height),
        send_uncleaned: false,
        voice: None,
    };
    let service = &bench.service;

    // Nom piégé : U+202E le ferait lire « rapportexe.pdf » aux destinataires.
    service
        .clone()
        .send_file(upload("u1", "rapport\u{202E}fdp.exe", "application/pdf", None), b"%PDF-1.7 rapport".to_vec())
        .await
        .unwrap();
    service
        .clone()
        .send_file(
            upload("u2", "plan.png", "image/png", Some((1200, 540))),
            b"\x89PNG\r\n\x1a\n\0\0\0\0IEND\xae\x42\x60\x82".to_vec(),
        )
        .await
        .unwrap();
    service
        .clone()
        .send_file(upload("u4", "logo.svg", "image/svg+xml", None), b"<svg><script/></svg>".to_vec())
        .await
        .unwrap();
    service.clone().send_file(upload("u5", "photo.jpg", "image/jpeg", Some((4, 3))), photo).await.unwrap();
    service.clone().send_file(upload("u6", "IMG_0001.HEIC", "", None), heic).await.unwrap();
    // Une photo brute (DNG), que le moteur ne sait pas nettoyer : rien ne part
    // sans l'accord de l'agent ; avec lui, elle part telle quelle (#450).
    let held =
        service.clone().send_file(upload("u7", "photo.dng", "image/x-adobe-dng", None), dng.clone()).await.unwrap();
    assert_eq!(held, SendOutcome::Uncleaned);
    let agreed = Upload { send_uncleaned: true, ..upload("u8", "photo.dng", "image/x-adobe-dng", None) };
    assert_eq!(service.clone().send_file(agreed, dng).await.unwrap(), SendOutcome::Sent);
    let error =
        service.clone().send_file(upload("u3", "video.mp4", "video/mp4", None), vec![0; 1001]).await.unwrap_err();
    assert!(error.to_string().contains("trop volumineux"), "{error:#}");

    let progress: Vec<Value> = bench
        .seen
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|(name, _)| name == "upload-progress")
        .map(|(_, json)| json.clone())
        .collect();
    // Chaque fichier parti a sa dernière avancée, à 100 %, même trop petit pour
    // que le SDK en donne une en route ; un fichier refusé n'en a aucune.
    for id in ["u1", "u2", "u4", "u5", "u6", "u8"] {
        assert!(progress.iter().any(|p| p["id"] == id && p["percent"] == 100), "avancée de {id} : {progress:?}");
    }
    assert!(progress.iter().all(|p| p["id"] != "u3"), "avancée d'un fichier refusé : {progress:?}");
    assert!(progress.iter().all(|p| p["id"] != "u7"), "avancée d'un fichier retenu : {progress:?}");
}
