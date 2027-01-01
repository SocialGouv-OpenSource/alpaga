//! Le serveur ne répond pas (#1611) : le reconnaître dans une erreur du SDK, et le dire
//! sans accuser ce qu'on lui demandait. Sur une erreur 503, le SDK relance sa requête
//! pendant un quart d'heure : qui attend une réponse borne aussi son attente.

use matrix_sdk::{Error, HttpError, event_cache::EventCacheError, paginators::PaginatorError};
use matrix_sdk_ui::timeline::Error as TimelineError;

/// À la suite de « Impossible d’aller à ce message : », par exemple.
pub(super) const NO_ANSWER: &str = "le serveur ne répond pas. Réessayez dans un moment.";

/// Pas de réseau, un serveur en panne, ou trop de demandes (429) : ce qu'on demandait n'est
/// pas en cause, et réessayer un peu plus tard est le bon conseil.
pub(super) fn http_down(error: &HttpError) -> bool {
    matches!(error, HttpError::Reqwest(_))
        || error
            .as_client_api_error()
            .is_some_and(|api| api.status_code.is_server_error() || api.status_code.as_u16() == 429)
}

fn sdk_down(error: &Error) -> bool {
    matches!(error, Error::Http(error) if http_down(error))
}

/// La même chose pour une timeline qui n'a pas pu s'ouvrir autour d'un message.
pub(super) fn timeline_down(error: &anyhow::Error) -> bool {
    match error.downcast_ref::<TimelineError>() {
        Some(TimelineError::Sdk(error)) => sdk_down(error),
        Some(TimelineError::EventCacheError(
            EventCacheError::InitialPaginationError(PaginatorError::SdkError(error))
            | EventCacheError::PaginationError(error),
        )) => sdk_down(error),
        Some(_) => false,
        None => error.downcast_ref::<Error>().is_some_and(sdk_down),
    }
}
