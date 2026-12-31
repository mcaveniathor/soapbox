//! The player's keys and buttons. They belong to actions, which fill in the
//! input that the rules get.

use bevy_enhanced_input::prelude::{Action, Actions, Bindings, InputAction, preset};
use salvage::{Fly, Order};
use soapbox::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_controls::<InMatch>()
        .add_systems(Startup, choose_keys)
        .add_input_systems(steer)
        .add_systems(Update, orders.run_if(in_state(Screen::Playing)));
}

/// What the player can do in a match. Off while a menu is open.
#[derive(Component, Default, Clone)]
struct InMatch;

#[derive(InputAction)]
#[action_output(Vec2)]
struct Go;

buttons! {
    match_buttons {
        Use("Use") => [KeyCode::KeyE, GamepadButton::South],
        DropGear("Drop") => [KeyCode::KeyQ, GamepadButton::East],
        Pass("Pass") => [KeyCode::KeyF, GamepadButton::West],
    }
}

/// The defaults for movement and the buttons. Players can change them in Settings.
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
            --
            {match_buttons()}
        ]
    });
}

/// The player's input, sent to whoever runs the match.
fn steer(mut mine: Query<&mut ActionState<Fly>, With<InputMarker<Fly>>>, go: Single<&Action<Go>>) {
    for mut input in &mut mine {
        input.0 = Fly(***go);
    }
}

fn orders(
    use_it: Single<&Action<Use>>,
    drop_it: Single<&Action<DropGear>>,
    pass: Single<&Action<Pass>>,
    mut last: Local<[bool; 3]>,
    mut commands: Commands,
) {
    let down = [***use_it, ***drop_it, ***pass];
    for (i, order) in [Order::Use, Order::Drop, Order::Pass].into_iter().enumerate() {
        if down[i] && !last[i] {
            commands.send_to_server(order);
        }
    }
    *last = down;
}
