//! Lancer iterion confiné par le système (#1315, ADR 0003). Mac : Seatbelt, que
//! pose `sandbox-exec`, un outil de macOS, avant de devenir iterion.
//!
//! Le profil (`seatbelt.sb`, puis sa suite) refuse tout sauf ce qu'il nomme. iterion
//! ne lance aucun programme, pas même le sien. Il n'y a pas de repli sans confinement :
//! sans `sandbox-exec`, ou si macOS refuse le profil, iterion n'est pas lancé.
//!
//! Ce qui reste ouvert :
//! - l'adresse jointe : Seatbelt filtre le port, pas l'hôte ;
//! - les noms demandés : mDNSResponder, hors du bac, les résout pour lui ;
//! - les dossiers au-dessus des siens : leurs dates et leurs droits, pas leur contenu ;
//! - l'existence d'un chemin qu'il connaît, et le nom des disques montés (`statfs`) ;
//! - sur un vieux macOS, le nom de dossiers et de programmes, par leur numéro (`seatbelt.sb`).

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    process::{Child, Command},
};

use anyhow::{Context, Result, ensure};
use url::Url;

/// Ce qui pose le profil, puis devient le programme demandé.
const SANDBOX: &str = "/usr/bin/sandbox-exec";

/// Le refus d'un système qui ne sait pas confiner iterion.
const UNSUPPORTED: &str = "Ce système ne permet pas de confiner le moteur de synthèse (iterion)\u{a0}: l'outil «\u{a0}sandbox-exec\u{a0}» de macOS est introuvable.";

const START: &str = include_str!("seatbelt.sb");
/// iterion dit sa version : il lit son dossier, n'écrit rien, ne joint rien.
const VERSION: &str = "(allow file-read* (subpath (param \"DOSSIER\")))\n";
const WORKFLOW: &str = include_str!("seatbelt-workflow.sb");
/// Ce qu'un faux iterion d'essai, un script `sh`, demande en plus. macOS demande le chemin
/// d'un fichier ouvert (`F_GETPATH`) pour lancer `sh`.
#[cfg(test)]
const SCRIPT: &str = "(allow process-exec process-fork file-map-executable file-read*)\n(allow system-fcntl (fcntl-command 50))\n(allow file-write* (subpath (param \"ESSAI\")))\n";

/// Ce qu'un lancement d'iterion peut toucher.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Bounds {
    /// Le seul programme qui peut être lancé : iterion.
    engine: PathBuf,
    profile: String,
    /// Là où iterion travaille.
    folder: PathBuf,
    /// Le seul port TCP qui peut être joint.
    port: Option<u16>,
}

impl Bounds {
    pub(super) fn version(engine: &Path) -> Self {
        Self::new(engine, VERSION, engine.parent().unwrap_or(engine), None)
    }

    /// iterion exécute un workflow dans `work` et joint `service`, l'adresse de son
    /// service de modèles, sans mandataire : il n'en suit aucun. Les certificats
    /// viennent du trousseau du système : l'environnement n'en désigne pas.
    pub(super) fn workflow(engine: &Path, work: &Path, service: &str, _envs: &[(OsString, OsString)]) -> Result<Self> {
        let port = Url::parse(service).context("adresse du service")?.port_or_known_default();
        Ok(Self::new(engine, WORKFLOW, work, Some(port.context("adresse du service sans port")?)))
    }

    fn new(engine: &Path, rest: &str, folder: &Path, port: Option<u16>) -> Self {
        let profile = [START, rest].concat();
        #[cfg(test)]
        let profile = if script(engine) { profile + SCRIPT } else { profile };
        Self { engine: engine.to_owned(), profile, folder: folder.to_owned(), port }
    }

    /// Le programme à lancer : `sandbox-exec`, avec le profil, puis iterion.
    pub(super) fn program(&self) -> Command {
        // Seatbelt juge le vrai chemin d'un fichier, une fois les liens suivis. Un chemin
        // sans vrai chemin reste fermé.
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned()).into_os_string();
        let engine = real(&self.engine);
        let mut command = Command::new(SANDBOX);
        command.arg("-p").arg(&self.profile);
        let mut set = |name: &str, value: &OsStr| {
            let mut given = OsString::from(format!("{name}="));
            given.push(value);
            command.arg("-D").arg(given);
        };
        set("MOTEUR", &engine);
        set("DOSSIER", &real(&self.folder));
        if let Some(port) = self.port {
            set("SERVICE", format!("*:{port}").as_ref());
        }
        #[cfg(test)]
        if let Some(home) = self.engine.parent().filter(|_| script(&self.engine)) {
            set("ESSAI", &real(home));
        }
        command.arg(engine);
        command
    }
}

/// Pourquoi ce système ne lance pas iterion : il ne sait pas le confiner.
pub(super) fn refusal() -> Option<&'static str> {
    (!Path::new(SANDBOX).is_file()).then_some(UNSUPPORTED)
}

/// Lance `command`, que [`Bounds::program`] a commencée : le profil est posé avant
/// le premier pas d'iterion.
pub(super) fn spawn(mut command: Command, bounds: &Bounds) -> Result<Child> {
    ensure!(command.get_program() == SANDBOX, "iterion ne se lance pas hors de son bac");
    // Sans iterion, `sandbox-exec` partirait quand même, et son échec se lirait comme celui d'iterion.
    std::fs::metadata(&bounds.engine).context("lancement d'iterion")?;
    // iterion y lit où il est : le demander au système lui est refusé (`F_GETPATH`).
    if let Some(folder) = command.get_current_dir().map(Path::canonicalize) {
        command.env("PWD", folder.context("lancement d'iterion")?);
    }
    command.spawn().context("lancement d'iterion")
}

/// Un faux iterion d'essai est un script `sh`. Rien ne change pour un vrai binaire.
#[cfg(test)]
fn script(engine: &Path) -> bool {
    use std::io::Read;
    let mut start = [0; 2];
    std::fs::File::open(engine).and_then(|mut file| file.read_exact(&mut start)).is_ok() && start == *b"#!"
}

#[cfg(test)]
#[path = "seatbelt_tests.rs"]
mod tests;
