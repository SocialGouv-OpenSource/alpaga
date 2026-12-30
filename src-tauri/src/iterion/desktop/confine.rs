//! Lancer iterion confiné par le système (#1316, ADR 0003). Linux : Landlock,
//! et un filtre d'appels système (`confine/syscalls.rs`).
//!
//! [`Bounds`] dit ce qu'iterion peut toucher ; le noyau lui refuse le reste, à
//! lui et à tout ce qu'il lance. Un système qui ne sait pas poser ces bornes ne
//! lance pas iterion : il n'y a pas de repli sans confinement.
//!
//! Les deux confinent le fil qui les pose et les processus que ce fil crée. Les
//! règles se posent donc dans un fil fait pour ce seul lancement, qui se
//! termine aussitôt : un fil de la réserve de Tokio resterait confiné, et
//! d'autres travaux de l'app y échoueraient.
//!
//! Ce qui reste ouvert :
//! - l'adresse jointe : Landlock filtre les ports TCP, pas les hôtes ;
//! - UDP : Landlock ne le filtre qu'à partir de Linux 7.2, et il n'est pas
//!   demandé ici ;
//! - ce que `stat` et `readlink` rendent toujours, contenu exclu : si un chemin
//!   existe, sa taille, ses dates, la cible d'un lien.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Child, Command},
};

use anyhow::{Context, Result, anyhow, bail};
use landlock::{
    ABI, Access, AccessFs, AccessNet, BitFlags, CompatLevel, Compatible, NetPort, PathBeneath, PathFd, PathFdError,
    Ruleset, RulesetAttr, RulesetCreated, RulesetCreatedAttr, RulesetError, RulesetStatus, Scope,
};
use url::Url;

mod syscalls;

/// Le refus d'un système qui ne sait pas confiner iterion.
const UNSUPPORTED: &str = "Ce système ne permet pas de confiner le moteur de synthèse (iterion)\u{a0}: il faut Linux 6.7 ou plus récent, avec Landlock actif.";

/// La première version de Landlock qui filtre TCP (Linux 6.7). Ses droits sont
/// exigés ; ceux des versions suivantes s'ajoutent quand le noyau les connaît.
const REQUIRED: ABI = ABI::V4;

/// Ce qu'iterion lit du système pour joindre un service en https : les
/// certificats, là où les cherchent les distributions, et la résolution des
/// noms.
const SYSTEM: &[&str] = &[
    "/etc/ssl/certs",
    "/etc/ssl/cert.pem",
    "/etc/ssl/ca-bundle.pem",
    "/etc/pki/tls/certs",
    "/etc/pki/tls/cacert.pem",
    "/etc/pki/ca-trust/extracted",
    // Les mêmes, là où mène un lien qui sort de ces dossiers (NixOS).
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/usr/share/ca-certificates",
    "/usr/local/share/ca-certificates",
    "/etc/resolv.conf",
    "/etc/hosts",
    "/etc/nsswitch.conf",
];

/// Le port des serveurs de noms. Go les interroge en UDP, puis en TCP quand la
/// réponse ne tient pas dans un paquet, ou quand `resolv.conf` le demande.
const NAMES: u16 = 53;

/// Ce qu'un lancement d'iterion peut toucher.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Bounds {
    /// Le seul programme qui peut être lancé, et lu : iterion.
    engine: PathBuf,
    /// Ce qui se lit, sans se lancer.
    read: Vec<PathBuf>,
    /// Le dossier d'exécution : tout s'y lit et s'y écrit, rien ne s'y lance.
    work: Option<PathBuf>,
    /// Les ports TCP qui peuvent être joints.
    ports: Vec<u16>,
    /// Ce qu'un faux iterion d'essai, un script `sh`, demande en plus.
    #[cfg(test)]
    script: Option<PathBuf>,
}

impl Bounds {
    /// iterion dit sa version : il lit son dossier, n'écrit rien, ne joint aucun
    /// port TCP.
    pub(super) fn version(engine: &Path) -> Self {
        Self {
            engine: engine.to_owned(),
            read: engine.parent().map(Path::to_owned).into_iter().collect(),
            work: None,
            ports: Vec::new(),
            #[cfg(test)]
            script: script(engine),
        }
    }

    /// iterion exécute un workflow dans `work` et joint `service`, l'adresse de
    /// son service de modèles, sans mandataire : il n'en suit aucun. `envs` est
    /// l'environnement qu'il reçoit.
    pub(super) fn workflow(engine: &Path, work: &Path, service: &str, envs: &[(OsString, OsString)]) -> Result<Self> {
        // Les certificats que le poste désigne : un fichier, et des dossiers.
        let file = variable(envs, "SSL_CERT_FILE").map(PathBuf::from);
        let named = file.chain(variable(envs, "SSL_CERT_DIR").flat_map(std::env::split_paths));
        let port = Url::parse(service).context("adresse du service")?.port_or_known_default();
        Ok(Self {
            engine: engine.to_owned(),
            read: SYSTEM.iter().map(PathBuf::from).chain(named).collect(),
            work: Some(work.to_owned()),
            ports: vec![port.context("adresse du service sans port")?, NAMES],
            #[cfg(test)]
            script: script(engine),
        })
    }

    /// Le programme à lancer : iterion lui-même, que le fil de son lancement confine.
    pub(super) fn program(&self) -> Result<Command> {
        Ok(Command::new(&self.engine))
    }
}

