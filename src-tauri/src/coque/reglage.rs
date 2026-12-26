//! Le réglage des intégrations : chacune est éteinte tant que la personne ne
//! l'a pas allumée.
//!
//! Éteinte, une intégration n'ouvre aucun onglet et ne crée aucune vue ; si
//! aucune n'est allumée, la coque refuse toutes ses commandes. Le réglage est
//! gardé dans le dossier de configuration de l'app (`integrations.json`), lu
//! une fois par lancement.
//!
//! La page des réglages montre une case par intégration du registre. Une
//! intégration réservée n'y est que si le fichier nomme sa clé, allumée ou
//! éteinte : `{"cle": false}` la montre, décochée.

use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::{declaration::Integration, registre::Registered, source::Secret};

const FILE: &str = "integrations.json";

/// Après la clé d'une intégration, dans le même fichier : l'ouvrir en plein écran au
/// lancement (`{"cle": true, "cle_au_lancement": true}`, voir `lancement.rs`). Aucune clé
/// d'intégration ne porte de « _ » : on ne peut pas les confondre. Un booléen, comme le
/// reste : une version de l'app qui ne le connaît pas lit quand même le fichier.
const AT_LAUNCH: &str = "_au_lancement";

/// Ce qui se dit à la personne quand une commande arrive réglage éteint.
pub const OFF: &str = "Cette fonction est éteinte dans les réglages.";

/// Les intégrations allumées, par leur clé. Une clé absente est éteinte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings(BTreeMap<String, bool>);

impl Settings {
    /// Un fichier absent, illisible ou d'une autre forme : tout est éteint.
    pub fn read(bytes: &[u8]) -> Self {
        // La marque que PowerShell 5 et le Bloc-notes mettent au début d'un fichier UTF-8.
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        Self(serde_json::from_slice(bytes).unwrap_or_default())
    }

    pub fn write(&self) -> Vec<u8> {
        serde_json::to_vec(&self.0).unwrap_or_else(|_| b"{}".to_vec())
    }

    pub fn enabled(&self, key: &str) -> bool {
        self.0.get(key).copied().unwrap_or(false)
    }

    /// Ce poste demande-t-il cette page au lancement ? Rien : non. Une erreur : oui, mais elle
    /// n'est pas allumée, ou sa déclaration ne la laisse pas s'ouvrir seule en plein écran.
    pub fn at_launch(&self, integration: &Integration) -> Option<Result<(), &'static str>> {
        if !self.enabled(&format!("{}{AT_LAUNCH}", integration.key)) {
            return None;
        }
        Some(match integration.opens_alone && integration.fullscreen {
            _ if !self.enabled(integration.key) => Err("cette intégration est éteinte"),
            false => Err("cette intégration ne s'ouvre pas seule en plein écran"),
            true => Ok(()),
        })
    }

    /// Éteinte, la clé reste écrite : c'est elle qui montre une intégration réservée.
    pub fn set(&mut self, key: &str, on: bool) {
        self.0.insert(key.to_owned(), on);
    }

    /// Le fichier nomme cette clé, allumée ou éteinte.
    pub fn names(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    /// Sa case se montre-t-elle dans les réglages ?
    pub fn shows(&self, integration: &Integration) -> bool {
        !integration.reserved || self.names(integration.key)
    }

    /// Les cases des réglages, dans l'ordre du registre.
    pub fn boxes<'a>(&self, integrations: impl Iterator<Item = &'a Integration>) -> Vec<SettingBox> {
        integrations
            .filter(|integration| self.shows(integration))
            .map(|integration| SettingBox {
                cle: integration.key,
                titre: integration.setting.title,
                description: integration.setting.description,
                actif: self.enabled(integration.key),
                onglet: (integration.opens_alone && self.enabled(integration.key)).then_some(integration.title),
                secret: None,
            })
            .collect()
    }

    /// Refuse quand cette intégration est éteinte.
    pub fn require(&self, key: &str) -> Result<(), String> {
        if self.enabled(key) { Ok(()) } else { Err(OFF.into()) }
    }

    /// Refuse quand aucune intégration du registre n'est allumée : la coque n'a
    /// rien à porter. Une clé que l'app ne connaît pas ne compte pas.
    pub fn require_any(&self, registry: &[Registered]) -> Result<(), String> {
        if registry.iter().any(|(integration, _)| self.enabled(integration.key)) { Ok(()) } else { Err(OFF.into()) }
    }
}

