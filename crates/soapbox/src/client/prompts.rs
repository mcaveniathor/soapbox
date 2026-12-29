//! Button prompts that show the keyboard key, or the matching gamepad
//! button while a gamepad is in use.

use bevy::prelude::*;

use super::input::{ActiveDevice, PadStyle};
use super::theme::{MenuPart, PartStyle, Ui};

pub(super) struct PromptsPlugin;

impl Plugin for PromptsPlugin {
    fn build(&self, app: &mut App) {
        // After `Update`, where menus and games remove the prompts they no longer show.
        app.init_resource::<ButtonArt>().add_systems(SpawnScene, draw_keycaps);
    }
}

/// A keyboard key and the gamepad control that does the same thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prompt {
    /// What the keyboard key is called, such as `"ENTER"`.
    pub key: &'static str,
    /// The gamepad button that stands for it.
    pub button: GamepadButton,
}

impl Prompt {
    /// Choose the selected thing.
    pub const CONFIRM: Prompt = Prompt::new("ENTER", GamepadButton::South);
    /// Go back.
    pub const BACK: Prompt = Prompt::new("ESC", GamepadButton::East);
    /// Open or close the pause menu.
    pub const PAUSE: Prompt = Prompt::new("ESC", GamepadButton::Start);
    /// Previous tab.
    pub const PREV_TAB: Prompt = Prompt::new("Q", GamepadButton::LeftTrigger);
    /// Next tab.
    pub const NEXT_TAB: Prompt = Prompt::new("E", GamepadButton::RightTrigger);
    /// Up.
    pub const UP: Prompt = Prompt::new("↑", GamepadButton::DPadUp);
    /// Down.
    pub const DOWN: Prompt = Prompt::new("↓", GamepadButton::DPadDown);
    /// Left.
    pub const LEFT: Prompt = Prompt::new("←", GamepadButton::DPadLeft);
    /// Right.
    pub const RIGHT: Prompt = Prompt::new("→", GamepadButton::DPadRight);

    /// Pair a key with a button.
    pub const fn new(key: &'static str, button: GamepadButton) -> Self {
        Self { key, button }
    }
}

/// Pictures to show instead of the drawn buttons. Steam fills this in with
/// the player's own controller.
#[derive(Resource, Default, Clone, Debug)]
pub struct ButtonArt {
    /// What the buttons look like, for the ones without a picture.
    pub style: Option<PadStyle>,
    /// A picture for each button that has one.
    pub images: Vec<(GamepadButton, Handle<Image>)>,
}

impl ButtonArt {
    fn image(&self, button: GamepadButton) -> Option<&Handle<Image>> {
        self.images.iter().find(|(b, _)| *b == button).map(|(_, image)| image)
    }
}

/// A boxed key or button, redrawn when the player changes device.
#[derive(Component)]
struct Keycap {
    prompt: Prompt,
    size: f32,
}

/// A boxed key label, such as `[ENTER]`. Shows the gamepad button instead,
/// such as (A), while a gamepad is in use.
pub fn keycap(parent: &mut ChildSpawnerCommands, prompt: Prompt, size: f32) {
    parent.spawn((
        Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        Pickable::IGNORE,
        Keycap { prompt, size },
        MenuPart::Keycap,
    ));
}

/// Keycaps followed by what they do: `[ENTER] Select`.
pub fn hint(parent: &mut ChildSpawnerCommands, ui: &Ui, prompts: &[Prompt], what: &str) {
    parent
        .spawn((
            Node { column_gap: px(6), align_items: AlignItems::Center, margin: UiRect::right(px(26)), ..default() },
            Pickable::IGNORE,
        ))
        .with_children(|h| {
            for &p in prompts {
                keycap(h, p, 15.0);
            }
            h.spawn((
                Text::new(what),
                ui.bold(16.0),
                TextColor(ui.theme.text),
                Node { margin: UiRect::left(px(4)), ..default() },
                Pickable::IGNORE,
            ));
        });
}

