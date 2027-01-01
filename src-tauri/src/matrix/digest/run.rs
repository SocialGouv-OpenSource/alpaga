//! Une exécution de la synthèse (#1021), de la collecte au rangement, et ce
//! que la session en garde : l'exécution en cours et la tâche du rythme.
//!
//! Une exécution lit les messages récents des canaux choisis (`collect`),
//! lance iterion sur le workflow de la synthèse (`recipe`), revalide sa
//! sortie (`output`), puis range la synthèse et avance les repères. Elle
//! prend d'abord la place de l'exécution en cours, une seule à la fois, et
//! tout ce qui suit finit par le rangement, qui la libère.
//!
//! Une exécution porte l'identité de la session qui l'a lancée ([`Ticket`]).
//! Après une déconnexion, une désactivation, un changement de réglages ou la
//! sortie de l'app, sa poignée est arrêtée : iterion s'arrête, et elle ne
//! range ni n'annonce plus rien.
//!
//! Deux verrous se prennent toujours dans le même ordre : la base du compte
//! (`saved_store`), puis la session (`active`). L'état part vers la page la
//! base ouverte : deux changements de suite arrivent dans l'ordre.
//!
//! Ce qui s'affiche d'un échec est une phrase de ce fichier. Ni le texte du
//! service, ni celui d'iterion, ni la cause d'une erreur n'y entrent ; le
//! journal ne les reçoit pas non plus.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use matrix_sdk::{Client, ruma::OwnedRoomId};
use serde_json::Value;

use super::{
    super::{Active, Arc, MatrixService, reminders::now_ms, saved::SavedStore},
    AVAILABLE, CONFIG_KEY, DigestConfig, DigestEntry, DigestExclusion, DigestItem, DigestModel, DigestModels,
    DigestRun, DigestSchedule, DigestScope, DigestState, ENTRIES_KEY, LAST_RUN_KEY, RECENT_SINCE_KEY, SINCE_KEY,
    after_writes, check_model, check_schedule, checked, checked_url, choice,
    collect::{collect, rooms_in_scope},
    kept, lacks_model,
    model::{Batch, Cursors, Progress, RUN_DIR, Refused, Summary},
    output::{NO_TITLE, validated},
    recipe, require, schedule, secret,
};
use crate::iterion::workflow::{self, Handle, Label, Launch, Outcome, Service};

/// Patience devant l'arrêt d'iterion, à la déconnexion, à la désactivation et
/// à un changement de réglages : le temps qu'il s'arrête et que son dossier
/// de travail s'efface.
pub(in crate::matrix) const HALT_PATIENCE: Duration = Duration::from_secs(5);
/// La même, à la sortie de l'app, qu'elle ne doit pas retenir.
const QUIT_PATIENCE: Duration = Duration::from_secs(2);
/// Synthèses gardées, au plus : au-delà, les plus anciennes sortent.
const KEPT_ENTRIES: usize = 50;
/// Titres des dernières synthèses redonnés au modèle.
const RECENT_TITLES: usize = 10;
/// Délai de relecture de la règle d'accès d'un canal, juste avant sa lecture :
/// au-delà, la règle est inconnue et le canal n'est pas lu. Il borne aussi les
/// relances du SDK, qui insiste 15 min sur une erreur 5xx. Une fois la règle
/// relue, le délai de lecture du canal (`ROOM_TIMEOUT`, `collect.rs`) borne
/// son âge quand la lecture finit.
const RULE_TIMEOUT: Duration = Duration::from_secs(20);
/// Noms de modèles rendus à la page, au plus.
const MODELS: usize = 1_000;
/// Intervalle entre deux regards sur le rythme.
#[cfg(not(test))]
const TICK: Duration = Duration::from_secs(60);
/// Essais : la tâche du rythme dort, et ses passages se font à la main.
#[cfg(test)]
const TICK: Duration = Duration::from_secs(3600);

const KEY_REFUSED: &str = "Le service refuse la clé.";
const SATURATED: &str = "Le service est saturé\u{a0}: réessayez plus tard.";
const REJECTED: &str = "Le service refuse la demande (code 400)\u{a0}: essayez un autre modèle, ou demandez à la personne qui gère ce service.";
/// Un lot que le modèle ne peut pas lire en entier.
const TOO_LONG: &str =
    "Les messages à résumer sont trop longs pour ce modèle\u{a0}: choisissez un autre modèle, ou moins de canaux.";
const NO_BUDGET: &str = "Le budget de la clé est épuisé\u{a0}: demandez à la personne qui gère ce service.";
const TIMED_OUT: &str = "La synthèse n'a pas fini à temps\u{a0}: arrêtée.";
const STOPPED: &str = "La synthèse a été arrêtée.";
/// Seul Linux a ce refus : ailleurs, iterion se lance toujours.
const UNCONFINED: &str = "Ce système ne permet pas de confiner le moteur de synthèse (iterion)\u{a0}: il faut Linux 6.7 ou plus récent, avec Landlock actif. La synthèse n'est pas lancée.";
/// Une faute de l'appareil : dossier de travail, lancement, lecture de la base.
const NOT_LAUNCHED: &str = "La synthèse n'a pas pu être lancée sur cet appareil.";
const UNUSABLE: &str = "Le service a rendu une réponse inutilisable.";
/// Le même lot refusé deux fois de suite : ses repères avancent sans synthèse.
const UNUSABLE_TWICE: &str = "Le service a rendu deux fois de suite une réponse inutilisable pour les mêmes messages";
const NO_ROOM_READ: &str = "Aucun canal n'a pu être lu.";
const NO_ENGINE: &str = "Le moteur de synthèse n'est pas installé.";
/// Aucune clé confirmée pour l'adresse demandée : la clé ne se saisit que
/// dans la fenêtre de confirmation, jamais dans la page.
const NO_CONFIRMED_KEY: &str = "Aucune clé n'est confirmée pour cette adresse\u{a0}: confirmez l'adresse et saisissez la clé dans la fenêtre de confirmation.";
/// Le service n'a pas de DeepSeek, ou n'a pas répondu, quand la clé a été confirmée.
const NO_MODEL: &str = "Aucun modèle n'est choisi\u{a0}: choisissez-en un dans les réglages de la Synthèse.";
const BUSY: &str = "Une synthèse est déjà en cours.";
const DISABLED: &str = "La synthèse n'est pas activée.";
/// Une liste des modèles arrêtée par « Désactiver et effacer » ou la déconnexion.
const ERASED: &str =
    "La liste des modèles est arrêtée\u{a0}: la synthèse est en cours d'effacement, ou la session a pris fin.";
