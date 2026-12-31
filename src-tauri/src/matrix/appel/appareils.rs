//! L'appareil de chaque clé d'appel (#1161) : le moteur vérifie l'appareil qui envoie
//! une clé.
//!
//! Une clé ne vient que d'un membre du salon. Elle n'arrive à la page que reçue chiffrée,
//! de l'appareil qu'elle annonce, qui n'est pas le nôtre et que son propriétaire a signé,
//! pour le salon de l'appel. Et la page n'envoie les siennes qu'à un membre du salon, sur
//! ses appareils signés par leur propriétaire.
//!
//! La clé d'un compte que la base locale ne dit pas encore membre est mise de côté, peu de
//! temps : la synchronisation peut apporter son adhésion après elle. Elle ne coûte aucune
//! demande au serveur.
//!
//! Le pilote du SDK ne dit d'un message que son type, son contenu, son expéditeur et
//! s'il était chiffré : le moteur écoute les mêmes messages de son côté, où le SDK
//! dit de quel appareil ils viennent.

#[cfg(test)]
mod essais;

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    pin::Pin,
    time::Duration,
};

use futures_util::{Stream, StreamExt, future::join_all};
use matrix_sdk::ruma::api::{
    client::{keys::get_keys, state::get_state_event_for_key},
    error::ErrorKind,
};
use matrix_sdk::{
    Room, ToDeviceMessage,
    deserialized_responses::{AlgorithmInfo, DeviceLinkProblem, EncryptionInfo, VerificationLevel, VerificationState},
    ruma::{
        DeviceId, OwnedDeviceId, OwnedUserId, UserId,
        events::{StateEventType, ToDeviceEventType, room::member::MembershipState},
    },
    sync::RoomUpdate,
};
use serde_json::{Map, Value};
use tokio::{
    sync::broadcast::{Receiver, error::RecvError},
    time::Instant,
};

use super::droits::CALL_KEYS;

/// Au plus, pour que le moteur reçoive de son côté un message que le pilote donne déjà.
const ARRIVAL: Duration = Duration::from_secs(3);
/// Au plus, pour relire des appareils sur le serveur, à la réception comme à l'envoi.
const READ: Duration = Duration::from_secs(3);
/// Messages gardés, au plus, en attendant que le pilote les donne.
const KEPT: usize = 256;
/// Clés mises de côté, au plus, par compte et en tout, et combien de temps au plus.
const ASIDE_PER_ACCOUNT: usize = 4;
const ASIDE: usize = 32;
const ASIDE_FOR: Duration = Duration::from_secs(30);

/// Une clé d'un compte que la base locale ne dit pas membre : son adhésion peut la suivre.
struct Aside {
    raw: String,
    data: Value,
    encryption: EncryptionInfo,
    until: Instant,
}

/// Une clé jugée : son texte pour la page, ce qu'il porte, et le verdict.
pub(crate) struct Judged {
    pub(crate) raw: String,
    pub(crate) data: Value,
    pub(crate) verdict: Result<(), Discarded>,
}

/// Pourquoi une clé n'arrive pas à la page. Sans identifiant : la phrase va au journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Discarded {
    /// Le moteur ne l'a pas reçue à temps de son côté.
    Unheard,
    Clear,
    Device,
    Own,
    Room,
    /// L'expéditeur n'est pas membre du salon.
    Stranger,
    Unsigned,
    /// L'identité du compte a changé depuis sa vérification.
    Changed,
    /// Ses clés n'ont pas pu être relues : on ne sait pas s'il est signé.
    Unread,
}

impl Discarded {
    fn why(self) -> &'static str {
        match self {
            Self::Unheard => "le moteur ne l'a pas reçue",
            Self::Clear => "reçue sans chiffrement",
            Self::Device => "elle n'annonce pas l'appareil qui l'envoie",
            Self::Own => "elle vient de cet appareil",
            Self::Room => "elle est pour un autre salon",
            Self::Stranger => "son expéditeur n'est pas membre du salon",
            Self::Unsigned => "appareil que son propriétaire n'a pas signé",
            Self::Changed => "identité du compte changée depuis sa vérification",
            Self::Unread => "appareil pas relu",
        }
    }

    /// Ce que la page en apprend, par un motif fermé. Rien pour une clé qui ne touche aucune
    /// vignette de cet appel.
    pub(crate) fn told(self) -> Option<&'static str> {
        match self {
            Self::Own | Self::Room | Self::Stranger => None,
            Self::Unsigned => Some("non_verifie"),
            _ => Some("ecartee"),
        }
    }
}

