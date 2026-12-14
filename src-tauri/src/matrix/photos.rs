//! Photos envoyées sans leurs métadonnées (#365). Une photo prise au téléphone
//! garde dans son fichier la position GPS, l'appareil et la date : tous les
//! membres du salon les recevraient. Avant l'envoi, le moteur retire :
//!
//! - **JPEG** : le segment EXIF (position, appareil, dates, vignette de la
//!   photo d'origine), le XMP (qui peut répéter la position), l'IPTC (lieux,
//!   légendes) et les commentaires. Seule l'orientation est gardée, dans un
//!   EXIF réduit à elle : sans elle, une photo prise en portrait arriverait
//!   couchée. Le profil de couleur et le reste de l'image ne changent pas.
//!   Rien ne part après la fin de l'image (`FF D9`) : les « photos animées »
//!   y mettent une vidéo, avec son et parfois position, et les images
//!   secondaires (MPF) leurs propres métadonnées.
//! - **PNG** : les morceaux `eXIf` (sauf l'orientation, gardée de même),
//!   `tEXt`, `zTXt` et `iTXt`.
//! - **WebP** : les morceaux `EXIF` et `XMP `. Les navigateurs n'y lisent pas
//!   l'orientation : elle n'est pas gardée.
//! - **GIF** (#370) : les commentaires et les blocs d'application, sauf la
//!   boucle d'une animation et le profil de couleur. Le XMP (`XMP DataXMP`)
//!   peut contenir une position. Rien ne part après la fin (`3B`).
//! - **HEIC, HEIF, AVIF** (#370) : l'élément EXIF et l'élément XMP de la boîte
//!   `meta`, effacés sur place. L'EXIF est réduit à l'orientation, le XMP mis
//!   en blancs. La taille du fichier ne change pas : les positions des autres
//!   éléments, l'image comprise, restent justes. Un HEIC part en fichier
//!   joint, pas en image (`uploads.rs`) : la page n'en montre pas d'aperçu.
//!
//! Le format se lit aux premiers octets du fichier (`image_type`, #370), pas
//! au type annoncé par le navigateur, qui vient du nom : une photo renommée
//! part aussi sans ses métadonnées.
//!
//! Sans dépendance : ces formats se découpent en blocs, que l'on garde, que
//! l'on retire ou que l'on efface, sans décoder l'image. Un fichier qui ne se
//! découpe pas comme prévu n'est pas nettoyé : l'envoi demande d'abord à
//! l'agent (`uploads.rs`, #450), comme pour les formats que le moteur ne sait
//! pas nettoyer, dont le TIFF, le DNG et le CR3 (photos brutes).

use std::collections::{HashMap, HashSet};

/// La photo sans ses métadonnées, selon son format (`image_type`). `None` si
/// elle ne se découpe pas comme prévu : elle garde peut-être sa position, et
/// l'envoi demande d'abord à l'agent (#450).
pub(super) fn cleaned(mimetype: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    match mimetype {
        "image/jpeg" => jpeg(bytes),
        "image/png" => png(bytes),
        "image/webp" => webp(bytes),
        "image/gif" => gif(bytes),
        "image/heic" | "image/heif" | "image/avif" => heif(bytes),
        _ => None,
    }
}

/// Pour les essais : le fichier sans ses métadonnées, ou tel quel.
#[cfg(test)]
pub(super) fn without_metadata(mimetype: &str, bytes: Vec<u8>) -> Vec<u8> {
    cleaned(mimetype, &bytes).unwrap_or(bytes)
}

/// Valeur de l'orientation (1 à 8) dans un EXIF (en-tête TIFF), s'il y en a une.
fn exif_orientation(tiff: &[u8]) -> Option<u16> {
    let big = match tiff.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let u16_at = |at: usize| {
        let b = tiff.get(at..at.checked_add(2)?)?;
        Some(if big { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) })
    };
    let u32_at = |at: usize| {
        let b: [u8; 4] = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
    };
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = usize::try_from(u32_at(4)?).ok()?;
    let count = usize::from(u16_at(ifd)?);
    (0..count)
        .find_map(|i| {
            let entry = ifd.checked_add(2 + i * 12)?;
            // Étiquette 0x0112, de type SHORT : la valeur est dans l'entrée.
            (u16_at(entry)? == 0x0112 && u16_at(entry + 2)? == 3).then(|| u16_at(entry + 8)).flatten()
        })
        .filter(|value| (1..=8).contains(value))
}

/// Un EXIF (en-tête TIFF) qui ne contient que l'orientation.
fn orientation_only(orientation: u16) -> Vec<u8> {
    [
        b"MM\0\x2a".as_slice(),     // gros-boutiste, 42
        &8u32.to_be_bytes(),        // premier répertoire juste après
        &1u16.to_be_bytes(),        // une seule entrée :
        &0x0112u16.to_be_bytes(),   // l'orientation,
        &3u16.to_be_bytes(),        // de type SHORT,
        &1u32.to_be_bytes(),        // une valeur,
        &orientation.to_be_bytes(), // la voici,
        &[0, 0],                    // bourrage,
        &0u32.to_be_bytes(),        // pas de répertoire suivant
    ]
    .concat()
}

/// JPEG : suite de segments jusqu'au début de l'image (SOS), puis l'image.
fn jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&bytes[..2]);
    let mut pos = 2;
    // Où remettre l'EXIF réduit : à la place du premier EXIF.
    let mut exif_at = None;
    let mut orientation = None;
    loop {
        if *bytes.get(pos)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(pos + 1)?;
        match marker {
            // Octet de remplissage avant un marqueur.
            0xFF => {
                pos += 1;
                continue;
            }
            // Marqueurs sans longueur.
            0x01 | 0xD0..=0xD8 => {
                out.extend_from_slice(&bytes[pos..pos + 2]);
                pos += 2;
                continue;
            }
            // Fin de l'image : ce qui suit ne part pas.
            0xD9 => {
                out.extend_from_slice(&bytes[pos..pos + 2]);
                break;
            }
            _ => {}
        }
        let len = usize::from(u16::from_be_bytes([*bytes.get(pos + 2)?, *bytes.get(pos + 3)?]));
        let end = pos.checked_add(2 + len)?;
        if len < 2 {
            return None;
        }
        let segment = bytes.get(pos..end)?;
        let payload = &segment[4..];
        let drop = match marker {
            0xE1 if payload.starts_with(b"Exif\0\0") => {
                orientation = orientation.or_else(|| exif_orientation(&payload[6..]));
                exif_at.get_or_insert(out.len());
                true
            }
            // XMP, et sa suite (« extension »).
            0xE1 if payload.starts_with(b"http://ns.adobe.com/") => true,
            // Photoshop et IPTC ; commentaires.
            0xED | 0xFE => true,
            _ => false,
        };
        if !drop {
            out.extend_from_slice(segment);
        }
        pos = end;
        // Début d'une passe : ses données compressées, jusqu'au marqueur
        // suivant (autre passe d'un JPEG progressif, ou fin de l'image). Sans
        // marqueur, fichier tronqué : le reste part tel quel.
        if marker == 0xDA {
            match next_marker(bytes, pos) {
                Some(at) => {
                    out.extend_from_slice(&bytes[pos..at]);
                    pos = at;
                }
                None => {
                    out.extend_from_slice(&bytes[pos..]);
                    break;
                }
            }
        }
    }
    if let (Some(at), Some(orientation)) = (exif_at, orientation.filter(|value| *value != 1)) {
        let tiff = orientation_only(orientation);
        let len = u16::try_from(2 + 6 + tiff.len()).ok()?;
        let segment = [[0xFF, 0xE1].as_slice(), &len.to_be_bytes(), b"Exif\0\0", &tiff].concat();
        out.splice(at..at, segment);
    }
    Some(out)
}

