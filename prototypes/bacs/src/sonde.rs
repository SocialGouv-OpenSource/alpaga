//! Ce que ce processus peut encore. Chaque demande répond OUI ou NON.
//!
//! - `lire=`, `lister=`, `attributs=`, `canonique=`, `ecrire=`, `fermer=` (retirer le droit de traverser) : un chemin ;
//! - `resoudre=NOM`, `tcp=HÔTE:PORT`, `servir` (un serveur et son client, tous deux ici) ;
//! - `prise=CHEMIN` : une prise Unix ; `programme=CHEMIN` : lancer un autre programme ;
//! - `env=NOM` ; `enfant=demande|demande` : la même sonde dans un processus enfant.

use std::{
    ffi::OsString,
    fs,
    net::{TcpListener, TcpStream, ToSocketAddrs},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

type Said = Result<String, String>;

const PATIENCE: Duration = Duration::from_secs(3);

pub fn probe(asked: &[OsString]) -> i32 {
    println!("pid {} : {}", std::process::id(), identity());
    for ask in asked {
        let ask = ask.to_str().expect("demande lisible");
        let (verb, what) = ask.split_once('=').unwrap_or((ask, ""));
        let started = Instant::now();
        let said = match verb {
            "lire" => fs::read(what).map(|content| format!("{} octets", content.len())).map_err(text),
            "lister" => fs::read_dir(what).map(|entries| format!("{} entrées", entries.count())).map_err(text),
            "ecrire" => fs::write(what, "écrit par la sonde").map(|()| "écrit".to_owned()).map_err(text),
            "fermer" => close(what),
            "env" => Ok(std::env::var(what).unwrap_or_else(|_| "absente".to_owned())),
            "resoudre" => (what, 443)
                .to_socket_addrs()
                .map(|found| found.map(|address| address.ip().to_string()).collect::<Vec<_>>().join(", "))
                .map_err(text),
            // `GetFinalPathNameByHandle` sous Windows : le vrai chemin, sans lire les dossiers parents ?
            "canonique" => fs::canonicalize(what).map(|path| path.display().to_string()).map_err(text),
            "attributs" => fs::symlink_metadata(what).map(|_| "lus".to_owned()).map_err(text),
            "tcp" => tcp(what),
            "servir" => own_loopback(),
            "prise" => socket(what),
            "programme" => program(what),
            "enfant" => child(what),
            "commande" => command(what),
            #[cfg(windows)]
            "poser" => crate::session::put(what),
            #[cfg(windows)]
            "presse-papiers" => crate::session::clipboard(what),
            #[cfg(windows)]
            "fenetres" => crate::session::windows(),
            #[cfg(windows)]
            "ecran" => crate::session::screen(),
            #[cfg(windows)]
            "peindre" => crate::session::paint(),
            #[cfg(windows)]
            "appuyer" => crate::session::press(),
            #[cfg(windows)]
            "touche" => crate::session::key(),
            #[cfg(windows)]
            "registre" => crate::session::registry(what),
            other => Err(format!("demande inconnue : {other}")),
        };
        let (word, said) = match said {
            Ok(said) => ("OUI", said),
            Err(said) => ("NON", said),
        };
        println!("{word} {ask} : {said} ({} ms)", started.elapsed().as_millis());
    }
    0
}

#[cfg(windows)]
fn identity() -> String {
    crate::win::token()
}

#[cfg(not(windows))]
fn identity() -> String {
    std::env::consts::OS.to_owned()
}

#[allow(clippy::needless_pass_by_value)]
fn text(error: std::io::Error) -> String {
    error.to_string()
}

#[cfg(unix)]
fn close(what: &str) -> Said {
    use std::os::unix::fs::PermissionsExt;
    let set = |mode| fs::set_permissions(what, fs::Permissions::from_mode(mode));
    set(0o600).map_err(text)?;
    let after = fs::metadata(what).map_err(text)?.permissions().mode() & 0o777;
    set(0o700).map_err(text)?;
    Ok(format!("droits passés à {after:o}, puis rendus"))
}

#[cfg(not(unix))]
fn close(_what: &str) -> Said {
    Err("sans objet ici".to_owned())
}

#[cfg(unix)]
fn socket(what: &str) -> Said {
    std::os::unix::net::UnixStream::connect(what).map(|_| "jointe".to_owned()).map_err(text)
}

#[cfg(not(unix))]
fn socket(_what: &str) -> Said {
    Err("sans objet ici".to_owned())
}

fn tcp(what: &str) -> Said {
    let address = what.to_socket_addrs().map_err(|e| format!("nom : {e}"))?.next().ok_or("aucune adresse")?;
    TcpStream::connect_timeout(&address, PATIENCE).map(|_| "joint".to_owned()).map_err(text)
}

fn own_loopback() -> Said {
    let server = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("écoute : {e}"))?;
    let address = server.local_addr().map_err(text)?;
    TcpStream::connect_timeout(&address, PATIENCE).map(|_| "joint".to_owned()).map_err(|e| format!("client : {e}"))
}

fn program(what: &str) -> Said {
    // Des tuyaux, et non `NUL` : un conteneur Windows ne peut pas l'ouvrir.
    let done = Command::new(what).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let done = done.and_then(std::process::Child::wait_with_output);
    done.map(|output| format!("lancé, {}", output.status)).map_err(text)
}

/// Un programme et ses arguments, séparés par des `~`. OUI s'il finit bien.
fn command(what: &str) -> Said {
    let mut words = what.split('~');
    let mut command = Command::new(words.next().unwrap());
    let run = command.args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let output = run.and_then(std::process::Child::wait_with_output).map_err(text)?;
    let said = String::from_utf8_lossy(&[output.stdout, output.stderr].concat())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let said = format!("{} : {}", output.status, said.chars().take(140).collect::<String>());
    if output.status.success() { Ok(said) } else { Err(said) }
}

fn child(what: &str) -> Said {
    let own = std::env::current_exe().map_err(text)?;
    let asked = what.split('|').filter(|ask| !ask.is_empty());
    let run = Command::new(own).arg("sonde").args(asked).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
    let output = run.and_then(std::process::Child::wait_with_output).map_err(text)?;
    Ok(format!("{}\n    {}", output.status, String::from_utf8_lossy(&output.stdout).trim().replace('\n', "\n    ")))
}
