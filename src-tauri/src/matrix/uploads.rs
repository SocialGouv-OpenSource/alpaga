//! Fichiers joints envoyés depuis la zone de saisie (#146).
//!
//! La page donne les octets du fichier et sa description. Le moteur compare la
//! taille à la limite du serveur (`m.upload.size`), puis envoie le fichier par
//! la timeline, en événement à part : dans le fil quand la zone de saisie est
//! celle d'un fil, et chiffré dans un salon chiffré (le SDK chiffre le fichier
//! avant de le téléverser). L'envoi est direct, hors de la file d'envoi : un
//! fichier refusé ne bloque pas les messages qui suivent. L'avancée part vers
//! la page (`upload-progress`) ; le fichier ne passe jamais par le disque.
//!
//! Seules les images dont la page montre un aperçu (PNG, JPEG, GIF, WebP)
//! partent en image (`m.image`), sans leurs métadonnées (`photos.rs`, #365).
//! Leur format se lit à leurs premiers octets, pas au type annoncé par le
//! navigateur, qui vient du nom du fichier (#370). Les autres, un SVG par
//! exemple, partent en fichier quelconque (`m.file`) : un SVG peut contenir
//! du script, et d'autres clients l'ouvriraient comme un document. Une photo
//! HEIC part ainsi en fichier, mais sans ses métadonnées elle aussi, et une
//! vidéo MOV ou MP4 sans sa position (`videos.rs`, #400).
//!
//! Une photo ou une vidéo que le moteur n'a pas pu nettoyer de sa position ne
//! part pas d'elle-même (#450) : fichier abîmé, format qu'il ne sait pas lire
//! (TIFF, DNG, CR3, AVI, WebM…) ou piste de télémétrie (GoPro, DJI). Sans rien
//! téléverser, `send_file` rend `Uncleaned`, et la page demande à l'agent : le
//! fichier ne part qu'avec son accord (`send_uncleaned`).
//!
//! Le nom du fichier part sans caractère de contrôle ni de mise en forme
//! invisible, remplacés par « _ » (`antivirus::visible_name`, #371) : venu du
//! disque, `facture` + U+202E + `fdp.exe` s'afficherait « factureexe.pdf »
//! chez les destinataires.

use std::{future::IntoFuture, sync::Arc, time::Duration};

use anyhow::{Context, Result, anyhow};
use matrix_sdk::{
    attachment::{AttachmentInfo, BaseAudioInfo, BaseFileInfo, BaseImageInfo, BaseVideoInfo},
    ruma::UInt,
};
use matrix_sdk_ui::timeline::{AttachmentConfig, AttachmentSource};
use serde::{Deserialize, Serialize};

use super::{MatrixService, antivirus, photos, sending, videos};

/// Images envoyées comme telles : celles dont la page montre un aperçu
/// (`PREVIEWABLE`, `src/lib/uploads.ts`).
const IMAGE_TYPES: &[&str] = &["image/png", "image/jpeg", "image/gif", "image/webp"];

/// Type sous lequel le fichier part : pour une image, son format, lu à ses
/// premiers octets (`photos::image_type`, #370) ; sinon, le type annoncé par
/// le navigateur. Le SDK en déduit la sorte de message. Partent en fichier
/// quelconque : une image hors de `IMAGE_TYPES` (HEIC…), un fichier annoncé
/// comme image sans en être une, et un type inconnu.
fn sent_type<'a>(format: Option<&'static str>, declared: &'a str) -> &'a str {
    match format {
        Some(image) if IMAGE_TYPES.contains(&image) => image,
        Some(_) => "application/octet-stream",
        None if declared.is_empty() || declared.starts_with("image/") => "application/octet-stream",
        None => declared,
    }
}

