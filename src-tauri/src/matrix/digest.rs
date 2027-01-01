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
//! La page principale ne voit ni ne transmet jamais la clé (#1033). Une
//! adresse jamais confirmée, ou une nouvelle clé, attend une fenêtre à part
//! (`digest_confirm.rs`, page `confirmer-adresse.html`) : l'agent y confirme
//! l'adresse et y saisit la clé, et seule cette fenêtre les envoie au moteur.
//! Un script injecté dans la page principale ne redirige donc pas les
//! messages vers son adresse, ni vers son compte chez le même service.
//!
//! La synthèse ne lit ni un message direct, ni un salon ouvert aux externes,
//! ni un salon dont la règle d'accès n'est pas connue, ni un espace
//! ([`exclusion`]). « Tous les canaux » retient les canaux admis au moment du
//! choix ; un canal rejoint ensuite reste à confirmer (`pendingRooms`), et un
//! canal quitté sort des réglages. Au moment de lire, la règle se relit sur le
//! serveur ([`MatrixService::digest_read_exclusion`]).
//!
//! Sur le bureau, une exécution (#1021, `digest/run.rs`) lit les messages
//! récents des canaux des réglages, les envoie au service par iterion, et
//! range la synthèse revalidée : à la demande, en aperçu, ou selon le rythme.

use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
};

use matrix_sdk::{Client, Room, RoomState};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{
    AccessRule, Arc, Context, MatrixService, Result, RoomId, local_access_rule, room_rows::RowCache, saved::SavedStore,
};
use crate::texte;

/// Les modèles à proposer, et celui à retenir quand l'agent n'a pas choisi.
#[cfg(all(desktop, not(sans_tauri)))]
mod choice;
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
pub(super) use run::{HALT_PATIENCE, Slot, sweep_doomed};

/// Les réglages, chiffrés dans la base du compte.
const CONFIG_KEY: &[u8] = b"alpaga.digest.config";
/// Ce qui attend la fenêtre de confirmation : une adresse, sans clé. La clé
/// elle-même se range et se lit dans `digest/secret.rs`.
const PENDING_KEY: &[u8] = b"alpaga.digest.pending";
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
/// La synthèse lance un programme à part, qui n'existe que sur le bureau. Une version
/// publiée ne la propose pas tant que ce programme ne tourne pas isolé
/// (docs/adr/0003) : il faut la fonction Cargo `synthese`. Les essais l'ont toujours.
pub(crate) const AVAILABLE: bool = cfg!(all(desktop, any(test, feature = "synthese")));
/// Le refus de la fenêtre de confirmation qui confirme sans clé.
const NO_KEY: &str = "Saisissez la clé du service.";

/// Assez pour l'adresse d'un service compatible OpenAI, passerelle et
/// locataire compris ; assez court pour que la fenêtre de confirmation la
/// montre entière.
const URL_CHARS: usize = 256;
const MODEL_CHARS: usize = 200;
const SECRET_CHARS: usize = 512;
const BRIEF_CHARS: usize = 8000;
/// Un texte libre des réponses.
const ANSWER_CHARS: usize = 2000;
/// Une liste des réponses : ses éléments, et la longueur de chacun.
const CHOICES: usize = 20;
const CHOICE_CHARS: usize = 200;
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// Le jeton d'une adresse en attente, en octets d'aléa.
const TOKEN_BYTES: usize = 16;

/// Le service qui écrit les synthèses : une adresse compatible OpenAI.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestService {
    pub base_url: String,
    /// Vide tant qu'aucun modèle n'est choisi : à l'activation, le moteur le
    /// choisit quand la clé est confirmée ([`MatrixService::digest_decide`]).
    /// Sans modèle, aucune synthèse ne part.
    pub model: String,
    pub effort: Option<String>,
}

/// Les canaux que la synthèse a le droit de lire.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DigestScope {
    Selected {
        #[serde(default)]
        rooms: Vec<String>,
    },
    /// Tous les canaux admis au moment du choix (`rooms`, rangés par le
    /// moteur). Un canal rejoint ensuite attend d'être ajouté, ou écarté
    /// (`dismissed`). Au passage à « Tous », la page envoie les canaux admis
    /// qu'elle a montrés, ou `{ "kind": "all" }` seul pour ceux admis à
    /// l'instant ; ensuite, les listes sont celles du moteur, et la page peut
    /// renvoyer les réglages reçus tels quels.
    All {
        #[serde(default)]
        rooms: Vec<String>,
        #[serde(default)]
        dismissed: Vec<String>,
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
    /// Ses repères ont avancé au-dessus de messages lus restés hors du lot,
    /// faute de place, ou d'une remontée arrêtée avant le repère par des
    /// événements anciens ([`model::Batch::truncated`]) : avec ou sans
    /// synthèse, ils ne seront pas résumés. Faux pour une valeur rangée sans
    /// ce champ.
    #[serde(default)]
    pub truncated: bool,
}

/// Un modèle que le service propose.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestModel {
    pub id: String,
    /// Il sait appeler un outil, ce qu'iterion lui demande pour rendre la
    /// synthèse ; rien si le service ne le dit pas.
    pub tools: Option<bool>,
}

/// Les modèles que le service propose, et celui que le moteur conseille.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestModels {
    pub models: Vec<DigestModel>,
    /// Le DeepSeek le plus récent, s'il n'y a pas de modèle choisi ou s'il est
    /// plus récent que celui-là.
    pub suggested: Option<String>,
}

/// Pourquoi la synthèse ne lit pas un salon.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DigestExclusion {
    /// Le compte ne l'a pas rejoint (quitté, invité, inconnu).
    NotJoined,
    /// Un espace, pas un canal.
    Space,
    /// Un message direct : listé dans `m.direct`, ou sous la règle d'accès
    /// Tchap `direct`.
    Direct,
    /// Un salon ouvert aux externes (règle d'accès Tchap `unrestricted`).
    External,
    /// Sa règle d'accès n'est pas connue : pas encore lue, ou, au moment de
    /// lire, pas relue sur le serveur.
    UnknownRule,
}

