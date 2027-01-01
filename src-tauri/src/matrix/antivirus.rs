//! Pièces jointes reçues : l'antivirus de Tchap les analyse avant qu'Alpaga
//! ne les télécharge, comme le font le client web et les applis mobiles.
//!
//! Le proxy antivirus (matrix-content-scanner) répond à l'adresse du serveur,
//! sous `/_matrix/media_proxy/unstable/`. Alpaga lui demande d'abord un
//! verdict : `scan` pour un fichier en clair, `scan_encrypted` pour un fichier
//! chiffré. Le SDK ne télécharge et ne déchiffre ensuite que les fichiers
//! déclarés sains. Il les garde dans son cache, chiffré sur le disque. Un
//! fichier refusé (403 `MCS_MEDIA_NOT_CLEAN`, ou type de fichier interdit)
//! n'est jamais téléchargé. Une analyse impossible n'est pas un feu vert :
//! rien n'est téléchargé non plus.
//!
//! Un serveur hors de Tchap n'a pas cet antivirus (#1724) : personne n'y rend
//! de verdict, et le proxy n'est pas interrogé. Un fichier n'y est téléchargé
//! qu'après un clic de la personne sur ce fichier, retenu ici (`media_accept`)
//! le temps de la session : jamais tout seul, et jamais une vignette d'aperçu
//! de lien. Sur Tchap, ce clic est refusé et ne changerait rien : seul
//! l'antivirus décide.
//!
//! Pour un fichier chiffré, le proxy a besoin de ses clés. Elles partent
//! chiffrées pour lui seul (`PkEncryption` de vodozemac, avec la clé publique
//! qu'il donne à `public_key`), comme dans les clients Tchap.
//!
//! La page ne connaît que l'identifiant de l'événement : les clés des fichiers
//! restent dans le moteur, en mémoire, et sont oubliées à la déconnexion.
//!
//! Une pièce jointe saine s'enregistre dans Téléchargements, comme dans un
//! navigateur, sans jamais écraser un fichier existant (#144). Au téléphone,
//! le système la partage ou l'enregistre à partir d'une copie déchiffrée, que
//! le moteur écrit dans le cache de l'app et efface ensuite (#336).

use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use matrix_sdk::{
    HttpError, RumaApiError,
    bytes::BufMut,
    config::RequestConfig,
    encryption::vodozemac::{Curve25519PublicKey, base64_encode, pk_encryption::PkEncryption},
    ruma::{
        api::{
            EmptyBody, IncomingResponse, Metadata, OutgoingBody, OutgoingRequest,
            auth_scheme::{AccessToken, NoAuthentication},
            error::{DeserializationError, ErrorBody, IntoHttpError},
            path_builder::PathBuilder,
        },
        events::room::EncryptedFile,
        exports::http,
        metadata,
    },
};
use serde::{Deserialize, Serialize};

use super::{
    Client, Context, EventId, EventTimelineItem, HashMap, MatrixService, MediaFormat, MediaRequestParameters,
    MediaSource, MediaThumbnailSettings, MessageType, Method, MsgLikeKind, OwnedServerName, Result, StdMutex,
    TimelineItemContent, anyhow,
};
use crate::texte;

/// Taille demandée au serveur pour la vignette d'une image en clair : le
/// double de la place qu'elle prend au plus dans un message (360 × 240), pour
/// les écrans haute densité.
const PREVIEW_WIDTH: u32 = 720;
const PREVIEW_HEIGHT: u32 = 480;

/// Verdict de l'antivirus sur une pièce jointe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Clean,
    Blocked,
    /// Hors Tchap (#1724) : pas d'antivirus, donc pas de téléchargement avant
    /// que la personne le demande.
    Unscanned,
    /// Hors Tchap : pas analysé, et demandé par la personne.
    Accepted,
}

impl Verdict {
    /// Refuse un fichier qui ne peut pas être téléchargé ; `what` commence la
    /// phrase d'un refus de l'antivirus (« image bloquée »).
    fn allow(self, what: &str) -> Result<()> {
        match self {
            Self::Clean | Self::Accepted => Ok(()),
            Self::Blocked => Err(anyhow!("{what} par l'antivirus de Tchap")),
            Self::Unscanned => Err(anyhow!("fichier non analysé par un antivirus, et pas encore demandé")),
        }
    }
}

/// Fichiers d'une pièce jointe : le fichier lui-même et la vignette jointe
/// par l'envoyeur, s'il y en a une. Les deux passent par l'antivirus.
#[derive(Clone)]
pub(super) struct MediaFiles {
    source: MediaSource,
    thumbnail: Option<MediaSource>,
    /// Nom du fichier, tel que l'envoyeur l'a donné.
    name: String,
    /// Pièce jointe envoyée comme image (`m.image`) : la seule que le moteur
    /// serve à la page pour l'afficher.
    image: bool,
    /// Son ou vidéo (`m.audio`, `m.video`) : le moteur le sert à la page pour
    /// le lire dans la conversation (#779).
    playable: bool,
}

#[derive(Default)]
pub(super) struct Antivirus {
    /// Pièces jointes des messages affichés (événement → fichiers).
    files: StdMutex<HashMap<String, MediaFiles>>,
    /// Verdicts déjà rendus (adresse `mxc://` → verdict). Un fichier ne
    /// change pas : il n'est analysé qu'une fois par session.
    verdicts: StdMutex<HashMap<String, Verdict>>,
    /// Hors Tchap (#1724) : les messages dont la personne a demandé la pièce
    /// jointe, sans antivirus. Lu seulement hors Tchap.
    accepted: StdMutex<HashSet<String>>,
    /// Clé publique du proxy.
    public_key: StdMutex<Option<Curve25519PublicKey>>,
    /// Fichiers enregistrés dans Téléchargements (événement → chemin), pour
    /// « Afficher dans le dossier ». La page ne connaît pas leur chemin.
    saved: StdMutex<HashMap<String, PathBuf>>,
    /// Téléphone : dossier des copies à partager de cette session (#336),
    /// vidé à sa fin, quelle qu'elle soit (`clear`).
    exports: StdMutex<Option<PathBuf>>,
}

