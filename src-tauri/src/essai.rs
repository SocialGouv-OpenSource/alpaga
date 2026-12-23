//! Version d'essai des onglets sous Windows (branche jetable, jamais fusionnée).
//!
//! Elle se construit avec la feature `essai-onglets` et la configuration
//! `tauri.essai-onglets.conf.json`, qui lui donnent un nom et un identifiant à
//! elle. En découlent ses dossiers, ses journaux et ses entrées du trousseau :
//! elle ne touche pas à l'Alpaga installé. Elle ne se met pas à jour, ne
//! déclare aucun lien, ne s'ouvre pas seule et n'a pas de connexion à Tchap.

const IDENTIFIER: &str = "fr.gouv.social.alpaga.essai-onglets";
const NAME: &str = "Essai Onglets PARC";

/// La feature et la configuration vont ensemble. L'une sans l'autre, la version
/// d'essai lirait les données de l'app installée : on s'arrête avant.
pub fn check(identifier: &str) -> Result<(), String> {
    let feature = cfg!(feature = "essai-onglets");
    if (identifier == IDENTIFIER) == feature {
        return Ok(());
    }
    Err(format!("version d'essai mal construite\u{a0}: identifiant {identifier}, feature essai-onglets {feature}"))
}

/// Le mode automatique (`coque::automatique`) : l'app joue seule son parcours.
pub const AUTOMATIC: &str = "ESSAI_ONGLETS_AUTO";

/// Le parcours automatique demande la page avec son bouton du micro, sans la voix
/// derrière : de quoi voir ce que devient une écoute que la coque coupe.
pub static SPEAKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Le parcours sur Mac : l'onglet s'ouvre avec le `micro.js` d'une page qui n'a déclaré ni
/// micro, ni caméra, ni écoute.
#[cfg(any(target_os = "macos", test))]
pub static UNDECLARED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Le témoin du parcours sur Mac : l'onglet s'ouvre sans `micro.js`, pour voir ce que
/// devient alors une demande de micro.
#[cfg(target_os = "macos")]
pub static BARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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

/// Deux fichiers de plus dans l'onglet, pour `coque::automatique` : une seconde page,
/// servie sous un nom que `index.html` n'a pas, et le script d'un worker.
pub const PAGE: &str = "Index.html";
pub const WORKER: &str = "ouvrier.js";

pub fn extra() -> Vec<crate::coque::regles::Generated> {
    use crate::coque::regles::Generated;
    if !cfg!(feature = "essai-onglets") {
        return Vec::new();
    }
    let page = "<!doctype html><title>Autre page</title><p>Autre page</p><script>window.__ecrit = true;</script>";
    let worker = "addEventListener('securitypolicyviolation', (e) => postMessage(e.effectiveDirective)); \
                  postMessage('pret'); fetch('https://ailleurs.invalid/').catch(() => {}); \
                  fetch('data:text/plain,x').then(() => postMessage('passe'), () => postMessage('refuse'));";
    vec![Generated { path: PAGE, body: page.into() }, Generated { path: WORKER, body: worker.into() }]
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_feature_et_l_identifiant_vont_ensemble() {
        let feature = cfg!(feature = "essai-onglets");
        assert_eq!(super::check(super::IDENTIFIER).is_ok(), feature);
        assert_eq!(super::check("fr.gouv.social.alpaga").is_ok(), !feature);
        assert_eq!(super::label("Quitter Alpaga") == "Quitter Alpaga", !feature);
    }
}