/// Une case des réglages.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SettingBox {
    pub cle: &'static str,
    pub titre: &'static str,
    pub description: &'static str,
    pub actif: bool,
    /// Le titre de son onglet, si elle est allumée et s'ouvre seule : la page
    /// propose alors de l'ouvrir.
    pub onglet: Option<&'static str>,
    /// Le secret que sa source attend sur ce poste, et s'il est là. Jamais sa
    /// valeur. Rempli seulement pour la page des réglages, qui le demande.
    pub secret: Option<Secret>,
}

static LOADED: Mutex<Option<Settings>> = Mutex::new(None);

fn path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join(FILE))
}

pub fn current(app: &AppHandle) -> Settings {
    LOADED
        .lock()
        .unwrap()
        .get_or_insert_with(|| {
            let kept = path(app).filter(|_| !crate::essai::automatic());
            let read = kept.and_then(|path| std::fs::read(path).ok());
            let mut settings = read.map(|bytes| Settings::read(&bytes)).unwrap_or_default();
            // La version d'essai montre tout, éteint : personne n'a de fichier à éditer.
            if cfg!(feature = "essai-onglets") {
                for (integration, _) in super::registre::all() {
                    settings.0.entry(integration.key.to_owned()).or_insert(false);
                }
            }
            settings
        })
        .clone()
}

