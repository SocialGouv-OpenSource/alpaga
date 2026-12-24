//! Banc jetable : combien de temps met la voix du PARC à lire une phrase sur cette machine ?
//!
//! `moteur.rs` est pris en place, sans y toucher. Le programme ne touche ni au micro ni au
//! réseau : il lit des fichiers WAV (mono, 16 kHz, 16 bits) et un modèle déjà sur le disque.
//!
//! Usage : essai-delai [--bref] <dossier du modèle> <dossier des sons>
//! `--bref` : sans la seconde lecture ni le détail des deux temps.
//! Le chiffre jugé vient en premier, et tout s'écrit ligne à ligne, dans le journal et dans
//! GITHUB_STEP_SUMMARY : un essai coupé en route laisse ce qu'il a déjà mesuré.
//! JOURNAL_MOTEUR : le fichier où va la sortie d'erreur, donc ce que CTranslate2 dit de lui.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};

mod machine;
#[path = "../../../src-tauri/src/parc/voix/moteur.rs"]
mod moteur;
mod relais;

// `moteur.rs` demande `ct2rs_sys` : il reçoit cette crate, donc le relais.
extern crate self as ct2rs_sys;
pub use relais::{ComputeType, Config, Device, StorageView, Whisper, WhisperOptions};
use relais::{REGLAGE, RELEVE, Reglage};

/// Le fichier de l'app : ses indices y sont lus, et son choix de fils vérifié.
const VOIX: &str = include_str!("../../../src-tauri/src/parc/voix.rs");
const FILS: &str = "std::thread::available_parallelism().map_or(4, usize::from).min(6)";
/// Douze noms inventés : la seconde lecture de l'app en porte jusqu'à seize.
const NOMS: [&str; 12] = [
    "Bigorneau",
    "Galet",
    "Gué",
    "Digue",
    "Sémaphore",
    "Méandre",
    "Canopée",
    "Belvédère",
    "Coquelicot",
    "Passerelle",
    "Nénuphar",
    "Sentier des écureuils",
];
const PASSAGES: usize = 3;
/// Le silence qui clôt une phrase, en secondes : PAUSE (`phrases.js`, 0,64) et le bloc entamé.
const PAUSE: f64 = 0.67;
/// Le délai qu'on craint, en secondes.
const CRAINTE: f64 = 5.0;
/// Un son plus faible n'a rien d'une voix : `moteur.rs` le rendrait vide sans rien calculer.
const FAIBLE: i16 = 1000;

struct Son {
    nom: String,
    valeurs: Vec<i16>,
}

impl Son {
    fn duree(&self) -> f64 {
        self.valeurs.len() as f64 / moteur::RATE as f64
    }
}

struct Mesure {
    mediane: f64,
    pire: f64,
    jetons: usize,
    texte: String,
}

/// Écrit une ligne dans le journal, et dans le résumé du lancement s'il y en a un.
fn dire(ligne: &str) -> Result<()> {
    println!("{ligne}");
    if let Some(resume) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        writeln!(fs::OpenOptions::new().create(true).append(true).open(resume)?, "{ligne}")?;
    }
    Ok(())
}

/// Un nombre à la française.
fn n(valeur: f64) -> String {
    format!("{valeur:.2}").replace('.', ",")
}

fn main() -> Result<()> {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    let bref = arguments.first().is_some_and(|a| a == "--bref");
    if bref {
        arguments.remove(0);
    }
    let [modele, sons] = arguments.as_slice() else {
        bail!("usage : essai-delai [--bref] <dossier du modèle> <dossier des sons>")
    };
    let modele = PathBuf::from(modele);
    let sons = lire_sons(Path::new(sons))?;
    ensure!(VOIX.contains(FILS), "voix.rs ne choisit plus ses fils comme ce banc : le remettre d'accord");
    let ordres = VOIX.split("const ORDERS: &str = \"").nth(1).and_then(|suite| suite.split('"').next());
    let ordres = ordres.context("voix.rs n'a plus ses ordres en indice")?;
    // Comme `run` dans voix.rs, sans noms dans voix.json.
    let lectures = [("première", format!("{ordres}, ")), ("seconde", format!("{ordres}, {}", NOMS.join(", ")))];
    let app = std::thread::available_parallelism().map_or(4, usize::from).min(6);

    dire(&format!("\n## Modèle « {} »\n", modele.file_name().unwrap_or_default().to_string_lossy()))?;
    dire(&format!(
        "- Processeur : {}, {} fils matériels ; l'app en prendrait {app}",
        machine::processeur(),
        std::thread::available_parallelism().map_or(0, usize::from),
    ))?;
    let jeux: Vec<String> =
        machine::instructions().iter().map(|(nom, la)| format!("{nom} {}", if *la { "oui" } else { "non" })).collect();
    dire(&format!("- Instructions : {}", jeux.join(", ")))?;
    if let Ok(chemins) = std::env::var("RUY_PATHS") {
        dire(&format!("- Calcul bridé : RUY_PATHS={chemins}"))?;
    }
    let phrases: Vec<String> = sons.iter().map(|son| format!("« {} » {} s", son.nom, n(son.duree()))).collect();
    dire(&format!("- Sons : {}", phrases.join(", ")))?;

    mesurer(&modele, &sons, &lectures, app, bref)
}

