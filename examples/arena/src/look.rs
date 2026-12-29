//! Everything there is to see: fighters, walls, shots and the score.

use soapbox::prelude::*;

use crate::rules::{ARENA, Down, Fighter, Gun, Health, Points, RADIUS, Round, Steer, Wall};

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(Color::srgb(0.16, 0.18, 0.24)))
        .init_resource::<Feed>()
        .add_systems(Startup, setup)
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
                draw_shots,
                fade,
                (read_news, write_score).chain().run_if(in_state(Screen::Playing)),
            ),
        );
}

/// Lets a person play.
pub fn controls(app: &mut App) {
    app.add_systems(FixedPreUpdate, (steer.run_if(menu_closed), let_go.run_if(not(menu_closed))).in_set(WriteInput))
        .add_systems(Update, push_to_talk);
}

/// Hold V, or the left bumper.
fn push_to_talk(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, mut voice: ResMut<Voice>) {
    voice.mic_wanted = keys.pressed(KeyCode::KeyV) || pads.iter().any(|p| p.pressed(GamepadButton::LeftTrigger));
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

/// Keyboard and mouse, or both sticks of a gamepad.
fn steer(
    mut mine: Query<(&Transform, &mut ActionState<Steer>), With<InputMarker<Steer>>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform)>,
) {
    let key = |k: [KeyCode; 2]| f32::from(u8::from(keys.any_pressed(k)));
    let mut go = Vec2::new(
        key([KeyCode::KeyD, KeyCode::ArrowRight]) - key([KeyCode::KeyA, KeyCode::ArrowLeft]),
        key([KeyCode::KeyW, KeyCode::ArrowUp]) - key([KeyCode::KeyS, KeyCode::ArrowDown]),
    );
    let mut fire = mouse.pressed(MouseButton::Left) || keys.pressed(KeyCode::Space);
    let mut stick = Vec2::ZERO;
    for pad in &pads {
        go += pad.left_stick();
        stick += pad.right_stick();
        fire |= pad.pressed(GamepadButton::RightTrigger2) || pad.pressed(GamepadButton::South);
    }
    let pointer = window.cursor_position().and_then(|p| camera.0.viewport_to_world_2d(camera.1, p).ok());
    for (place, mut input) in &mut mine {
        let aim = if stick.length() > 0.3 {
            stick.to_angle()
        } else if let Some(at) = pointer.filter(|_| pads.is_empty()) {
            (at - place.translation.xy()).to_angle()
        } else {
            input.0.aim
        };
        input.0 = Steer { go, aim, fire };
    }
}

fn let_go(mut mine: Query<&mut ActionState<Steer>, With<InputMarker<Steer>>>) {
    for mut input in &mut mine {
        input.0 = Steer { aim: input.0.aim, ..default() };
    }
}

/// Disappears in this many seconds.
#[derive(Component)]
struct Fades(f32);

fn draw_shots(
    guns: Query<(Entity, &Gun, &Transform, &Fighter), Changed<Gun>>,
    mut seen: Local<std::collections::HashMap<Entity, u32>>,
    mut commands: Commands,
) {
    for (entity, gun, place, fighter) in &guns {
        let last = seen.insert(entity, gun.shots);
        // What was fired before this copy knew them isn't news.
        if last.is_none_or(|last| last >= gun.shots) {
            continue;
        }
        let from = place.translation.xy() + (place.rotation * Vec3::X).xy() * RADIUS * 1.6;
        let line = gun.hit - from;
        commands.spawn((
            Sprite::from_color(color(fighter.slot).lighter(0.2), Vec2::new(line.length(), 3.0)),
            Transform::from_translation((from + line / 2.0).extend(-1.0))
                .with_rotation(Quat::from_rotation_z(line.to_angle())),
            Fades(0.15),
        ));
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
