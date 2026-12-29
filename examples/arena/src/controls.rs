//! Lets a person play. The keys belong to actions, which players can change,
//! and the actions fill in `Steer`, which is all that the rules know about.

use bevy_enhanced_input::prelude::{Action, Actions, Binding, Bindings, Down, InputAction, InputContextAppExt, preset};
use soapbox::client::{Menu, Prompt, hint};
use soapbox::prelude::*;

use crate::rules::Steer;

pub fn plugin(app: &mut App) {
    app.add_controls::<Fighting>()
        // Unlike the rest, talking also works in the lobby and in menus.
        .add_input_context::<Talking>()
        .add_systems(Startup, choose_keys)
        .add_systems(OnEnter(Screen::Playing), draw_hints)
        .add_systems(FixedPreUpdate, steer.in_set(WriteInput))
        .add_systems(Update, push_to_talk);
}

#[derive(Component, Default, Clone)]
struct Fighting;
#[derive(Component, Default, Clone)]
struct Talking;

#[derive(InputAction)]
#[action_output(Vec2)]
struct Go;
/// Only with a stick. The mouse points at a place instead.
#[derive(InputAction)]
#[action_output(Vec2)]
struct Aim;
#[derive(InputAction)]
#[action_output(bool)]
struct Shoot;
#[derive(InputAction)]
#[action_output(bool)]
struct Talk;

/// What the keys are until the player changes them. What has no `Control`
/// can't be changed.
fn choose_keys(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        Fighting
        Actions<Fighting> [
            Action::<Go>::new()
            Bindings [
                {preset::cardinal::new(
                    (KeyCode::KeyW, Control("Move up")),
                    (KeyCode::KeyD, Control("Move right")),
                    (KeyCode::KeyS, Control("Move down")),
                    (KeyCode::KeyA, Control("Move left")),
                )}
                --
                {preset::cardinal::new(
                    (KeyCode::ArrowUp, Control("Move up")),
                    (KeyCode::ArrowRight, Control("Move right")),
                    (KeyCode::ArrowDown, Control("Move down")),
                    (KeyCode::ArrowLeft, Control("Move left")),
                )}
                --
                {preset::axial::left_stick()}
            ]
            --
            Action::<Aim>::new()
            Bindings [
                {preset::axial::right_stick()}
            ]
            --
            Action::<Shoot>::new()
            Bindings [
                Binding(MouseButton::Left) Control("Shoot")
                --
                Binding(KeyCode::Space) Control("Shoot")
                --
                // Not at the slightest touch.
                Binding(GamepadButton::RightTrigger2) Control("Shoot") ~Down::new(0.5)
                --
                Binding(GamepadButton::South) Control("Shoot")
            ]
        ]
    });
    commands.spawn_scene(bsn! {
        Talking
        Actions<Talking> [
            Action::<Talk>::new()
            Bindings [
                Binding(KeyCode::KeyV) Control("Talk")
                --
                Binding(GamepadButton::LeftTrigger) Control("Talk")
            ]
        ]
    });
}

fn push_to_talk(talk: Single<&Action<Talk>>, mut voice: ResMut<Voice>) {
    voice.mic_wanted = ***talk;
}

/// While a menu is open, the actions are all at rest.
fn steer(
    mut mine: Query<(&Transform, &mut ActionState<Steer>), With<InputMarker<Steer>>>,
    go: Single<&Action<Go>>,
    stick: Single<&Action<Aim>>,
    shoot: Single<&Action<Shoot>>,
    menu: Res<Menu>,
    pads: Query<(), With<Gamepad>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform)>,
) {
    let mouse = !menu.is_open() && pads.is_empty();
    let pointer = window.cursor_position().filter(|_| mouse);
    let pointer = pointer.and_then(|p| camera.0.viewport_to_world_2d(camera.1, p).ok());
    for (place, mut input) in &mut mine {
        let aim = if stick.length() > 0.3 {
            stick.to_angle()
        } else if let Some(at) = pointer {
            (at - place.translation.xy()).to_angle()
        } else {
            input.0.aim
        };
        input.0 = Steer { go: ***go, aim, fire: ***shoot };
    }
}

/// Whichever keys the player has for these right now.
fn draw_hints(ui: Res<Ui>, mut commands: Commands) {
    let place = Node { position_type: PositionType::Absolute, bottom: px(16), left: px(20), ..default() };
    commands.spawn((place, DespawnOnExit(Screen::Playing))).with_children(|hints| {
        hint(hints, &ui, &[Prompt::control("Shoot")], "Shoot");
        hint(hints, &ui, &[Prompt::control("Talk")], "Talk");
    });
}