/// Charge le modèle, et passe toutes les phrases : d'abord ce qui est jugé, le reste ensuite.
fn mesurer(modele: &Path, sons: &[Son], lectures: &[(&str, String); 2], fils: usize, bref: bool) -> Result<()> {
    let depart = Instant::now();
    let moteur = moteur::Engine::load(modele, fils)?;
    let charge = depart.elapsed().as_secs_f64();
    dire(&format!("\n### {fils} fil(s) (le choix de l'app)\n\nModèle chargé en {} s.", n(charge)))?;
    dire("\nMoteur de calcul, selon CTranslate2 :\n")?;
    for dit in annonce() {
        dire(&format!("- {dit}"))?;
    }

    let [(_, premiers), (_, seconds)] = lectures;
    let courte = Reglage { images: Some(moteur::MAX_SECONDS * 100), ..Reglage::default() };
    let longue = serie(&moteur, sons, "première, entrée de 30 s", premiers, Reglage::default())?;
    verdict("Entrée de 30 s, celle de l'app", &longue)?;
    let courte = serie(&moteur, sons, "première, entrée de 13 s", premiers, courte)?;
    verdict("Entrée de 13 s", &courte)?;
    if bref {
        return Ok(());
    }
    let seconde = serie(&moteur, sons, "seconde, entrée de 30 s", seconds, Reglage::default())?;
    verdict("Avec la seconde lecture, 30 s puis 30 s", &ensemble(&longue, &seconde))?;
    verdict("Avec la seconde lecture, 13 s puis 30 s", &ensemble(&courte, &seconde))?;

    // Une fois de plus, en deux temps : l'écoute coûte autant pour toute phrase, l'écriture
    // suit la longueur du texte. De quoi estimer un texte d'une autre longueur.
    *REGLAGE.lock().unwrap() = Reglage { separe: true, ..Reglage::default() };
    let (mut ecoutes, mut ecriture, mut jetons) = (Vec::new(), Duration::ZERO, 0);
    for son in sons {
        moteur.transcribe(&son.valeurs, premiers)?;
        let releve = *RELEVE.lock().unwrap();
        ecoutes.push(releve.ecoute.as_secs_f64());
        ecriture += releve.ecriture;
        jetons += releve.jetons;
    }
    *REGLAGE.lock().unwrap() = Reglage::default();
    dire(&format!(
        "\nEn deux temps, première lecture : écoute {} s par phrase, écriture {} s par phrase pour {} jetons en moyenne.",
        n(mediane(&mut ecoutes)),
        n(ecriture.as_secs_f64() / sons.len() as f64),
        n(jetons as f64 / sons.len() as f64),
    ))?;
    if let Some(memoire) = machine::memoire() {
        dire(&format!("Mémoire du programme : {memoire} Mo."))?;
    }
    Ok(())
}

/// Ce que CTranslate2 vient de dire de son moteur de calcul, au chargement. S'il ne se lit pas,
/// la mesure vaut quand même : le banc le dit, et continue.
fn annonce() -> Vec<String> {
    let journal = std::env::var_os("JOURNAL_MOTEUR").context("JOURNAL_MOTEUR absent, passer par mesurer.sh");
    match journal.and_then(|journal| Ok(fs::read(journal)?)) {
        Err(erreur) => vec![format!("ATTENTION : non lu ({erreur:#})")],
        Ok(octets) => {
            let journal = String::from_utf8_lossy(&octets);
            let mut dites = trier(&journal);
            if !dites.iter().any(|dit| dit.contains("backend")) {
                let debut: String = journal.chars().take(500).collect();
                dites.push(format!("ATTENTION : moteur non dit. Début du journal : {debut:?}"));
            }
            dites
        }
    }
}