/// Un canal des réglages que la synthèse ne lit pas, et pourquoi.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcludedRoom {
    pub room_id: String,
    pub reason: DigestExclusion,
}

/// Un salon rejoint (hors espaces), et ce qui empêche la synthèse de le lire :
/// `null` si elle le peut. La page n'a pas à refaire le prédicat.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinedRoom {
    pub room_id: String,
    pub exclusion: Option<DigestExclusion>,
}

/// Ce que la page sait de la synthèse. La clé du service n'y est pas.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestState {
    /// Le compte dont c'est l'état, celui du client qui l'a lu : la page
    /// laisse un événement d'un autre compte que celui de sa session.
    pub user_id: String,
    pub available: bool,
    pub enabled: bool,
    /// Une clé sert l'adresse des réglages, et cette adresse est confirmée.
    pub has_key: bool,
    /// L'adresse qui attend la fenêtre à part : à confirmer, ou déjà
    /// confirmée et en attente d'une nouvelle clé.
    pub pending_address: Option<String>,
    pub config: Option<DigestConfig>,
    /// Les salons rejoints, triés, et si la synthèse peut les lire.
    pub joined_rooms: Vec<JoinedRoom>,
    /// Mode « Tous » : les canaux admis rejoints depuis, ni ajoutés ni écartés.
    pub pending_rooms: Vec<String>,
    /// Les canaux des réglages que la synthèse ne lit pas, à cette lecture.
    pub excluded_rooms: Vec<ExcludedRoom>,
    pub entries: Vec<DigestEntry>,
    pub running: bool,
    pub last_run: Option<DigestRun>,
    pub seen: u64,
}

/// Ce que la fenêtre de confirmation montre. Aucune clé n'y est.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingAddress {
    pub base_url: String,
    /// L'adresse confirmée jusqu'ici, s'il y en a une ; égale à `base_url`
    /// quand seule la clé change.
    pub confirmed: Option<String>,
    /// Propre à cet enregistrement : la décision le renvoie, et une décision
    /// prise sur un affichage périmé est refusée.
    pub token: String,
}

/// Ce que la synthèse a annoncé de ses canaux, et l'empreinte des salons
/// d'où elle l'a tiré : la liste des salons recalculée, elle ne relit les
/// réglages que si cette empreinte change, et n'annonce que si les listes
/// changent.
#[derive(Default)]
pub(super) struct RoomsSeen {
    facts: Option<u64>,
    announced: Option<Lists>,
}

/// Les listes de canaux de l'état, telles qu'annoncées à la page.
#[derive(Clone, PartialEq)]
struct Lists {
    joined: Vec<JoinedRoom>,
    pending: Vec<String>,
    excluded: Vec<ExcludedRoom>,
}

