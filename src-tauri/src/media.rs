//! Protocole `alpaga-media://` : la page demande les avatars et les images
//! des messages à cette adresse, le moteur les sert depuis le cache du SDK ou
//! le serveur Tchap. La page n'a ainsi jamais le jeton d'accès, ni les clés
//! des fichiers chiffrés. Le cache est celui de la base chiffrée du compte,
//! effacée à la déconnexion : la WebView ne garde aucune image sur le disque
//! (`no-store`).
//!
//! Adresses (sous Windows : `http://alpaga-media.localhost/…`), construites
//! par `convertFileSrc` côté page :
//! - avatar : `alpaga-media://localhost/<serveur>%2F<identifiant>` ;
//! - image d'un message : `alpaga-media://localhost/<identifiant de
//!   l'événement>`, qui commence par `$` (`%24`), ce qu'un nom de serveur ne
//!   fait jamais. Le moteur ne la sert qu'après le feu vert de l'antivirus :
//!   sa vignette, ou l'image entière avec `?full` (visionneuse) ;
//! - vignette d'un aperçu de lien (#16) : la même adresse, avec `?apercu=<rang>`,
//!   elle aussi après le feu vert de l'antivirus.
//!
//! Une image qui échoue trois fois de suite n'est plus demandée au serveur
//! pendant 30 minutes (#564) : la page garde les initiales, ou la carte du
//! fichier. Une vignette refusée par le pare-feu de Tchap était redemandée
//! toutes les 60 s, sans fin.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use tauri::{
    Manager, Runtime, UriSchemeContext, UriSchemeResponder,
    http::{Request, Response, StatusCode, header},
};

use crate::matrix::MatrixService;

pub const SCHEME: &str = "alpaga-media";

pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    // Essai d'appel : la page d'Element Call n'a pas à voir les images du compte.
    if ctx.webview_label() == crate::appel::WINDOW {
        responder.respond(empty(StatusCode::FORBIDDEN));
        return;
    }
    // Moteur pas encore démarré : la page garde les initiales.
    let Some(service) = ctx.app_handle().try_state::<Arc<MatrixService>>().map(|s| s.inner().clone()) else {
        responder.respond(empty(StatusCode::SERVICE_UNAVAILABLE));
        return;
    };
    let target = target(request.uri().path(), request.uri().query());
    let key = format!("{}?{}", request.uri().path(), request.uri().query().unwrap_or_default());
    if given_up(&mut FAILURES.lock().unwrap(), &key, Instant::now()) {
        responder.respond(empty(StatusCode::NOT_FOUND));
        return;
    }
    tauri::async_runtime::spawn(async move {
        let response = match target {
            None => empty(StatusCode::BAD_REQUEST),
            Some(Target::Avatar { server, media_id }) => match service.avatar(&server, &media_id).await {
                Ok(bytes) => image_response(bytes),
                Err(error) => {
                    tracing::debug!("avatar indisponible : {error:#}");
                    empty(StatusCode::NOT_FOUND)
                }
            },
            Some(Target::Message { event_id, full }) => match service.message_image(&event_id, full).await {
                Ok(bytes) => image_response(bytes),
                Err(error) => {
                    tracing::debug!("image de message indisponible : {error:#}");
                    empty(StatusCode::NOT_FOUND)
                }
            },
            Some(Target::Preview { event_id, index }) => match service.preview_image(&event_id, index).await {
                Ok(bytes) => image_response(bytes),
                Err(error) => {
                    tracing::debug!("vignette d'aperçu indisponible : {error:#}");
                    empty(StatusCode::NOT_FOUND)
                }
            },
        };
        let mut failures = FAILURES.lock().unwrap();
        if response.status() == StatusCode::NOT_FOUND {
            failed(&mut failures, key, Instant::now());
        } else {
            failures.remove(&key);
        }
        drop(failures);
        responder.respond(response);
    });
}

/// Échecs d'affilée avant d'abandonner une image (#564).
const GIVE_UP_AFTER: u32 = 3;
/// Durée de l'abandon : un serveur rétabli resservira l'image ensuite.
const GIVE_UP_FOR: Duration = Duration::from_secs(30 * 60);

/// Images en échec : adresse demandée → échecs d'affilée et dernier échec.
static FAILURES: LazyLock<Mutex<HashMap<String, (u32, Instant)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// L'image a échoué `GIVE_UP_AFTER` fois, la dernière il y a moins de `GIVE_UP_FOR`.
fn given_up(failures: &mut HashMap<String, (u32, Instant)>, key: &str, now: Instant) -> bool {
    match failures.get(key) {
        Some(&(count, last)) if count >= GIVE_UP_AFTER => {
            if now.duration_since(last) < GIVE_UP_FOR {
                return true;
            }
            // Abandon fini : un nouvel essai, puis trois échecs de nouveau.
            failures.remove(key);
            false
        }
        _ => false,
    }
}

fn failed(failures: &mut HashMap<String, (u32, Instant)>, key: String, now: Instant) {
    let entry = failures.entry(key).or_insert((0, now));
    *entry = (entry.0 + 1, now);
}

/// Image pour la page : la WebView ne la garde pas sur le disque, le cache est
/// celui du SDK, dans la base chiffrée du compte.
fn image_response(bytes: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .header(header::CONTENT_TYPE, image_type(&bytes))
        .header(header::CACHE_CONTROL, "no-store")
        .body(bytes)
        .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR))
}

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