/// Fichier à envoyer, décrit par la page.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    /// Identifiant donné par la page, repris dans l'avancée de l'envoi.
    pub id: String,
    pub room_id: String,
    pub thread_root: Option<String>,
    pub name: String,
    /// Type MIME donné par le navigateur ; vide quand il ne le connaît pas.
    pub mimetype: String,
    /// Dimensions d'une image, lues par la page.
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// L'agent a choisi d'envoyer quand même une photo ou une vidéo que le
    /// moteur n'a pas pu nettoyer de sa position (#450).
    #[serde(default)]
    pub send_uncleaned: bool,
    /// Message vocal enregistré dans Alpaga (#964) : il part comme ceux de
    /// Tchap et d'Element, avec sa durée et son onde.
    #[serde(default)]
    pub voice: Option<Voice>,
}

/// Ce que la page sait d'un message vocal qu'elle a enregistré (#964).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    /// Durée, en millisecondes.
    pub duration: u64,
    /// L'onde, de 0 à 1 : au plus `WAVEFORM_POINTS` points, les suivants sont ignorés.
    #[serde(default)]
    pub waveform: Vec<f32>,
}

/// Points de l'onde d'un message vocal, comme Element.
const WAVEFORM_POINTS: usize = 100;

/// Issue d'un envoi, pour la page.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SendOutcome {
    /// Le fichier est parti.
    Sent,
    /// Photo ou vidéo que le moteur n'a pas pu nettoyer de sa position : rien
    /// n'est parti, et la page demande à l'agent s'il l'envoie quand même.
    Uncleaned,
}

/// Le fichier, prêt à partir ou non.
#[derive(Debug, PartialEq, Eq)]
enum Cleaning {
    /// Nettoyé de ses métadonnées, ou sans position à craindre : il part.
    Ready(Vec<u8>),
    /// Photo ou vidéo qui garde peut-être sa position. Ses octets, nettoyés
    /// autant que possible, ne partent qu'avec l'accord de l'agent (#450).
    Uncleaned(Vec<u8>),
}

/// Le fichier nettoyé de sa position : une photo sans ses métadonnées (#365,
/// #370), une vidéo sans sa position ni son appareil (#400).
fn cleaning(declared: &str, format: Option<&'static str>, bytes: Vec<u8>) -> Cleaning {
    match format {
        Some(format) => match photos::cleaned(format, &bytes) {
            Some(cleaned) => Cleaning::Ready(cleaned),
            None => Cleaning::Uncleaned(bytes),
        },
        None if videos::video_type(&bytes).is_some() => match videos::cleaned(&bytes) {
            // Une piste de télémétrie garde sa position, minutée avec les images.
            Some(cleaned) if videos::has_telemetry(&bytes) => Cleaning::Uncleaned(cleaned),
            Some(cleaned) => Cleaning::Ready(cleaned),
            None => Cleaning::Uncleaned(bytes),
        },
        None if may_hold_position(declared, &bytes) => Cleaning::Uncleaned(bytes),
        None => Cleaning::Ready(bytes),
    }
}

/// Photo ou vidéo que le moteur ne sait pas nettoyer, et qui peut porter une
/// position : TIFF et photos brutes qui en dérivent (DNG, CR2, NEF, ARW, ORF,
/// RW2…) ou non (RAF de Fujifilm, X3F de Sigma, CRW de Canon, MRW de
/// Minolta), conteneur ISOBMFF d'une autre marque (CR3 de Canon…), AVI,
/// Matroska et WebM ; ou fichier que le navigateur annonce comme photo ou
/// vidéo. Une photo brute arrive souvent sans type : sa signature suffit
/// (#459). Le SVG, le BMP et les icônes ne portent pas de position.
fn may_hold_position(declared: &str, bytes: &[u8]) -> bool {
    const MAGIC: &[&[u8]] = &[
        // TIFF, BigTIFF, et les photos brutes qui en dérivent (ORF, RW2…).
        b"II*\0",
        b"MM\0*",
        b"II+\0",
        b"MM\0+",
        b"IIRO",
        b"IIRS",
        b"MMOR",
        b"IIU\0",
        // Photos brutes sans en-tête TIFF : RAF, X3F, MRW (#459).
        b"FUJIFILMCCD-RAW",
        b"FOVb",
        b"\0MRM",
        // Matroska et WebM.
        b"\x1A\x45\xDF\xA3",
    ];
    // CRW de Canon : sa signature suit l'ordre des octets et la taille de l'en-tête.
    let crw = bytes.get(6..14) == Some(b"HEAPCCDR".as_slice());
    let isobmff = bytes.get(4..8) == Some(b"ftyp".as_slice());
    let avi = bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"AVI ".as_slice());
    let drawing = matches!(declared, "image/svg+xml" | "image/bmp" | "image/x-icon" | "image/vnd.microsoft.icon");
    MAGIC.iter().any(|magic| bytes.starts_with(magic))
        || crw
        || isobmff
        || avi
        || declared.starts_with("video/")
        || (declared.starts_with("image/") && !drawing)
}

