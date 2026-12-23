//! Synthèse (#1018), ses réglages et ce qu'elle garde (#1020) : le service
//! choisi et sa clé, les canaux à lire, la consigne, le rythme, puis les
//! synthèses écrites, le repère « vu jusqu'à » et la dernière exécution.
//!
//! Tout cela reste sur l'appareil, chiffré comme les détails des messages
//! enregistrés (`saved.rs`), et disparaît avec la base à la déconnexion, ou
//! par « Désactiver et effacer ». La clé du service ne va jamais vers la
//! page, qui sait seulement s'il y en a une (`hasKey`). Elle est rangée avec
//! l'adresse pour laquelle elle a été saisie, et ne part que vers elle.
//!
//! Sur le bureau, une exécution (#1021, `digest/run.rs`) lit les messages
//! récents des canaux choisis, les envoie au service par iterion, et range
//! la synthèse revalidée : à la demande, en aperçu, ou selon le rythme.

use matrix_sdk::{Client, RoomState};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{Arc, Context, MatrixService, Result, RoomId, saved::SavedStore};
use crate::texte;

/// Les messages récents des canaux choisis, lus sur le serveur.
#[cfg(all(desktop, not(sans_tauri)))]
mod collect;
/// Ce que les modules de la synthèse se passent : lot, repères, synthèse validée.
#[cfg(all(desktop, not(sans_tauri)))]
mod model;
/// La sortie du modèle, revalidée par le moteur.
#[cfg(all(desktop, not(sans_tauri)))]
mod output;
/// Le workflow et la recette donnés à iterion.
#[cfg(all(desktop, not(sans_tauri)))]
mod recipe;
/// Une exécution, de la collecte au rangement, et ce que la session en garde.
#[cfg(all(desktop, not(sans_tauri)))]
mod run;
/// Le rythme : quand une exécution est due.
#[cfg(all(desktop, not(sans_tauri)))]
mod schedule;
/// La clé du service : rangée avec son adresse, rendue à elle seule.
mod secret;
/// Sur le vrai binaire d'iterion, à la main, sur Mac ou Linux.
#[cfg(all(test, unix, desktop, not(sans_tauri)))]
mod vrai_iterion_tests;

#[cfg(all(desktop, not(sans_tauri)))]
pub(super) use run::{HALT_PATIENCE, Slot};

/// Les réglages, chiffrés dans la base du compte.
const CONFIG_KEY: &[u8] = b"alpaga.digest.config";
/// Les synthèses écrites.
const ENTRIES_KEY: &[u8] = b"alpaga.digest.entries";
/// Le repère « vu jusqu'à » (ms).
const SEEN_KEY: &[u8] = b"alpaga.digest.seen";
/// La dernière exécution, et jusqu'où chaque canal a été lu.
const LAST_RUN_KEY: &[u8] = b"alpaga.digest.last_run";
/// L'instant (ms) du dernier changement de service ou de canaux : le titre
/// d'une synthèse écrite avant lui n'est plus redonné au modèle.
const RECENT_SINCE_KEY: &[u8] = b"alpaga.digest.recent_since";
/// L'instant (ms) des derniers réglages rangés : l'échéance du rythme compte
/// depuis lui tant qu'aucune exécution ne l'a suivi.
const SINCE_KEY: &[u8] = b"alpaga.digest.since";
/// Événement de l'interface : l'état de la synthèse a changé.
const DIGEST_CHANGED: &str = "digest";
/// La synthèse lance un programme à part, qui n'existe que sur le bureau.
const AVAILABLE: bool = cfg!(desktop);
/// Le refus d'une synthèse sans clé pour son service.
const NO_KEY: &str = "Saisissez la clé du service.";

const URL_CHARS: usize = 2048;
const MODEL_CHARS: usize = 200;
const SECRET_CHARS: usize = 512;
const BRIEF_CHARS: usize = 8000;
/// Un texte libre des réponses.
const ANSWER_CHARS: usize = 2000;
/// Une liste des réponses : ses éléments, et la longueur de chacun.
const CHOICES: usize = 20;
const CHOICE_CHARS: usize = 200;
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Le service qui écrit les synthèses : une adresse compatible OpenAI.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestService {
    pub base_url: String,
    pub model: String,
    pub effort: Option<String>,
}