/// Ce qu'on sait, avant un envoi, de l'adhésion d'un compte au salon.
#[derive(Clone, Copy)]
enum Membership {
    Member,
    Outside,
    /// Le serveur ne l'a pas dit : délai dépassé, panne ou refus.
    Unread,
}

/// Ce que l'état de vérification d'un message dit de l'appareil qui l'envoie.
enum Standing {
    Signed,
    /// Vérifié : par son propriétaire et nous, ou sur cet appareil seulement.
    Verified,
    Changed,
    Unsigned,
    /// Ses clés n'étaient pas encore lues ici.
    Unread,
}

fn standing(state: &VerificationState) -> Standing {
    match state {
        VerificationState::Verified => Standing::Verified,
        VerificationState::Unverified(VerificationLevel::UnverifiedIdentity) => Standing::Signed,
        VerificationState::Unverified(VerificationLevel::VerificationViolation) => Standing::Changed,
        VerificationState::Unverified(
            VerificationLevel::UnsignedDevice | VerificationLevel::None(DeviceLinkProblem::MissingDevice),
        ) => Standing::Unread,
        VerificationState::Unverified(
            VerificationLevel::MismatchedSender | VerificationLevel::None(DeviceLinkProblem::InsecureSource),
        ) => Standing::Unsigned,
    }
}

/// Les appareils des participants, tels que la base locale les connaît.
pub(crate) struct Devices {
    room: Room,
    /// Les appareils que le serveur a déjà montrés à une relecture, pendant cet appel : ils
    /// ne sont plus relus.
    read: BTreeSet<(OwnedUserId, OwnedDeviceId)>,
    /// Les relectures faites d'avance pour les clés en attente : pas refaites pour elles,
    /// même ratées.
    tried: BTreeSet<(OwnedUserId, OwnedDeviceId)>,
    /// Les destinataires du dernier envoi écartés faute d'avoir pu lire leur adhésion ou leur
    /// appareil (compte, puis appareils) : à réessayer. Un appareil relu et sans signature n'en
    /// est pas, ni un compte hors du salon.
    unread: BTreeMap<String, Vec<String>>,
}

impl Devices {
    pub(crate) fn new(room: Room) -> Self {
        Self { room, read: BTreeSet::new(), tried: BTreeSet::new(), unread: BTreeMap::new() }
    }

    /// Les destinataires pas relus du dernier envoi, rendus une fois.
    pub(crate) fn unread(&mut self) -> BTreeMap<String, Vec<String>> {
        std::mem::take(&mut self.unread)
    }

    async fn member(&self, user: &UserId) -> bool {
        let member = self.room.get_member_no_sync(user).await.ok().flatten();
        member.is_some_and(|member| *member.membership() == MembershipState::Join)
    }

    /// La base locale d'abord. Un compte qu'elle ne dit pas membre est demandé au serveur, au
    /// plus [`READ`] : elle peut ne pas encore connaître son arrivée.
    async fn membership(&self, user: &UserId) -> Membership {
        if self.member(user).await {
            return Membership::Member;
        }
        let request = get_state_event_for_key::v3::Request::new(
            self.room.room_id().to_owned(),
            StateEventType::RoomMember,
            user.to_string(),
        );
        match tokio::time::timeout(READ, self.room.client().send(request).into_future()).await {
            Ok(Ok(response)) => match response.into_content().deserialize_as_unchecked::<Value>() {
                Ok(content) if content["membership"] == "join" => Membership::Member,
                Ok(_) => Membership::Outside,
                Err(_) => Membership::Unread,
            },
            Ok(Err(error)) if matches!(error.client_api_error_kind(), Some(ErrorKind::NotFound)) => Membership::Outside,
            _ => Membership::Unread,
        }
    }

    /// La clé curve25519 de cet appareil, s'il est connu et signé par son propriétaire.
    async fn signed(&self, user: &UserId, device: &DeviceId) -> Option<String> {
        let encryption = self.room.client().encryption();
        let found = encryption.get_device(user, device).await.ok()??;
        if !found.is_cross_signed_by_owner() {
            return None;
        }
        let identity = encryption.get_user_identity(user).await.ok()?;
        if identity.is_some_and(|identity| identity.has_verification_violation()) {
            return None;
        }
        Some(found.curve25519_key()?.to_base64())
    }