/// Avancée d'un envoi, pour la page.
#[derive(Debug, Serialize)]
struct Progress<'a> {
    id: &'a str,
    percent: u8,
}

impl MatrixService {
    /// Plus grande pièce jointe que le serveur accepte, en octets.
    pub async fn upload_limit(&self) -> Result<u64> {
        let client = self.client().await?;
        let limit = client.load_or_fetch_max_upload_size().await.context("limite des pièces jointes du serveur")?;
        Ok(limit.into())
    }

    /// Envoie un fichier joint dans le canal ou le fil. Une photo ou une vidéo
    /// qui garde peut-être sa position ne part qu'avec l'accord de l'agent
    /// (#450) : sans lui, rien n'est téléversé.
    pub async fn send_file(self: Arc<Self>, upload: Upload, bytes: Vec<u8>) -> Result<SendOutcome> {
        let limit = self.upload_limit().await?;
        if bytes.len() as u64 > limit {
            return Err(anyhow!("fichier trop volumineux\u{a0}: {} octets, pour {limit} au plus", bytes.len()));
        }
        let format = photos::image_type(&bytes);
        let mimetype = sent_type(format, &upload.mimetype);
        let bytes = match cleaning(&upload.mimetype, format, bytes) {
            Cleaning::Ready(bytes) => bytes,
            Cleaning::Uncleaned(bytes) if upload.send_uncleaned => {
                tracing::warn!("photo ou vidéo pas nettoyée de sa position : envoyée à la demande de l'agent");
                bytes
            }
            Cleaning::Uncleaned(_) => {
                tracing::warn!("photo ou vidéo pas nettoyée de sa position : la page demande avant de l'envoyer");
                return Ok(SendOutcome::Uncleaned);
            }
        };
        let timeline = self.timeline(&upload.room_id, upload.thread_root.as_deref()).await?;
        // `m.mentions` vide (#1843) : un nom de fichier ne prévient personne.
        let mentions = Some(matrix_sdk::ruma::events::Mentions::new());
        let info = Some(info(mimetype, &upload, bytes.len()));
        let config = AttachmentConfig { info, mentions, ..Default::default() };
        sending::wake(timeline.room());
        let source = AttachmentSource::Data { bytes, filename: antivirus::visible_name(&upload.name) };
        // Le type est celui qu'attend le SDK : `mimetype` s'y lit, sinon fichier quelconque.
        let mime = mimetype.parse().or_else(|_| "application/octet-stream".parse()).context("type du fichier")?;
        let send = timeline.send_attachment(source, mime, config);
        let mut progress = send.subscribe_to_send_progress();
        let sending = send.into_future();
        tokio::pin!(sending);
        let mut last = None;
        let result = loop {
            tokio::select! {
                result = &mut sending => break result,
                Some(step) = progress.next() => {
                    let percent = percent(step.current, step.total);
                    if last != Some(percent) {
                        last = Some(percent);
                        let _ = self.app.emit("upload-progress", Progress { id: &upload.id, percent });
                    }
                }
            }
        };
        result.context("fichier refusé par le serveur")?;
        // La dernière avancée part toujours : un petit fichier peut être parti
        // avant que le SDK en donne une seule.
        if last != Some(100) {
            let _ = self.app.emit("upload-progress", Progress { id: &upload.id, percent: 100 });
        }
        if let Some(root) = &upload.thread_root {
            self.wrote_in_thread(&upload.room_id, root);
        }
        Ok(SendOutcome::Sent)
    }
}

