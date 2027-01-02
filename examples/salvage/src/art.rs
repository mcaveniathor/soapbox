//! Tiny sprites built out of horizontal runs of colour. One world unit is one deck pixel.
use salvage::{EXCHANGE, RELAY};
use soapbox::prelude::*;

pub const SPACE: u32 = 0x071221;
pub const WHITE: u32 = 0xeaf8ff;
pub const CYAN: u32 = 0x56eed3;
pub const GOLD: u32 = 0xffc259;
pub const CORAL: u32 = 0xff735d;

pub fn ink(n: u32) -> Color {
    Color::srgb_u8((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

pub fn label(ui: &Ui, title: &str, x: f32, y: f32, size: f32, color: u32) -> impl Bundle {
    (
        Text2d::new(title),
        ui.bold(32.),
        TextColor(ink(color)),
        Transform::from_xyz(x, y, 14.).with_scale(Vec3::splat(size / 32.)),
    )
}

fn rect(x: f32, y: f32, z: f32, w: f32, h: f32, color: u32) -> impl Bundle {
    (Sprite::from_color(ink(color), Vec2::new(w, h)), Transform::from_xyz(x, y, z))
}

pub const DRONE: &[&str] =
    &[".##.....##.", "#ww#####ww#", "#as#www#sa#", ".##btttb##.", "...#sss#...", "..c.###.c..", "..t.....t.."];
pub const PILOT: &[&str] = &[
    "....#######....",
    "...#wwwwwaa#...",
    "..#waaawaaaa#..",
    "..#a#########..",
    "..#a#cttwwwt#..",
    ".##a#tbbbbbt#..",
    "#s#a#bbbbbbs#..",
    "#s##aaaaaaa##..",
    "#s#a#######a#..",
    "#s#aawwwtaa#a#.",
    "#s#wawwwwaa#w#.",
    ".###sssssss###.",
    "...#aa###aa#...",
    "...#ss#.#ss#...",
    "...####.####...",
    "....tc...ct....",
];
pub const WRECK: &[&str] = &[
    "....####...###.",
    "...#wwaa#.#wa#.",
    "..#aabbba#wa#..",
    ".#aa#ssa#wa##..",
    ".#ab#bb#wa#ss#.",
    "..#aa##wa#ssb#.",
    ".##bb#wa#ssb##.",
    "#wwwwwwwaaab#..",
    "#aa#bb#aaab#...",
    ".##########....",
];
pub const CAN: &[&str] = &[
    "...#####..##.",
    "..#a###a##ss#",
    "..#a###a#ss#.",
    ".#wwwaaaaaa#.",
    "#waaaaaaaaab#",
    "#waaaawaaaab#",
    "#waaawwwaaab#",
    "#waawwwwwaab#",
    "#baawwwwwaab#",
    "#baaaawaaaab#",
    "#baaaaaaaaab#",
    ".#bbbbbbbbb#.",
    "..#########..",
];
pub const TOOL: &[&str] = &[
    ".......###...",
    "......#wa#...",
    ".....#waa#..#",
    ".....#waa###a",
    ".....#waaaaas",
    ".....#waaaas#",
    "....#waasss#.",
    "...#was####..",
    "..#was#......",
    ".#was#.......",
    "#waas#.......",
    "#aba#........",
    ".###.........",
];
const SHOP: &[&str] = &[
    "..##################..",
    ".#wwwwwwwwwwwwwwwwaa#.",
    "#aaaaaaaaaaaaaaaaaaaa#",
    "#aaawwwaaawwwaaawwwaa#",
    "#aaawwwaaawwwaaawwwaa#",
    ".####################.",
    "..#ss#bbbbbbbbbb#ss#..",
    "..#ss#bbttttttbb#ss#..",
    "..#ss#bbtbbbbtbb#ss#..",
    "..#ss#bbttttttbb#ss#..",
    "..#ss#bbbbbbbbbb#ss#..",
    ".#wwwwwwwwwwwwwwwwaa#.",
    ".#sssssssssssssssssb#.",
    ".#bbaaaaabbbbbaaaabb#.",
    ".#bbssssbbbbbbssssbb#.",
    ".####################.",
];
const TOWER: &[&str] = &[
    "........##........",
    ".......#ww#.......",
    "........##........",
    "..#.....ss.....#..",
    "..#w....ss....w#..",
    "..#ww...ss...ww#..",
    "...#wwwwwwwwww#...",
    "....#ssssssss#....",
    ".....##ssss##.....",
    ".......#bb#.......",
    ".......#aa#.......",
    "......#wssw#......",
    ".....#ws##sw#.....",
    "....#ws#..#sw#....",
    "...#ws#....#sw#...",
    ".#wwwwwwwwwwwwww#.",
    ".#sssssbbbbsssss#.",
    ".################.",
];

pub fn pixel_art(commands: &mut Commands, root: Entity, rows: &[&str], accent: u32) {
    commands.entity(root).insert((Transform::default(), Visibility::Inherited)).with_children(|parent| {
        for (i, row) in rows.iter().enumerate() {
            let mut x = -(row.len() as f32) / 2.;
            for run in row.as_bytes().chunk_by(|a, b| a == b) {
                let w = run.len() as f32;
                let y = (rows.len() as f32 - 1.) / 2. - i as f32;
                let color = match run[0] {
                    b'a' => accent,
                    b'w' => WHITE,
                    b's' => 0x7195ac,
                    b'b' => 0x274361,
                    b't' => CYAN,
                    b'c' => 0x369ac1,
                    _ => SPACE,
                };
                if run[0] != b'.' {
                    parent.spawn(rect(x + w / 2., y, 0., w, 1., color));
                }
                x += w;
            }
        }
    });
}

#[derive(Component)]
pub struct Lamp;

pub fn deck(mut commands: Commands, ui: Res<Ui>) {
    let mut strip = |x, y, z, w, h, c| {
        commands.spawn_playing(rect(x, y, z, w, h, c));
    };
    for i in 0..390 {
        let x = (i * 2371 % 499) as f32 - 249.;
        let y = (i * i * 113 % 293) as f32 - 146.;
        if x.abs() < 145. && y.abs() < 86. {
            continue;
        }
        strip(x, y, -9., 1., 1., if i % 7 == 0 { WHITE } else { 0x46698a });
    }
    for (w, h, z, c) in [(294., 124., -8., 0x314d66), (290., 120., -7., SPACE), (286., 116., -6., 0x112337)] {
        strip(0., 0., z, w, h, c);
    }
    for col in -8..=8 {
        for row in -3..=3 {
            let (x, y) = (col as f32 * 16., row as f32 * 16.);
            strip(x, y, -5., 15.6, 15.6, if (col + row) % 2 == 0 { 0x193249 } else { 0x193046 });
            strip(x - 6., y + 6., -4., 1., 1., 0x375069);
        }
    }
    // Broken ice line marks the start of the leaking deck plates.
    for i in -8..=8 {
        let x = i as f32 * 16.;
        strip(x, -49., -3.8, 15.5, 13., 0x214764);
        strip(x, salvage::LEAK_EDGE, -3.5, 8., 0.55, 0x81c7ef);
    }
    for side in [-1., 1.] {
        for n in -4..=4 {
            let x = n as f32 * 32.;
            strip(x, side * 60., -3., 24., 3., 0x57748a);
            strip(x, side * 60., -2., 12., 1., CYAN);
        }
        for i in -3..=3 {
            strip(side * 145., i as f32 * 16., -2., 3., 10., 0x7395a7);
        }
    }
    for x in [-112., 0., 112.] {
        strip(x, 12., -3., 4., 74., 0x0e2236);
        strip(x, 12., -2., 1., 74., 0x40728b);
    }
    strip(0., -25., -3., 228., 4., 0x0e2236);
    strip(0., -25., -2., 224., 1., 0x40728b);
    for (at, title, pattern, color) in [(EXCHANGE, "EXCHANGE", SHOP, GOLD), (RELAY, "RELAY", TOWER, CYAN)] {
        commands.spawn_playing(rect(at.x, at.y, -1., 37., 34., 0x0d2032));
        for side in [-1., 1.] {
            commands.spawn_playing(rect(at.x + side * 18., at.y, 0., 1., 34., color));
        }
        let id = commands.spawn_playing(()).id();
        pixel_art(&mut commands, id, pattern, color);
        commands
            .entity(id)
            .insert(Transform::from_translation((at + Vec2::Y * 3.).extend(1.)).with_scale(Vec3::splat(1.3)));
        commands.spawn_playing(label(&ui, title, at.x, at.y - 11., 4.5, color));
    }
    commands.spawn_playing((Lamp, rect(RELAY.x, RELAY.y + 14., 3., 4., 3., CORAL)));
    commands.spawn_playing(label(&ui, "DRIFT   /   SALVAGE", -114., 80., 7., GOLD));
}
