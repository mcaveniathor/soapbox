//! Button prompts that show the keyboard key, or the matching gamepad
//! button while a gamepad is in use.

use std::borrow::Cow;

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
    /// Instead of these, the first key or button that this control has.
    #[cfg(feature = "controls")]
    control: Option<&'static str>,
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
        Self {
            key,
            button,
            #[cfg(feature = "controls")]
            control: None,
        }
    }

    /// Whatever the player has for this [`Control`](super::Control) right now,
    /// also after they change it.
    ///
    /// ```no_run
    /// # use soapbox::prelude::*;
    /// # use soapbox::client::{Prompt, hint};
    /// fn say_how(ui: Res<Ui>, mut commands: Commands) {
    ///     commands.spawn(Node::default()).with_children(|parent| {
    ///         hint(parent, &ui, &[Prompt::control("Jump")], "Jump");
    ///     });
    /// }
    /// ```
    #[cfg(feature = "controls")]
    pub const fn control(name: &'static str) -> Self {
        Self { key: "–", button: GamepadButton::Other(0), control: Some(name) }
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

/// What is on a keycap at the moment.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Cap {
    /// A key or mouse button that is called this.
    Key(String),
    Button(GamepadButton),
}

/// A boxed key or button, redrawn when the player changes device.
#[derive(Component)]
struct Keycap {
    shows: Shows,
    size: f32,
}

enum Shows {
    Prompt(Prompt),
    /// Always this, whichever device is in use.
    #[cfg(feature = "controls")]
    Fixed(Cap),
}

/// The player's own keys, for prompts that show them.
#[cfg(feature = "controls")]
#[derive(bevy::ecs::system::SystemParam)]
struct PlayerKeys<'w> {
    controls: Option<Res<'w, super::Controls>>,
    settings: Option<Res<'w, super::ControlSettings>>,
}

#[cfg(feature = "controls")]
impl PlayerKeys<'_> {
    fn is_changed(&self) -> bool {
        self.controls.as_ref().is_some_and(|c| c.is_changed()) || self.settings.as_ref().is_some_and(|s| s.is_changed())
    }

    fn cap(&self, control: &str, gamepad: bool) -> Option<Cap> {
        use bevy_enhanced_input::prelude::Binding;
        let first = self.controls.as_ref()?.get(control, gamepad).next()?;
        Some(match first {
            Binding::GamepadButton(button) => Cap::Button(button),
            key => Cap::Key(super::key_names::shown(key, &self.settings.as_ref()?.key_names)),
        })
    }
}

/// What the player's keys are called right now, for a text with a key in the
/// middle of it. Anything else is better off with a [`keycap`], which has a
/// picture for buttons.
///
/// ```no_run
/// # use soapbox::prelude::*;
/// # use soapbox::client::KeyNames;
/// # #[derive(Component)]
/// # struct Help;
/// fn say_how(keys: KeyNames, mut help: Single<&mut Text, With<Help>>) {
///     help.set_if_neq(Text(format!("Hold {} and pull", keys.name("Use"))));
/// }
/// ```
#[cfg(feature = "controls")]
#[derive(bevy::ecs::system::SystemParam)]
pub struct KeyNames<'w> {
    keys: PlayerKeys<'w>,
    device: Res<'w, ActiveDevice>,
    art: Res<'w, ButtonArt>,
}

#[cfg(feature = "controls")]
impl KeyNames<'_> {
    /// The first key that this [`Control`](super::Control) has, or its button
    /// while a gamepad is in use, such as `SPACE` or `RT`. `–` if it has none.
    pub fn name(&self, control: &str) -> String {
        let cap = self.keys.cap(control, self.device.gamepad).unwrap_or(Cap::Key("–".into()));
        match face(cap, self.art.style.unwrap_or(self.device.style)) {
            Face::Key(name) => name.into(),
            Face::Letter(name, _) => name.into(),
            Face::Symbol(button, _) => match button {
                GamepadButton::South => "CROSS",
                GamepadButton::East => "CIRCLE",
                GamepadButton::West => "SQUARE",
                _ => "TRIANGLE",
            }
            .into(),
        }
    }

    /// Whether a gamepad is in use.
    pub fn gamepad(&self) -> bool {
        self.device.gamepad
    }
}

/// A boxed key label, such as `[ENTER]`. Shows the gamepad button instead,
/// such as (A), while a gamepad is in use.
pub fn keycap(parent: &mut ChildSpawnerCommands, prompt: Prompt, size: f32) {
    parent.spawn(boxed(Shows::Prompt(prompt), size));
}

/// A keycap that doesn't follow the device.
#[cfg(feature = "controls")]
pub(super) fn fixed_keycap(parent: &mut ChildSpawnerCommands, cap: Cap, size: f32) {
    parent.spawn(boxed(Shows::Fixed(cap), size));
}

