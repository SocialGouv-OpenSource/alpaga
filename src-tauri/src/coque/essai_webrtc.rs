//! Essai (branche jetable, #1442) : dans une vraie app Windows, la page d'un onglet sans réseau
//! n'a pas WebRTC, ni ses cadres.
//!
//! `ESSAI_WEBRTC=avec` ouvre l'onglet comme dans l'app ; `ESSAI_WEBRTC=temoin` fait la même chose
//! sans poser `webrtc.js`, et rien d'autre ne change. L'app écrit ce qu'elle a vu dans le fichier
//! `ESSAI_WEBRTC_SORTIE`, une ligne par endroit et par nom, puis se ferme : code 0 si le seuil est
//! tenu, 1 sinon, 3 si elle n'a rien pu mesurer.
//!
//! Le seuil, fixé avant : avec le script, aucun nom présent, nulle part ; sans lui, au moins un nom
//! présent dans chaque endroit. Un endroit illisible, ou qui manque, est un échec des deux côtés.

use std::collections::BTreeMap;

#[cfg(windows)]
pub use app::start;

/// Les endroits lus par `regarder.js`, tous à chaque lancement.
const PLACES: usize = 15;

type Line = (String, String, String);

pub fn witness() -> bool {
    std::env::var("ESSAI_WEBRTC").is_ok_and(|value| value == "temoin")
}

/// Ce qui manque au seuil. Vide : il est tenu.
fn faults(lines: &[Line], witness: bool) -> Vec<String> {
    let mut places: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (place, _, seen) in lines {
        places.entry(place).or_default().push(seen);
    }
    let mut faults = Vec::new();
    if places.len() != PLACES {
        faults.push(format!("{} endroits lus au lieu de {PLACES}", places.len()));
    }
    for (place, seen) in places {
        if seen.len() != 2 || seen.iter().any(|one| !["présent", "absent"].contains(one)) {
            faults.push(format!("{place} : non mesuré ({})", seen.join(", ")));
        } else if witness && !seen.contains(&"présent") {
            faults.push(format!("{place} : WebRTC absent du témoin, l'essai ne prouve rien"));
        } else if !witness && seen.contains(&"présent") {
            faults.push(format!("{place} : WebRTC présent malgré le script"));
        }
    }
    faults
}

#[cfg(windows)]
mod app {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    use tauri::AppHandle;

    use super::{Line, faults, witness};
    use crate::coque::{SHELL, open_alone, switch, vue};

    const KEY: &str = "parc";
    const LOOK: &str = include_str!("regarder.js");

    pub fn start(app: &AppHandle) {
        let Some(file) = std::env::var_os("ESSAI_WEBRTC_SORTIE") else { return };
        let app = app.clone();
        std::thread::spawn(move || {
            let mut told = vec![
                format!("WebView2 {}", wry::webview_version().unwrap_or_else(|_| "inconnue".into())),
                format!("script webrtc.js : {}", if witness() { "non posé (témoin)" } else { "posé" }),
            ];
            let code = match look(&app) {
                Err(why) => {
                    told.push(format!("RIEN DE MESURÉ : {why}"));
                    3
                }
                Ok((lines, documents)) => {
                    told.extend(documents.iter().map(|one| format!("document | {one}")));
                    told.extend(lines.iter().map(|(place, name, seen)| format!("vu | {place} | {name} | {seen}")));
                    let faults = faults(&lines, witness());
                    told.extend(faults.iter().map(|one| format!("ÉCHEC | {one}")));
                    told.push(format!("bilan | {} mesures, {} échecs", lines.len(), faults.len()));
                    i32::from(!faults.is_empty())
                }
            };
            let written = std::fs::write(&file, told.join("\n") + "\n");
            let code = if written.is_ok() { code } else { 3 };
            app.exit(code);
            std::thread::sleep(Duration::from_secs(10));
            std::process::exit(code);
        });
    }

    /// Un script dans la page de l'onglet, et sa valeur en JSON.
    fn tab(app: &AppHandle, script: &'static str) -> String {
        let (send, receive) = mpsc::channel();
        let _ = app.run_on_main_thread(move || vue::ask(KEY, script, move |value| drop(send.send(value))));
        receive.recv_timeout(Duration::from_secs(5)).unwrap_or_default()
    }

    fn until(seconds: u64, mut done: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        false
    }

    fn look(app: &AppHandle) -> Result<(Vec<Line>, Vec<String>), String> {
        // La page du chat d'abord : elle s'ouvre sans session, sur l'écran de connexion.
        std::thread::sleep(Duration::from_secs(10));
        let (send, receive) = mpsc::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || drop(send.send(switch(&handle, KEY, true))))
            .map_err(|error| error.to_string())?;
        receive.recv_timeout(Duration::from_secs(10)).map_err(|_| "l'onglet ne s'allume pas")??;
        open_alone(app, KEY, false);
        if !until(40, || SHELL.has_page(KEY)) {
            return Err("l'onglet ne s'ouvre pas".into());
        }
        // Les produits sont dessinés : la page est chargée, et son script a tourné.
        const READY: &str = "document.readyState === 'complete' && location.origin === 'https://alpaga-parc.localhost' \
             && document.querySelectorAll('.tuile').length > 5";
        if !until(30, || tab(app, READY) == "true") {
            return Err(format!(
                "la page ne se charge pas ({})",
                tab(app, "location.href + ' ' + document.readyState")
            ));
        }
        let put = tab(app, LOOK);
        if put != "\"posé\"" {
            return Err(format!("cadres non posés : {put}"));
        }
        std::thread::sleep(Duration::from_secs(1));
        let seen: serde_json::Value = serde_json::from_str(&tab(app, LOOK)).map_err(|error| error.to_string())?;
        let read = |what: &str| seen[what].clone();
        Ok((
            serde_json::from_value(read("lignes")).map_err(|error| error.to_string())?,
            serde_json::from_value(read("documents")).map_err(|error| error.to_string())?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(seen: [&str; 2]) -> Vec<Line> {
        let names = ["RTCPeerConnection", "webkitRTCPeerConnection"];
        (0..PLACES)
            .flat_map(|place| {
                names.into_iter().zip(seen).map(move |(name, seen)| (format!("{place}"), name.into(), seen.into()))
            })
            .collect()
    }

    #[test]
    fn le_seuil_se_tient_des_deux_cotes() {
        let (none, one, both) =
            (lines(["absent", "absent"]), lines(["présent", "absent"]), lines(["présent", "présent"]));
        assert_eq!((faults(&none, false).len(), faults(&none, true).len()), (0, PLACES));
        assert_eq!((faults(&one, false).len(), faults(&one, true).len()), (PLACES, 0));
        assert_eq!((faults(&both, false).len(), faults(&both, true).len()), (PLACES, 0));
        // Rien, un endroit de moins, un nom de moins, un endroit illisible.
        for witness in [false, true] {
            let good = if witness { &both } else { &none };
            assert_eq!(faults(&[], witness).len(), 1);
            assert_eq!(faults(&good[2..], witness).len(), 1);
            assert_eq!(faults(&good[1..], witness).len(), 1);
            let mut lost = good.clone();
            lost[0].2 = "hors d'atteinte".into();
            assert_eq!(faults(&lost, witness).len(), 1);
            // Un seul endroit de travers suffit.
            let mut wrong = good.clone();
            for line in &mut wrong[..2] {
                line.2 = if witness { "absent" } else { "présent" }.into();
            }
            assert_eq!(faults(&wrong, witness).len(), 1);
        }
    }
}