/// Un rythme rangé que les réglages refuseraient.
const BAD_SCHEDULE: &str = "Le rythme de la synthèse est illisible\u{a0}: enregistrez de nouveau ses réglages.";
/// Un mot qu'iterion ne donne pas.
const UNKNOWN: &str = "inconnu";

/// Efface ce que des lancements d'iterion ont laissé sous la base `store_dir`.
/// Bloquant.
fn sweep(store_dir: &Path) -> Result<()> {
    workflow::sweep(&store_dir.join(RUN_DIR))
}

/// La même chose avant d'effacer la base entière. Un lien ou un fichier, là où
/// l'on attend un dossier, est laissé à l'effacement ordinaire : il l'ôte sans
/// suivre le lien.
pub(in crate::matrix) fn sweep_doomed(store_dir: &Path) -> Result<()> {
    let real = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|found| found.is_dir());
    if real(store_dir) && real(&store_dir.join(RUN_DIR)) { sweep(store_dir) } else { Ok(()) }
}

/// Ce que la session garde de la synthèse : l'exécution en cours et la tâche
/// du rythme. Une seule de chaque.
#[derive(Default)]
pub(in crate::matrix) struct Slot {
    /// La poignée de l'exécution en cours, de la prise de la place au rangement.
    current: Option<Handle>,
    /// La tâche du rythme : elle existe tant que la synthèse est activée.
    task: Option<tauri::async_runtime::JoinHandle<()>>,
}

impl Slot {
    /// Abandonne la tâche du rythme, arrête l'exécution en cours, et attend
    /// que son dossier de travail soit effacé, `patience` au plus. Faux si la
    /// patience n'a pas suffi : le journal le dit, et l'appelant continue. Le
    /// seul arrêt de la synthèse.
    pub(in crate::matrix) async fn halt(&mut self, patience: Duration) -> bool {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        let Some(handle) = self.current.take() else { return true };
        handle.stop();
        let ended = tauri::async_runtime::spawn_blocking(move || handle.wait(patience)).await;
        if !matches!(ended, Ok(true)) {
            tracing::warn!(
                "synthèse : iterion n'a pas rendu la main en {} s, son dossier de travail peut rester",
                patience.as_secs()
            );
            return false;
        }
        true
    }

    /// Une exécution tient la place.
    pub(super) fn running(&self) -> bool {
        self.current.is_some()
    }
}

/// L'identité d'une exécution : la session qui l'a lancée (sa base et son
/// client), et sa poignée.
struct Ticket {
    store_dir: PathBuf,
    client: Client,
    handle: Handle,
}

impl Ticket {
    /// La place de la synthèse dans la session, si cette exécution vaut
    /// encore : la session est celle qui l'a lancée, et sa poignée n'est pas
    /// arrêtée.
    fn slot<'a>(&self, active: &'a mut Option<Active>) -> Option<&'a mut Slot> {
        let active = active.as_mut().filter(|active| active.store_dir == self.store_dir)?;
        (!self.handle.stopped()).then_some(&mut active.digest)
    }
}

/// L'issue d'une exécution, telle qu'elle se range.
enum Verdict {
    /// Une synthèse à ranger, avec les repères du lot.
    Written(DigestEntry, Cursors),
    /// Rien à signaler : les repères du lot avancent. `truncated` : des
    /// messages lus sont restés hors du lot ([`Batch::truncated`]).
    Nothing { cursors: Cursors, truncated: bool },
    /// Un échec : la phrase de `lastRun.error`. Les repères ne bougent pas.
    Failed(String),
    /// La sortie du service refusée en entier, pour ce lot : la première fois,
    /// les repères restent et le même lot repart au passage suivant ; au
    /// second refus de suite du même lot ([`Refused`]), ils avancent jusqu'à
    /// la fin du premier, et la dernière exécution dit combien de ses messages
    /// n'ont pas pu être résumés.
    Refused(Refused),
    /// La synthèse n'est pas activée : rien n'est noté.
    Disabled,
    /// Un aperçu : rien n'est écrit.
    Preview,
}

impl Verdict {
    /// Pour le journal : l'issue, sans son contenu.
    fn label(&self) -> &'static str {
        match self {
            Self::Written(..) => "synthèse écrite",
            Self::Nothing { .. } => "rien à signaler",
            Self::Failed(_) => "échec",
            Self::Refused(_) => "sortie du service refusée",
            Self::Disabled => "synthèse désactivée",
            Self::Preview => "aperçu",
        }
    }
}

/// L'échec d'une exécution : la phrase que la page affiche, et rien d'autre.
/// Elle ne se fait que des phrases de ce fichier ; d'iterion n'y entrent que
/// deux mots, filtrés ([`Label`]).
#[derive(Debug, PartialEq)]
struct Failure(String);

impl Failure {
    fn new(phrase: &str) -> Self {
        Self(phrase.to_owned())
    }

    /// L'échec `phrase`, pour une faute de l'appareil. Sa cause va au
    /// journal, jamais dans la phrase.
    fn caused(phrase: &'static str) -> impl FnOnce(anyhow::Error) -> Self {
        move |cause| {
            tracing::warn!("synthèse : {phrase} Cause : {cause:#}");
            Self::new(phrase)
        }
    }

    /// La base du compte ne se lit pas. Le journal reçoit le nom de la valeur,
    /// pas le détail de l'erreur : il peut citer ce qui a été lu.
    fn unread(cause: anyhow::Error) -> Self {
        tracing::warn!("synthèse : {NOT_LAUNCHED} Cause : {cause}");
        Self::new(NOT_LAUNCHED)
    }
}

/// Ce qu'une exécution lit avant de partir.
struct Plan {
    service: Service,
    config: DigestConfig,
    /// D'où lire chaque canal ; sans repère, ses dernières 24 heures.
    cursors: Cursors,
    /// Les titres des dernières synthèses écrites pour ce service et ces
    /// canaux, de la plus ancienne à la plus récente.
    recent: Vec<String>,
}

