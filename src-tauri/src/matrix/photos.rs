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
//!
//! Sans dépendance : les trois formats se découpent en blocs, que l'on garde
//! ou que l'on retire, sans décoder l'image. Un fichier qui ne se découpe pas
//! comme prévu part tel quel. Les autres formats (HEIC notamment) aussi : ils
//! partent en fichier joint, pas en image (`uploads.rs`).

/// Le fichier sans ses métadonnées, selon son type ; tel quel sinon.
pub(super) fn without_metadata(mimetype: &str, bytes: Vec<u8>) -> Vec<u8> {
    let cleaned = match mimetype {
        "image/jpeg" => jpeg(&bytes),
        "image/png" => png(&bytes),
        "image/webp" => webp(&bytes),
        _ => return bytes,
    };
    match cleaned {
        Some(cleaned) => cleaned,
        None => {
            tracing::warn!("{mimetype} illisible : envoyée telle quelle, avec ses métadonnées");
            bytes
        }
    }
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

#[cfg(test)]
mod tests {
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
        for (mime, photo) in
            [("image/jpeg", phone_jpeg(true, 6)), ("image/png", sample_png()), ("image/webp", sample_webp())]
        {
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
        for (mime, photo) in
            [("image/jpeg", phone_jpeg(false, 6)), ("image/png", sample_png()), ("image/webp", sample_webp())]
        {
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
        assert!(panics.is_empty(), "{panics:#?}");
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
