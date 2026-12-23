//! La version terminal lit les notifications comme l'app : un événement
//! illisible ne déclenche rien. Par la copie `src-tauri/ruma-common`, prise par
//! le `[patch]` de `tui/Cargo.toml`. La synchronisation elle-même est essayée
//! du côté de l'app (`src-tauri/src/matrix/unreadable_events_tests.rs`), avec
//! le même moteur.

use matrix_sdk::ruma::{
    OwnedRoomId, OwnedUserId,
    events::AnySyncTimelineEvent,
    push::{PushConditionRoomCtx, Ruleset},
    serde::Raw,
};

/// Si un message ordinaire, avec ce champ `x` en plus, déclenche une règle dans
/// une conversation à deux.
async fn declenche(x: &str) -> bool {
    let moi: OwnedUserId = "@moi:localhost".try_into().unwrap();
    let salon: OwnedRoomId = "!salon:localhost".try_into().unwrap();
    let regles = Ruleset::server_default(&moi);
    let contexte = PushConditionRoomCtx::new(salon, 2_u32.into(), moi, "moi".to_owned());
    let evenement: Raw<AnySyncTimelineEvent> = serde_json::from_str(&format!(
        r#"{{"type":"m.room.message","sender":"@autre:localhost","event_id":"$un","origin_server_ts":1,
            "content":{{"msgtype":"m.text","body":"bonjour","x":{x}}}}}"#
    ))
    .unwrap();
    regles.get_match(&evenement, &contexte).await.is_some()
}

#[test]
fn copie_de_ruma_common_prise() {
    let verrou = include_str!("../../Cargo.lock").replace("\r\n", "\n");
    let trouves: Vec<&str> =
        verrou.split("[[package]]\n").filter(|paquet| paquet.starts_with("name = \"ruma-common\"\n")).collect();
    assert_eq!(trouves.len(), 1, "une seule version de ruma-common attendue : {trouves:?}");
    // Prise par git dans ce dépôt ; laissée de côté, sa source serait crates.io.
    // `outils/copies-ruma.sh` vérifie que ce commit porte bien le dossier d'ici.
    assert!(
        trouves[0].contains("\nsource = \"git+https://github.com/SocialGouv-OpenSource/alpaga?rev="),
        "copie laissée de côté (src-tauri/ruma-common/COPIE.md) : {}",
        trouves[0]
    );
}

#[tokio::test]
async fn un_evenement_illisible_ne_declenche_rien() {
    assert!(declenche("1").await, "un message ordinaire");
    assert!(!declenche("1e999").await, "un nombre");
    assert!(!declenche(&format!("{}1{}", "[".repeat(200), "]".repeat(200))).await, "une liste");
}