impl MatrixService {
    /// Écrit une synthèse maintenant, et rend l'état une fois l'exécution
    /// finie. Un échec de l'exécution n'est pas une erreur : il est dans
    /// `last_run`. Une erreur : pas de session, synthèse désactivée, exécution
    /// déjà en cours, exécution arrêtée.
    pub async fn digest_run_now(self: Arc<Self>) -> Result<DigestState> {
        require(AVAILABLE)?;
        self.digest_run().await
    }

    /// Un aperçu : la synthèse que `config` donne sur les dernières 24 heures,
    /// sans rien ranger ni avancer. La clé rangée sert, si elle a été
    /// confirmée pour cette adresse ; la page n'en donne jamais. Les canaux
    /// passent les contrôles de l'enregistrement : chaque canal choisi doit
    /// être admis, et « Tous » se résout comme à l'enregistrement
    /// (`all_scope`). Rien : rien à signaler. Les synthèses déjà écrites ne
    /// comptent pas : rien n'en est redonné au modèle.
    pub async fn digest_preview(self: Arc<Self>, config: DigestConfig) -> Result<Option<DigestEntry>> {
        let client = self.client().await?;
        let mut config = checked(AVAILABLE, config)?;
        if config.service.model.is_empty() {
            return Err(anyhow!(NO_MODEL));
        }
        match config.scope {
            DigestScope::Selected { ref rooms } => self.check_admitted(&client, rooms).await?,
            DigestScope::All { rooms, dismissed } => {
                let kept = kept(&self.saved_store().await?).await?.config.map(|kept| kept.scope);
                config.scope = self.all_scope(&client, rooms, dismissed, kept).await?;
            }
        }
        // Sans clé confirmée pour l'adresse, refusé avant de prendre la place : rien n'est annoncé.
        self.digest_service(&config.service.base_url).await?;
        let ticket = self.digest_begin().await?;
        // Relue sous la place : un « Désactiver et effacer » passé entre-temps a retiré la clé, et
        // l'aperçu ne part pas avec celle qu'une lecture plus ancienne aurait gardée.
        let service = match self.digest_service(&config.service.base_url).await {
            Ok(service) => service,
            Err(e) => {
                self.digest_settle(&ticket, Verdict::Preview).await?;
                return Err(e);
            }
        };
        let plan = Plan { service, config, cursors: Cursors::new(), recent: Vec::new() };
        let tried = self.digest_attempt(&ticket, plan).await;
        // Rien n'est rangé : la place se libère, et l'issue ne va qu'à qui a demandé l'aperçu.
        if self.digest_settle(&ticket, Verdict::Preview).await?.is_none() {
            return Err(anyhow!(STOPPED));
        }
        match tried {
            Ok(Verdict::Written(entry, _)) => Ok(Some(entry)),
            Ok(Verdict::Refused(_)) => {
                tracing::info!("synthèse : aperçu en échec : {UNUSABLE}");
                Err(anyhow!(UNUSABLE))
            }
            Ok(_) => Ok(None),
            Err(Failure(phrase)) => {
                tracing::info!("synthèse : aperçu en échec : {phrase}");
                Err(anyhow!(phrase))
            }
        }
    }

    /// Les modèles que le service de `base_url` annonce, parmi ceux que les
    /// réglages acceptent, et celui à préférer à `current`, le modèle choisi
    /// (vide : aucun). La clé rangée sert, si elle a été confirmée pour cette
    /// adresse ; la page n'en donne jamais. Ce n'est pas une exécution :
    /// aucune place n'est prise.
    pub async fn digest_models(self: Arc<Self>, base_url: String, current: String) -> Result<DigestModels> {
        require(AVAILABLE)?;
        let base_url = checked_url(&base_url)?;
        // Abonné avant de lire la clé : un effacement qui passe ensuite arrête la liste.
        let erased = self.digest_erasures.subscribe();
        let service = self.digest_service(&base_url).await?;
        let models = until_erased(erased, models_of(&service, &current)).await?;
        let suggested = choice::suggested(&models, &current);
        Ok(DigestModels { models, suggested })
    }

    /// Le modèle de réglages qui n'en ont pas, la clé `key` de `base_url` à
    /// peine confirmée et rangée : le DeepSeek le plus récent du service, s'il
    /// répond et en a un à retenir ; le journal dit lequel des deux manque.
    /// Rien ne se range si, entre-temps, les réglages ont changé d'adresse ou
    /// reçu un modèle, ou si cette clé n'est plus celle qui est rangée.
    /// Annonce l'état dans tous les cas. `failed` : ce qui a échoué en rangeant
    /// la décision, rendu ensuite. L'appelant ne tient ni la base ni la session.
    pub(super) async fn digest_first_model(
        self: &Arc<Self>,
        erased: tokio::sync::watch::Receiver<u64>,
        base_url: &str,
        key: &str,
        failed: Option<anyhow::Error>,
    ) -> Result<DigestState> {
        let service = self.digest_candidate(base_url.to_owned(), key.to_owned());
        let model = match until_erased(erased, models_of(&service, "")).await {
            Ok(models) => {
                let model = choice::suggested(&models, "");
                if model.is_none() {
                    tracing::info!(
                        "synthèse : modèle à choisir dans les réglages : aucun DeepSeek à retenir parmi {}",
                        models.len()
                    );
                }
                model
            }
            Err(e) => {
                // Une phrase fixe : ni l'adresse, ni la clé, ni la réponse du service.
                tracing::warn!("synthèse : modèle à choisir dans les réglages : {e}");
                None
            }
        };
        let client = self.client().await?;
        let store = self.saved_store().await?;
        if let Some(model) = model {
            let written = async {
                let config = kept(&store).await?.config.filter(|config| lacks_model(config, base_url));
                if let Some(mut config) = config
                    && secret::holds(&store, base_url, key).await?
                {
                    config.service.model = model;
                    store.write_value(CONFIG_KEY, &config).await?;
                }
                anyhow::Ok(())
            }
            .await;
            if written.is_err() {
                // La décision, elle, est rangée : la page dit que le modèle manque. Sans la cause : une
                // valeur illisible de la base peut y être citée.
                tracing::warn!("synthèse : modèle à choisir dans les réglages : celui du service ne s'est pas rangé");
            }
        }
        after_writes(self.changed(&client, &store).await, failed)
    }

