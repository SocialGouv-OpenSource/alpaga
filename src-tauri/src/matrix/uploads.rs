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
//! Les autres, un SVG par exemple, partent en fichier quelconque (`m.file`) :
//! un SVG peut contenir du script, et d'autres clients l'ouvriraient comme
//! un document.
//!
//! Le nom du fichier part sans caractère de contrôle ni de mise en forme
//! invisible, remplacés par « _ » (`antivirus::visible_name`, #371) : venu du
//! disque, `facture` + U+202E + `fdp.exe` s'afficherait « factureexe.pdf »
//! chez les destinataires.

use std::{future::IntoFuture, sync::Arc};

use anyhow::{Context, Result, anyhow};
use matrix_sdk::{
    attachment::{AttachmentInfo, BaseAudioInfo, BaseFileInfo, BaseImageInfo, BaseVideoInfo},
    ruma::UInt,
};
use matrix_sdk_ui::timeline::{AttachmentConfig, AttachmentSource};
use serde::{Deserialize, Serialize};

use super::{MatrixService, antivirus, photos, sending};

/// Images envoyées comme telles : celles dont la page montre un aperçu
/// (`PREVIEWABLE`, `src/lib/uploads.ts`).
const IMAGE_TYPES: &[&str] = &["image/png", "image/jpeg", "image/gif", "image/webp"];

/// Type sous lequel le fichier part. Le SDK en déduit la sorte de message :
/// une image hors de `IMAGE_TYPES`, ou un type inconnu, part en fichier
/// quelconque.
fn sent_type(mimetype: &str) -> &str {
    match mimetype {
        "" => "application/octet-stream",
        image if image.starts_with("image/") && !IMAGE_TYPES.contains(&image) => "application/octet-stream",
        other => other,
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

    /// Envoie un fichier joint dans le canal ou le fil.
    pub async fn send_file(self: Arc<Self>, upload: Upload, bytes: Vec<u8>) -> Result<()> {
        let limit = self.upload_limit().await?;
        if bytes.len() as u64 > limit {
            return Err(anyhow!("fichier trop volumineux\u{a0}: {} octets, pour {limit} au plus", bytes.len()));
        }
        let timeline = self.timeline(&upload.room_id, upload.thread_root.as_deref()).await?;
        let mimetype = sent_type(&upload.mimetype);
        // Une photo part sans sa position ni ses autres métadonnées (#365).
        let bytes = photos::without_metadata(mimetype, bytes);
        let config = AttachmentConfig { info: Some(info(mimetype, &upload, bytes.len())), ..Default::default() };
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
        result.context("fichier refusé par le serveur")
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
        Some("audio") => AttachmentInfo::Audio(BaseAudioInfo { duration: None, size, waveform: None }),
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
            assert_eq!(sent_type(image), image);
        }
        for other in ["image/svg+xml", "image/heic", "image/tiff", ""] {
            assert_eq!(sent_type(other), "application/octet-stream", "{other}");
        }
        assert_eq!(sent_type("application/pdf"), "application/pdf");
        assert_eq!(sent_type("video/mp4"), "video/mp4");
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
        };
        let AttachmentInfo::Image(image) = info("image/png", &upload, 86_000) else { panic!("image attendue") };
        assert_eq!(
            (image.width, image.height, image.size),
            (Some(1200u32.into()), Some(540u32.into()), Some(86_000u32.into()))
        );
        let AttachmentInfo::File(file) = info("application/pdf", &upload, 10) else { panic!("fichier attendu") };
        assert_eq!(file.size, Some(10u32.into()));
    }
}
