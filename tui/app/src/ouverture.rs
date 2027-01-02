//! « f » : ouvrir une pièce jointe dans l'application du système (#1890), une fois
//! enregistrée dans Téléchargements. Seuls s'ouvrent les genres de fichiers listés
//! ici : un programme, un script, une archive ou un document à macros est enregistré,
//! rien de plus.

use std::{fs::File, io::Read, path::Path, sync::Arc};

use alpaga_moteur::MatrixService;
use anyhow::{Context, Result};

/// Ce qui se lit sans rien exécuter. Ni HTML ni SVG, qui peuvent porter un script.
/// Ni les anciens formats d'Office (doc, xls, ppt) : leur nom ne dit pas s'ils ont des macros.
const OUVRABLES: [&str; 35] = [
    "pdf", "txt", "md", "log", "csv", "rtf", "docx", "xlsx", "pptx", "odt", "ods", "odp", // documents
    "png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff", // images
    "mp3", "m4a", "aac", "ogg", "oga", "opus", "wav", "flac", "mp4", "m4v", "mov", "webm", // sons et vidéos
];

/// Les premiers octets d'un programme (Windows, Linux, Mac) ou d'un script.
const PROGRAMMES: [&[u8]; 8] = [
    b"#!",
    b"MZ",
    b"\x7fELF",
    b"\xfe\xed\xfa\xce",
    b"\xfe\xed\xfa\xcf",
    b"\xce\xfa\xed\xfe",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
];

/// Ce que l'écran dit ensuite.
#[derive(Debug, PartialEq)]
pub enum Suite {
    Ouvert(String),
    /// Enregistré seulement, et pourquoi.
    Garde(String),
}

fn ouvrable(chemin: &Path) -> bool {
    let genre = chemin.extension().and_then(|genre| genre.to_str()).unwrap_or_default().to_ascii_lowercase();
    OUVRABLES.contains(&genre.as_str())
}

/// Le contenu est celui d'un programme, quel que soit son nom.
fn est_un_programme(chemin: &Path) -> Result<bool> {
    let mut debut = Vec::new();
    File::open(chemin).and_then(|fichier| fichier.take(4).read_to_end(&mut debut)).context("fichier illisible")?;
    Ok(PROGRAMMES.iter().any(|signe| debut.starts_with(signe)))
}

/// Ouvre un fichier déjà enregistré, s'il ne peut rien exécuter.
fn ouvrir(chemin: &Path, systeme: impl Fn(&str) -> Result<()>) -> Suite {
    let nom = chemin.file_name().unwrap_or_default().to_string_lossy();
    let garde = |pourquoi: &str| {
        Suite::Garde(format!("Enregistré, mais pas ouvert : {pourquoi}. Dans Téléchargements : {nom}"))
    };
    if !ouvrable(chemin) {
        return garde("d’ici, seuls s’ouvrent les documents courants, les images, les sons et les vidéos");
    }
    let ouvert = match est_un_programme(chemin) {
        Ok(true) => return garde("malgré son nom, c’est un programme ou un script"),
        Ok(false) => chemin.to_str().context("chemin illisible").and_then(systeme),
        Err(e) => Err(e),
    };
    match ouvert {
        Ok(()) => Suite::Ouvert(format!("Enregistré dans Téléchargements, et ouvert : {nom}")),
        Err(e) => garde(&e.to_string()),
    }
}

/// Enregistre la pièce jointe d'un message, après le feu vert de l'antivirus que le
/// moteur demande toujours, puis l'ouvre.
pub async fn enregistrer_et_ouvrir(service: Arc<MatrixService>, event_id: String) -> Result<Suite> {
    let nom = service.media_save(event_id).await?;
    let chemin = crate::hote::telechargements()?.join(nom);
    Ok(tokio::task::spawn_blocking(move || ouvrir(&chemin, crate::hote::ouvrir_un_fichier)).await?)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use alpaga_moteur::storage::random_hex;
    use anyhow::anyhow;

    use super::*;

    /// Ce que dit l'ouverture d'un fichier, et ce qui part vraiment au système.
    fn essai(nom: &str, contenu: &[u8]) -> (Suite, Vec<String>) {
        let dossier = std::env::temp_dir().join(format!("alpaga-tui-ouvrir-{}", random_hex(8).unwrap()));
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join(nom);
        std::fs::write(&chemin, contenu).unwrap();
        let partis = RefCell::new(Vec::new());
        let suite = ouvrir(&chemin, |cible| {
            partis.borrow_mut().push(cible.to_owned());
            Ok(())
        });
        std::fs::remove_dir_all(&dossier).unwrap();
        let attendu = chemin.to_str().unwrap();
        assert!(partis.borrow().iter().all(|parti| parti == attendu));
        (suite, partis.into_inner())
    }

    #[test]
    fn un_document_s_ouvre() {
        for nom in ["note.pdf", "Photo.JPG", "rapport (1).docx", "vide.txt", "-a.pdf"] {
            let contenu: &[u8] = if nom == "vide.txt" { b"" } else { b"%PDF-1.7" };
            let (suite, partis) = essai(nom, contenu);
            assert_eq!(suite, Suite::Ouvert(format!("Enregistré dans Téléchargements, et ouvert : {nom}")));
            assert_eq!(partis.len(), 1, "{nom}");
        }
    }

    /// Ni par son nom, ni par son contenu : rien ne part au système.
    #[test]
    fn un_programme_ne_s_ouvre_jamais() {
        let noms = [
            "outil.exe",
            "outil.sh",
            "outil.command",
            "outil.app",
            "outil.py",
            "outil.desktop",
            "outil.jar",
            "outil.js",
            "page.html",
            "dessin.svg",
            "lien.webloc",
            "lien.url",
            "disque.dmg",
            "paquet.pkg",
            "paquet.deb",
            "tout.zip",
            "budget.xlsm",
            "budget.xls",
            "sans_extension",
            "note.pdf.exe",
            "note.pdf ",
            "pdf",
            ".pdf",
        ];
        for nom in noms {
            let (suite, partis) = essai(nom, b"x");
            assert!(
                matches!(&suite, Suite::Garde(dit) if dit.contains("seuls s’ouvrent") && dit.ends_with(nom)),
                "{suite:?}"
            );
            assert_eq!(partis, [""; 0], "{nom}");
        }
        for contenu in PROGRAMMES {
            let (suite, partis) = essai("facture.pdf", &[contenu, b" suite"].concat());
            assert!(matches!(&suite, Suite::Garde(dit) if dit.contains("un programme ou un script")), "{suite:?}");
            assert_eq!(partis, [""; 0], "{contenu:?}");
        }
    }

    #[test]
    fn une_ouverture_ratee_se_dit() {
        let absent = ouvrir(Path::new("/absent/note.pdf"), |_| panic!("rien à ouvrir"));
        assert!(matches!(&absent, Suite::Garde(dit) if dit.contains("fichier illisible")), "{absent:?}");
        let chemin = std::env::temp_dir().join(format!("alpaga-tui-{}.txt", random_hex(8).unwrap()));
        std::fs::write(&chemin, b"x").unwrap();
        let sans = ouvrir(&chemin, |_| Err(anyhow!("xdg-open introuvable")));
        std::fs::remove_file(&chemin).unwrap();
        assert!(matches!(&sans, Suite::Garde(dit) if dit.contains("pas ouvert : xdg-open introuvable")), "{sans:?}");
    }
}
