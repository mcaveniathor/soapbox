//! Testing without hands: scripted presses and screenshots, controlled by
//! environment variables. Only with the `dev-tools` feature.
//!
//! - `SOAPBOX_PRESS=2:Enter,3:pad:South,4:click:640:360` does each thing at
//!   that many seconds after the start. Keys are named as in [`KeyCode`],
//!   with `A` and `1` as short forms of `KeyA` and `Digit1`. `pad:` and a
//!   [`GamepadButton`] name presses a simulated gamepad, which is connected
//!   from the start if any press uses it. `type:hello` types that text. `click:x:y` clicks at that place in
//!   the window, in logical pixels.
//! - `SOAPBOX_PAD=054C` gives the simulated gamepad that USB vendor ID (here
//!   Sony's), and `SOAPBOX_PAD=28DE:1205` a product ID, too.
//! - `SOAPBOX_SHOTS=folder:2.5,4` saves `folder/shot_01.png` and so on at
//!   those seconds.
//! - `SOAPBOX_EXIT=6` quits at that many seconds.

use bevy::input::ButtonState;
use bevy::input::gamepad::{GamepadConnection, GamepadConnectionEvent, RawGamepadButtonChangedEvent, RawGamepadEvent};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::*;
use bevy::reflect::enums::DynamicEnum;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::{CursorMoved, PrimaryWindow, WindowEvent};

pub(crate) struct DevToolsPlugin;

