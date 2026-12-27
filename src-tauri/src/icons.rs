//! Petites icônes : la pastille de la barre des tâches de Windows, dessinée à
//! la volée, et l'alpaga de la barre des menus du Mac et de la zone de
//! notification de Windows et de Linux. Près de l'horloge et dans la zone de
//! notification, un nombre rouge compte les mentions et les messages privés, et
//! un point bleu dit les autres messages non lus (#358, #1292).
//!
//! L'alpaga vient des icônes du site (dépôt `alpaga-website`, `icones/bureau/tray/`,
//! #380), en images brutes RGBA (pas de décodeur PNG à embarquer) ; les PNG
//! voisins servent à les regarder.

use tauri::image::Image;

#[cfg_attr(target_os = "macos", allow(unused_imports))]
use crate::notifications::Badge;

const RED: [u8; 3] = [0xd9, 0x2d, 0x20];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];
/// Les messages non lus sans mention ni message privé, comme dans Mattermost (#1292).
const BLUE: [u8; 3] = [0x1c, 0x58, 0xd9];

/// Chiffres de 3 × 5 points (bit de gauche en premier), puis « + ».
const GLYPHS: [[u8; 5]; 11] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b011, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
    [0b000, 0b010, 0b111, 0b010, 0b000],
];

/// Peint `color` là où `inside` est vrai, avec un anticrénelage de 4 × 4
/// échantillons par point.
fn paint(rgba: &mut [u8], width: u32, height: u32, color: [u8; 3], inside: impl Fn(f32, f32) -> bool) {
    for y in 0..height {
        for x in 0..width {
            let mut hits = 0u8;
            for sy in 0..4 {
                for sx in 0..4 {
                    if inside(x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0) {
                        hits += 1;
                    }
                }
            }
            if hits == 0 {
                continue;
            }
            let alpha = f32::from(hits) / 16.0;
            let i = ((y * width + x) * 4) as usize;
            let under = f32::from(rgba[i + 3]) / 255.0;
            let out = alpha + under * (1.0 - alpha);
            for (c, &channel) in color.iter().enumerate() {
                let mixed = (f32::from(channel) * alpha + f32::from(rgba[i + c]) * under * (1.0 - alpha)) / out;
                rgba[i + c] = mixed.round() as u8;
            }
            rgba[i + 3] = (out * 255.0).round() as u8;
        }
    }
}

fn disc(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> bool {
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

/// Peint le nombre en blanc, centré sur (`cx`, `cy`) : chiffres de 3 × 5
/// points agrandis `scale` fois, calés sur les pixels ; au-delà de 9, « 9+ ».
#[allow(clippy::too_many_arguments)]
fn paint_count(rgba: &mut [u8], width: u32, height: u32, count: u32, cx: f32, cy: f32, scale: f32) {
    let glyphs: Vec<&[u8; 5]> = if count > 9 { vec![&GLYPHS[9], &GLYPHS[10]] } else { vec![&GLYPHS[count as usize]] };
    let span = (glyphs.len() as f32 * 4.0 - 1.0) * scale;
    let (left, top) = ((cx - span / 2.0).round(), (cy - 2.5 * scale).round());
    paint(rgba, width, height, WHITE, |x, y| {
        let column = ((x - left) / scale).floor() as i32;
        let row = ((y - top) / scale).floor() as i32;
        let (index, column) = (column.div_euclid(4), column.rem_euclid(4));
        index >= 0
            && (index as usize) < glyphs.len()
            && column < 3
            && (0..5).contains(&row)
            && (glyphs[index as usize][row as usize] >> (2 - column)) & 1 == 1
    });
}

/// Pastille rouge avec le nombre (au-delà de 9 : « 9+ »), posée sur le
/// bouton d'Alpaga dans la barre des tâches de Windows.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn count_badge(count: u32) -> Image<'static> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0; (SIZE * SIZE * 4) as usize];
    let center = SIZE as f32 / 2.0;
    paint(&mut rgba, SIZE, SIZE, RED, |x, y| disc(x, y, center, center, center));
    let scale = if count > 9 { 3.0 } else { 4.0 };
    paint_count(&mut rgba, SIZE, SIZE, count, center, center, scale);
    Image::new_owned(rgba, SIZE, SIZE)
}

/// Point bleu cerclé de blanc, sans nombre, posé sur le bouton d'Alpaga dans
/// la barre des tâches de Windows : des messages non lus, sans mention ni
/// message privé (#358, #1292).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn dot_badge() -> Image<'static> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0; (SIZE * SIZE * 4) as usize];
    let center = SIZE as f32 / 2.0;
    paint(&mut rgba, SIZE, SIZE, WHITE, |x, y| disc(x, y, center, center, 11.0));
    paint(&mut rgba, SIZE, SIZE, BLUE, |x, y| disc(x, y, center, center, 8.5));
    Image::new_owned(rgba, SIZE, SIZE)
}

