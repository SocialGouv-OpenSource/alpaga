//! Petites icônes dessinées à la volée : pastille de la barre des tâches de
//! Windows et icône de la barre des menus du Mac.

use tauri::image::Image;

const RED: [u8; 3] = [0xd9, 0x2d, 0x20];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];
const BLACK: [u8; 3] = [0x00, 0x00, 0x00];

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

fn rounded_rect(x: f32, y: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let dx = x - x.clamp(x0 + r, x1 - r);
    let dy = y - y.clamp(y0 + r, y1 - r);
    dx * dx + dy * dy <= r * r
}

fn triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let side = |u: (f32, f32), v: (f32, f32)| (p.0 - v.0) * (u.1 - v.1) - (u.0 - v.0) * (p.1 - v.1);
    let (d1, d2, d3) = (side(a, b), side(b, c), side(c, a));
    let negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(negative && positive)
}

/// Pastille rouge avec le nombre (au-delà de 9 : « 9+ »), posée sur le
/// bouton de Causerie dans la barre des tâches de Windows.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn count_badge(count: u32) -> Image<'static> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0; (SIZE * SIZE * 4) as usize];
    let center = SIZE as f32 / 2.0;
    paint(&mut rgba, SIZE, SIZE, RED, |x, y| disc(x, y, center, center, center));
    let glyphs: Vec<&[u8; 5]> = if count > 9 {
        vec![&GLYPHS[9], &GLYPHS[10]]
    } else {
        vec![&GLYPHS[count as usize]]
    };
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

/// L'icône de l'application, avec un point rouge en bas à droite : messages
/// en attente (icône près de l'horloge de Windows).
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

/// Bulle de dialogue à deux lignes, comme l'icône de l'application, en noir
/// sur transparent : le Mac l'adapte au thème de la barre des menus.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn menu_bar() -> Image<'static> {
    const SIZE: u32 = 36;
    let mut rgba = vec![0; (SIZE * SIZE * 4) as usize];
    paint(&mut rgba, SIZE, SIZE, BLACK, |x, y| {
        let body = rounded_rect(x, y, (2.5, 4.5, 33.5, 25.5), 6.5);
        let tail = triangle((x, y), (7.0, 24.0), (15.5, 24.0), (5.5, 32.5));
        let first = rounded_rect(x, y, (9.0, 10.5, 27.0, 13.5), 1.5);
        let second = rounded_rect(x, y, (9.0, 16.5, 21.5, 19.5), 1.5);
        (body || tail) && !first && !second
    });
    Image::new_owned(rgba, SIZE, SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Écrit les icônes en RGBA brut dans `$CAUSERIE_ICON_DUMP`, pour les
    /// regarder (aucun effet sans la variable).
    #[test]
    fn dump_icons() {
        let Ok(dir) = std::env::var("CAUSERIE_ICON_DUMP") else { return };
        let base = Image::new_owned(vec![0x2f; 64 * 64 * 4], 64, 64);
        let icons = [
            ("badge-3", count_badge(3)),
            ("badge-12", count_badge(12)),
            ("menu-bar", menu_bar()),
            ("dot", with_dot(&base)),
        ];
        for (name, icon) in icons {
            let path = format!("{dir}/{name}-{}x{}.rgba", icon.width(), icon.height());
            std::fs::write(path, icon.rgba()).unwrap();
        }
    }
}