impl Antivirus {
    /// Retient les fichiers de la pièce jointe d'un message affiché.
    pub(super) fn remember(&self, event: &EventTimelineItem) {
        let Some(event_id) = event.event_id() else { return };
        if let Some(files) = files_of(event) {
            self.files.lock().unwrap().insert(event_id.to_string(), files);
        }
        // Vignettes des aperçus de liens (#16), à part : clé `<événement>|<rang>`.
        for (index, source) in preview_sources(event).into_iter().enumerate() {
            if let Some(source) = source {
                let files =
                    MediaFiles { source, thumbnail: None, name: "apercu".to_owned(), image: true, playable: false };
                self.files.lock().unwrap().insert(preview_key(event_id.as_str(), index), files);
            }
        }
    }

    /// Tout oublier (déconnexion).
    pub(super) fn clear(&self) {
        self.files.lock().unwrap().clear();
        self.verdicts.lock().unwrap().clear();
        self.accepted.lock().unwrap().clear();
        *self.public_key.lock().unwrap() = None;
        self.saved.lock().unwrap().clear();
        // Déconnexion, session fermée depuis Tchap web, jeton refusé : une
        // copie en clair ne reste pas sur un téléphone perdu (#336).
        let exports = self.exports.lock().unwrap().take();
        if let Some(dir) = exports {
            clear_exports(&dir);
        }
    }

    /// Essais : une copie à partager faite pendant la session.
    #[cfg(test)]
    pub(super) fn remember_exports(&self, dir: &Path) {
        *self.exports.lock().unwrap() = Some(dir.to_path_buf());
    }

    /// Essais : la pièce jointe d'un message, sans passer par une timeline.
    #[cfg(test)]
    pub(super) fn remember_file(&self, event_id: &str, mxc: &str, name: &str, image: bool) {
        let source = MediaSource::Plain(mxc.into());
        let files = MediaFiles { source, thumbnail: None, name: name.to_owned(), image, playable: false };
        self.files.lock().unwrap().insert(event_id.to_owned(), files);
    }

    /// Essais : aucun clic retenu (#1724).
    #[cfg(test)]
    pub(super) fn nothing_accepted(&self) -> bool {
        self.accepted.lock().unwrap().is_empty()
    }

    /// Essais : un son ou une vidéo d'un message (#779).
    #[cfg(test)]
    pub(super) fn remember_playable(&self, event_id: &str, mxc: &str, name: &str) {
        let source = MediaSource::Plain(mxc.into());
        let files = MediaFiles { source, thumbnail: None, name: name.to_owned(), image: false, playable: true };
        self.files.lock().unwrap().insert(event_id.to_owned(), files);
    }

    fn files(&self, event_id: &str) -> Result<MediaFiles> {
        self.files.lock().unwrap().get(event_id).cloned().context("pièce jointe inconnue")
    }

    /// Verdict sur une pièce jointe : bloquée si son fichier ou sa vignette l'est.
    async fn check(&self, client: &Client, files: &MediaFiles) -> Result<Verdict> {
        for source in std::iter::once(&files.source).chain(files.thumbnail.as_ref()) {
            if self.scan(client, source).await? == Verdict::Blocked {
                return Ok(Verdict::Blocked);
            }
        }
        Ok(Verdict::Clean)
    }

    async fn scan(&self, client: &Client, source: &MediaSource) -> Result<Verdict> {
        let key = mxc_of(source).to_owned();
        if let Some(verdict) = self.verdicts.lock().unwrap().get(&key).copied() {
            return Ok(verdict);
        }
        let verdict = match source {
            MediaSource::Plain(uri) => {
                let (server_name, media_id) = uri.parts().context("adresse de fichier invalide")?;
                let request = ScanRequest { server_name: server_name.to_owned(), media_id: media_id.to_owned() };
                verdict_of(client.send(request).with_request_config(retries(client)).await)?
            }
            MediaSource::Encrypted(file) => self.scan_encrypted(client, file).await?,
        };
        self.verdicts.lock().unwrap().insert(key, verdict);
        Ok(verdict)
    }

    async fn scan_encrypted(&self, client: &Client, file: &EncryptedFile) -> Result<Verdict> {
        let request = ScanEncryptedRequest { body: encrypted_body(self.public_key(client).await?, file)? };
        match client.send(request).with_request_config(retries(client)).await {
            // Le proxy a changé de clé : on la redemande, une seule fois.
            Err(error) if reason(&error).as_deref() == Some("MCS_BAD_DECRYPTION") => {
                *self.public_key.lock().unwrap() = None;
                let request = ScanEncryptedRequest { body: encrypted_body(self.public_key(client).await?, file)? };
                verdict_of(client.send(request).with_request_config(retries(client)).await)
            }
            result => verdict_of(result),
        }
    }

    async fn public_key(&self, client: &Client) -> Result<Curve25519PublicKey> {
        if let Some(key) = *self.public_key.lock().unwrap() {
            return Ok(key);
        }
        let response = client.send(PublicKeyRequest).await.context("antivirus injoignable")?;
        let key = Curve25519PublicKey::from_base64(&response.public_key).context("clé de l'antivirus illisible")?;
        *self.public_key.lock().unwrap() = Some(key);
        Ok(key)
    }
}

impl MatrixService {
    /// Le verdict sur la pièce jointe d'un message. Sur Tchap, celui de
    /// l'antivirus, et lui seul. Un serveur hors Tchap n'en a pas (#1179) : il
    /// n'est pas interrogé, et la personne a demandé ce fichier, ou pas (#1724).
    async fn verdict(&self, client: &Client, event_id: &EventId, files: &MediaFiles) -> Result<Verdict> {
        if self.on_other_server() {
            let accepted = self.antivirus.accepted.lock().unwrap().contains(event_id.as_str());
            return Ok(if accepted { Verdict::Accepted } else { Verdict::Unscanned });
        }
        self.antivirus.check(client, files).await
    }