/// Allume ou éteint une intégration, et le garde pour les lancements suivants.
pub fn set(app: &AppHandle, key: &str, on: bool) -> Result<(), String> {
    let mut settings = current(app);
    settings.set(key, on);
    if crate::essai::automatic() {
        *LOADED.lock().unwrap() = Some(settings);
        return Ok(());
    }
    let path = path(app).ok_or("dossier de configuration introuvable")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, settings.write()).map_err(|e| e.to_string())?;
    *LOADED.lock().unwrap() = Some(settings);
    tracing::info!("coque : intégration «\u{a0}{key}\u{a0}» {}", if on { "allumée" } else { "éteinte" });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coque::{essais, registre};

    /// Éteint par défaut : sans fichier, avec un fichier vide, illisible ou
    /// d'une autre forme.
    #[test]
    fn tout_est_eteint_par_defaut() {
        for bytes in [
            &b""[..],
            b"{}",
            b"pas du json",
            b"[true]",
            b"{\"studio\":\"oui\"}",
            b"{\"studio\":1}",
            b"{\"studio\":false}",
        ] {
            let settings = Settings::read(bytes);
            assert!(!settings.enabled("studio"), "{}", String::from_utf8_lossy(bytes));
            assert_eq!(settings.require("studio"), Err(OFF.into()));
            assert_eq!(settings.require_any(&essais::registry()), Err(OFF.into()));
        }
    }

    /// Écrit sous Windows, le fichier peut commencer par une marque UTF-8 : ignorée. Une seule,
    /// et au début seulement.
    #[test]
    fn la_marque_au_debut_du_fichier_est_ignoree() {
        let marked = |times: usize| [&b"\xEF\xBB\xBF".repeat(times)[..], br#"{"studio":true}"#].concat();
        assert!(Settings::read(&marked(0)).enabled("studio"));
        assert_eq!(Settings::read(&marked(1)), Settings::read(&marked(0)));
        assert_eq!(Settings::read(&marked(2)), Settings::default());
    }

    /// Allumé : pour cette intégration seulement, et gardé tel quel.
    #[test]
    fn allume_pour_une_integration_et_garde() {
        let mut settings = Settings::default();
        settings.set("studio", true);
        assert_eq!(settings.require("studio"), Ok(()));
        assert_eq!(settings.require_any(&essais::registry()), Ok(()));
        // L'app ne connaît pas celle-là : le même fichier n'ouvre rien.
        assert_eq!(settings.require_any(&registre::all()), Err(OFF.into()));
        assert_eq!(settings.require("autre"), Err(OFF.into()));
        let saved = Settings::read(&settings.write());
        assert_eq!(saved, settings);
        assert!(saved.enabled("studio"));
        // Éteint de nouveau : plus rien n'est allumé, et le fichier le dit.
        settings.set("studio", false);
        assert_eq!(settings.write(), br#"{"studio":false}"#);
        assert_eq!(Settings::read(&settings.write()).require_any(&essais::registry()), Err(OFF.into()));
    }

    const OPEN: Integration = {
        let mut integration = Integration::new("ouverte", "alpaga-ouverte");
        integration.setting.title = "Ouverte";
        integration
    };
    const RESERVED: Integration = {
        let mut integration = Integration::new("reservee", "alpaga-reservee");
        integration.setting.title = "Réservée";
        integration.reserved = true;
        integration
    };

    fn boxes(settings: &Settings) -> Vec<(&'static str, bool)> {
        settings.boxes([&OPEN, &RESERVED].into_iter()).iter().map(|one| (one.cle, one.actif)).collect()
    }

    /// Une intégration réservée n'a de case que si le fichier nomme sa clé, et
    /// elle reste éteinte tant qu'on ne la coche pas.
    #[test]
    fn une_integration_reservee_n_apparait_que_nommee() {
        assert_eq!(boxes(&Settings::default()), [("ouverte", false)]);
        assert_eq!(boxes(&Settings::read(b"{\"autre\":true}")), [("ouverte", false)]);
        let mut settings = Settings::read(b"{\"reservee\":false}");
        assert_eq!(boxes(&settings), [("ouverte", false), ("reservee", false)]);
        assert!(!settings.enabled("reservee"));
        settings.set("reservee", true);
        assert_eq!(boxes(&settings), [("ouverte", false), ("reservee", true)]);
        // Décochée, elle reste visible, au lancement suivant aussi.
        settings.set("reservee", false);
        assert_eq!(boxes(&Settings::read(&settings.write())), [("ouverte", false), ("reservee", false)]);
    }

    /// Au lancement : seulement si le fichier le demande, pour une intégration allumée qui s'ouvre
    /// seule et a droit au plein écran. La demande n'est pas une case, et une case réglée la garde.
    #[test]
    fn une_page_au_lancement_se_demande_dans_le_fichier() {
        const WALL: Integration = {
            let mut integration = RESERVED;
            integration.opens_alone = true;
            integration.fullscreen = true;
            integration
        };
        let asks = |file: &[u8], integration: &Integration| Settings::read(file).at_launch(integration);
        let asked = br#"{"reservee":true,"reservee_au_lancement":true}"#;
        assert_eq!(asks(asked, &WALL), Some(Ok(())));
        for file in [
            &b""[..],
            br#"{"reservee":true}"#,
            br#"{"reservee":true,"reservee_au_lancement":false}"#,
            br#"{"reservee":true,"reservee-au-lancement":true}"#,
            br#"{"reservee":true,"reservee_au_lancement":"oui"}"#,
        ] {
            assert_eq!(asks(file, &WALL), None, "{}", String::from_utf8_lossy(file));
        }
        // Demandée, mais éteinte, ou sans ce droit : le journal dira pourquoi.
        for file in [&br#"{"reservee":false,"reservee_au_lancement":true}"#[..], br#"{"reservee_au_lancement":true}"#] {
            assert!(matches!(asks(file, &WALL), Some(Err(_))));
        }
        let less: [fn(&mut Integration); 2] = [|one| one.opens_alone = false, |one| one.fullscreen = false];
        for change in less {
            let mut less = WALL;
            change(&mut less);
            assert!(matches!(asks(asked, &less), Some(Err(_))));
        }
        // Ni case de plus, ni intégration allumée, ni clé possible pour une intégration.
        let mut settings = Settings::read(asked);
        assert_eq!(boxes(&settings), [("ouverte", false), ("reservee", true)]);
        assert!(Settings::read(br#"{"parc_au_lancement":true}"#).require_any(&registre::all()).is_err());
        assert!(!Integration::new("reservee_au_lancement", "alpaga-x").faults().is_empty());
        settings.set("reservee", false);
        settings.set("reservee", true);
        assert_eq!(asks(&settings.write(), &WALL), Some(Ok(())));
        // Dans l'app, sans fichier, aucune.
        assert!(registre::all().iter().all(|(one, _)| Settings::default().at_launch(one).is_none()));
    }

    /// Les cases de l'app : aucune sans fichier, ni avec une clé inconnue. Nommée, la case paraît.
    #[test]
    fn les_cases_de_l_app() {
        let registry = registre::all();
        let keys = |settings: &Settings| -> Vec<&'static str> {
            settings.boxes(registry.iter().map(|(integration, _)| *integration)).iter().map(|one| one.cle).collect()
        };
        assert_eq!(keys(&Settings::default()), Vec::<&str>::new());
        assert_eq!(keys(&Settings::read(b"{\"inconnue\":true}")), Vec::<&str>::new());
        assert_eq!(keys(&Settings::read(b"{\"parc\":false}")), ["parc"]);
    }
}
