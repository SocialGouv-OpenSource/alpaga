//! Le réglage « Autre serveur » de l'écran de connexion (#1179).
//!
//! Un agent ne doit jamais se voir proposer de taper ses identifiants sur un
//! serveur inconnu. Le choix n'existe donc que si le fichier
//! `autre-serveur.json` du dossier de configuration de l'app le demande :
//! `{"actif": true}`, avec, si l'on veut, l'adresse à proposer :
//! `{"actif": true, "adresse": "https://…"}`. Alpaga n'écrit jamais ce fichier.
//!
//! Sans lui, l'écran ne montre rien, et la commande de connexion refuse aussi.
//! Au téléphone, le choix n'existe pas.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const FILE: &str = "autre-serveur.json";

/// Ce qui se dit quand la commande arrive sans le réglage.
const OFF: &str = "La connexion à un autre serveur n'est pas permise sur ce poste.";

/// Ce que l'écran de connexion peut proposer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct OtherServer {
    #[serde(skip_serializing)]
    actif: bool,
    /// L'adresse proposée, à corriger au besoin.
    #[serde(default)]
    adresse: String,
}

/// Un fichier absent, illisible, d'une autre forme ou éteint : rien.
fn read(bytes: Option<&[u8]>) -> Option<OtherServer> {
    serde_json::from_slice::<OtherServer>(bytes?).ok().filter(|setting| setting.actif)
}

pub fn current(app: &AppHandle) -> Option<OtherServer> {
    if cfg!(mobile) {
        return None;
    }
    let path = app.path().app_config_dir().ok()?.join(FILE);
    read(std::fs::read(path).ok().as_deref())
}

/// Refuse sans le réglage.
pub fn require(setting: Option<OtherServer>) -> Result<(), String> {
    setting.map(|_| ()).ok_or_else(|| OFF.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sans le fichier, ou avec un fichier qui ne dit pas clairement oui : ni
    /// écran, ni commande.
    #[test]
    fn eteint_par_defaut() {
        let unclear: [&[u8]; 7] = [
            b"",
            b"{}",
            b"pas du json",
            b"true",
            br#"{"actif": false, "adresse": "https://matrix.exemple.test"}"#,
            br#"{"actif": "oui"}"#,
            br#"{"adresse": "https://matrix.exemple.test"}"#,
        ];
        for bytes in unclear.into_iter().map(Some).chain([None]) {
            let setting = read(bytes);
            assert_eq!(setting, None, "{:?}", bytes.map(String::from_utf8_lossy));
            assert_eq!(require(setting), Err(OFF.into()));
        }
    }

    #[test]
    fn allume_par_le_fichier() {
        let setting = read(Some(br#"{"actif": true}"#));
        assert_eq!(serde_json::to_string(&setting).unwrap(), r#"{"adresse":""}"#);
        assert_eq!(require(setting), Ok(()));
        let setting = read(Some(br#"{"actif": true, "adresse": "https://matrix.exemple.test"}"#));
        assert_eq!(serde_json::to_string(&setting).unwrap(), r#"{"adresse":"https://matrix.exemple.test"}"#);
    }
}