/// Description du fichier dans l'événement : sa taille, et les dimensions d'une image.
fn info(mimetype: &str, upload: &Upload, size: usize) -> AttachmentInfo {
    let size = UInt::try_from(size).ok();
    let dimension = |value: Option<u32>| value.map(UInt::from);
    match mimetype.split('/').next() {
        Some("image") => AttachmentInfo::Image(BaseImageInfo {
            width: dimension(upload.width),
            height: dimension(upload.height),
            size,
            blurhash: None,
            is_animated: None,
        }),
        Some("video") => {
            AttachmentInfo::Video(BaseVideoInfo { duration: None, width: None, height: None, size, blurhash: None })
        }
        // Un message vocal (#964) : le SDK y ajoute `org.matrix.msc3245.voice` et la durée
        // avec l'onde (`org.matrix.msc1767.audio`), que Tchap et Element lisent.
        Some("audio") => match &upload.voice {
            Some(voice) => AttachmentInfo::Voice(BaseAudioInfo {
                duration: Some(Duration::from_millis(voice.duration)),
                size,
                waveform: Some(voice.waveform.iter().take(WAVEFORM_POINTS).copied().collect()),
            }),
            None => AttachmentInfo::Audio(BaseAudioInfo { duration: None, size, waveform: None }),
        },
        _ => AttachmentInfo::File(BaseFileInfo { size }),
    }
}