/// Les canaux que la synthèse a le droit de lire.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DigestScope {
    Selected {
        rooms: Vec<String>,
    },
    /// Tous, ceux rejoints plus tard compris.
    All {
        include_direct: bool,
    },
}

/// Quand la synthèse s'écrit.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DigestSchedule {
    Manual,
    Every {
        hours: u8,
    },
    /// Chaque jour à `at` (« HH:MM »).
    Daily {
        at: String,
    },
}

/// Les réponses aux questions de l'assistant, d'où la consigne est tirée.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestAnswers {
    pub role: String,
    pub matters: Vec<String>,
    pub matters_more: String,
    pub ignore: Vec<String>,
    pub ignore_more: String,
    /// `short` ou `detailed`.
    pub length: String,
    /// `priority` ou `channel`.
    pub grouping: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestConfig {
    pub service: DigestService,
    pub scope: DigestScope,
    /// La consigne de filtre et de synthèse.
    pub brief: String,
    pub answers: DigestAnswers,
    pub schedule: DigestSchedule,
    /// Une bannière à chaque synthèse.
    pub banner: bool,
}

/// Un message cité par une synthèse.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestSource {
    pub room_id: String,
    pub room_name: String,
    pub event_id: String,
    pub thread_root: Option<String>,
    pub sender: String,
    pub sender_name: String,
    pub ts: u64,
    pub excerpt: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestItem {
    pub title: String,
    pub summary: String,
    /// `act`, `important` ou `info`.
    pub importance: String,
    pub sources: Vec<DigestSource>,
}

