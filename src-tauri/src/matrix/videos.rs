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
//! - **métadonnées de style iTunes** (`meta` d'un MP4, sans `keys`) : les
//!   éléments `©…` de `ilst` deviennent des boîtes `free`, comme dans `udta` ;
//! - **XMP d'Adobe** (boîte `uuid` à la racine) : mis en blancs.
//!
//! La taille du fichier ne change pas : les positions des images et du son
//! (`stco`, `co64`) restent justes. Un fichier qui ne se découpe pas comme
//! prévu n'est pas nettoyé, comme une photo (`photos.rs`) : l'envoi demande
//! d'abord à l'agent (#450). De même pour une piste de télémétrie
//! (`has_telemetry` : GoPro, DJI, caméras à 360°) : sa position, minutée avec
//! les images, ne s'efface pas sans réécrire la vidéo. Un son M4A passe par le
//! même nettoyage : ses étiquettes `©…` (titre, artiste…) sont vidées.

use std::collections::HashSet;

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
/// MP4 (et ses cousins 3GP, M4V), par la marque principale ou une marque
/// compatible. Une caméra (XAVC…) annonce la sienne, et MP4 parmi les
/// compatibles (relecture de #400). Les HEIF sont des images (`photos.rs`),
/// reconnues avant.
pub(super) fn video_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.get(4..8)? != b"ftyp" {
        return None;
    }
    let size = usize::try_from(u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?)).ok()?;
    // Marque principale, version, puis les marques compatibles.
    let ftyp = bytes.get(8..size)?;
    // Le CR3 de Canon est une photo brute, même s'il annonce isom parmi ses
    // marques : ses boîtes `uuid` gardent la position, et le moteur ne sait
    // pas le nettoyer (relecture de #400, #450).
    if ftyp.get(..4) == Some(b"crx ".as_slice()) {
        return None;
    }
    let (compatible, _) = ftyp.get(8..).unwrap_or_default().as_chunks::<4>();
    ftyp.get(..4).into_iter().chain(compatible.iter().map(|brand| brand.as_slice())).find_map(|brand| match brand {
        b"qt  " => Some("video/quicktime"),
        b"isom" | b"iso2" | b"iso4" | b"iso5" | b"iso6" | b"mp41" | b"mp42" | b"avc1" | b"M4V " | b"M4VH" | b"M4VP"
        | b"3gp4" | b"3gp5" | b"3gp6" | b"3g2a" | b"MSNV" | b"dash" => Some("video/mp4"),
        _ => None,
    })
}

/// Pour les essais : la vidéo sans ses métadonnées, ou telle quelle.
#[cfg(test)]
pub(super) fn without_metadata(bytes: Vec<u8>) -> Vec<u8> {
    cleaned(&bytes).unwrap_or(bytes)
}

/// La vidéo sans sa position ni ses autres métadonnées d'identification.
/// `None` si elle ne se découpe pas comme prévu : l'envoi demande d'abord à
/// l'agent (#450).
pub(super) fn cleaned(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes.to_vec();
    for top in iso_boxes(bytes, 0, bytes.len())? {
        match &top.kind {
            b"moov" => clean_container(bytes, &mut out, &top, true)?,
            b"uuid" if top.end >= top.body + 16 && bytes.get(top.body..top.body + 16) == Some(XMP_UUID.as_slice()) => {
                out[top.body + 16..top.end].fill(b' ');
            }
            _ => {}
        }
    }
    Some(out)
}

/// Une piste de télémétrie : la position, minutée avec les images, de GoPro
/// (`gpmd`), de DJI (`djmd`) ou d'une caméra à 360° (`camm`). Elle ne s'efface
/// pas sans réécrire la vidéo : l'envoi demande d'abord à l'agent (#450). Une
/// structure illisible compte comme une piste : rien ne dit qu'il n'y en a pas.
pub(super) fn has_telemetry(bytes: &[u8]) -> bool {
    telemetry_track(bytes).unwrap_or(true)
}