/// L'icône avec un point cerclé de blanc en bas à droite.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn with_dot(base: &Image<'_>, color: [u8; 3]) -> Image<'static> {
    let (width, height) = (base.width(), base.height());
    let mut rgba = base.rgba().to_vec();
    let size = width.min(height) as f32;
    let r = size * 0.24;
    let (cx, cy) = (width as f32 - r - size * 0.01, height as f32 - r - size * 0.01);
    paint(&mut rgba, width, height, WHITE, |x, y| disc(x, y, cx, cy, r));
    paint(&mut rgba, width, height, color, |x, y| disc(x, y, cx, cy, r - size * 0.05));
    Image::new_owned(rgba, width, height)
}

/// L'icône avec le nombre en blanc dans un disque rouge cerclé de blanc, en
/// bas à droite, comme dans Element ; au-delà de 9, « 9+ ».
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn with_count(base: &Image<'_>, count: u32) -> Image<'static> {
    let (width, height) = (base.width(), base.height());
    let mut rgba = base.rgba().to_vec();
    let size = width.min(height) as f32;
    let r = size * 0.34;
    let (cx, cy) = (width as f32 - r, height as f32 - r);
    paint(&mut rgba, width, height, WHITE, |x, y| disc(x, y, cx, cy, r));
    paint(&mut rgba, width, height, RED, |x, y| disc(x, y, cx, cy, r - size * 0.05));
    paint_count(&mut rgba, width, height, count, cx, cy, (size / 16.0).floor().max(1.0));
    Image::new_owned(rgba, width, height)
}

/// L'icône près de l'horloge (Windows) ou dans la zone de notification
/// (Linux) pour cette pastille (#1292) : le nombre des mentions et des
/// messages privés en rouge, un point bleu pour les autres non-lus, ou
/// l'icône seule.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn tray_badge(base: &Image<'_>, badge: Badge) -> Image<'static> {
    match badge {
        Badge::Count(count) => with_count(base, count),
        Badge::Dot => with_dot(base, BLUE),
        Badge::Nothing => Image::new_owned(base.rgba().to_vec(), base.width(), base.height()),
    }
}

/// Taille des deux dessins de la barre des menus, en pixels : 16 × 22 pt,
/// nets sur Retina.
///
/// Pour changer de dessin (#358) : remplacer `icons/tray/menu-bar-32x44.rgba`
/// et `icons/tray/menu-bar-dot-32x44.rgba`, sans et avec point, en RGBA brut,
/// noir sur transparent (image « template » : le Mac la met à la couleur de la
/// barre). Les PNG voisins servent à les regarder. Pour une autre taille,
/// changer ces fichiers et cette constante, rien d'autre.
const MENU_BAR_SIZE: (u32, u32) = (32, 44);

/// L'alpaga de profil, en noir sur transparent : le Mac l'adapte au thème de
/// la barre des menus. La silhouette fait environ 16 pt de haut.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn menu_bar() -> Image<'static> {
    Image::new(include_bytes!("../icons/tray/menu-bar-32x44.rgba"), MENU_BAR_SIZE.0, MENU_BAR_SIZE.1)
}

/// L'alpaga de la barre des menus avec un point en haut à droite : des
/// messages non lus, sans mention ni message privé (#358). Dessiné par DESIGN
/// (`icons/tray/menu-bar-dot-32x44.png`), même format que [`menu_bar`].
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn menu_bar_dot() -> Image<'static> {
    Image::new(include_bytes!("../icons/tray/menu-bar-dot-32x44.rgba"), MENU_BAR_SIZE.0, MENU_BAR_SIZE.1)
}

