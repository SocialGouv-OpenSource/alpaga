//! La version terminal compte les participants d'un appel comme l'app : une
//! durée hors limites compte comme terminée. Par la copie
//! `src-tauri/ruma-events`, prise par le `[patch]` de `tui/Cargo.toml`. La
//! synchronisation elle-même est essayée du côté de l'app
//! (`src-tauri/src/matrix/expired_calls_tests.rs`), avec le même moteur.

use matrix_sdk::ruma::events::call::member::CallMemberEventContent;

/// Les participants encore dans l'appel, d'après un événement entré à `debut`.
fn presents(debut: u64, duree: u64) -> usize {
    let contenu = serde_json::json!({
        "application": "m.call", "call_id": "", "scope": "m.room", "device_id": "POSTE",
        "created_ts": debut, "expires": duree,
        "focus_active": { "type": "livekit", "focus_selection": "oldest_membership" }, "foci_preferred": [],
    });
    serde_json::from_value::<CallMemberEventContent>(contenu).unwrap().active_memberships(None).len()
}

#[test]
fn copie_de_ruma_events_prise() {
    let verrou = include_str!("../../Cargo.lock").replace("\r\n", "\n");
    let trouves: Vec<&str> =
        verrou.split("[[package]]\n").filter(|paquet| paquet.starts_with("name = \"ruma-events\"\n")).collect();
    assert_eq!(trouves.len(), 1, "une seule version de ruma-events attendue : {trouves:?}");
    // Prise par git dans ce dépôt ; laissée de côté, sa source serait crates.io.
    // `outils/copies-ruma.sh` vérifie que ce commit porte bien le dossier d'ici.
    assert!(
        trouves[0].contains("\nsource = \"git+https://github.com/SocialGouv-OpenSource/alpaga?rev="),
        "copie laissée de côté (src-tauri/ruma-events/COPIE.md) : {}",
        trouves[0]
    );
}

#[test]
fn duree_hors_limites_terminee() {
    let maintenant = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    assert_eq!(presents(maintenant, 3_600_000), 1, "entré à l'instant, pour une heure");
    assert_eq!(presents(maintenant - 7_200_000, 3_600_000), 0, "parti sans raccrocher");
    assert_eq!(presents(maintenant, (1 << 53) - 1), 0, "durée hors limites");
}