    /// Verdict de l'antivirus sur la pièce jointe d'un message affiché.
    pub async fn media_scan(&self, event_id: String) -> Result<Verdict> {
        let event_id = EventId::parse(&event_id)?;
        let files = self.antivirus.files(event_id.as_str())?;
        let client = self.client().await?;
        self.verdict(&client, &event_id, &files).await
    }

    /// Hors Tchap (#1724) : la personne a cliqué pour avoir cette pièce jointe,
    /// que personne n'a analysée. Ne télécharge rien. Refusé sur Tchap, où
    /// l'antivirus décide.
    pub fn media_accept(&self, event_id: String) -> Result<Verdict> {
        if !self.on_other_server() {
            return Err(anyhow!("sur Tchap, l'antivirus décide"));
        }
        let event_id = EventId::parse(&event_id)?;
        self.antivirus.files(event_id.as_str())?;
        self.antivirus.accepted.lock().unwrap().insert(event_id.to_string());
        Ok(Verdict::Accepted)
    }

    /// Vignette de l'aperçu de lien `index` d'un message (#16), après le feu
    /// vert de l'antivirus, comme une image jointe. Elle se charge toute seule :
    /// hors Tchap, sans antivirus, jamais (#1724).
    pub async fn preview_image(&self, event_id: &str, index: usize) -> Result<Vec<u8>> {
        let files = self.antivirus.files(&preview_key(EventId::parse(event_id)?.as_str(), index))?;
        if self.on_other_server() {
            return Err(anyhow!("pas de vignette d'aperçu sans antivirus"));
        }
        let client = self.client().await?;
        self.antivirus.check(&client, &files).await?.allow("vignette bloquée")?;
        let request = MediaRequestParameters { source: files.source.clone(), format: MediaFormat::File };
        client.media().get_media_content(&request, true).await.context("téléchargement d'une vignette")
    }

    /// Image d'un message, pour la page : sa vignette (sinon l'image
    /// elle-même), ou l'image entière (`full`, pour la visionneuse et la
    /// copie). Jamais sans le feu vert de l'antivirus ; hors Tchap, qui n'en a
    /// pas, jamais avant le clic de la personne.
    pub async fn message_image(&self, event_id: &str, full: bool) -> Result<Vec<u8>> {
        let event_id = EventId::parse(event_id)?;
        let files = self.antivirus.files(event_id.as_str())?;
        if !files.image {
            return Err(anyhow!("cette pièce jointe n'est pas une image"));
        }
        let client = self.client().await?;
        self.verdict(&client, &event_id, &files).await?.allow("image bloquée")?;
        let request = if full {
            MediaRequestParameters { source: files.source.clone(), format: MediaFormat::File }
        } else {
            preview(&files)
        };
        client.media().get_media_content(&request, true).await.context("téléchargement d'une image")
    }

    /// Enregistre la pièce jointe d'un message dans Téléchargements, après le
    /// feu vert de l'antivirus, sans écraser un fichier existant. Rend le nom
    /// du fichier écrit (« rapport (1).pdf ») ; son chemin reste dans le moteur.
    pub async fn media_save(&self, event_id: String) -> Result<String> {
        let event_id = EventId::parse(&event_id)?;
        let (files, bytes) = self.clean_file(&event_id).await?;
        let path = write_new(&self.app.download_dir()?, &safe_name(&files.name), &bytes)?;
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        self.antivirus.saved.lock().unwrap().insert(event_id.to_string(), path);
        Ok(name)
    }

    /// Son ou vidéo d'un message (#779), déchiffré, après le feu vert de
    /// l'antivirus. La page le lit depuis sa mémoire : aucune copie en clair
    /// sur le disque.
    pub async fn media_play(&self, event_id: String) -> Result<Vec<u8>> {
        let event_id = EventId::parse(&event_id)?;
        if !self.antivirus.files(event_id.as_str())?.playable {
            return Err(anyhow!("cette pièce jointe n'est ni un son ni une vidéo"));
        }
        let (_, bytes) = self.clean_file(&event_id).await?;
        Ok(bytes)
    }

    /// Téléphone : copie déchiffrée de la pièce jointe d'un message, que le
    /// système partage ou enregistre (#336), après le feu vert de l'antivirus.
    /// Elle va dans `dir`, vidé avant : une seule copie à la fois, sous le nom
    /// nettoyé de l'envoyeur. Rend son chemin. Téléphone seulement (et essais).
    #[cfg(any(mobile, test))]
    pub async fn media_export(&self, event_id: String, dir: &Path) -> Result<PathBuf> {
        let event_id = EventId::parse(&event_id)?;
        let (files, bytes) = self.clean_file(&event_id).await?;
        let dir = dir.to_path_buf();
        *self.antivirus.exports.lock().unwrap() = Some(dir.clone());
        // Hors des fils du moteur : le fichier peut être lourd (#1336).
        tauri::async_runtime::spawn_blocking(move || {
            clear_exports(&dir);
            fs::create_dir_all(&dir).context("dossier des copies à partager inaccessible")?;
            write_new(&dir, &safe_name(&files.name), &bytes)
        })
        .await?
    }

    /// Le fichier d'une pièce jointe, déchiffré, après le feu vert de
    /// l'antivirus, ou hors Tchap après le clic de la personne.
    async fn clean_file(&self, event_id: &EventId) -> Result<(MediaFiles, Vec<u8>)> {
        let files = self.antivirus.files(event_id.as_str())?;
        let client = self.client().await?;
        self.verdict(&client, event_id, &files).await?.allow("fichier bloqué")?;
        let request = MediaRequestParameters { source: files.source.clone(), format: MediaFormat::File };
        let bytes = client.media().get_media_content(&request, true).await.context("téléchargement du fichier")?;
        Ok((files, bytes))
    }

    /// Montre dans son dossier le dernier fichier enregistré pour ce message.
    pub fn media_reveal(&self, event_id: String) -> Result<()> {
        let path =
            self.antivirus.saved.lock().unwrap().get(&event_id).cloned().context("fichier pas encore enregistré")?;
        self.app.reveal(&path)
    }
}

