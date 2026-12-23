//! Element Call, côté onglet : ses fichiers, ce que sa page fait d'elle-même, et
//! les demandes qu'elle adresse à l'app. Avec `matrix/appel/element_call.rs`, c'est
//! tout ce qui le nomme dans le moteur.
//!
//! Aucun de ses fichiers n'est dans Alpaga : sa licence (AGPL-3.0) attend un avis.
//! Sans son dossier, « Rejoindre » s'arrête avant toute demande au réseau.

use serde_json::{Value, json};

use super::Fact;
use crate::coque::{declaration::Page, regles::Generated};

/// Son dossier, dans les ressources de l'app.
pub const FOLDER: &str = "element-call";

/// La page demande sa configuration à côté d'elle : le moteur l'écrit.
pub const GENERATED: &[&str] = &[CONFIG];
const CONFIG: &str = "config.json";

/// Le chiffrement de l'appel est en WebAssembly ; la page écrit ses styles,
/// fabrique ses fils de travail et ses images.
pub const PAGE: Page = Page { wasm: true, inline_styles: true, local_data: true };

/// `config.json` : le service de jetons que le serveur du compte annonce. Ni
/// mesure d'audience, ni rapport d'erreur : rien d'autre n'y est.
pub fn files(token_service: &str) -> Vec<Generated> {
    let config = json!({ "livekit": { "livekit_service_url": token_service } });
    vec![Generated { path: CONFIG, body: config.to_string().into_bytes() }]
}

/// Raccrocher : dit par l'app à la page, ou par la page à l'app.
pub const HANGUP: &str = "im.vector.hangup";

/// Ce que la page demande à l'app, et que le pilote du SDK ne connaît pas : ce que
/// l'app en apprend, et ce qu'elle répond. Rien pour une autre action.
pub fn app_action(action: &str, data: &Value) -> Option<(Option<Fact>, Value)> {
    Some(match action {
        "io.element.join" => (Some(Fact::Joined), json!({})),
        HANGUP => (Some(Fact::Left), json!({})),
        "io.element.close" => (Some(Fact::Done), json!({})),
        // La page dit l'état de son micro à chaque changement.
        "io.element.device_mute" => (data["audio_enabled"].as_bool().map(Fact::Microphone), data.clone()),
        "set_always_on_screen" => (None, json!({ "success": true })),
        _ => return None,
    })
}