    /// Le service d'une adresse et d'une clé que l'agent confirme.
    fn digest_candidate(&self, base_url: String, key: String) -> Service {
        #[cfg(test)]
        if let Some(local) = self.digest_stand_in.lock().unwrap().clone() {
            return Service::local(local, key);
        }
        Service::new(base_url, key)
    }

    /// Sortie de l'app : iterion, s'il tourne, est arrêté. Il tient la clé du
    /// service dans son environnement. L'arrêt ne passe pas par la session,
    /// qu'une déconnexion ou une autre commande peut tenir longtemps ; le
    /// rythme, lui, s'arrête si elle se libère à temps.
    pub async fn digest_quit(&self) {
        let launched = self.digest_handle.lock().unwrap().clone();
        if let Some(handle) = launched {
            // Sans effet sur une exécution finie : rien ne tourne plus sous cette poignée.
            handle.stop();
            let ended = tauri::async_runtime::spawn_blocking(move || handle.wait(QUIT_PATIENCE)).await;
            if !matches!(ended, Ok(true)) {
                tracing::warn!(
                    "synthèse : iterion n'a pas rendu la main en {} s, son dossier de travail peut rester",
                    QUIT_PATIENCE.as_secs()
                );
            }
        }
        let Ok(mut active) = tokio::time::timeout(QUIT_PATIENCE, self.active.lock()).await else { return };
        if let Some(active) = active.as_mut() {
            active.digest.halt(QUIT_PATIENCE).await;
        }
    }

    /// Ouverture de session : efface ce qu'un lancement interrompu a laissé
    /// sous la base du compte, et lance la tâche du rythme si la synthèse est
    /// activée. Rend ce que la session garde de la synthèse.
    pub(in crate::matrix) async fn digest_opened(self: &Arc<Self>, client: &Client, store_dir: &Path) -> Slot {
        let store_dir = store_dir.to_owned();
        let swept = tauri::async_runtime::spawn_blocking(move || sweep(&store_dir)).await;
        // La session s'ouvre quand même : l'ouverture suivante, ou la déconnexion, réessaie.
        if let Err(e) = swept.context("ménage interrompu").and_then(|swept| swept) {
            tracing::warn!("synthèse : restes d'un lancement non effacés : {e:#}");
        }
        // La présence des réglages suffit : rien n'est déchiffré ici.
        let enabled = match client.state_store().get_custom_value(CONFIG_KEY).await {
            Ok(stored) => AVAILABLE && stored.is_some(),
            Err(e) => {
                tracing::warn!("synthèse : réglages non lus à l'ouverture de la session, rythme non lancé : {e}");
                false
            }
        };
        Slot { current: None, task: enabled.then(|| self.rhythm()) }
    }

    /// Les réglages ont changé : l'exécution en cours est arrêtée, et le rythme
    /// repart d'eux, de maintenant. La base est ouverte par l'appelant.
    pub(super) async fn digest_rescheduled(self: &Arc<Self>) {
        if let Some(active) = self.active.lock().await.as_mut() {
            active.digest.halt(HALT_PATIENCE).await;
            active.digest.task = Some(self.rhythm());
        }
    }

    /// Désactivation : l'exécution en cours et le rythme s'arrêtent, puis ce
    /// que des lancements ont laissé sous la base du compte est effacé. La
    /// base est ouverte par l'appelant : aucune exécution ne part entre-temps.
    pub(super) async fn digest_halted(&self) -> Result<()> {
        let store_dir = {
            let mut active = self.active.lock().await;
            let active = active.as_mut().context("non connecté")?;
            active.digest.halt(HALT_PATIENCE).await;
            active.store_dir.clone()
        };
        tauri::async_runtime::spawn_blocking(move || sweep(&store_dir))
            .await
            .context("ménage interrompu")
            .and_then(|swept| swept)
            .context("Les restes d'une synthèse n'ont pas pu être effacés de cet appareil")
    }

    /// La tâche du rythme, lancée.
    fn rhythm(self: &Arc<Self>) -> tauri::async_runtime::JoinHandle<()> {
        tauri::async_runtime::spawn(self.clone().digest_rhythm())
    }

    /// Tant que la synthèse est activée : à chaque tour, l'exécution que le
    /// rythme demande. Le premier tour vient après une pause : activer la
    /// synthèse ne lance rien aussitôt. Abandonnée par [`Slot::halt`], qui
    /// arrête aussi l'exécution qu'elle a lancée.
    async fn digest_rhythm(self: Arc<Self>) {
        let started = now_ms();
        loop {
            tokio::time::sleep(TICK).await;
            if let Err(e) = self.digest_tick(started, now_ms(), due_locally).await {
                // Sans le détail : une valeur illisible de la base peut y être citée.
                tracing::warn!("synthèse : passage du rythme en échec : {e}");
            }
        }
    }

    /// Un passage du rythme à `now` (ms) : relit les réglages et la dernière
    /// exécution, puis lance une exécution si `due` le dit pour ce rythme.
    /// L'échéance compte depuis le plus récent de la dernière exécution,
    /// réussie ou non, et des derniers réglages rangés. Des réglages rangés
    /// sans leur instant le reçoivent ici : `started`, le démarrage de la
    /// tâche. Sans réglages : rien. Un rythme rangé que les réglages
    /// refuseraient ne lance rien : la dernière exécution et le journal le
    /// disent, une fois.
    async fn digest_tick(
        self: &Arc<Self>,
        started: u64,
        now: u64,
        due: impl FnOnce(&DigestSchedule, u64, u64) -> Result<bool>,
    ) -> Result<()> {
        // Le verrou de la base est rendu avant l'exécution, qui le reprend.
        let (schedule, after) = {
            let store = self.saved_store().await?;
            let config: Option<DigestConfig> =
                store.read_value(CONFIG_KEY).await.context("réglages de la synthèse illisibles")?;
            let Some(config) = config else { return Ok(()) };
            let last_run: Option<DigestRun> =
                store.read_value(LAST_RUN_KEY).await.context("dernière exécution de la synthèse illisible")?;
            if check_schedule(&config.schedule).is_err() {
                // Déjà dit par la dernière exécution : les passages suivants ne le redisent pas.
                if last_run.and_then(|run| run.error).as_deref() != Some(BAD_SCHEDULE) {
                    tracing::warn!("synthèse : rythme rangé refusé, aucune exécution ne part");
                    write(&store, Verdict::Failed(BAD_SCHEDULE.to_owned())).await?;
                    self.changed(&self.client().await?, &store).await?;
                }
                return Ok(());
            }
            let since: Option<u64> =
                store.read_value(SINCE_KEY).await.context("instant des réglages de la synthèse illisible")?;
            let since = match since {
                Some(since) => since,
                None => {
                    store.write_value(SINCE_KEY, &started).await?;
                    started
                }
            };
            (config.schedule, last_run.map_or(since, |run| run.ts.max(since)))
        };
        if due(&schedule, after, now)? {
            self.digest_run().await?;
        }
        Ok(())
    }