/// What is drawn inside a keycap.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Face {
    /// Text on a light rectangular key.
    Key(&'static str),
    /// A coloured letter on a round, dark button.
    Letter(&'static str, Color),
    /// A PlayStation symbol on a round, dark button.
    Symbol(GamepadButton, Color),
}

fn face(prompt: Prompt, gamepad: bool, style: PadStyle) -> Face {
    use GamepadButton as B;
    if !gamepad {
        return Face::Key(prompt.key);
    }
    let letters = matches!(style, PadStyle::Xbox | PadStyle::Generic);
    match prompt.button {
        b @ (B::South | B::East | B::West | B::North) if style == PadStyle::PlayStation => {
            Face::Symbol(b, face_ink(b, style))
        }
        b @ B::South => Face::Letter("A", face_ink(b, style)),
        b @ B::East => Face::Letter("B", face_ink(b, style)),
        b @ B::West => Face::Letter("X", face_ink(b, style)),
        b @ B::North => Face::Letter("Y", face_ink(b, style)),
        B::DPadUp => Face::Key("↑"),
        B::DPadDown => Face::Key("↓"),
        B::DPadLeft => Face::Key("←"),
        B::DPadRight => Face::Key("→"),
        B::LeftTrigger => Face::Key(if letters { "LB" } else { "L1" }),
        B::RightTrigger => Face::Key(if letters { "RB" } else { "R1" }),
        B::LeftTrigger2 => Face::Key(if letters { "LT" } else { "L2" }),
        B::RightTrigger2 => Face::Key(if letters { "RT" } else { "R2" }),
        B::LeftThumb => Face::Key(if letters { "LS" } else { "L3" }),
        B::RightThumb => Face::Key(if letters { "RS" } else { "R3" }),
        B::Start => Face::Key(if style == PadStyle::PlayStation { "OPTIONS" } else { "MENU" }),
        B::Select => Face::Key(if style == PadStyle::PlayStation { "SHARE" } else { "VIEW" }),
        _ => Face::Key("?"),
    }
}

/// The colour each family of controller uses for a face button.
fn face_ink(b: GamepadButton, style: PadStyle) -> Color {
    use GamepadButton as B;
    match style {
        PadStyle::Xbox => match b {
            B::South => Color::srgb(0.42, 0.78, 0.29),
            B::East => Color::srgb(0.93, 0.27, 0.25),
            B::West => Color::srgb(0.24, 0.53, 0.96),
            _ => Color::srgb(1.0, 0.76, 0.17),
        },
        PadStyle::PlayStation => match b {
            B::South => Color::srgb(0.48, 0.66, 0.96),
            B::East => Color::srgb(0.96, 0.40, 0.42),
            B::West => Color::srgb(0.88, 0.52, 0.80),
            _ => Color::srgb(0.25, 0.80, 0.66),
        },
        PadStyle::Deck | PadStyle::Generic => Color::srgb(0.86, 0.87, 0.89),
    }
}

/// Redraw every keycap when the device changes, and new ones as they appear.
fn draw_keycaps(
    mut commands: Commands,
    device: Res<ActiveDevice>,
    art: Res<ButtonArt>,
    ui: Res<Ui>,
    mut caps: Query<(Entity, Ref<Keycap>, &mut Node)>,
) {
    for (entity, cap, mut node) in &mut caps {
        if !(device.is_changed() || art.is_changed() || cap.is_added() || ui.is_changed()) {
            continue;
        }
        let size = cap.size;
        if let Some(image) = art.image(cap.prompt.button).filter(|_| device.gamepad) {
            *node = Node { width: px(size * 1.9), height: px(size * 1.9), ..default() };
            let look = (BackgroundColor(Color::NONE), BorderColor::all(Color::NONE), BoxShadow::default());
            commands.entity(entity).despawn_children().insert((look, ImageNode::new(image.clone())));
            continue;
        }
        let face = face(cap.prompt, device.gamepad, art.style.unwrap_or(device.style));
        let round = !matches!(face, Face::Key(_));
        let PartStyle { fill, text: ink, outline, shadow, corner, border, .. } = ui.style(MenuPart::Keycap);
        node.border = UiRect::all(px(border.min(2.0)));
        if round {
            (node.width, node.height, node.padding) = (px(size * 1.7), px(size * 1.7), UiRect::ZERO);
            node.border_radius = BorderRadius::MAX;
        } else {
            (node.width, node.height) = (auto(), auto());
            node.padding = UiRect::axes(px(size * 0.5), px(size * 0.12));
            node.border_radius = BorderRadius::all(px(corner));
        }
        let mut cap = commands.entity(entity);
        cap.despawn_children().remove::<ImageNode>().insert((
            BackgroundColor(if round { Color::srgb(0.12, 0.12, 0.14) } else { fill }),
            BorderColor::all(if round { Color::srgb(0.4, 0.4, 0.44) } else { outline }),
            BoxShadow::from(shadow),
        ));
        cap.with_children(|c| match face {
            Face::Key(text) => {
                c.spawn((Text::new(text), ui.bold(size), TextColor(ink), Pickable::IGNORE));
            }
            Face::Letter(text, colour) => {
                c.spawn((Text::new(text), ui.bold(size), TextColor(colour), Pickable::IGNORE));
            }
            Face::Symbol(button, colour) => {
                c.spawn((Node { width: px(size * 0.85), height: px(size * 0.85), ..default() }, Pickable::IGNORE))
                    .with_children(|b| symbol(b, button, colour));
            }
        });
    }
}

/// Draw a PlayStation symbol from bars and rings, so no font has to have it.
fn symbol(parent: &mut ChildSpawnerCommands, button: GamepadButton, colour: Color) {
    let bar = |left: f32, top: f32, w: f32, degrees: f32| {
        (
            Node {
                position_type: PositionType::Absolute,
                left: percent(left),
                top: percent(top),
                width: percent(w),
                height: percent(13),
                ..default()
            },
            UiTransform::from_rotation(Rot2::degrees(degrees)),
            BackgroundColor(colour),
            Pickable::IGNORE,
        )
    };
    match button {
        GamepadButton::South => {
            parent.spawn(bar(-8.0, 43.5, 116.0, 45.0));
            parent.spawn(bar(-8.0, 43.5, 116.0, -45.0));
        }
        GamepadButton::East | GamepadButton::West => {
            parent.spawn((
                Node {
                    width: percent(100),
                    height: percent(100),
                    border: UiRect::all(percent(13)),
                    border_radius: if button == GamepadButton::East { BorderRadius::MAX } else { BorderRadius::ZERO },
                    ..default()
                },
                BorderColor::all(colour),
                Pickable::IGNORE,
            ));
        }
        _ => {
            parent.spawn(bar(0.0, 86.0, 100.0, 0.0));
            parent.spawn(bar(-25.0, 43.5, 100.0, -60.0));
            parent.spawn(bar(25.0, 43.5, 100.0, 60.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_follow_the_device() {
        let p = Prompt::CONFIRM;
        assert_eq!(face(p, false, PadStyle::PlayStation), Face::Key("ENTER"));
        assert!(matches!(face(p, true, PadStyle::Xbox), Face::Letter("A", _)));
        assert!(matches!(face(p, true, PadStyle::PlayStation), Face::Symbol(GamepadButton::South, _)));
        assert_eq!(face(Prompt::NEXT_TAB, true, PadStyle::Deck), Face::Key("R1"));
        assert_eq!(face(Prompt::NEXT_TAB, true, PadStyle::Generic), Face::Key("RB"));
    }

    fn app(cap: Prompt) -> (App, Entity) {
        let ui =
            Ui { theme: default(), bold: default(), italic: default(), heading: default(), slanted_heading: default() };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<ActiveDevice>().insert_resource(ui);
        app.add_plugins(PromptsPlugin);
        let cap = app.world_mut().spawn((Node::default(), Keycap { prompt: cap, size: 20.0 })).id();
        app.update();
        (app, cap)
    }

    #[test]
    fn button_pictures_show_only_for_a_gamepad() {
        let (mut app, cap) = app(Prompt::CONFIRM);
        app.world_mut().resource_mut::<ButtonArt>().images = vec![(GamepadButton::South, default())];
        app.update();
        assert!(app.world().get::<ImageNode>(cap).is_none());
        app.world_mut().resource_mut::<ActiveDevice>().gamepad = true;
        app.update();
        assert!(app.world().get::<ImageNode>(cap).is_some() && app.world().get::<Children>(cap).is_none());
        app.world_mut().resource_mut::<ActiveDevice>().gamepad = false;
        app.update();
        assert!(app.world().get::<ImageNode>(cap).is_none() && app.world().get::<Children>(cap).is_some());
    }

    /// Going back to a gamepad redraws every prompt in the frame where a press
    /// often also closes the page they are on.
    #[test]
    fn a_page_can_close_while_its_prompts_change() {
        let (mut app, page) = app(Prompt::CONFIRM);
        app.world_mut().resource_mut::<ActiveDevice>().gamepad = true;
        app.add_systems(Update, move |mut commands: Commands| commands.entity(page).despawn());
        app.update();
        assert!(app.world().get_entity(page).is_err());
    }
}
