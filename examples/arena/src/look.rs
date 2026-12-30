//! Everything there is to see: fighters, walls, shots and the score.

use soapbox::audio::Samples;
use soapbox::prelude::*;

use crate::rules::{ARENA, Down, Fighter, Health, Points, RADIUS, Round, Shot, Struck, Wall};

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(Color::srgb(0.16, 0.18, 0.24)))
        .init_resource::<Feed>()
        .add_systems(Startup, (setup, make_sounds))
        .add_observer(draw_shot)
        .add_observer(draw_struck)
        .add_systems(OnEnter(Screen::Playing), draw_score)
        // Once this frame's places are known.
        .add_systems(PostUpdate, show_health.after(PhysicsSystems::Writeback).before(TransformSystems::Propagate))
        .add_systems(
            Update,
            (
                draw_walls,
                draw_fighters,
                follow_me,
                show_talking,
                fade,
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
}

fn draw_walls(new: Query<(Entity, &Wall), Without<Sprite>>, mut commands: Commands) {
    for (entity, wall) in &new {
        commands.entity(entity).insert(Sprite::from_color(Color::srgb(0.5, 0.56, 0.68), wall.0 * 2.0));
    }
}

#[derive(Component)]
struct Bar;

fn draw_fighters(
    new: Query<(Entity, &Fighter, Has<Controlled>), (Without<Mesh2d>, With<Position>, With<Rotation>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut colors: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    for (entity, fighter, mine) in &new {
        let body = colors.add(color(fighter.slot));
        let dark = colors.add(Color::srgb(0.1, 0.1, 0.13));
        commands
            .entity(entity)
            .insert((Mesh2d(meshes.add(Circle::new(RADIUS))), MeshMaterial2d(body), Visibility::default()))
            .with_children(|f| {
                let gun = meshes.add(Rectangle::new(RADIUS * 1.2, 8.0));
                f.spawn((Mesh2d(gun), MeshMaterial2d(dark), Transform::from_xyz(RADIUS, 0.0, 1.0)));
            });
        // Not a child, or it would turn along.
        let name = if mine { format!("{} (you)", fighter.name) } else { fighter.name.clone() };
        commands
            .spawn((Text2d::new(name), TextFont::from_font_size(15.0), Transform::default(), Above(entity)))
            .with_child((
                Bar,
                Sprite::from_color(color(fighter.slot), Vec2::new(40.0, 5.0)),
                Transform::from_xyz(0.0, -14.0, 0.0),
            ));
    }
}

/// The names of those who are talking turn yellow.
fn show_talking(
    mut labels: Query<(&Above, &mut TextColor)>,
    fighters: Query<&Fighter>,
    talking: Query<&Player, With<Speaking>>,
) {
    for (above, mut color) in &mut labels {
        let slot = fighters.get(above.0).ok().map(|f| f.slot);
        let talks = talking.iter().any(|p| Some(p.slot) == slot);
        color.set_if_neq(TextColor(if talks { Color::srgb(1.0, 0.85, 0.2) } else { Color::WHITE }));
    }
}

/// Floats above a fighter.
#[derive(Component)]
struct Above(Entity);

fn show_health(
    mut labels: Query<(Entity, &Above, &mut Transform, &Children)>,
    mut bars: Query<&mut Sprite, With<Bar>>,
    fighters: Query<(&Transform, &Health), (With<Fighter>, Without<Above>)>,
    mut commands: Commands,
) {
    for (label, above, mut place, children) in &mut labels {
        let Ok((fighter, health)) = fighters.get(above.0) else {
            commands.entity(label).despawn();
            continue;
        };
        place.translation = fighter.translation + Vec3::new(0.0, RADIUS + 24.0, 5.0);
        for child in children {
            if let Ok(mut bar) = bars.get_mut(*child) {
                bar.custom_size = Some(Vec2::new(10.0 * f32::from(health.0), 5.0));
            }
        }
    }
}

fn follow_me(mut camera: Single<&mut Camera2dRig>, me: Query<Entity, (With<Fighter>, With<Controlled>)>) {
    let me = me.iter().next();
    if camera.follow != me {
        camera.follow = me;
    }
}

/// Disappears in this many seconds.
#[derive(Component)]
struct Fades(f32);

/// Made by the program, so that there are no files to ship.
#[derive(Resource)]
struct Sounds {
    shot: Handle<Samples>,
    hit: Handle<Samples>,
    down: Handle<Samples>,
}

fn make_sounds(mut samples: ResMut<Assets<Samples>>, mut commands: Commands) {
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
        samples.add(Samples::new(sound.collect::<Vec<_>>(), 44_100))
    };
    commands.insert_resource(Sounds {
        shot: fall(900.0, 180.0, 0.12, 0.25),
        hit: fall(320.0, 90.0, 0.16, 0.5),
        down: fall(240.0, 35.0, 0.5, 0.4),
    });
}

/// How far away something can be and still be heard and felt.
const NEAR: f32 = 1100.0;

fn draw_shot(
    shot: On<Cue<Shot>>,
    fighters: Query<&Fighter>,
    sounds: Res<Sounds>,
    mut feel: Feel,
    mut commands: Commands,
) {
    let Shot { from, to } = shot.what;
    let slot = shot.by.and_then(|by| fighters.get(by).ok()).map_or(0, |f| f.slot);
    let line = to - from;
    commands.spawn((
        Sprite::from_color(color(slot).lighter(0.2), Vec2::new(line.length(), 3.0)),
        Transform::from_translation((from + line / 2.0).extend(-1.0))
            .with_rotation(Quat::from_rotation_z(line.to_angle())),
        Fades(0.15),
    ));
    let fire = Burst::new(Color::srgb(1.0, 0.85, 0.5), 5, 260.0, 7.0).towards(line.extend(0.0), 0.5).lasting(0.15);
    let sparks = Burst::new(Color::srgb(1.0, 0.9, 0.7), 6, 220.0, 4.0).towards(-line.extend(0.0), 1.0).lasting(0.3);
    let near = feel.nearness(from.extend(0.0), NEAR);
    feel.burst(from.extend(2.0), fire).burst(to.extend(2.0), sparks).sound(sounds.shot.clone(), 0.35 * near);
    if shot.mine {
        feel.shake(0.18).rumble(0.0, 0.35, 0.07);
    }
}

fn draw_struck(struck: On<Cue<Struck>>, fighters: Query<&Fighter>, sounds: Res<Sounds>, mut feel: Feel) {
    let Struck { at, down } = struck.what;
    let slot = struck.by.and_then(|by| fighters.get(by).ok()).map_or(0, |f| f.slot);
    let near = feel.nearness(at.extend(0.0), NEAR);
    let at = at.extend(3.0);
    if down {
        feel.burst(at, Burst::new(color(slot), 40, 420.0, 12.0).lasting(0.7))
            .shake(0.4 * near)
            .sound(sounds.down.clone(), 0.8 * near);
    } else {
        feel.burst(at, Burst::new(color(slot), 12, 240.0, 7.0)).sound(sounds.hit.clone(), 0.6 * near);
    }
    if struck.mine {
        let much = if down { 1.0 } else { 0.5 };
        feel.shake(0.7 * much)
            .rumble(much, 0.5 * much, 0.2 + 0.2 * much)
            .flash(Color::srgba(0.9, 0.1, 0.1, 0.3 * much), 0.3);
    }
}

fn fade(time: Res<Time>, mut fading: Query<(Entity, &mut Fades, &mut Sprite)>, mut commands: Commands) {
    for (entity, mut fades, mut sprite) in &mut fading {
        fades.0 -= time.delta_secs();
        sprite.color.set_alpha((fades.0 / 0.15).clamp(0.0, 1.0));
        if fades.0 <= 0.0 {
            commands.entity(entity).despawn();
        }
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
    let at =
        |left: Val, right: Val| Node { position_type: PositionType::Absolute, top: px(16), left, right, ..default() };
    let color = TextColor(ui.theme.text);
    commands.spawn((Score, Text::new(""), ui.bold(20.0), color, at(px(20), auto()), DespawnOnExit(Screen::Playing)));
    let right = TextLayout::justify(Justify::Right);
    commands.spawn((
        News,
        Text::new(""),
        ui.bold(17.0),
        color,
        right,
        at(auto(), px(20)),
        DespawnOnExit(Screen::Playing),
    ));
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

fn write_score(
    fighters: Query<(&Fighter, &Points)>,
    rounds: Query<&Round>,
    feed: Res<Feed>,
    mut score: Single<&mut Text, With<Score>>,
    mut news: Single<&mut Text, (With<News>, Without<Score>)>,
) {
    let mut all: Vec<_> = fighters.iter().collect();
    all.sort_by_key(|(f, p)| (std::cmp::Reverse(p.0), f.slot));
    let mut text: String = all.iter().take(8).map(|(f, p)| format!("{}  {}\n", p.0, f.name)).collect();
    if let Some(winner) = rounds.iter().find_map(|r| r.winner.as_ref()) {
        text = format!("{winner} wins!\n\n{text}");
    }
    score.set_if_neq(Text(text));
    news.set_if_neq(Text(feed.0.iter().map(|(line, _)| format!("{line}\n")).collect()));
}
