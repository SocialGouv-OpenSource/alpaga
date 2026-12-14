//! Vidéos envoyées sans leur position (#400). Une vidéo prise au téléphone
//! (MOV de l'iPhone, MP4 d'Android) garde dans ses métadonnées la position
//! GPS, l'appareil, le logiciel et la date : tous les membres du salon les
//! recevraient. Avant l'envoi, le moteur les efface, sans réencoder la vidéo
//! et sans rien déplacer :
//!
//! - **données de l'utilisateur** (`udta`, dans `moov` et dans chaque piste) :
//!   les atomes `©…` de QuickTime (`©xyz`, la position ; `©mak`, `©mod`,
//!   `©swr`, `©day`…), la position au format 3GPP (`loci`) et le XMP
//!   (`XMP_`) deviennent des boîtes `free`, que les lecteurs sautent ;
//! - **métadonnées de QuickTime** (`meta` : `keys` et `ilst`) : les valeurs
//!   des clés de position, d'appareil, de logiciel et de date sont mises à
//!   zéro ;
//! - **XMP d'Adobe** (boîte `uuid` à la racine) : mis en blancs.
//!
//! La taille du fichier ne change pas : les positions des images et du son
//! (`stco`, `co64`) restent justes. Un fichier qui ne se découpe pas comme
//! prévu part tel quel, et le journal le note, comme une photo (`photos.rs`).

use super::photos::{IsoBox, Reader, iso_boxes};

/// Identifiant de la boîte `uuid` qui porte un XMP (Adobe).
const XMP_UUID: [u8; 16] =
    [0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC];

/// Clés de `meta` effacées : la position (et sa précision), l'appareil, le
/// logiciel et la date, comme les écrit l'iPhone.
const SENSITIVE_KEYS: &[&str] = &[
    "com.apple.quicktime.location.",
    "com.apple.quicktime.make",
    "com.apple.quicktime.model",
    "com.apple.quicktime.software",
    "com.apple.quicktime.creationdate",
];

/// Format d'une vidéo, d'après la boîte `ftyp` en tête : MOV de QuickTime ou
/// MP4 (et ses cousins 3GP, M4V). Les HEIF sont des images (`photos.rs`).
pub(super) fn video_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.get(4..8)? != b"ftyp" {
        return None;
    }
    let size = usize::try_from(u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?)).ok()?;
    let brand = bytes.get(8..size.min(12))?;
    match brand {
        b"qt  " => Some("video/quicktime"),
        b"isom" | b"iso2" | b"iso4" | b"iso5" | b"iso6" | b"mp41" | b"mp42" | b"avc1" | b"M4V " | b"M4VH" | b"M4VP"
        | b"3gp4" | b"3gp5" | b"3gp6" | b"3g2a" | b"MSNV" | b"dash" => Some("video/mp4"),
        _ => None,
    }
}

/// La vidéo sans sa position ni ses autres métadonnées d'identification ;
/// telle quelle si elle ne se découpe pas comme prévu.
pub(super) fn without_metadata(bytes: Vec<u8>) -> Vec<u8> {
    match cleaned(&bytes) {
        Some(cleaned) => cleaned,
        None => {
            tracing::warn!("vidéo illisible : envoyée telle quelle, avec ses métadonnées");
            bytes
        }
    }
}

fn cleaned(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes.to_vec();
    for top in iso_boxes(bytes, 0, bytes.len())? {
        match &top.kind {
            b"moov" => clean_container(bytes, &mut out, &top)?,
            b"uuid" if top.end >= top.body + 16 && bytes.get(top.body..top.body + 16) == Some(XMP_UUID.as_slice()) => {
                out[top.body + 16..top.end].fill(b' ');
            }
            _ => {}
        }
    }
    Some(out)
}

/// `moov` ou une piste (`trak`) : leurs `udta` et `meta`, et les pistes de
/// `moov`.
fn clean_container(bytes: &[u8], out: &mut [u8], container: &IsoBox) -> Option<()> {
    for child in iso_boxes(bytes, container.body, container.end)? {
        match &child.kind {
            b"trak" => clean_container(bytes, out, &child)?,
            b"udta" => clean_user_data(bytes, out, &child)?,
            b"meta" => clean_meta(bytes, out, &child)?,
            _ => {}
        }
    }
    Some(())
}

