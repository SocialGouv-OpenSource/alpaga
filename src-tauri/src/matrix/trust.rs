//! L'appareil qui a chiffré un message (#1730) : un avertissement quand son propriétaire ne
//! l'a pas vérifié. C'est le cas d'un appareil ajouté au compte par quelqu'un d'autre.
//!
//! **La règle** est celle d'Element : on signale l'appareil, jamais la personne que nous
//! n'avons pas vérifiée. Un appareil effacé du compte avant qu'on l'ait lu est signalé
//! aussi : sinon il suffirait de le retirer après l'envoi pour passer inaperçu. Un message
//! relu depuis la sauvegarde des clés ne dit pas d'où il vient : il n'est pas signalé.
//!
//! **Quand la confiance change**, rien à faire ici : à chaque appareil nouveau ou signé, le
//! SDK relit les messages chiffrés avec les clés de cet appareil, et la conversation repart
//! vers l'interface. Un essai le garde.

use matrix_sdk::deserialized_responses::{DeviceLinkProblem, EncryptionInfo, VerificationLevel, VerificationState};
use matrix_sdk_ui::timeline::EventTimelineItem;

/// Ce que l'interface signale d'un message, ou rien. Sur ce que dit le chiffrement du
/// message, et non sur `get_shield` du SDK, muet tant que le salon n'est pas su chiffré.
pub(super) fn warning(event: &EventTimelineItem) -> Option<&'static str> {
    event.encryption_info().and_then(of)
}

fn of(info: &EncryptionInfo) -> Option<&'static str> {
    let VerificationState::Unverified(level) = &info.verification_state else { return None };
    match level {
        VerificationLevel::UnsignedDevice => Some("unsignedDevice"),
        VerificationLevel::None(DeviceLinkProblem::MissingDevice) => Some("unknownDevice"),
        VerificationLevel::MismatchedSender => Some("mismatchedSender"),
        // Clé venue de la sauvegarde ou d'un autre appareil : sans preuve, mais ordinaire.
        VerificationLevel::None(DeviceLinkProblem::InsecureSource)
        // L'appareil est signé : il ne s'agit plus de lui, mais de la personne.
        | VerificationLevel::UnverifiedIdentity
        | VerificationLevel::VerificationViolation => None,
    }
}

#[cfg(test)]
#[path = "trust_tests.rs"]
mod tests;
