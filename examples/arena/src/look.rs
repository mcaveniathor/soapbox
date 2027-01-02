//! Everything there is to see: fighters, walls, shots and the score.

use soapbox::audio::samples;
use soapbox::prelude::*;

use crate::rules::{
    ARENA, Boosts, CLINIC, CLINIC_HALF, Down, Fighter, Gun, Health, Pickup, PickupKind, Points, RADIUS, Round, Shield,
    Shot, Struck, Supplies, Wall, Weapon,
};

const CYAN: Color = Color::srgb(0.35, 0.95, 0.91);
const ICE: Color = Color::srgb(0.40, 0.76, 1.);
const MINT: Color = Color::srgb(0.44, 0.94, 0.66);
const INK: Color = Color::srgb(0.1, 0.1, 0.13);

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(Color::srgb(0.16, 0.18, 0.24)))
        .init_resource::<Feed>()
        .add_systems(Startup, (setup, make_sounds))
        .add_observer(draw_shot)
        .add_observer(draw_flight)
        .add_observer(draw_end)
        .add_observer(draw_struck)
        .add_observer(crates_opened)
        .add_systems(OnEnter(Screen::Playing), draw_score)
        // Once this frame's places are known.
        .add_systems(
            PostUpdate,
            (update_health_bars::<Health>, update_progress_bars::<Gun>, update_progress_bars::<Shield>),
        )
        .add_systems(PostUpdate, follow_fighters.after(PhysicsSystems::Writeback).before(TransformSystems::Propagate))
        .add_systems(
            Update,
            (
                draw_objectives,
                draw_walls,
                draw_fighters,
                draw_pickups,
                show_weapons,
                show_ammo,
                follow_me,
                show_talking,
                (read_news, write_score).chain().run_if(in_state(Screen::Playing)),
            ),
        );
}

pub fn color(slot: usize) -> Color {
    Color::hsl((slot as f32 * 137.5) % 360.0, 0.75, 0.6)
}

fn setup(mut commands: Commands) {
    commands.spawn((
        MainCamera,
        Camera2dRig {
            bounds: Some(Rect::from_center_half_size(Vec2::ZERO, ARENA + 60.0)),
            ..Camera2dRig::new(1000.0, 562.0)
        },
    ));
    commands
        .spawn((Sprite::from_color(Color::srgb(0.24, 0.27, 0.35), ARENA * 2.0), Transform::from_xyz(0.0, 0.0, -10.0)));
    commands
        .spawn((
            Sprite::from_color(Color::srgb(0.14, 0.32, 0.30), Vec2::splat(2. * CLINIC_HALF)),
            Transform::from_translation(CLINIC.extend(-8.)),
        ))
        .with_children(|zone| {
            for sign in [-1., 1.] {
                let edge = sign * (CLINIC_HALF - 1.);
                zone.spawn((
                    Sprite::from_color(MINT, Vec2::new(2. * CLINIC_HALF, 2.)),
                    Transform::from_xyz(0., edge, 1.),
                ));
                zone.spawn((
                    Sprite::from_color(MINT, Vec2::new(2., 2. * CLINIC_HALF)),
                    Transform::from_xyz(edge, 0., 1.),
                ));
            }
            for size in [Vec2::new(32., 10.), Vec2::new(10., 32.)] {
                zone.spawn((Sprite::from_color(MINT, size), Transform::from_xyz(0., 0., 1.)));
            }
            zone.spawn((
                Text2d::new("HEAL"),
                TextFont::from_font_size(13.),
                TextColor(MINT),
                Transform::from_xyz(0., -35., 1.),
            ));
        });
}

fn draw_walls(new: Query<(Entity, &Wall), Without<Sprite>>, mut commands: Commands) {
    for (entity, wall) in &new {
        commands.entity(entity).insert(Sprite::from_color(Color::srgb(0.5, 0.56, 0.68), wall.0 * 2.0));
    }
}