/// Téléphone : vide le dossier des copies à partager (#336), au lancement, à la
/// fin de la session et avant chaque nouvelle copie.
pub(crate) fn clear_exports(dir: &Path) {
    if let Err(error) = fs::remove_dir_all(dir)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!("copies à partager non effacées : {error}");
    }
}

/// Nom de fichier sûr : sans chemin, sans caractère de contrôle, de mise en
/// forme ni réservé, sans point au début (fichier caché) ni nom réservé de
/// Windows ; « fichier » à défaut.
fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = visible_name(base)
        .chars()
        .map(|c| if matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.').trim_end_matches(['.', ' ']);
    let mut name: String = trimmed.chars().take(160).collect();
    // CON, NUL, COM1… restent réservés sous Windows, même avec une extension.
    let stem = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let numbered =
        stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit();
    if numbered || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        name.insert(0, '_');
    }
    if name.is_empty() { "fichier".to_owned() } else { name }
}

/// Nom de fichier tel qu'il s'affiche partout : chaque caractère de contrôle,
/// de mise en forme invisible (sens d'écriture compris) ou séparateur de ligne
/// devient « _ », comme dans `attachmentName` de la page. `facture` + U+202E +
/// `fdp.exe` ne se lit plus « factureexe.pdf » : il devient `facture_fdp.exe`.
/// Sert au nom enregistré d'un fichier reçu, et au nom d'un fichier envoyé
/// (#371).
pub(super) fn visible_name(name: &str) -> String {
    name.chars().map(|c| if c.is_control() || is_format(c) { '_' } else { c }).collect()
}

/// Caractère de mise en forme invisible (catégorie Unicode Cf, `texte::is_format`),
/// ou séparateur de ligne ou de paragraphe (U+2028, U+2029), qui couperait un
/// nom en deux lignes : une seule liste pour le moteur et la page (#448).
fn is_format(c: char) -> bool {
    texte::is_format(c) || texte::is_line_separator(c)
}

/// Écrit `bytes` dans `dir` sous ce nom, ou « nom (1).ext », « nom (2).ext »…
/// si le nom est pris : jamais par-dessus un fichier existant (création exclusive).
/// Le fichier est marqué comme venu d'Internet (`mark_downloaded`).
fn write_new(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    fs::create_dir_all(dir).context("dossier Téléchargements inaccessible")?;
    let (stem, ext) = match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    };
    for n in 0..1000 {
        let path = dir.join(if n == 0 { name.to_owned() } else { format!("{stem} ({n}){ext}") });
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(bytes) {
                    let _ = fs::remove_file(&path);
                    return Err(error).context("écriture du fichier");
                }
                drop(file);
                // Comme dans les navigateurs, un échec n'empêche pas l'enregistrement
                // (dossier sur un disque qui ne garde pas la marque, par exemple).
                if let Err(error) = mark_downloaded(&path) {
                    tracing::warn!("fichier enregistré sans la marque « venu d'Internet » : {error:#}");
                }
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error).context("création du fichier"),
        }
    }
    Err(anyhow!("trop de fichiers du même nom dans Téléchargements"))
}

/// Marque un fichier enregistré comme venu d'Internet, comme le font les
/// navigateurs : le système le vérifie avant de l'ouvrir (Gatekeeper sur Mac ;
/// SmartScreen et le mode protégé d'Office sous Windows). Sur Mac, l'attribut
/// `com.apple.quarantine`, posé par Foundation : pièce jointe d'une messagerie.
#[cfg(target_os = "macos")]
fn mark_downloaded(path: &Path) -> Result<()> {
    use objc2::{rc::autoreleasepool, runtime::AnyObject};
    use objc2_foundation::{NSDictionary, NSString, NSURL, NSURLQuarantinePropertiesKey};

    let path = path.to_str().context("chemin du fichier illisible")?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        // Clé et valeur de LaunchServices (LSQuarantine.h).
        let key = NSString::from_str("LSQuarantineType");
        let kind = NSString::from_str("LSQuarantineTypeInstantMessageAttachment");
        let properties = NSDictionary::from_slices(&[&*key], &[&*kind]);
        let value: &AnyObject = &properties;
        // SAFETY : la valeur attendue pour NSURLQuarantinePropertiesKey est un dictionnaire.
        unsafe { url.setResourceValue_forKey_error(Some(value), NSURLQuarantinePropertiesKey) }
            .map_err(|error| anyhow!("{}", error.localizedDescription()))
    })
}

#[cfg(windows)]
fn mark_downloaded(path: &Path) -> Result<()> {
    mark_internet_zone(path)
}

/// Rien de tel sous Linux ni sur téléphone.
#[cfg(not(any(target_os = "macos", windows)))]
fn mark_downloaded(_path: &Path) -> Result<()> {
    Ok(())
}

/// Sous Windows, la zone d'origine (« Mark of the Web ») : le flux NTFS
/// `<fichier>:Zone.Identifier`, zone 3 = Internet. Compilé et essayé partout :
/// ailleurs, ce chemin est un simple fichier voisin.
#[cfg(any(windows, test))]
fn mark_internet_zone(path: &Path) -> Result<()> {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    fs::write(PathBuf::from(stream), "[ZoneTransfer]\r\nZoneId=3\r\n").context("écriture de Zone.Identifier")
}

/// Fichiers de la pièce jointe d'un message (image, fichier, vidéo, son).
/// Clé des fichiers de la vignette d'un aperçu de lien (#16).
fn preview_key(event_id: &str, index: usize) -> String {
    format!("{event_id}|{index}")
}

/// Vignettes des aperçus de liens d'un message, dans leur ordre (#16).
fn preview_sources(event: &EventTimelineItem) -> Vec<Option<MediaSource>> {
    let TimelineItemContent::MsgLike(msg) = event.content() else { return Vec::new() };
    let MsgLikeKind::Message(message) = &msg.kind else { return Vec::new() };
    let Some(content) =
        event.original_json().and_then(|raw| raw.get_field::<serde_json::Value>("content").ok().flatten())
    else {
        return Vec::new();
    };
    super::previews::preview_images(&content, message.body())
}

