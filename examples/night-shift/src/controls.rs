//! The player's keys and buttons. They belong to actions, which fill in the
//! input that the rules get.

use bevy_enhanced_input::prelude::{Action, Actions, Bindings, InputAction, preset};
use night_shift::{Order, Walk};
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
        CycleRole("Change role") => [KeyCode::KeyC, GamepadButton::DPadLeft],
        CycleAccessory("Change gear") => [KeyCode::KeyV, GamepadButton::DPadRight],
        Support("Support") => [KeyCode::KeyG, GamepadButton::DPadUp],
        Use("Use") => [KeyCode::KeyE, GamepadButton::South],
        Sneak("Sneak") => [KeyCode::ShiftLeft, GamepadButton::LeftTrigger],
        Whistle("Whistle") => [KeyCode::KeyF, GamepadButton::West],
        Fire("Fire") => [KeyCode::Space, GamepadButton::RightTrigger],
        Reload("Reload") => [KeyCode::KeyR, GamepadButton::North],
        DropGear("Drop") => [KeyCode::KeyQ, GamepadButton::East],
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
fn steer(
    mut mine: Query<&mut ActionState<Walk>, With<InputMarker<Walk>>>,
    go: Single<&Action<Go>>,
    sneak: Single<&Action<Sneak>>,
) {
    for mut input in &mut mine {
        input.0 = Walk(if ***sneak { (***go).clamp_length_max(1.) * 0.5 } else { ***go });
    }
}

fn orders(
    use_it: Single<&Action<Use>>,
    drop_it: Single<&Action<DropGear>>,
    whistle: Single<&Action<Whistle>>,
    fire: Single<&Action<Fire>>,
    reload: Single<&Action<Reload>>,
    role: Single<&Action<CycleRole>>,
    gear: Single<&Action<CycleAccessory>>,
    support: Single<&Action<Support>>,
    mut last: Local<[bool; 8]>,
    mut commands: Commands,
) {
    let down = [***use_it, ***drop_it, ***whistle, ***fire, ***reload, ***role, ***gear, ***support];
    for (i, order) in [
        Order::Use,
        Order::Drop,
        Order::Whistle,
        Order::Fire,
        Order::Reload,
        Order::NextRole,
        Order::NextAccessory,
        Order::Support,
    ]
    .into_iter()
    .enumerate()
    {
        if down[i] && !last[i] {
            commands.send_to_server(order);
        }
    }
    *last = down;
}