/// L'alpaga en blanc sur la tuile violette de l'icône, près de l'horloge :
/// 16 px dessinés au pixel près pour un écran à 100 %, 32 px au-delà.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn tray(large: bool) -> Image<'static> {
    if large {
        Image::new(include_bytes!("../icons/tray/tray-32.rgba"), 32, 32)
    } else {
        Image::new(include_bytes!("../icons/tray/tray-16.rgba"), 16, 16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les images brutes ont bien la taille annoncée.
    #[test]
    fn raw_icons_match_their_size() {
        for icon in [menu_bar(), menu_bar_dot(), tray(false), tray(true), dot_badge()] {
            assert_eq!(icon.rgba().len(), (icon.width() * icon.height() * 4) as usize);
        }
    }

    /// Les deux dessins de la barre des menus, quels qu'ils soient : même
    /// taille, noir sur transparent (image « template »), et distincts. Rien
    /// d'autre n'est imposé, pour qu'un nouveau dessin les remplace sans
    /// toucher au code (#358).
    #[test]
    fn menu_bar_icons_are_templates() {
        let (plain, dot) = (menu_bar(), menu_bar_dot());
        assert_eq!((dot.width(), dot.height()), (plain.width(), plain.height()));
        for icon in [&plain, &dot] {
            for (i, pixel) in icon.rgba().chunks(4).enumerate() {
                let (x, y) = (i as u32 % icon.width(), i as u32 / icon.width());
                assert!(pixel[3] == 0 || pixel[..3] == [0, 0, 0], "pixel ({x}, {y}) ni noir ni transparent");
            }
        }
        assert_ne!(plain.rgba(), dot.rgba(), "le point ne se voit pas");
    }

    /// Le point de la barre des tâches : bleu au centre, transparent aux coins (#1292).
    #[test]
    fn dot_badge_is_a_blue_dot() {
        let icon = dot_badge();
        let pixel = |x: u32, y: u32| &icon.rgba()[((y * icon.width() + x) * 4) as usize..][..4];
        assert_eq!(pixel(16, 16), &[BLUE[0], BLUE[1], BLUE[2], 255]);
        assert_eq!(pixel(0, 0)[3], 0);
        assert_eq!(pixel(31, 31)[3], 0);
    }

    /// Pixels opaques exactement de cette couleur.
    fn opaque(icon: &Image<'_>, color: [u8; 3]) -> usize {
        icon.rgba().chunks(4).filter(|p| p[..3] == color && p[3] == 255).count()
    }

    /// La pastille près de l'horloge et dans la zone de notification (#1292),
    /// aux deux tailles de l'icône : rien sans non-lu ; un point bleu, sans
    /// rouge, pour les autres non-lus ; le nombre sur du rouge, sans bleu, pour
    /// les mentions et les messages privés, « 9+ » au-delà de 9.
    #[test]
    fn tray_badge_count_in_red_others_in_blue() {
        for base in [tray(false), tray(true)] {
            let size = base.width();
            assert_eq!(opaque(&base, RED) + opaque(&base, BLUE), 0, "{size} px : l'icône seule n'a ni rouge ni bleu");
            assert!(tray_badge(&base, Badge::Nothing).rgba() == base.rgba(), "{size} px : sans non-lu, l'icône seule");

            let dot = tray_badge(&base, Badge::Dot);
            assert!(opaque(&dot, BLUE) > 0, "{size} px : pas de point bleu");
            assert_eq!(opaque(&dot, RED), 0, "{size} px : du rouge pour un simple non-lu");

            let count = |n| tray_badge(&base, Badge::Count(n));
            for n in [1, 3, 12] {
                assert!(opaque(&count(n), RED) > 0, "{size} px, {n} : pas de rouge");
                assert_eq!(opaque(&count(n), BLUE), 0, "{size} px, {n} : du bleu pour une mention");
            }
            assert!(count(1).rgba() != count(3).rgba(), "{size} px : 1 et 3 se confondent");
            assert!(count(9).rgba() != count(12).rgba(), "{size} px : 9 et « 9+ » se confondent");
            assert!(count(12).rgba() == count(25).rgba(), "{size} px : au-delà de 9, « 9+ »");
        }
    }

    /// Écrit les icônes en RGBA brut dans `$ALPAGA_ICON_DUMP`, pour les
    /// regarder (aucun effet sans la variable).
    #[test]
    fn dump_icons() {
        let Ok(dir) = std::env::var("ALPAGA_ICON_DUMP") else { return };
        let base = Image::new_owned(vec![0x2f; 64 * 64 * 4], 64, 64);
        let icons = [
            ("badge-3", count_badge(3)),
            ("badge-12", count_badge(12)),
            ("menu-bar", menu_bar()),
            ("menu-bar-dot", menu_bar_dot()),
            ("dot-badge", dot_badge()),
            ("dot", with_dot(&base, BLUE)),
            ("tray", tray(false)),
            ("tray-dot", tray_badge(&tray(false), Badge::Dot)),
            ("tray-3", tray_badge(&tray(false), Badge::Count(3))),
            ("tray-12", tray_badge(&tray(false), Badge::Count(12))),
            ("tray-large", tray(true)),
            ("tray-large-dot", tray_badge(&tray(true), Badge::Dot)),
            ("tray-large-3", tray_badge(&tray(true), Badge::Count(3))),
            ("tray-large-12", tray_badge(&tray(true), Badge::Count(12))),
        ];
        for (name, icon) in icons {
            let path = format!("{dir}/{name}-{}x{}.rgba", icon.width(), icon.height());
            std::fs::write(path, icon.rgba()).unwrap();
        }
    }
}