fn files_of(event: &EventTimelineItem) -> Option<MediaFiles> {
    let TimelineItemContent::MsgLike(msg) = event.content() else { return None };
    let MsgLikeKind::Message(message) = &msg.kind else { return None };
    let (source, thumbnail, name, image, playable) = match message.msgtype() {
        MessageType::Image(content) => {
            let thumbnail = content.info.as_ref().and_then(|info| info.thumbnail_source.clone());
            (&content.source, thumbnail, content.filename(), true, false)
        }
        MessageType::File(content) => (&content.source, None, content.filename(), false, false),
        MessageType::Video(content) => (&content.source, None, content.filename(), false, true),
        MessageType::Audio(content) => (&content.source, None, content.filename(), false, true),
        _ => return None,
    };
    Some(MediaFiles { source: source.clone(), thumbnail, name: name.to_owned(), image, playable })
}

/// Ce que la page affiche d'une image : la vignette de l'envoyeur ; à défaut,
/// pour une image en clair, une vignette faite par le serveur (à partir de
/// l'image analysée) ; pour une image chiffrée, l'image elle-même.
fn preview(files: &MediaFiles) -> MediaRequestParameters {
    match (&files.thumbnail, &files.source) {
        (Some(thumbnail), _) => MediaRequestParameters { source: thumbnail.clone(), format: MediaFormat::File },
        (None, MediaSource::Plain(uri)) => {
            let mut settings =
                MediaThumbnailSettings::with_method(Method::Scale, PREVIEW_WIDTH.into(), PREVIEW_HEIGHT.into());
            settings.animated = true;
            MediaRequestParameters { source: MediaSource::Plain(uri.clone()), format: MediaFormat::Thumbnail(settings) }
        }
        (None, source) => MediaRequestParameters { source: source.clone(), format: MediaFormat::File },
    }
}

/// Proxy en panne (502…) : trois nouvelles tentatives, puis la page propose
/// de réessayer, au lieu d'attendre indéfiniment.
fn retries(client: &Client) -> RequestConfig {
    client.request_config().retry_limit(3)
}

fn mxc_of(source: &MediaSource) -> &str {
    match source {
        MediaSource::Plain(uri) => uri.as_str(),
        MediaSource::Encrypted(file) => file.url.as_str(),
    }
}

/// Verdict d'après la réponse du proxy. Un refus explicite (fichier infecté
/// ou type interdit) est un verdict ; toute autre erreur n'en est pas un.
fn verdict_of(result: Result<ScanResponse, HttpError>) -> Result<Verdict> {
    match result {
        Ok(response) => Ok(if response.clean { Verdict::Clean } else { Verdict::Blocked }),
        Err(error) => match reason(&error).as_deref() {
            Some("MCS_MEDIA_NOT_CLEAN" | "MCS_MIME_TYPE_FORBIDDEN") => Ok(Verdict::Blocked),
            _ => Err(anyhow::Error::new(error).context("analyse antivirus impossible")),
        },
    }
}

/// Raison d'un refus du proxy : `{"reason": "MCS_…", "info": "…"}`.
fn reason(error: &HttpError) -> Option<String> {
    match &error.as_client_api_error()?.body {
        ErrorBody::Json(json) => json.get("reason")?.as_str().map(str::to_owned),
        _ => None,
    }
}

/// Les clés d'un fichier chiffré, chiffrées pour le proxy :
/// `{"file": …}` passé par `PkEncryption`, en base64 sans remplissage.
fn encrypted_body(key: Curve25519PublicKey, file: &EncryptedFile) -> Result<EncryptedBody> {
    #[derive(Serialize)]
    struct Plain<'a> {
        file: &'a EncryptedFile,
    }
    let plain = serde_json::to_vec(&Plain { file })?;
    let message = PkEncryption::from_key(key)
        .encrypt(&plain)
        .map_err(|error| anyhow!("chiffrement pour l'antivirus\u{a0}: {error}"))?;
    Ok(EncryptedBody {
        ciphertext: base64_encode(&message.ciphertext),
        mac: base64_encode(&message.mac),
        ephemeral: message.ephemeral_key.to_base64(),
    })
}

// ------------------------------------------------------- requêtes au proxy
//
// API : https://github.com/element-hq/matrix-content-scanner-python/blob/main/docs/api.md
// Le proxy répond à l'adresse du serveur, comme chez Tchap : la requête
// part vers l'adresse que le client connaît, avec le jeton d'accès (médias
// authentifiés), et le SDK la renouvelle au besoin.

/// `GET /_matrix/media_proxy/unstable/public_key`
#[derive(Clone, Debug)]
struct PublicKeyRequest;

metadata! {
    @for PublicKeyRequest,
    method: GET,
    rate_limited: false,
    authentication: NoAuthentication,
    history: {
        unstable => "/_matrix/media_proxy/unstable/public_key",
    },
}

impl OutgoingRequest for PublicKeyRequest {
    type Body = EmptyBody;
    type EndpointError = RumaApiError;
    type IncomingResponse = PublicKeyResponse;

    fn try_into_http_request_inner(
        self,
        base_url: &str,
        path: <Self::PathBuilder as PathBuilder>::Input<'_>,
    ) -> Result<http::Request<Self::Body>, IntoHttpError> {
        let url = Self::make_endpoint_url(path, base_url, &[], "")?;
        Ok(http::Request::builder().method(Self::METHOD).uri(url).body(EmptyBody)?)
    }
}

#[derive(Debug, Deserialize)]
struct PublicKeyResponse {
    public_key: String,
}

impl IncomingResponse for PublicKeyResponse {
    type EndpointError = RumaApiError;

    fn try_from_http_response_inner(response: http::Response<&[u8]>) -> Result<Self, DeserializationError> {
        Ok(serde_json::from_slice(response.body())?)
    }
}

