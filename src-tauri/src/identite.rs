//! L'identifiant de cette compilation d'Alpaga : le nom de son entrée dans le
//! trousseau et le lien qui la rouvre (#1179).
//!
//! L'app publiée a toujours celui de `tauri.conf.json`. Une version d'essai
//! (`tauri.essai.conf.json`) a le sien, pour vivre à côté d'elle sans rien
//! partager. Il vient de la configuration donnée au build (`build.rs`), la même
//! que lit Tauri pour les dossiers de l'app : on ne peut pas changer l'un et
//! oublier l'autre, et ouvrir ainsi la session de l'app publiée.

/// Celui de l'app publiée. Le changer déconnecterait tout le monde.
const PUBLISHED: &str = "fr.gouv.social.alpaga";

pub const IDENTIFIER: &str = match option_env!("ALPAGA_IDENTIFIANT") {
    Some(identifier) => identifier,
    // La TUI compile le moteur sans le `build.rs` de l'app.
    None => PUBLISHED,
};

/// Une version d'essai : son icône de la barre des menus porte un mot. Elle ne
/// lit jamais les mises à jour de l'app publiée (`updates.rs`).
#[cfg_attr(any(not(target_os = "macos"), sans_tauri), allow(dead_code))]
pub const TRIAL: bool = IDENTIFIER.len() != PUBLISHED.len();

/// Le texte à côté de l'icône de la barre des menus du Mac : le nombre de
/// messages pour vous, après « Essai » dans une version d'essai.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn menu_bar_title(trial: bool, count: Option<String>) -> Option<String> {
    match (trial, count) {
        (false, count) => count,
        (true, None) => Some("Essai".to_owned()),
        (true, Some(count)) => Some(format!("Essai {count}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sans configuration d'essai, rien ne change pour l'app publiée.
    #[test]
    fn app_publiee_inchangee() {
        let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], PUBLISHED);
        assert_eq!(IDENTIFIER, "fr.gouv.social.alpaga");
        const { assert!(!TRIAL) };
        assert_eq!(crate::matrix::URL_SCHEME, "fr.gouv.social.alpaga");
        assert_eq!(menu_bar_title(TRIAL, None), None);
        assert_eq!(menu_bar_title(TRIAL, Some("3".into())).as_deref(), Some("3"));
    }

    /// La version d'essai ne prend rien à l'app publiée : ni son identifiant,
    /// ni son nom, ni son lien, ni son icône.
    #[test]
    fn version_d_essai_separee() {
        let published: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let trial: serde_json::Value = serde_json::from_str(include_str!("../tauri.essai.conf.json")).unwrap();
        let identifier = trial["identifier"].as_str().unwrap();
        // `TRIAL` compare les longueurs.
        assert_ne!(identifier.len(), PUBLISHED.len());
        assert_ne!(trial["productName"], published["productName"]);
        assert_ne!(trial["bundle"]["icon"], published["bundle"]["icon"]);
        assert_eq!(trial["plugins"]["deep-link"]["desktop"]["schemes"], serde_json::json!([identifier]));
        assert_eq!(menu_bar_title(true, None).as_deref(), Some("Essai"));
        assert_eq!(menu_bar_title(true, Some("3".into())).as_deref(), Some("Essai 3"));
    }
}
