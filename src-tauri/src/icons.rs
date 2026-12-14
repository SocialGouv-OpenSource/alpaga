//! Petites icônes : la pastille de la barre des tâches de Windows, dessinée à
//! la volée, et l'alpaga de la barre des menus du Mac et de la zone de
//! notification de Windows. Avec un point, l'un et l'autre disent « des
//! messages non lus » (#358).
//!
//! L'alpaga vient des icônes du site (dépôt `alpaga-website`, `icones/bureau/tray/`,
//! #380), en images brutes RGBA (pas de décodeur PNG à embarquer) ; les PNG
//! voisins servent à les regarder.

use tauri::image::Image;

const RED: [u8; 3] = [0xd9, 0x2d, 0x20];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];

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

/// Pastille rouge avec le nombre (au-delà de 9 : « 9+ »), posée sur le
/// bouton d'Alpaga dans la barre des tâches de Windows.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn count_badge(count: u32) -> Image<'static> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0; (SIZE * SIZE * 4) as usize];
    let center = SIZE as f32 / 2.0;
    paint(&mut rgba, SIZE, SIZE, RED, |x, y| disc(x, y, center, center, center));
    let glyphs: Vec<&[u8; 5]> = if count > 9 { vec![&GLYPHS[9], &GLYPHS[10]] } else { vec![&GLYPHS[count as usize]] };
    let scale = if glyphs.len() == 1 { 4.0 } else { 3.0 };
    let width = (glyphs.len() as f32 * 4.0 - 1.0) * scale;
    let (left, top) = (center - width / 2.0, center - 2.5 * scale);
    paint(&mut rgba, SIZE, SIZE, WHITE, |x, y| {
        let column = ((x - left) / scale).floor() as i32;
        let row = ((y - top) / scale).floor() as i32;
        let (index, column) = (column.div_euclid(4), column.rem_euclid(4));
        index >= 0
            && (index as usize) < glyphs.len()
            && column < 3
            && (0..5).contains(&row)
            && (glyphs[index as usize][row as usize] >> (2 - column)) & 1 == 1
    });
    Image::new_owned(rgba, SIZE, SIZE)
}

/// Point rouge cerclé de blanc, sans nombre, posé sur le bouton d'Alpaga dans
/// la barre des tâches de Windows : des messages non lus, sans mention ni
/// message privé (#358).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn dot_badge() -> Image<'static> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0; (SIZE * SIZE * 4) as usize];
    let center = SIZE as f32 / 2.0;
    paint(&mut rgba, SIZE, SIZE, WHITE, |x, y| disc(x, y, center, center, 11.0));
    paint(&mut rgba, SIZE, SIZE, RED, |x, y| disc(x, y, center, center, 8.5));
    Image::new_owned(rgba, SIZE, SIZE)
}

/// L'icône près de l'horloge, avec un point rouge en bas à droite : messages
/// en attente (Windows).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn with_dot(base: &Image<'_>) -> Image<'static> {
    let (width, height) = (base.width(), base.height());
    let mut rgba = base.rgba().to_vec();
    let size = width.min(height) as f32;
    let r = size * 0.24;
    let (cx, cy) = (width as f32 - r - size * 0.01, height as f32 - r - size * 0.01);
    paint(&mut rgba, width, height, WHITE, |x, y| disc(x, y, cx, cy, r));
    paint(&mut rgba, width, height, RED, |x, y| disc(x, y, cx, cy, r - size * 0.05));
    Image::new_owned(rgba, width, height)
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

    /// Le point de la barre des tâches : rouge au centre, transparent aux coins.
    #[test]
    fn dot_badge_is_a_red_dot() {
        let icon = dot_badge();
        let pixel = |x: u32, y: u32| &icon.rgba()[((y * icon.width() + x) * 4) as usize..][..4];
        assert_eq!(pixel(16, 16), &[RED[0], RED[1], RED[2], 255]);
        assert_eq!(pixel(0, 0)[3], 0);
        assert_eq!(pixel(31, 31)[3], 0);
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
            ("dot", with_dot(&base)),
            ("tray", tray(false)),
            ("tray-dot", with_dot(&tray(false))),
            ("tray-large", tray(true)),
            ("tray-large-dot", with_dot(&tray(true))),
        ];
        for (name, icon) in icons {
            let path = format!("{dir}/{name}-{}x{}.rgba", icon.width(), icon.height());
            std::fs::write(path, icon.rgba()).unwrap();
        }
    }
}