/// `GET /_matrix/media_proxy/unstable/scan/{serveur}/{identifiant}`
#[derive(Clone, Debug)]
struct ScanRequest {
    server_name: OwnedServerName,
    media_id: String,
}

metadata! {
    @for ScanRequest,
    method: GET,
    rate_limited: false,
    authentication: AccessToken,
    history: {
        unstable => "/_matrix/media_proxy/unstable/scan/{server_name}/{media_id}",
    },
}

impl OutgoingRequest for ScanRequest {
    type Body = EmptyBody;
    type EndpointError = RumaApiError;
    type IncomingResponse = ScanResponse;

    fn try_into_http_request_inner(
        self,
        base_url: &str,
        path: <Self::PathBuilder as PathBuilder>::Input<'_>,
    ) -> Result<http::Request<Self::Body>, IntoHttpError> {
        let url = Self::make_endpoint_url(path, base_url, &[&self.server_name, &self.media_id], "")?;
        Ok(http::Request::builder().method(Self::METHOD).uri(url).body(EmptyBody)?)
    }
}

/// `POST /_matrix/media_proxy/unstable/scan_encrypted`
#[derive(Clone, Debug)]
struct ScanEncryptedRequest {
    body: EncryptedBody,
}

#[derive(Clone, Debug, Serialize)]
struct EncryptedBody {
    ciphertext: String,
    mac: String,
    ephemeral: String,
}

#[derive(Serialize)]
struct ScanEncryptedBody {
    encrypted_body: EncryptedBody,
}

impl OutgoingBody for ScanEncryptedBody {
    type Error = serde_json::Error;

    fn content_type(&self) -> Option<http::HeaderValue> {
        Some(http::HeaderValue::from_static("application/json"))
    }

    fn try_into_buf<T: Default + BufMut + AsRef<[u8]>>(self) -> Result<T, Self::Error> {
        let mut writer = T::default().writer();
        serde_json::to_writer(&mut writer, &self)?;
        Ok(writer.into_inner())
    }
}

metadata! {
    @for ScanEncryptedRequest,
    method: POST,
    rate_limited: false,
    authentication: AccessToken,
    history: {
        unstable => "/_matrix/media_proxy/unstable/scan_encrypted",
    },
}

impl OutgoingRequest for ScanEncryptedRequest {
    type Body = ScanEncryptedBody;
    type EndpointError = RumaApiError;
    type IncomingResponse = ScanResponse;

    fn try_into_http_request_inner(
        self,
        base_url: &str,
        path: <Self::PathBuilder as PathBuilder>::Input<'_>,
    ) -> Result<http::Request<Self::Body>, IntoHttpError> {
        let url = Self::make_endpoint_url(path, base_url, &[], "")?;
        let body = ScanEncryptedBody { encrypted_body: self.body };
        Ok(http::Request::builder().method(Self::METHOD).uri(url).body(body)?)
    }
}

/// Réponse aux deux analyses : `{"clean": true|false, "info": "…"}`.
#[derive(Debug, Deserialize)]
struct ScanResponse {
    clean: bool,
}

impl IncomingResponse for ScanResponse {
    type EndpointError = RumaApiError;

    fn try_from_http_response_inner(response: http::Response<&[u8]>) -> Result<Self, DeserializationError> {
        Ok(serde_json::from_slice(response.body())?)
    }
}

#[cfg(test)]
mod tests {
    use crate::matrix::session_tests::{FauxServeur, mock_server};
    use std::sync::Arc;

    use matrix_sdk::{
        encryption::vodozemac::pk_encryption::{Message, PkDecryption},
        ruma::OwnedMxcUri,
        test_utils::{
            mocks::MatrixMockServer,
            wiremock::{
                Mock, Request, ResponseTemplate,
                matchers::{method, path},
            },
        },
    };
    use serde_json::{Value, json};

    use super::*;

    async fn scanner() -> (FauxServeur, Client) {
        let server = mock_server().await;
        server.mock_versions().ok().mount().await;
        let client = server.client_builder().build().await;
        (server, client)
    }

    fn plain(media_id: &str) -> MediaSource {
        MediaSource::Plain(OwnedMxcUri::from(format!("mxc://example.org/{media_id}")))
    }

    fn file(source: MediaSource) -> MediaFiles {
        MediaFiles { source, thumbnail: None, name: "fichier.pdf".to_owned(), image: false, playable: false }
    }

    fn image(source: MediaSource, thumbnail: Option<MediaSource>) -> MediaFiles {
        MediaFiles { source, thumbnail, name: "image.png".to_owned(), image: true, playable: false }
    }

    #[test]
    fn safe_file_names() {
        assert_eq!(safe_name("rapport.pdf"), "rapport.pdf");
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\Users\\x\\note.txt"), "note.txt");
        assert_eq!(safe_name(".bashrc"), "bashrc");
        assert_eq!(safe_name("a:b*c?.txt"), "a_b_c_.txt");
        assert_eq!(safe_name("ligne\nsuivante.txt"), "ligne_suivante.txt");
        // Caractères de mise en forme invisibles.
        assert_eq!(safe_name("rapport\u{202E}fdp.exe"), "rapport_fdp.exe");
        assert_eq!(safe_name("photo\u{2067}gpj.\u{2069}app"), "photo_gpj._app");
        assert_eq!(safe_name("note\u{200F}\u{200B}\u{FEFF}.txt"), "note___.txt");
        assert_eq!(safe_name("rapport\u{2028}final\u{2029}.pdf"), "rapport_final_.pdf");
        assert_eq!(safe_name("nul.txt"), "_nul.txt");
        assert_eq!(safe_name("COM1"), "_COM1");
        assert_eq!(safe_name("  "), "fichier");
    }