/// Position du prochain marqueur dans des données compressées. Un `FF` y est
/// suivi de `00` (un octet `FF` des données), de `FF` (remplissage) ou d'un
/// `RSTn` ; tout autre octet en fait un marqueur.
fn next_marker(bytes: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    loop {
        let found = at + bytes.get(at..)?.iter().position(|&byte| byte == 0xFF)?;
        match *bytes.get(found + 1)? {
            0x00 | 0xD0..=0xD7 => at = found + 2,
            0xFF => at = found + 1,
            _ => return Some(found),
        }
    }
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// PNG : la signature, puis des morceaux jusqu'à `IEND`.
fn png(bytes: &[u8]) -> Option<Vec<u8>> {
    if !bytes.starts_with(PNG_SIGNATURE) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(PNG_SIGNATURE);
    let mut pos = PNG_SIGNATURE.len();
    let mut exif_at = None;
    let mut orientation = None;
    loop {
        let len = usize::try_from(u32::from_be_bytes(bytes.get(pos..pos + 4)?.try_into().ok()?)).ok()?;
        let end = pos.checked_add(12)?.checked_add(len)?;
        let chunk = bytes.get(pos..end)?;
        match &chunk[4..8] {
            b"eXIf" => {
                orientation = orientation.or_else(|| exif_orientation(&chunk[8..8 + len]));
                exif_at.get_or_insert(out.len());
            }
            b"tEXt" | b"zTXt" | b"iTXt" => {}
            b"IEND" => {
                out.extend_from_slice(&bytes[pos..]);
                break;
            }
            _ => out.extend_from_slice(chunk),
        }
        pos = end;
    }
    if let (Some(at), Some(orientation)) = (exif_at, orientation.filter(|value| *value != 1)) {
        out.splice(at..at, png_chunk(b"eXIf", &orientation_only(orientation)));
    }
    Some(out)
}

/// Un morceau PNG : longueur, type, données et somme de contrôle.
fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    let crc = crc32(kind.iter().chain(data));
    [len.to_be_bytes().as_slice(), kind, data, &crc.to_be_bytes()].concat()
}

/// CRC-32 des morceaux PNG (polynôme 0xEDB88320).
fn crc32<'a>(bytes: impl IntoIterator<Item = &'a u8>) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// WebP : un conteneur RIFF de morceaux. Le morceau `VP8X` dit par deux
/// drapeaux si l'EXIF et le XMP sont là : ils sont baissés.
fn webp(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WEBP" {
        return None;
    }
    let declared = usize::try_from(u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?)).ok()?;
    // La taille déclarée tient dans le fichier et laisse la place d'un morceau
    // au moins ; sinon, fichier abîmé : il part tel quel.
    let riff_end = declared.checked_add(8)?;
    if riff_end < 20 || riff_end > bytes.len() {
        return None;
    }
    let mut chunks = Vec::with_capacity(riff_end);
    let mut pos = 12;
    while pos < riff_end {
        let data = pos.checked_add(8)?;
        if data > riff_end {
            return None;
        }
        let size = usize::try_from(u32::from_le_bytes(bytes.get(pos + 4..data)?.try_into().ok()?)).ok()?;
        let end = data.checked_add(size)?;
        // Un morceau qui déborde : fichier abîmé, il part tel quel.
        if end > riff_end {
            return None;
        }
        // Un morceau de taille impaire est suivi d'un octet de bourrage, qui
        // manque parfois au dernier.
        let end = end.checked_add(size & 1)?.min(riff_end);
        let chunk = &bytes[pos..end];
        match &chunk[..4] {
            b"EXIF" | b"XMP " => {}
            b"VP8X" if chunk.len() > 8 => {
                let mut chunk = chunk.to_vec();
                chunk[8] &= !(0x08 | 0x04);
                chunks.extend_from_slice(&chunk);
            }
            _ => chunks.extend_from_slice(chunk),
        }
        pos = end;
    }
    let size = u32::try_from(4 + chunks.len()).ok()?;
    Some([b"RIFF".as_slice(), &size.to_le_bytes(), b"WEBP", &chunks].concat())
}

/// Format d'une image, d'après ses premiers octets (#370). Le type que donne
/// le navigateur vient du nom du fichier : une photo renommée garderait
/// sinon ses métadonnées, et un fichier quelconque partirait en image.
pub(super) fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(PNG_SIGNATURE) {
        Some("image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.get(..4) == Some(b"RIFF".as_slice()) && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        Some("image/webp")
    } else {
        heif_type(bytes)
    }
}

/// HEIC, AVIF ou autre HEIF : une boîte `ftyp` en tête, dont une marque le
/// dit (la principale, ou l'une des compatibles).
fn heif_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.get(4..8)? != b"ftyp" {
        return None;
    }
    let size = usize::try_from(u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?)).ok()?;
    // Marque principale, version, puis les marques compatibles.
    let ftyp = bytes.get(8..size)?;
    let (compatible, _) = ftyp.get(8..).unwrap_or_default().as_chunks::<4>();
    ftyp.get(..4).into_iter().chain(compatible.iter().map(|brand| brand.as_slice())).find_map(|brand| match brand {
        b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" => Some("image/heic"),
        b"avif" | b"avis" => Some("image/avif"),
        b"mif1" | b"msf1" => Some("image/heif"),
        _ => None,
    })
}

/// GIF : l'en-tête et la palette, puis des blocs jusqu'à la fin (`3B`). Les
/// commentaires (`21 FE`) et les blocs d'application (`21 FF`) ne partent
/// pas, sauf la boucle d'une animation et le profil de couleur : le XMP
/// (`XMP DataXMP`) peut contenir une position. Rien ne part après la fin.
fn gif(bytes: &[u8]) -> Option<Vec<u8>> {
    if !bytes.starts_with(b"GIF87a") && !bytes.starts_with(b"GIF89a") {
        return None;
    }
    // Taille d'une palette, d'après l'octet de drapeaux qui l'annonce.
    let palette = |flags: u8| if flags & 0x80 == 0 { 0 } else { 3 << ((flags & 0x07) + 1) };
    // En-tête, description de l'écran, palette globale.
    let mut pos = 13 + palette(*bytes.get(10)?);
    let mut out = bytes.get(..pos)?.to_vec();
    // Sans marque de fin, la fin des données en tient lieu.
    while let Some(&block) = bytes.get(pos) {
        let end = match block {
            0x3B => break,
            0x21 => {
                let end = sub_blocks_end(bytes, pos + 2)?;
                let kept = match *bytes.get(pos + 1)? {
                    // Délai d'une animation et transparence ; texte dans l'image.
                    0xF9 | 0x01 => true,
                    0xFF => {
                        bytes.get(pos + 2) == Some(&11)
                            && matches!(
                                bytes.get(pos + 3..pos + 14),
                                Some(b"NETSCAPE2.0" | b"ANIMEXTS1.0" | b"ICCRGBG1012")
                            )
                    }
                    // Commentaires, et ce qu'on ne connaît pas.
                    _ => false,
                };
                if !kept {
                    pos = end;
                    continue;
                }
                end
            }
            // Une image : sa description (10 octets), sa palette, la taille de
            // son code, puis ses données.
            0x2C => sub_blocks_end(bytes, pos + 10 + palette(*bytes.get(pos + 9)?) + 1)?,
            _ => return None,
        };
        out.extend_from_slice(bytes.get(pos..end)?);
        pos = end;
    }
    out.push(0x3B);
    Some(out)
}

