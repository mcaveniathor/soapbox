//! Gamepad support, including the Steam Deck's own controls, and knowing
//! which device the player is using.

use bevy::input::InputSystems;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::*;

pub(super) struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        // On a Steam Deck, start with gamepad prompts: that's what's in your hands.
        let deck = on_steam_deck();
        app.insert_resource(ActiveDevice {
            gamepad: deck,
            style: if deck { PadStyle::Deck } else { PadStyle::Generic },
        })
        .init_resource::<PadNav>()
        .add_systems(PreUpdate, (track_device, read_pad_nav).after(InputSystems));
    }
}

/// Whether this is a Steam Deck. Steam sets `SteamDeck=1` for games it starts there.
pub fn on_steam_deck() -> bool {
    std::env::var("SteamDeck").is_ok_and(|v| v == "1")
}

/// The input device the player used last.
#[derive(Resource, Default, Debug)]
pub struct ActiveDevice {
    /// A gamepad, rather than keyboard and mouse.
    pub gamepad: bool,
    /// What the last-used gamepad's buttons look like.
    pub style: PadStyle,
}

/// Families of gamepad, by how their buttons are labelled.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PadStyle {
    /// Steam Deck: A B X Y in grey, L1/R1.
    Deck,
    /// Xbox: coloured A B X Y, LB/RB.
    Xbox,
    /// PlayStation: cross, circle, square, triangle, L1/R1.
    PlayStation,
    /// Nintendo: A is on the right and B at the bottom, X at the top and Y on
    /// the left. The bottom button still confirms, as on the others.
    Nintendo,
    /// Anything else: Xbox-style letters in neutral colours.
    #[default]
    Generic,
}

impl PadStyle {
    /// Identify a gamepad by its USB vendor and product IDs.
    pub fn from_ids(vendor: Option<u16>, product: Option<u16>) -> Self {
        match (vendor, product) {
            // Valve: the Deck's built-in controller. (Other Valve IDs are Steam
            // Input's virtual pads, which copy whatever is underneath.)
            (Some(0x28DE), Some(0x1205)) => PadStyle::Deck,
            (Some(0x054C), _) => PadStyle::PlayStation,
            (Some(0x045E), _) => PadStyle::Xbox,
            (Some(0x057E), _) => PadStyle::Nintendo,
            _ if on_steam_deck() => PadStyle::Deck,
            _ => PadStyle::Generic,
        }
    }
}

/// Menu-style presses from any connected gamepad, this frame only.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct PadNav {
    /// D-pad or left stick up.
    pub up: bool,
    /// D-pad or left stick down.
    pub down: bool,
    /// D-pad or left stick left.
    pub left: bool,
    /// D-pad or left stick right.
    pub right: bool,
    /// The bottom face button (A, or cross on PlayStation).
    pub confirm: bool,
    /// The right face button (B, or circle on PlayStation).
    pub back: bool,
    /// Right bumper.
    pub next_tab: bool,
    /// Left bumper.
    pub prev_tab: bool,
    /// Start (the Deck's "menu" button).
    pub start: bool,
}

/// Switch prompts to whichever device was just used. Stick drift and mouse
/// movement don't count: only presses and a firm stick push do.
fn track_device(
    mut device: ResMut<ActiveDevice>,
    mut keys: MessageReader<KeyboardInput>,
    mut mouse: MessageReader<MouseButtonInput>,
    pads: Query<&Gamepad>,
) {
    let typed = keys.read().any(|e| e.state.is_pressed()) | mouse.read().any(|e| e.state.is_pressed());
    let used = pads.iter().find(|p| p.get_just_pressed().next().is_some() || p.left_stick().length() > 0.6);
    let gamepad = if used.is_some() {
        true
    } else if typed {
        false
    } else {
        device.gamepad
    };
    let style = used.map_or(device.style, |p| PadStyle::from_ids(p.vendor_id(), p.product_id()));
    if device.gamepad != gamepad || device.style != style {
        (device.gamepad, device.style) = (gamepad, style);
    }
}

/// One stick axis turned into presses: a push past 0.6 counts once; it has
/// to come back under 0.3 before it counts again.
fn stick_edge(value: f32, held: &mut i8) -> i8 {
    let dir = if value > 0.6 {
        1
    } else if value < -0.6 {
        -1
    } else if value.abs() < 0.3 {
        0
    } else {
        *held
    };
    let edge = if dir != 0 && dir != *held { dir } else { 0 };
    *held = dir;
    edge
}

pub(super) fn read_pad_nav(
    mut nav: ResMut<PadNav>,
    pads: Query<(Entity, &Gamepad)>,
    mut held: Local<Vec<(Entity, [i8; 2])>>,
) {
    let mut n = PadNav::default();
    for (e, pad) in &pads {
        let i = match held.iter().position(|(h, _)| *h == e) {
            Some(i) => i,
            None => {
                held.push((e, [0, 0]));
                held.len() - 1
            }
        };
        let stick = pad.left_stick();
        let x = stick_edge(stick.x, &mut held[i].1[0]);
        let y = stick_edge(stick.y, &mut held[i].1[1]);
        let pressed = |b: GamepadButton| pad.just_pressed(b);
        n.up |= pressed(GamepadButton::DPadUp) || y > 0;
        n.down |= pressed(GamepadButton::DPadDown) || y < 0;
        n.left |= pressed(GamepadButton::DPadLeft) || x < 0;
        n.right |= pressed(GamepadButton::DPadRight) || x > 0;
        n.confirm |= pressed(GamepadButton::South);
        n.back |= pressed(GamepadButton::East);
        n.next_tab |= pressed(GamepadButton::RightTrigger);
        n.prev_tab |= pressed(GamepadButton::LeftTrigger);
        n.start |= pressed(GamepadButton::Start);
    }
    // Forget pads that were unplugged.
    held.retain(|(e, _)| pads.contains(*e));
    nav.set_if_neq(n);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_counts_once_per_push() {
        let mut held = 0;
        assert_eq!(stick_edge(0.9, &mut held), 1);
        assert_eq!(stick_edge(0.95, &mut held), 0);
        // Easing off part way doesn't re-arm it...
        assert_eq!(stick_edge(0.45, &mut held), 0);
        assert_eq!(stick_edge(0.9, &mut held), 0);
        // ...letting go does.
        assert_eq!(stick_edge(0.1, &mut held), 0);
        assert_eq!(stick_edge(0.9, &mut held), 1);
        assert_eq!(stick_edge(-0.9, &mut held), -1);
    }

    #[test]
    fn pads_are_recognised_by_usb_ids() {
        assert_eq!(PadStyle::from_ids(Some(0x28DE), Some(0x1205)), PadStyle::Deck);
        assert_eq!(PadStyle::from_ids(Some(0x054C), Some(0x0CE6)), PadStyle::PlayStation);
        assert_eq!(PadStyle::from_ids(Some(0x045E), Some(0x0B12)), PadStyle::Xbox);
        assert_eq!(PadStyle::from_ids(Some(0x057E), Some(0x2009)), PadStyle::Nintendo);
    }
}
