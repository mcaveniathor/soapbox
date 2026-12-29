//! The look the menus share, and how a game changes it.

use std::sync::Arc;

use bevy::prelude::*;
use bevy::text::LetterSpacing;

/// How the menus look: colours, shape and movement. Pass one to
/// [`Game::theme`](crate::Game::theme), or change [`Ui::theme`] at any time,
/// and the open page is drawn again.
///
/// Most games only need the fields. To change one kind of part and leave the
/// others, use [`restyle`](Theme::restyle).
#[derive(Clone, Debug)]
pub struct Theme {
    /// Text straight on the background: headings, explanations, hints.
    pub text: Color,
    /// Less important text, and labels of what can't be used.
    pub muted: Color,
    /// Laid over the game behind the menus, more or less see-through.
    pub backdrop: Color,
    /// Buttons and rows.
    pub panel: Color,
    /// Text on a panel.
    pub panel_text: Color,
    /// Buttons and rows that can't be used.
    pub disabled: Color,
    /// The selected main-menu button, a page's main button, slider handles.
    pub primary: Color,
    /// Text on `primary`, and on cards.
    pub primary_text: Color,
    /// The open settings tab, and other buttons at the bottom of a page.
    pub secondary: Color,
    /// Text on `secondary`.
    pub secondary_text: Color,
    /// The selected row.
    pub highlight: Color,
    /// Text on `highlight`.
    pub highlight_text: Color,
    /// Text fields, slider bars and check boxes.
    pub field: Color,
    /// Text in a field.
    pub field_text: Color,
    /// Remarks on a row, and the mark in a check box.
    pub note: Color,
    /// The line around everything.
    pub outline: Color,
    /// The line around what is selected.
    pub focus: Color,
    /// Width of the outlines, in pixels.
    pub border: f32,
    /// Corner radius, in pixels.
    pub corner: f32,
    /// The shadow of headings, buttons and rows.
    pub shadow: Shadow,
    /// How far headings lean, in degrees.
    pub tilt: f32,
    /// Show labels in capitals. Explanations and typed text stay as they are.
    pub uppercase: bool,
    /// Slant headings and the text on buttons.
    pub slanted: bool,
    /// How a page's parts appear when it opens.
    pub entrance: Entrance,
    /// Which side of the screen the main menu is on.
    pub main_menu: AlignItems,
    /// What marks a chosen check box, or nothing for a filled square.
    pub check_mark: &'static str,
    /// Changes to single parts; see [`restyle`](Theme::restyle).
    pub restyles: Vec<Restyle>,
}

impl Default for Theme {
    /// Dark, flat and plain, to suit any game.
    fn default() -> Self {
        let text = Color::srgb(0.93, 0.945, 0.96);
        Self {
            text,
            muted: Color::srgb(0.60, 0.63, 0.68),
            backdrop: Color::srgb(0.03, 0.035, 0.05),
            panel: Color::srgba(0.11, 0.12, 0.15, 0.92),
            panel_text: text,
            disabled: Color::srgba(0.09, 0.10, 0.12, 0.7),
            primary: Color::srgb(0.17, 0.42, 0.90),
            primary_text: Color::WHITE,
            secondary: Color::srgb(0.27, 0.31, 0.39),
            secondary_text: Color::WHITE,
            highlight: Color::srgb(0.19, 0.24, 0.33),
            highlight_text: Color::WHITE,
            field: Color::srgb(0.045, 0.05, 0.065),
            field_text: text,
            note: Color::srgb(0.52, 0.70, 1.0),
            outline: Color::srgba(1.0, 1.0, 1.0, 0.16),
            focus: Color::srgb(0.52, 0.70, 1.0),
            border: 1.0,
            corner: 6.0,
            shadow: Shadow::NONE,
            tilt: 0.0,
            uppercase: false,
            slanted: false,
            entrance: Entrance::Slide,
            main_menu: AlignItems::Start,
            check_mark: "",
            restyles: Vec::new(),
        }
    }
}

/// How something appears.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Entrance {
    /// Just be there.
    None,
    /// Slide into place.
    #[default]
    Slide,
    /// Grow, a little too far, and settle.
    Pop,
}

