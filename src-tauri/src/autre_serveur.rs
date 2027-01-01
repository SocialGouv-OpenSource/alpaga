//! Le réglage « Autre serveur » de l'écran de connexion (#1179).
//!
//! Un agent ne doit jamais se voir proposer de taper ses identifiants sur un
//! serveur inconnu. Le choix n'existe donc que si le fichier
//! `autre-serveur.json` du dossier de configuration de l'app le demande :
//! `{"actif": true}`, avec, si l'on veut, l'adresse à proposer :
//! `{"actif": true, "adresse": "https://…"}`. Alpaga n'écrit jamais ce fichier.
//!
//! Sans lui, l'écran ne montre rien, et les commandes de connexion refusent aussi.
//! Au téléphone, le choix n'existe pas.
//!
//! Une version d'essai (`identite::TRIAL`) est faite pour cela, et aucun agent
//! ne la reçoit : elle propose le choix sans fichier (#1704). S'il existe, il
//! donne toujours l'adresse à proposer, et `{"actif": false}` retire le choix.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::identite::TRIAL;

const FILE: &str = "autre-serveur.json";

/// Ce qui se dit quand la commande arrive sans le réglage.
const OFF: &str = "La connexion à un autre serveur n'est pas permise sur ce poste.";

/// Ce que l'écran de connexion peut proposer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct OtherServer {
    /// Absent : non dans l'app publiée, oui dans une version d'essai.
    #[serde(default, skip_serializing)]
    actif: Option<bool>,
    /// L'adresse proposée, à corriger au besoin.
    #[serde(default)]
    adresse: String,
}

/// Dans l'app publiée, un fichier absent, illisible, d'une autre forme ou
/// éteint : rien. Dans une version d'essai (`trial`), seul un fichier éteint.
fn read(trial: bool, bytes: Option<&[u8]>) -> Option<OtherServer> {
    let setting: OtherServer = bytes.and_then(|bytes| serde_json::from_slice(bytes).ok()).unwrap_or_default();
    setting.actif.unwrap_or(trial).then_some(setting)
}

pub fn current(app: &AppHandle) -> Option<OtherServer> {
    if cfg!(mobile) {
        return None;
    }
    let path = app.path().app_config_dir().ok()?.join(FILE);
    read(TRIAL, std::fs::read(path).ok().as_deref())
}

/// Refuse sans le réglage.
pub fn require(setting: Option<OtherServer>) -> Result<(), String> {
    setting.map(|_| ()).ok_or_else(|| OFF.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'app publiée, sans le fichier ou avec un fichier qui ne dit pas
    /// clairement oui : ni écran, ni commande.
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
            let setting = read(false, bytes);
            assert_eq!(setting, None, "{:?}", bytes.map(String::from_utf8_lossy));
            assert_eq!(require(setting), Err(OFF.into()));
        }
    }

    #[test]
    fn allume_par_le_fichier() {
        for trial in [false, true] {
            let setting = read(trial, Some(br#"{"actif": true}"#));
            assert_eq!(serde_json::to_string(&setting).unwrap(), r#"{"adresse":""}"#);
            assert_eq!(require(setting), Ok(()));
            let setting = read(trial, Some(br#"{"actif": true, "adresse": "https://matrix.exemple.test"}"#));
            assert_eq!(serde_json::to_string(&setting).unwrap(), r#"{"adresse":"https://matrix.exemple.test"}"#);
        }
    }

    /// Une version d'essai propose le choix sans fichier, et avec un fichier
    /// illisible. Un fichier lisible garde le dernier mot (#1704).
    #[test]
    fn propose_par_une_version_d_essai() {
        let without: [Option<&[u8]>; 4] = [None, Some(b""), Some(b"{}"), Some(b"pas du json")];
        for bytes in without {
            let setting = read(true, bytes);
            assert_eq!(serde_json::to_string(&setting).unwrap(), r#"{"adresse":""}"#, "{bytes:?}");
            assert_eq!(require(setting), Ok(()));
        }
        let setting = read(true, Some(br#"{"adresse": "https://matrix.exemple.test"}"#));
        assert_eq!(serde_json::to_string(&setting).unwrap(), r#"{"adresse":"https://matrix.exemple.test"}"#);
        assert_eq!(read(true, Some(br#"{"actif": false}"#)), None);
    }
}