    /// Une exécution entière : la place, le travail, le rangement.
    async fn digest_run(self: &Arc<Self>) -> Result<DigestState> {
        let ticket = self.digest_begin().await?;
        // Tout ce qui suit finit par le rangement : lui seul libère la place.
        let verdict = match self.digest_tried(&ticket).await {
            Ok(verdict) => verdict,
            Err(Failure(phrase)) => Verdict::Failed(phrase),
        };
        let disabled = matches!(verdict, Verdict::Disabled);
        let state = self.digest_settle(&ticket, verdict).await?.ok_or_else(|| anyhow!(STOPPED))?;
        if disabled {
            return Err(anyhow!(DISABLED));
        }
        Ok(state)
    }

    /// Prend la place de l'exécution en cours, et l'annonce (`running`).
    /// Refuse sans session, et quand une exécution tient déjà la place. La
    /// poignée existe dès ici, avant toute lecture : une déconnexion ou une
    /// désactivation pendant la collecte l'arrête.
    async fn digest_begin(&self) -> Result<Ticket> {
        let store = self.saved_store().await?;
        let kept = kept(&store).await?;
        let mut active = self.active.lock().await;
        let active = active.as_mut().context("non connecté")?;
        if active.digest.running() {
            return Err(anyhow!(BUSY));
        }
        let ticket =
            Ticket { store_dir: active.store_dir.clone(), client: active.client.clone(), handle: Handle::new() };
        self.announce(&self.state_with(&ticket.client, kept, true).await?)?;
        active.digest.current = Some(ticket.handle.clone());
        *self.digest_handle.lock().unwrap() = Some(ticket.handle.clone());
        tracing::info!("synthèse : exécution commencée");
        Ok(ticket)
    }

    /// Le travail d'une exécution selon les réglages rangés.
    async fn digest_tried(self: &Arc<Self>, ticket: &Ticket) -> Result<Verdict, Failure> {
        let Some(plan) = self.digest_plan().await? else { return Ok(Verdict::Disabled) };
        self.digest_attempt(ticket, plan).await
    }

    /// Ce qu'une exécution lit dans la base avant de partir : les réglages, le
    /// service avec sa clé, les repères, les titres des dernières synthèses
    /// écrites depuis le dernier changement de service ou de canaux.
    /// Rien : la synthèse n'est pas activée. Le verrou de la base est rendu
    /// avant la suite : il ne se tient pas pendant que le modèle écrit.
    async fn digest_plan(&self) -> Result<Option<Plan>, Failure> {
        let store = self.saved_store().await.map_err(Failure::unread)?;
        let config: Option<DigestConfig> = store
            .read_value(CONFIG_KEY)
            .await
            .context("réglages de la synthèse illisibles")
            .map_err(Failure::unread)?;
        let Some(config) = config else { return Ok(None) };
        let service = secret::service(&store, &config.service.base_url)
            .await
            .map_err(Failure::unread)?
            .ok_or_else(|| Failure::new(NO_CONFIRMED_KEY))?;
        if config.service.model.is_empty() {
            return Err(Failure::new(NO_MODEL));
        }
        let progress: Option<Progress> = store
            .read_value(LAST_RUN_KEY)
            .await
            .context("dernière exécution de la synthèse illisible")
            .map_err(Failure::unread)?;
        let entries: Vec<DigestEntry> =
            store.read_value(ENTRIES_KEY).await.context("synthèses rangées illisibles").map_err(Failure::unread)?;
        let since: u64 = store
            .read_value(RECENT_SINCE_KEY)
            .await
            .context("instant du dernier changement de service ou de canaux illisible")
            .map_err(Failure::unread)?;
        let titles: Vec<String> =
            entries.into_iter().filter(|entry| entry.ts >= since).map(|entry| entry.title).collect();
        let recent = titles[titles.len().saturating_sub(RECENT_TITLES)..].to_vec();
        let cursors = progress.map(|progress| progress.cursors).unwrap_or_default();
        Ok(Some(Plan { service, config, cursors, recent }))
    }