fn draw_fighters(
    new: Query<(Entity, &Fighter, Has<Controlled>), (Without<Mesh2d>, With<Position>, With<Rotation>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut colors: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    for (entity, fighter, mine) in &new {
        let body = colors.add(color(fighter.slot));
        commands
            .entity(entity)
            .insert((Mesh2d(meshes.add(Circle::new(RADIUS))), MeshMaterial2d(body), Visibility::default()))
            .with_children(|f| {
                f.spawn((
                    Barrel(entity),
                    Sprite::from_color(INK, Vec2::new(RADIUS * 1.2, 8.0)),
                    Transform::from_xyz(RADIUS, 0.0, 1.0),
                ));
            });
        // Not a child, or it would turn along.
        let name = if mine { format!("{} (you)", fighter.name) } else { fighter.name.clone() };
        let mut label =
            commands.spawn((Text2d::new(name), TextFont::from_font_size(15.0), Transform::default(), Above(entity)));
        label.with_child((
            HealthBar { target: entity, width: 40.0, height: 5.0 },
            Sprite::from_color(color(fighter.slot), Vec2::new(40.0, 5.0)),
            Transform::from_xyz(0.0, -14.0, 0.0),
        ));
        let shield = Vec2::new(40., 3.);
        label.with_child((
            ProgressBar::<Shield>::new(entity, shield),
            Sprite::from_color(ICE, shield),
            Transform::from_xyz(0., -19., 0.),
        ));
        if mine {
            let size = Vec2::new(40., 2.);
            label.with_child((
                ProgressBar::<Gun>::new(entity, size),
                Sprite::from_color(Color::WHITE, size),
                Transform::from_xyz(0., -24., 0.),
            ));
        }
    }
}

/// Show the magazine left in a dropped gun. Pads stay hidden until restocked.
fn draw_pickups(
    mut pickups: Query<(Entity, &Pickup, Option<&mut Visibility>), Changed<Pickup>>,
    mut commands: Commands,
) {
    for (entity, pickup, visibility) in &mut pickups {
        let visible = if pickup.ready() { Visibility::Inherited } else { Visibility::Hidden };
        if let Some(mut visibility) = visibility {
            visibility.set_if_neq(visible);
            continue;
        }
        let (label, color) = match pickup.kind {
            PickupKind::Crate => ("SUPPLY".to_owned(), Color::srgb(1., 0.62, 0.34)),
            PickupKind::Rack => ("CARBINE".to_owned(), CYAN),
            PickupKind::Dropped { rounds, .. } => (format!("CARBINE  {rounds}"), CYAN),
            PickupKind::Speed => ("SPEED".to_owned(), Color::srgb(1., 0.79, 0.24)),
        };
        commands
            .entity(entity)
            .insert((
                Transform::from_translation(pickup.at.extend(-4.)),
                visible,
                Sprite::from_color(INK, Vec2::new(52., 32.)),
            ))
            .with_children(|pad| {
                for y in [-16., 16.] {
                    pad.spawn((Sprite::from_color(color, Vec2::new(52., 1.5)), Transform::from_xyz(0., y, 1.)));
                }
                if pickup.kind == PickupKind::Crate {
                    for (x, depth, w, h, tint) in [
                        (0., 1., 25., 18., color),
                        (0., 2., 20., 13., INK),
                        (0., 3., 20., 2., color),
                        (-6., 3., 3., 18., color),
                        (6., 3., 3., 18., color),
                        (0., 4., 4., 5., Color::WHITE),
                    ] {
                        pad.spawn((Sprite::from_color(tint, Vec2::new(w, h)), Transform::from_xyz(x, 0., depth)));
                    }
                } else if pickup.kind == PickupKind::Speed {
                    for x in [-10., 0., 10.] {
                        for sign in [-1., 1.] {
                            pad.spawn((
                                Sprite::from_color(color, Vec2::new(12., 4.)),
                                Transform::from_xyz(x, sign * 3.5, 1.)
                                    .with_rotation(Quat::from_rotation_z(-sign * 0.75)),
                            ));
                        }
                    }
                } else {
                    for (x, y, width, height) in [
                        (-15., 0., 9., 8.),
                        (-4., 2., 16., 6.),
                        (11., 3., 17., 3.),
                        (-6., -4., 3., 7.),
                        (2., -4., 5., 9.),
                        (-1., 7., 6., 2.),
                    ] {
                        pad.spawn((Sprite::from_color(color, Vec2::new(width, height)), Transform::from_xyz(x, y, 1.)));
                    }
                }
                pad.spawn((
                    Text2d::new(label),
                    TextFont::from_font_size(12.),
                    TextColor(color),
                    Transform::from_xyz(0., 27., 1.),
                ));
            });
    }
}

#[derive(Component)]
struct Barrel(Entity);

fn show_weapons(guns: Query<&Gun>, mut barrels: Query<(&Barrel, &mut Sprite, &mut Transform)>) {
    for (barrel, mut sprite, mut transform) in &mut barrels {
        let Ok(gun) = guns.get(barrel.0) else { continue };
        let (length, color) = match gun.weapon() {
            Weapon::Sidearm => (RADIUS * 1.2, INK),
            Weapon::Carbine { .. } => (RADIUS * 1.8, CYAN),
        };
        if sprite.color != color {
            sprite.color = color;
            sprite.custom_size = Some(Vec2::new(length, 8.));
            transform.translation.x = RADIUS * 0.4 + length * 0.5;
        }
    }
}

#[derive(Component)]
struct Ammo;

fn show_ammo(
    mine: Query<(&Gun, &Boosts), With<Controlled>>,
    keys: soapbox::client::KeyNames,
    mut label: Single<(&mut Text, &mut Visibility), With<Ammo>>,
) {
    let mut text = String::new();
    if let Ok((gun, boosts)) = mine.single() {
        if let Some(speed) = boosts.0.first() {
            text = format!("SPEED  {}s    ", speed.ticks_left().div_ceil(64));
        }
        if gun.weapon() != Weapon::Sidearm {
            let action = if gun.reloading() {
                "RELOADING    ".to_owned()
            } else if gun.is_empty() {
                format!("[{}] Reload    ", keys.name(crate::controls::Reload::LABEL))
            } else {
                String::new()
            };
            text.push_str(&format!("{action}CARBINE    {} / {}", gun.charges(), gun.capacity()));
        } else if let Some(Weapon::Carbine { rounds, .. }) = gun.spare() {
            text.push_str(&format!("PISTOL    •    Carbine stored  {rounds}"));
        }
    }
    label.1.set_if_neq(if text.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
    label.0.set_if_neq(Text(text));
}

/// The names of those who are talking turn yellow.
fn show_talking(
    mut labels: Query<(&Above, &mut TextColor)>,
    fighters: Query<&Fighter>,
    talking: Query<&Player, With<Speaking>>,
) {
    for (above, mut color) in &mut labels {
        let talks = fighters.get(above.0).is_ok_and(|fighter| talking.iter().any(|p| fighter.belongs_to(p)));
        color.set_if_neq(TextColor(if talks { Color::srgb(1.0, 0.85, 0.2) } else { Color::WHITE }));
    }
}

/// Floats above a fighter.
#[derive(Component)]
struct Above(Entity);

fn follow_fighters(
    mut labels: Query<(Entity, &Above, &mut Transform)>,
    fighters: Query<&Transform, (With<Fighter>, With<Health>, Without<Above>)>,
    mut commands: Commands,
) {
    for (label, above, mut place) in &mut labels {
        let Ok(fighter) = fighters.get(above.0) else {
            commands.entity(label).despawn();
            continue;
        };
        place.translation = fighter.translation + Vec3::new(0.0, RADIUS + 47.0, 5.0);
    }
}

fn follow_me(mut camera: Single<&mut Camera2dRig>, me: Query<Entity, (With<Fighter>, With<Controlled>)>) {
    let me = me.iter().next();
    if camera.follow != me {
        camera.follow = me;
    }
}

/// Made by the program, so that there are no files to ship.
#[derive(Resource)]
struct Sounds {
    shot: Handle<AudioSample>,
    hit: Handle<AudioSample>,
    down: Handle<AudioSample>,
}

fn make_sounds(mut sounds: ResMut<Assets<AudioSample>>, mut commands: Commands) {
    // A tone that falls while it fades, with some noise in it.
    let mut rng = Rng::new(1);
    let mut fall = |from: f32, to: f32, seconds: f32, noise: f32| {
        let mut phase = 0.0f32;
        let all = (seconds * 44_100.0) as usize;
        let sound = (0..all).map(|i| {
            let part = i as f32 / all as f32;
            phase += from * (to / from).powf(part) / 44_100.0;
            let tone = (phase * std::f32::consts::TAU).sin();
            // It starts from silence, or it would click.
            let loud = (1.0 - part).powi(3) * (i as f32 / 60.0).min(1.0);
            tone.lerp(rng.range_f32(-1.0, 1.0), noise) * loud * 0.6
        });
        sounds.add(samples(sound.collect::<Vec<_>>(), 44_100))
    };
    commands.insert_resource(Sounds {
        shot: fall(900.0, 180.0, 0.12, 0.25),
        hit: fall(320.0, 90.0, 0.16, 0.5),
        down: fall(240.0, 35.0, 0.5, 0.4),
    });
}

/// How far away something can be and still be heard and felt.
const NEAR: f32 = 1100.0;

fn draw_shot(shot: On<Cue<Shot>>, sounds: Res<Sounds>, mut feel: Feel) {
    let Shot { from, towards } = shot.what;
    let fire = Burst::new(Color::srgb(1.0, 0.85, 0.5), 5, 260.0, 7.0).towards(towards.extend(0.0), 0.5).lasting(0.15);
    let near = feel.nearness(from.extend(0.0), NEAR);
    feel.burst(from.extend(2.0), fire).sound(sounds.shot.clone(), 0.35 * near);
    if shot.mine {
        feel.shake(0.18).rumble(0.0, 0.35, 0.07);
    }
}

/// A shot is in the air. The library moves it, and takes it away at the end.
fn draw_flight(
    new: On<Add<FlyingProjectile>>,
    mut shots: Query<(&FlyingProjectile, &mut Transform)>,
    fighters: Query<&Fighter>,
    mut commands: Commands,
) {
    let Ok((shot, mut place)) = shots.get_mut(new.entity) else { return };
    let slot = fighters.get(shot.shooter).map_or(0, |f| f.slot);
    // Below the fighters, so it comes out from under the gun.
    place.translation.z = -1.0;
    commands.entity(new.entity).insert(Sprite::from_color(color(slot).lighter(0.2), Vec2::new(26.0, 5.0)));
}

/// Sparks fly off whatever it hit.
fn draw_end(end: On<ProjectileEnd>, mut feel: Feel) {
    let Some(normal) = end.normal else { return };
    let sparks = Burst::new(Color::srgb(1.0, 0.9, 0.7), 6, 220.0, 4.0).towards(normal.extend(0.0), 1.0).lasting(0.3);
    feel.burst(end.at.extend(2.0), sparks);
}

fn draw_struck(struck: On<Cue<Struck>>, fighters: Query<&Fighter>, sounds: Res<Sounds>, mut feel: Feel) {
    let Struck { at, down, absorbed } = struck.what;
    let slot = struck.by.and_then(|by| fighters.get(by).ok()).map_or(0, |f| f.slot);
    let near = feel.nearness(at.extend(0.0), NEAR);
    let at = at.extend(3.0);
    if down {
        feel.burst(at, Burst::new(color(slot), 40, 420.0, 12.0).lasting(0.7))
            .shake(0.4 * near)
            .sound(sounds.down.clone(), 0.8 * near);
    } else {
        feel.burst(at, Burst::new(if absorbed { ICE } else { color(slot) }, 12, 240.0, 7.0))
            .sound(sounds.hit.clone(), 0.6 * near);
    }
    if struck.mine {
        let much = if down { 1.0 } else { 0.5 };
        feel.shake(0.7 * much)
            .rumble(much, 0.5 * much, 0.2 + 0.2 * much)
            .flash(if absorbed { ICE.with_alpha(0.12) } else { Color::srgba(0.9, 0.1, 0.1, 0.3 * much) }, 0.3);
    }
}

/// The last few things that happened, and for how much longer to show them.
#[derive(Resource, Default)]
struct Feed(Vec<(String, f32)>);

#[derive(Component)]
struct Score;
#[derive(Component)]
struct News;

fn draw_score(ui: Res<Ui>, mut feed: ResMut<Feed>, mut commands: Commands) {
    feed.0.clear();
    let bottom = Node {
        position_type: PositionType::Absolute,
        right: px(20),
        bottom: px(14),
        padding: UiRect::axes(px(12), px(5)),
        ..default()
    };
    commands.spawn_playing((Ammo, Text::default(), ui.bold(19.), TextColor(CYAN), BackgroundColor(INK), bottom));
    let at =
        |left: Val, right: Val| Node { position_type: PositionType::Absolute, top: px(16), left, right, ..default() };
    let color = TextColor(ui.theme.text);
    commands.spawn_playing((Score, Text::new(""), ui.bold(20.0), color, at(px(20), auto())));
    let right = TextLayout::justify(Justify::Right);
    commands.spawn_playing((News, Text::new(""), ui.bold(17.0), color, right, at(auto(), px(20))));
}

fn crates_opened(event: On<Cue<Supplies>>, mut feed: ResMut<Feed>) {
    if !event.mine {
        return;
    }
    let Supplies { cells, seconds, rounds } = event.what;
    let mut text = if rounds > 0 { format!("Carbine • {rounds} rounds") } else { format!("Speed • {seconds}s") };
    if cells > 0 {
        text.push_str("   +1 shield");
    }
    feed.0.push((text, 2.5));
}

fn read_news(mut downs: MessageReader<FromServer<Down>>, mut feed: ResMut<Feed>, time: Res<Time>) {
    for down in downs.read() {
        feed.0.push((format!("{} got {}", down.0.by, down.0.who), 4.0));
    }
    for (_, left) in &mut feed.0 {
        *left -= time.delta_secs();
    }
    feed.0.retain(|(_, left)| *left > 0.0);
}

#[derive(Component)]
struct AreaMarker;
fn draw_objectives(
    rounds: Query<&Round>,
    markers: Query<Entity, With<AreaMarker>>,
    mut commands: Commands,
    mut shown: Local<Vec<(Vec2, f32, Color)>>,
) {
    use crate::rules::{BLAST, Mode, POINT};
    let mut zones = Vec::new();
    if let Ok(round) = rounds.single() {
        if round.mode == Mode::Domination {
            let tint = if round.point.contested {
                Color::srgb(1., 0.4, 0.2)
            } else {
                round.point.owner.map(color).unwrap_or(ICE)
            };
            zones.push((Vec2::ZERO, POINT, tint.with_alpha(0.35)));
        }
        for &at in &round.strikes {
            zones.push((at, BLAST, Color::srgba(1., 0.17, 0.1, 0.55)));
        }
    }
    if zones == *shown && markers.iter().count() == zones.len() {
        return;
    }
    for id in &markers {
        commands.entity(id).despawn();
    }
    for &(at, half, tint) in &zones {
        commands.spawn((
            AreaMarker,
            DespawnOnExit(Screen::Playing),
            Sprite::from_color(tint, Vec2::splat(half * 2.)),
            Transform::from_translation(at.extend(-6.)),
        ));
    }
    *shown = zones;
}

fn write_score(
    fighters: Query<(&Fighter, &Points)>,
    rounds: Query<&Round>,
    feed: Res<Feed>,
    mut score: Single<&mut Text, With<Score>>,
    mut news: Single<&mut Text, (With<News>, Without<Score>)>,
) {
    let mut text: String =
        scoreboard(fighters).into_iter().take(8).map(|(f, p)| format!("{p}  {}\n", f.name)).collect();
    if let Ok(round) = rounds.single() {
        use crate::rules::Mode;
        match round.mode {
            Mode::Domination => {
                text = format!(
                    "Hold center • {}\n{text}",
                    if round.point.contested {
                        "Contested".into()
                    } else if let Some(side) = round.point.challenger {
                        format!("P{}  {}%", side + 1, round.point.progress * 100 / 96)
                    } else {
                        round.point.owner.map_or("Neutral".into(), |s| format!("P{} controls", s + 1))
                    }
                )
            }
            Mode::Survival => {
                let wave = round.waves.issued;
                let next = if round.warning > 0 {
                    format!("Impact in {:.1}s", round.warning as f32 / 64.)
                } else {
                    "Regroup".into()
                };
                text = format!("Dodge red zones • Wave {wave}/6\n{next}");
            }
            _ => {}
        }
    }
    if let Some(winner) = rounds.iter().find_map(|r| r.winner.as_ref()) {
        text = format!("{winner} wins!\n\n{text}");
    }
    score.set_if_neq(Text(text));
    news.set_if_neq(Text(feed.0.iter().map(|(line, _)| format!("{line}\n")).collect()));
}
