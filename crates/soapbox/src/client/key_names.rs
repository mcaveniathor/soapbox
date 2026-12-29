//! What keys and buttons are called, on the screen and in the settings file.

use std::collections::BTreeMap;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::reflect::enums::{DynamicEnum, Enum};
use bevy_enhanced_input::prelude::{Binding, ModKeys};

/// What an empty place is called in the settings file.
const NOTHING: &str = "None";

/// How the settings file writes a key or button, such as `KeyW`, `MouseLeft`
/// or `South`. `None` if it can't be told apart from others in the next run.
pub(super) fn write(binding: Binding) -> Option<String> {
    match binding {
        Binding::Keyboard { key: KeyCode::Unidentified(_), .. } => None,
        Binding::Keyboard { key, .. } => Some(key.variant_name().into()),
        Binding::MouseButton { button: MouseButton::Other(n), .. } => Some(format!("Mouse{n}")),
        Binding::MouseButton { button, .. } => Some(format!("Mouse{}", button.variant_name())),
        Binding::GamepadButton(GamepadButton::Other(n)) => Some(format!("Button{n}")),
        Binding::GamepadButton(button) => Some(button.variant_name().into()),
        Binding::None => Some(NOTHING.into()),
        _ => None,
    }
}

/// The opposite of [`write`]. `None` if there is no such key: the file can be
/// edited by hand.
pub(super) fn read(text: &str, gamepad: bool) -> Option<Binding> {
    if text == NOTHING {
        return Some(Binding::None);
    }
    if gamepad {
        let other = text.strip_prefix("Button").and_then(|n| n.parse().ok()).map(GamepadButton::Other);
        return other.or_else(|| variant(text)).map(Binding::from);
    }
    if let Some(mouse) = text.strip_prefix("Mouse") {
        let other = mouse.parse().ok().map(MouseButton::Other);
        return other.or_else(|| variant(mouse)).map(Binding::from);
    }
    variant::<KeyCode>(text).map(Binding::from)
}

/// The variant of an enum with this name, if it has one without fields.
fn variant<T: FromReflect>(name: &str) -> Option<T> {
    T::from_reflect(&DynamicEnum::new(name, ()))
}

/// What a prompt calls a key or mouse button. `learned` has the keys that are
/// called something else on this player's keyboard, by their name in the file.
pub(super) fn shown(binding: Binding, learned: &BTreeMap<String, String>) -> String {
    let name = match binding {
        Binding::Keyboard { key, .. } => {
            let learned = learned.get(key.variant_name()).filter(|name| name.chars().count() == 1);
            learned.cloned().unwrap_or_else(|| key_name(key))
        }
        Binding::MouseButton { button, .. } => match button {
            MouseButton::Left => "LEFT CLICK".into(),
            MouseButton::Right => "RIGHT CLICK".into(),
            MouseButton::Middle => "MIDDLE CLICK".into(),
            MouseButton::Back => "MOUSE 4".into(),
            MouseButton::Forward => "MOUSE 5".into(),
            MouseButton::Other(n) => format!("MOUSE {n}"),
        },
        Binding::None => return "–".into(),
        other => other.to_string().to_uppercase(),
    };
    let held = binding.mod_keys();
    if held == ModKeys::empty() { name } else { format!("{} + {name}", held.to_string().to_uppercase()) }
}

/// What a key is called on an American keyboard.
fn key_name(key: KeyCode) -> String {
    use KeyCode as K;
    let name = match key {
        K::ArrowUp => "↑",
        K::ArrowDown => "↓",
        K::ArrowLeft => "←",
        K::ArrowRight => "→",
        K::ShiftLeft => "SHIFT",
        K::ShiftRight => "RIGHT SHIFT",
        K::ControlLeft => "CTRL",
        K::ControlRight => "RIGHT CTRL",
        K::AltLeft => "ALT",
        K::AltRight => "RIGHT ALT",
        K::Minus => "-",
        K::Equal => "=",
        K::BracketLeft => "[",
        K::BracketRight => "]",
        K::Backslash | K::IntlBackslash => "\\",
        K::Semicolon => ";",
        K::Quote => "'",
        K::Backquote => "`",
        K::Comma => ",",
        K::Period => ".",
        K::Slash => "/",
        _ => {
            let name = key.variant_name();
            let short = name.strip_prefix("Key").or_else(|| name.strip_prefix("Digit"));
            if let Some(short) = short.filter(|s| s.len() == 1) {
                return short.into();
            }
            // `PageUp` is PAGE UP, and `Numpad4` is NUMPAD 4. `F4` stays.
            let mut spaced = String::new();
            for c in name.chars() {
                if spaced.len() > 1 && (c.is_ascii_uppercase() || c.is_ascii_digit()) && !name.starts_with('F') {
                    spaced.push(' ');
                }
                spaced.push(c.to_ascii_uppercase());
            }
            return spaced;
        }
    };
    name.into()
}

/// What this press says about the player's keyboard: the key's name in the
/// file, and what is printed on it. Keys are known by where they are, so the
/// one that is W in America is Z in France.
///
/// Digits keep their name, since they are only typed with Shift on some keyboards.
pub(super) fn learn(press: &KeyboardInput) -> Option<(&str, String)> {
    let Key::Character(text) = &press.logical_key else { return None };
    let name = press.key_code.variant_name();
    if matches!(press.key_code, KeyCode::Unidentified(_)) || name.starts_with("Digit") || name.starts_with("Numpad") {
        return None;
    }
    let text = text.to_uppercase();
    let visible = text.chars().count() == 1 && !text.chars().any(|c| c.is_control() || c.is_whitespace());
    visible.then_some((name, text))
}

/// Whether an American keyboard says the same.
pub(super) fn is_usual(name: &str, text: &str) -> bool {
    variant::<KeyCode>(name).is_some_and(|key| key_name(key) == text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_holds_every_kind_of_key() {
        let keys = [
            KeyCode::KeyW.into(),
            KeyCode::F12.into(),
            MouseButton::Left.into(),
            MouseButton::Other(9).into(),
            Binding::None,
        ];
        for key in keys {
            assert_eq!(read(&write(key).unwrap(), false), Some(key));
        }
        for button in [GamepadButton::RightTrigger2, GamepadButton::Other(4)] {
            assert_eq!(read(&write(button.into()).unwrap(), true), Some(button.into()));
        }
        assert_eq!(write(MouseButton::Left.into()).unwrap(), "MouseLeft");
        // Someone may have edited it.
        for wrong in ["", "Banana", "Unidentified", "South", "MouseBanana", "Mouse"] {
            assert_eq!(read(wrong, false), None, "{wrong}");
        }
        assert_eq!(read("KeyW", true), None);
    }

    #[test]
    fn keys_are_called_what_is_printed_on_them() {
        let name = |key: KeyCode| shown(key.into(), &default());
        let names = [KeyCode::KeyW, KeyCode::Digit3, KeyCode::PageUp, KeyCode::Numpad4, KeyCode::F11].map(name);
        assert_eq!(names, ["W", "3", "PAGE UP", "NUMPAD 4", "F11"]);
        assert_eq!(name(KeyCode::Space), "SPACE");
        let french = BTreeMap::from([("KeyW".to_string(), "Z".to_string())]);
        assert_eq!(shown(KeyCode::KeyW.into(), &french), "Z");
        let ctrl = Binding::Keyboard { key: KeyCode::KeyK, mod_keys: ModKeys::CONTROL };
        assert_eq!(shown(ctrl, &default()), "CTRL + K");
    }
}