/// Fin d'une suite de sous-blocs GIF (un octet de taille, puis les données),
/// close par un bloc vide.
fn sub_blocks_end(bytes: &[u8], mut pos: usize) -> Option<usize> {
    loop {
        let size = usize::from(*bytes.get(pos)?);
        pos += 1;
        if size == 0 {
            return Some(pos);
        }
        pos += size;
    }
}

/// HEIC, HEIF et AVIF : un conteneur de boîtes (ISOBMFF). La boîte `meta`
/// décrit les éléments du fichier (`iinf`) et situe leurs octets (`iloc`) :
/// la position est dans l'élément `Exif`, et un élément XMP (`mime`,
/// `application/rdf+xml`) peut la répéter. Leurs octets sont effacés sur
/// place : rien ne bouge, et les positions des autres éléments, l'image
/// comprise, restent justes.
fn heif(bytes: &[u8]) -> Option<Vec<u8>> {
    let top = iso_boxes(bytes, 0, bytes.len())?;
    // Sans `meta` ni `iinf`, aucun élément : rien à effacer.
    let Some(meta) = top.iter().find(|b| &b.kind == b"meta") else { return Some(bytes.to_vec()) };
    // `meta` : version et drapeaux, puis ses boîtes.
    let children = iso_boxes(bytes, meta.body.checked_add(4)?, meta.end)?;
    let child = |kind: &[u8; 4]| children.iter().find(|b| &b.kind == kind);
    let Some(iinf) = child(b"iinf") else { return Some(bytes.to_vec()) };
    let items = heif_metadata(bytes, iinf)?;
    let wanted: HashSet<u64> = items.iter().map(|&(id, _)| id).collect();
    let locations = match child(b"iloc") {
        Some(iloc) => heif_locations(bytes, iloc, &wanted)?,
        None => HashMap::new(),
    };
    let mut out = bytes.to_vec();
    // Toutes les métadonnées ensemble tiennent dans le fichier : des morceaux
    // répétés à dessein, ou d'innombrables éléments, ne se recopient pas sans
    // fin (relecture de #370).
    let mut budget = bytes.len();
    for (id, metadata) in items {
        // Situé deux fois, un élément est effacé aux deux endroits.
        for location in locations.get(&id)? {
            // Les octets sont dans le fichier, ou dans les données de `idat`.
            let origin = match location.method {
                0 => 0,
                1 => child(b"idat")?.body,
                _ => return None,
            };
            let ranges = location
                .extents
                .iter()
                .map(|&(offset, length)| {
                    let start = origin.checked_add(usize::try_from(offset).ok()?)?;
                    let end = start.checked_add(usize::try_from(length).ok()?)?;
                    // Longueur nulle : « jusqu'à la fin », que l'on ne suit pas.
                    (length > 0 && end <= bytes.len()).then_some(start..end)
                })
                .collect::<Option<Vec<_>>>()?;
            let total = ranges.iter().try_fold(0usize, |total, range| total.checked_add(range.len()))?;
            budget = budget.checked_sub(total)?;
            let item: Vec<u8> = ranges.iter().flat_map(|range| bytes[range.clone()].iter().copied()).collect();
            let mut replaced = match metadata {
                Metadata::Exif => heif_exif(&item),
                Metadata::Xmp => vec![b' '; item.len()],
            }
            .into_iter();
            for range in ranges {
                for byte in &mut out[range] {
                    *byte = replaced.next().unwrap_or(0);
                }
            }
        }
    }
    Some(out)
}

/// L'élément EXIF d'un HEIF réduit à l'orientation, à la même taille. Ses
/// 4 premiers octets disent où commence l'en-tête TIFF, après un éventuel
/// `Exif\0\0`. Sans orientation, un EXIF sans aucune entrée.
fn heif_exif(item: &[u8]) -> Vec<u8> {
    let tiff = item
        .get(..4)
        .and_then(|skip| usize::try_from(u32::from_be_bytes(skip.try_into().ok()?)).ok())
        .and_then(|skip| item.get(4usize.checked_add(skip)?..));
    let tiff = match tiff.and_then(exif_orientation).filter(|value| *value != 1) {
        Some(orientation) => orientation_only(orientation),
        None => [b"MM\0\x2a".as_slice(), &8u32.to_be_bytes(), &0u16.to_be_bytes(), &0u32.to_be_bytes()].concat(),
    };
    let mut replaced = [0u32.to_be_bytes().as_slice(), &tiff].concat();
    // Trop petit pour le contenir : l'élément est mis à zéro.
    if replaced.len() > item.len() {
        replaced.clear();
    }
    replaced.resize(item.len(), 0);
    replaced
}

/// Boîte ISOBMFF : où elle commence, son type, et où sont ses données.
/// Partagée avec les vidéos (`videos.rs`, #400).
pub(super) struct IsoBox {
    pub(super) start: usize,
    pub(super) kind: [u8; 4],
    pub(super) body: usize,
    pub(super) end: usize,
}

/// Les boîtes de `bytes[start..end]`, à la suite. Une boîte qui déborde :
/// fichier abîmé.
pub(super) fn iso_boxes(bytes: &[u8], start: usize, end: usize) -> Option<Vec<IsoBox>> {
    let mut boxes = Vec::new();
    let mut pos = start;
    while pos < end {
        let size = u32::from_be_bytes(bytes.get(pos..pos.checked_add(4)?)?.try_into().ok()?);
        let kind: [u8; 4] = bytes.get(pos + 4..pos + 8)?.try_into().ok()?;
        let (body, box_end) = match size {
            // Jusqu'à la fin de ce qui la contient.
            0 => (pos + 8, end),
            // Taille sur 8 octets, après le type.
            1 => {
                let large = u64::from_be_bytes(bytes.get(pos + 8..pos + 16)?.try_into().ok()?);
                (pos + 16, pos.checked_add(usize::try_from(large).ok()?)?)
            }
            size => (pos + 8, pos.checked_add(usize::try_from(size).ok()?)?),
        };
        if body > box_end || box_end > end {
            return None;
        }
        boxes.push(IsoBox { start: pos, kind, body, end: box_end });
        pos = box_end;
    }
    Some(boxes)
}

