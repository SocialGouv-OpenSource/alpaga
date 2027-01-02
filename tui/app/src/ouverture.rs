//! « f » : ouvrir une image ou un PDF reçu dans l'application du système (#1890), une
//! fois enregistré dans Téléchargements. Tout autre fichier est seulement enregistré,
//! et l'écran dit où.

use std::{fs::File, io::Read, path::Path, sync::Arc};

use alpaga_moteur::MatrixService;
use anyhow::{Context, Result};

#[derive(Clone, Copy, PartialEq)]
enum Famille {
    Image,
    Pdf,
}

impl Famille {
    /// D'après l'extension. Ni SVG ni texte : sous Linux, le navigateur peut les recevoir,
    /// et exécuter leur script. Ni bureautique : rien ne dit qu'un document a des macros.
    fn du_nom(chemin: &Path) -> Option<Self> {
        match chemin.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" => Some(Self::Image),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    /// D'après les premiers octets, que `xdg-open` peut croire plus que l'extension.
    fn du_contenu(debut: &[u8]) -> Option<Self> {
        let images: [&[u8]; 4] = [b"\x89PNG\r\n\x1a\n", b"\xff\xd8\xff", b"GIF87a", b"GIF89a"];
        let webp = debut.starts_with(b"RIFF") && debut.get(8..12) == Some(b"WEBP");
        if webp || images.iter().any(|signe| debut.starts_with(signe)) {
            Some(Self::Image)
        } else if debut.starts_with(b"%PDF-") {
            Some(Self::Pdf)
        } else {
            None
        }
    }
}

/// Les premiers octets d'un programme (Windows, Linux, Mac) ou d'un script : la phrase
/// le dit, au lieu de parler d'un contenu inattendu.
const PROGRAMMES: [&[u8]; 11] = [
    b"#!",
    b"MZ",
    b"\x7fELF",
    b"\xfe\xed\xfa\xce",
    b"\xfe\xed\xfa\xcf",
    b"\xce\xfa\xed\xfe",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
    b"\xca\xfe\xba\xbf",
    b"\xbe\xba\xfe\xca",
    b"\xbf\xba\xfe\xca",
];

/// Ce que l'écran dit ensuite.
#[derive(Debug, PartialEq)]
pub enum Suite {
    Ouvert(String),
    /// Enregistré seulement, et pourquoi.
    Garde(String),
}

/// Le nom annonce une image ou un PDF.
pub(crate) fn ouvrable(nom: &str) -> bool {
    Famille::du_nom(Path::new(nom)).is_some()
}

fn debut(chemin: &Path) -> Result<Vec<u8>> {
    let mut debut = Vec::new();
    File::open(chemin).and_then(|fichier| fichier.take(12).read_to_end(&mut debut)).context("fichier illisible")?;
    Ok(debut)
}

/// Ouvre un fichier déjà enregistré, si son nom et son contenu disent tous deux une
/// image, ou tous deux un PDF.
fn ouvrir(chemin: &Path, systeme: impl Fn(&str) -> Result<()>) -> Suite {
    let garde =
        |pourquoi: &str| Suite::Garde(format!("Enregistré, mais pas ouvert : {pourquoi}. {}", chemin.display()));
    let Some(famille) = Famille::du_nom(chemin) else {
        return garde("d’ici, seuls s’ouvrent les images et les PDF");
    };
    let ouvert = match debut(chemin) {
        Ok(debut) if PROGRAMMES.iter().any(|signe| debut.starts_with(signe)) => {
            return garde("malgré son nom, c’est un programme ou un script");
        }
        Ok(debut) if Famille::du_contenu(&debut) != Some(famille) => {
            return garde("son contenu n’est pas celui que son nom annonce");
        }
        Ok(_) => chemin.to_str().context("chemin illisible").and_then(systeme),
        Err(e) => Err(e),
    };
    match ouvert {
        Ok(()) => {
            let nom = chemin.file_name().unwrap_or_default().to_string_lossy();
            Suite::Ouvert(format!("Enregistré dans Téléchargements, et ouvert : {nom}"))
        }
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

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n suite";
    const PDF: &[u8] = b"%PDF-1.7 suite";

    #[test]
    fn une_image_ou_un_pdf_s_ouvre() {
        let fichiers: [(&str, &[u8]); 9] = [
            ("note.pdf", PDF),
            ("-a.PDF", PDF),
            ("plan (1).png", PNG),
            ("photo.jpg", b"\xff\xd8\xff\xe0 suite"),
            ("Photo.JPEG", b"\xff\xd8\xff\xe1 suite"),
            ("a.gif", b"GIF87a suite"),
            ("b.gif", b"GIF89a suite"),
            ("c.webp", b"RIFF\x10\0\0\0WEBPVP8 "),
            // Mal nommée, mais bien une image.
            ("capture.png", b"\xff\xd8\xff\xe0 suite"),
        ];
        for (nom, contenu) in fichiers {
            let (suite, partis) = essai(nom, contenu);
            assert_eq!(suite, Suite::Ouvert(format!("Enregistré dans Téléchargements, et ouvert : {nom}")));
            assert_eq!(partis.len(), 1, "{nom}");
        }
    }

    /// Même avec le contenu d'un PDF, un autre nom est seulement enregistré, et son chemin se lit.
    #[test]
    fn un_autre_fichier_est_seulement_enregistre() {
        let noms = [
            "outil.exe",
            "outil.sh",
            "outil.command",
            "outil.desktop",
            "page.html",
            "dessin.svg",
            "lien.webloc",
            "tout.zip",
            "note.txt",
            "notes.md",
            "budget.csv",
            "lettre.rtf",
            "lettre.docx",
            "budget.xlsx",
            "budget.xlsm",
            "plan.pptx",
            "lettre.odt",
            "budget.ods",
            "plan.odp",
            "lettre.doc",
            "son.mp3",
            "film.mp4",
            "photo.heic",
            "sans_extension",
            "note.pdf.exe",
            "note.pdf ",
            "pdf",
            ".pdf",
        ];
        for nom in noms {
            let (suite, partis) = essai(nom, PDF);
            let fin = format!("/{nom}");
            assert!(
                matches!(&suite, Suite::Garde(dit) if dit.contains("seuls s’ouvrent les images") && dit.ends_with(&fin)),
                "{suite:?}"
            );
            assert_eq!(partis, [""; 0], "{nom}");
        }
    }

    /// `xdg-open` confierait ces pages web au navigateur, d'après leur contenu.
    #[test]
    fn le_contenu_doit_suivre_le_nom() {
        let trompeurs: [(&str, &[u8]); 9] = [
            ("image.png", b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script/></svg>"),
            ("image.jpg", b"<?xml version=\"1.0\"?><svg/>"),
            ("note.pdf", b"<!DOCTYPE html><script></script>"),
            ("note.pdf", b"\xef\xbb\xbf <html>%PDF-1.7"),
            ("note.pdf", PNG),
            ("image.png", PDF),
            ("image.webp", b"RIFF\x10\0\0\0WAVEfmt "),
            ("image.webp", b"RIFF"),
            ("vide.pdf", b""),
        ];
        for (nom, contenu) in trompeurs {
            let (suite, partis) = essai(nom, contenu);
            assert!(matches!(&suite, Suite::Garde(dit) if dit.contains("son contenu n’est pas")), "{suite:?}");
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
        let chemin = std::env::temp_dir().join(format!("alpaga-tui-{}.pdf", random_hex(8).unwrap()));
        std::fs::write(&chemin, PDF).unwrap();
        let sans = ouvrir(&chemin, |_| Err(anyhow!("xdg-open introuvable")));
        std::fs::remove_file(&chemin).unwrap();
        assert!(matches!(&sans, Suite::Garde(dit) if dit.contains("pas ouvert : xdg-open introuvable")), "{sans:?}");
    }
}