    /// Relit sur le serveur les comptes de ces appareils, au plus [`READ`] chacun, tous à
    /// la fois. Une relecture ratée (délai, réseau) ne compte pas : une prochaine clé la
    /// retente. Rend les comptes restés sans réponse.
    async fn read(&mut self, unknown: &[(OwnedUserId, OwnedDeviceId)]) -> BTreeSet<OwnedUserId> {
        let done = |pair| self.read.contains(pair) || self.tried.contains(pair);
        let users: BTreeSet<&OwnedUserId> = unknown.iter().filter(|pair| !done(pair)).map(|(user, _)| user).collect();
        let encryption = self.room.client().encryption();
        let queries = users.iter().map(|user| tokio::time::timeout(READ, encryption.request_user_identity(user)));
        let answers = join_all(queries).await;
        let (answered, silent): (Vec<_>, Vec<_>) =
            users.into_iter().zip(answers).partition(|(_, answer)| matches!(answer, Ok(Ok(_))));
        let answered: BTreeSet<&OwnedUserId> = answered.into_iter().map(|(user, _)| user).collect();
        if !silent.is_empty() {
            tracing::warn!("appel : appareils de {} compte(s) pas relus", silent.len());
        }
        // Une réponse sans l'appareil (serveur de son compte injoignable) ne compte pas non plus.
        for pair in unknown.iter().filter(|(user, _)| answered.contains(user)) {
            if matches!(encryption.get_device(&pair.0, &pair.1).await, Ok(Some(_))) {
                self.read.insert(pair.clone());
            }
        }
        silent.into_iter().map(|(user, _)| user.clone()).collect()
    }

    /// Parmi ces appareils restés inconnus, ceux que leur serveur ne montre pas alors qu'il
    /// répond pour leur compte : supprimés. La relecture du SDK ne dit pas quels comptes sa
    /// réponse portait, on le redemande donc. Sans réponse, aucun n'est dit supprimé.
    async fn gone(&self, unknown: &[(OwnedUserId, OwnedDeviceId)]) -> BTreeSet<(OwnedUserId, OwnedDeviceId)> {
        let client = self.room.client();
        let mut missing = Vec::new();
        for (user, device) in unknown {
            if matches!(client.encryption().get_device(user, device).await, Ok(None)) {
                missing.push((user.clone(), device.clone()));
            }
        }
        if missing.is_empty() {
            return BTreeSet::new();
        }
        let mut request = get_keys::v3::Request::new();
        request.device_keys = missing.iter().map(|(user, _)| (user.clone(), Vec::new())).collect();
        let Ok(Ok(response)) = tokio::time::timeout(READ, client.send(request).into_future()).await else {
            return BTreeSet::new();
        };
        missing
            .into_iter()
            .filter(|(user, device)| {
                !response.failures.contains_key(user.server_name().as_str())
                    && response.device_keys.get(user).is_some_and(|devices| !devices.contains_key(device))
            })
            .collect()
    }

