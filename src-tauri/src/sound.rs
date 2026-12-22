//! Son des bannières, sur l'ordinateur (#993).
//!
//! La page joue le son, et la bannière du système reste muette : sans cela, il
//! s'entendrait deux fois. Un bureau ne joue pas toujours le son qu'une bannière
//! demande. Cinnamon l'ignore, et ne joue le sien que s'il est activé dans ses
//! réglages, ce que Linux Mint ne fait pas d'origine ; il annonce pourtant qu'il
//! sait jouer un son. Seul un son joué par Alpaga s'entend donc partout.
//!
//! Sans son choisi, la page joue le son d'Alpaga, qu'elle fabrique elle-même
//! (`src/lib/notifySound.ts`). Un son choisi par la personne est copié dans le
//! dossier des réglages de l'app, sous un nom fixe ; son nom d'origine et son
//! type restent dans `preferences.json`.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::texte::is_direction_control;

/// Volume par défaut, sur 100.
pub const DEFAULT_VOLUME: u8 = 80;
/// Taille maximale d'un son choisi : quelques secondes suffisent à un son de
/// notification. La page dit la même limite (`MAX_SOUND_BYTES`).
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
/// Longueur maximale du nom montré dans les réglages, en caractères.
const MAX_NAME: usize = 100;
/// Le fichier du son choisi, dans le dossier des réglages.
const FILE: &str = "notification-sound";
/// Le fichier en cours d'écriture : un son à moitié écrit ne remplace jamais
/// le précédent.
const PARTIAL: &str = "notification-sound.partial";

/// Le son choisi : son nom, montré dans les réglages, et son type, dont la page
/// a besoin pour le lire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    pub name: String,
    #[serde(rename = "type")]
    pub mime: String,
}

/// Ce que la page reçoit pour jouer le son d'une bannière : le volume, et le
/// type du son choisi (`None` : le son d'Alpaga).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cue {
    pub volume: u8,
    pub custom: Option<String>,
}

/// Vérifie un son choisi par la personne, et rend ce qui en est gardé : un nom
/// lisible et le type. La page a déjà vérifié qu'elle sait le lire ; ici, ce
/// que le moteur garde sur le disque.
pub fn check(name: &str, mime: &str, bytes: &[u8]) -> Result<Chosen> {
    if bytes.is_empty() {
        bail!("Ce fichier est vide.");
    }
    if bytes.len() > MAX_BYTES {
        bail!("Ce fichier dépasse 2\u{a0}Mo\u{a0}: choisissez un son plus court.");
    }
    // Le type que donne le navigateur (`File.type`) : « audio/ » et un sous-type,
    // sans paramètre.
    let mime = mime.to_ascii_lowercase();
    let subtype = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    if mime.len() > 100 || !mime.strip_prefix("audio/").is_some_and(subtype) {
        bail!("Ce fichier n’est pas un son.");
    }
    Ok(Chosen { name: readable_name(name), mime })
}

/// Le nom du fichier, sur une ligne, sans caractère de contrôle ni du sens
/// d'écriture, coupé s'il est long. Sans rien de lisible : « Son choisi ».
fn readable_name(name: &str) -> String {
    let name: String = name.chars().filter(|&c| !c.is_control() && !is_direction_control(c)).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = if name.chars().count() > MAX_NAME {
        format!("{}…", name.chars().take(MAX_NAME - 1).collect::<String>())
    } else {
        name
    };
    if crate::notifications::readable(&name) { name } else { "Son choisi".to_owned() }
}

/// Le fichier du son choisi, dans le dossier des réglages `dir`.
pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// Range le son choisi, à la place du précédent.
pub fn write(dir: &Path, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("dossier des réglages {}", dir.display()))?;
    let partial = dir.join(PARTIAL);
    fs::write(&partial, bytes).with_context(|| format!("écriture de {}", partial.display()))?;
    let path = path(dir);
    fs::rename(&partial, &path).with_context(|| format!("remplacement de {}", path.display()))
}

/// Les octets du son choisi.
pub fn read(dir: &Path) -> Result<Vec<u8>> {
    let path = path(dir);
    fs::read(&path).with_context(|| format!("le son choisi ne se lit pas ({})", path.display()))
}

/// Retire le son choisi : la page revient au son d'Alpaga. Déjà absent : rien
/// à faire.
pub fn remove(dir: &Path) -> Result<()> {
    let path = path(dir);
    match fs::remove_file(&path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e).with_context(|| format!("retrait de {}", path.display())),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un dossier propre à l'essai, sous le dossier temporaire du système ;
    /// il est laissé au système.
    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("alpaga-son-{}", crate::storage::random_hex(8).expect("hasard")));
        assert!(!dir.exists(), "dossier d'essai déjà là : {}", dir.display());
        dir
    }

    #[test]
    fn un_son_est_garde_avec_son_nom_et_son_type() {
        let chosen = check("  Cloche\u{202e}  douce.ogg\n", "Audio/OGG", b"OggS").unwrap();
        assert_eq!(chosen, Chosen { name: "Cloche douce.ogg".to_owned(), mime: "audio/ogg".to_owned() });
        assert_eq!(check("a.flac", "audio/x-flac", b"x").unwrap().mime, "audio/x-flac");
        // Un nom fait de blancs et d'invisibles.
        assert_eq!(check("\u{200b} \u{202e}", "audio/wav", b"x").unwrap().name, "Son choisi");
        // Un nom très long est coupé.
        let long = check(&"a".repeat(300), "audio/wav", b"x").unwrap().name;
        assert_eq!(long.chars().count(), MAX_NAME);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn un_fichier_vide_trop_gros_ou_qui_n_est_pas_un_son_est_refuse() {
        let refused = |name: &str, mime: &str, bytes: &[u8]| check(name, mime, bytes).unwrap_err().to_string();
        assert_eq!(refused("a.wav", "audio/wav", b""), "Ce fichier est vide.");
        assert_eq!(
            refused("a.wav", "audio/wav", &vec![0; MAX_BYTES + 1]),
            "Ce fichier dépasse 2\u{a0}Mo\u{a0}: choisissez un son plus court."
        );
        assert!(check("a.wav", "audio/wav", &vec![0; MAX_BYTES]).is_ok(), "2 Mo tout juste");
        for mime in [
            "",
            "video/mp4",
            "audio/",
            "audio",
            "text/plain",
            "audio/x\"y",
            "audio/ogg\n",
            " audio/ogg",
            "audio/mpeg; x=1",
        ] {
            assert_eq!(refused("a", mime, b"x"), "Ce fichier n’est pas un son.", "{mime:?}");
        }
    }

    #[test]
    fn le_son_choisi_se_range_se_relit_et_se_retire() {
        let dir = scratch().join("reglages");
        assert!(read(&dir).is_err(), "rien avant le premier choix");
        write(&dir, b"premier").unwrap();
        assert_eq!(read(&dir).unwrap(), b"premier");
        write(&dir, b"second").unwrap();
        assert_eq!(read(&dir).unwrap(), b"second");
        assert!(!dir.join(PARTIAL).exists(), "le fichier en cours d'écriture ne reste pas");
        remove(&dir).unwrap();
        assert!(!path(&dir).exists());
        let error = format!("{:#}", read(&dir).unwrap_err());
        assert!(error.starts_with("le son choisi ne se lit pas"), "{error}");
        // Déjà retiré : rien à faire.
        remove(&dir).unwrap();
    }
}