/// Les valeurs que `envs` donne à `name`, quelle que soit la casse du nom.
fn variable<'a>(envs: &'a [(OsString, OsString)], name: &str) -> impl Iterator<Item = &'a OsString> {
    envs.iter().filter(move |(given, _)| given.eq_ignore_ascii_case(name)).map(|(_, value)| value)
}

/// Pourquoi ce système ne lance pas iterion : il ne sait pas le confiner.
/// Lu sur Landlock lui-même, jamais d'après la version du noyau.
pub(super) fn refusal() -> Option<&'static str> {
    handled(AccessNet::BindTcp | AccessNet::ConnectTcp).is_err().then_some(UNSUPPORTED)
}

/// Un jeu de règles qui refuse tout ce qu'il sait refuser. Les fichiers et
/// `net` sont exigés : un noyau qui n'en connaît pas un droit rend une erreur.
/// Le reste s'ajoute s'il est connu : `ioctl` sur un périphérique (Linux 6.10),
/// signaux et prises Unix abstraites (6.12), prises Unix d'un dossier (7.1).
fn handled(net: BitFlags<AccessNet>) -> Result<RulesetCreated, RulesetError> {
    let created = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(REQUIRED))?
        .handle_access(net)?
        .set_compatibility(CompatLevel::BestEffort)
        .handle_access(AccessFs::IoctlDev | AccessFs::ResolveUnix)?
        .scope(Scope::AbstractUnixSocket | Scope::Signal)?
        .create()?;
    Ok(created.set_compatibility(CompatLevel::HardRequirement))
}

/// Permet `access` sur `path` et ce qu'il contient ; sur un fichier, ce qui a
/// un sens pour un fichier. Un chemin absent, ou qu'Alpaga ne peut pas ouvrir
/// non plus, est sauté : il reste fermé.
fn allow(rules: RulesetCreated, path: &Path, access: BitFlags<AccessFs>) -> Result<RulesetCreated> {
    let place = match PathFd::new(path) {
        Ok(place) => place,
        Err(PathFdError::OpenCall { source, .. }) => {
            if source.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!("iterion : un chemin permis reste fermé : {source}");
            }
            return Ok(rules);
        }
        Err(e) => return Err(e).context("chemin permis à iterion"),
    };
    let access = if path.is_dir() { access } else { access & AccessFs::from_file(REQUIRED) };
    rules.add_rule(PathBeneath::new(place, access)).context("chemin permis à iterion")
}

/// Les règles de `bounds`, prêtes à être posées.
fn rules(bounds: &Bounds) -> Result<RulesetCreated> {
    let read = AccessFs::ReadFile | AccessFs::ReadDir;
    let mut rules = handled(AccessNet::BindTcp | AccessNet::ConnectTcp).map_err(|e| {
        tracing::warn!("iterion : confinement impossible : {e}");
        anyhow!(UNSUPPORTED)
    })?;
    rules = allow(rules, &bounds.engine, AccessFs::Execute | AccessFs::ReadFile)?;
    // L'entrée vide d'iterion : le fil qui le lance l'ouvre une fois confiné.
    rules = allow(rules, Path::new("/dev/null"), AccessFs::ReadFile.into())?;
    for path in &bounds.read {
        rules = allow(rules, path, read)?;
    }
    if let Some(work) = &bounds.work {
        rules = allow(rules, work, AccessFs::from_all(REQUIRED) & !BitFlags::from(AccessFs::Execute))?;
    }
    for port in &bounds.ports {
        rules = rules.add_rule(NetPort::new(*port, AccessNet::ConnectTcp)).context("port permis à iterion")?;
    }
    #[cfg(test)]
    if let Some(home) = &bounds.script {
        for path in ["/usr", "/bin", "/lib", "/lib64", "/etc", "/proc"] {
            rules = allow(rules, Path::new(path), read | AccessFs::Execute)?;
        }
        rules = allow(rules, Path::new("/dev"), read | AccessFs::WriteFile)?;
        rules = allow(rules, home, AccessFs::from_all(REQUIRED))?;
    }
    Ok(rules)
}

/// Lance `command` dans les bornes de `bounds`, posées avant son premier pas.
/// Une borne que le noyau ne pose pas est une erreur, et rien n'est lancé.
pub(super) fn spawn(mut command: Command, bounds: &Bounds) -> Result<Child> {
    let (rules, syscalls) = (rules(bounds)?, syscalls::Filter::new()?);
    let launching = std::thread::Builder::new().name("iterion-confine".to_owned()).spawn(move || {
        let status = rules.restrict_self().context("confinement d'iterion")?;
        if status.ruleset == RulesetStatus::NotEnforced || !status.no_new_privs {
            bail!(UNSUPPORTED);
        }
        syscalls.apply()?;
        command.spawn().context("lancement d'iterion")
    });
    launching
        .context("fil du lancement d'iterion")?
        .join()
        .map_err(|_| anyhow!("le fil du lancement d'iterion s'est arrêté"))?
}

/// Le dossier d'un faux iterion : les essais en posent un, script `sh`, qui y
/// laisse ses traces. Rien pour un vrai binaire, dont les bornes ne changent pas.
#[cfg(test)]
fn script(engine: &Path) -> Option<PathBuf> {
    let start = std::fs::read(engine).ok()?;
    start.starts_with(b"#!").then(|| engine.parent().map(Path::to_owned)).flatten()
}

#[cfg(test)]
#[path = "confine_tests.rs"]
mod tests;