/// Lecture de nombres gros-boutistes, à la suite, dans une boîte.
pub(super) struct Reader<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) pos: usize,
    pub(super) end: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        if end > self.end {
            return None;
        }
        let taken = self.bytes.get(self.pos..end)?;
        self.pos = end;
        Some(taken)
    }

    /// Un nombre sur `len` octets, 8 au plus ; zéro sur 0 octet.
    pub(super) fn uint(&mut self, len: usize) -> Option<u64> {
        if len > 8 {
            return None;
        }
        Some(self.take(len)?.iter().fold(0, |n, &byte| n << 8 | u64::from(byte)))
    }
}

/// Élément de métadonnées d'un HEIF.
#[derive(Clone, Copy)]
enum Metadata {
    Exif,
    Xmp,
}

/// Les éléments de métadonnées que décrit `iinf`, avec leur identifiant :
/// `Exif`, et le XMP (type `mime`, `application/rdf+xml`).
fn heif_metadata(bytes: &[u8], iinf: &IsoBox) -> Option<Vec<(u64, Metadata)>> {
    let version = *bytes.get(iinf.body)?;
    // Version et drapeaux, puis le nombre d'éléments, sur 2 ou 4 octets.
    let first = iinf.body.checked_add(if version == 0 { 6 } else { 8 })?;
    let mut items = Vec::new();
    for infe in iso_boxes(bytes, first, iinf.end)?.iter().filter(|b| &b.kind == b"infe") {
        let mut r = Reader { bytes, pos: infe.body, end: infe.end };
        let version = r.uint(1)?;
        r.take(3)?;
        // Versions 0 et 1 : sans type d'élément, donc ni EXIF ni XMP.
        if version < 2 {
            continue;
        }
        let id = r.uint(if version == 2 { 2 } else { 4 })?;
        r.take(2)?;
        let kind: [u8; 4] = r.take(4)?.try_into().ok()?;
        // Le nom de l'élément, terminé par un zéro, puis, pour `mime`, son type.
        let rest = bytes.get(r.pos..infe.end)?;
        let content_type = rest.split(|&byte| byte == 0).nth(1).unwrap_or_default();
        match &kind {
            b"Exif" => items.push((id, Metadata::Exif)),
            b"mime" if content_type == b"application/rdf+xml" => items.push((id, Metadata::Xmp)),
            _ => {}
        }
    }
    Some(items)
}

/// Où sont les octets d'un élément, d'après `iloc` : façon de les situer (0 :
/// dans le fichier, 1 : dans `idat`) et morceaux (position, longueur).
struct Location {
    method: u64,
    extents: Vec<(u64, u64)>,
}