    /// Collecte, lance iterion et revalide sa sortie. N'écrit rien dans la
    /// base : le verdict dit quoi ranger.
    async fn digest_attempt(self: &Arc<Self>, ticket: &Ticket, plan: Plan) -> Result<Verdict, Failure> {
        let Plan { service, config, cursors, recent } = plan;
        // Gardé pour juger la sortie : le lancement prend le sien.
        let witness = service.clone();
        let settings = settings_print(&config).map_err(Failure::caused(NOT_LAUNCHED))?;
        let client = &ticket.client;
        // La clé du service ne part pas au modèle, même collée dans un message, un nom, la
        // consigne ou un titre déjà écrit : la collecte la retire des messages et des noms.
        let batch = collect(
            rooms_in_scope(client, &config.scope),
            |room_id| self.digest_judge(client, room_id),
            &cursors,
            now_ms(),
            &witness,
        )
        .await
        .map_err(Failure::caused(NO_ROOM_READ))?;
        let excluded = log_excluded(&batch.excluded);
        let brief = witness.redacted(&config.brief);
        let mut titles = 0;
        let recent: Vec<String> = recent
            .into_iter()
            .map(|title| match witness.redacted(&title) {
                Some(clean) => {
                    titles += 1;
                    clean
                }
                None => title,
            })
            .collect();
        if batch.key_removed > 0 || brief.is_some() || titles > 0 {
            tracing::warn!(
                texts = batch.key_removed,
                brief = brief.is_some(),
                titles,
                "synthèse : clé du service retirée de ce qui part"
            );
        }
        let brief = brief.unwrap_or(config.brief);
        tracing::info!(
            rooms = batch.rooms,
            skipped = batch.skipped,
            excluded,
            messages = batch.messages.len(),
            truncated = batch.truncated,
            undecryptable = batch.undecryptable,
            "synthèse : lot collecté"
        );
        // Aucun canal lu : tous sautés, ou plus aucun à lire dans le périmètre.
        if batch.rooms == 0 {
            return Err(Failure::new(NO_ROOM_READ));
        }
        // Rien de neuf : iterion n'est pas lancé, les canaux lus sont à jour.
        if batch.messages.is_empty() {
            return Ok(Verdict::Nothing { cursors: batch.cursors, truncated: batch.truncated });
        }
        let host = self.clone();
        let binary = tauri::async_runtime::spawn_blocking(move || host.app.engine())
            .await
            .context("vérification du moteur de synthèse interrompue")
            .and_then(|engine| engine)
            .map_err(Failure::caused(NO_ENGINE))?;
        let nonce = recipe::nonce().map_err(Failure::caused(NOT_LAUNCHED))?;
        let launch = Launch {
            binary,
            parent: ticket.store_dir.join(RUN_DIR),
            bot: recipe::bot(),
            recipe: recipe::recipe(&batch, &brief, &recent, &nonce),
            node: recipe::NODE,
            service,
            model: config.service.model,
            effort: config.service.effort,
        };
        let outcome = workflow::launch(launch, ticket.handle.clone(), workflow::HARD_LIMIT)
            .await
            .map_err(Failure::caused(NOT_LAUNCHED))?;
        let output = finished(outcome)?;
        // Ce qui porte la clé est écarté, pas refusé : un refus garderait les
        // repères, et le même lot repartirait à chaque passage.
        let holds_key = |text: &str| witness.names_key(text);
        match validated(&output, &batch, &holds_key)
            .map(|summary| summary.and_then(|summary| without_key(summary, &witness)))
        {
            Ok(Some(summary)) => {
                let entry = drafted(summary, &batch, now_ms()).map_err(Failure::caused(NOT_LAUNCHED))?;
                Ok(Verdict::Written(entry, batch.cursors))
            }
            Ok(None) => Ok(Verdict::Nothing { cursors: batch.cursors, truncated: batch.truncated }),
            Err(invalid) => {
                tracing::warn!("synthèse : sortie du service refusée ({invalid:?})");
                Ok(Verdict::Refused(Refused {
                    start: cursors,
                    read: batch.cursors,
                    messages: batch.messages.len(),
                    truncated: batch.truncated,
                    settings,
                }))
            }
        }
    }

    /// Range l'issue d'une exécution et l'annonce, si la session et
    /// l'exécution sont encore celles du ticket ; libère la place. Rien :
    /// l'exécution ne vaut plus, rien n'a été écrit ni annoncé, et la place
    /// n'est pas touchée (qui a arrêté la poignée l'a vidée).
    ///
    /// La session reste verrouillée de la garde à l'annonce : une déconnexion
    /// attend la fin de l'écriture, ou l'exécution trouve la session fermée.
    async fn digest_settle(&self, ticket: &Ticket, verdict: Verdict) -> Result<Option<DigestState>> {
        let store = match self.saved_store().await {
            Ok(store) => store,
            Err(e) => {
                // Sans base, rien ne se range ; la place se libère si l'exécution vaut encore.
                let mut active = self.active.lock().await;
                let Some(slot) = ticket.slot(&mut active) else { return Ok(None) };
                slot.current = None;
                return Err(e);
            }
        };
        let mut active = self.active.lock().await;
        let Some(slot) = ticket.slot(&mut active) else { return Ok(None) };
        match &verdict {
            // La phrase d'un échec est du moteur : elle se journalise comme elle s'affiche.
            Verdict::Failed(phrase) => tracing::info!("synthèse : exécution finie, échec : {phrase}"),
            other => tracing::info!("synthèse : exécution finie, {}", other.label()),
        }
        let written = write(&store, verdict).await;
        // Libérée même si une écriture a échoué : sinon plus aucune exécution ne partirait.
        slot.current = None;
        // L'interface reçoit l'état réel, puis l'appelant l'erreur d'écriture s'il y en a une.
        let announced = async {
            let state = self.state_with(&ticket.client, kept(&store).await?, false).await?;
            self.announce(&state)?;
            Ok(state)
        }
        .await;
        super::after_writes(announced, written.err()).map(Some)
    }

    /// Le service de `base_url`, l'adresse normalisée, avec la clé rangée si
    /// elle a été confirmée pour cette adresse ; sinon, le refus renvoie à la
    /// fenêtre de confirmation.
    async fn digest_service(&self, base_url: &str) -> Result<Service> {
        let store = self.saved_store().await?;
        secret::service(&store, base_url).await?.ok_or_else(|| anyhow!(NO_CONFIRMED_KEY))
    }

    /// Ce qui empêche la synthèse de lire `room_id` à cet instant, juste avant
    /// sa lecture : sa règle d'accès relue sur le serveur
    /// ([`MatrixService::digest_read_exclusion`]). Une règle qui n'a pas pu
    /// être relue en `RULE_TIMEOUT` est inconnue, et le canal n'est pas lu.
    async fn digest_judge(&self, client: &Client, room_id: OwnedRoomId) -> Option<DigestExclusion> {
        tokio::time::timeout(RULE_TIMEOUT, self.digest_read_exclusion(client, &room_id)).await.unwrap_or_else(|_| {
            // Le canal est exclu : le journal le compte, sans dire lequel.
            tracing::warn!("synthèse : règle d'accès pas relue en {RULE_TIMEOUT:?}");
            Some(DigestExclusion::UnknownRule)
        })
    }
}