fn telemetry_track(bytes: &[u8]) -> Option<bool> {
    // L'enfant `kind` de `parent` : `Some(None)` s'il n'y en a pas, `None` si
    // `parent` ne se découpe pas.
    let child = |parent: &IsoBox, kind: &[u8; 4]| -> Option<Option<IsoBox>> {
        Some(iso_boxes(bytes, parent.body, parent.end)?.into_iter().find(|child| &child.kind == kind))
    };
    let Some(moov) = iso_boxes(bytes, 0, bytes.len())?.into_iter().find(|top| &top.kind == b"moov") else {
        return Some(false);
    };
    for trak in iso_boxes(bytes, moov.body, moov.end)?.iter().filter(|child| &child.kind == b"trak") {
        let Some(mdia) = child(trak, b"mdia")? else { continue };
        let Some(minf) = child(&mdia, b"minf")? else { continue };
        let Some(stbl) = child(&minf, b"stbl")? else { continue };
        let Some(stsd) = child(&stbl, b"stsd")? else { continue };
        // Version, drapeaux et nombre d'entrées, puis les entrées : leur type dit
        // la nature des données de la piste.
        let entries = iso_boxes(bytes, stsd.body.checked_add(8)?, stsd.end)?;
        if entries.iter().any(|entry| matches!(&entry.kind, b"gpmd" | b"djmd" | b"camm")) {
            return Some(true);
        }
    }
    Some(false)
}

/// `moov` ou une de ses pistes (`trak`) : leurs `udta` et `meta`. Seul `moov`
/// descend dans ses pistes : une piste dans une piste n'est pas lue, et la
/// profondeur ne suit pas le fichier (relecture de #400).
fn clean_container(bytes: &[u8], out: &mut [u8], container: &IsoBox, tracks: bool) -> Option<()> {
    for child in iso_boxes(bytes, container.body, container.end)? {
        match &child.kind {
            b"trak" if tracks => clean_container(bytes, out, &child, false)?,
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
            [0xA9, ..] | b"loci" | b"XMP_" => free_box(out, &child),
            b"meta" => clean_meta(bytes, out, &child)?,
            _ => {}
        }
    }
    Some(())
}

/// La boîte devient `free`, vidée : un lecteur la saute, et rien n'en reste
/// dans le fichier.
fn free_box(out: &mut [u8], item: &IsoBox) {
    out[item.start + 4..item.start + 8].copy_from_slice(b"free");
    out[item.body..item.end].fill(0);
}