/// The shadow of a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// Its colour.
    pub color: Color,
    /// How far it is moved right and down, in pixels.
    pub offset: Vec2,
    /// How soft its edge is, in pixels.
    pub blur: f32,
}

impl Shadow {
    /// No shadow.
    pub const NONE: Self = Self { color: Color::NONE, offset: Vec2::ZERO, blur: 0.0 };

    /// A soft shadow right below, `blur` pixels wide.
    pub fn soft(color: Color, blur: f32) -> Self {
        Self { color, offset: Vec2::new(0.0, blur * 0.3), blur }
    }

    /// A solid shadow, moved down and to the right.
    pub fn hard(color: Color, offset: f32) -> Self {
        Self { color, offset: Vec2::splat(offset), blur: 0.0 }
    }

    fn mix(self, other: Self, t: f32) -> Self {
        Self {
            color: mix(self.color, other.color, t),
            offset: self.offset.lerp(other.offset, t),
            blur: self.blur + (other.blur - self.blur) * t,
        }
    }
}

impl From<Shadow> for BoxShadow {
    fn from(s: Shadow) -> Self {
        if s.color.is_fully_transparent() {
            return BoxShadow(Vec::new());
        }
        BoxShadow::new(s.color, px(s.offset.x), px(s.offset.y), px(0), px(s.blur))
    }
}

/// One kind of thing the menus are made of.
///
/// Every part that is drawn has this as a component, so a game can add to
/// parts what a [`Theme`] can't describe, such as a picture behind the
/// buttons:
///
/// ```no_run
/// # use soapbox::prelude::*;
/// use soapbox::client::MenuPart;
///
/// fn wood(
///     part: On<Add<MenuPart>>,
///     parts: Query<&MenuPart>,
///     assets: Res<AssetServer>,
///     mut commands: Commands,
/// ) {
///     if parts.get(part.entity).is_ok_and(|p| *p == MenuPart::Item) {
///         commands.entity(part.entity).insert(ImageNode::new(assets.load("wood.png")));
///     }
/// }
/// # fn add(app: &mut App) {
/// app.add_observer(wood);
/// # }
/// ```
///
/// The menus keep setting a part's colours, border, shadow and transform
/// from the theme, so change those with [`Theme::restyle`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MenuPart {
    /// Everything behind and around a page.
    Page,
    /// The game's name on the main menu. Long names are drawn smaller.
    GameTitle,
    /// The heading of a page.
    Title,
    /// A button of the main or pause menu.
    Item,
    /// A small link on the main menu.
    Link,
    /// The name of a tab.
    Tab,
    /// A setting, or a line of a [`LivePage`](super::LivePage).
    Row,
    /// A large card to choose; see [`Line::card`](super::Line::card).
    Card,
    /// The label over the edge of the chosen card.
    Tag,
    /// A small choice; see [`Line::choice`](super::Line::choice).
    Choice,
    /// The button that goes back.
    Back,
    /// Any other button at the bottom of a page.
    Button,
    /// The button that a page is about, such as "Start" in a lobby.
    MainButton,
    /// A box to type in.
    Field,
    /// What shows whether a choice is chosen.
    CheckBox,
    /// The button that steps a setting down or up.
    Arrow,
    /// The bar of a slider.
    SliderBar,
    /// The handle of a slider.
    SliderHandle,
    /// A keyboard key or gamepad button in a hint. Its size depends on where it is.
    Keycap,
    /// The strip with hints at the bottom of the screen.
    Footer,
}

/// What is going on with a part, for [`Theme::restyle`].
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct PartState {
    /// The keyboard or gamepad is on it, or the mouse was moved over it.
    pub selected: bool,
    /// It is the open tab, or the chosen card or choice.
    pub open: bool,
    /// It can't be pressed.
    pub disabled: bool,
    /// It is a setting that has no effect right now. It can still be changed.
    pub inactive: bool,
    /// The colour the game gave it. Only cards have one.
    pub color: Option<Color>,
    /// Its place among its neighbours, from 0.
    pub index: usize,
}

