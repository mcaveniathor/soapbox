//! Pixel tiles drawn at 24 pixels per lot. Rebuild the map only after an edit.
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use soapbox::prelude::*;
use town::{
    HEIGHT,
    Lot::{self, *},
    Town, WIDTH, neighbors,
};

const N: i32 = 24;
const INK: u32 = 0x344950;
const IVORY: u32 = 0xffedbc;
const SHADE: u32 = 0x698f54;
const BEAM: u32 = 0x885140;
const GOLD: u32 = 0xffc65a;
const TILE: u32 = 0xf47247;
const SKY: u32 = 0x68cee0;

struct Canvas {
    w: i32,
    h: i32,
    rgba: Vec<u8>,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Self {
        Self { w, h, rgba: vec![0; (w * h * 4) as usize] }
    }

    fn pixel(&mut self, x: i32, y: i32, c: u32) {
        if x < 0 || x >= self.w || y < 0 || y >= self.h {
            return;
        }
        let i = ((y * self.w + x) * 4) as usize;
        self.rgba[i..i + 4].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        for j in y..y + h {
            for i in x..x + w {
                self.pixel(i, j, c);
            }
        }
    }

    fn image(self) -> Image {
        let mut img = Image::new(
            Extent3d { width: self.w as u32, height: self.h as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            self.rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        img.sampler = ImageSampler::nearest();
        img
    }

    fn pine(&mut self, x: i32, y: i32, height: i32, light: bool) {
        let top = y - height;
        self.rect(x - 3, y - 1, 9, 2, SHADE);
        self.rect(x - 1, y - 5, 3, 6, BEAM);
        for row in 0..height - 2 {
            let radius = 1 + row / 4 + row % 4 / 2;
            self.rect(x - radius, top + row, radius * 2 + 1, 1, 0x205957);
            self.rect(x - radius, top + row, radius + 1, 1, if light { 0x45a45d } else { 0x338063 });
            if row % 4 != 3 {
                self.rect(x - radius, top + row, 2, 1, if light { 0x97ce59 } else { 0x63b46b });
            }
        }
    }

    fn house(&mut self, x: i32, y: i32, hall: bool) {
        let roof = if hall { 0x367ea0 } else { TILE };
        self.rect(x + 4, y + 15, 19, 7, SHADE);
        self.rect(x + 4, y + 9, 16, 12, INK);
        self.rect(x + 5, y + 10, 14, 10, IVORY);
        self.rect(x + 5, y + 10, 14, 4, 0xd29660);
        self.rect(x + 17, y + 10, 2, 10, 0xbd8053);
        for wx in [6, 14] {
            self.rect(x + wx, y + 14, 3, 4, BEAM);
            self.rect(x + wx, y + 14, 2, 3, SKY);
        }
        self.rect(x + 10, y + 15, 3, 6, BEAM);
        self.rect(x + 9, y + 20, 5, 2, 0xe0bd85);
        self.rect(x + 15, y + 2, 3, 6, BEAM);
        self.rect(x + 15, y + 2, 3, 1, IVORY);
        for row in 0..9 {
            let l = 6 - row / 2;
            self.rect(x + l - 1, y + 4 + row, 26 - 2 * l, 1, INK);
            if row < 8 {
                self.rect(
                    x + l,
                    y + 4 + row,
                    24 - 2 * l,
                    1,
                    if row % 3 == 0 { if hall { 0x26516d } else { 0xbd4f39 } } else { roof },
                );
                self.rect(x + l, y + 4 + row, 2, 1, if hall { SKY } else { GOLD });
            }
        }
        if hall {
            self.rect(x + 8, y + 3, 7, 11, INK);
            self.rect(x + 9, y + 4, 5, 10, IVORY);
            self.rect(x + 10, y + 6, 3, 3, INK);
            self.pixel(x + 11, y + 6, IVORY);
            self.rect(x + 8, y + 2, 7, 2, 0x286785);
            self.rect(x + 10, y, 3, 2, GOLD);
        }
    }

    fn lot(&mut self, lot: Lot, x: i32, y: i32) {
        let mut r = |a, b, w, h, c| self.rect(x + a, y + b, w, h, c);
        match lot {
            Grove => {
                self.pine(x + 6, y + 13, 12, false);
                self.pine(x + 17, y + 18, 16, true);
                self.pine(x + 9, y + 22, 14, false);
            }
            Home | Hall => self.house(x, y, lot == Hall),
            Farm => {
                r(1, 3, 22, 19, BEAM);
                r(2, 4, 20, 17, 0xc38742);
                for row in 0..4 {
                    for col in 0..6 {
                        r(3 + col * 3, 5 + row * 4, 2, 3, 0xad6734);
                        r(3 + col * 3, 4 + row * 4, 2, 2, GOLD);
                        r(3 + col * 3, 4 + row * 4, 1, 1, IVORY);
                    }
                }
                for yy in [3, 19] {
                    r(1, yy, 22, 1, IVORY);
                    for xx in [1, 8, 15, 21] {
                        r(xx, yy - 1, 1, 4, IVORY);
                    }
                }
            }
            Market => {
                r(3, 7, 18, 14, INK);
                r(4, 7, 16, 14, BEAM);
                r(6, 8, 12, 9, INK);
                for i in 0..7 {
                    let stripe = if i % 2 == 0 { 0xd04843 } else { IVORY };
                    r(2 + i * 3, 5, 3, 7, stripe);
                    r(3 + i * 3, 12, 2, 1, stripe);
                }
                r(4, 16, 16, 2, IVORY);
                for i in 0..5 {
                    r(5 + i * 3, 15 - i % 2, 2, 2, [GOLD, TILE, 0x91c955][i as usize % 3]);
                }
                r(6, 18, 12, 2, 0xc28144);
            }
            Mill => {
                r(3, 5, 17, 14, INK);
                r(4, 6, 15, 12, 0xa26940);
                for i in 0..5 {
                    r(5 + i * 3, 6, 1, 11, BEAM);
                }
                r(13, 1, 4, 6, INK);
                r(14, 1, 2, 6, 0xcb7951);
                for row in 0..7 {
                    r(2, 3 + row, 19, 1, if row % 2 == 0 { 0x375e69 } else { 0x518891 });
                }
                r(6, 11, 6, 8, INK);
                r(14, 11, 4, 3, SKY);
                for (i, j) in [(10, 17), (12, 14), (14, 18)] {
                    r(i, j, 8, 4, BEAM);
                    r(i, j, 8, 1, 0xe39a58);
                    r(i, j, 3, 3, IVORY);
                    r(i + 1, j + 1, 1, 1, BEAM);
                }
            }
            Park => {
                r(1, 2, 22, 20, 0x479456);
                r(2, 3, 20, 18, 0x82c861);
                r(10, 3, 4, 18, IVORY);
                r(2, 10, 20, 4, IVORY);
                r(7, 7, 10, 10, INK);
                r(8, 8, 8, 8, SKY);
                r(11, 9, 2, 4, IVORY);
                r(10, 9, 4, 1, IVORY);
                for (i, j) in [(3, 5), (17, 17), (17, 5), (3, 17)] {
                    r(i, j, 4, 2, 0x338063);
                    r(i + 1, j - 1, 2, 2, 0xff8964);
                }
            }
            Grass => {
                for i in 4..20 {
                    r(i, i, 3, 3, 0xf57661);
                    r(i, 23 - i, 3, 3, 0xf57661);
                }
            }
            Road => {
                r(1, 6, 22, 12, INK);
                r(1, 7, 22, 10, 0x727d80);
                for i in [3, 11, 19] {
                    r(i, 11, 4, 1, IVORY);
                }
            }
            Water => {}
        }
    }

    fn road(&mut self, x: i32, y: i32, borders: &[(i32, i32)]) {
        for (width, c) in [(6, 0xd1b58a), (5, INK), (4, 0x707b80)] {
            for &(dx, dy) in borders {
                for distance in 0..=12 - width {
                    let (cx, cy) = (x + 12 + dx * distance, y + 12 + dy * distance);
                    self.rect(cx - width, cy - width, width * 2, width * 2, c);
                }
            }
        }
        for &(dx, dy) in borders {
            for d in 6..10 {
                self.pixel(x + 12 + d * dx, y + 12 + d * dy, IVORY);
            }
        }
    }
}

pub fn icon(lot: Lot) -> Image {
    let mut c = Canvas::new(N, N);
    c.lot(lot, 0, 0);
    c.image()
}

pub fn map(town: &Town) -> Image {
    let mut c = Canvas::new(N * WIDTH as i32, N * HEIGHT as i32);
    let mut rng = Rng::new(75);
    let lots = town.lots();
    // Round the stepped shoreline inside a narrow margin around each tile.
    for y in 0..c.h {
        let edge = |row: usize| lots[row * WIDTH..][..WIDTH].iter().take_while(|&&s| s == Water).count() as i32 * N;
        let row = (y / N) as usize;
        let mut shore = edge(row);
        let next = if y % N < 12 { row.saturating_sub(1) } else { (row + 1).min(HEIGHT - 1) };
        let blend = ((y % N - 12).abs() - 4).max(0);
        shore += (edge(next) - shore) * blend / 16 + (y / 4 % 3) - 1;
        for x in 0..c.w {
            let tone = match shore - x {
                20.. => 0x2b94b5,
                9..=19 => 0x36abc0,
                4..=8 => 0x5bcac9,
                3 => 0xb8efdc,
                0..=2 => 0xffdc96,
                _ if x % N == 0 || y % N == 0 => 0x84b85f,
                _ if (x / N + y / N) % 2 == 0 => 0x99c96b,
                _ => 0x95c667,
            };
            c.pixel(x, y, tone);
        }
        for _ in 0..5 {
            let x = rng.below(c.w as usize) as i32;
            if x < shore - 6 {
                c.rect(x, y, 3, 1, 0x62cbd7);
            } else if x > shore + 2 {
                c.rect(x, y, 2, 1, if rng.chance(0.5) { 0xb6db75 } else { 0x80b45e });
            }
        }
    }
    let network = town.network();
    for (i, &lot) in lots.iter().enumerate() {
        let (x, y) = ((i % WIDTH) as i32 * N, (i / WIDTH) as i32 * N);
        match lot {
            Road => {
                let mut links = vec![(0, 0)];
                for n in neighbors(i).filter(|&n| matches!(lots[n], Hall | Road)) {
                    links.push(((n % WIDTH) as i32 - (i % WIDTH) as i32, (n / WIDTH) as i32 - (i / WIDTH) as i32));
                }
                c.road(x, y, &links);
            }
            Water | Grass => continue,
            _ => c.lot(lot, x, y),
        }
        if !network.active[i] && lot != Grove {
            c.rect(x + 15, y + 1, 8, 10, 0xb44336);
            c.rect(x + 18, y + 2, 2, 5, IVORY);
            c.rect(x + 18, y + 8, 2, 2, IVORY);
        }
    }
    // Mark reserved sites even while construction is paused.
    for job in town.projects() {
        let i = job.output.0;
        let (x, y) = ((i % WIDTH) as i32 * N, (i / WIDTH) as i32 * N);
        for dx in [5, 16] {
            c.rect(x + dx, y + 11, 3, 8, 0x584532);
        }
        c.rect(x + 3, y + 8, 18, 6, 0x584532);
        c.rect(x + 3, y + 7, 18, 5, 0xffc557);
        for n in 0..4 {
            for row in 0..5 {
                c.rect(x + 5 + n * 4 - row / 2, y + 7 + row, 2, 1, 0x584532);
            }
        }
    }
    c.image()
}