impl Lists {
    fn of(state: &DigestState) -> Self {
        Lists {
            joined: state.joined_rooms.clone(),
            pending: state.pending_rooms.clone(),
            excluded: state.excluded_rooms.clone(),
        }
    }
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
) -> Result<DigestState, String> {
    service.inner().clone().digest_configure(config).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_request_key(service: tauri::State<'_, Arc<MatrixService>>) -> Result<DigestState, String> {
    service.inner().clone().digest_request_key().await.map_err(crate::fail)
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
/// 24 heures, sans rien ranger. La page ne donne aucune clé : la clé rangée
/// sert, si elle a été confirmée pour cette adresse. Rien : rien à signaler.
#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_preview(
    service: tauri::State<'_, Arc<MatrixService>>,
    config: DigestConfig,
) -> Result<Option<DigestEntry>, String> {
    #[cfg(desktop)]
    let done = service.inner().clone().digest_preview(config).await;
    #[cfg(mobile)]
    let done: Result<Option<DigestEntry>> = {
        let _ = (&service, config);
        Err(off_desktop())
    };
    done.map_err(crate::fail)
}

/// Les modèles que le service de `base_url` annonce, et celui à préférer à
/// `model`, le modèle choisi dans la page (vide : aucun). La page ne donne
/// aucune clé : la clé rangée sert, si elle a été confirmée pour cette adresse.
#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_models(
    service: tauri::State<'_, Arc<MatrixService>>,
    base_url: String,
    model: String,
) -> Result<DigestModels, String> {
    #[cfg(desktop)]
    let done = service.inner().clone().digest_models(base_url, model).await;
    #[cfg(mobile)]
    let done: Result<DigestModels> = {
        let _ = (&service, base_url, model);
        Err(off_desktop())
    };
    done.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_room_include(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
) -> Result<DigestState, String> {
    service.inner().clone().digest_room_include(room_id).await.map_err(crate::fail)
}

#[cfg(not(sans_tauri))]
#[tauri::command]
pub async fn digest_room_dismiss(
    service: tauri::State<'_, Arc<MatrixService>>,
    room_id: String,
) -> Result<DigestState, String> {
    service.inner().clone().digest_room_dismiss(room_id).await.map_err(crate::fail)
}

impl MatrixService {
    pub async fn digest_state(self: Arc<Self>) -> Result<DigestState> {
        let client = self.client().await?;
        let kept = kept(&self.saved_store().await?).await?;
        self.state_of(&client, kept).await
    }

    /// Range les réglages : la synthèse est activée. La clé ne passe jamais
    /// par ici. Une adresse autre que l'adresse confirmée attend la fenêtre de
    /// confirmation, qui s'ouvre, et ne sert à rien d'ici là ; de retour à
    /// l'adresse confirmée, sa clé sert de nouveau. Le modèle peut manquer :
    /// la confirmation d'une clé le choisit, et aucune synthèse ne part sans
    /// lui. Un modèle déjà rangé ne s'efface pas tant que la clé de son
    /// adresse est là, même si une autre clé attend. Sur le bureau, une
    /// exécution en cours est arrêtée, et le rythme repart des nouveaux
    /// réglages.
    pub async fn digest_configure(self: Arc<Self>, config: DigestConfig) -> Result<DigestState> {
        let client = self.client().await?;
        let mut config = checked(AVAILABLE, config)?;
        if let DigestScope::Selected { rooms } = &config.scope {
            self.check_admitted(&client, rooms).await?;
        }
        let store = self.saved_store().await?;
        // Lu avant toute écriture : une valeur illisible arrête la commande sans rien changer.
        let kept = kept(&store).await?;
        if let DigestScope::All { rooms, dismissed } = config.scope {
            let old = kept.config.as_ref().map(|kept| kept.scope.clone());
            config.scope = self.all_scope(&client, rooms, dismissed, old).await?;
        }
        // Le nom du modèle, la consigne et les réponses vont à la page : ils ne portent pas la clé.
        #[cfg(all(desktop, not(sans_tauri)))]
        secret::check_texts(&store, &config).await?;
        let url = &config.service.base_url;
        let confirmed = kept.key_for.as_ref().is_some_and(|base_url| base_url == url);
        let chosen = kept.config.as_ref().is_some_and(|old| &old.service.base_url == url && !lacks_model(old, url));
        if confirmed && chosen {
            check_model(&config.service.model)?;
        }
        let pending = match kept.pending {
            // Déjà en attente : l'enregistrement montré reste valable.
            Some(pending) if &pending.base_url == url => Some(pending),
            Some(_) if confirmed => {
                // De retour à l'adresse confirmée : l'adresse en attente ne sert plus.
                store.remove_value(PENDING_KEY).await?;
                None
            }
            None if confirmed => None,
            _ => {
                let pending = Pending::new(url)?;
                store.write_value(PENDING_KEY, &pending).await?;
                Some(pending)
            }
        };
        // Un autre service, ou d'autres canaux : les titres déjà écrits ne repartent pas.
        let moved = kept
            .config
            .as_ref()
            .is_some_and(|old| old.service.base_url != config.service.base_url || old.scope != config.scope);
        // L'interface reçoit l'état réel même si une écriture échoue : l'attente a pu changer.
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
        let state = after_writes(self.changed(&client, &store).await, written.err())?;
        if pending.is_some() {
            self.app.confirm_address().context("fenêtre de confirmation de l'adresse non ouverte")?;
        }
        Ok(state)
    }

    /// Un geste de la page : la fenêtre de confirmation s'ouvre pour saisir
    /// la clé de l'adresse des réglages, confirmée ou non. La clé ne passe
    /// que par la fenêtre.
    pub async fn digest_request_key(self: Arc<Self>) -> Result<DigestState> {
        let client = self.client().await?;
        let store = self.saved_store().await?;
        let kept = kept(&store).await?;
        let Some(config) = &kept.config else {
            return Err(anyhow::anyhow!("La synthèse n'est pas activée\u{a0}: aucune clé n'est à saisir."));
        };
        let state = if kept.pending.as_ref().is_some_and(|pending| pending.base_url == config.service.base_url) {
            self.state_of(&client, kept).await?
        } else {
            store.write_value(PENDING_KEY, &Pending::new(&config.service.base_url)?).await?;
            self.changed(&client, &store).await?
        };
        self.app.confirm_address().context("fenêtre de confirmation de l'adresse non ouverte")?;
        Ok(state)
    }

    /// « Désactiver et effacer » : les valeurs de la synthèse sont retirées de
    /// la base, sans être relues ; une valeur illisible s'efface aussi. La clé
    /// part la première, avant même l'arrêt de l'exécution, et chaque valeur
    /// est tentée même après un échec ; l'interface reçoit l'état réel (s'il
    /// se relit), puis l'appelant la première erreur d'écriture. Sur le bureau,
    /// l'exécution en cours et le rythme s'arrêtent avant que les autres
    /// valeurs ne s'effacent, et ce qu'un lancement a laissé sur le disque est
    /// effacé.
    pub async fn digest_disable(self: Arc<Self>) -> Result<DigestState> {
        let client = self.client().await?;
        let store = self.saved_store().await?;
        // Les listes des modèles en cours tiennent la clé : elles s'arrêtent avant
        // même son effacement. Une liste qui arrive ensuite attend la base, que
        // cette commande tient, et y trouve la clé effacée, sauf si son effacement
        // échoue : l'erreur le dit.
        #[cfg(all(desktop, not(sans_tauri)))]
        self.digest_erasures.send_modify(|erasures| *erasures += 1);
        // Avant l'arrêt de l'exécution, qui peut attendre iterion quelques secondes.
        let mut failed = secret::forget(&store).await.err();
        #[cfg(all(desktop, not(sans_tauri)))]
        let swept = self.digest_halted().await;
        for key in [CONFIG_KEY, PENDING_KEY, ENTRIES_KEY, SEEN_KEY, LAST_RUN_KEY, RECENT_SINCE_KEY, SINCE_KEY] {
            if let Err(e) = store.remove_value(key).await {
                failed.get_or_insert(e);
            }
        }
        let state = after_writes(self.changed(&client, &store).await, failed);
        #[cfg(all(desktop, not(sans_tauri)))]
        if let (Err(_), Err(left)) = (&state, &swept) {
            tracing::warn!("synthèse : reste d'un lancement non effacé : {left}");
        }
        // L'interface a reçu l'état réel : les valeurs sont effacées même si un reste ne l'est pas.
        let state = state?;
        #[cfg(all(desktop, not(sans_tauri)))]
        swept?;
        Ok(state)
    }

    /// Avance le repère « vu jusqu'à », au plus jusqu'à la synthèse rangée la
    /// plus récente ; il ne recule jamais.
    pub async fn digest_seen(self: Arc<Self>, ts: u64) -> Result<DigestState> {
        let client = self.client().await?;
        let store = self.saved_store().await?;
        let kept = kept(&store).await?;
        let latest = kept.entries.iter().map(|entry| entry.ts).max().unwrap_or(0);
        let ts = ts.min(latest);
        if ts <= kept.seen {
            return self.state_of(&client, kept).await;
        }
        store.write_value(SEEN_KEY, &ts).await?;
        self.changed(&client, &store).await
    }

    /// Mode « Tous » : un canal à confirmer est ajouté à ceux que la synthèse
    /// lit. Il doit être admis ; s'il était écarté, il ne l'est plus.
    pub async fn digest_room_include(self: Arc<Self>, room_id: String) -> Result<DigestState> {
        let client = self.client().await?;
        self.check_admitted(&client, std::slice::from_ref(&room_id)).await?;
        self.change_all_scope(&client, &room_id, |rooms, dismissed| {
            if rooms.contains(&room_id) {
                return Ok(false);
            }
            rooms.push(room_id.clone());
            rooms.sort();
            dismissed.retain(|kept| kept != &room_id);
            Ok(true)
        })
        .await
    }

    /// Mode « Tous » : un canal à confirmer est écarté, ou un canal retenu est
    /// retiré. Il ne sera plus proposé.
    pub async fn digest_room_dismiss(self: Arc<Self>, room_id: String) -> Result<DigestState> {
        let client = self.client().await?;
        let parsed = parsed_room(&room_id)?;
        let exclusion = self.digest_exclusion(&client, &parsed).await;
        self.change_all_scope(&client, &room_id, |rooms, dismissed| {
            if rooms.contains(&room_id) {
                rooms.retain(|kept| kept != &room_id);
            } else if dismissed.contains(&room_id) {
                return Ok(false);
            } else if let Some(why) = exclusion {
                // Ni retenu ni proposé : il n'y a rien à écarter.
                return Err(refused(&room_id, why));
            }
            dismissed.push(room_id.clone());
            dismissed.sort();
            Ok(true)
        })
        .await
    }

    /// Change les canaux du mode « Tous » ; `change` rend faux s'il n'y a rien
    /// à changer : rien n'est écrit, rien n'est annoncé. Un refus non plus.
    async fn change_all_scope(
        self: &Arc<Self>,
        client: &Client,
        room_id: &str,
        change: impl FnOnce(&mut Vec<String>, &mut Vec<String>) -> Result<bool>,
    ) -> Result<DigestState> {
        let store = self.saved_store().await?;
        let mut kept = kept(&store).await?;
        let Some(config) = kept.config.as_mut() else {
            return Err(anyhow::anyhow!("Canal «\u{a0}{room_id}\u{a0}» refusé\u{a0}: la synthèse n'est pas activée."));
        };
        let DigestScope::All { rooms, dismissed } = &mut config.scope else {
            return Err(anyhow::anyhow!(
                "Canal «\u{a0}{room_id}\u{a0}» refusé\u{a0}: la synthèse ne lit pas «\u{a0}Tous les canaux\u{a0}»."
            ));
        };
        if !change(rooms, dismissed)? {
            return self.state_of(client, kept).await;
        }
        store.write_value(CONFIG_KEY, config).await?;
        // D'autres canaux : les titres déjà écrits ne repartent pas.
        let noted = store.write_value(RECENT_SINCE_KEY, &super::reminders::now_ms()).await;
        // Les réglages rangés, même si l'instant ne l'est pas : une exécution en cours lit encore
        // les anciens canaux, elle s'arrête, et l'interface reçoit l'état réel avant l'erreur.
        #[cfg(all(desktop, not(sans_tauri)))]
        self.digest_rescheduled().await;
        after_writes(self.changed(client, &store).await, noted.err())
    }

    /// Les canaux du mode « Tous » à ranger. Déjà « Tous » : ceux du moteur,
    /// quoi que la page envoie. Au passage à « Tous » : ceux que la page a
    /// montrés (`asked`), chacun admis, sinon ceux admis à l'instant.
    async fn all_scope(
        &self,
        client: &Client,
        asked: Vec<String>,
        dismissed: Vec<String>,
        kept: Option<DigestScope>,
    ) -> Result<DigestScope> {
        if let Some(scope @ DigestScope::All { .. }) = kept {
            return Ok(scope);
        }
        if !dismissed.is_empty() {
            return Err(anyhow::anyhow!(
                "Canaux refusés\u{a0}: un canal ne s'écarte qu'une fois «\u{a0}Tous les canaux\u{a0}» choisi."
            ));
        }
        let mut rooms = if asked.is_empty() {
            self.joined_rooms(client)
                .await
                .into_iter()
                .filter(|room| room.exclusion.is_none())
                .map(|room| room.room_id)
                .collect()
        } else {
            check_rooms(&asked)?;
            self.check_admitted(client, &asked).await?;
            asked
        };
        if rooms.is_empty() {
            return Err(anyhow::anyhow!(
                "Canaux refusés\u{a0}: aucun canal ne peut être lu. La synthèse ne lit ni les messages directs, ni les salons ouverts aux externes, ni ceux dont la règle d'accès n'est pas encore connue. Réessayez dans un instant."
            ));
        }
        rooms.sort();
        Ok(DigestScope::All { rooms, dismissed: Vec::new() })
    }

    /// Chaque canal doit être admis, sinon le refus dit lequel et pourquoi.
    async fn check_admitted(&self, client: &Client, rooms: &[String]) -> Result<()> {
        for room in rooms {
            let room_id = parsed_room(room)?;
            if let Some(why) = self.digest_exclusion(client, &room_id).await {
                return Err(refused(room, why));
            }
        }
        Ok(())
    }

    /// Ce que la fenêtre de confirmation montre : l'adresse en attente,
    /// l'adresse confirmée jusqu'ici, et le jeton de cet enregistrement ; rien
    /// si rien n'attend.
    pub async fn digest_pending(self: Arc<Self>) -> Result<Option<PendingAddress>> {
        let kept = kept(&self.saved_store().await?).await?;
        Ok(kept.pending.map(|pending| PendingAddress {
            base_url: pending.base_url,
            confirmed: kept.key_for,
            token: pending.token,
        }))
    }

    /// La décision de la fenêtre de confirmation sur l'enregistrement qu'elle
    /// a montré (`token`). Confirmée, l'adresse et la clé saisie dans la
    /// fenêtre remplacent l'adresse confirmée et sa clé ; refusée, l'attente
    /// est oubliée, et la clé rangée reste. Un enregistrement changé
    /// entre-temps est refusé : la fenêtre doit montrer le nouveau.
    ///
    /// Des réglages sans modèle en reçoivent un ensuite : la décision rangée,
    /// la clé part une première fois vers l'adresse confirmée, pour demander
    /// ses modèles, et le DeepSeek le plus récent se range. Sans réponse, ou
    /// sans DeepSeek, le modèle reste à choisir. L'état s'annonce une fois,
    /// après ce choix.
    pub async fn digest_decide(
        self: Arc<Self>,
        token: String,
        confirm: bool,
        key: Option<String>,
    ) -> Result<DigestState> {
        // Abonné avant de ranger la clé : un effacement qui passe ensuite arrête la demande des modèles.
        #[cfg(all(desktop, not(sans_tauri)))]
        let erased = self.digest_erasures.subscribe();
        let client = self.client().await?;
        let store = self.saved_store().await?;
        let kept = kept(&store).await?;
        let (base_url, key) = decided(&kept, &token, confirm, key.as_deref())?;
        if let Some(key) = key {
            // Une synthèse écrite avant, qui citait cette clé, ne la rend plus à la page. Avant de
            // ranger la clé : en échec, rien n'est rangé, l'attente reste, et la décision se refait.
            #[cfg(all(desktop, not(sans_tauri)))]
            run::forget_key_in_entries(
                &store,
                &crate::iterion::workflow::Service::new(base_url.clone(), key.to_owned()),
            )
            .await?;
            secret::keep(&store, &base_url, key).await?;
        }
        // Une fois la clé rangée, chaque étape est tentée, et la première erreur rendue à la fin.
        let failed = store.remove_value(PENDING_KEY).await.err();
        // La clé rangée, même si la suite échoue : une exécution en cours ne garde pas l'ancienne
        // clé, le rythme repart, et l'interface reçoit l'état réel avant l'erreur.
        #[cfg(all(desktop, not(sans_tauri)))]
        if confirm {
            self.digest_rescheduled().await;
        }
        #[cfg(all(desktop, not(sans_tauri)))]
        if let Some(key) = key
            && kept.config.is_some_and(|config| lacks_model(&config, &base_url))
        {
            // Ni la base ni la session ne restent tenues pendant que le service répond : une autre
            // commande passe, et une déconnexion efface une base fermée.
            drop((store, client));
            return self.digest_first_model(erased, &base_url, key, failed).await;
        }
        after_writes(self.changed(&client, &store).await, failed)
    }

    /// Pourquoi la synthèse ne lit pas ce salon, ou `None` si elle peut le
    /// lire, d'après ce que la session en sait : la règle d'accès de la copie
    /// locale de l'état, sinon celle gardée par `access_rules.rs`, comme la
    /// colonne EXT de la liste. C'est l'aperçu de l'enregistrement et de
    /// l'état ; ces règles peuvent dater, et chaque lecture passe par
    /// [`Self::digest_read_exclusion`].
    pub(crate) async fn digest_exclusion(&self, client: &Client, room_id: &RoomId) -> Option<DigestExclusion> {
        let Some(room) = joined(client, room_id) else {
            return exclusion(RoomFacts::NOT_JOINED);
        };
        let rule = match local_access_rule(&room).await {
            Some(rule) => Some(rule),
            None => self.access_rules.lock().unwrap().get(room_id.as_str()).copied(),
        };
        exclusion(RoomFacts::of(&room, rule))
    }

    /// Le prédicat de chaque lecture (#1021) : pourquoi la synthèse ne lit pas
    /// ce salon à l'instant de le lire, ou `None`. La règle d'accès est relue
    /// sur le serveur, et retenue ; une lecture qui échoue refuse le salon
    /// (`UnknownRule`) : ni la copie locale ni la règle gardée ne la
    /// remplacent, elles peuvent dater. Compilé pour la collecte, qui n'existe
    /// que sur le bureau, et pour ses essais.
    #[cfg(any(all(desktop, not(sans_tauri)), test))]
    pub(crate) async fn digest_read_exclusion(&self, client: &Client, room_id: &RoomId) -> Option<DigestExclusion> {
        let Some(room) = joined(client, room_id) else {
            return exclusion(RoomFacts::NOT_JOINED);
        };
        let rule = self.server_access_rule(&room).await;
        exclusion(RoomFacts::of(&room, rule))
    }

    /// Les salons rejoints, hors espaces, triés, et ce qui empêche la synthèse
    /// de lire chacun.
    async fn joined_rooms(&self, client: &Client) -> Vec<JoinedRoom> {
        let mut rooms = Vec::new();
        for room in client.joined_rooms() {
            if !room.is_space() {
                let exclusion = self.digest_exclusion(client, room.room_id()).await;
                rooms.push(JoinedRoom { room_id: room.room_id().to_string(), exclusion });
            }
        }
        rooms.sort_by(|a, b| a.room_id.cmp(&b.room_id));
        rooms
    }

    /// Ce que la page sait de la synthèse : ce que la base garde, et ce que
    /// la session dit des salons à cet instant.
    async fn state_of(&self, client: &Client, kept: Kept) -> Result<DigestState> {
        let running = self.digest_running().await;
        self.state_with(client, kept, running).await
    }

    /// [`Self::state_of`], `running` donné par l'appelant : une exécution qui
    /// tient le verrou de la session.
    async fn state_with(&self, client: &Client, kept: Kept, running: bool) -> Result<DigestState> {
        let user_id = client.user_id().context("synthèse\u{a0}: état demandé pour un client sans compte")?.to_string();
        let joined_rooms = self.joined_rooms(client).await;
        let known: HashMap<&str, Option<DigestExclusion>> =
            joined_rooms.iter().map(|room| (room.room_id.as_str(), room.exclusion)).collect();
        let mut pending_rooms = Vec::new();
        let rooms: &[String] = match kept.config.as_ref().map(|config| &config.scope) {
            Some(DigestScope::Selected { rooms }) => rooms,
            Some(DigestScope::All { rooms, dismissed }) => {
                pending_rooms = joined_rooms
                    .iter()
                    .filter(|room| room.exclusion.is_none() && !rooms.contains(&room.room_id))
                    .filter(|room| !dismissed.contains(&room.room_id))
                    .map(|room| room.room_id.clone())
                    .collect();
                rooms
            }
            None => &[],
        };
        let mut excluded_rooms = Vec::new();
        for room in rooms {
            let reason = match (known.get(room.as_str()), RoomId::parse(room)) {
                (Some(exclusion), _) => *exclusion,
                (None, Ok(room_id)) => self.digest_exclusion(client, &room_id).await,
                (None, Err(_)) => Some(DigestExclusion::NotJoined),
            };
            if let Some(reason) = reason {
                excluded_rooms.push(ExcludedRoom { room_id: room.clone(), reason });
            }
        }
        Ok(DigestState {
            user_id,
            available: AVAILABLE,
            enabled: kept.config.is_some(),
            has_key: key_serves(kept.key_for.as_deref(), kept.config.as_ref()),
            pending_address: kept.pending.map(|pending| pending.base_url),
            config: kept.config,
            joined_rooms,
            pending_rooms,
            excluded_rooms,
            entries: kept.entries,
            running,
            last_run: kept.last_run,
            seen: kept.seen,
        })
    }

    /// L'état après un changement, envoyé à l'interface. Le verrou de `store`
    /// est encore tenu : deux changements de suite arrivent dans l'ordre.
    async fn changed(&self, client: &Client, store: &SavedStore<'_>) -> Result<DigestState> {
        let state = self.state_of(client, kept(store).await?).await?;
        self.announce(&state)?;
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

    /// Envoie l'état à l'interface, et retient les listes de canaux annoncées.
    /// Sous le verrou de la base, comme [`Self::changed`].
    fn announce(&self, state: &DigestState) -> Result<()> {
        self.app.emit(DIGEST_CHANGED, state)?;
        self.digest_rooms.lock().unwrap().announced = Some(Lists::of(state));
        Ok(())
    }

    /// L'empreinte de ce dont dépendent les canaux de la synthèse, d'après la
    /// liste des salons qui vient d'être calculée (`rows`), sans lecture de la
    /// base : salons rejoints, espaces, messages directs, règles d'accès.
    /// `None` si elle n'a pas changé depuis la dernière fois.
    pub(super) fn digest_room_facts(&self, client: &Client, rows: &RowCache) -> Option<u64> {
        let mut facts: Vec<(String, bool, bool, Option<AccessRule>)> = {
            let kept = self.access_rules.lock().unwrap();
            client
                .joined_rooms()
                .iter()
                .map(|room| {
                    let id = room.room_id().as_str();
                    let rule = rows.local_rule(id).or_else(|| kept.get(id).copied());
                    (id.to_owned(), room.is_space(), !room.direct_targets().is_empty(), rule)
                })
                .collect()
        };
        facts.sort();
        let mut hasher = DefaultHasher::new();
        facts.hash(&mut hasher);
        let facts = hasher.finish();
        let mut seen = self.digest_rooms.lock().unwrap();
        (seen.facts != Some(facts)).then(|| {
            seen.facts = Some(facts);
            facts
        })
    }

    /// Chaque salon d'une réponse de synchronisation (rejoint, quitté, état
    /// changé : règle d'accès) fait recalculer sa ligne de la liste des
    /// salons, et avec elle les canaux de la synthèse
    /// ([`Self::digest_rooms_listed`]) ; les autres lignes sont reprises
    /// (#702), et une réponse vide ne recalcule rien. La liste seule ne
    /// suffit pas : un salon quitté en sort sans la faire recalculer, et un
    /// salon rejoint peut y entrer avant que la session le dise rejoint.
    /// Un changement de `m.direct` arrive par la liste elle-même : le SDK met
    /// à jour le salon, et la liste en reçoit la nouvelle version.
    pub(super) async fn digest_rooms_task(self: Arc<Self>, client: Client) {
        use tokio::sync::broadcast::error::RecvError;
        let mut updates = client.subscribe_to_all_room_updates();
        loop {
            match updates.recv().await {
                Ok(updates) => {
                    for room_id in updates.joined.keys().chain(updates.left.keys()).chain(updates.invited.keys()) {
                        #[cfg(test)]
                        self.rooms_refresh.digest_marks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        self.rooms_refresh.room(room_id.as_str());
                    }
                    // Un salon quitté sort des réglages sans attendre la liste.
                    if !updates.left.is_empty() {
                        self.clone().digest_rooms_listed(client.clone()).await;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    self.rooms_refresh.notify_one();
                    self.clone().digest_rooms_listed(client.clone()).await;
                }
                Err(RecvError::Closed) => return,
            }
        }
    }

    /// La liste des salons a changé ce dont dépendent les canaux de la
    /// synthèse ([`Self::digest_room_facts`]), ou un salon a été quitté : un
    /// canal des réglages quitté en sort, et l'état est annoncé si ses listes
    /// ont changé. Une erreur ne change rien, se journalise, et la prochaine
    /// liste réessaie.
    pub(super) async fn digest_rooms_listed(self: Arc<Self>, client: Client) {
        if let Err(e) = self.follow_rooms(&client).await {
            // L'empreinte est oubliée : la prochaine liste des salons réessaie.
            self.digest_rooms.lock().unwrap().facts = None;
            tracing::warn!("synthèse : canaux non mis à jour après la liste des salons : {e:#}");
        }
    }

    async fn follow_rooms(&self, client: &Client) -> Result<()> {
        let store = self.saved_store().await?;
        let mut kept = kept(&store).await?;
        let Some(config) = kept.config.as_mut() else { return Ok(()) };
        // Quitté, un canal sort des réglages : rejoint de nouveau, il attend un geste.
        let rooms = match &mut config.scope {
            DigestScope::Selected { rooms } | DigestScope::All { rooms, .. } => rooms,
        };
        let before = rooms.len();
        rooms.retain(|room| RoomId::parse(room).is_ok_and(|room_id| joined(client, &room_id).is_some()));
        if rooms.len() != before {
            store.write_value(CONFIG_KEY, config).await?;
            self.changed(client, &store).await?;
            return Ok(());
        }
        let state = self.state_of(client, kept).await?;
        let announced = self.digest_rooms.lock().unwrap().announced.clone();
        if announced.as_ref() != Some(&Lists::of(&state)) {
            self.announce(&state)?;
        }
        Ok(())
    }
}

/// Le salon, s'il est rejoint.
fn joined(client: &Client, room_id: &RoomId) -> Option<Room> {
    client.get_room(room_id).filter(|room| room.state() == RoomState::Joined)
}

/// Ce que le prédicat sait d'un salon.
#[derive(Clone, Copy, Debug)]
pub struct RoomFacts {
    /// Le compte l'a rejoint.
    pub joined: bool,
    pub space: bool,
    /// Listé dans `m.direct` du compte.
    pub direct: bool,
    /// Sa règle d'accès Tchap, `None` si elle n'est pas connue.
    pub rule: Option<AccessRule>,
}

impl RoomFacts {
    const NOT_JOINED: Self = Self { joined: false, space: false, direct: false, rule: None };

    fn of(room: &Room, rule: Option<AccessRule>) -> Self {
        Self { joined: true, space: room.is_space(), direct: !room.direct_targets().is_empty(), rule }
    }
}

/// Pourquoi la synthèse ne lit pas un salon, ou `None` si elle peut le lire :
/// le compte ne l'a pas rejoint, c'est un espace, c'est un message direct
/// (`m.direct` ou règle `direct`), il est ouvert aux externes, ou sa règle
/// d'accès est inconnue. Ce qu'on sait de la règle vient de l'appelant :
/// l'aperçu ([`MatrixService::digest_exclusion`]) ou la lecture
/// ([`MatrixService::digest_read_exclusion`]).
pub fn exclusion(room: RoomFacts) -> Option<DigestExclusion> {
    if !room.joined {
        Some(DigestExclusion::NotJoined)
    } else if room.space {
        Some(DigestExclusion::Space)
    } else if room.direct || room.rule == Some(AccessRule::Direct) {
        Some(DigestExclusion::Direct)
    } else {
        match room.rule {
            None | Some(AccessRule::Unknown) => Some(DigestExclusion::UnknownRule),
            Some(AccessRule::External) => Some(DigestExclusion::External),
            Some(_) => None,
        }
    }
}

/// Le refus d'un canal que la synthèse ne lit pas.
fn refused(room: &str, why: DigestExclusion) -> anyhow::Error {
    let reason = match why {
        DigestExclusion::NotJoined => "ce compte ne l'a pas rejoint.",
        DigestExclusion::Space => "c'est un espace, pas un canal.",
        DigestExclusion::Direct => "c'est un message direct, que la synthèse ne lit jamais.",
        DigestExclusion::External => "il est ouvert aux externes, et la synthèse ne le lit pas.",
        DigestExclusion::UnknownRule => "sa règle d'accès n'est pas encore connue. Réessayez dans un instant.",
    };
    anyhow::anyhow!("Canal «\u{a0}{room}\u{a0}» refusé\u{a0}: {reason}")
}

fn parsed_room(room: &str) -> Result<matrix_sdk::ruma::OwnedRoomId> {
    RoomId::parse(room)
        .map_err(|_| anyhow::anyhow!("Canal «\u{a0}{room}\u{a0}» refusé\u{a0}: ce n'est pas un identifiant de salon."))
}

/// Une adresse qui attend la fenêtre de confirmation, sans clé : la clé se
/// saisit dans la fenêtre. Le jeton change à chaque nouvel enregistrement.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Pending {
    base_url: String,
    token: String,
}

impl Pending {
    fn new(base_url: &str) -> Result<Self> {
        Ok(Pending { base_url: base_url.to_owned(), token: crate::storage::random_hex(TOKEN_BYTES)? })
    }
}

/// La décision `token` sur ce que la base garde : l'adresse qui attend, et la
/// clé à ranger pour elle, sans les blancs autour, si l'agent confirme.
/// Refusée, elle ne change rien. La clé jugée ici peut partir vers l'adresse.
fn decided<'a>(kept: &Kept, token: &str, confirm: bool, key: Option<&'a str>) -> Result<(String, Option<&'a str>)> {
    let Some(pending) = &kept.pending else {
        return Err(anyhow::anyhow!("Aucune adresse n'attend de confirmation."));
    };
    if pending.token != token {
        return Err(anyhow::anyhow!("L'adresse en attente a changé entre-temps\u{a0}: relisez-la avant de décider."));
    }
    let base_url = pending.base_url.clone();
    let key = match (confirm, key) {
        (true, None) => return Err(anyhow::anyhow!(NO_KEY)),
        (false, Some(_)) => {
            return Err(anyhow::anyhow!("Une clé ne s'envoie qu'avec la confirmation de l'adresse."));
        }
        (false, None) => return Ok((base_url, None)),
        (true, Some(key)) => key,
    };
    // Sans réglages (effacés depuis que la fenêtre s'est ouverte), aucune clé ne se range.
    let Some(config) = &kept.config else {
        return Err(anyhow::anyhow!("La synthèse n'est pas activée\u{a0}: aucune clé n'est à saisir."));
    };
    let key = checked_key(key)?;
    // La clé se range liée à l'adresse en attente : elle ne la porte pas. Les réglages, eux,
    // peuvent garder une autre adresse (une écriture en panne derrière l'attente). Le nom du
    // modèle, la consigne et les réponses vont à la page : ils ne portent pas la clé non plus,
    // quelle que soit l'adresse que gardent les réglages.
    #[cfg(all(desktop, not(sans_tauri)))]
    if secret::address_holds_key(&base_url, key) {
        return Err(anyhow::anyhow!(secret::ADDRESS_HOLDS_KEY));
    }
    #[cfg(all(desktop, not(sans_tauri)))]
    if let Some(refusal) = secret::key_refusal(&base_url, key, config) {
        return Err(anyhow::anyhow!(refusal));
    }
    #[cfg(not(all(desktop, not(sans_tauri))))]
    let _ = config;
    Ok((base_url, Some(key)))
}

/// Ces réglages, pour l'adresse `base_url`, n'ont pas encore de modèle.
fn lacks_model(config: &DigestConfig, base_url: &str) -> bool {
    config.service.model.is_empty() && config.service.base_url == base_url
}

/// La clé rangée pour l'adresse confirmée `key_for` ne vaut que pour elle :
/// une autre adresse ne la reçoit jamais, ni l'adresse en attente. Sans
/// réglages, elle attend ceux de son adresse.
fn key_serves(key_for: Option<&str>, config: Option<&DigestConfig>) -> bool {
    key_for.is_some_and(|base_url| config.is_none_or(|config| base_url == config.service.base_url))
}

/// Ce que la base garde de la synthèse. La clé du service n'y est pas.
#[derive(Default)]
struct Kept {
    config: Option<DigestConfig>,
    /// L'adresse confirmée pour laquelle une clé est rangée.
    key_for: Option<String>,
    pending: Option<Pending>,
    entries: Vec<DigestEntry>,
    last_run: Option<DigestRun>,
    seen: u64,
}

/// La fin d'une suite d'écritures : l'état réel annoncé (`announced`), puis
/// la première erreur d'écriture (`failed`). Une erreur que l'appelant ne
/// reçoit pas est journalisée, sans sa cause : une erreur de lecture peut
/// citer la valeur lue.
pub(super) fn after_writes(announced: Result<DigestState>, failed: Option<anyhow::Error>) -> Result<DigestState> {
    match (announced, failed) {
        (Ok(state), None) => Ok(state),
        (Ok(_), Some(failed)) | (Err(failed), None) => Err(failed),
        (Err(unannounced), Some(failed)) => {
            tracing::warn!("synthèse : état non annoncé après un échec d'écriture : {unannounced}");
            Err(failed)
        }
    }
}

/// Lit ce que l'état montre, l'adresse que sert la clé et l'adresse en
/// attente. De la dernière exécution, les repères des canaux ne se lisent pas
/// ici. Une valeur
/// illisible est une erreur qui la nomme, jamais une valeur par défaut.
/// Synthèse éteinte : rien n'est lu, comme si rien n'avait été réglé.
async fn kept(store: &SavedStore<'_>) -> Result<Kept> {
    if !AVAILABLE {
        return Ok(Kept::default());
    }
    Ok(Kept {
        config: store.read_value(CONFIG_KEY).await.context("réglages de la synthèse illisibles")?,
        key_for: secret::bound(store).await?,
        pending: store
            .read_value(PENDING_KEY)
            .await
            .map_err(|_| anyhow::anyhow!("adresse en attente de confirmation illisible"))?,
        entries: store.read_value(ENTRIES_KEY).await.context("synthèses rangées illisibles")?,
        last_run: store.read_value(LAST_RUN_KEY).await.context("dernière exécution de la synthèse illisible")?,
        seen: store.read_value(SEEN_KEY).await.context("repère de lecture de la synthèse illisible")?,
    })
}

/// Les réglages tels qu'ils sont rangés, ou le refus qui dit quoi corriger.
/// Ce qui dépend de la session (canaux rejoints, admis) se vérifie ensuite.
fn checked(available: bool, mut config: DigestConfig) -> Result<DigestConfig> {
    require(available)?;
    config.service.base_url = checked_url(&config.service.base_url)?;
    // Vide, il est à choisir : l'appelant dit s'il l'accepte.
    if !config.service.model.is_empty() {
        check_model(&config.service.model)?;
    }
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
    // Les canaux du mode « Tous » se vérifient avec la session (`all_scope`).
    if let DigestScope::Selected { rooms } = &config.scope {
        check_rooms(rooms)?;
    }
    check_schedule(&config.schedule)?;
    check_answers(&config.answers)?;
    Ok(config)
}

/// Refuse ce qui ferait travailler une synthèse que cette app n'a pas.
fn require(available: bool) -> Result<()> {
    if available { Ok(()) } else { Err(off_desktop()) }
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
    // Une adresse rangée est tout en ASCII : un hôte non ASCII y passe en punycode
    // (« xn--… »), où une clé non ASCII tapée comme sous-domaine ne se reconnaît plus.
    // Les clés des services de modèles sont en ASCII.
    if !key.is_ascii() {
        return Err(anyhow::anyhow!(
            "Clé du service refusée\u{a0}: elle contient une lettre accentuée ou un caractère hors ASCII."
        ));
    }
    Ok(key)
}

/// Les canaux choisis : au moins un, chacun un identifiant de salon, une seule fois.
fn check_rooms(rooms: &[String]) -> Result<()> {
    if rooms.is_empty() {
        return Err(anyhow::anyhow!("Canaux refusés\u{a0}: aucun canal n'est choisi."));
    }
    for (index, room) in rooms.iter().enumerate() {
        parsed_room(room)?;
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
