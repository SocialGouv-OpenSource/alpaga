//! Essai de démarrage (#816, #817) : la barrière automatique d'une version,
//! avant sa publication.
//!
//! Lancée avec la variable d'environnement `ALPAGA_ESSAI_DEMARRAGE=<fichier>`,
//! l'app s'ouvre comme d'habitude, fenêtre comprise, mais ne relit aucune
//! session : ni trousseau, ni réseau. La page passe en mode démo, attend que
//! la liste des canaux et la conversation soient affichées, puis le dit au
//! moteur (`startup_probe_done`). Le moteur écrit alors une ligne JSON dans le
//! fichier et sort avec le code 0 :
//!
//! ```text
//! {"pret":true,"version":"0.4.13","fenetre":true,"canaux":12,"messages":2,"ms":1840}
//! ```
//!
//! Sans nouvelle de la page au bout de `WAIT`, ou si la fenêtre n'est pas à
//! l'écran, il écrit `{"pret":false,…}` et sort avec le code 1. Pendant
//! l'essai, l'app n'écrit rien dans ses dossiers (pas de journal en fichier),
//! ne redéclare pas le lien de connexion et ne charge pas le greffon
//! d'instance unique. Un binaire qui ne se lance pas ne laisse pas de
//! fichier, et son code de sortie n'est pas 0.
//!
//! Ce que l'essai prouve : le binaire se lance, la WebView charge l'interface
//! embarquée, le JavaScript tourne, les commandes passent entre la page et le
//! moteur, la démo s'affiche. Il ne prouve pas la connexion à Tchap.

use std::{
    path::PathBuf,
    sync::OnceLock,
    time::{Duration, Instant},
};

use serde_json::json;

/// La variable d'environnement : le chemin du fichier où écrire le résultat.
pub const VARIABLE: &str = "ALPAGA_ESSAI_DEMARRAGE";
/// Attente de la page, avant de conclure à l'échec.
const WAIT: Duration = Duration::from_secs(60);

static STARTED: OnceLock<Instant> = OnceLock::new();
static MARKER: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Le fichier du résultat, si l'app est lancée pour l'essai. Au premier appel,
/// qui fixe aussi l'origine de la durée mesurée : à faire dès le lancement.
pub fn marker() -> Option<&'static PathBuf> {
    STARTED.get_or_init(Instant::now);
    MARKER.get_or_init(|| std::env::var_os(VARIABLE).filter(|path| !path.is_empty()).map(PathBuf::from)).as_ref()
}

/// La ligne écrite quand la page est prête.
fn ready_line(version: &str, channels: u32, messages: u32, elapsed: Duration) -> String {
    json!({
        "pret": true,
        "version": version,
        "fenetre": true,
        "canaux": channels,
        "messages": messages,
        "ms": u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
    })
    .to_string()
}

/// La ligne écrite quand la page n'a rien dit à temps.
fn failed_line(version: &str, reason: &str) -> String {
    json!({ "pret": false, "version": version, "raison": reason }).to_string()
}

/// Écrit le résultat, puis quitte : l'essai est fini.
fn finish(line: String, code: i32) -> ! {
    if let Some(path) = marker()
        && let Err(e) = std::fs::write(path, format!("{line}\n"))
    {
        eprintln!("essai de démarrage\u{a0}: résultat non écrit dans {}\u{a0}: {e}", path.display());
        std::process::exit(2);
    }
    println!("essai de démarrage\u{a0}: {line}");
    std::process::exit(code)
}

/// Au lancement de l'essai : si la page ne dit rien, l'app se ferme d'elle-même
/// sur un échec, au lieu de rester ouverte sur la machine de la CI.
pub fn watch(version: String) {
    std::thread::spawn(move || {
        std::thread::sleep(WAIT);
        finish(failed_line(&version, &format!("la page n'a rien dit en {} s", WAIT.as_secs())), 1);
    });
}

/// La page est prête : la démo affiche `channels` canaux et `messages`
/// messages ; `window` : la fenêtre est à l'écran. Sans effet hors de l'essai.
pub fn done(version: &str, channels: u32, messages: u32, window: bool) {
    if marker().is_none() {
        return;
    }
    if !window {
        finish(failed_line(version, "la page est prête, mais la fenêtre n'est pas à l'écran"), 1);
    }
    if channels == 0 || messages == 0 {
        finish(failed_line(version, "la démo s'est ouverte sans canal ou sans message"), 1);
    }
    let elapsed = STARTED.get().map_or(Duration::ZERO, Instant::elapsed);
    finish(ready_line(version, channels, messages, elapsed), 0);
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn le_resultat_est_une_ligne_json() {
        let ready: Value =
            serde_json::from_str(&ready_line("0.4.13", 12, 2, Duration::from_millis(1840))).expect("JSON");
        assert_eq!(
            ready,
            json!({ "pret": true, "version": "0.4.13", "fenetre": true, "canaux": 12, "messages": 2, "ms": 1840 })
        );
        let failed: Value = serde_json::from_str(&failed_line("0.4.13", "la page n'a rien dit en 60 s")).expect("JSON");
        assert_eq!(failed, json!({ "pret": false, "version": "0.4.13", "raison": "la page n'a rien dit en 60 s" }));
        assert!(!ready_line("0.4.13", 1, 1, Duration::ZERO).contains('\n'));
    }

    #[test]
    fn hors_de_l_essai_rien_ne_se_passe() {
        // Les essais tournent sans la variable : `done` rend la main, sans écrire ni quitter.
        assert!(std::env::var_os(VARIABLE).is_none(), "variable de l'essai présente dans les essais");
        assert!(marker().is_none());
        done("0.4.13", 12, 2, true);
    }
}
