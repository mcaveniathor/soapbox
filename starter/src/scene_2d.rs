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
fn setup(mut commands: Commands) {
    commands.insert_resource(ClearColor(Color::srgb(0.35, 0.45, 0.35)));
    // Always shows at least 16 by 9 metres, whatever the window's shape.
    commands.spawn((MainCamera, Camera2dRig::new(16.0, 9.0)));
}

/// Give new pieces something to look at. Others' get their place a moment
/// after they appear.
fn draw(new: Query<(Entity, &Piece), (With<Place>, Without<Sprite>)>, mut commands: Commands) {
    for (entity, piece) in &new {
        commands.entity(entity).insert(Sprite::from_color(color(piece.slot), Vec2::ONE));
    }
}

/// Show them where the rules say they are.
fn follow(mut pieces: Query<(&Place, &mut Transform)>, settings: Res<GameplaySettings>, time: Res<Time>) {
    for (place, mut shown) in &mut pieces {
        shown.translation = place.0.extend(0.0);
        shown.rotate_z(settings.turn() * time.delta_secs());
    }
}
{% else -%}
use soapbox::prelude::*;

use crate::GameplaySettings;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(Update, play.run_if(in_state(Screen::Playing)));
}

/// Delete this along with the square.
#[derive(Component)]
struct Placeholder;

/// Shown behind the menu as well, because the menu needs a camera to draw on.
fn setup(mut commands: Commands) {
    commands.insert_resource(ClearColor(Color::srgb(0.35, 0.45, 0.35)));
    let square = commands.spawn((Placeholder, Sprite::from_color(Color::srgb(0.9, 0.6, 0.3), Vec2::splat(80.0)))).id();
    // Always shows at least 800 by 450 units, whatever the window's shape.
    commands.spawn((MainCamera, Camera2dRig { follow: Some(square), ..Camera2dRig::new(800.0, 450.0) }));
}

/// Pausing stops `Time`, so the square stops too. Systems that read the
/// player's input also need `.run_if(menu_closed)`.
fn play(time: Res<Time>, settings: Res<GameplaySettings>, mut square: Single<&mut Transform, With<Placeholder>>) {
    square.rotate_z(settings.turn() * time.delta_secs());
}
{% endif -%}
