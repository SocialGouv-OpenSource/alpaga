//! La page d'appel d'Alpaga (#1161), livrée avec l'app : ses fichiers, et ce qu'elle
//! dit à l'app. Avec `matrix/appel/page.rs`, c'est tout ce qui la nomme dans le moteur.

use serde_json::{Value, json};

use super::Fact;
use crate::coque::{declaration::Page, regles::Generated};

/// Son dossier, dans les ressources de l'app.
pub const FOLDER: &str = "page-appel";

/// La page demande sa configuration à côté d'elle : le moteur l'écrit.
pub const GENERATED: &[&str] = &[CONFIG];
const CONFIG: &str = "config.json";

/// Ni WebAssembly, ni style écrit dans la page, ni donnée fabriquée sur place.
pub const PAGE: Page = Page { wasm: false, inline_styles: false, local_data: false };

/// `config.json` : le service de jetons que le serveur du compte annonce, et rien d'autre.
pub fn files(token_service: &str) -> Vec<Generated> {
    let config = json!({ "service": token_service });
    vec![Generated { path: CONFIG, body: config.to_string().into_bytes() }]
}

/// Une clé d'appel écartée, dite par le moteur à la page : le compte, l'appareil et un motif
/// fermé ([`crate::matrix::appel::appareils::Discarded::told`]).
pub const DISCARDED: &str = "fr.gouv.social.alpaga.cle_ecartee";

/// Raccrocher, demandé par l'app à la page.
pub const HANGUP: &str = "fr.gouv.social.alpaga.raccroche";

/// Ce que la page dit à l'app, et que le pilote du SDK ne connaît pas : ce que l'app en
/// apprend, et ce qu'elle répond. Rien pour une autre action.
pub fn app_action(action: &str, data: &Value) -> Option<(Option<Fact>, Value)> {
    let fact = match action.strip_prefix("fr.gouv.social.alpaga.")? {
        // La page joint la durée de chaque étape : des nombres, et rien d'autre, au journal.
        "entre" => {
            let ms = |step: &str| data[step].as_u64();
            if let (Some(room), Some(presence), Some(key)) = (ms("salle_ms"), ms("presence_ms"), ms("cle_ms")) {
                tracing::info!(
                    "appel : entré (salle vidéo {room} ms, puis présence {presence} ms, notre clé {key} ms)"
                );
            }
            Some(Fact::Joined)
        }
        // L'onglet reste : la page peut avoir quelque chose à dire.
        "quitte" => Some(Fact::Left),
        "micro" => data["ouvert"].as_bool().map(Fact::Microphone),
        _ => return None,
    };
    Some((fact, json!({})))
}
