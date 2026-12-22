//! Ni micro, ni caméra, ni partage d'écran pour une page de la fenêtre (#875).
//!
//! Sans gestionnaire, la WebView du Mac accordait le micro et la caméra à toute
//! page qui les demandait (`getUserMedia`), sans rien montrer. Alpaga ne s'en
//! sert pas : la demande est refusée sur toutes les plateformes, et la page
//! reçoit une erreur `NotAllowedError`.
//!
//! Le jour où les appels en auront besoin, la décision les ouvrira à eux seuls,
//! explicitement : une demande venue d'ailleurs restera refusée.

use tauri::webview::{PermissionKind, PermissionResponse};

/// Ce que reçoit une demande d'accès de la page. Les autres permissions
/// gardent le comportement de la WebView.
pub fn decide(kind: PermissionKind) -> PermissionResponse {
    match kind {
        PermissionKind::Microphone | PermissionKind::Camera | PermissionKind::DisplayCapture => {
            PermissionResponse::Deny
        }
        _ => PermissionResponse::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn micro_camera_et_ecran_sont_refuses() {
        for kind in [PermissionKind::Microphone, PermissionKind::Camera, PermissionKind::DisplayCapture] {
            assert_eq!(decide(kind), PermissionResponse::Deny, "{kind}");
        }
    }

    #[test]
    fn les_autres_demandes_restent_a_la_webview() {
        for kind in [PermissionKind::Geolocation, PermissionKind::Notifications, PermissionKind::Other] {
            assert_eq!(decide(kind), PermissionResponse::Default, "{kind}");
        }
    }
}