/// Part envoyée, de 0 à 100.
fn percent(current: usize, total: usize) -> u8 {
    if total == 0 {
        return 0;
    }
    (current.min(total) as u64 * 100 / total as u64) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_in_whole_percents() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(0, 200), 0);
        assert_eq!(percent(1, 200), 0);
        assert_eq!(percent(128, 200), 64);
        assert_eq!(percent(200, 200), 100);
        assert_eq!(percent(300, 200), 100);
    }

    #[test]
    fn only_previewable_images_are_sent_as_images() {
        for image in ["image/png", "image/jpeg", "image/gif", "image/webp"] {
            assert_eq!(sent_type(Some(image), image), image);
        }
        // Le format lu l'emporte sur le type annoncé : une photo JPEG nommée « .png » (#370).
        assert_eq!(sent_type(Some("image/jpeg"), "image/png"), "image/jpeg");
        // HEIC : la page n'en montre pas d'aperçu.
        assert_eq!(sent_type(Some("image/heic"), "image/heic"), "application/octet-stream");
        // Annoncé comme image sans en être une connue : SVG, TIFF, fichier renommé ; type inconnu.
        for declared in ["image/svg+xml", "image/tiff", "image/png", ""] {
            assert_eq!(sent_type(None, declared), "application/octet-stream", "{declared}");
        }
        assert_eq!(sent_type(None, "application/pdf"), "application/pdf");
        assert_eq!(sent_type(None, "video/mp4"), "video/mp4");
    }

    /// Ce qui part sans question, et ce qui garde peut-être sa position (#450).
    #[test]
    fn photos_et_videos_impossibles_a_nettoyer() {
        let ready = |declared: &str, bytes: &[u8]| {
            matches!(cleaning(declared, photos::image_type(bytes), bytes.to_vec()), Cleaning::Ready(_))
        };
        // Sans position à craindre : un document, un dessin, un son, un texte.
        assert!(ready("application/pdf", b"%PDF-1.7 GPS48N"));
        assert!(ready("image/svg+xml", b"<svg/>"));
        assert!(ready("audio/mpeg", b"ID3\x04\0\0\0\0\0\0"));
        assert!(ready("", b"texte"));
        // Une photo et une vidéo que le moteur sait nettoyer.
        assert!(ready("image/png", b"\x89PNG\r\n\x1a\n\0\0\0\0IEND\xae\x42\x60\x82"));
        assert!(ready("video/quicktime", b"\0\0\0\x14ftypqt  \0\0\0\0qt  "));
        // Photos brutes, vidéos d'autres formats, photo abîmée, fichier annoncé
        // comme photo ou vidéo sans en être une connue : la page demandera.
        for (declared, bytes) in [
            ("image/x-adobe-dng", b"II*\0\x08\0\0\0".as_slice()),
            ("", b"MM\0*\0\0\0\x08".as_slice()),
            ("image/x-canon-cr3", b"\0\0\0\x18ftypcrx \0\0\0\x01crx isom".as_slice()),
            // Photos brutes sans en-tête TIFF, souvent sans type (#459).
            ("", b"FUJIFILMCCD-RAW 0201FF383501".as_slice()),
            ("", b"FOVb\0\0\x02\0".as_slice()),
            ("", b"II\x1a\0\0\0HEAPCCDR".as_slice()),
            ("", b"\0MRM\0\0\0\x08".as_slice()),
            ("", b"MMOR\0\0\0\x08".as_slice()),
            ("video/x-msvideo", b"RIFF\x10\0\0\0AVI LIST".as_slice()),
            ("", b"\x1A\x45\xDF\xA3\x9f".as_slice()),
            ("image/png", b"\x89PNG\r\n\x1a\n".as_slice()),
            ("image/png", b"pas une image".as_slice()),
            ("video/mp4", b"pas une video".as_slice()),
        ] {
            assert!(!ready(declared, bytes), "{declared} : {}", String::from_utf8_lossy(bytes));
        }
    }

    #[test]
    fn images_keep_their_dimensions() {
        let upload = Upload {
            id: "1".into(),
            room_id: "!salon:example.org".into(),
            thread_root: None,
            name: "plan.png".into(),
            mimetype: "image/png".into(),
            width: Some(1200),
            height: Some(540),
            send_uncleaned: false,
            voice: None,
        };
        let AttachmentInfo::Image(image) = info("image/png", &upload, 86_000) else { panic!("image attendue") };
        assert_eq!(
            (image.width, image.height, image.size),
            (Some(1200u32.into()), Some(540u32.into()), Some(86_000u32.into()))
        );
        let AttachmentInfo::File(file) = info("application/pdf", &upload, 10) else { panic!("fichier attendu") };
        assert_eq!(file.size, Some(10u32.into()));
    }

    #[test]
    fn un_message_vocal_part_avec_sa_duree_et_son_onde() {
        let upload = Upload {
            id: "1".into(),
            room_id: "!salon:example.org".into(),
            thread_root: None,
            name: "Message vocal.ogg".into(),
            mimetype: "audio/ogg".into(),
            width: None,
            height: None,
            send_uncleaned: false,
            voice: Some(Voice { duration: 4_200, waveform: vec![0.5; 150] }),
        };
        let AttachmentInfo::Voice(voice) = info("audio/ogg", &upload, 12_000) else { panic!("message vocal attendu") };
        assert_eq!(voice.duration, Some(Duration::from_millis(4_200)));
        assert_eq!(voice.size, Some(12_000u32.into()));
        assert_eq!(voice.waveform.map(|w| w.len()), Some(WAVEFORM_POINTS));
        // Un son joint, lui, reste un son.
        let joined = Upload { voice: None, ..upload };
        assert!(matches!(info("audio/ogg", &joined, 10), AttachmentInfo::Audio(_)));
        // Une onde annoncée sur un fichier qui n'est pas un son ne change rien.
        let odd = Upload { voice: Some(Voice { duration: 1, waveform: vec![] }), ..joined };
        assert!(matches!(info("application/pdf", &odd, 10), AttachmentInfo::File(_)));
    }
}
