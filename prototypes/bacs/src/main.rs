//! Prototype (#1310, #1315) : lancer iterion dans le bac de processus du système, sans
//! droits d'administrateur, et mesurer ce qu'il peut encore. Le Mac a `sandbox-exec` pour
//! lanceur ; `lancer` et `effacer` sont pour Windows.
//!
//! - `bac lancer <nom> [--cap NOM]… [--lpac] [--ecrire DOSSIER]… [--lire FICHIER]… [--nom NOM=DOSSIER]…
//!   [--interface] [--sans-graphique] [--sans-enfant] [--sans-compte] [--dans-un-travail] [--env NOM=VALEUR]… [--delai SECONDES] --cwd DOSSIER --commande programme arguments…`
//! - `bac sonde demande…` : ce que ce processus peut encore (`sonde.rs`)
//! - `bac effacer <nom>` : retire le profil.
//! - `bac service ADRESSE:PORT` : un faux service de modèles, qui répond toujours la même synthèse.
//! - `bac avec-service programme arguments…` : ce service et un programme, dans le même processus parent.

mod service;
#[cfg(windows)]
mod session;
mod sonde;

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let code = match args.first().and_then(|verb| verb.to_str()) {
        Some("service") => service::serve(args[1].to_str().expect("adresse lisible")),
        Some("sonde") => sonde::probe(&args[1..]),
        Some("avec-service") => service::beside(&args[1..]),
        _ => system(),
    };
    std::process::exit(code);
}

#[cfg(windows)]
fn system() -> i32 {
    win::main()
}

#[cfg(not(windows))]
fn system() -> i32 {
    eprintln!("Windows seulement");
    2
}

#[cfg(windows)]
#[path = "win.rs"]
mod win;