/// `udta` : les atomes `©…`, `loci` et `XMP_` deviennent des boîtes `free`,
/// vidées : un lecteur les saute, et rien n'en reste dans le fichier. Un
/// `meta` peut aussi s'y trouver.
fn clean_user_data(bytes: &[u8], out: &mut [u8], udta: &IsoBox) -> Option<()> {
    for child in iso_boxes(bytes, udta.body, udta.end)? {
        match &child.kind {
            [0xA9, ..] | b"loci" | b"XMP_" => {
                out[child.start + 4..child.start + 8].copy_from_slice(b"free");
                out[child.body..child.end].fill(0);
            }
            b"meta" => clean_meta(bytes, out, &child)?,
            _ => {}
        }
    }
    Some(())
}

/// `meta` de QuickTime : `keys` nomme les métadonnées, `ilst` porte leurs
/// valeurs, chaque élément sous le numéro de sa clé (à partir de 1). Dans un
/// MP4, `meta` commence par une version et des drapeaux ; dans un MOV, non.
fn clean_meta(bytes: &[u8], out: &mut [u8], meta: &IsoBox) -> Option<()> {
    let children = iso_boxes(bytes, meta.body, meta.end)
        .filter(|children| children.first().is_some_and(|first| &first.kind == b"hdlr"))
        .or_else(|| iso_boxes(bytes, meta.body.checked_add(4)?, meta.end))?;
    let Some(keys) = children.iter().find(|child| &child.kind == b"keys") else { return Some(()) };
    let sensitive = sensitive_keys(bytes, keys)?;
    let Some(ilst) = children.iter().find(|child| &child.kind == b"ilst") else { return Some(()) };
    for item in iso_boxes(bytes, ilst.body, ilst.end)? {
        if !sensitive.contains(&u32::from_be_bytes(item.kind)) {
            continue;
        }
        // Chaque valeur : une boîte `data`, son type et sa langue, puis la valeur.
        for data in iso_boxes(bytes, item.body, item.end)?.iter().filter(|data| &data.kind == b"data") {
            let value = data.body.checked_add(8)?;
            if value > data.end {
                return None;
            }
            out[value..data.end].fill(0);
        }
    }
    Some(())
}