/// Une synthèse : ce qu'elle retient des messages reçus de `from` à `to` (ms).
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestEntry {
    pub id: String,
    pub ts: u64,
    pub title: String,
    pub items: Vec<DigestItem>,
    pub from: u64,
    pub to: u64,
    /// Canaux et messages lus.
    pub rooms: u32,
    pub messages: u32,
    /// Des messages sont restés hors de la synthèse, faute de place.
    pub truncated: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestRun {
    pub ts: u64,
    pub error: Option<String>,
    /// Elle a trouvé de quoi écrire une synthèse.
    pub found: bool,
}

/// Ce que la page sait de la synthèse. La clé du service n'y est pas.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestState {
    pub available: bool,
    pub enabled: bool,
    pub has_key: bool,
    pub config: Option<DigestConfig>,
    pub entries: Vec<DigestEntry>,
    pub running: bool,
    pub last_run: Option<DigestRun>,
    pub seen: u64,
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_state(service: tauri::State<'_, Arc<MatrixService>>) -> Result<DigestState, String> {
    service.inner().clone().digest_state().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_configure(
    service: tauri::State<'_, Arc<MatrixService>>,
    config: DigestConfig,
    key: Option<String>,
) -> Result<DigestState, String> {
    service.inner().clone().digest_configure(config, key).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_disable(service: tauri::State<'_, Arc<MatrixService>>) -> Result<DigestState, String> {
    service.inner().clone().digest_disable().await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_seen(service: tauri::State<'_, Arc<MatrixService>>, ts: u64) -> Result<DigestState, String> {
    service.inner().clone().digest_seen(ts).await.map_err(crate::fail)
}

/// Écrit une synthèse maintenant, et rend l'état une fois l'exécution finie.
/// Un échec de l'exécution n'est pas une erreur : il est dans `lastRun`.
#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_run_now(service: tauri::State<'_, Arc<MatrixService>>) -> Result<DigestState, String> {
    #[cfg(desktop)]
    let done = service.inner().clone().digest_run_now().await;
    #[cfg(mobile)]
    let done: Result<DigestState> = {
        let _ = &service;
        Err(off_desktop())
    };
    done.map_err(crate::fail)
}

/// Un aperçu de la synthèse que ces réglages donnent sur les dernières
/// 24 heures, sans rien ranger. Sans `key`, la clé rangée pour cette adresse
/// sert. Rien : rien à signaler.
#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_preview(
    service: tauri::State<'_, Arc<MatrixService>>,
    config: DigestConfig,
    key: Option<String>,
) -> Result<Option<DigestEntry>, String> {
    #[cfg(desktop)]
    let done = service.inner().clone().digest_preview(config, key).await;
    #[cfg(mobile)]
    let done: Result<Option<DigestEntry>> = {
        let _ = (&service, config, key);
        Err(off_desktop())
    };
    done.map_err(crate::fail)
}

/// Les modèles que le service de `base_url` annonce. Sans `key`, la clé
/// rangée pour cette adresse sert.
#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_models(
    service: tauri::State<'_, Arc<MatrixService>>,
    base_url: String,
    key: Option<String>,
) -> Result<Vec<String>, String> {
    #[cfg(desktop)]
    let done = service.inner().clone().digest_models(base_url, key).await;
    #[cfg(mobile)]
    let done: Result<Vec<String>> = {
        let _ = (&service, base_url, key);
        Err(off_desktop())
    };
    done.map_err(crate::fail)
}

impl MatrixService {
    pub async fn digest_state(self: Arc<Self>) -> Result<DigestState> {
        let store = self.saved_store().await?;
        Ok(kept(&store).await?.state(self.digest_running().await))
    }

    /// Range les réglages, et la clé si elle est donnée : la synthèse est
    /// activée. Sans clé donnée, celle déjà rangée reste, si elle a été
    /// saisie pour cette adresse. Sur le bureau, une exécution en cours est
    /// arrêtée, et le rythme repart des nouveaux réglages.
    pub async fn digest_configure(self: Arc<Self>, config: DigestConfig, key: Option<String>) -> Result<DigestState> {
        let client = self.client().await?;
        let config = checked(AVAILABLE, config, joined_by(&client))?;
        let key = key.as_deref().map(checked_key).transpose()?;
        let store = self.saved_store().await?;
        // Lu avant toute écriture : une valeur illisible arrête la commande sans rien changer.
        let kept = kept(&store).await?;
        // Le nom du modèle va à la page, et en argument à iterion : il ne porte pas la clé.
        #[cfg(all(desktop, not(sans_tauri)))]
        {
            use crate::iterion::workflow::{MODEL_HOLDS_KEY, Service};
            let service = match key {
                Some(key) => Some(Service::new(config.service.base_url.clone(), key.to_owned())),
                None => secret::service(&store, &config.service.base_url).await?,
            };
            if service.is_some_and(|service| service.names_key(&config.service.model)) {
                return Err(anyhow::anyhow!(MODEL_HOLDS_KEY));
            }
        }
        match key {
            Some(key) => secret::keep(&store, &config.service.base_url, key).await?,
            None if kept.key_for.is_none() => return Err(anyhow::anyhow!(NO_KEY)),
            None if !key_serves(kept.key_for.as_deref(), Some(&config)) => {
                return Err(anyhow::anyhow!(
                    "Adresse du service changée\u{a0}: saisissez de nouveau la clé de ce service."
                ));
            }
            None => {}
        }
        // Un autre service, ou d'autres canaux : les titres déjà écrits ne repartent pas.
        let moved = kept
            .config
            .as_ref()
            .is_some_and(|old| old.service.base_url != config.service.base_url || old.scope != config.scope);
        // L'interface reçoit l'état réel même si une écriture échoue : la clé a pu changer.
        let written = async {
            let now = super::reminders::now_ms();
            if moved {
                store.write_value(RECENT_SINCE_KEY, &now).await?;
            }
            store.write_value(SINCE_KEY, &now).await?;
            store.write_value(CONFIG_KEY, &config).await
        }
        .await;
        #[cfg(all(desktop, not(sans_tauri)))]
        if written.is_ok() {
            self.digest_rescheduled().await;
        }
        let state = self.changed(&store).await?;
        written.map(|()| state)
    }

    /// « Désactiver et effacer » : les valeurs de la synthèse sont retirées de
    /// la base, sans être relues ; une valeur illisible s'efface aussi. Sur
    /// le bureau, l'exécution en cours et le rythme s'arrêtent d'abord, et ce
    /// qu'un lancement a laissé sur le disque est effacé.
    pub async fn digest_disable(self: Arc<Self>) -> Result<DigestState> {
        let store = self.saved_store().await?;
        #[cfg(all(desktop, not(sans_tauri)))]
        let swept = self.digest_halted().await;
        store.remove_value(CONFIG_KEY).await?;
        secret::forget(&store).await?;
        for key in [ENTRIES_KEY, SEEN_KEY, LAST_RUN_KEY, RECENT_SINCE_KEY, SINCE_KEY] {
            store.remove_value(key).await?;
        }
        let state = self.changed(&store).await?;
        // L'interface a reçu l'état réel : les valeurs sont effacées même si un reste ne l'est pas.
        #[cfg(all(desktop, not(sans_tauri)))]
        swept?;
        Ok(state)
    }

    /// Avance le repère « vu jusqu'à », au plus jusqu'à la synthèse rangée la
    /// plus récente ; il ne recule jamais.
    pub async fn digest_seen(self: Arc<Self>, ts: u64) -> Result<DigestState> {
        let store = self.saved_store().await?;
        let kept = kept(&store).await?;
        let latest = kept.entries.iter().map(|entry| entry.ts).max().unwrap_or(0);
        let ts = ts.min(latest);
        if ts <= kept.seen {
            return Ok(kept.state(self.digest_running().await));
        }
        store.write_value(SEEN_KEY, &ts).await?;
        self.changed(&store).await
    }

    /// L'état après un changement, envoyé à l'interface. Le verrou de `store`
    /// est encore tenu : deux changements de suite arrivent dans l'ordre.
    async fn changed(&self, store: &SavedStore<'_>) -> Result<DigestState> {
        let state = kept(store).await?.state(self.digest_running().await);
        self.app.emit(DIGEST_CHANGED, &state)?;
        Ok(state)
    }

    /// Une exécution est en cours. Il n'y en a que sur le bureau. Prend le
    /// verrou de la session : à appeler la base ouverte, jamais ce verrou tenu.
    async fn digest_running(&self) -> bool {
        #[cfg(all(desktop, not(sans_tauri)))]
        {
            self.active.lock().await.as_ref().is_some_and(|active| active.digest.running())
        }
        #[cfg(not(all(desktop, not(sans_tauri))))]
        {
            false
        }
    }
}

/// Le compte de `client` a rejoint ce salon.
fn joined_by(client: &Client) -> impl Fn(&RoomId) -> bool {
    |room_id| client.get_room(room_id).is_some_and(|room| room.state() == RoomState::Joined)
}

/// La clé rangée pour l'adresse `key_for` ne vaut que pour elle : une autre
/// adresse ne la reçoit jamais. Sans réglages, elle attend ceux de son adresse.
fn key_serves(key_for: Option<&str>, config: Option<&DigestConfig>) -> bool {
    key_for.is_some_and(|base_url| config.is_none_or(|config| base_url == config.service.base_url))
}

/// Ce que la base garde de la synthèse. La clé du service n'y est pas.
struct Kept {
    config: Option<DigestConfig>,
    /// L'adresse pour laquelle une clé est rangée.
    key_for: Option<String>,
    entries: Vec<DigestEntry>,
    last_run: Option<DigestRun>,
    seen: u64,
}

impl Kept {
    /// Ce que la page en sait. `running` : une exécution est en cours.
    fn state(self, running: bool) -> DigestState {
        DigestState {
            available: AVAILABLE,
            enabled: self.config.is_some(),
            has_key: key_serves(self.key_for.as_deref(), self.config.as_ref()),
            config: self.config,
            entries: self.entries,
            running,
            last_run: self.last_run,
            seen: self.seen,
        }
    }
}

/// Lit ce que l'état montre et l'adresse que sert la clé. De la dernière
/// exécution, les repères des canaux ne se lisent pas ici. Une valeur
/// illisible est une erreur qui la nomme, jamais une valeur par défaut.
async fn kept(store: &SavedStore<'_>) -> Result<Kept> {
    Ok(Kept {
        config: store.read_value(CONFIG_KEY).await.context("réglages de la synthèse illisibles")?,
        key_for: secret::bound(store).await?,
        entries: store.read_value(ENTRIES_KEY).await.context("synthèses rangées illisibles")?,
        last_run: store.read_value(LAST_RUN_KEY).await.context("dernière exécution de la synthèse illisible")?,
        seen: store.read_value(SEEN_KEY).await.context("repère de lecture de la synthèse illisible")?,
    })
}

/// Les réglages tels qu'ils sont rangés, ou le refus qui dit quoi corriger.
/// `joined` : le compte a rejoint ce salon.
fn checked(available: bool, mut config: DigestConfig, joined: impl Fn(&RoomId) -> bool) -> Result<DigestConfig> {
    if !available {
        return Err(off_desktop());
    }
    config.service.base_url = checked_url(&config.service.base_url)?;
    check_model(&config.service.model)?;
    if let Some(effort) = &config.service.effort
        && !EFFORTS.contains(&effort.as_str())
    {
        return Err(anyhow::anyhow!(
            "Effort «\u{a0}{effort}\u{a0}» refusé\u{a0}: les valeurs possibles sont low, medium, high, xhigh et max."
        ));
    }
    if config.brief.chars().all(texte::invisible) {
        return Err(anyhow::anyhow!("Consigne refusée\u{a0}: elle est vide."));
    }
    if longer(&config.brief, BRIEF_CHARS) {
        return Err(anyhow::anyhow!("Consigne refusée\u{a0}: elle dépasse {BRIEF_CHARS} caractères."));
    }
    if let DigestScope::Selected { rooms } = &config.scope {
        check_rooms(rooms, joined)?;
    }
    check_schedule(&config.schedule)?;
    check_answers(&config.answers)?;
    Ok(config)
}

/// Le refus de la synthèse hors de l'app de bureau : celui de ses réglages,
/// et celui d'une exécution, d'un aperçu ou de la liste des modèles.
fn off_desktop() -> anyhow::Error {
    anyhow::anyhow!(
        "La synthèse n'existe que dans l'app de bureau\u{a0}: elle ne peut pas être activée sur cet appareil."
    )
}

/// L'adresse du service telle qu'elle est rangée : normalisée, sans barre
/// finale. En `https`, sans identifiant ni mot de passe, sans requête ni
/// fragment : un secret peut s'y loger, et le chemin d'un appel s'ajoute à la
/// fin. Une adresse `https` lisible a toujours un hôte. Aucun refus ne répète
/// l'adresse.
fn checked_url(base_url: &str) -> Result<String> {
    let url = Url::parse(base_url).map_err(|e| {
        let why = match e {
            url::ParseError::RelativeUrlWithoutBase => "elle doit commencer par https://".to_owned(),
            url::ParseError::EmptyHost => "il manque le nom du serveur".to_owned(),
            other => other.to_string(),
        };
        anyhow::anyhow!("Adresse du service illisible\u{a0}: {why}.")
    })?;
    if url.scheme() != "https" {
        return Err(anyhow::anyhow!("Adresse du service refusée\u{a0}: elle doit commencer par https://."));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(anyhow::anyhow!(
            "Adresse du service refusée\u{a0}: elle ne doit contenir ni identifiant ni mot de passe."
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(anyhow::anyhow!(
            "Adresse du service refusée\u{a0}: elle ne doit porter ni requête (après «\u{a0}?\u{a0}») ni fragment (après «\u{a0}#\u{a0}»)."
        ));
    }
    // Sans requête ni fragment, l'adresse finit par son chemin.
    let kept = url.as_str().trim_end_matches('/');
    if longer(kept, URL_CHARS) {
        return Err(anyhow::anyhow!(
            "Adresse du service refusée\u{a0}: elle dépasse {URL_CHARS} caractères, une fois ses caractères spéciaux encodés."
        ));
    }
    Ok(kept.to_owned())
}

fn check_model(model: &str) -> Result<()> {
    if model.is_empty() {
        return Err(anyhow::anyhow!("Modèle refusé\u{a0}: il est vide."));
    }
    if longer(model, MODEL_CHARS) {
        return Err(anyhow::anyhow!("Modèle refusé\u{a0}: il dépasse {MODEL_CHARS} caractères."));
    }
    if has_hidden(model) {
        return Err(anyhow::anyhow!("Modèle refusé\u{a0}: il contient une espace ou un caractère invisible."));
    }
    Ok(())
}

/// La clé telle qu'elle est rangée, sans les blancs autour. Aucun message ne
/// la répète.
fn checked_key(key: &str) -> Result<&str> {
    let key = key.trim();
    if key.is_empty() {
        return Err(anyhow::anyhow!("Clé du service refusée\u{a0}: elle est vide."));
    }
    if longer(key, SECRET_CHARS) {
        return Err(anyhow::anyhow!("Clé du service refusée\u{a0}: elle dépasse {SECRET_CHARS} caractères."));
    }
    if has_hidden(key) {
        return Err(anyhow::anyhow!(
            "Clé du service refusée\u{a0}: elle contient une espace ou un caractère invisible."
        ));
    }
    Ok(key)
}

/// Les canaux choisis : au moins un, chacun rejoint par le compte, une seule fois.
fn check_rooms(rooms: &[String], joined: impl Fn(&RoomId) -> bool) -> Result<()> {
    if rooms.is_empty() {
        return Err(anyhow::anyhow!("Canaux refusés\u{a0}: aucun canal n'est choisi."));
    }
    for (index, room) in rooms.iter().enumerate() {
        let Ok(room_id) = RoomId::parse(room) else {
            return Err(anyhow::anyhow!(
                "Canal «\u{a0}{room}\u{a0}» refusé\u{a0}: ce n'est pas un identifiant de salon."
            ));
        };
        if !joined(&room_id) {
            return Err(anyhow::anyhow!("Canal «\u{a0}{room}\u{a0}» refusé\u{a0}: ce compte ne l'a pas rejoint."));
        }
        if rooms[..index].contains(room) {
            return Err(anyhow::anyhow!("Canal «\u{a0}{room}\u{a0}» refusé\u{a0}: il est choisi deux fois."));
        }
    }
    Ok(())
}

fn check_schedule(schedule: &DigestSchedule) -> Result<()> {
    match schedule {
        DigestSchedule::Manual => Ok(()),
        DigestSchedule::Every { hours: 2 | 4 } => Ok(()),
        DigestSchedule::Every { hours } => {
            Err(anyhow::anyhow!("Rythme refusé\u{a0}: toutes les 2 ou 4 heures seulement, pas toutes les {hours}."))
        }
        DigestSchedule::Daily { at } if is_clock(at) => Ok(()),
        DigestSchedule::Daily { at } => Err(anyhow::anyhow!(
            "Heure «\u{a0}{at}\u{a0}» refusée\u{a0}: le format attendu est HH:MM, de 00:00 à 23:59."
        )),
    }
}

/// Une heure « HH:MM », de 00:00 à 23:59.
fn is_clock(at: &str) -> bool {
    let bytes = at.as_bytes();
    bytes.len() == 5
        && bytes[2] == b':'
        && [0, 1, 3, 4].iter().all(|&at| bytes[at].is_ascii_digit())
        && at[..2].parse::<u8>().is_ok_and(|hours| hours < 24)
        && at[3..].parse::<u8>().is_ok_and(|minutes| minutes < 60)
}

fn check_answers(answers: &DigestAnswers) -> Result<()> {
    if !["short", "detailed"].contains(&answers.length.as_str()) {
        return Err(anyhow::anyhow!(
            "Longueur «\u{a0}{}\u{a0}» refusée\u{a0}: les valeurs possibles sont short et detailed.",
            answers.length
        ));
    }
    if !["priority", "channel"].contains(&answers.grouping.as_str()) {
        return Err(anyhow::anyhow!(
            "Regroupement «\u{a0}{}\u{a0}» refusé\u{a0}: les valeurs possibles sont priority et channel.",
            answers.grouping
        ));
    }
    for (name, text) in
        [("role", &answers.role), ("mattersMore", &answers.matters_more), ("ignoreMore", &answers.ignore_more)]
    {
        if longer(text, ANSWER_CHARS) {
            return Err(anyhow::anyhow!(
                "Réponse «\u{a0}{name}\u{a0}» refusée\u{a0}: elle dépasse {ANSWER_CHARS} caractères."
            ));
        }
    }
    for (name, list) in [("matters", &answers.matters), ("ignore", &answers.ignore)] {
        if list.len() > CHOICES {
            return Err(anyhow::anyhow!(
                "Réponse «\u{a0}{name}\u{a0}» refusée\u{a0}: elle a plus de {CHOICES} éléments."
            ));
        }
        if list.iter().any(|choice| longer(choice, CHOICE_CHARS)) {
            return Err(anyhow::anyhow!(
                "Réponse «\u{a0}{name}\u{a0}» refusée\u{a0}: un élément dépasse {CHOICE_CHARS} caractères."
            ));
        }
    }
    Ok(())
}

/// Plus de `max` caractères : pas des octets, une lettre accentuée compte pour une.
fn longer(text: &str, max: usize) -> bool {
    text.chars().count() > max
}

/// Une espace, un contrôle ou un caractère qui ne s'affiche pas (sens
/// d'écriture, espace sans chasse, remplissage) : ni un nom de modèle ni une
/// clé n'en contiennent.
fn has_hidden(text: &str) -> bool {
    text.chars().any(texte::invisible)
}

/// Sur le banc d'essai : réglages rangés, refus, effacement, forme du JSON.
#[cfg(test)]
#[path = "digest_tests.rs"]
mod tests;