fn trier(journal: &str) -> Vec<String> {
    let utiles = ["CPU:", "Selected ISA", "Intel MKL", "backend", "Selected compute type"];
    let lignes = journal.lines().filter(|ligne| utiles.iter().any(|utile| ligne.contains(utile)));
    let mut dites: Vec<String> = Vec::new();
    for ligne in lignes {
        let dit = ligne.rsplit("[info]").next().unwrap_or(ligne).trim().trim_start_matches("- ").to_owned();
        if !dites.contains(&dit) {
            dites.push(dit);
        }
    }
    dites
}

/// Toutes les phrases avec ce réglage, écrites une à une.
fn serie(moteur: &moteur::Engine, sons: &[Son], nom: &str, indices: &str, reglage: Reglage) -> Result<Vec<Mesure>> {
    dire("")?;
    entete()?;
    *REGLAGE.lock().unwrap() = reglage;
    let mut mesures = Vec::new();
    for son in sons {
        let mesure = passer(moteur, son, indices)?;
        ligne(son, nom, &mesure)?;
        mesures.push(mesure);
    }
    *REGLAGE.lock().unwrap() = Reglage::default();
    Ok(mesures)
}

/// Les deux lectures de la même phrase, l'une après l'autre.
fn ensemble(premiere: &[Mesure], seconde: &[Mesure]) -> Vec<Mesure> {
    premiere
        .iter()
        .zip(seconde)
        .map(|(a, b)| Mesure {
            mediane: a.mediane + b.mediane,
            pire: a.pire + b.pire,
            jetons: b.jetons,
            texte: b.texte.clone(),
        })
        .collect()
}

/// Ce qu'attend celui qui parle.
fn verdict(quoi: &str, mesures: &[Mesure]) -> Result<()> {
    let mut medianes: Vec<f64> = mesures.iter().map(|m| m.mediane).collect();
    let milieu = PAUSE + mediane(&mut medianes);
    let pire = PAUSE + mesures.iter().map(|m| m.pire).fold(0.0, f64::max);
    dire(&format!(
        "\n**{quoi} : du dernier mot au texte**, silence de {} s compris, {} s en médiane, {} s au pire. \
         Le seuil de {} s est {}.",
        n(PAUSE),
        n(milieu),
        n(pire),
        n(CRAINTE),
        match (milieu > CRAINTE, pire > CRAINTE) {
            (true, _) => "dépassé",
            (false, true) => "tenu en médiane, dépassé au pire",
            (false, false) => "tenu",
        },
    ))
}

fn entete() -> Result<()> {
    dire("| Phrase | Lecture | Médiane (s) | Pire (s) | Caractères | Jetons | Texte |")?;
    dire("|---|---|--:|--:|--:|--:|---|")
}

fn ligne(son: &Son, lecture: &str, m: &Mesure) -> Result<()> {
    let texte = if m.texte.is_empty() { "(rien)".into() } else { m.texte.replace('|', "/").replace('\n', " / ") };
    dire(&format!(
        "| {} | {lecture} | {} | {} | {} | {} | {texte} |",
        son.nom,
        n(m.mediane),
        n(m.pire),
        m.texte.lines().next().map_or(0, |premier| premier.chars().count()),
        m.jetons,
    ))
}

/// Trois passages de suite. Le tout premier d'un modèle compte : l'app le paie aussi.
fn passer(moteur: &moteur::Engine, son: &Son, indices: &str) -> Result<Mesure> {
    let (mut temps, mut texte) = (Vec::new(), String::new());
    for _ in 0..PASSAGES {
        let depart = Instant::now();
        texte = moteur.transcribe(&son.valeurs, indices)?;
        temps.push(depart.elapsed().as_secs_f64());
    }
    let pire = temps.iter().copied().fold(0.0, f64::max);
    Ok(Mesure { mediane: mediane(&mut temps), pire, jetons: RELEVE.lock().unwrap().jetons, texte })
}

fn mediane(valeurs: &mut [f64]) -> f64 {
    valeurs.sort_by(f64::total_cmp);
    let milieu = valeurs.len() / 2;
    if valeurs.len().is_multiple_of(2) { (valeurs[milieu - 1] + valeurs[milieu]) / 2.0 } else { valeurs[milieu] }
}

fn lire_sons(dossier: &Path) -> Result<Vec<Son>> {
    let entrees =
        fs::read_dir(dossier).with_context(|| format!("dossier des sons illisible : {}", dossier.display()))?;
    let mut chemins: Vec<PathBuf> = entrees.map(|e| Ok(e?.path())).collect::<Result<_>>()?;
    chemins.retain(|chemin| chemin.extension().is_some_and(|e| e == "wav"));
    chemins.sort();
    ensure!(!chemins.is_empty(), "aucun son dans {}", dossier.display());
    chemins
        .iter()
        .map(|chemin| {
            let nom = chemin.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let valeurs = lire_wav(&fs::read(chemin)?).with_context(|| format!("son « {nom} »"))?;
            Ok(Son { nom, valeurs })
        })
        .collect()
}

