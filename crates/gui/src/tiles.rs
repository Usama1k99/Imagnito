//! The tile picture that empty sides show. It does what the tool does: whole on one side,
//! scrambled on the other, or with letters in it.

use eframe::egui::{Align2, Color32, Mesh, Pos2, Rect, Shape, Ui, lerp, vec2};

use crate::theme::{AMBER, BLUE, INK, NAVY, ON_BLUE, bold};

/// How a side shows the picture. Each part runs from 0 to 1, so one can turn into another.
#[derive(Clone, Copy)]
pub struct Scene {
    pub scrambled: f32,
    pub letters: f32,
    /// How solid the tiles are. The letters can outlast them.
    pub tiles: f32,
}

const MESSAGE: &str = "meetmebytheoldbridgeatnine";

fn hash(i: usize) -> u32 {
    let mut h = (i as u32).wrapping_add(0x9e37_79b9).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |a: u8, b: u8| lerp(f32::from(a)..=f32::from(b), t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

const NAVY_LIGHT: Color32 = Color32::from_rgb(0x43, 0x5e, 0x94);

/// The colour at a place in the picture: a low sun over three ridges.
fn color(x: f32, y: f32) -> Color32 {
    let ridges = [
        (0.86 + 0.06 * (x * 7.0 + 0.6).sin() + 0.02 * (x * 17.0).sin(), Color32::from_rgb(0x17, 0x22, 0x3a)),
        (
            0.72 + 0.07 * (x * 5.2 + 2.4).sin() + 0.03 * (x * 13.0 + 1.0).sin(),
            Color32::from_rgb(0x27, 0x38, 0x5c),
        ),
        (0.58 + 0.10 * (x * 4.4 + 4.0).sin() + 0.02 * (x * 15.0 + 2.0).sin(), NAVY_LIGHT),
    ];
    if let Some(&(_, ridge)) = ridges.iter().find(|r| y > r.0) {
        return ridge;
    }
    blend(blend(BLUE, NAVY, 0.3), Color32::from_rgb(0xc4, 0xe5, 0xff), (y / 0.62).powf(1.4))
}

pub fn paint(ui: &Ui, area: Rect, scene: Scene) {
    let size = (area.width() / 26.0).clamp(17.0, 30.0);
    let across = (area.width() / size).round().max(1.0) as usize;
    let down = (area.height() / size).round().max(1.0) as usize;
    let tile = vec2(area.width() / across as f32, area.height() / down as f32);
    let place = |i: usize| area.min + vec2((i % across) as f32 * tile.x, (i / across) as f32 * tile.y);

    // Between four tiles, so it's round.
    let sun = vec2((across as f32 * 0.74).round(), (down as f32 * 0.24).round());

    let mut order: Vec<usize> = (0..across * down).collect();
    order.sort_by_key(|&i| hash(i));

    let mut mesh = Mesh::default();
    let mut letters = MESSAGE.chars();
    let painter = ui.painter().with_clip_rect(area);
    let mut text = Vec::new();
    for (i, &other) in order.iter().enumerate() {
        let (x, y) = ((i % across) as f32 + 0.5, (i / across) as f32 + 0.5);
        let base = if (vec2(x, y) - sun).length() < (across as f32 * 0.115).max(3.0).min(down as f32 * 0.3) {
            AMBER
        } else {
            color(x / across as f32, y / down as f32)
        };
        // No two printed tiles are quite the same.
        let shade = (hash(i + 7919) % 100) as f32 / 100.0;
        let light = |part: u8| (f32::from(part) * (0.88 + shade * 0.2)).min(255.0) as u8;
        let fill = Color32::from_rgb(light(base.r()), light(base.g()), light(base.b()));
        // Tiles leave one after another, not all at once.
        let start = (hash(i + 104_729) % 100) as f32 / 100.0 * 0.45;
        let t = ((scene.scrambled - start) / 0.55).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        let from: Pos2 = place(i);
        let corner = from.lerp(place(other), t);
        let fill = fill.gamma_multiply(scene.tiles);
        mesh.add_colored_rect(Rect::from_min_size(corner, tile).shrink(0.5), fill);
        // Some tiles carry a letter. In reading order they spell something.
        if scene.letters > 0.0
            && hash(i + 31).is_multiple_of(14)
            && let Some(letter) = letters.next()
        {
            let bright = u32::from(base.r()) + u32::from(base.g()) * 2 + u32::from(base.b()) > 620;
            let ink = if bright { ON_BLUE } else { INK };
            text.push((
                corner + tile / 2.0,
                letter,
                blend(INK, ink, scene.tiles).gamma_multiply(scene.letters),
            ));
        }
    }
    painter.add(Shape::mesh(mesh));
    for (at, letter, ink) in text {
        painter.text(at, Align2::CENTER_CENTER, letter, bold(tile.y * 0.78), ink);
    }
}

/// Four colours that stay apart for colour-blind eyes too: they differ in brightness.
const KEY_COLORS: [Color32; 4] =
    [Color32::from_rgb(0xf4, 0xf6, 0xf8), AMBER, BLUE, Color32::from_rgb(0xb8, 0x3b, 0x4a)];

/// Five colours for a key, so a mistyped one shows without revealing it. They only tell
/// one key in 1,024 from another, which is of little help to someone looking on.
pub fn key_colors(key: &str) -> [Color32; 5] {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for byte in key.bytes() {
        h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    h ^= h >> 32;
    h = h.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    std::array::from_fn(|i| KEY_COLORS[(h >> (54 + 2 * i)) as usize & 3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_their_own_colors() {
        assert_eq!(key_colors("Sunset2"), key_colors("Sunset2"));
        let all: std::collections::HashSet<_> = (0..4000).map(|i| key_colors(&format!("key{i}"))).collect();
        // 4,000 keys over 1,024 patterns should reach nearly all of them.
        assert!(all.len() > 950, "{}", all.len());
    }
}
