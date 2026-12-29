//! The player's keys and buttons. They belong to actions, which fill in the
//! input that the rules get.

use bevy_enhanced_input::prelude::{Action, Actions, Bindings, InputAction, preset};
use soapbox::prelude::*;
use {{crate_name}}::rules::Steer;

pub fn plugin(app: &mut App) {
    app.add_controls::<InMatch>()
        .add_systems(Startup, choose_keys)
        .add_systems(FixedPreUpdate, steer.in_set(WriteInput));
}

/// What the player can do in a match. Off while a menu is open.
#[derive(Component, Default, Clone)]
struct InMatch;

#[derive(InputAction)]
#[action_output(Vec2)]
struct Go;

/// What the keys are until the player changes them. Each `Control` is on the
/// page for that in the settings. For a button, such as one to jump, add an
/// action like this one with `bool`, and in its `Bindings`
/// `Binding(KeyCode::Space) Control("Jump")`.
fn choose_keys(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        InMatch
        Actions<InMatch> [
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
        ]
    });
}

/// The player's input, sent to whoever runs the match.
fn steer(mut mine: Query<&mut ActionState<Steer>, With<InputMarker<Steer>>>, go: Single<&Action<Go>>) {
    for mut input in &mut mine {
        input.0 = Steer(***go);
    }
}
