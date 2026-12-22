//! Requêtes du SDK en erreur, dans le journal (#735).
//!
//! Le SDK écrit chaque requête en erreur (« Error while sending request »),
//! sans son chemin : celui-ci n'est que dans le span `send` de
//! `matrix_sdk::http_client`, que le niveau par défaut coupe. Le corps de la
//! réponse, lui, y est entier : une page HTML de pare-feu y tient des
//! dizaines de lignes. Cette couche voit ce span, et elle seule. À l'échec
//! final d'une requête, après les relances du SDK, elle écrit une ligne courte :
//!
//! ```text
//! requête en erreur : GET /_matrix/client/v3/notifications : 500, réponse qui n'est pas du Matrix, 2 essais
//! requête refusée : GET /_matrix/client/v3/rooms/{salon}/event/{événement} : 404 NotFound « Event not found. », 1 essai
//! ```
//!
//! Les identifiants (salons, événements, personnes, alias), et tout segment
//! qui en a l'air, sont remplacés. Un refus (4xx) est une réponse ordinaire du
//! serveur : il s'écrit en INFO. Le reste s'écrit en WARN.
//!
//! Un état de salon absent (404 à la lecture de `…/state/…`) n'est pas une
//! erreur : le salon n'a pas cet événement, par exemple pas de règle d'accès
//! Tchap (#735). Rien ne s'écrit pour lui.

use std::fmt;

use tracing::{
    Event, Id, Level, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Record},
};
use tracing_subscriber::{Layer, layer::Context, registry::LookupSpan};

/// La cible des requêtes du SDK, et le nom de leur span.
pub const TARGET: &str = "matrix_sdk::http_client";
const SPAN: &str = "send";

/// La couche : `sink` reçoit le niveau et la ligne de chaque requête en erreur.
pub struct RequestErrors<F> {
    sink: F,
}

impl<F: Fn(Level, String)> RequestErrors<F> {
    pub fn new(sink: F) -> Self {
        Self { sink }
    }
}

/// Ce que le span d'une requête dit d'elle.
#[derive(Default)]
struct Request {
    method: String,
    uri: String,
    status: Option<u64>,
    /// Relances annoncées par le SDK.
    retries: u32,
}

impl Visit for Request {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        match field.name() {
            "method" => self.method = format!("{value:?}"),
            "uri" => self.uri = format!("{value:?}").trim_matches('"').to_owned(),
            _ => {}
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "method" => self.method = value.to_owned(),
            "uri" => self.uri = value.to_owned(),
            _ => {}
        }
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "status" {
            self.status = Some(value);
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        if field.name() == "status" {
            self.status = u64::try_from(value).ok();
        }
    }
}

/// Le texte d'un événement.
#[derive(Default)]
struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl Request {
    /// Un état de salon lu et absent : la réponse ordinaire du serveur pour
    /// un salon qui n'a pas cet événement.
    fn absent_state(&self, error: &str) -> bool {
        self.status == Some(404)
            && self.method.eq_ignore_ascii_case("GET")
            && request_path(&self.uri).contains("/state/")
            && error.contains("kind: NotFound")
    }

    /// Le niveau et la ligne du journal, d'après l'erreur rendue par le SDK ;
    /// rien pour un état de salon absent.
    fn line(&self, error: &str) -> Option<(Level, String)> {
        if self.absent_state(error) {
            return None;
        }
        let refused = self.status.is_some_and(|status| (400..500).contains(&status));
        let status = self.status.map_or_else(|| "sans réponse".to_owned(), |status| status.to_string());
        let detail = if error.contains("NotJson") {
            ", réponse qui n'est pas du Matrix".to_owned()
        } else {
            server_error(error).map(|detail| format!(" {detail}")).unwrap_or_default()
        };
        let tries = self.retries + 1;
        let tries = if tries == 1 { "1 essai".to_owned() } else { format!("{tries} essais") };
        let what = if refused { "requête refusée" } else { "requête en erreur" };
        let method = if self.method.is_empty() { "?" } else { &self.method };
        // Insécables devant « : », comme les textes de l'app (essai de typographie).
        let line = format!("{what}\u{a0}: {method} {}\u{a0}: {status}{detail}, {tries}", request_path(&self.uri));
        Some((if refused { Level::INFO } else { Level::WARN }, line))
    }
}

