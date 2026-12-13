//! Protocole `causerie-media://` : la page demande les avatars à cette adresse,
//! le moteur les sert depuis le cache du SDK ou le serveur Tchap. La page n'a
//! ainsi jamais le jeton d'accès, et les images restent en cache d'une session
//! à l'autre.
//!
//! Adresse : `causerie-media://localhost/<serveur>%2F<identifiant>` (sous
//! Windows : `http://causerie-media.localhost/…`), construite par
//! `convertFileSrc` côté page.

use std::sync::Arc;

use tauri::{
    Manager, Runtime, UriSchemeContext, UriSchemeResponder,
    http::{Request, Response, StatusCode, header},
};

use crate::matrix::MatrixService;

pub const SCHEME: &str = "causerie-media";

pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    // Moteur pas encore démarré : la page garde les initiales.
    let Some(service) = ctx.app_handle().try_state::<Arc<MatrixService>>().map(|s| s.inner().clone()) else {
        responder.respond(empty(StatusCode::SERVICE_UNAVAILABLE));
        return;
    };
    let target = media_path(request.uri().path());
    tauri::async_runtime::spawn(async move {
        let response = match target {
            None => empty(StatusCode::BAD_REQUEST),
            Some((server, media_id)) => match service.avatar(&server, &media_id).await {
                Ok(bytes) => Response::builder()
                    .header(header::CONTENT_TYPE, image_type(&bytes))
                    .header(header::CACHE_CONTROL, "max-age=86400")
                    .body(bytes)
                    .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR)),
                Err(error) => {
                    tracing::debug!("avatar indisponible : {error:#}");
                    empty(StatusCode::NOT_FOUND)
                }
            },
        };
        responder.respond(response);
    });
}

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

/// `/<serveur>%2F<identifiant>` → (serveur, identifiant), caractères vérifiés.
fn media_path(path: &str) -> Option<(String, String)> {
    let decoded = percent_decode(path.trim_start_matches('/'))?;
    let (server, media_id) = decoded.split_once('/')?;
    let server_ok = !server.is_empty()
        && server.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    let id_ok = !media_id.is_empty() && media_id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    (server_ok && id_ok).then(|| (server.to_owned(), media_id.to_owned()))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(text.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Type d'image d'après ses premiers octets (le SDK ne rend que le contenu).
fn image_type(bytes: &[u8]) -> &'static str {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_addresses() {
        assert_eq!(
            media_path("/agent.social.tchap.gouv.fr%2FAbCd_12-x"),
            Some(("agent.social.tchap.gouv.fr".to_owned(), "AbCd_12-x".to_owned()))
        );
        assert_eq!(media_path("/localhost%3A8448%2Fabc"), Some(("localhost:8448".to_owned(), "abc".to_owned())));
        assert_eq!(media_path("/serveur%2F..%2Fetc"), None);
        assert_eq!(media_path("/sans-identifiant"), None);
        assert_eq!(media_path("/%ZZ"), None);
    }

    #[test]
    fn image_types() {
        assert_eq!(image_type(b"\x89PNG\r\n"), "image/png");
        assert_eq!(image_type(&[0xFF, 0xD8, 0xFF, 0xE0]), "image/jpeg");
        assert_eq!(image_type(b"RIFF\0\0\0\0WEBPVP8"), "image/webp");
        assert_eq!(image_type(b"?"), "application/octet-stream");
    }
}