/// How a part is drawn, after the [`Theme`] and before [`Theme::restyle`].
///
/// When a part is selected, its colours, shadow, `shift`, `scale` and `tilt`
/// ease from one style to the other. Everything else is taken from the style
/// it has when it isn't selected, so that nothing jumps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartStyle {
    /// The colour inside.
    pub fill: Color,
    /// The label.
    pub text: Color,
    /// The colour of the outline.
    pub outline: Color,
    /// Its shadow.
    pub shadow: Shadow,
    /// How far it is moved, in pixels.
    pub shift: Vec2,
    /// How large it is drawn; 1 is normal.
    pub scale: f32,
    /// How far it leans, in degrees.
    pub tilt: f32,
    /// Width of the outline, in pixels.
    pub border: f32,
    /// Corner radius, in pixels.
    pub corner: f32,
    /// Size of the label, in pixels.
    pub text_size: f32,
    /// Size of further text, in pixels.
    pub note_size: f32,
    /// Extra space between the label's letters, in pixels.
    pub letter_spacing: f32,
    /// Show the label in capitals.
    pub uppercase: bool,
    /// Room around the content.
    pub padding: UiRect,
    /// Its width.
    pub width: Val,
    /// The least it is wide.
    pub min_width: Val,
    /// Its height.
    pub height: Val,
}

impl PartStyle {
    /// Fill, outline and shadow.
    pub fn colors(&self) -> impl Bundle + use<> {
        (BackgroundColor(self.fill), BorderColor::all(self.outline), BoxShadow::from(self.shadow))
    }

    /// A node of this size and shape, with its content in the middle.
    pub fn node(&self) -> Node {
        Node {
            width: self.width,
            min_width: self.min_width,
            max_width: percent(100),
            height: self.height,
            padding: self.padding,
            border: UiRect::all(px(self.border)),
            border_radius: BorderRadius::all(px(self.corner)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            ..default()
        }
    }

    /// `label` as this part shows it.
    pub fn cased(&self, label: &str) -> String {
        if self.uppercase { label.to_uppercase() } else { label.into() }
    }

    /// The same with text and padding `by` times as large.
    pub(super) fn sized(self, by: f32) -> Self {
        let UiRect { left, right, top, bottom } = self.padding;
        let padding = UiRect { left: left * by, right: right * by, top: top * by, bottom: bottom * by };
        Self { text_size: self.text_size * by, padding, ..self }
    }

    /// On the way to being selected: `t` = 0 is not, 1 is.
    pub(super) fn toward(self, selected: Self, t: f32) -> Self {
        Self {
            fill: mix(self.fill, selected.fill, t),
            text: mix(self.text, selected.text, t),
            outline: mix(self.outline, selected.outline, t),
            shadow: self.shadow.mix(selected.shadow, t),
            shift: self.shift.lerp(selected.shift, t),
            scale: self.scale + (selected.scale - self.scale) * t,
            tilt: self.tilt + (selected.tilt - self.tilt) * t,
            ..self
        }
    }
}

/// A change to single parts of the menus, made by [`Theme::restyle`].
#[derive(Clone)]
pub struct Restyle(Arc<dyn Fn(MenuPart, PartState, &mut PartStyle) + Send + Sync>);

impl std::fmt::Debug for Restyle {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Restyle")
    }
}

impl Theme {
    /// Change how single parts are drawn. `change` gets the style that the
    /// theme and earlier calls came up with.
    ///
    /// ```
    /// use soapbox::client::{MenuPart, Theme};
    ///
    /// let theme = Theme { corner: 0.0, ..Default::default() }.restyle(|part, state, style| match part {
    ///     // Round buttons that move aside when they are selected.
    ///     MenuPart::Item => {
    ///         style.corner = 27.0;
    ///         if state.selected {
    ///             style.shift.x = 12.0;
    ///         }
    ///     }
    ///     MenuPart::Title => style.text_size = 60.0,
    ///     _ => {}
    /// });
    /// ```
    ///
    /// `change` runs often, so it should only depend on what it is given.
    pub fn restyle(mut self, change: impl Fn(MenuPart, PartState, &mut PartStyle) + Send + Sync + 'static) -> Self {
        self.restyles.push(Restyle(Arc::new(change)));
        self
    }