    /// Le nom d'un fichier envoyé (#371) : les mêmes caractères deviennent
    /// « _ », mais le reste du nom ne change pas, contrairement au nom
    /// enregistré sur le disque.
    #[test]
    fn visible_file_names() {
        assert_eq!(visible_name("facture\u{202E}fdp.exe"), "facture_fdp.exe");
        assert_eq!(visible_name("photo\u{2067}gpj.\u{2069}app"), "photo_gpj._app");
        assert_eq!(visible_name("note\u{200F}\u{200B}\u{FEFF}.txt"), "note___.txt");
        assert_eq!(visible_name("ligne\nsuivante\u{2028}.txt"), "ligne_suivante_.txt");
        // Gardés : un nom de dossier, des deux-points, un point au début.
        assert_eq!(visible_name(".notes: été/2026.md"), ".notes: été/2026.md");
        assert_eq!(visible_name("سلمى.pdf"), "سلمى.pdf");
    }

    /// La règle des noms de fichiers, comparée sur tous les caractères à la
    /// liste commune au moteur et à la page (#448).
    #[test]
    fn liste_commune_des_noms_de_fichiers() {
        let fichier = crate::texte::tests::listed("fichier");
        let differ: Vec<String> = crate::texte::tests::all_chars()
            .filter(|&c| {
                let name = c.to_string();
                (visible_name(&name) != name) != fichier(c)
            })
            .map(|c| format!("U+{:04X}", c as u32))
            .collect();
        assert!(differ.is_empty(), "hors de la liste commune : {differ:?}");
    }

    #[test]
    fn format_characters() {
        // Ceux qui changent le sens d'écriture, tous, et les séparateurs de ligne et de paragraphe.
        let bidi = ['\u{061C}', '\u{200E}', '\u{200F}']
            .into_iter()
            .chain('\u{202A}'..='\u{202E}')
            .chain('\u{2066}'..='\u{2069}')
            .chain(['\u{2028}', '\u{2029}']);
        for c in bidi {
            assert!(is_format(c), "U+{:04X}", c as u32);
        }
        // Les lettres (hébreu et arabe compris), les chiffres, les espaces visibles et les emojis restent.
        for c in ['a', 'é', 'Ж', '\u{05E9}', '\u{0628}', '中', '7', ' ', '\u{a0}', '_', '😀'] {
            assert!(!is_format(c), "U+{:04X}", c as u32);
        }
    }

    /// La zone d'Internet écrite à côté du fichier : sous Windows, ce chemin est
    /// le flux NTFS du fichier.
    #[test]
    fn internet_zone_stream() {
        let dir = std::env::temp_dir().join(format!("alpaga-zone-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rapport.pdf");
        fs::write(&path, b"%PDF").unwrap();
        mark_internet_zone(&path).unwrap();
        let zone = fs::read_to_string(dir.join("rapport.pdf:Zone.Identifier"));
        let content = fs::read(&path);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(zone.unwrap(), "[ZoneTransfer]\r\nZoneId=3\r\n");
        assert_eq!(content.unwrap(), b"%PDF");
    }

    /// Le fichier enregistré porte `com.apple.quarantine`, avec le drapeau des
    /// fichiers téléchargés (0x0001) que vérifie Gatekeeper.
    #[cfg(target_os = "macos")]
    #[test]
    fn saved_files_are_quarantined() {
        let dir = std::env::temp_dir().join(format!("alpaga-quarantaine-{}", std::process::id()));
        let path = write_new(&dir, "rapport.pdf", b"%PDF").unwrap();
        let read = std::process::Command::new("/usr/bin/xattr")
            .args(["-p", "com.apple.quarantine"])
            .arg(&path)
            .output()
            .unwrap();
        let _ = fs::remove_dir_all(&dir);
        let value = String::from_utf8_lossy(&read.stdout).trim().to_owned();
        assert!(read.status.success(), "pas de com.apple.quarantine");
        let flags = u32::from_str_radix(value.split(';').next().unwrap_or_default(), 16).unwrap();
        assert_eq!(flags & 0x0001, 0x0001, "{value}");
    }

    /// Le flux Zone.Identifier, lu après l'enregistrement.
    #[cfg(windows)]
    #[test]
    fn saved_files_carry_the_internet_zone() {
        let dir = std::env::temp_dir().join(format!("alpaga-zone-enregistre-{}", std::process::id()));
        let path = write_new(&dir, "rapport.pdf", b"%PDF").unwrap();
        let zone = fs::read_to_string(dir.join("rapport.pdf:Zone.Identifier"));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(zone.unwrap(), "[ZoneTransfer]\r\nZoneId=3\r\n");
        assert_eq!(path, dir.join("rapport.pdf"));
    }

    #[test]
    fn copies_are_numbered() {
        let dir = std::env::temp_dir().join(format!("alpaga-telechargements-{}", std::process::id()));
        let first = write_new(&dir, "plan.png", b"1").unwrap();
        assert_eq!(write_new(&dir, "plan.png", b"2").unwrap(), dir.join("plan (1).png"));
        assert_eq!(write_new(&dir, "plan.png", b"3").unwrap(), dir.join("plan (2).png"));
        write_new(&dir, "LISEZ-MOI", b"4").unwrap();
        assert_eq!(write_new(&dir, "LISEZ-MOI", b"5").unwrap(), dir.join("LISEZ-MOI (1)"));
        // Le premier fichier n'a pas été écrasé.
        assert_eq!(fs::read(&first).unwrap(), b"1");
        let _ = fs::remove_dir_all(&dir);
    }

    async fn answer(server: &MatrixMockServer, media_id: &str, status: u16, body: Value) {
        Mock::given(method("GET"))
            .and(path(format!("/_matrix/media_proxy/unstable/scan/example.org/{media_id}")))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(server.server())
            .await;
    }

    #[tokio::test]
    async fn verdicts_of_the_scanner() {
        let (server, client) = scanner().await;
        Mock::given(method("GET"))
            .and(path("/_matrix/media_proxy/unstable/scan/example.org/sain"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "clean": true, "info": "File is clean" })))
            .expect(1)
            .named("une seule analyse par fichier")
            .mount(server.server())
            .await;
        let virus = json!({ "reason": "MCS_MEDIA_NOT_CLEAN", "info": "***VIRUS DETECTED***" });
        answer(&server, "virus", 403, virus).await;
        answer(&server, "macro", 403, json!({ "reason": "MCS_MIME_TYPE_FORBIDDEN", "info": "" })).await;
        answer(&server, "douteux", 200, json!({ "clean": false, "info": "" })).await;
        answer(&server, "absent", 404, json!({ "reason": "M_NOT_FOUND", "info": "Not found" })).await;
        let antivirus = Antivirus::default();

