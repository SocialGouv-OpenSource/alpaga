//! La clé de récupération n'a pas ouvert la session : pourquoi (#1610). Le SDK lit
//! d'abord le coffre sur le serveur ; s'il n'y arrive pas, la clé n'a même pas été
//! essayée, et la dire incorrecte pousserait à en changer.
//!
//! Aucun texte d'erreur du SDK ne sort d'ici : celui d'une clé mal formée cite le
//! caractère en cause, ou des octets de la clé. Le journal n'a que [`KeyRefusal::log`].

use std::time::Duration;

use matrix_sdk::{
    Client, Error, HttpError,
    encryption::{
        identities::ManualVerifyError,
        recovery::RecoveryError,
        secret_storage::{DecryptionError, ImportError, SecretStorageError},
    },
    ruma::events::GlobalAccountDataEventType,
};

/// Le temps laissé à la vérification. Sur une erreur 503, le SDK relance chaque
/// requête pendant un quart d'heure.
pub(super) const LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum KeyRefusal {
    /// La clé n'ouvre pas le coffre du compte.
    Wrong,
    /// Pas de réseau, serveur en panne, ou trop lent.
    Unreachable,
    /// Tout le reste : rien ne dit que la clé soit fausse.
    Other,
}

impl KeyRefusal {
    /// La phrase affichée, dans l'app comme dans la version terminal.
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::Wrong => "Clé de récupération incorrecte. Vérifiez-la et réessayez.",
            Self::Unreachable => {
                "Le serveur ne répond pas\u{a0}: la vérification n’a pas pu se terminer. Votre clé n’a pas été refusée. Vérifiez votre connexion, puis réessayez."
            }
            Self::Other => {
                "La vérification n’a pas pu se terminer. Votre clé n’a pas été refusée\u{a0}: gardez-la, et réessayez dans un moment."
            }
        }
    }

    pub(super) fn log(self) -> &'static str {
        match self {
            Self::Wrong => "clé incorrecte",
            Self::Unreachable => "serveur sans réponse",
            Self::Other => "autre erreur",
        }
    }
}

/// Ouvre le coffre du compte avec cette clé et en reprend les secrets, en un temps
/// borné. Interrompu, le SDK ne garde rien qui gêne l'essai suivant : il reprend tout.
pub(super) async fn recover(client: &Client, key: &str, limit: Duration) -> Result<(), KeyRefusal> {
    let attempt = async {
        let Err(error) = client.encryption().recovery().recover(key).await else { return Ok(()) };
        Err(match refusal(&error) {
            Some(refusal) => refusal,
            None if key_was_checked(client).await => KeyRefusal::Other,
            None => KeyRefusal::Wrong,
        })
    };
    tokio::time::timeout(limit, attempt).await.unwrap_or(Err(KeyRefusal::Unreachable))
}

/// Les cas de `DecodeError` où la clé est en cause : mal formée, ou pas la bonne. Tout
/// autre cas, même inconnu, n'accuse pas la clé. L'essai `pourquoi_la_cle_n_a_pas_suffi`
/// le vérifie contre le vrai SDK, à chaque montée de version.
const KEY_AT_FAULT: [&str; 6] = ["Prefix(", "Parity(", "Base58(", "Base64(", "KeyLength(", "Mac("];

/// Rien quand un secret ne se déchiffre pas : tout dépend alors de [`key_was_checked`].
fn refusal(error: &RecoveryError) -> Option<KeyRefusal> {
    let error = match error {
        RecoveryError::Sdk(error) => return Some(sdk(error)),
        RecoveryError::SecretStorage(error) => error,
        RecoveryError::BackupExistsOnServer => return Some(KeyRefusal::Other),
    };
    Some(match error {
        SecretStorageError::SecretStorageKey(error) => {
            // Le SDK ne laisse pas nommer ce type : on lit le nom du cas, et rien d'autre.
            let case = format!("{error:?}");
            if KEY_AT_FAULT.iter().any(|fault| case.starts_with(fault)) { KeyRefusal::Wrong } else { KeyRefusal::Other }
        }
        SecretStorageError::Decryption(DecryptionError::Mac(_))
        | SecretStorageError::ImportError { error: ImportError::Decryption(DecryptionError::Mac(_)), .. } => {
            return None;
        }
        SecretStorageError::Sdk(error) | SecretStorageError::ImportError { error: ImportError::Sdk(error), .. } => {
            sdk(error)
        }
        SecretStorageError::Verification(ManualVerifyError::Http(error)) => http(error),
        _ => KeyRefusal::Other,
    })
}

fn sdk(error: &Error) -> KeyRefusal {
    match error {
        Error::Http(error) => http(error),
        _ => KeyRefusal::Other,
    }
}

fn http(error: &HttpError) -> KeyRefusal {
    let down = matches!(error, HttpError::Reqwest(_))
        || error.as_client_api_error().is_some_and(|api| api.status_code.is_server_error());
    if down { KeyRefusal::Unreachable } else { KeyRefusal::Other }
}

/// Le coffre a de quoi contrôler la clé : le SDK l'a alors reconnue avant de lire les
/// secrets. Un coffre ancien peut ne rien avoir : le SDK prend n'importe quelle clé, et
/// la mauvaise ne se voit qu'au premier secret.
async fn key_was_checked(client: &Client) -> bool {
    let account = client.account();
    let field = async |kind: GlobalAccountDataEventType, name: &str| {
        account.fetch_account_data(kind).await.ok()??.get_field::<String>(name).ok()?
    };
    let Some(id) = field(GlobalAccountDataEventType::SecretStorageDefaultKey, "key").await else { return true };
    let kind = GlobalAccountDataEventType::SecretStorageKey(id);
    field(kind.clone(), "iv").await.is_some() && field(kind, "mac").await.is_some()
}