fn boxed(shows: Shows, size: f32) -> impl Bundle {
    (
        Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        Pickable::IGNORE,
        Keycap { shows, size },
        MenuPart::Keycap,
    )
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
#[derive(Clone, PartialEq, Debug)]
enum Face {
    /// Text on a light rectangular key.
    Key(Cow<'static, str>),
    /// A coloured letter on a round, dark button.
    Letter(&'static str, Color),
    /// A PlayStation symbol on a round, dark button.
    Symbol(GamepadButton, Color),
}

fn face(cap: Cap, style: PadStyle) -> Face {
    use GamepadButton as B;
    let button = match cap {
        Cap::Key(name) => return Face::Key(name.into()),
        Cap::Button(button) => button,
    };
    let key = |name: &'static str| Face::Key(name.into());
    // Xbox, PlayStation and Steam Deck, Nintendo.
    let either = |xbox, sony, nintendo| match style {
        PadStyle::Xbox | PadStyle::Generic => key(xbox),
        PadStyle::PlayStation | PadStyle::Deck => key(sony),
        PadStyle::Nintendo => key(nintendo),
    };
    match button {
        B::South | B::East | B::West | B::North => {
            let ink = face_ink(button, style);
            let nintendo = style == PadStyle::Nintendo;
            match button {
                _ if style == PadStyle::PlayStation => Face::Symbol(button, ink),
                B::South => Face::Letter(if nintendo { "B" } else { "A" }, ink),
                B::East => Face::Letter(if nintendo { "A" } else { "B" }, ink),
                B::West => Face::Letter(if nintendo { "Y" } else { "X" }, ink),
                _ => Face::Letter(if nintendo { "X" } else { "Y" }, ink),
            }
        }
        B::DPadUp => key("↑"),
        B::DPadDown => key("↓"),
        B::DPadLeft => key("←"),
        B::DPadRight => key("→"),
        B::LeftTrigger => either("LB", "L1", "L"),
        B::RightTrigger => either("RB", "R1", "R"),
        B::LeftTrigger2 => either("LT", "L2", "ZL"),
        B::RightTrigger2 => either("RT", "R2", "ZR"),
        B::LeftThumb => either("LS", "L3", "LS"),
        B::RightThumb => either("RS", "R3", "RS"),
        B::Start if style == PadStyle::PlayStation => key("OPTIONS"),
        B::Start => either("MENU", "MENU", "+"),
        B::Select if style == PadStyle::PlayStation => key("SHARE"),
        B::Select => either("VIEW", "VIEW", "-"),
        B::Mode => key("HOME"),
        B::C => key("C"),
        B::Z => key("Z"),
        // Such as a paddle on the back. Its number is all there is to tell it by.
        B::Other(code) => Face::Key(format!("#{}", code & 0xFFFF).into()),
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
        PadStyle::Deck | PadStyle::Nintendo | PadStyle::Generic => Color::srgb(0.86, 0.87, 0.89),
    }
}

/// Redraw every keycap when the device changes, and new ones as they appear.
fn draw_keycaps(
    mut commands: Commands,
    device: Res<ActiveDevice>,
    art: Res<ButtonArt>,
    ui: Res<Ui>,
    #[cfg(feature = "controls")] keys: PlayerKeys,
    mut caps: Query<(Entity, Ref<Keycap>, &mut Node)>,
) {
    #[cfg(feature = "controls")]
    let new_keys = keys.is_changed();
    #[cfg(not(feature = "controls"))]
    let new_keys = false;
    for (entity, cap, mut node) in &mut caps {
        if !(new_keys || device.is_changed() || art.is_changed() || cap.is_added() || ui.is_changed()) {
            continue;
        }
        let size = cap.size;
        let shows = match &cap.shows {
            #[cfg(feature = "controls")]
            Shows::Fixed(cap) => cap.clone(),
            #[cfg(feature = "controls")]
            Shows::Prompt(Prompt { control: Some(name), .. }) => {
                keys.cap(name, device.gamepad).unwrap_or(Cap::Key("–".into()))
            }
            Shows::Prompt(prompt) if device.gamepad => Cap::Button(prompt.button),
            Shows::Prompt(prompt) => Cap::Key(prompt.key.into()),
        };
        if let Cap::Button(button) = shows
            && let Some(image) = art.image(button)
        {
            *node = Node { width: px(size * 1.9), height: px(size * 1.9), ..default() };
            let look = (BackgroundColor(Color::NONE), BorderColor::all(Color::NONE), BoxShadow::default());
            commands.entity(entity).despawn_children().insert((look, ImageNode::new(image.clone())));
            continue;
        }
        let face = face(shows, art.style.unwrap_or(device.style));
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
        let (confirm, next_tab) = (Cap::Button(Prompt::CONFIRM.button), Cap::Button(Prompt::NEXT_TAB.button));
        assert!(matches!(face(confirm.clone(), PadStyle::Xbox), Face::Letter("A", _)));
        assert!(matches!(face(confirm, PadStyle::PlayStation), Face::Symbol(GamepadButton::South, _)));
        assert_eq!(face(next_tab.clone(), PadStyle::Deck), Face::Key("R1".into()));
        assert_eq!(face(next_tab, PadStyle::Generic), Face::Key("RB".into()));

        // The same place on the controller has another letter.
        let nintendo = |button| face(Cap::Button(button), PadStyle::Nintendo);
        assert!(matches!(nintendo(GamepadButton::South), Face::Letter("B", _)));
        assert!(matches!(nintendo(GamepadButton::North), Face::Letter("X", _)));
        assert_eq!(nintendo(GamepadButton::LeftTrigger2), Face::Key("ZL".into()));
        // Paddles have no name, but shouldn't all look the same.
        assert_eq!(face(Cap::Button(GamepadButton::Other(0x10226)), PadStyle::Deck), Face::Key("#550".into()));

        let (mut app, _) = app(Prompt::CONFIRM);
        assert_eq!(texts(&mut app), ["ENTER"]);
        app.world_mut().resource_mut::<ActiveDevice>().gamepad = true;
        app.update();
        assert_eq!(texts(&mut app), ["A"]);
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).collect()
    }

    fn app(cap: Prompt) -> (App, Entity) {
        let ui =
            Ui { theme: default(), bold: default(), italic: default(), heading: default(), slanted_heading: default() };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<ActiveDevice>().insert_resource(ui);
        app.add_plugins(PromptsPlugin);
        let cap = app.world_mut().spawn((Node::default(), Keycap { shows: Shows::Prompt(cap), size: 20.0 })).id();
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
