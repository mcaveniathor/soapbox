//! Display the host's fields of view, suspicions and noise cues.
use super::*;
use bevy::{asset::RenderAssetUsages, render::render_resource::PrimitiveTopology};
use night_shift::Sensor;

const ORANGE: u32 = 0xff9947;
const VIOLET: u32 = 0xbd97ff;
const GUARD: &[&str] = &[
    "...#######...",
    "..#ttttttt#..",
    ".#tssswssst#.",
    "..#########..",
    "..#ww####w#..",
    "..#ttttttt#..",
    "...#######...",
    ".##sstttss##.",
    "#ttss#w#sstt#",
    "#ss#sssss#ss#",
    ".##s#####s##.",
    "...#ss#ss#...",
    "..#tt###tt#..",
    "..###...###..",
];
const CAMERA: &[&str] = &[
    "...########..",
    "..#wwwwwww#..",
    ".#tttttttt##.",
    ".#ssssssst#w#",
    ".#ssssssst#w#",
    "..##########.",
    ".....#s#.....",
    "...##sss##...",
    "...#######...",
];

pub fn plugin(app: &mut App) {
    app.add_observer(signal)
        .add_systems(Update, (attach, draw_cones, ripples, tracers, status).chain().run_if(in_state(Screen::Playing)));
}

#[derive(Component)]
struct Beam;
#[derive(Component)]
struct Meter;
#[derive(Component)]
struct Sight;
#[derive(Component)]
struct Status;
#[derive(Component)]
struct Ripple(f32);

#[derive(Component)]
struct Tracer(f32);

fn tracers(mut commands: Commands, time: Res<Time>, mut shots: Query<(Entity, &mut Tracer, &mut Sprite)>) {
    for (id, mut life, mut sprite) in &mut shots {
        life.0 -= time.delta_secs();
        if life.0 <= 0. {
            commands.entity(id).despawn();
        } else {
            sprite.color.set_alpha(life.0 / 0.16);
        }
    }
}

fn signal(
    event: On<Cue<Signal>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut colors: ResMut<Assets<ColorMaterial>>,
) {
    let (at, tint, size) = match event.what {
        Signal::Sound(at) => (at, WHITE, 22.),
        Signal::Alarm(at) => (at, RED, 54.),
        Signal::Support(role, at) => (at, hud::color(role), 18.),
        Signal::Revived(at) => (at, MINT, 20.),
        Signal::Shot { from, to, hostile } => {
            let tint = if hostile { RED } else { GOLD };
            let delta = to - from;
            if delta.length_squared() > 0. {
                commands.spawn_playing((
                    Tracer(0.16),
                    Sprite::from_color(ink(tint), Vec2::new(delta.length(), 1.2)),
                    Transform::from_translation(from.midpoint(to).extend(6.))
                        .with_rotation(Quat::from_rotation_z(delta.to_angle())),
                ));
            }
            (to, tint, 12.)
        }
    };
    commands.spawn_playing((
        Ripple(0.),
        Mesh2d(meshes.add(Annulus::new(size - 0.9, size))),
        MeshMaterial2d(colors.add(ink(tint).with_alpha(0.6))),
        Transform::from_translation(at.extend(4.)).with_scale(Vec3::splat(0.25)),
    ));
}

fn ripples(
    mut commands: Commands,
    time: Res<Time>,
    mut colors: ResMut<Assets<ColorMaterial>>,
    mut rings: Query<(Entity, &mut Ripple, &mut Transform, &MeshMaterial2d<ColorMaterial>)>,
) {
    for (id, mut age, mut pos, material) in &mut rings {
        age.0 += time.delta_secs() * 2.;
        if age.0 >= 1. {
            commands.entity(id).despawn();
            continue;
        }
        pos.scale = Vec3::splat(0.25 + 0.75 * age.0);
        if let Some(mut color) = colors.get_mut(material) {
            color.color.set_alpha(0.6 * (1. - age.0));
        }
    }
}