    /// How a part is drawn, with everything taken into account.
    pub fn style(&self, part: MenuPart, state: PartState) -> PartStyle {
        let mut style = self.plain_style(part, state);
        for Restyle(change) in &self.restyles {
            change(part, state, &mut style);
        }
        style
    }

    fn plain_style(&self, part: MenuPart, state: PartState) -> PartStyle {
        use MenuPart as P;
        let base = PartStyle {
            fill: self.panel,
            text: self.panel_text,
            outline: if state.selected { self.focus } else { self.outline },
            shadow: self.shadow,
            shift: Vec2::ZERO,
            scale: 1.0,
            tilt: 0.0,
            border: self.border,
            corner: self.corner,
            text_size: 22.0,
            note_size: 17.0,
            letter_spacing: 0.0,
            uppercase: self.uppercase,
            padding: UiRect::ZERO,
            width: auto(),
            min_width: auto(),
            height: auto(),
        };
        let bare = PartStyle { fill: Color::NONE, text: self.text, shadow: Shadow::NONE, border: 0.0, ..base };
        let inner = PartStyle { fill: self.field, text: self.field_text, shadow: Shadow::NONE, ..base };
        let inner = PartStyle { corner: self.corner * 0.6, ..inner };
        let button = PartStyle {
            text_size: 25.0,
            padding: UiRect::horizontal(px(25)),
            min_width: px(160),
            height: px(50),
            ..base
        };
        let filled = |style: PartStyle, fill, text| PartStyle { fill, text, ..style };
        let mut style = match part {
            P::Page => PartStyle { fill: self.backdrop, ..bare },
            P::Footer => PartStyle {
                fill: self.backdrop.with_alpha(self.backdrop.alpha() * 0.85),
                text_size: 16.0,
                note_size: 13.0,
                corner: 0.0,
                uppercase: false,
                padding: UiRect::horizontal(px(40)),
                height: px(50),
                ..bare
            },
            P::GameTitle => PartStyle { text_size: 84.0, padding: UiRect::axes(px(0), px(4)), tilt: self.tilt, ..bare },
            P::Title => PartStyle { text_size: 38.0, padding: UiRect::axes(px(0), px(2)), tilt: self.tilt, ..bare },
            P::Item => {
                let item = PartStyle {
                    text_size: 28.0,
                    note_size: 13.0,
                    padding: UiRect::horizontal(px(20)),
                    min_width: px(340),
                    height: px(54),
                    ..base
                };
                if state.selected { filled(item, self.primary, self.primary_text) } else { item }
            }
            P::Link => PartStyle {
                text: if state.selected { self.text } else { self.muted },
                text_size: 14.0,
                padding: UiRect::axes(px(12), px(3)),
                border: self.border.min(2.0),
                outline: if state.selected { self.focus } else { Color::NONE },
                ..bare
            },
            P::Tab => {
                let tab = PartStyle {
                    text_size: 24.0,
                    padding: UiRect::horizontal(px(16)),
                    min_width: px(180),
                    height: px(44),
                    ..base
                };
                if state.open { filled(tab, self.secondary, self.secondary_text) } else { tab }
            }
            P::Row => {
                let row = PartStyle { padding: UiRect::horizontal(px(16)), width: px(780), height: px(42), ..base };
                if state.selected { filled(row, self.highlight, self.highlight_text) } else { row }
            }
            P::Card => {
                let fill = state.color.unwrap_or(self.panel);
                let card = PartStyle { text_size: 38.0, note_size: 20.0, width: px(330), height: px(190), ..base };
                filled(card, if state.open { fill } else { mix(fill, self.backdrop, 0.6) }, self.primary_text)
            }
            P::Tag => {
                let tag = PartStyle { text_size: 20.0, padding: UiRect::axes(px(12), px(1)), ..base };
                filled(tag, self.highlight, self.highlight_text)
            }
            P::Choice => {
                let choice = PartStyle { padding: UiRect::new(px(8), px(16), px(6), px(6)), ..base };
                if state.selected { filled(choice, self.highlight, self.highlight_text) } else { choice }
            }
            P::Back => button,
            P::Button => filled(button, self.secondary, self.secondary_text),
            P::MainButton => filled(button, self.primary, self.primary_text),
            P::Field => PartStyle {
                text_size: 17.0,
                uppercase: false,
                padding: UiRect::horizontal(px(8)),
                width: px(440),
                height: px(30),
                ..inner
            },
            P::CheckBox => PartStyle { text: self.note, text_size: 24.0, width: px(28), height: px(28), ..inner },
            P::Arrow => PartStyle { text_size: 18.0, width: px(28), height: px(28), ..inner },
            P::SliderBar => PartStyle { width: px(190), height: px(10), ..inner },
            P::SliderHandle => PartStyle { fill: self.primary, width: px(16), height: px(26), ..inner },
            P::Keycap => PartStyle { corner: 5.0, ..base },
        };
        // An outline alone is easy to miss on these.
        if state.selected && matches!(part, P::Tab | P::Card | P::Back | P::Button | P::MainButton) {
            style.scale = 1.05;
            style.fill = mix(style.fill, self.focus, 0.15);
        }
        if state.disabled {
            (style.fill, style.text) = (self.disabled, self.muted);
        } else if state.inactive {
            style.text = self.muted;
        }
        style
    }
}