    /// Ne laisse, dans les destinataires d'un envoi de la page (compte, puis
    /// appareil), que les appareils signés par leur propriétaire, d'un membre du salon.
    /// « * », tous les appareils d'un compte, est refusé. Faux : il ne reste personne.
    pub(crate) async fn recipients(&mut self, messages: &mut Value) -> bool {
        let asked: Vec<(OwnedUserId, OwnedDeviceId)> = messages
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(user, devices)| Some((UserId::parse(user.as_str()).ok()?, devices.as_object()?)))
            .flat_map(|(user, devices)| {
                devices.keys().filter(|device| *device != "*").map(move |device| (user.clone(), device.as_str().into()))
            })
            .collect();
        // L'adhésion d'abord, à chaque envoi : d'un autre compte, aucun appareil n'est lu.
        let users: BTreeSet<OwnedUserId> = asked.iter().map(|(user, _)| user.clone()).collect();
        let answers = join_all(users.iter().map(|user| self.membership(user))).await;
        let memberships: BTreeMap<OwnedUserId, Membership> = users.into_iter().zip(answers).collect();
        self.unread.clear();
        let (mut members, mut outside, mut unheard) = (Vec::new(), 0, 0);
        for (user, device) in &asked {
            match memberships[user] {
                Membership::Member => members.push((user.clone(), device.clone())),
                Membership::Outside => outside += 1,
                Membership::Unread => {
                    unheard += 1;
                    self.unread.entry(user.to_string()).or_default().push(device.to_string());
                }
            }
        }
        let mut unknown = Vec::new();
        for (user, device) in &members {
            if self.signed(user, device).await.is_none() {
                unknown.push((user.clone(), device.clone()));
            }
        }
        // Un compte resté sans réponse n'est pas redemandé : la file attendrait deux fois.
        let silent = self.read(&unknown).await;
        unknown.retain(|(user, _)| !silent.contains(user));
        let gone = self.gone(&unknown).await;
        let mut kept = Map::new();
        let (mut signed, mut unsigned, mut removed, mut unread) = (0, 0, 0, 0);
        for (user, device) in &members {
            if self.signed(user, device).await.is_none() {
                // Relu et toujours sans signature, supprimé, ou pas relu du tout.
                let pair = (user.clone(), device.clone());
                if self.read.contains(&pair) {
                    unsigned += 1;
                } else if gone.contains(&pair) {
                    removed += 1;
                } else {
                    unread += 1;
                    self.unread.entry(user.to_string()).or_default().push(device.to_string());
                }
                continue;
            }
            let content = messages[user.as_str()][device.as_str()].clone();
            let devices = kept.entry(user.as_str()).or_insert_with(|| Value::Object(Map::new()));
            if let Some(devices) = devices.as_object_mut() {
                devices.insert(device.as_str().to_owned(), content);
                signed += 1;
            }
        }
        let total: usize = messages
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, devices)| devices.as_object().map_or(1, Map::len))
            .sum();
        if outside > 0 {
            tracing::warn!("appel : {outside} destinataire(s) sans la clé : compte pas membre du salon");
        }
        if unheard > 0 {
            tracing::warn!("appel : {unheard} destinataire(s) sans la clé : adhésion au salon pas lue");
        }
        if unsigned > 0 {
            tracing::warn!("appel : {unsigned} destinataire(s) sans la clé : appareil non signé par son propriétaire");
        }
        if removed > 0 {
            tracing::warn!("appel : {removed} destinataire(s) sans la clé : appareil que son serveur ne montre plus");
        }
        if unread > 0 {
            tracing::warn!("appel : {unread} destinataire(s) sans la clé : appareil pas relu");
        }
        if total > asked.len() {
            tracing::warn!("appel : {} destinataire(s) mal désigné(s), « * » compris : retirés", total - asked.len());
        }
        *messages = Value::Object(kept);
        signed > 0
    }
}

/// Les clés d'appel telles que le moteur les reçoit, pour juger celles que le pilote
/// donne à la page.
pub(crate) struct Inbox {
    devices: Devices,
    heard: Pin<Box<dyn Stream<Item = ToDeviceMessage> + Send>>,
    kept: VecDeque<ToDeviceMessage>,
    /// Les clés mises de côté, dans leur ordre d'arrivée. Elles partent avec l'appel.
    aside: VecDeque<Aside>,
    aside_for: Duration,
    /// Ce que la synchronisation apporte au salon de l'appel.
    updates: Receiver<RoomUpdate>,
    discarded: usize,
}

impl Inbox {
    /// Abonne le moteur aux clés d'appel. À faire avant de lancer le pilote : ce qu'il
    /// donne à la page, le moteur doit l'avoir reçu aussi.
    pub(crate) fn new(room: Room) -> Self {
        let types = CALL_KEYS.iter().map(|kind| ToDeviceEventType::from(*kind)).collect();
        let heard = room.client().subscribe_to_custom_to_device_messages(types);
        Self::hearing(room, Box::pin(heard))
    }

    pub(crate) fn hearing(room: Room, heard: Pin<Box<dyn Stream<Item = ToDeviceMessage> + Send>>) -> Self {
        let (kept, aside, updates) = (VecDeque::new(), VecDeque::new(), room.subscribe_to_updates());
        Self { devices: Devices::new(room), heard, kept, aside, aside_for: ASIDE_FOR, updates, discarded: 0 }
    }