fn attach(
    mut commands: Commands,
    ui: Res<Ui>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut colors: ResMut<Assets<ColorMaterial>>,
    observers: Query<(Entity, &Watch), Without<Sprite>>,
    floors: Query<(), Added<Floor>>,
) {
    if !floors.is_empty() {
        commands.spawn_playing((Status, label(&ui, "", Vec2::Y * 110., 6., MINT)));
    }
    for (id, watch) in &observers {
        let (pattern, tint) = match watch.sensor {
            Sensor::Camera => (CAMERA, VIOLET),
            Sensor::Guard => (GUARD, ORANGE),
        };
        commands.entity(id).insert(Sprite::from_image(images.add(icon(pattern, tint))));
        commands.spawn((
            ChildOf(id),
            Beam,
            Mesh2d(meshes.add(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()))),
            MeshMaterial2d(colors.add(ink(tint).with_alpha(0.3))),
            Transform::from_xyz(0., 0., -3.5),
        ));
        if watch.sensor == Sensor::Guard {
            let mut sight = ["..................."; 19];
            for row in [0, 18] {
                sight[row] = "ttttt.........ttttt";
            }
            for row in [1, 2, 3, 4, 14, 15, 16, 17] {
                sight[row] = "t.................t";
            }
            commands.spawn((
                ChildOf(id),
                Sight,
                Sprite::from_image(images.add(icon(&sight, GOLD))),
                Visibility::Hidden,
                Transform::from_xyz(0., 0., 3.),
            ));
        }
        commands.spawn((ChildOf(id), Meter, label(&ui, "", Vec2::Y * 13., 6., GOLD)));
    }
}