/// Le genre et le message d'une erreur Matrix, d'après l'erreur du SDK
/// (`kind: NotFound, message: "Event not found."`), sans identifiants.
fn server_error(error: &str) -> Option<String> {
    let kind = error.split("kind: ").nth(1)?.split(|c: char| !c.is_ascii_alphanumeric()).next()?;
    let message = error.split("message: \"").nth(1).and_then(|rest| rest.split('"').next()).map(|message| {
        let words: Vec<&str> = message.split(' ').map(anonymous_word).collect();
        let message: String = words.join(" ").chars().take(80).collect();
        format!(" «\u{a0}{message}\u{a0}»")
    });
    Some(format!("{kind}{}", message.unwrap_or_default()))
}

/// Le chemin d'une requête, sans l'adresse du serveur ni les identifiants.
pub fn request_path(uri: &str) -> String {
    let path = url::Url::parse(uri).map(|url| url.path().to_owned()).unwrap_or_else(|_| uri.to_owned());
    path.split('/').map(anonymous).collect::<Vec<_>>().join("/")
}

/// Un segment de chemin, remplacé s'il porte un identifiant.
fn anonymous(part: &str) -> std::borrow::Cow<'_, str> {
    let sigil = |raw: char, encoded: &str| part.starts_with(raw) || part.starts_with(encoded);
    let replaced = if sigil('!', "%21") {
        "{salon}"
    } else if sigil('$', "%24") {
        "{événement}"
    } else if sigil('@', "%40") {
        "{personne}"
    } else if sigil('#', "%23") {
        "{alias}"
    } else if plain(part) {
        return part.into();
    } else {
        "{…}"
    };
    replaced.into()
}

/// Un mot d'un message d'erreur, remplacé s'il est un identifiant.
fn anonymous_word(word: &str) -> &str {
    match word.chars().next() {
        Some('!') => "{salon}",
        Some('$') => "{événement}",
        Some('@') => "{personne}",
        Some('#') => "{alias}",
        _ => word,
    }
}

/// Un segment ordinaire d'API : minuscules, chiffres, `.`, `_`, `-`, sans
/// longue suite de chiffres (« v3 », « org.matrix.msc3575 », « m.room.name »).
/// Les jetons, identifiants d'appareil ou de média, eux, ont des majuscules ou
/// de longs nombres.
fn plain(part: &str) -> bool {
    let mut digits = 0;
    for c in part.chars() {
        if c.is_ascii_digit() {
            digits += 1;
            if digits > 5 {
                return false;
            }
        } else if c.is_ascii_lowercase() || matches!(c, '.' | '_' | '-') {
            digits = 0;
        } else {
            return false;
        }
    }
    true
}