/// Les échantillons d'un WAV mono, 16 kHz, 16 bits, qui porte bien une voix.
fn lire_wav(octets: &[u8]) -> Result<Vec<i16>> {
    ensure!(octets.len() > 12 && &octets[..4] == b"RIFF" && &octets[8..12] == b"WAVE", "ce n'est pas un WAV");
    let (mut reste, mut forme, mut valeurs) = (&octets[12..], None, None);
    while let Some((tete, suite)) = reste.split_at_checked(8) {
        let taille = u32::from_le_bytes([tete[4], tete[5], tete[6], tete[7]]) as usize;
        let corps = &suite[..taille.min(suite.len())];
        match &tete[..4] {
            b"fmt " if corps.len() >= 16 => {
                let court = |i: usize| u16::from_le_bytes([corps[i], corps[i + 1]]);
                let cadence = u32::from_le_bytes([corps[4], corps[5], corps[6], corps[7]]);
                forme = Some((court(2), cadence, court(14)));
            }
            b"data" => {
                valeurs = Some(corps.as_chunks::<2>().0.iter().map(|paire| i16::from_le_bytes(*paire)).collect())
            }
            _ => {}
        }
        // Un bloc impair est suivi d'un octet de bourrage.
        reste = suite.get(taille + taille % 2..).unwrap_or_default();
    }
    ensure!(forme == Some((1, moteur::RATE as u32, 16)), "ni mono, ni 16 kHz, ni 16 bits : {forme:?}");
    let valeurs: Vec<i16> = valeurs.context("aucun son dans le fichier")?;
    let duree = valeurs.len() as f64 / moteur::RATE as f64;
    ensure!(duree >= 0.3, "son vide ou trop court : {duree:.2} s");
    ensure!(duree <= moteur::MAX_SECONDS as f64, "son trop long : {duree:.2} s");
    let fort = valeurs.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
    ensure!(fort >= FAIBLE.unsigned_abs(), "son muet : son plus fort échantillon vaut {fort} sur 32768");
    Ok(valeurs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(cadence: u32, valeurs: &[i16]) -> Vec<u8> {
        let son: Vec<u8> = valeurs.iter().flat_map(|v| v.to_le_bytes()).collect();
        // Le bloc « fmt » de Windows fait 18 octets, et un bloc inconnu et impair peut suivre.
        let mut octets = b"RIFF\0\0\0\0WAVEfmt \x12\0\0\0\x01\0\x01\0".to_vec();
        octets.extend(cadence.to_le_bytes());
        octets.extend((cadence * 2).to_le_bytes());
        octets.extend([2, 0, 16, 0, 0, 0]);
        octets.extend(b"LIST\x03\0\0\0abc\0data");
        octets.extend((son.len() as u32).to_le_bytes());
        octets.extend(son);
        octets
    }

    /// Un son vide, muet, trop long ou d'un autre format arrête le banc.
    #[test]
    fn un_son_sans_voix_est_refuse() {
        assert_eq!(lire_wav(&wav(16_000, &[4000; 8000])).unwrap(), [4000; 8000]);
        for (octets, raison) in [
            (wav(16_000, &[]), "vide"),
            (wav(16_000, &[3; 8000]), "muet"),
            (wav(22_050, &[4000; 8000]), "16 kHz"),
            (wav(16_000, &[4000; 16_000 * 14]), "trop long"),
            (b"autre chose que du son".to_vec(), "WAV"),
        ] {
            let erreur = format!("{:#}", lire_wav(&octets).unwrap_err());
            assert!(erreur.contains(raison), "{erreur}");
        }
    }

    /// Le moteur se lit dans le journal de CTranslate2, une fois chaque ligne.
    #[test]
    fn le_moteur_se_lit_dans_le_journal() {
        let ligne =
            "[2026-12-24 11:19:00.000] [ctranslate2] [thread 1] [info]  - GEMM_S8 backend: Ruy (packed: false)\r\n";
        assert_eq!(trier(&format!("autre chose\n{ligne}{ligne}")), ["GEMM_S8 backend: Ruy (packed: false)"]);
    }

    #[test]
    fn la_mediane() {
        assert_eq!((mediane(&mut [3.0, 1.0, 2.0]), mediane(&mut [4.0, 1.0, 2.0, 3.0])), (2.0, 2.5));
    }
}