/// Journalise le nombre des canaux exclus au moment de les lire, par raison,
/// sans identifiant, et le rend.
fn log_excluded(excluded: &HashMap<DigestExclusion, u32>) -> u32 {
    let count = |why| excluded.get(&why).copied().unwrap_or(0);
    let total: u32 = excluded.values().sum();
    if total > 0 {
        tracing::info!(
            direct = count(DigestExclusion::Direct),
            external = count(DigestExclusion::External),
            space = count(DigestExclusion::Space),
            unknown_rule = count(DigestExclusion::UnknownRule),
            not_joined = count(DigestExclusion::NotJoined),
            "synthèse : canaux exclus au moment de lire : {total}"
        );
    }
    total
}

/// Écrit dans la base ce que le verdict demande. La synthèse s'ajoute
/// d'abord, puis la dernière exécution et les repères se rangent en une
/// valeur : si cette seconde écriture échoue, les repères n'ont pas avancé,
/// et le même lot repart au passage suivant.
///
/// Une sortie refusée en entier est notée (`Progress::refused`) : ses
/// repères de départ et l'empreinte des réglages reconnaissent « le même
/// lot » au passage suivant, sans garder aucun message. Au second refus du
/// même lot, les repères avancent jusqu'à la fin du premier ; un autre lot
/// remplace la note. Un échec qui n'a pas eu de sortie à juger (service
/// saturé, canal illisible…) garde cette note ; une synthèse écrite, ou rien
/// à signaler, l'efface.
async fn write(store: &SavedStore<'_>, verdict: Verdict) -> Result<()> {
    if matches!(verdict, Verdict::Disabled | Verdict::Preview) {
        return Ok(());
    }
    // Lus avant toute écriture : une valeur illisible n'est pas remplacée.
    let progress: Option<Progress> =
        store.read_value(LAST_RUN_KEY).await.context("dernière exécution de la synthèse illisible")?;
    let (mut cursors, refused_before) =
        progress.map(|progress| (progress.cursors, progress.refused)).unwrap_or_default();
    // `truncated` : les repères avancent au-dessus de messages lus restés hors du lot.
    let (error, entry, read, refused, truncated) = match verdict {
        Verdict::Written(entry, cursors) => {
            let truncated = entry.truncated;
            (None, Some(entry), cursors, None, truncated)
        }
        Verdict::Nothing { cursors, truncated } => (None, None, cursors, None, truncated),
        Verdict::Failed(phrase) => (Some(phrase), None, Cursors::new(), refused_before, false),
        Verdict::Refused(lot) => match refused_before {
            Some(first) if first.start == lot.start && first.settings == lot.settings => {
                tracing::warn!(
                    "synthèse : même lot refusé deux fois de suite, repères avancés, {} messages non résumés",
                    first.messages
                );
                (Some(unsummarized(first.messages)), None, first.read, None, first.truncated)
            }
            _ => (Some(UNUSABLE.to_owned()), None, Cursors::new(), Some(lot), false),
        },
        Verdict::Disabled | Verdict::Preview => return Ok(()),
    };
    cursors.extend(read);
    let found = entry.is_some();
    if let Some(entry) = entry {
        let mut entries: Vec<DigestEntry> =
            store.read_value(ENTRIES_KEY).await.context("synthèses rangées illisibles")?;
        add(&mut entries, entry)?;
        store.write_value(ENTRIES_KEY, &entries).await?;
    }
    let run = DigestRun { ts: now_ms(), error, found, truncated };
    store.write_value(LAST_RUN_KEY, &Progress { run, cursors, refused }).await
}

/// L'empreinte, en SHA-384, des réglages qui décident d'un lot et de ce qu'en
/// fait le service : le service (adresse, modèle, effort), les canaux et la
/// consigne. Deux refus ne comptent ensemble que sous les mêmes réglages.
fn settings_print(config: &DigestConfig) -> Result<String> {
    use sha2::{Digest, Sha384};
    let said = serde_json::to_vec(&(&config.service, &config.scope, &config.brief))
        .context("réglages de la synthèse illisibles pour leur empreinte")?;
    Ok(Sha384::digest(said).iter().map(|byte| format!("{byte:02x}")).collect())
}

/// La phrase d'un lot refusé deux fois de suite, avec le nombre de ses
/// messages : rien du service n'y entre.
fn unsummarized(messages: usize) -> String {
    match messages {
        1 => format!("{UNUSABLE_TWICE}\u{a0}: 1 message n'a pas pu être résumé."),
        n => format!("{UNUSABLE_TWICE}\u{a0}: {n} messages n'ont pas pu être résumés."),
    }
}

/// Ajoute une synthèse aux synthèses rangées, qui ne changent pas : elle
/// prend un autre identifiant si le sien est pris, et les plus anciennes
/// sortent au-delà du plafond.
fn add(entries: &mut Vec<DigestEntry>, mut entry: DigestEntry) -> Result<()> {
    while entries.iter().any(|kept| kept.id == entry.id) {
        entry.id = crate::storage::random_hex(16)?;
    }
    entries.push(entry);
    let extra = entries.len().saturating_sub(KEPT_ENTRIES);
    entries.drain(..extra);
    Ok(())
}

/// La sortie du nœud d'un lancement qui a fini ; pour toute autre issue,
/// l'échec dans sa phrase.
fn finished(outcome: Outcome) -> Result<Value, Failure> {
    let word = |label: &Option<Label>| label.as_ref().map_or(UNKNOWN, Label::as_str).to_owned();
    let failure = match outcome {
        Outcome::Finished(output) => return Ok(output),
        Outcome::KeyRefused => Failure::new(KEY_REFUSED),
        Outcome::Saturated => Failure::new(SATURATED),
        Outcome::Rejected => Failure::new(REJECTED),
        Outcome::Failed { status, code } => match code.as_ref().map(Label::as_str) {
            Some("CONTEXT_LENGTH_EXCEEDED") => Failure::new(TOO_LONG),
            Some("USAGE_LIMIT_BLOCKED") => Failure::new(NO_BUDGET),
            _ => Failure(format!("La synthèse a échoué (statut {}, code {}).", word(&status), word(&code))),
        },
        Outcome::Stopped => Failure::new(STOPPED),
        Outcome::TimedOut => Failure::new(TIMED_OUT),
        Outcome::Unconfined => Failure::new(UNCONFINED),
    };
    Err(failure)
}

