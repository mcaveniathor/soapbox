//! Bake the building into a single pixel-art sprite. Decoration never consumes
//! the generator's random stream or changes what a player can walk through.
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use night_shift::*;
use soapbox::prelude::*;

pub const NIGHT: u32 = 0x090e1c;
pub const MINT: u32 = 0x60fada;
pub const GOLD: u32 = 0xffcc58;
pub const RED: u32 = 0xff6576;
pub const WHITE: u32 = 0xe5f4ff;
pub const SLATE: u32 = 0x96abc6;
const DARK: u32 = 0x101726;

pub fn ink(rgb: u32) -> Color {
    Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

fn image(w: usize, h: usize, pixels: Vec<u8>) -> Image {
    let mut img = Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::nearest();
    img
}

pub const RUNNER: &[&str] = &[
    "....#####....",
    "...#wtttt#...",
    "..#wtttttt#..",
    "..#t######t#.",
    "..##wwwwsw#..",
    "..#s######s#.",
    "...#sstss#...",
    ".#tt#ttt#tt#.",
    "#stts###stts#",
    "#ss#ttstt#ss#",
    ".##s##w##s##.",
    "...#ss#ss#...",
    "..#tt###tt#..",
    "..###...###..",
];
pub const BAG: &[&str] = &[
    "....#####....",
    "...#tt#tt#...",
    "..#########..",
    ".#wtttwtttt#.",
    "#ttsttwttstt#",
    "#ttstwwwtstt#",
    "#ttsttwttstt#",
    "#ssstttttsss#",
    ".###########.",
];
pub const CARD: &[&str] = &[
    ".###########.",
    "#wwwwwwwwwww#",
    "#ttttttttttt#",
    "#############",
    "#ttttttttttt#",
    "#twwttsssstt#",
    "#twwtttttttt#",
    "#sssssssssss#",
    ".###########.",
];

pub fn icon(pattern: &[&str], tint: u32) -> Image {
    let mut pixels = Vec::new();
    for line in pattern {
        for c in line.bytes() {
            let rgb = match c {
                b't' => tint,
                b's' => 0x41506a,
                b'w' => WHITE,
                _ => 0x070b16,
            };
            pixels.extend([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, if c == b'.' { 0 } else { 255 }]);
        }
    }
    image(pattern[0].len(), pattern.len(), pixels)
}

struct Canvas(Vec<u8>);

impl Canvas {
    // Lower left corner, in world units.
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        for j in y.max(-135)..y.saturating_add(h).min(135) {
            for i in x.max(-240)..x.saturating_add(w).min(240) {
                let at = ((134 - j) * 480 + i + 240) as usize * 4;
                self.0[at..at + 4].copy_from_slice(&[(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255]);
            }
        }
    }

    fn room(&mut self, room: IVec2, floor: &Floor, index: usize) {
        let [x, y] = center(room).as_ivec2().to_array();
        let [w, h] = (SIZE * 0.5).as_ivec2().to_array();
        let special = room == floor.office || room == floor.vault || room == BAY;
        let (tile, light) = if room == floor.office {
            (0x433947, GOLD)
        } else if room == floor.vault {
            (0x45293c, RED)
        } else if room == BAY {
            (0x194048, MINT)
        } else {
            (if index.is_multiple_of(2) { 0x22334c } else { 0x2d304d }, 0x80bfea)
        };
        self.rect(x - w - 3, y - h - 3, 2 * w + 6, 2 * h + 6, DARK);
        self.rect(x - w - 2, y - h - 2, 2 * w + 4, 2 * h + 4, 0x596b8b);
        self.rect(x - w - 1, y - h - 2, 2 * w + 2, 2 * h + 3, 0x354565);
        self.rect(x - w + 3, y - h + 3, 2 * w - 6, 2 * h - 6, DARK);
        for j in -h + 4..h - 6 {
            for i in -w + 4..w - 4 {
                let shade = (12 - (i * i / 140 + j * j / 75)).max(0) + if i % 10 == 0 || j % 10 == 0 { 0 } else { 5 };
                self.rect(x + i, y + j, 1, 1, tile + shade as u32 * 0x010101);
            }
        }
        for dx in [-31, 21] {
            self.rect(x + dx - 1, y + h - 6, 12, 3, DARK);
            self.rect(x + dx, y + h - 5, 10, 1, light);
        }
        // Low cabinets and consoles along the walls.
        for (i, dx) in [-36, 20].into_iter().enumerate() {
            if (index + i).is_multiple_of(3) && !special {
                // Planter.
                self.rect(x + dx + 3, y + 12, 10, 5, DARK);
                self.rect(x + dx + 4, y + 13, 8, 3, 0x99705b);
                for (px, py, leaf) in [(2, 16, 0x207169), (8, 17, 0x25957c), (5, 19, 0x44b390)] {
                    self.rect(x + dx + px, y + py, 6, 4, leaf);
                    self.rect(x + dx + px + 1, y + py + 3, 3, 1, 0x7bd5a8);
                }
                continue;
            }
            if room == BAY && i == 0 {
                continue;
            }
            self.rect(x + dx, y + 12, 16, 10, DARK);
            self.rect(x + dx + 1, y + 15, 14, 6, 0x52637b);
            self.rect(x + dx + 1, y + 20, 14, 1, 0x778aa1);
            if room == floor.office || (index + i).is_multiple_of(2) {
                self.rect(x + dx + 4, y + 17, 8, 5, DARK);
                self.rect(x + dx + 5, y + 18, 6, 3, light);
                self.rect(x + dx + 5, y + 15, 5, 1, SLATE);
            } else {
                for j in [3, 8, 13] {
                    self.rect(x + dx + j, y + 13, 1, 3, DARK);
                }
            }
        }
        if room == BAY {
            // Armoured van parked along the loading stripes.
            for j in -4..=4 {
                self.rect(x - 36, y + j * 5, 18, 1, 0x497171);
            }
            self.rect(x - 34, y - 17, 15, 33, DARK);
            self.rect(x - 33, y - 14, 13, 28, 0x7793aa);
            self.rect(x - 32, y - 12, 11, 19, 0xb4cedb);
            self.rect(x - 32, y + 7, 11, 4, 0x17253a);
            self.rect(x - 32, y + 11, 11, 3, 0xe3f4f6);
            for i in [-32, -23] {
                self.rect(x + i, y + 14, 2, 1, GOLD);
                self.rect(x + i, y - 15, 2, 2, RED);
            }
            for edge in [-14, 9] {
                for height in [-10, 7] {
                    self.rect(x + edge, y + height, 5, 1, MINT);
                }
            }
        } else {
            if !special && index.is_multiple_of(3) {
                for dx in [-35, 19] {
                    self.rect(x + dx, y - 24, 16, 10, DARK);
                    for row in 0..3 {
                        self.rect(x + dx + 1, y - 22 + row * 3, 14, 2, 0x485979);
                        self.rect(x + dx + 2, y - 22 + row * 3, 2, 1, MINT);
                        self.rect(x + dx + 5, y - 22 + row * 3, 1, 1, GOLD);
                    }
                }
            }
            for i in 0..if special { 2 } else { index % 3 } {
                let a = x + if i == 0 { -35 } else { 23 };
                self.rect(a, y - 24, 12, 11, DARK);
                self.rect(a + 1, y - 22, 10, 8, 0x58647d);
                self.rect(a + 2, y - 21, 8, 6, 0x38455e);
                self.rect(a + 4, y - 17, 4, 2, if room == floor.vault { GOLD } else { SLATE });
            }
        }
    }
}

pub fn building(floor: &Floor) -> Image {
    let mut c = Canvas(vec![0; 480 * 270 * 4]);
    c.rect(-240, -135, 480, 270, NIGHT);
    for i in -23..=23 {
        c.rect(i * 10, -102, 1, 205, 0x101929);
        for j in -10..=10 {
            c.rect(i * 10, j * 10, 1, 1, 0x263349);
        }
    }
    for j in -10..=10 {
        c.rect(-230, j * 10, 460, 1, 0x101929);
    }
    for y in [-103, 102] {
        c.rect(-218, y, 436, 1, 0x314159);
        c.rect(-218, y, 20, 1, MINT);
    }
    for (i, &room) in floor.map.rooms().iter().enumerate() {
        c.room(room, floor, i);
    }
    for &[a, b] in floor.map.doors() {
        let [x, y] = center(a).midpoint(center(b)).as_ivec2().to_array();
        let half = WIDTH as i32 / 2;
        let tint = if [a, b].contains(&floor.vault) { RED } else { 0x83afcc };
        let mut across = |offset, along, w, h, color| {
            if a.x == b.x {
                c.rect(x + offset, y + along, w, h, color);
            } else {
                c.rect(x + along, y + offset, h, w, color);
            }
        };
        across(-half, -6, half * 2, 12, 0x32415b);
        for side in [-half - 2, half] {
            across(side, -5, 2, 10, DARK);
            across(side, -3, 2, 6, tint);
        }
        for i in -2..=2 {
            across(i * 5, -1, 2, 2, 0x536788);
        }
    }
    image(480, 270, c.0)
}

/// A separate skyline for the title screen. Keep the menu side clear.
pub fn skyline() -> Image {
    let mut c = Canvas(vec![0; 480 * 270 * 4]);
    let mut rng = Rng::new(19);
    for x in -240..240 {
        for y in -135..135 {
            let glow = (1. - Vec2::new((x - 103) as f32, (y + 32) as f32).length() / 224.).max(0.);
            let rgb = NIGHT + (glow * 53.) as u32 * 65536 + (glow * 71.) as u32 * 256 + (glow * 110.) as u32;
            c.rect(x, y, 1, 1, rgb);
        }
    }
    for _ in 0..120 {
        c.rect(rng.below(300) as i32 - 60, rng.below(127) as i32, 1, 1, 0x607b99);
    }
    for y in -32..=32 {
        let radius = ((32 * 32 - y * y) as f32).sqrt() as i32;
        if y > -5 || y % 4 != 0 {
            c.rect(117 - radius, 59 + y, radius * 2, 1, 0xaaffed - (32 - y) as u32 * 0x010101);
        }
    }
    for (layer, color) in [0x283955, 0x182642, 0x0c1428].into_iter().enumerate() {
        let mut x = -50;
        while x < 240 {
            let w = (18 + rng.below(22) as i32).min(240 - x);
            let top = rng.below(86) as i32 - 25 - layer as i32 * 34 - (40 - x).max(0) / 2;
            c.rect(x, -135, w, 135 + top, color);
            if w >= 15 {
                c.rect(x + 3, top, w / 2, 5, color);
                if rng.chance(0.4) {
                    c.rect(x + 6, top, 1, 19, color);
                    c.rect(x + 6, top + 19, 1, 1, RED);
                }
            }
            for i in (x + 2..x + w - 3).step_by(5) {
                for j in (-129..top - 4).step_by(6) {
                    if rng.chance(0.39) {
                        let lit = *rng.pick(&[0x375475, 0x478091, 0x576886, 0xf8b86a, 0x304666]);
                        c.rect(i, j, 3, 2, lit);
                    }
                }
            }
            x += w;
        }
    }
    c.rect(-56, -135, 296, 37, NIGHT);
    c.rect(-56, -100, 296, 2, 0x35415b);
    image(480, 270, c.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipping_keeps_edge_pixels_without_wrapping_to_another_row() {
        let mut c = Canvas(vec![0; 480 * 270 * 4]);
        c.rect(-241, -138, 2, 4, WHITE);
        c.rect(239, 134, i32::MAX, i32::MAX, WHITE);
        c.rect(-242, 0, 2, 1, WHITE);
        c.rect(240, 0, 2, 1, WHITE);
        let painted: Vec<_> =
            c.0.as_chunks::<4>().0.iter().enumerate().filter_map(|(i, pixel)| (pixel[3] != 0).then_some(i)).collect();
        assert_eq!(painted, [479, 269 * 480]);
    }
}