        assert_eq!(antivirus.check(&client, &file(plain("sain"))).await.unwrap(), Verdict::Clean);
        assert_eq!(antivirus.check(&client, &file(plain("sain"))).await.unwrap(), Verdict::Clean);
        for refused in ["virus", "macro", "douteux"] {
            assert_eq!(antivirus.check(&client, &file(plain(refused))).await.unwrap(), Verdict::Blocked, "{refused}");
        }
        // Une vignette refusée bloque l'image entière.
        let with_thumbnail = image(plain("sain"), Some(plain("virus")));
        assert_eq!(antivirus.check(&client, &with_thumbnail).await.unwrap(), Verdict::Blocked);
        // Analyse impossible : pas de verdict, et rien de retenu.
        assert!(antivirus.check(&client, &file(plain("absent"))).await.is_err());
        assert!(!antivirus.verdicts.lock().unwrap().contains_key("mxc://example.org/absent"));
    }

    /// Le proxy a changé de clé : Alpaga la redemande et recommence, une fois.
    #[tokio::test]
    async fn encrypted_file_after_a_key_change() {
        let (server, client) = scanner().await;
        let old = PkDecryption::new();
        let current = Arc::new(PkDecryption::new());
        for (key, times) in [(old.public_key(), Some(1)), (current.public_key(), None)] {
            let mock = Mock::given(method("GET"))
                .and(path("/_matrix/media_proxy/unstable/public_key"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "public_key": key.to_base64() })));
            match times {
                Some(times) => mock.up_to_n_times(times).mount(server.server()).await,
                None => mock.mount(server.server()).await,
            }
        }
        let scanner_key = current.clone();
        Mock::given(method("POST"))
            .and(path("/_matrix/media_proxy/unstable/scan_encrypted"))
            .respond_with(move |request: &Request| {
                let body: Value = serde_json::from_slice(&request.body).unwrap();
                let sealed = &body["encrypted_body"];
                let field = |name: &str| sealed[name].as_str().unwrap().to_owned();
                let message = Message::from_base64(&field("ciphertext"), &field("mac"), &field("ephemeral")).unwrap();
                match scanner_key.decrypt(&message) {
                    Ok(plain) => {
                        let plain: Value = serde_json::from_slice(&plain).unwrap();
                        let clean = plain["file"]["url"] == "mxc://example.org/chiffre";
                        ResponseTemplate::new(200).set_body_json(json!({ "clean": clean, "info": "" }))
                    }
                    Err(_) => ResponseTemplate::new(403)
                        .set_body_json(json!({ "reason": "MCS_BAD_DECRYPTION", "info": "Failed to decrypt" })),
                }
            })
            .expect(2)
            .mount(server.server())
            .await;
        let antivirus = Antivirus::default();

        let encrypted = file(MediaSource::Encrypted(Box::new(encrypted_file())));
        assert_eq!(antivirus.check(&client, &encrypted).await.unwrap(), Verdict::Clean);
        assert_eq!(*antivirus.public_key.lock().unwrap(), Some(current.public_key()));
    }

    fn encrypted_file() -> EncryptedFile {
        serde_json::from_value(serde_json::json!({
            "v": "v2",
            "url": "mxc://example.org/chiffre",
            "key": { "alg": "A256CTR", "ext": true, "k": "qcHVMSgYg-71CauWBezXI5qkaRb0LuIy-Wx5kIaHMIA", "key_ops": ["encrypt", "decrypt"], "kty": "oct" },
            "iv": "X85+XgHN+HEAAAAAAAAAAA",
            "hashes": { "sha256": "5qG4fFnbbVdlAB1Q72JDKwCagV6Dbkx9uds4rSak37c" },
        }))
        .unwrap()
    }

    /// Le proxy, qui a la clé secrète, retrouve `{"file": …}` tel quel.
    #[test]
    fn the_scanner_reads_the_encrypted_keys() {
        let scanner = PkDecryption::new();
        let file = encrypted_file();
        let body = encrypted_body(scanner.public_key(), &file).unwrap();
        let message = Message::from_base64(&body.ciphertext, &body.mac, &body.ephemeral).unwrap();
        let plain: serde_json::Value = serde_json::from_slice(&scanner.decrypt(&message).unwrap()).unwrap();
        assert_eq!(plain, serde_json::json!({ "file": serde_json::to_value(&file).unwrap() }));
        // Les clés ne passent jamais en clair.
        let sent = serde_json::to_string(&ScanEncryptedBody { encrypted_body: body }).unwrap();
        assert!(!sent.contains("qcHVMSgYg"), "{sent}");
        assert!(sent.starts_with(r#"{"encrypted_body":{"ciphertext":""#), "{sent}");
    }

    #[test]
    fn preview_prefers_the_sender_thumbnail() {
        let plain = MediaSource::Plain(OwnedMxcUri::from("mxc://example.org/image"));
        let thumbnail = MediaSource::Plain(OwnedMxcUri::from("mxc://example.org/vignette"));
        let encrypted = MediaSource::Encrypted(Box::new(encrypted_file()));

        let with_thumbnail = preview(&image(plain.clone(), Some(thumbnail)));
        assert_eq!(mxc_of(&with_thumbnail.source), "mxc://example.org/vignette");
        assert!(matches!(with_thumbnail.format, MediaFormat::File));

        // Image en clair : le serveur en fait une vignette.
        let server = preview(&image(plain, None));
        assert!(matches!(server.format, MediaFormat::Thumbnail(_)));

        // Image chiffrée sans vignette : le serveur ne peut pas la réduire.
        let whole = preview(&image(encrypted, None));
        assert_eq!(mxc_of(&whole.source), "mxc://example.org/chiffre");
        assert!(matches!(whole.format, MediaFormat::File));
    }
}