    /// Les appareils de plusieurs clés en attente, relus tous à la fois avant de les juger :
    /// la file attend une relecture, et non une par clé. Comme à la réception, seuls les
    /// comptes des membres du salon sont relus.
    pub(crate) async fn read_ahead<'a>(&mut self, keys: impl ExactSizeIterator<Item = &'a Value>) {
        self.devices.tried.clear();
        if keys.len() < 2 {
            return;
        }
        let mut unknown = Vec::new();
        for data in keys {
            let Some(sender) = data["sender"].as_str().and_then(|sender| UserId::parse(sender).ok()) else { continue };
            let Some(device) = data["content"]["member"]["claimed_device_id"].as_str() else { continue };
            let device: OwnedDeviceId = device.into();
            if self.devices.signed(&sender, &device).await.is_none() && self.devices.member(&sender).await {
                unknown.push((sender, device));
            }
        }
        self.devices.read(&unknown).await;
        self.devices.tried.extend(unknown);
    }

    /// Juge la clé que le pilote donne à la page (`raw`, et `data` qu'il porte). Rend les
    /// clés décidées, dans l'ordre : aucune pour celle qui est mise de côté ; avant celle
    /// qui passe, les clés du même compte qui attendaient, qu'elle ne doit pas doubler.
    pub(crate) async fn receive(&mut self, raw: String, data: Value) -> Vec<Judged> {
        let encryption = match self.encryption(&data).await {
            Ok(encryption) => encryption,
            Err(why) => return vec![self.decided(raw, data, Err(why))],
        };
        match self.judge(&data, &encryption).await {
            Err(Discarded::Stranger) => self.set_aside(raw, data, encryption),
            verdict => {
                let mut decided = match verdict {
                    Ok(()) => self.release(Some(&encryption.sender)).await,
                    Err(_) => Vec::new(),
                };
                decided.push(self.decided(raw, data, verdict));
                decided
            }
        }
    }

    /// Met cette clé de côté. Rend celle qu'elle chasse, la plus ancienne de son compte ou
    /// de toutes, écartée.
    fn set_aside(&mut self, raw: String, data: Value, encryption: EncryptionInfo) -> Vec<Judged> {
        let same = |aside: &Aside| aside.encryption.sender == encryption.sender;
        let chased = if self.aside.iter().filter(|aside| same(aside)).count() == ASIDE_PER_ACCOUNT {
            self.aside.iter().position(same)
        } else {
            (self.aside.len() == ASIDE).then_some(0)
        };
        let chased = chased.and_then(|chased| self.aside.remove(chased));
        let until = Instant::now() + self.aside_for;
        self.aside.push_back(Aside { raw, data, encryption, until });
        tracing::info!("appel : clé mise de côté, adhésion au salon attendue ({} en attente)", self.aside.len());
        chased.map(|aside| self.decided(aside.raw, aside.data, Err(Discarded::Stranger))).into_iter().collect()
    }

    /// Attend qu'une clé mise de côté soit peut-être à rendre : le salon a bougé, ou le
    /// délai de la plus ancienne est passé. Sans clé de côté, ne finit pas. S'interrompt
    /// sans rien perdre.
    pub(crate) async fn stirred(&mut self) {
        let Some(until) = self.aside.front().map(|aside| aside.until) else {
            return std::future::pending().await;
        };
        // En retard sur le salon, on relit la base de même : cela ne coûte rien au réseau.
        if let Ok(Err(RecvError::Closed)) = tokio::time::timeout_at(until, self.updates.recv()).await {
            tokio::time::sleep_until(until).await;
        }
    }

    /// Les clés mises de côté dont l'adhésion est là, jugées à nouveau comme les autres, et
    /// celles dont le délai est passé, écartées. Avec `only`, celles de ce compte seulement.
    pub(crate) async fn release(&mut self, only: Option<&UserId>) -> Vec<Judged> {
        let now = Instant::now();
        // Une seule lecture par compte : une clé plus récente ne sort pas avant une ancienne.
        let mut members = BTreeMap::new();
        let mut due = Vec::new();
        for aside in std::mem::take(&mut self.aside) {
            let sender = &aside.encryption.sender;
            if only.is_none_or(|only| only == sender) {
                if !members.contains_key(sender) {
                    members.insert(sender.clone(), self.devices.member(sender).await);
                }
                if members[sender] || aside.until <= now {
                    if members[sender] {
                        tracing::info!("appel : adhésion arrivée, clé mise de côté jugée à nouveau");
                    }
                    due.push(aside);
                    continue;
                }
            }
            self.aside.push_back(aside);
        }
        if only.is_none() {
            self.read_ahead(due.iter().map(|aside| &aside.data)).await;
        }
        let mut decided = Vec::new();
        for Aside { raw, data, encryption, .. } in due {
            let verdict = self.judge(&data, &encryption).await;
            decided.push(self.decided(raw, data, verdict));
        }
        decided
    }

    /// Le verdict sur le moment, sans rien mettre de côté.
    #[cfg(test)]
    async fn admit(&mut self, data: &Value) -> Result<(), Discarded> {
        match self.encryption(data).await {
            Ok(encryption) => self.judge(data, &encryption).await,
            Err(why) => Err(why),
        }
    }

    fn decided(&mut self, raw: String, data: Value, verdict: Result<(), Discarded>) -> Judged {
        if let Err(why) = verdict {
            self.discarded += 1;
            tracing::warn!("appel : clé écartée, {} ({} depuis l'entrée)", why.why(), self.discarded);
        }
        Judged { raw, data, verdict }
    }

    /// De quel appareil vient cette clé, telle que le pilote la donne à la page (`type`,
    /// `sender`, `content`) : le SDK le dit au moteur, qui l'a reçue de son côté.
    async fn encryption(&mut self, data: &Value) -> Result<EncryptionInfo, Discarded> {
        let message = self.message(data).await.ok_or(Discarded::Unheard)?;
        message.encryption_info.ok_or(Discarded::Clear)
    }

    /// Cette clé va-t-elle à la page ?
    async fn judge(&mut self, data: &Value, encryption: &EncryptionInfo) -> Result<(), Discarded> {
        let device = self.announced(&data["content"], encryption)?;
        // Lu dans la base locale, où l'entrée dans l'appel a mis la liste entière.
        if !self.devices.member(&encryption.sender).await {
            return Err(Discarded::Stranger);
        }
        match standing(&encryption.verification_state) {
            Standing::Signed => Ok(()),
            // Vérifié sur cet appareil seulement ne suffit pas : la signature se relit.
            Standing::Verified => match self.devices.signed(&encryption.sender, device).await {
                Some(_) => Ok(()),
                None => Err(Discarded::Unsigned),
            },
            Standing::Changed => Err(Discarded::Changed),
            Standing::Unsigned => Err(Discarded::Unsigned),
            Standing::Unread => self.read_again(encryption, device).await,
        }
    }

    /// L'appareil qui envoie, si la clé l'annonce, qu'il n'est pas le nôtre et qu'elle
    /// est pour le salon de l'appel.
    fn announced<'a>(&self, content: &Value, encryption: &'a EncryptionInfo) -> Result<&'a DeviceId, Discarded> {
        let device = encryption.sender_device.as_deref().ok_or(Discarded::Device)?;
        if content["member"]["claimed_device_id"].as_str() != Some(device.as_str()) {
            return Err(Discarded::Device);
        }
        let room = &self.devices.room;
        if encryption.sender == room.own_user_id() && room.client().device_id() == Some(device) {
            return Err(Discarded::Own);
        }
        if content["room_id"].as_str() != Some(room.room_id().as_str()) {
            return Err(Discarded::Room);
        }
        Ok(device)
    }

    /// Le nouvel arrivant : son appareil ou sa signature n'étaient pas encore lus ici.
    /// La clé du message doit être celle de l'appareil relu. L'expéditeur est membre
    /// du salon, [`Self::judge`] l'a vérifié.
    async fn read_again(&mut self, encryption: &EncryptionInfo, device: &DeviceId) -> Result<(), Discarded> {
        let AlgorithmInfo::OlmV1Curve25519AesSha2 { curve25519_public_key_base64: used } = &encryption.algorithm_info
        else {
            return Err(Discarded::Unsigned);
        };
        let sender = &encryption.sender;
        let mut found = self.devices.signed(sender, device).await;
        if found.is_none() {
            self.devices.read(&[(sender.clone(), device.to_owned())]).await;
            found = self.devices.signed(sender, device).await;
        }
        match found {
            Some(key) if key == *used => Ok(()),
            None if !self.devices.read.contains(&(sender.clone(), device.to_owned())) => Err(Discarded::Unread),
            _ => Err(Discarded::Unsigned),
        }
    }

    /// Le message reçu par le moteur qui est celui-là : même expéditeur, même type,
    /// même contenu. Chacun ne sert qu'une fois.
    async fn message(&mut self, data: &Value) -> Option<ToDeviceMessage> {
        let deadline = Instant::now() + ARRIVAL;
        loop {
            if let Some(found) = self.kept.iter().position(|kept| same(kept, data)) {
                return self.kept.remove(found);
            }
            let next = tokio::time::timeout_at(deadline, self.heard.next()).await.ok()??;
            if self.kept.len() == KEPT {
                self.kept.pop_front();
            }
            self.kept.push_back(next);
        }
    }
}

fn same(message: &ToDeviceMessage, data: &Value) -> bool {
    serde_json::from_str::<Value>(message.raw.json().get())
        .is_ok_and(|heard| ["type", "sender", "content"].iter().all(|field| heard[field] == data[field]))
}
