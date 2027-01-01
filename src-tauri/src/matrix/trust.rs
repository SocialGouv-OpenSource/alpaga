//! L'appareil qui a chiffré un message (#1730) : un avertissement quand son propriétaire ne
//! l'a pas vérifié. C'est le cas d'un appareil ajouté au compte par quelqu'un d'autre.
//!
//! **La règle** : on signale l'appareil, jamais la personne que nous n'avons pas vérifiée. Un
//! appareil effacé du compte avant qu'on l'ait lu est signalé aussi : sinon il suffirait de le
//! retirer après l'envoi pour passer inaperçu. Un message relu depuis la sauvegarde des clés ne
//! dit pas d'où il vient : il n'est pas signalé. Element signale en plus ce dernier cas, en gris,
//! et l'identité d'une personne qui a changé après vérification, en rouge.
//!
//! **Cet appareil-ci** n'est jamais signalé, même si l'agent a remis sa vérification à plus tard :
//! ses propres messages porteraient tous le signe. Il se reconnaît à sa clé, que personne ne peut
//! imiter ; le nom de l'appareil, lui, est celui que le serveur donne. Un autre appareil non
//! vérifié du même compte reste signalé : c'est peut-être un intrus.
//!
//! **Quand la confiance change**, rien à faire ici : à chaque appareil nouveau ou signé, le
//! SDK relit les messages chiffrés avec les clés de cet appareil, et la conversation repart
//! vers l'interface. Un essai le garde.

use matrix_sdk::{
    Client,
    deserialized_responses::{AlgorithmInfo, DeviceLinkProblem, EncryptionInfo, VerificationLevel, VerificationState},
};
use matrix_sdk_ui::timeline::EventTimelineItem;

/// La clé de cet appareil, telle que les messages qu'il chiffre la portent.
pub(super) async fn own_key(client: &Client) -> Option<String> {
    Some(client.encryption().curve25519_key().await?.to_base64())
}

/// Ce que l'interface signale d'un message, ou rien. Sur ce que dit le chiffrement du
/// message, et non sur `get_shield` du SDK, muet tant que le salon n'est pas su chiffré.
pub(super) fn warning(event: &EventTimelineItem, own_key: Option<&str>) -> Option<&'static str> {
    event.encryption_info().and_then(|info| of(info, own_key))
}

fn of(info: &EncryptionInfo, own_key: Option<&str>) -> Option<&'static str> {
    let VerificationState::Unverified(level) = &info.verification_state else { return None };
    match level {
        VerificationLevel::MismatchedSender => Some("mismatchedSender"),
        _ if own_key.is_some_and(|key| encrypted_with(info, key)) => None,
        VerificationLevel::UnsignedDevice => Some("unsignedDevice"),
        VerificationLevel::None(DeviceLinkProblem::MissingDevice) => Some("unknownDevice"),
        // Clé venue de la sauvegarde ou d'un autre appareil : sans preuve, mais ordinaire.
        VerificationLevel::None(DeviceLinkProblem::InsecureSource)
        // L'appareil est signé : il ne s'agit plus de lui, mais de la personne.
        | VerificationLevel::UnverifiedIdentity
        | VerificationLevel::VerificationViolation => None,
    }
}

fn encrypted_with(info: &EncryptionInfo, key: &str) -> bool {
    matches!(&info.algorithm_info, AlgorithmInfo::MegolmV1AesSha2 { curve25519_key, .. } if curve25519_key == key)
}

#[cfg(test)]
#[path = "trust_tests.rs"]
mod tests;
