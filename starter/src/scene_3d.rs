{% if online -%}
use soapbox::prelude::*;

use crate::GameplaySettings;
use {{crate_name}}::rules::{Piece, Place, Steer};

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup)
        .add_systems(FixedPreUpdate, steer.run_if(menu_closed).in_set(WriteInput))
        .add_systems(Update, (draw, follow).chain());
}

/// The player's input, sent to whoever runs the match.
fn steer(
    mut mine: Query<&mut ActionState<Steer>, With<InputMarker<Steer>>>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
) {
    let key = |k: [KeyCode; 2]| f32::from(u8::from(keys.any_pressed(k)));
    let mut go = Vec2::new(
        key([KeyCode::KeyD, KeyCode::ArrowRight]) - key([KeyCode::KeyA, KeyCode::ArrowLeft]),
        key([KeyCode::KeyW, KeyCode::ArrowUp]) - key([KeyCode::KeyS, KeyCode::ArrowDown]),
    );
    go += pads.iter().map(|pad| pad.left_stick()).sum::<Vec2>();
    for mut input in &mut mine {
        input.0 = Steer(go);
    }
}

fn color(slot: usize) -> Color {
    Color::hsl((slot as f32 * 137.5) % 360.0, 0.7, 0.6)
}

/// Shown behind the menu as well, because the menu needs a camera to draw on.
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut look: ResMut<SceneLook>,
) {
    let sky = Color::srgb(0.62, 0.74, 0.86);
    commands.insert_resource(ClearColor(sky));
    look.fog = Some(DistanceFog {
        color: sky,
        falloff: FogFalloff::Linear { start: 20.0, end: 60.0 },
        ..default()
    });
    // `MainCamera` and `KeyLight` are what the graphics settings apply to.
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        Transform::from_xyz(0.0, 7.0, 10.0).looking_at(Vec3::Y * 0.6, Vec3::Y),
        FocusDistance(12.0),
    ));
    commands.spawn((
        KeyLight,
        DirectionalLight::default(),
        Transform::from_xyz(3.0, 6.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(200.0, 200.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.35, 0.45, 0.35))),
    ));
}

/// Give new pieces something to look at. Others' get their place a moment
/// after they appear.
fn draw(
    new: Query<(Entity, &Piece), (With<Place>, Without<Mesh3d>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    for (entity, piece) in &new {
        let looks = (Mesh3d(meshes.add(Cuboid::from_length(1.0))), MeshMaterial3d(materials.add(color(piece.slot))));
        commands.entity(entity).insert(looks);
    }
}

/// Show them where the rules say they are.
fn follow(mut pieces: Query<(&Place, &mut Transform)>, settings: Res<GameplaySettings>, time: Res<Time>) {
    for (place, mut shown) in &mut pieces {
        shown.translation = Vec3::new(place.0.x, 0.5, -place.0.y);
        shown.rotate_y(settings.turn() * time.delta_secs());
    }
}
{% else -%}
use soapbox::prelude::*;

use crate::GameplaySettings;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(Update, play.run_if(in_state(Screen::Playing)));
}

/// Delete this along with the cube.
#[derive(Component)]
struct Placeholder;

/// Shown behind the menu as well, because the menu needs a camera to draw on.
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut look: ResMut<SceneLook>,
) {
    let sky = Color::srgb(0.62, 0.74, 0.86);
    commands.insert_resource(ClearColor(sky));
    look.fog = Some(DistanceFog {
        color: sky,
        falloff: FogFalloff::Linear { start: 20.0, end: 60.0 },
        ..default()
    });
    // `MainCamera` and `KeyLight` are what the graphics settings apply to.
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        Transform::from_xyz(0.0, 2.5, 6.0).looking_at(Vec3::Y * 0.6, Vec3::Y),
        FocusDistance(6.3),
    ));
    commands.spawn((
        KeyLight,
        DirectionalLight::default(),
        Transform::from_xyz(3.0, 6.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(200.0, 200.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.35, 0.45, 0.35))),
    ));
    commands.spawn((
        Placeholder,
        Mesh3d(meshes.add(Cuboid::from_length(1.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.9, 0.6, 0.3))),
        Transform::from_xyz(0.0, 0.5, 0.0),
    ));
}

/// Pausing stops `Time`, so the cube stops too. Systems that read the
/// player's input also need `.run_if(menu_closed)`.
fn play(time: Res<Time>, settings: Res<GameplaySettings>, mut cube: Single<&mut Transform, With<Placeholder>>) {
    cube.rotate_y(settings.turn() * time.delta_secs());
}
{% endif -%}