/// La synthèse sans ce qui porte la clé du service, telle qu'elle serait
/// rangée : un point qui la porte est écarté, un titre qui la porte devient
/// le titre par défaut. Rien si aucun point ne reste : rien à signaler, et les
/// repères avancent. Le journal dit ce qui est écarté, jamais la clé.
fn without_key(mut summary: Summary, service: &Service) -> Option<Summary> {
    let before = summary.items.len();
    summary.items.retain(|item| !item_names_key(item, service));
    let dropped = before - summary.items.len();
    let title = service.names_key(&summary.title);
    if title {
        summary.title = NO_TITLE.to_owned();
    }
    if dropped > 0 || title {
        tracing::warn!(points = dropped, title, "synthèse : ce qui porte la clé du service est écarté");
    }
    (!summary.items.is_empty()).then_some(summary)
}

/// Repasse les synthèses rangées par le filtre de la clé de `service`, comme
/// [`without_key`] les aurait écrites : une synthèse écrite avant que cette
/// clé soit confirmée, et qui la citait, ne la rend plus à la page. Une
/// synthèse sans point restant sort. N'écrit rien si aucune ne la porte.
pub(super) async fn forget_key_in_entries(store: &SavedStore<'_>, service: &Service) -> Result<()> {
    let entries: Vec<DigestEntry> = store.read_value(ENTRIES_KEY).await.context("synthèses rangées illisibles")?;
    let mut changed = 0;
    let kept: Vec<DigestEntry> = entries
        .into_iter()
        .filter_map(|mut entry| {
            let before = entry.items.len();
            entry.items.retain(|item| !item_names_key(item, service));
            let title = service.names_key(&entry.title);
            if title {
                entry.title = NO_TITLE.to_owned();
            }
            changed += usize::from(title || entry.items.len() < before);
            (!entry.items.is_empty()).then_some(entry)
        })
        .collect();
    if changed > 0 {
        tracing::warn!(entries = changed, "synthèse : clé saisie retirée des synthèses rangées");
        store.write_value(ENTRIES_KEY, &kept).await?;
    }
    Ok(())
}

/// Un point porte la clé du service : son titre, son résumé, ou une de ses
/// sources (extrait, nom du canal, nom de l'auteur).
fn item_names_key(item: &DigestItem, service: &Service) -> bool {
    let sources = item.sources.iter().flat_map(|source| [&source.excerpt, &source.room_name, &source.sender_name]);
    [&item.title, &item.summary].into_iter().chain(sources).any(|text| service.names_key(text))
}

/// La période qu'un lot couvre, à `now` (ms) : de la plus ancienne à la plus
/// récente heure de ses messages qui en ont une, la fin bornée à maintenant.
/// Sans message daté : maintenant.
fn span(batch: &Batch, now: u64) -> (u64, u64) {
    let times = || batch.messages.iter().filter_map(|message| message.ts);
    let to = times().max().map_or(now, |latest| latest.min(now));
    let from = times().min().map_or(now, |earliest| earliest.min(to));
    (from, to)
}

/// La synthèse d'un lot, écrite à `now` (ms), sous un identifiant neuf.
fn drafted(summary: Summary, batch: &Batch, now: u64) -> Result<DigestEntry> {
    let (from, to) = span(batch, now);
    Ok(DigestEntry {
        id: crate::storage::random_hex(16)?,
        ts: now,
        title: summary.title,
        items: summary.items,
        from,
        to,
        rooms: batch.rooms,
        messages: u32::try_from(batch.messages.len()).unwrap_or(u32::MAX),
        truncated: batch.truncated,
    })
}

/// `listing`, une demande qui tient la clé du service, arrêtée par
/// « Désactiver et effacer » ou la déconnexion (`digest_erasures`). Le signal
/// est regardé avant la demande : une fois là, elle n'avance plus d'un pas.
/// Abandonnée, une demande qui se connecte encore ne part pas ; une demande
/// déjà partie l'était avant l'effacement.
async fn until_erased<T>(
    mut erased: tokio::sync::watch::Receiver<u64>,
    listing: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    tokio::select! {
        biased;
        _ = erased.changed() => Err(anyhow!(ERASED)),
        listed = listing => listed,
    }
}

/// Les modèles que `service` annonce, parmi ceux que les réglages acceptent, et
/// ce qu'il en dit ([`choice::offered`]) : `MODELS` au plus, d'abord `current`,
/// le modèle choisi, et ceux qu'Alpaga peut retenir ; le journal dit la coupe
/// sans aucun nom. Un service qui ne décrit pas ses modèles les laisse tous
/// proposés.
async fn models_of(service: &Service, current: &str) -> Result<Vec<DigestModel>> {
    let client = workflow::models_client(workflow::MODELS_LIMIT)?;
    let described = async {
        Ok(workflow::described(&client, service).await.unwrap_or_else(|_| {
            tracing::info!("synthèse : le service ne décrit pas ses modèles, tous sont proposés");
            Vec::new()
        }))
    };
    // Une liste refusée n'attend pas la description.
    let (listed, described) = tokio::try_join!(workflow::models(&client, service), described)?;
    let ids = listed.into_iter().filter(|model| check_model(model).is_ok()).collect();
    let mut models = choice::offered(ids, &described);
    if models.len() > MODELS {
        tracing::warn!("synthèse : liste des modèles coupée, {} noms de modèles rendus, {MODELS} gardés", models.len());
        // Le tri garde l'ordre du service : la coupe n'emporte ni le modèle à retenir, ni celui qui
        // est choisi, dont la page dirait que le service ne le propose pas.
        models.sort_by_key(|model| model.id != current && !choice::eligible(&model.id));
        models.truncate(MODELS);
    }
    Ok(models)
}

/// Le rythme demande une exécution à `now` (ms), à l'heure locale du poste.
fn due_locally(schedule: &DigestSchedule, after: u64, now: u64) -> Result<bool> {
    schedule::due(schedule, after, now, &schedule::local_offset_minutes)
}

/// Sur le banc d'essai et de faux iterion : une exécution entière, ses
/// échecs, ses arrêts, et ce qu'elle range.
#[cfg(all(test, unix))]
#[path = "run_tests.rs"]
mod tests;