/// `meta` de QuickTime : `keys` nomme les métadonnées, `ilst` porte leurs
/// valeurs, chaque élément sous le numéro de sa clé (à partir de 1). Dans un
/// MP4, `meta` commence par une version et des drapeaux ; dans un MOV, non.
/// Sans `keys`, c'est un `meta` de style iTunes (`hdlr` `mdir`) : ses éléments
/// `©…` (date, position, appareil, logiciel) se vident comme dans `udta`
/// (relecture de #400).
fn clean_meta(bytes: &[u8], out: &mut [u8], meta: &IsoBox) -> Option<()> {
    let children = iso_boxes(bytes, meta.body, meta.end)
        .filter(|children| children.first().is_some_and(|first| &first.kind == b"hdlr"))
        .or_else(|| iso_boxes(bytes, meta.body.checked_add(4)?, meta.end))?;
    let Some(ilst) = children.iter().find(|child| &child.kind == b"ilst") else { return Some(()) };
    let Some(keys) = children.iter().find(|child| &child.kind == b"keys") else {
        for item in iso_boxes(bytes, ilst.body, ilst.end)? {
            if item.kind[0] == 0xA9 {
                free_box(out, &item);
            }
        }
        return Some(());
    };
    let sensitive = sensitive_keys(bytes, keys)?;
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
fn sensitive_keys(bytes: &[u8], keys: &IsoBox) -> Option<HashSet<u32>> {
    let mut r = Reader { bytes, pos: keys.body, end: keys.end };
    r.take(4)?;
    let count = r.uint(4)?;
    let mut sensitive = HashSet::new();
    for index in 1..=count {
        let size = usize::try_from(r.uint(4)?).ok()?;
        r.take(4)?;
        let name = r.take(size.checked_sub(8)?)?;
        let name = String::from_utf8_lossy(name);
        if SENSITIVE_KEYS.iter().any(|key| name.starts_with(key)) {
            sensitive.insert(u32::try_from(index).ok()?);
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
        // Une caméra annonce sa marque, et MP4 parmi les compatibles.
        assert_eq!(video_type(&iso_box(b"ftyp", b"XAVC\0\0\0\0XAVCmp42iso2")), Some("video/mp4"));
        assert_eq!(video_type(&iso_box(b"ftyp", b"XAVC\0\0\0\0XAVC")), None);
        // Le CR3 de Canon : une photo brute, malgré isom (#450).
        assert_eq!(video_type(&iso_box(b"ftyp", b"crx \0\0\0\x01crx isom")), None);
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

    /// Relecture de #400 : un MP4 au `meta` de style iTunes (`hdlr` `mdir`),
    /// sans `keys`. Ses éléments `©…` (date, position, logiciel) se vident.
    #[test]
    fn mp4_style_itunes_sans_position() {
        let item = |kind: &[u8], value: &[u8]| {
            iso_box(kind, &iso_box(b"data", &[[0, 0, 0, 1, 0, 0, 0, 0].as_slice(), value].concat()))
        };
        let ilst = iso_box(
            b"ilst",
            &[
                item(b"\xA9day", b"2026-12-14T09:30:00+0100"),
                item(b"\xA9xyz", b"+48.8566+002.3522/"),
                item(b"\xA9too", b"Lavf61"),
            ]
            .concat(),
        );
        let hdlr = iso_box(b"hdlr", &[[0u8; 8].as_slice(), b"mdir", b"appl", &[0; 9]].concat());
        let meta = iso_box(b"meta", &[[0u8; 4].as_slice(), &hdlr, &ilst].concat());
        let moov = iso_box(b"moov", &[iso_box(b"mvhd", &[0; 20]), iso_box(b"udta", &meta)].concat());
        let ftyp = iso_box(b"ftyp", b"isom\0\0\x02\0isomiso2avc1mp41");
        let video = [ftyp, iso_box(b"mdat", b"images-et-son"), moov].concat();
        let sent = without_metadata(video.clone());
        assert_eq!(sent.len(), video.len());
        for gone in [b"48.8566".as_slice(), b"2026-12-14", b"Lavf61", b"\xA9xyz", b"\xA9day"] {
            assert!(!contains(&sent, gone), "{}", String::from_utf8_lossy(gone));
        }
        assert!(contains(&sent, b"images-et-son"));
    }

    /// Une piste de télémétrie (GoPro, DJI, caméra à 360°) : sa position,
    /// minutée avec les images, reste. L'envoi demandera d'abord (#450).
    #[test]
    fn piste_de_telemetrie_reconnue() {
        let track = |format: &[u8]| {
            let entry = iso_box(format, &[0; 8]);
            let stsd = iso_box(b"stsd", &[[0u8; 4].as_slice(), &1u32.to_be_bytes(), &entry].concat());
            iso_box(b"trak", &iso_box(b"mdia", &iso_box(b"minf", &iso_box(b"stbl", &stsd))))
        };
        let video = |format: &[u8]| {
            let moov = iso_box(b"moov", &[iso_box(b"mvhd", &[0; 20]), track(b"avc1"), track(format)].concat());
            [iso_box(b"ftyp", b"mp41\0\0\0\0mp41"), iso_box(b"mdat", b"images-et-son"), moov].concat()
        };
        for format in [b"gpmd", b"djmd", b"camm"] {
            assert!(has_telemetry(&video(format)), "{}", String::from_utf8_lossy(format));
        }
        assert!(!has_telemetry(&video(b"mp4a")));
        assert!(!has_telemetry(&phone_video()));
        assert!(!has_telemetry(&iso_box(b"ftyp", b"qt  \0\0\0\0qt  ")));
    }

    /// Relecture de #400 : 100 000 pistes, chacune dans la précédente. Une
    /// piste dans une piste n'est pas lue : la pile ne déborde pas, et la
    /// vidéo, sans rien à effacer, part telle quelle.
    #[test]
    fn pistes_imbriquees_sans_debordement() {
        const DEPTH: usize = 100_000;
        // Construites d'un coup : chaque en-tête annonce la taille de tout ce
        // qui le suit.
        let mut tracks = Vec::with_capacity(8 * DEPTH);
        for level in 0..DEPTH {
            tracks.extend_from_slice(&u32::try_from(8 * (DEPTH - level)).unwrap().to_be_bytes());
            tracks.extend_from_slice(b"trak");
        }
        let video = [iso_box(b"ftyp", b"qt  \0\0\0\0qt  "), iso_box(b"moov", &tracks)].concat();
        assert_eq!(without_metadata(video.clone()), video);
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
