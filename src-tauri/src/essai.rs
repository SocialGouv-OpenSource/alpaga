//! La version d'essai des appels : une app à part, qui ne se distribue pas.
//!
//! Elle se construit avec la feature `essai-appel` et la configuration
//! `tauri.essai-appel.conf.json`, qui lui donnent son propre identifiant d'app.
//! De cet identifiant découlent son dossier de données, ses journaux, son
//! élément du trousseau (`storage.rs`) et son lien de retour de connexion
//! (`matrix::URL_SCHEME`) : elle ne touche ni à l'app installée, ni à sa
//! session. Elle ne se met pas à jour (`updates.rs`).

/// L'identifiant de la version d'essai, écrit aussi dans `storage.rs`, dans
/// `matrix.rs` et dans `tauri.essai-appel.conf.json`.
pub const IDENTIFIER: &str = "fr.gouv.social.alpaga.essai-appel";

/// La feature et la configuration vont ensemble. L'une sans l'autre, la version
/// d'essai lirait la session de l'app, ou l'app celle de l'essai : on s'arrête
/// avant d'ouvrir le trousseau.
pub fn check(identifier: &str) -> Result<(), String> {
    let feature = cfg!(feature = "essai-appel");
    if (identifier == IDENTIFIER) == feature {
        return Ok(());
    }
    Err(format!(
        "version d'essai des appels mal construite\u{a0}: identifiant «\u{a0}{identifier}\u{a0}», feature essai-appel {}. \
         Construire avec outils/essai-appel.sh.",
        if feature { "active" } else { "absente" }
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_feature_et_l_identifiant_vont_ensemble() {
        let feature = cfg!(feature = "essai-appel");
        assert_eq!(super::check(super::IDENTIFIER).is_ok(), feature);
        assert_eq!(super::check("fr.gouv.social.alpaga").is_ok(), !feature);
    }
}