impl<S, F> Layer<S> for RequestErrors<F>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    F: Fn(Level, String) + Send + Sync + 'static,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        if attrs.metadata().name() != SPAN || attrs.metadata().target() != TARGET {
            return;
        }
        if let Some(span) = ctx.span(id) {
            let mut request = Request::default();
            attrs.record(&mut request);
            span.extensions_mut().insert(request);
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(id)
            && let Some(request) = span.extensions_mut().get_mut::<Request>()
        {
            values.record(request);
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let level = *event.metadata().level();
        if level > Level::WARN {
            return;
        }
        let Some(scope) = ctx.event_scope(event) else { return };
        let mut line = None;
        for span in scope {
            let mut extensions = span.extensions_mut();
            let Some(request) = extensions.get_mut::<Request>() else { continue };
            if level == Level::ERROR {
                let mut message = Message::default();
                event.record(&mut message);
                line = request.line(&message.0);
            } else {
                request.retries += 1;
            }
            break;
        }
        // Hors de l'emprunt du span : la ligne repasse par le journal.
        if let Some((level, line)) = line {
            (self.sink)(level, line);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tracing_subscriber::{filter::Targets, prelude::*};

    use super::*;

    #[test]
    fn le_chemin_sans_identifiants() {
        assert_eq!(
            request_path(
                "https://serveur.exemple/_matrix/client/v3/rooms/%21abc%3Aexemple/state/im.vector.room.access_rules/"
            ),
            "/_matrix/client/v3/rooms/{salon}/state/im.vector.room.access_rules/"
        );
        assert_eq!(
            request_path("https://serveur.exemple/_matrix/client/v3/rooms/!abc:exemple/event/$Ev3nt"),
            "/_matrix/client/v3/rooms/{salon}/event/{événement}"
        );
        assert_eq!(
            request_path("https://serveur.exemple/_matrix/client/v3/user/%40moi%3Aexemple/account_data/m.direct"),
            "/_matrix/client/v3/user/{personne}/account_data/m.direct"
        );
        assert_eq!(
            request_path("https://serveur.exemple/_matrix/client/v3/rooms/!a:b/send/m.room.message/m1734712345678.0"),
            "/_matrix/client/v3/rooms/{salon}/send/m.room.message/{…}"
        );
        assert_eq!(
            request_path("https://serveur.exemple/_matrix/client/unstable/org.matrix.simplified_msc3575/sync"),
            "/_matrix/client/unstable/org.matrix.simplified_msc3575/sync"
        );
        assert_eq!(
            request_path("https://serveur.exemple/_matrix/client/v3/devices/ABCDEFGH"),
            "/_matrix/client/v3/devices/{…}"
        );
    }

    /// Ce que la couche écrit pour des événements comme ceux du SDK.
    fn lines(emit: impl FnOnce()) -> Vec<(Level, String)> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = {
            let seen = seen.clone();
            move |level, line| seen.lock().unwrap().push((level, line))
        };
        let subscriber = tracing_subscriber::registry()
            .with(RequestErrors::new(sink).with_filter(Targets::new().with_target(TARGET, Level::INFO)));
        tracing::subscriber::with_default(subscriber, emit);
        seen.lock().unwrap().clone()
    }

    fn request(uri: &str) -> tracing::Span {
        let span = tracing::info_span!(
            target: "matrix_sdk::http_client",
            "send",
            uri = tracing::field::Empty,
            method = tracing::field::Empty,
            status = tracing::field::Empty
        );
        span.record("method", tracing::field::display("GET")).record("uri", uri.to_owned());
        span
    }

    #[test]
    fn une_page_de_pare_feu_apres_relances() {
        let written = lines(|| {
            let span = request("https://serveur.exemple/_matrix/client/v3/notifications");
            let _entered = span.enter();
            span.record("status", 500_u16);
            tracing::warn!(target: "matrix_sdk::http_client", "Error Api received, will retry in 500ms");
            tracing::error!(
                target: "matrix_sdk::http_client",
                "Error while sending request: Api(Server(ClientApi(Error {{ status_code: 500, body: NotJson {{ bytes: b\"<html>\" }} }})))"
            );
        });
        assert_eq!(
            written,
            [(
                Level::WARN,
                "requête en erreur\u{a0}: GET /_matrix/client/v3/notifications\u{a0}: 500, réponse qui n'est pas du Matrix, 2 essais"
                    .to_owned()
            )]
        );
    }

    #[test]
    fn un_refus_du_serveur_en_info() {
        let written = lines(|| {
            let span = request("https://serveur.exemple/_matrix/client/v3/rooms/%21abc%3Aexemple/event/%24xyz");
            let _entered = span.enter();
            span.record("status", 404_u16);
            tracing::error!(
                target: "matrix_sdk::http_client",
                "Error while sending request: Api(Server(ClientApi(Error {{ status_code: 404, body: Standard {{ kind: NotFound, message: \"Event not found.\" }} }})))"
            );
        });
        assert_eq!(
            written,
            [(
                Level::INFO,
                "requête refusée\u{a0}: GET /_matrix/client/v3/rooms/{salon}/event/{événement}\u{a0}: 404 NotFound «\u{a0}Event not found.\u{a0}», 1 essai"
                    .to_owned()
            )]
        );
    }

    #[test]
    fn un_etat_de_salon_absent_ne_laisse_rien() {
        let state =
            "https://serveur.exemple/_matrix/client/v3/rooms/%21abc%3Aexemple/state/im.vector.room.access_rules/";
        let written = lines(|| {
            let span = request(state);
            let _entered = span.enter();
            span.record("status", 404_u16);
            tracing::error!(
                target: "matrix_sdk::http_client",
                "Error while sending request: Api(Server(ClientApi(Error {{ status_code: 404, body: Standard {{ kind: NotFound, message: \"Event not found.\" }} }})))"
            );
        });
        assert!(written.is_empty(), "{written:?}");

        // Le même chemin, refusé pour une autre raison, s'écrit toujours.
        let written = lines(|| {
            let span = request(state);
            let _entered = span.enter();
            span.record("status", 403_u16);
            tracing::error!(
                target: "matrix_sdk::http_client",
                "Error while sending request: Api(Server(ClientApi(Error {{ status_code: 403, body: Standard {{ kind: Forbidden, message: \"Refus.\" }} }})))"
            );
        });
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(written[0].0, Level::INFO);
    }

    #[test]
    fn une_requete_reussie_ne_laisse_rien() {
        let written = lines(|| {
            let span = request("https://serveur.exemple/_matrix/client/versions");
            let _entered = span.enter();
            span.record("status", 200_u16);
            tracing::debug!(target: "matrix_sdk::http_client", "Got response");
        });
        assert!(written.is_empty(), "{written:?}");
    }
}
