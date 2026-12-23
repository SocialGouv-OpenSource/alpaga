//! Les onglets épinglés : ils reviennent au lancement suivant, vides.
//!
//! Gardés dans le dossier de configuration de l'app (`onglets.json`), comme le
//! réglage. Le fichier ne porte que la clé des intégrations épinglées : aucun
//! identifiant de salon ni de compte, et rien de ce que l'onglet montrait.

use std::{path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const FILE: &str = "onglets.json";

/// Les clés des intégrations épinglées, dans l'ordre où elles l'ont été.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    #[serde(default)]
    epingles: Vec<String>,
}

impl Pins {
    /// Un fichier absent, illisible ou d'une autre forme : rien n'est épinglé.
    pub fn read(bytes: &[u8]) -> Self {
        let mut pins: Self = serde_json::from_slice(bytes).unwrap_or_default();
        // Une clé n'est qu'un mot : tout le reste est écarté.
        pins.epingles.retain(|key| {
            !key.is_empty()
                && key.len() <= 32
                && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        });
        pins.epingles.dedup();
        pins
    }

    pub fn write(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_else(|_| b"{}".to_vec())
    }

    pub fn keys(&self) -> &[String] {
        &self.epingles
    }

    pub fn contains(&self, key: &str) -> bool {
        self.epingles.iter().any(|pinned| pinned == key)
    }

    pub fn set(&mut self, key: &str, pinned: bool) {
        self.epingles.retain(|known| known != key);
        if pinned {
            self.epingles.push(key.to_owned());
        }
    }
}

static LOADED: Mutex<Option<Pins>> = Mutex::new(None);

fn path(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_config_dir().ok().filter(|_| !crate::essai::automatic());
    dir.map(|dir| dir.join(FILE))
}

pub fn current(app: &AppHandle) -> Pins {
    LOADED
        .lock()
        .unwrap()
        .get_or_insert_with(|| {
            path(app).and_then(|path| std::fs::read(path).ok()).map(|bytes| Pins::read(&bytes)).unwrap_or_default()
        })
        .clone()
}

/// Épingle ou désépingle une intégration, et le garde pour les lancements suivants.
pub fn set(app: &AppHandle, key: &str, pinned: bool) {
    let mut pins = current(app);
    if pins.contains(key) == pinned {
        return;
    }
    pins.set(key, pinned);
    let saved = path(app).is_some_and(|path| {
        path.parent().is_none_or(|dir| std::fs::create_dir_all(dir).is_ok())
            && std::fs::write(&path, pins.write()).is_ok()
    });
    if !saved {
        tracing::warn!("coque : épingle non gardée pour le prochain lancement");
    }
    *LOADED.lock().unwrap() = Some(pins);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rien n'est épinglé sans fichier, ou avec un fichier d'une autre forme.
    #[test]
    fn rien_n_est_epingle_par_defaut() {
        for bytes in [
            &b""[..],
            b"{}",
            b"pas du json",
            b"[\"studio\"]",
            b"{\"epingles\":\"studio\"}",
            b"{\"epingles\":[\"studio\"],\"salon\":\"x\"}",
        ] {
            assert!(Pins::read(bytes).keys().is_empty(), "{}", String::from_utf8_lossy(bytes));
        }
    }

    /// L'épingle est gardée et relue telle quelle, dans l'ordre.
    #[test]
    fn l_epingle_est_gardee_et_relue() {
        let mut pins = Pins::default();
        pins.set("studio", true);
        pins.set("notes", true);
        pins.set("studio", true);
        assert_eq!(pins.keys(), ["notes", "studio"]);
        let saved = pins.write();
        assert_eq!(saved, br#"{"epingles":["notes","studio"]}"#);
        assert_eq!(Pins::read(&saved), pins);
        pins.set("notes", false);
        assert!(!pins.contains("notes") && pins.contains("studio"));
        assert_eq!(Pins::read(&pins.write()).keys(), ["studio"]);
    }

    /// Le fichier ne porte que des clés d'intégration : ce qui ressemble à un
    /// identifiant de salon ou de compte n'y entre pas, même écrit à la main.
    #[test]
    fn le_fichier_ne_porte_que_des_cles() {
        let pins = Pins::read(br#"{"epingles":["studio","!salon:exemple.fr","@camille:exemple.fr","studio",""]}"#);
        assert_eq!(pins.keys(), ["studio"]);
        let written = String::from_utf8(pins.write()).unwrap();
        assert_eq!(written, r#"{"epingles":["studio"]}"#);
    }
}
