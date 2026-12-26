//! Version d'essai des onglets sous Windows (branche jetable, jamais fusionnée).
//!
//! Elle se construit avec la feature `essai-onglets` et la configuration
//! `tauri.essai-onglets.conf.json`, qui lui donnent un nom et un identifiant à
//! elle. En découlent ses dossiers, ses journaux et ses entrées du trousseau
//! (`identite.rs`) : elle ne touche pas à l'Alpaga installé. Elle ne se met pas à
//! jour, ne déclare aucun lien, ne s'ouvre pas seule et n'a pas de connexion à Tchap.

const IDENTIFIER: &str = "fr.gouv.social.alpaga.essai-onglets";
const NAME: &str = "Essai Onglets PARC";

/// La feature et la configuration vont ensemble. L'une sans l'autre, la version
/// d'essai lirait les données de l'app installée : on s'arrête avant.
pub fn check(identifier: &str) -> Result<(), String> {
    let feature = cfg!(feature = "essai-onglets");
    // `identite.rs` donne son nom au trousseau : il doit lire la même configuration.
    let kept = crate::identite::IDENTIFIER == identifier;
    if (identifier == IDENTIFIER) == feature && kept {
        return Ok(());
    }
    Err(format!(
        "version d'essai mal construite\u{a0}: identifiant {identifier}, feature essai-onglets {feature}, trousseau {kept}"
    ))
}

/// Le mode automatique (`coque::automatique`) : l'app joue seule son parcours.
const AUTOMATIC: &str = "ESSAI_ONGLETS_AUTO";

/// Joue-t-elle ce parcours ? Il part alors toujours du même point, quoi que la
/// personne ait réglé, et n'y touche pas : ni ses cases, ni ses épingles, ni ses
/// produits ne sont lus ou écrits.
pub fn automatic() -> bool {
    cfg!(feature = "essai-onglets") && std::env::var_os(AUTOMATIC).is_some()
}

/// Le nom montré : dans la version d'essai, le sien à la place d'Alpaga.
pub fn label(text: &str) -> String {
    if cfg!(feature = "essai-onglets") { text.replace("Alpaga", NAME) } else { text.to_owned() }
}

/// Retient les erreurs de l'interface, que `coque::automatique` porte au journal.
#[cfg(feature = "essai-onglets")]
pub const ERRORS: &str = r#"(function () {
  if (window.__essaiErreurs) return;
  window.__essaiErreurs = [];
  function garder(texte) {
    if (window.__essaiErreurs.length < 50) window.__essaiErreurs.push(String(texte).slice(0, 300));
  }
  window.addEventListener("error", function (e) {
    garder("erreur : " + e.message + " (" + (e.filename || "").split("/").pop() + ":" + e.lineno + ")");
  });
  window.addEventListener("unhandledrejection", function (e) { garder("promesse refusée : " + e.reason); });
})();"#;

#[cfg(test)]
mod tests {
    #[test]
    fn la_feature_et_l_identifiant_vont_ensemble() {
        let feature = cfg!(feature = "essai-onglets");
        let trial = crate::identite::IDENTIFIER == super::IDENTIFIER;
        assert_eq!(super::check(super::IDENTIFIER).is_ok(), feature && trial);
        assert_eq!(super::check("fr.gouv.social.alpaga").is_ok(), !feature && !trial);
        assert_eq!(super::label("Quitter Alpaga") == "Quitter Alpaga", !feature);
    }
}