/// The theme and fonts, for drawing interface in the same style as the menus.
///
/// Text uses Fira Sans with the `default-font` feature, and Bevy's default
/// font without it. To use your own, change the handles after
/// [`Game::build`](crate::Game::build). When anything in here changes, the
/// open page is drawn again:
///
/// ```no_run
/// # use soapbox::prelude::*;
/// fn autumn(mut ui: ResMut<Ui>) {
///     ui.theme.primary = Color::srgb(0.8, 0.4, 0.1);
/// }
/// ```
#[derive(Resource, Clone)]
pub struct Ui {
    /// Colours and shape.
    pub theme: Theme,
    /// Small text and labels.
    pub bold: Handle<Font>,
    /// Explanations.
    pub italic: Handle<Font>,
    /// Headings and buttons.
    pub heading: Handle<Font>,
    /// Headings and buttons when [`Theme::slanted`] is on.
    pub slanted_heading: Handle<Font>,
}

impl Ui {
    /// Bold text at `size` pixels.
    pub fn bold(&self, size: f32) -> TextFont {
        text_font(&self.bold, size)
    }
    /// Italic text at `size` pixels.
    pub fn italic(&self, size: f32) -> TextFont {
        text_font(&self.italic, size)
    }
    /// Heading text at `size` pixels.
    pub fn heading(&self, size: f32) -> TextFont {
        text_font(if self.theme.slanted { &self.slanted_heading } else { &self.heading }, size)
    }

    /// How a part of the menus is drawn when nothing is going on with it. Use
    /// it for your own interface to match: [`PartStyle::node`] is its shape,
    /// [`PartStyle::colors`] the rest.
    pub fn style(&self, part: MenuPart) -> PartStyle {
        self.theme.style(part, PartState::default())
    }

    /// One line of heading text, `size` pixels large, as on the menus' own pages.
    pub fn title(&self, parent: &mut ChildSpawnerCommands, text: &str, size: f32) {
        let style = self.style(MenuPart::Title);
        self.title_with(parent, MenuPart::Title, style.sized(size / style.text_size), text, true);
    }

    pub(super) fn title_with(
        &self,
        parent: &mut ChildSpawnerCommands,
        part: MenuPart,
        style: PartStyle,
        text: &str,
        animate: bool,
    ) {
        let entrance = if animate { self.theme.entrance } else { Entrance::None };
        parent
            .spawn((style.node(), style.colors(), part, Pop { entrance, ..Pop::new(0.0, style.tilt) }))
            .with_children(|s| {
                s.spawn((
                    Text::new(style.cased(text)),
                    self.heading(style.text_size),
                    spaced(style.letter_spacing),
                    TextColor(style.text),
                    Pickable::IGNORE,
                ));
            });
    }
}

fn text_font(handle: &Handle<Font>, size: f32) -> TextFont {
    TextFont { font: FontSource::Handle(handle.clone()), font_size: FontSize::Px(size), ..default() }
}

/// A solid shadow offset down and to the right.
pub fn hard_shadow(ink: Color, offset: f32) -> BoxShadow {
    BoxShadow::new(ink.with_alpha(0.9), px(offset), px(offset), px(0), px(0))
}