/// Les emplacements des éléments `wanted`, par identifiant. Ceux des autres
/// éléments sont lus, pas gardés.
fn heif_locations(bytes: &[u8], iloc: &IsoBox, wanted: &HashSet<u64>) -> Option<HashMap<u64, Vec<Location>>> {
    let mut r = Reader { bytes, pos: iloc.body, end: iloc.end };
    let version = r.uint(1)?;
    r.take(3)?;
    // Tailles, en octets, des positions, des longueurs, de la base et de l'index.
    let sizes = r.uint(2)?;
    let size = |shift: u32| usize::try_from((sizes >> shift) & 0xF).ok();
    let (offset_size, length_size, base_size) = (size(12)?, size(8)?, size(4)?);
    // Sans longueur, un morceau irait « jusqu'à la fin », que l'on ne suit
    // pas, et il ne lirait aucun octet : 65 535 morceaux par élément, pour
    // des milliers d'éléments, se liraient sans fin (relecture de #370). Avec
    // une longueur, chaque morceau lit au moins un octet de la boîte.
    if length_size == 0 {
        return None;
    }
    let index_size = if version == 1 || version == 2 { size(0)? } else { 0 };
    let wide = if version < 2 { 2 } else { 4 };
    let count = r.uint(wide)?;
    let mut locations: HashMap<u64, Vec<Location>> = HashMap::new();
    for _ in 0..count {
        let id = r.uint(wide)?;
        let method = if version == 1 || version == 2 { r.uint(2)? & 0xF } else { 0 };
        r.take(2)?;
        let base = r.uint(base_size)?;
        let keep = wanted.contains(&id);
        let mut extents = Vec::new();
        for _ in 0..r.uint(2)? {
            r.uint(index_size)?;
            let offset = r.uint(offset_size)?;
            let length = r.uint(length_size)?;
            if keep {
                extents.push((base.checked_add(offset)?, length));
            }
        }
        if keep {
            locations.entry(id).or_default().push(Location { method, extents });
        }
    }
    Some(locations)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Un EXIF comme celui d'un téléphone : orientation, appareil, et position
    /// dans son répertoire GPS.
    fn phone_exif(big: bool, orientation: u16) -> Vec<u8> {
        let u16b = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let u32b = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let mut tiff = Vec::new();
        tiff.extend_from_slice(if big { b"MM" } else { b"II" });
        tiff.extend_from_slice(&u16b(42));
        tiff.extend_from_slice(&u32b(8));
        // IFD0 : trois entrées.
        tiff.extend_from_slice(&u16b(3));
        // Make (ASCII, 6 octets, à l'offset 50).
        tiff.extend_from_slice(&u16b(0x010F));
        tiff.extend_from_slice(&u16b(2));
        tiff.extend_from_slice(&u32b(6));
        tiff.extend_from_slice(&u32b(50));
        // Orientation.
        tiff.extend_from_slice(&u16b(0x0112));
        tiff.extend_from_slice(&u16b(3));
        tiff.extend_from_slice(&u32b(1));
        tiff.extend_from_slice(&u16b(orientation));
        tiff.extend_from_slice(&[0, 0]);
        // Pointeur vers le répertoire GPS, à l'offset 56.
        tiff.extend_from_slice(&u16b(0x8825));
        tiff.extend_from_slice(&u16b(4));
        tiff.extend_from_slice(&u32b(1));
        tiff.extend_from_slice(&u32b(56));
        tiff.extend_from_slice(&u32b(0));
        assert_eq!(tiff.len(), 50);
        tiff.extend_from_slice(b"Phone\0");
        // Répertoire GPS : latitude « N » (étiquette 1, ASCII), puis le texte « GPS48N ».
        tiff.extend_from_slice(&u16b(1));
        tiff.extend_from_slice(&u16b(1));
        tiff.extend_from_slice(&u16b(2));
        tiff.extend_from_slice(&u32b(2));
        tiff.extend_from_slice(b"N\0\0\0");
        tiff.extend_from_slice(&u32b(0));
        tiff.extend_from_slice(b"GPS48N");
        tiff
    }

    fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let len = u16::try_from(payload.len() + 2).unwrap();
        [[0xFF, marker].as_slice(), &len.to_be_bytes(), payload].concat()
    }

    /// Une photo JPEG de téléphone, réduite à sa structure.
    fn phone_jpeg(big: bool, orientation: u16) -> Vec<u8> {
        [
            vec![0xFF, 0xD8],
            segment(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0"),
            segment(0xE1, &[b"Exif\0\0".as_slice(), &phone_exif(big, orientation)].concat()),
            segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta>GPS48N</x:xmpmeta>"),
            segment(0xE2, b"ICC_PROFILE\0\x01\x01profil"),
            segment(0xED, b"Photoshop 3.0\0IPTC Paris"),
            segment(0xFE, b"commentaire de l'appareil"),
            segment(0xDB, b"\0table"),
            segment(0xDA, b"\0\x01\x01\0"),
            b"donnees de l'image\xFF\0suite".to_vec(),
            vec![0xFF, 0xD9],
        ]
        .concat()
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|window| window == needle)
    }

    #[test]
    fn jpeg_sans_position_ni_metadonnees_sauf_l_orientation() {
        for big in [true, false] {
            let photo = phone_jpeg(big, 6);
            let sent = without_metadata("image/jpeg", photo.clone());
            for gone in [b"GPS48N".as_slice(), b"Phone", b"xmpmeta", b"IPTC", b"commentaire"] {
                assert!(!contains(&sent, gone), "{} encore là", String::from_utf8_lossy(gone));
            }
            // Gardés : JFIF, profil de couleur, tables, image.
            for kept in [b"JFIF".as_slice(), b"ICC_PROFILE", b"\0table", b"donnees de l'image\xFF\0suite\xFF\xD9"] {
                assert!(contains(&sent, kept), "{} perdu", String::from_utf8_lossy(kept));
            }
            // L'orientation, seule, à la place de l'EXIF : juste après JFIF.
            let exif_at = 4 + 16;
            assert_eq!(&sent[exif_at..exif_at + 2], &[0xFF, 0xE1]);
            assert_eq!(&sent[exif_at + 4..exif_at + 10], b"Exif\0\0");
            assert_eq!(exif_orientation(&sent[exif_at + 10..]), Some(6));
            assert!(sent.len() < photo.len());
        }
    }

    #[test]
    fn jpeg_droit_sans_exif_du_tout() {
        let sent = without_metadata("image/jpeg", phone_jpeg(true, 1));
        assert!(!contains(&sent, b"Exif"), "orientation 1 : rien à garder");
        assert!(contains(&sent, b"donnees de l'image"));
    }

    #[test]
    fn png_sans_textes_ni_exif_sauf_l_orientation() {
        let ihdr = png_chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
        let photo = [
            PNG_SIGNATURE.to_vec(),
            ihdr.clone(),
            png_chunk(b"eXIf", &phone_exif(false, 3)),
            png_chunk(b"tEXt", b"Comment\0GPS48N"),
            png_chunk(b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0<x:xmpmeta/>"),
            png_chunk(b"IDAT", b"image"),
            png_chunk(b"IEND", b""),
        ]
        .concat();
        let sent = without_metadata("image/png", photo);
        let expected = [
            PNG_SIGNATURE.to_vec(),
            ihdr,
            png_chunk(b"eXIf", &orientation_only(3)),
            png_chunk(b"IDAT", b"image"),
            png_chunk(b"IEND", b""),
        ]
        .concat();
        assert_eq!(sent, expected);
    }

    #[test]
    fn somme_de_controle_des_morceaux_png() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        // IEND, identique dans tous les PNG.
        assert_eq!(png_chunk(b"IEND", b""), [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
    }

    #[test]
    fn webp_sans_exif_ni_xmp() {
        let chunk = |kind: &[u8; 4], data: &[u8]| {
            let mut chunk = [kind.as_slice(), &u32::try_from(data.len()).unwrap().to_le_bytes(), data].concat();
            if data.len() % 2 == 1 {
                chunk.push(0);
            }
            chunk
        };
        let riff = |chunks: Vec<Vec<u8>>| {
            let body = chunks.concat();
            [b"RIFF".as_slice(), &u32::try_from(4 + body.len()).unwrap().to_le_bytes(), b"WEBP", &body].concat()
        };
        // VP8X : alpha (0x10), EXIF (0x08) et XMP (0x04).
        let vp8x = |flags: u8| chunk(b"VP8X", &[flags, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let photo = riff(vec![
            vp8x(0x10 | 0x08 | 0x04),
            chunk(b"VP8L", b"image"),
            chunk(b"EXIF", &phone_exif(false, 6)),
            chunk(b"XMP ", b"<x:xmpmeta>GPS48N</x:xmpmeta>"),
        ]);
        let sent = without_metadata("image/webp", photo);
        assert_eq!(sent, riff(vec![vp8x(0x10), chunk(b"VP8L", b"image")]));
    }

    /// Une « photo animée » : après la fin de l'image (`FF D9`), une seconde
    /// image avec son EXIF, puis une vidéo. Rien de cela ne part.
    #[test]
    fn jpeg_rien_apres_la_fin_de_l_image() {
        let photo = phone_jpeg(true, 6);
        let trailer = [phone_jpeg(false, 3), b"\0\0\0\x18ftypmp42 video GPS48N".to_vec()].concat();
        let sent = without_metadata("image/jpeg", [photo.clone(), trailer].concat());
        assert_eq!(sent, without_metadata("image/jpeg", photo));
        assert!(sent.ends_with(&[0xFF, 0xD9]));
        assert!(!contains(&sent, b"GPS48N") && !contains(&sent, b"ftyp"));
    }

    /// JPEG progressif : plusieurs passes, séparées par d'autres segments. La
    /// fin de l'image est le marqueur `FF D9`, pas deux octets d'une table.
    #[test]
    fn jpeg_progressif_garde_toutes_ses_passes() {
        let photo = [
            vec![0xFF, 0xD8],
            segment(0xDA, b"\0\x01\x01\0"),
            // Un octet FF des données (FF 00), un RST3, du remplissage.
            b"passe 1 \xFF\0 \xFF\xD3 \xFF\xFF".to_vec(),
            segment(0xC4, b"\x10table \xFF\xD9 de Huffman"),
            segment(0xDA, b"\0\x01\x02\0"),
            b"passe 2".to_vec(),
            vec![0xFF, 0xD9],
        ]
        .concat();
        assert_eq!(without_metadata("image/jpeg", photo.clone()), photo);
    }

    // Essais de robustesse proposés par QUALITE (relecture de #365) : aucune
    // entrée ne doit faire paniquer le moteur, qui s'arrêterait (`panic = "abort"`).

    fn sample_png() -> Vec<u8> {
        [
            PNG_SIGNATURE.to_vec(),
            png_chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]),
            png_chunk(b"eXIf", &phone_exif(false, 3)),
            png_chunk(b"tEXt", b"Comment\0GPS48N"),
            png_chunk(b"IDAT", b"image"),
            png_chunk(b"IEND", b""),
        ]
        .concat()
    }

    fn webp_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = [kind.as_slice(), &u32::try_from(data.len()).unwrap().to_le_bytes(), data].concat();
        if data.len() % 2 == 1 {
            chunk.push(0);
        }
        chunk
    }

    fn sample_webp() -> Vec<u8> {
        let body = [
            webp_chunk(b"VP8X", &[0x1C, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            webp_chunk(b"VP8L", b"image"),
            webp_chunk(b"EXIF", &phone_exif(false, 6)),
            webp_chunk(b"XMP ", b"<x:xmpmeta>GPS48N</x:xmpmeta>"),
        ]
        .concat();
        [b"RIFF".as_slice(), &u32::try_from(4 + body.len()).unwrap().to_le_bytes(), b"WEBP", &body].concat()
    }

    /// Une boîte ISOBMFF.
    fn iso_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [u32::try_from(8 + body.len()).unwrap().to_be_bytes().as_slice(), kind, body].concat()
    }

    /// Une photo HEIC d'iPhone, réduite à sa structure : l'image (élément 1),
    /// son EXIF avec l'orientation, l'appareil et la position (élément 2), et
    /// un XMP qui répète la position (élément 3). Leurs octets sont dans
    /// `mdat` ; ceux de l'EXIF dans `idat` avec `in_idat`.
    pub(in crate::matrix) fn phone_heic(in_idat: bool) -> Vec<u8> {
        let image = b"hevc-image-data".to_vec();
        let exif = [6u32.to_be_bytes().as_slice(), b"Exif\0\0", &phone_exif(true, 6)].concat();
        let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF>GPS48N</rdf:RDF></x:xmpmeta>".to_vec();
        let ftyp = iso_box(b"ftyp", b"heic\0\0\0\0mif1heic");
        let meta = |offsets: [usize; 3]| {
            let hdlr = iso_box(b"hdlr", &[[0u8; 8].as_slice(), b"pict", &[0; 12], b"\0"].concat());
            let pitm = iso_box(b"pitm", &[0, 0, 0, 0, 0, 1]);
            let infe = |id: u16, kind: &[u8; 4], content_type: &[u8]| {
                iso_box(
                    b"infe",
                    &[[2, 0, 0, 0].as_slice(), &id.to_be_bytes(), &[0, 0], kind, b"\0", content_type].concat(),
                )
            };
            let items =
                [infe(1, b"hvc1", b""), infe(2, b"Exif", b""), infe(3, b"mime", b"application/rdf+xml\0")].concat();
            let iinf = iso_box(b"iinf", &[[0, 0, 0, 0, 0, 3].as_slice(), &items].concat());
            // Version 1 : positions et longueurs sur 4 octets, sans base ni index.
            let entry = |id: u16, method: u16, offset: usize, length: usize| {
                let (offset, length) = (u32::try_from(offset).unwrap(), u32::try_from(length).unwrap());
                [
                    &id.to_be_bytes()[..],
                    &method.to_be_bytes(),
                    &[0, 0, 0, 1],
                    &offset.to_be_bytes(),
                    &length.to_be_bytes(),
                ]
                .concat()
            };
            let entries = [
                entry(1, 0, offsets[0], image.len()),
                entry(2, u16::from(in_idat), offsets[1], exif.len()),
                entry(3, 0, offsets[2], xmp.len()),
            ]
            .concat();
            let iloc = iso_box(b"iloc", &[[1, 0, 0, 0, 0x44, 0x00, 0, 3].as_slice(), &entries].concat());
            let idat = if in_idat { iso_box(b"idat", &exif) } else { Vec::new() };
            iso_box(b"meta", &[[0u8; 4].as_slice(), &hdlr, &pitm, &iinf, &iloc, &idat].concat())
        };
        // Les positions dépendent de la taille de `meta`, qui n'en dépend pas.
        let data = ftyp.len() + meta([0; 3]).len() + 8;
        let (exif_at, xmp_at) =
            if in_idat { (0, data + image.len()) } else { (data + image.len(), data + image.len() + exif.len()) };
        let mdat = [image.as_slice(), if in_idat { &[] } else { exif.as_slice() }, &xmp].concat();
        [ftyp, meta([data, exif_at, xmp_at]), iso_box(b"mdat", &mdat)].concat()
    }

    /// Un GIF animé : la boucle, un XMP avec la position (et sa « traîne
    /// magique » de 258 octets), un commentaire, le délai, puis l'image.
    /// Après la fin, d'autres octets.
    fn phone_gif() -> Vec<u8> {
        let screen = [b"GIF89a".as_slice(), &[2, 0, 2, 0, 0x80, 0, 0], &[0, 0, 0, 255, 255, 255]].concat();
        let looping = [[0x21, 0xFF, 11].as_slice(), b"NETSCAPE2.0", &[3, 1, 0, 0, 0]].concat();
        let magic: Vec<u8> = [1u8].into_iter().chain((0..=255u8).rev()).chain([0]).collect();
        let xmp = [[0x21, 0xFF, 11].as_slice(), b"XMP DataXMP", b"<x:xmpmeta>GPS48N</x:xmpmeta>", &magic].concat();
        let comment = [[0x21, 0xFE, 5].as_slice(), b"Paris", &[0]].concat();
        let delay = vec![0x21, 0xF9, 4, 0, 10, 0, 0, 0];
        [screen, looping, xmp, comment, delay, GIF_IMAGE.to_vec(), vec![0x3B], b"apres la fin".to_vec()].concat()
    }

    /// L'image d'un GIF : sa description, la taille de son code, ses données.
    const GIF_IMAGE: &[u8] = &[0x2C, 0, 0, 0, 0, 2, 0, 2, 0, 0, 2, 2, 0x4C, 0x01, 0];

    #[test]
    fn format_lu_aux_premiers_octets() {
        assert_eq!(image_type(&phone_jpeg(true, 6)), Some("image/jpeg"));
        assert_eq!(image_type(&sample_png()), Some("image/png"));
        assert_eq!(image_type(&sample_webp()), Some("image/webp"));
        assert_eq!(image_type(&phone_gif()), Some("image/gif"));
        assert_eq!(image_type(b"GIF87a"), Some("image/gif"));
        assert_eq!(image_type(&phone_heic(false)), Some("image/heic"));
        let ftyp = |brands: &[u8]| iso_box(b"ftyp", brands);
        assert_eq!(image_type(&ftyp(b"avif\0\0\0\0mif1miaf")), Some("image/avif"));
        assert_eq!(image_type(&ftyp(b"mif1\0\0\0\0heic")), Some("image/heif"));
        // Pas des images : une vidéo MP4, un PDF, un SVG, un son, rien.
        assert_eq!(image_type(&ftyp(b"isom\0\0\0\0isomiso2mp41")), None);
        assert_eq!(image_type(&ftyp(b"he")), None);
        assert_eq!(image_type(b"%PDF-1.7"), None);
        assert_eq!(image_type(b"<svg/>"), None);
        assert_eq!(image_type(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(image_type(b""), None);
    }

    #[test]
    fn gif_sans_xmp_ni_commentaire() {
        let photo = phone_gif();
        let sent = without_metadata("image/gif", photo.clone());
        for gone in [b"GPS48N".as_slice(), b"XMP DataXMP", b"Paris", b"apres"] {
            assert!(!contains(&sent, gone), "{}", String::from_utf8_lossy(gone));
        }
        // La boucle, le délai et l'image restent, puis la marque de fin.
        assert!(contains(&sent, b"NETSCAPE2.0") && contains(&sent, &[0x21, 0xF9, 4, 0, 10]));
        assert!(sent.ends_with(&[GIF_IMAGE, &[0x3B]].concat()));
        assert_eq!(without_metadata("image/gif", sent.clone()), sent);
        // Sans marque de fin, elle est ajoutée ; coupé dans l'image, il part tel quel.
        let end = photo.len() - b"apres la fin".len() - 1;
        assert_eq!(without_metadata("image/gif", photo[..end].to_vec()), sent);
        let cut = photo[..end - 3].to_vec();
        assert_eq!(without_metadata("image/gif", cut.clone()), cut);
    }

    #[test]
    fn heic_sans_position_ni_xmp() {
        for in_idat in [false, true] {
            let photo = phone_heic(in_idat);
            assert!(contains(&photo, b"GPS48N") && contains(&photo, b"Phone"));
            let sent = without_metadata("image/heic", photo.clone());
            // Même taille, même image ; ni position, ni appareil, ni XMP.
            assert_eq!(sent.len(), photo.len(), "dans idat : {in_idat}");
            for gone in [b"GPS48N".as_slice(), b"Phone", b"xmpmeta"] {
                assert!(!contains(&sent, gone), "{} (dans idat : {in_idat})", String::from_utf8_lossy(gone));
            }
            assert!(contains(&sent, b"hevc-image-data"));
            // L'EXIF ne garde que l'orientation, juste après ses 4 octets d'en-tête.
            assert!(contains(&sent, &[[0u8; 4].as_slice(), &orientation_only(6)].concat()));
            assert_eq!(without_metadata("image/heic", sent.clone()), sent);
        }
        // Un élément situé hors du fichier : il part tel quel.
        let mut photo = phone_heic(false);
        let cut = photo.len() - 20;
        photo.truncate(cut);
        assert_eq!(without_metadata("image/heic", photo.clone()), photo);
    }

    /// Un `iinf` d'un seul élément, l'EXIF numéro 1.
    fn exif_item_info() -> Vec<u8> {
        iso_box(b"iinf", &[[0, 0, 0, 0, 0, 1].as_slice(), &iso_box(b"infe", b"\x02\0\0\0\0\x01\0\0Exif\0")].concat())
    }

    /// Un emplacement d'`iloc` version 1, positions et longueurs sur 4 octets :
    /// l'élément `id`, en un morceau.
    fn iloc_entry(id: u16, offset: usize, length: usize) -> Vec<u8> {
        let (offset, length) = (u32::try_from(offset).unwrap(), u32::try_from(length).unwrap());
        [&id.to_be_bytes()[..], &[0, 0, 0, 0, 0, 1], &offset.to_be_bytes(), &length.to_be_bytes()].concat()
    }

    /// L'EXIF situé deux fois dans `iloc` : ses deux copies sont effacées, pas
    /// seulement la première.
    #[test]
    fn heic_exif_situe_deux_fois() {
        let exif = [6u32.to_be_bytes().as_slice(), b"Exif\0\0", &phone_exif(true, 6)].concat();
        let meta = |first: usize| {
            let entries = [iloc_entry(1, first, exif.len()), iloc_entry(1, first + exif.len(), exif.len())].concat();
            let iloc = iso_box(b"iloc", &[[1, 0, 0, 0, 0x44, 0, 0, 2].as_slice(), &entries].concat());
            iso_box(b"meta", &[[0u8; 4].as_slice(), &exif_item_info(), &iloc].concat())
        };
        // Les deux copies sont dans `mdat`, juste après `meta` : leurs positions
        // dépendent de la taille de `meta`, qui n'en dépend pas.
        let photo = [meta(meta(0).len() + 8), iso_box(b"mdat", &[exif.clone(), exif.clone()].concat())].concat();
        assert!(contains(&photo, b"Phone"));
        let sent = without_metadata("image/heic", photo.clone());
        assert_eq!(sent.len(), photo.len());
        assert!(!contains(&sent, b"Phone"), "une copie de l'EXIF reste");
    }

    /// Relecture de #370 : un `iloc` sans taille de longueur ne lit aucun
    /// octet par morceau. 65 535 éléments de 65 535 morceaux demandaient des
    /// dizaines de gigaoctets ; il est refusé tout de suite, et le fichier
    /// part tel quel.
    #[test]
    fn heic_morceaux_sans_longueur_refuses() {
        // Version 1, toutes les tailles à 0 : l'élément 1, sa méthode, sa
        // référence, puis 0xFFFF morceaux, sans un octet chacun.
        let item = [0u8, 1, 0, 0, 0, 0, 0xFF, 0xFF];
        let iloc = iso_box(b"iloc", &[[1, 0, 0, 0, 0, 0, 0xFF, 0xFF].as_slice(), &item.repeat(0xFFFF)].concat());
        let photo = iso_box(b"meta", &[[0u8; 4].as_slice(), &exif_item_info(), &iloc].concat());
        assert_eq!(tries("image/heic", &photo), Ok(photo));
    }

    /// Relecture de #370 : deux éléments EXIF qui couvrent chacun les quatre
    /// cinquièmes du fichier. Chacun y tient, pas les deux ensemble : refusé.
    #[test]
    fn heic_metadonnees_plus_longues_que_le_fichier() {
        let infe = |id: u8| iso_box(b"infe", &[b"\x02\0\0\0\0".as_slice(), &[id], b"\0\0Exif\0"].concat());
        let iinf = iso_box(b"iinf", &[[0, 0, 0, 0, 0, 2].as_slice(), &infe(1), &infe(2)].concat());
        let entries = [iloc_entry(1, 0, 800), iloc_entry(2, 0, 800)].concat();
        let iloc = iso_box(b"iloc", &[[1, 0, 0, 0, 0x44, 0, 0, 2].as_slice(), &entries].concat());
        let photo = [iso_box(b"meta", &[[0u8; 4].as_slice(), &iinf, &iloc].concat()), vec![0; 1000]].concat();
        assert!(photo.len() > 800 && photo.len() < 1600);
        assert_eq!(tries("image/heic", &photo), Ok(photo));
    }

    /// Lance `without_metadata` sans laisser une panique arrêter l'essai : `Err` la décrit.
    fn tries(mime: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let bytes = bytes.to_vec();
        let mime = mime.to_owned();
        std::panic::catch_unwind(move || without_metadata(&mime, bytes)).map_err(|e| {
            e.downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default()
        })
    }

    /// La taille RIFF déclarée coupe la tête d'un morceau : le fichier part
    /// tel quel, sans panique.
    #[test]
    fn webp_riff_plus_court_que_le_contenu() {
        for declared in [5u32, 7] {
            let mut photo = sample_webp();
            photo[4..8].copy_from_slice(&declared.to_le_bytes());
            assert_eq!(tries("image/webp", &photo), Ok(photo));
        }
    }

    #[test]
    fn troncatures() {
        let mut panics = Vec::new();
        for (mime, photo) in [
            ("image/jpeg", phone_jpeg(true, 6)),
            ("image/png", sample_png()),
            ("image/webp", sample_webp()),
            ("image/gif", phone_gif()),
            ("image/heic", phone_heic(false)),
            ("image/heic", phone_heic(true)),
        ] {
            for cut in 0..=photo.len() {
                if let Err(e) = tries(mime, &photo[..cut]) {
                    panics.push(format!("{mime} coupé à {cut} : {e}"));
                }
            }
        }
        assert!(panics.is_empty(), "{} paniques, dont : {:?}", panics.len(), &panics[..panics.len().min(5)]);
    }

    #[test]
    fn octets_alteres() {
        // Générateur xorshift : les mêmes altérations à chaque essai, sans dépendance.
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut panics = Vec::new();
        for (mime, photo) in [
            ("image/jpeg", phone_jpeg(false, 6)),
            ("image/png", sample_png()),
            ("image/webp", sample_webp()),
            ("image/gif", phone_gif()),
            ("image/heic", phone_heic(false)),
            ("image/heic", phone_heic(true)),
        ] {
            for _ in 0..20_000 {
                let mut bytes = photo.clone();
                for _ in 0..(1 + next() % 4) {
                    let at = (next() as usize) % bytes.len();
                    bytes[at] = next() as u8;
                }
                if let Err(e) = tries(mime, &bytes) {
                    panics.push(format!("{mime} : {e}"));
                }
            }
        }
        panics.sort();
        panics.dedup();
        assert!(panics.is_empty(), "{} paniques distinctes : {:?}", panics.len(), &panics[..panics.len().min(5)]);
    }

    #[test]
    fn longueurs_incoherentes_et_morceaux_vides() {
        let mut panics = Vec::new();
        let mut check = |what: &str, mime: &str, bytes: Vec<u8>| {
            if let Err(e) = tries(mime, &bytes) {
                panics.push(format!("{what} : {e}"));
            }
        };
        // JPEG : longueurs 0, 1, 2 et 0xFFFF ; APP1 « Exif » vide ; IFD hors des données.
        for len in [0u16, 1, 2, 0xFFFF] {
            let photo = [vec![0xFF, 0xD8, 0xFF, 0xE1], len.to_be_bytes().to_vec(), b"Exif\0\0".to_vec()].concat();
            check(&format!("jpeg longueur {len}"), "image/jpeg", photo);
        }
        let empty_exif =
            [vec![0xFF, 0xD8], segment(0xE1, b"Exif\0\0"), segment(0xDA, b"\0"), vec![0xFF, 0xD9]].concat();
        check("jpeg exif vide", "image/jpeg", empty_exif);
        let far_ifd =
            [vec![0xFF, 0xD8], segment(0xE1, b"Exif\0\0MM\0\x2a\xff\xff\xff\xf0"), segment(0xDA, b"\0")].concat();
        check("jpeg ifd au loin", "image/jpeg", far_ifd);
        check("jpeg 0xFF à la fin", "image/jpeg", vec![0xFF, 0xD8, 0xFF, 0xFF, 0xFF]);
        // PNG : longueur énorme, eXIf vide.
        check("png longueur max", "image/png", [PNG_SIGNATURE.to_vec(), vec![0xFF; 4], b"IHDR".to_vec()].concat());
        let empty_png_exif = [PNG_SIGNATURE.to_vec(), png_chunk(b"eXIf", b""), png_chunk(b"IEND", b"")].concat();
        check("png exif vide", "image/png", empty_png_exif);
        // WebP : tailles déclarées incohérentes, morceaux vides.
        for declared in [0u32, 3, 4, 5, 7, 11, u32::MAX] {
            let mut photo = sample_webp();
            photo[4..8].copy_from_slice(&declared.to_le_bytes());
            check(&format!("webp riff {declared}"), "image/webp", photo);
        }
        let body = [webp_chunk(b"VP8X", b""), webp_chunk(b"EXIF", b""), webp_chunk(b"VP8L", b"x")].concat();
        let empty_chunks =
            [b"RIFF".as_slice(), &u32::try_from(4 + body.len()).unwrap().to_le_bytes(), b"WEBP", &body].concat();
        check("webp morceaux vides", "image/webp", empty_chunks);
        // GIF : palette annoncée mais absente, sous-bloc qui déborde.
        check("gif sans sa palette", "image/gif", [b"GIF89a".as_slice(), &[1, 0, 1, 0, 0x87, 0, 0]].concat());
        check("gif sous-bloc au loin", "image/gif", [&phone_gif()[..13], &[0x21, 0xFE, 0xFF, 1]].concat());
        // HEIC : tailles de boîte sur 8 octets démesurées, ou trop petites ;
        // nombre d'éléments démesuré ; élément situé au-delà de tout.
        let mut large = iso_box(b"ftyp", b"heic");
        large[..4].copy_from_slice(&1u32.to_be_bytes());
        check("heic taille longue", "image/heic", [large, u64::MAX.to_be_bytes().to_vec()].concat());
        check("heic boîte de 3 octets", "image/heic", [3u32.to_be_bytes().as_slice(), b"meta"].concat());
        let iloc = iso_box(b"iloc", &[2, 0, 0, 0, 0x44, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
        let iinf = iso_box(
            b"iinf",
            &[[0, 0, 0, 0, 0, 1].as_slice(), &iso_box(b"infe", b"\x02\0\0\0\0\x01\0\0Exif\0")].concat(),
        );
        check("heic éléments sans fin", "image/heic", iso_box(b"meta", &[[0u8; 4].as_slice(), &iinf, &iloc].concat()));
        let far = [[0, 1, 0, 0, 0, 0, 0, 1].as_slice(), &u32::MAX.to_be_bytes(), &u32::MAX.to_be_bytes()].concat();
        let iloc = iso_box(b"iloc", &[[1, 0, 0, 0, 0x44, 0, 0, 1].as_slice(), &far].concat());
        check("heic élément au loin", "image/heic", iso_box(b"meta", &[[0u8; 4].as_slice(), &iinf, &iloc].concat()));
        assert!(panics.is_empty(), "{panics:#?}");
        // 60 000 morceaux qui couvrent chacun tout le fichier : refusé tout de
        // suite, sans tout recopier en mémoire.
        let whole = [0u32.to_be_bytes(), 100u32.to_be_bytes()].concat().repeat(60_000);
        let iloc = iso_box(
            b"iloc",
            &[[1, 0, 0, 0, 0x44, 0, 0, 1, 0, 1, 0, 0, 0, 0].as_slice(), &[0xEA, 0x60], &whole].concat(),
        );
        let photo = [iso_box(b"meta", &[[0u8; 4].as_slice(), &iinf, &iloc].concat()), vec![0; 100]].concat();
        assert_eq!(without_metadata("image/heic", photo.clone()), photo);
    }

    /// Une taille RIFF de 0 à 4 ne laisse la place d'aucun morceau : le
    /// fichier part tel quel, et pas un WebP vide à la place de l'image.
    #[test]
    fn webp_sans_place_pour_un_morceau_tel_quel() {
        for declared in [0u32, 3, 4, 11] {
            let mut photo = sample_webp();
            photo[4..8].copy_from_slice(&declared.to_le_bytes());
            assert_eq!(without_metadata("image/webp", photo.clone()), photo, "taille déclarée {declared}");
        }
    }

    #[test]
    fn autres_fichiers_et_fichiers_illisibles_tels_quels() {
        let pdf = b"%PDF-1.7 GPS48N".to_vec();
        assert_eq!(without_metadata("application/pdf", pdf.clone()), pdf);
        let heic = b"\0\0\0\x18ftypheic GPS48N".to_vec();
        assert_eq!(without_metadata("image/heic", heic.clone()), heic);
        // Tronqués : partent tels quels plutôt que d'être abîmés.
        let truncated = phone_jpeg(true, 6)[..30].to_vec();
        assert_eq!(without_metadata("image/jpeg", truncated.clone()), truncated);
        let signature = PNG_SIGNATURE.to_vec();
        assert_eq!(without_metadata("image/png", signature.clone()), signature);
        assert_eq!(without_metadata("image/webp", b"RIFF".to_vec()), b"RIFF");
    }
}