impl Plugin for DevToolsPlugin {
    fn build(&self, app: &mut App) {
        let var = |name| std::env::var(name).ok();
        if let Some(presses) = var("SOAPBOX_PRESS") {
            let script = Script { presses: parse_presses(&presses), ..default() };
            app.insert_resource(script).add_systems(First, press);
        }
        if let Some((folder, times)) = var("SOAPBOX_SHOTS").as_deref().and_then(|v| v.rsplit_once(':')) {
            let times = times.split(',').filter_map(|t| t.trim().parse().ok()).collect();
            app.insert_resource(Shots { folder: folder.into(), times, taken: 0 }).add_systems(Update, take_shots);
        }
        if let Some(at) = var("SOAPBOX_EXIT").and_then(|v| v.parse::<f32>().ok()) {
            app.add_systems(Update, move |real: Res<Time<Real>>, mut exit: MessageWriter<AppExit>| {
                if real.elapsed_secs() >= at {
                    exit.write(AppExit::Success);
                }
            });
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Press {
    Key(KeyCode),
    Pad(GamepadButton),
    Type(String),
    Click(Vec2),
}

#[derive(Resource, Default)]
struct Script {
    presses: Vec<(f32, Press)>,
    done: usize,
    pad: Option<Entity>,
    /// A mouse button to let go of in the next frame.
    release: Option<MouseButtonInput>,
}

fn parse_presses(script: &str) -> Vec<(f32, Press)> {
    let mut presses = Vec::new();
    for part in script.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match parse_press(part) {
            Some(press) => presses.push(press),
            // Printed: this runs before logging is certain to be set up.
            None => eprintln!("SOAPBOX_PRESS: can't understand {part:?}"),
        }
    }
    presses
}

fn parse_press(part: &str) -> Option<(f32, Press)> {
    let (time, what) = part.split_once(':')?;
    let press = if let Some(button) = what.strip_prefix("pad:") {
        Press::Pad(variant(button)?)
    } else if let Some(text) = what.strip_prefix("type:") {
        Press::Type(text.into())
    } else if let Some((x, y)) = what.strip_prefix("click:").and_then(|p| p.split_once(':')) {
        Press::Click(Vec2::new(x.parse().ok()?, y.parse().ok()?))
    } else {
        let short = match what.as_bytes() {
            [c] if c.is_ascii_alphabetic() => format!("Key{}", what.to_ascii_uppercase()),
            [c] if c.is_ascii_digit() => format!("Digit{what}"),
            _ => what.to_string(),
        };
        Press::Key(variant(&short)?)
    };
    Some((time.parse().ok()?, press))
}

/// The variant of an enum with this name, if it has one without fields.
fn variant<T: FromReflect>(name: &str) -> Option<T> {
    T::from_reflect(&DynamicEnum::new(name, ()))
}

fn press(
    mut commands: Commands,
    real: Res<Time<Real>>,
    mut script: ResMut<Script>,
    window: Option<Single<Entity, With<PrimaryWindow>>>,
    mut keys: MessageWriter<KeyboardInput>,
    mut mouse: MessageWriter<MouseButtonInput>,
    mut pointer: MessageWriter<WindowEvent>,
    mut connect: MessageWriter<GamepadConnectionEvent>,
    mut pad: MessageWriter<RawGamepadEvent>,
) {
    let Some(window) = window.map(|w| *w) else { return };
    // A frame after the press, so that the pointer is known to be over what it clicks.
    if let Some(input) = script.release.take() {
        pointer.write(WindowEvent::MouseButtonInput(input));
        mouse.write(input);
        return;
    }
    if script.pad.is_none() && script.presses.iter().any(|(_, p)| matches!(p, Press::Pad(_))) {
        let ids = std::env::var("SOAPBOX_PAD").unwrap_or_default();
        let mut ids = ids.split(':').map(|id| u16::from_str_radix(id, 16).ok());
        let (vendor_id, product_id) = (ids.next().flatten(), ids.next().flatten());
        let entity = commands.spawn_empty().id();
        let connection = GamepadConnection::Connected { name: "Simulated gamepad".into(), vendor_id, product_id };
        connect.write(GamepadConnectionEvent::new(entity, connection));
        script.pad = Some(entity);
        return;
    }
    let Some((time, press)) = script.presses.get(script.done).cloned() else { return };
    if real.elapsed_secs() < time {
        return;
    }
    script.done += 1;
    info!("Scripted press: {press:?}");
    match press {
        Press::Key(key_code) => {
            for state in [ButtonState::Pressed, ButtonState::Released] {
                let logical_key = Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified);
                keys.write(KeyboardInput { key_code, logical_key, state, text: None, repeat: false, window });
            }
        }
        Press::Type(text) => {
            for c in text.chars() {
                let c = c.to_string();
                let logical_key = Key::Character(c.as_str().into());
                let key_code = KeyCode::Unidentified(bevy::input::keyboard::NativeKeyCode::Unidentified);
                let state = ButtonState::Pressed;
                keys.write(KeyboardInput { key_code, logical_key, state, text: Some(c.into()), repeat: false, window });
            }
        }
        Press::Pad(button) => {
            for value in [1.0, 0.0] {
                if let Some(entity) = script.pad {
                    pad.write(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(entity, button, value)));
                }
            }
        }
        Press::Click(position) => {
            pointer.write(WindowEvent::CursorMoved(CursorMoved { window, position, delta: Some(Vec2::ONE) }));
            let mut input = MouseButtonInput { button: MouseButton::Left, state: ButtonState::Pressed, window };
            pointer.write(WindowEvent::MouseButtonInput(input));
            mouse.write(input);
            input.state = ButtonState::Released;
            script.release = Some(input);
        }
    }
}

#[derive(Resource)]
struct Shots {
    folder: String,
    times: Vec<f32>,
    taken: usize,
}

fn take_shots(mut commands: Commands, real: Res<Time<Real>>, mut shots: ResMut<Shots>) {
    if shots.times.get(shots.taken).is_some_and(|&t| real.elapsed_secs() >= t) {
        shots.taken += 1;
        let path = format!("{}/shot_{:02}.png", shots.folder, shots.taken);
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_name_keys_buttons_and_places() {
        let script = "1:Escape, 1.5:w,2:3,3:pad:South,4:click:10:20,5:Nonsense,6";
        assert_eq!(
            parse_presses(script),
            [
                (1.0, Press::Key(KeyCode::Escape)),
                (1.5, Press::Key(KeyCode::KeyW)),
                (2.0, Press::Key(KeyCode::Digit3)),
                (3.0, Press::Pad(GamepadButton::South)),
                (4.0, Press::Click(Vec2::new(10.0, 20.0))),
            ]
        );
    }
}