/// Numéros (à partir de 1) des clés de `keys` à effacer.
fn sensitive_keys(bytes: &[u8], keys: &IsoBox) -> Option<Vec<u32>> {
    let mut r = Reader { bytes, pos: keys.body, end: keys.end };
    r.take(4)?;
    let count = r.uint(4)?;
    let mut sensitive = Vec::new();
    for index in 1..=count {
        let size = usize::try_from(r.uint(4)?).ok()?;
        r.take(4)?;
        let name = r.take(size.checked_sub(8)?)?;
        let name = String::from_utf8_lossy(name);
        if SENSITIVE_KEYS.iter().any(|key| name.starts_with(key)) {
            sensitive.push(u32::try_from(index).ok()?);
        }
    }
    Some(sensitive)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iso_box(kind: &[u8], body: &[u8]) -> Vec<u8> {
        [u32::try_from(8 + body.len()).unwrap().to_be_bytes().as_slice(), kind, body].concat()
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|window| window == needle)
    }

    /// Une vidéo d'iPhone, réduite à sa structure : `ftyp`, les images
    /// (`mdat`), puis `moov` avec une piste, la position dans `udta`
    /// (`©xyz`) et dans `meta` (clés de QuickTime), et un XMP.
    fn phone_video() -> Vec<u8> {
        let ftyp = iso_box(b"ftyp", b"qt  \0\0\0\0qt  ");
        let mdat = iso_box(b"mdat", b"images-et-son");
        let xyz = iso_box(b"\xA9xyz", b"\0\x12\x15\xC7+48.8566+002.3522/");
        let make = iso_box(b"\xA9mak", b"\0\x05\x15\xC7Phone");
        let title = iso_box(b"\xA9nam", b"\0\x04\x15\xC7Fete");
        let udta = iso_box(b"udta", &[xyz, make, title].concat());
        let key = |name: &str| {
            [u32::try_from(8 + name.len()).unwrap().to_be_bytes().as_slice(), b"mdta", name.as_bytes()].concat()
        };
        let keys = iso_box(
            b"keys",
            &[
                [0u8; 4].as_slice(),
                &3u32.to_be_bytes(),
                &key("com.apple.quicktime.location.ISO6709"),
                &key("com.apple.quicktime.make"),
                &key("com.apple.quicktime.title"),
            ]
            .concat(),
        );
        let item = |index: u32, value: &[u8]| {
            iso_box(&index.to_be_bytes(), &iso_box(b"data", &[[0, 0, 0, 1, 0, 0, 0, 0].as_slice(), value].concat()))
        };
        let ilst =
            iso_box(b"ilst", &[item(1, b"+48.8566+002.3522+035.000/"), item(2, b"Phone"), item(3, b"Fete")].concat());
        let hdlr = iso_box(b"hdlr", &[[0u8; 8].as_slice(), b"mdta", &[0; 13]].concat());
        let meta = iso_box(b"meta", &[hdlr, keys, ilst].concat());
        let trak = iso_box(b"trak", &iso_box(b"udta", &iso_box(b"\xA9xyz", b"\0\x12\x15\xC7+48.8566+002.3522/")));
        let moov = iso_box(b"moov", &[iso_box(b"mvhd", &[0; 20]), trak, udta, meta].concat());
        let xmp = iso_box(b"uuid", &[XMP_UUID.as_slice(), b"<x:xmpmeta>GPS48N</x:xmpmeta>"].concat());
        [ftyp, mdat, moov, xmp].concat()
    }

    #[test]
    fn format_d_une_video() {
        assert_eq!(video_type(&phone_video()), Some("video/quicktime"));
        assert_eq!(video_type(&iso_box(b"ftyp", b"isom\0\0\0\0isomavc1")), Some("video/mp4"));
        assert_eq!(video_type(&iso_box(b"ftyp", b"heic\0\0\0\0mif1heic")), None);
        assert_eq!(video_type(b"%PDF-1.7"), None);
        assert_eq!(video_type(b""), None);
    }

    #[test]
    fn video_sans_position_ni_appareil() {
        let video = phone_video();
        assert!(contains(&video, b"48.8566") && contains(&video, b"Phone") && contains(&video, b"GPS48N"));
        let sent = without_metadata(video.clone());
        // Même taille, mêmes images ; ni position, ni appareil, ni XMP.
        assert_eq!(sent.len(), video.len());
        for gone in [b"48.8566".as_slice(), b"Phone", b"GPS48N", b"\xA9xyz", b"\xA9mak"] {
            assert!(!contains(&sent, gone), "{}", String::from_utf8_lossy(gone));
        }
        assert!(contains(&sent, b"images-et-son"));
        // Le titre, rangé sous une clé de QuickTime, reste : ce n'est pas une
        // donnée d'identification. Les atomes `©…` de `udta`, eux, partent
        // tous, titre compris.
        assert!(contains(&sent, b"com.apple.quicktime.title") && contains(&sent, b"Fete"));
        assert!(!contains(&sent, b"\xA9nam"));
        assert_eq!(without_metadata(sent.clone()), sent);
    }

    #[test]
    fn videos_illisibles_telles_quelles() {
        let mut panics = Vec::new();
        let video = phone_video();
        for cut in 0..=video.len() {
            let bytes = video[..cut].to_vec();
            if std::panic::catch_unwind(|| without_metadata(bytes)).is_err() {
                panics.push(cut);
            }
        }
        assert!(panics.is_empty(), "coupée à {panics:?}");
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..20_000 {
            let mut bytes = video.clone();
            for _ in 0..(1 + next() % 4) {
                let at = (next() as usize) % bytes.len();
                bytes[at] = next() as u8;
            }
            assert!(std::panic::catch_unwind(|| without_metadata(bytes)).is_ok());
        }
    }
}