#[derive(Debug, PartialEq)]
enum Target {
    Avatar {
        server: String,
        media_id: String,
    },
    /// Image du message qui porte cet identifiant d'événement : sa vignette,
    /// ou l'image entière (`full`).
    Message {
        event_id: String,
        full: bool,
    },
    /// Vignette de l'aperçu de lien de ce rang dans le message (#16).
    Preview {
        event_id: String,
        index: usize,
    },
}

fn target(path: &str, query: Option<&str>) -> Option<Target> {
    let decoded = percent_decode(path.trim_start_matches('/'))?;
    if decoded.starts_with('$') {
        // Le moteur vérifie l'identifiant (`EventId::parse`) et ne sert que
        // les messages qu'il a affichés.
        let ok = decoded.len() <= 255 && decoded.chars().all(|c| c.is_ascii_graphic());
        if !ok {
            return None;
        }
        return match query {
            None => Some(Target::Message { event_id: decoded, full: false }),
            Some("full") => Some(Target::Message { event_id: decoded, full: true }),
            // Trois aperçus au plus par message : rangs 0 à 2.
            Some(query) => match query.strip_prefix("apercu=") {
                Some(index @ ("0" | "1" | "2")) => {
                    Some(Target::Preview { event_id: decoded, index: index.parse().unwrap_or_default() })
                }
                _ => None,
            },
        };
    }
    let (server, media_id) = media_path(&decoded)?;
    Some(Target::Avatar { server, media_id })
}

/// `<serveur>/<identifiant>` → (serveur, identifiant), caractères vérifiés.
fn media_path(decoded: &str) -> Option<(String, String)> {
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
    fn une_image_en_echec_est_abandonnee_apres_trois_essais_pour_un_temps() {
        let mut failures = HashMap::new();
        let start = Instant::now();
        let key = "/tchap.example/vignette?";
        for i in 0..GIVE_UP_AFTER {
            assert!(!given_up(&mut failures, key, start), "essai {}", i + 1);
            failed(&mut failures, key.to_owned(), start);
        }
        assert!(given_up(&mut failures, key, start + Duration::from_secs(60)));
        // Une autre image n'est pas touchée.
        assert!(!given_up(&mut failures, "/tchap.example/autre?", start));
        // Après l'abandon, un nouvel essai.
        assert!(!given_up(&mut failures, key, start + GIVE_UP_FOR));
        assert!(!failures.contains_key(key));
    }

    fn avatar(server: &str, media_id: &str) -> Option<Target> {
        Some(Target::Avatar { server: server.to_owned(), media_id: media_id.to_owned() })
    }

    #[test]
    fn media_addresses() {
        assert_eq!(
            target("/agent.social.tchap.gouv.fr%2FAbCd_12-x", None),
            avatar("agent.social.tchap.gouv.fr", "AbCd_12-x")
        );
        assert_eq!(target("/localhost%3A8448%2Fabc", None), avatar("localhost:8448", "abc"));
        assert_eq!(target("/serveur%2F..%2Fetc", None), None);
        assert_eq!(target("/sans-identifiant", None), None);
        assert_eq!(target("/%ZZ", None), None);
    }

    #[test]
    fn message_image_addresses() {
        // Identifiant d'événement des salons récents (base64 « URL ») ou
        // anciens (base64 avec « / » et « + »), encodé par la page.
        let message = |event_id: &str, full| Some(Target::Message { event_id: event_id.to_owned(), full });
        assert_eq!(target("/%24AbC-d_e", None), message("$AbC-d_e", false));
        assert_eq!(target("/%24a%2Fb%2Bc", None), message("$a/b+c", false));
        assert_eq!(target("/%24avec%20espace", None), None);
        assert_eq!(target(&format!("/%24{}", "a".repeat(255)), None), None);
        // L'image entière, pour la visionneuse ; toute autre requête est refusée.
        assert_eq!(target("/%24AbC-d_e", Some("full")), message("$AbC-d_e", true));
        assert_eq!(target("/%24AbC-d_e", Some("full=1")), None);
        // La vignette d'un aperçu de lien (#16) : rangs 0 à 2 seulement.
        let preview = |index| Some(Target::Preview { event_id: "$AbC-d_e".to_owned(), index });
        assert_eq!(target("/%24AbC-d_e", Some("apercu=0")), preview(0));
        assert_eq!(target("/%24AbC-d_e", Some("apercu=2")), preview(2));
        for refused in ["apercu=3", "apercu=", "apercu=-1", "apercu=01", "apercu=0&full"] {
            assert_eq!(target("/%24AbC-d_e", Some(refused)), None, "{refused}");
        }
    }

    #[test]
    fn images_stay_out_of_the_webview_cache() {
        let response = image_response(b"\x89PNG\r\n\x1a\n".to_vec());
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
    }

    #[test]
    fn image_types() {
        assert_eq!(image_type(b"\x89PNG\r\n"), "image/png");
        assert_eq!(image_type(&[0xFF, 0xD8, 0xFF, 0xE0]), "image/jpeg");
        assert_eq!(image_type(b"RIFF\0\0\0\0WEBPVP8"), "image/webp");
        assert_eq!(image_type(b"?"), "application/octet-stream");
    }
}