fn draw_cones(
    floor: Single<(&Floor, &Job)>,
    mut observers: Query<(Entity, &Watch, &mut Transform, &Children, &mut Sprite)>,
    mine: Query<(&Runner, &Gear), With<Controlled>>,
    guards: Query<(Entity, &Watch, &Guard)>,
    beams: Query<(&Mesh2d, &MeshMaterial2d<ColorMaterial>), With<Beam>>,
    mut sights: Query<&mut Visibility, With<Sight>>,
    mut meters: Query<(&mut Text2d, &mut Transform), (With<Meter>, Without<Watch>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut colors: ResMut<Assets<ColorMaterial>>,
) {
    let (floor, job) = *floor;
    let walls = floor.walls(job.stage);
    let selected = mine
        .iter()
        .find(|(_, kit)| !kit.health.is_dead() && !job.finished())
        .and_then(|(r, _)| target(r.at, &walls, guards.iter()));
    for (id, watch, mut pos, children, mut sprite) in &mut observers {
        let guard = guards.get(id).ok().map(|(_, _, g)| g);
        let disabled = guard.is_some_and(|g| g.health.is_dead());
        sprite.color = Color::WHITE.with_alpha(if disabled { 0.36 } else { 1. });

        pos.translation = watch.at.extend(4.);
        for child in children.iter() {
            if let Ok(mut visible) = sights.get_mut(child) {
                *visible = if selected == Some(id) { Visibility::Inherited } else { Visibility::Hidden };
            }
            if let Ok((mut text, mut offset)) = meters.get_mut(child) {
                // Crossing patrols can put two labels directly on top of each other.
                let crowded = guard.is_some()
                    && selected != Some(id)
                    && guards.iter().any(|(other, other_watch, _)| {
                        other != id
                            && other_watch.at.distance(watch.at) < 32.
                            && (selected == Some(other) || (selected.is_none() && other < id))
                    });
                offset.translation.y = if crowded { -13. } else { 13. };
                let value = if let Some(g) = guard.filter(|_| disabled) {
                    format!("OUT {}s", g.recovery.div_ceil(64))
                } else if let Some(g) = guard.filter(|_| job.alarmed || selected == Some(id)) {
                    let mark = format!("{} HP", g.health.current());
                    if watch.suspicion > 0. && !job.alarmed {
                        format!("{mark}  {:.0}%", (watch.suspicion * 100.).ceil())
                    } else {
                        mark
                    }
                } else if watch.suspicion > 0. && !job.alarmed {
                    format!("{:.0}%", (watch.suspicion * 100.).ceil())
                } else if watch.investigating.is_some() {
                    "?".into()
                } else {
                    String::new()
                };
                if text.0 != value {
                    text.0 = value;
                }
            }
            let Ok((mesh, material)) = beams.get(child) else {
                continue;
            };
            if disabled {
                if let Some(mut color) = colors.get_mut(material) {
                    color.color.set_alpha(0.);
                }
                continue;
            }
            let cone = watch.sensor.cone();
            let tint = if job.alarmed || watch.suspicion > 0. {
                RED
            } else if watch.sensor == Sensor::Camera {
                VIOLET
            } else {
                ORANGE
            };
            if let Some(mut color) = colors.get_mut(material) {
                color.color = ink(tint).with_alpha(0.28 + watch.suspicion * 0.22);
            }
            // Trace each fan edge against the very same jambs as the sight test.
            let ray = |i: usize| {
                let angle = watch.facing.to_angle() + cone.half_angle * (i as f32 / 64. - 1.);
                let dir = Dir2::from_angle(angle);
                let length = walls.distance(watch.at, dir, cone.range);
                (*dir * length).extend(0.).to_array()
            };
            let mut edge = ray(0);
            let mut positions = Vec::with_capacity(384);
            for i in 1..=128 {
                let next = ray(i);
                positions.extend([[0.; 3], edge, next]);
                edge = next;
            }
            if let Some(mut mesh) = meshes.get_mut(mesh) {
                mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            }
        }
    }
}

fn status(
    job: Single<&Job>,
    observers: Query<&Watch>,
    guards: Query<&Guard>,
    mut header: Single<(&mut Text2d, &mut TextColor), With<Status>>,
) {
    let danger = observers.iter().map(|w| w.suspicion).fold(0., f32::max);
    let (message, tint) = if job.failed {
        ("JOB FAILED   /   $0".into(), RED)
    } else if job.complete() {
        (format!("CREW TAKE    ${}", job.payout()), GOLD)
    } else if job.alarmed {
        let incoming = guards.iter().filter(|g| g.aim.elapsed() > 0).map(|g| g.aim.remaining()).min();
        if let Some(ticks) = incoming {
            let seconds = (u64::from(ticks) * 10).div_ceil(64) as f32 / 10.;
            (format!("ALARM   /   INCOMING   {seconds:.1}s"), RED)
        } else {
            ("ALARM   /   BONUS LOST".into(), RED)
        }
    } else if danger > 0. {
        (format!("DETECTION    {:.0}%", (danger * 100.).ceil()), RED)
    } else if observers.iter().any(|w| w.investigating.is_some()) {
        ("INVESTIGATING".into(), GOLD)
    } else {
        ("QUIET    +$5,000".into(), MINT)
    };
    let (label, color) = &mut *header;
    if label.0 != message {
        label.0 = message;
    }
    color.0 = ink(tint);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guest_attaches_one_beam_and_meter_even_if_the_watch_already_has_a_transform() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<ColorMaterial>>()
            .insert_resource(Ui {
                theme: default(),
                bold: default(),
                italic: default(),
                heading: default(),
                slanted_heading: default(),
            })
            .add_systems(Update, (attach, draw_cones).chain());
        app.world_mut().spawn((Floor::generate(17), Job::default()));
        let guard =
            Watch { sensor: Sensor::Guard, at: Vec2::X * 10., facing: Vec2::X, suspicion: 0.5, investigating: None };
        let first = app.world_mut().spawn(guard.clone()).id();
        let second = app.world_mut().spawn((guard, Transform::default())).id();
        app.update();
        app.update();
        let world = app.world();
        for id in [first, second] {
            assert!(world.get::<Sprite>(id).is_some());
            assert_eq!(world.get::<Transform>(id).unwrap().translation.x, 10.);
            let children = world.get::<Children>(id).unwrap();
            assert_eq!(children.len(), 3);
            assert!(children.iter().any(|e| world.get::<Sight>(e).is_some()));
            assert!(children.iter().any(|e| world.get::<Beam>(e).is_some()));
            let meter = children.iter().find(|&e| world.get::<Meter>(e).is_some()).unwrap();
            assert_eq!(world.get::<Text2d>(meter).unwrap().0, "50%");
        }
    }
}