/// Rotate an interface element a little.
pub fn tilt(degrees: f32) -> UiTransform {
    UiTransform::from_rotation(Rot2::degrees(degrees))
}

/// Extra letter spacing, in pixels.
pub fn spaced(pixels: f32) -> LetterSpacing {
    LetterSpacing::Px(pixels)
}

/// Blend two colours: `t` = 0 gives `a`, 1 gives `b`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let (a, b) = (a.to_srgba(), b.to_srgba());
    let l = |x: f32, y: f32| x + (y - x) * t;
    Color::srgba(l(a.red, b.red), l(a.green, b.green), l(a.blue, b.blue), l(a.alpha, b.alpha))
}

/// Ease with overshoot: starts at 0, passes 1, settles on 1.
pub fn back_out(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0) - 1.0;
    let c = 2.2;
    1.0 + (c + 1.0) * x * x * x + c * x * x
}

impl Entrance {
    /// Scale and offset, `age` seconds after something should appear.
    pub(super) fn at(self, age: f32) -> (f32, Vec2) {
        match self {
            Self::None => (1.0, Vec2::ZERO),
            _ if age < 0.0 => (0.0, Vec2::ZERO),
            Self::Slide => (1.0, Vec2::new(-24.0 * (1.0 - (age / 0.2).min(1.0)).powi(3), 0.0)),
            Self::Pop => (back_out(age / 0.28).max(0.0), Vec2::ZERO),
        }
    }
}

/// Makes an interface element pop in after a delay and keep a fixed tilt.
/// Runs on real time, so it also works while the game is paused.
#[derive(Component)]
#[require(UiTransform::from_scale(Vec2::ZERO))]
pub struct Pop {
    /// Seconds to wait before appearing.
    pub delay: f32,
    /// Degrees to lean.
    pub tilt: f32,
    /// How it appears.
    pub entrance: Entrance,
    born: Option<f32>,
}

impl Pop {
    /// Pop up after `delay` seconds, leaning by `tilt` degrees. To appear the
    /// way the menus do, set `entrance` to the theme's.
    pub fn new(delay: f32, tilt: f32) -> Self {
        Self { delay, tilt, entrance: Entrance::Pop, born: None }
    }
}

fn animate_pop(real: Res<Time<Real>>, mut q: Query<(&mut Pop, &mut UiTransform)>) {
    let now = real.elapsed_secs();
    for (mut pop, mut t) in &mut q {
        let born = *pop.born.get_or_insert(now);
        let (scale, shift) = pop.entrance.at(now - born - pop.delay);
        // Leave an offset of the game's own alone.
        let translation = if pop.entrance == Entrance::Slide { Val2::px(shift.x, shift.y) } else { t.translation };
        t.set_if_neq(UiTransform { translation, scale: Vec2::splat(scale), rotation: Rot2::degrees(pop.tilt) });
    }
}

pub(super) struct ThemePlugin {
    pub theme: Theme,
}

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        // Now rather than at startup: the first screen is built before `Startup` runs.
        let ui = load(self.theme.clone(), &mut app.world_mut().resource_mut::<Assets<Font>>());
        app.insert_resource(ui).add_systems(Update, animate_pop);
    }
}

#[cfg(feature = "default-font")]
fn load(theme: Theme, fonts: &mut Assets<Font>) -> Ui {
    macro_rules! font {
        ($name:literal) => {
            Font::from_bytes(include_bytes!(concat!("../../assets/fonts/", $name)).to_vec())
        };
    }
    // Text that doesn't pick a font uses the default handle.
    let _ = fonts.insert(AssetId::default(), font!("FiraSans-Regular.ttf"));
    let bold = fonts.add(font!("FiraSans-Bold.ttf"));
    Ui {
        theme,
        heading: bold.clone(),
        bold,
        italic: fonts.add(font!("FiraSans-Italic.ttf")),
        slanted_heading: fonts.add(font!("FiraSans-BoldItalic.ttf")),
    }
}

#[cfg(not(feature = "default-font"))]
fn load(theme: Theme, _: &mut Assets<Font>) -> Ui {
    Ui { theme, bold: default(), italic: default(), heading: default(), slanted_heading: default() }
}
