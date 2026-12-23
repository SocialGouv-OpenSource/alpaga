//! Les fichiers à joindre (#937) : le chemin tapé, collé ou glissé dans le
//! terminal, sa complétion par Tab, et le type du fichier.

use std::path::{Path, PathBuf};

/// Le fichier que désigne le texte. Un terminal colle un fichier glissé avec
/// des guillemets ou des « \ » devant les espaces, parfois en `file://` : le
/// texte tel quel d'abord, puis sans ces marques.
pub fn chemin(texte: &str) -> PathBuf {
    let texte = texte.trim();
    let tel_quel = depuis_le_dossier_personnel(texte);
    if tel_quel.exists() {
        return tel_quel;
    }
    if let Some(chemin) =
        url::Url::parse(texte).ok().filter(|u| u.scheme() == "file").and_then(|u| u.to_file_path().ok())
    {
        return chemin;
    }
    for guillemet in ['\'', '"'] {
        if let Some(nu) = texte.strip_prefix(guillemet).and_then(|t| t.strip_suffix(guillemet)) {
            return depuis_le_dossier_personnel(nu);
        }
    }
    let mut nu = String::with_capacity(texte.len());
    let mut lettres = texte.chars();
    while let Some(c) = lettres.next() {
        nu.push(if c == '\\' && cfg!(unix) { lettres.next().unwrap_or(c) } else { c });
    }
    depuis_le_dossier_personnel(&nu)
}

fn depuis_le_dossier_personnel(texte: &str) -> PathBuf {
    match (texte.strip_prefix("~/"), dirs::home_dir()) {
        (Some(reste), Some(dossier)) => dossier.join(reste),
        _ => PathBuf::from(texte),
    }
}

/// Tab : complète le dernier nom du chemin, jusqu'où les fichiers qui
/// commencent ainsi se ressemblent. Un dossier seul reçoit son « / ».
pub fn completer(texte: &str) -> String {
    let (dossier, debut) = texte.rsplit_once('/').map_or(("", texte), |(d, n)| (d, n));
    let avant = if texte.contains('/') { format!("{dossier}/") } else { String::new() };
    let lu = if avant.is_empty() { PathBuf::from(".") } else { depuis_le_dossier_personnel(&avant) };
    let Ok(entrees) = std::fs::read_dir(lu) else { return texte.to_owned() };
    let mut noms: Vec<String> = entrees
        .flatten()
        .filter_map(|e| {
            let nom = e.file_name().into_string().ok()?;
            // Un fichier caché ne se propose que si l'on tape son point.
            let voulu = nom.starts_with(debut) && (debut.starts_with('.') || !nom.starts_with('.'));
            voulu.then(|| if e.path().is_dir() { format!("{nom}/") } else { nom })
        })
        .collect();
    noms.sort();
    let Some(mut commun) = noms.first().cloned() else { return texte.to_owned() };
    for nom in &noms[1..] {
        while !nom.starts_with(&commun) {
            commun.pop();
        }
    }
    format!("{avant}{commun}")
}

/// Le type du fichier d'après son nom, comme le navigateur le donne à la page ;
/// vide s'il n'est pas connu. Le moteur vérifie lui-même les images et les
/// vidéos à leurs premiers octets (`uploads.rs`).
pub fn type_de(chemin: &Path) -> &'static str {
    let extension = chemin.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" | "heif" => "image/heic",
        "avif" => "image/avif",
        "tif" | "tiff" | "dng" => "image/tiff",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "xml" => "application/xml",
        "zip" => "application/zip",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dossier(PathBuf);

    impl Dossier {
        fn new(nom: &str) -> Self {
            let dossier = std::env::temp_dir().join(format!("alpaga-tui-fichiers-{nom}-{}", std::process::id()));
            std::fs::create_dir_all(&dossier).unwrap();
            Self(dossier)
        }
    }

    impl Drop for Dossier {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn chemins_colles() {
        let dossier = Dossier::new("chemins");
        let fichier = dossier.0.join("note de l'été.pdf");
        std::fs::write(&fichier, b"x").unwrap();
        let brut = fichier.to_string_lossy().into_owned();
        assert_eq!(chemin(&format!(" {brut} ")), fichier);
        assert_eq!(chemin(&format!("\"{brut}\"")), fichier);
        assert_eq!(chemin(url::Url::from_file_path(&fichier).unwrap().as_str()), fichier);
        #[cfg(unix)]
        assert_eq!(chemin(&brut.replace(' ', "\\ ").replace('\'', "\\'")), fichier);
        assert_eq!(chemin("~/rapport.pdf"), dirs::home_dir().unwrap().join("rapport.pdf"));
    }

    #[test]
    fn completion() {
        let dossier = Dossier::new("completion");
        for nom in ["rapport-1.pdf", "rapport-2.pdf", "note.md", ".cache"] {
            std::fs::write(dossier.0.join(nom), b"x").unwrap();
        }
        std::fs::create_dir_all(dossier.0.join("photos")).unwrap();
        let base = format!("{}/", dossier.0.to_string_lossy());
        assert_eq!(completer(&format!("{base}ra")), format!("{base}rapport-"));
        assert_eq!(completer(&format!("{base}rapport-2")), format!("{base}rapport-2.pdf"));
        assert_eq!(completer(&format!("{base}ph")), format!("{base}photos/"));
        assert_eq!(completer(&format!("{base}absent")), format!("{base}absent"));
        assert_eq!(completer(&format!("{base}.c")), format!("{base}.cache"));
    }

    #[test]
    fn types_d_apres_le_nom() {
        assert_eq!(type_de(Path::new("Photo.JPG")), "image/jpeg");
        assert_eq!(type_de(Path::new("sans-extension")), "");
    }
}
