//! Menu pages whose lines follow the state of the game: lists that grow,
//! buttons that come and go, and text the player types.

use std::sync::Arc;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use super::menu::{Focus, Menu, Open};
#[cfg(feature = "controls")]
use super::prompts::Cap;
use super::prompts::Prompt;

type Action = Arc<dyn Fn(&mut Commands) + Send + Sync>;
type Set = Arc<dyn Fn(&mut World, String) + Send + Sync>;

/// A menu page made of lines that are worked out again every frame.
///
/// ```no_run
/// # use soapbox::prelude::*;
/// # #[derive(Resource)] struct Level { name: String, seed: u64 }
/// # let mut app = App::new();
/// app.add_menu_item(MenuItem::live("New world", LivePage::new("New world", |world| {
///     let level = world.resource::<Level>();
///     vec![
///         Line::field("Name", &level.name, |world, text| world.resource_mut::<Level>().name = text),
///         Line::button("New seed", |commands| commands.queue(|w: &mut World| w.resource_mut::<Level>().seed += 1))
///             .note(level.seed.to_string()),
///         Line::button("Create", |commands| commands.set_state(Screen::Playing)).at_bottom(),
///     ]
/// })));
/// ```
pub struct LivePage {
    pub(super) title: Box<dyn Fn(&World) -> String + Send + Sync>,
    pub(super) lines: Box<dyn Fn(&World) -> Vec<Line> + Send + Sync>,
    pub(super) back: String,
    pub(super) on_back: Option<Action>,
    pub(super) select_last: bool,
    /// More to show at the bottom of the screen: what can be pressed, and what it does.
    pub(super) hints: Vec<(Prompt, &'static str)>,
}

impl LivePage {
    /// A page with this title. `lines` looks at the game and says what is on the page.
    pub fn new(title: &str, lines: impl Fn(&World) -> Vec<Line> + Send + Sync + 'static) -> Self {
        let title = title.to_string();
        Self {
            title: Box::new(move |_| title.clone()),
            lines: Box::new(lines),
            back: "Back".into(),
            on_back: None,
            select_last: false,
            hints: Vec::new(),
        }
    }

    #[cfg(feature = "controls")]
    pub(super) fn hint(mut self, prompt: Prompt, what: &'static str) -> Self {
        self.hints.push((prompt, what));
        self
    }

    /// Work out the title, too.
    pub fn title(mut self, title: impl Fn(&World) -> String + Send + Sync + 'static) -> Self {
        self.title = Box::new(title);
        self
    }

    /// Open with the last button at the bottom selected, instead of the first line. It gets the
    /// theme's primary colour, too.
    pub fn select_last(mut self) -> Self {
        self.select_last = true;
        self
    }

    /// Change what the back button says, and what it does besides closing the page.
    pub fn on_back(mut self, label: &str, action: impl Fn(&mut Commands) + Send + Sync + 'static) -> Self {
        self.back = label.into();
        self.on_back = Some(Arc::new(action));
        self
    }
}

/// One line of a [`LivePage`].
#[derive(Clone)]
pub struct Line {
    pub(super) label: String,
    pub(super) note: String,
    pub(super) kind: Kind,
    pub(super) bottom: bool,
    pub(super) disabled: bool,
}

#[derive(Clone)]
pub(super) enum Kind {
    Text,
    Heading,
    Button(Action),
    Field {
        value: String,
        hint: String,
        secret: bool,
        set: Set,
    },
    Card {
        text: String,
        fill: Color,
        chosen: bool,
        pick: Action,
    },
    Choice {
        chosen: bool,
        pick: Action,
    },
    /// Something that the keys in the places after it do.
    #[cfg(feature = "controls")]
    Control,
    /// Where a key can go. It may be waiting for one.
    #[cfg(feature = "controls")]
    Place {
        cap: Cap,
        waiting: bool,
        pick: Action,
        clear: Action,
    },
}

/// The most characters that fit in a field.
const FIELD_LENGTH: usize = 64;

impl Line {
    fn new(label: impl Into<String>, kind: Kind) -> Self {
        Self { label: label.into(), note: String::new(), kind, bottom: false, disabled: false }
    }

    /// Text that can't be selected. At the start it is an introduction under
    /// the title.
    pub fn text(text: impl Into<String>) -> Self {
        Self::new(text, Kind::Text)
    }

    /// What the lines under it have in common.
    pub fn heading(text: impl Into<String>) -> Self {
        Self::new(text, Kind::Heading)
    }

    /// A button.
    pub fn button(label: impl Into<String>, action: impl Fn(&mut Commands) + Send + Sync + 'static) -> Self {
        Self::new(label, Kind::Button(Arc::new(action)))
    }

    /// A button that opens another page.
    pub fn page(label: impl Into<String>, page: Arc<LivePage>) -> Self {
        Self::button(label, move |commands| {
            let page = page.clone();
            commands.queue(move |world: &mut World| Menu::show(world, page));
        })
    }

    /// Something the player types. `set` gets the whole text after every
    /// change, and may correct it.
    pub fn field(
        label: impl Into<String>,
        value: impl Into<String>,
        set: impl Fn(&mut World, String) + Send + Sync + 'static,
    ) -> Self {
        let set = Arc::new(set);
        Self::new(label, Kind::Field { value: value.into(), hint: String::new(), secret: false, set })
    }

    /// One of a few things to choose from, on a large card with some text and
    /// a colour. Cards that follow each other are next to each other. `pick`
    /// runs when the player presses it or moves the selection onto it.
    ///
    /// ```no_run
    /// # use soapbox::prelude::*;
    /// #[derive(Resource, PartialEq)]
    /// struct Red(bool);
    ///
    /// LivePage::new("Pick a team", |world| {
    ///     let red = world.resource::<Red>().0;
    ///     vec![
    ///         Line::card("Red", "Attacks first.", Color::srgb(0.9, 0.2, 0.2), red, |c| c.insert_resource(Red(true))),
    ///         Line::card("Blue", "Defends.", Color::srgb(0.1, 0.3, 0.9), !red, |c| c.insert_resource(Red(false))),
    ///         Line::button("Start", |c| c.set_state(Screen::Playing)).at_bottom(),
    ///     ]
    /// })
    /// .select_last();
    /// ```
    pub fn card(
        label: impl Into<String>,
        text: impl Into<String>,
        fill: Color,
        chosen: bool,
        pick: impl Fn(&mut Commands) + Send + Sync + 'static,
    ) -> Self {
        Self::new(label, Kind::Card { text: text.into(), fill, chosen, pick: Arc::new(pick) })
    }

    /// One of a few things to choose from, with a box that is crossed for the
    /// chosen one. Ones that follow each other are next to each other, after
    /// the heading above them. Picked like a [`card`](Self::card).
    pub fn choice(
        label: impl Into<String>,
        chosen: bool,
        pick: impl Fn(&mut Commands) + Send + Sync + 'static,
    ) -> Self {
        Self::new(label, Kind::Choice { chosen, pick: Arc::new(pick) })
    }

    #[cfg(feature = "controls")]
    pub(super) fn control(label: &str, note: String) -> Self {
        Self::new(label, Kind::Control).note(note)
    }

    /// Next to the control before it. The label isn't shown, but tells places apart.
    #[cfg(feature = "controls")]
    pub(super) fn place(
        label: String,
        cap: Cap,
        waiting: bool,
        pick: impl Fn(&mut Commands) + Send + Sync + 'static,
        clear: impl Fn(&mut Commands) + Send + Sync + 'static,
    ) -> Self {
        Self::new(label, Kind::Place { cap, waiting, pick: Arc::new(pick), clear: Arc::new(clear) })
    }

    /// Small text on the right of a button, or on the edge of a card while
    /// it's the chosen one.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    /// What an empty field shows.
    pub fn hint(mut self, text: impl Into<String>) -> Self {
        if let Kind::Field { hint, .. } = &mut self.kind {
            *hint = text.into();
        }
        self
    }

    /// Show a field's text as dots, for passwords.
    pub fn secret(mut self) -> Self {
        if let Kind::Field { secret, .. } = &mut self.kind {
            *secret = true;
        }
        self
    }

    /// Put a button next to "Back", below the list.
    pub fn at_bottom(mut self) -> Self {
        self.bottom = true;
        self
    }

    /// Grey the button out while `disabled`.
    pub fn disabled_if(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[cfg_attr(not(feature = "multiplayer"), allow(dead_code))]
    pub(crate) fn is_button(&self) -> bool {
        matches!(self.kind, Kind::Button(_))
    }

    pub(super) fn is_choice(&self) -> bool {
        matches!(self.kind, Kind::Card { .. } | Kind::Choice { .. })
    }

    pub(super) fn selectable(&self) -> bool {
        #[cfg(feature = "controls")]
        if matches!(self.kind, Kind::Control) {
            return false;
        }
        !matches!(self.kind, Kind::Text | Kind::Heading)
    }

    /// Whether this goes next to the line before it.
    fn beside(&self, before: &Line) -> bool {
        #[cfg(feature = "controls")]
        if let (Kind::Control | Kind::Place { .. }, Kind::Place { .. }) = (&before.kind, &self.kind) {
            return true;
        }
        matches!(
            (&before.kind, &self.kind),
            (Kind::Card { .. }, Kind::Card { .. }) | (Kind::Choice { .. } | Kind::Heading, Kind::Choice { .. })
        )
    }

    /// Whether both look the same. What a field holds is kept up to date separately.
    fn looks_like(&self, other: &Line) -> bool {
        let kind = match (&self.kind, &other.kind) {
            (Kind::Card { text: a, fill: b, chosen: c, .. }, Kind::Card { text: x, fill: y, chosen: z, .. }) => {
                (a, b, c) == (x, y, z)
            }
            (Kind::Choice { chosen: a, .. }, Kind::Choice { chosen: b, .. }) => a == b,
            #[cfg(feature = "controls")]
            (Kind::Place { cap: a, waiting: b, .. }, Kind::Place { cap: x, waiting: y, .. }) => (a, b) == (x, y),
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        };
        kind && (&self.label, &self.note, self.bottom, self.disabled)
            == (&other.label, &other.note, other.bottom, other.disabled)
    }
}

/// The lines of the open page, if it is a live one.
#[derive(Default)]
pub(super) struct Lines {
    pub title: String,
    pub all: Vec<Line>,
}

impl Lines {
    /// How many lines at the start are the introduction.
    pub fn intro(&self) -> usize {
        self.all.iter().position(|l| !matches!(l.kind, Kind::Text)).unwrap_or(self.all.len())
    }

    /// The lines of the list between introduction and bottom, with their numbers.
    pub fn list(&self) -> impl Iterator<Item = (usize, &Line)> {
        self.all.iter().enumerate().skip(self.intro()).filter(|(_, l)| !l.bottom)
    }

    /// The same, with what is next to each other together.
    pub fn rows(&self) -> Vec<Vec<(usize, &Line)>> {
        let mut rows: Vec<Vec<(usize, &Line)>> = Vec::new();
        for (i, line) in self.list() {
            match rows.last_mut() {
                Some(row) if row.last().is_some_and(|(_, before)| line.beside(before)) => row.push((i, line)),
                _ => rows.push(vec![(i, line)]),
            }
        }
        rows
    }

    pub fn grid(&self) -> Vec<Vec<Focus>> {
        let selectable = |row: Vec<(usize, &Line)>| -> Vec<Focus> {
            row.into_iter().filter(|(_, l)| l.selectable()).map(|(i, _)| Focus::Item(i)).collect()
        };
        let mut grid: Vec<Vec<Focus>> = self.rows().into_iter().map(selectable).filter(|row| !row.is_empty()).collect();
        let bottom = self.all.iter().enumerate().filter(|(_, l)| l.bottom && l.selectable());
        grid.push(std::iter::once(Focus::Back).chain(bottom.map(|(i, _)| Focus::Item(i))).collect());
        grid
    }

    pub fn field(&self, focus: Focus) -> Option<(&str, &str, bool, &Set)> {
        let Focus::Item(i) = focus else { return None };
        match &self.all.get(i)?.kind {
            Kind::Field { value, hint, secret, set } => Some((value, hint, *secret, set)),
            _ => None,
        }
    }
}

/// Work the open page's lines out again, and have it redrawn if they look different.
pub(super) fn refresh(world: &mut World, mut last_page: Local<Option<usize>>) {
    let menu = world.resource::<Menu>();
    let Some(Open::Live(page)) = menu.page() else {
        *last_page = None;
        return;
    };
    let page = page.clone();
    let lines = Lines { title: (page.title)(world), all: (page.lines)(world) };
    let menu = world.resource::<Menu>();
    let old = &menu.lines;
    let opened = last_page.replace(Arc::as_ptr(&page) as usize) != Some(Arc::as_ptr(&page) as usize);
    let same = !opened
        && old.title == lines.title
        && old.all.len() == lines.all.len()
        && old.all.iter().zip(&lines.all).all(|(a, b)| a.looks_like(b));
    // Keep what was selected selected, even if lines were added above it.
    let mut focus = menu.focus;
    if !same
        && !opened
        && let Focus::Item(i) = focus
    {
        focus = Focus::Item(follow(&old.all, &lines.all, i));
    }
    let grid = lines.grid();
    if opened && page.select_last && focus == Focus::Item(0) {
        focus = grid.last().and_then(|row| row.last()).copied().unwrap_or(focus);
    } else if !grid.iter().flatten().any(|&f| f == focus) {
        focus = grid[0][0];
    }
    let changed = !same || focus != menu.focus;
    let mut menu = world.resource_mut::<Menu>();
    if changed {
        menu.set_changed();
    }
    // Lines hold new closures every frame, which nobody has to react to.
    let menu = menu.bypass_change_detection();
    menu.focus = focus;
    menu.lines = lines;
    if !same {
        menu.redraw(opened);
    }
}

/// Where line `i` went. Buttons that change their name, such as "Ready", stay
/// where they are, counted from the end for the ones at the bottom.
fn follow(old: &[Line], new: &[Line], i: usize) -> usize {
    let Some(line) = old.get(i) else { return i };
    let from_end = if line.bottom { (i + new.len()).checked_sub(old.len()).unwrap_or(i) } else { i };
    let same = |i: usize| new.get(i).is_some_and(|l| l.label == line.label);
    if same(from_end) { from_end } else { (0..new.len()).find(|&i| same(i)).unwrap_or(from_end) }
}

/// A field's text after these keys. `held` is whether Ctrl or Cmd was, and
/// `paste` is called if the player asked for that.
pub(super) fn typed(old: &str, keys: &[KeyboardInput], held: bool, mut paste: impl FnMut()) -> String {
    let mut text = old.to_string();
    for key in keys.iter().filter(|k| k.state == ButtonState::Pressed) {
        match &key.logical_key {
            Key::Backspace if held => text.clear(),
            Key::Backspace => {
                text.pop();
            }
            Key::Paste => paste(),
            Key::Character(c) if held => {
                if c.eq_ignore_ascii_case("v") {
                    paste();
                }
            }
            Key::Character(_) | Key::Space => text.push_str(key.text.as_deref().unwrap_or_default()),
            _ => {}
        }
    }
    fit(&text)
}

/// Only what fits on the line.
pub(super) fn fit(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(FIELD_LENGTH).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(logical_key: Key) -> KeyboardInput {
        let text = match &logical_key {
            Key::Character(c) => Some(c.clone()),
            Key::Space => Some(" ".into()),
            _ => None,
        };
        KeyboardInput {
            key_code: KeyCode::KeyA,
            logical_key,
            state: ButtonState::Pressed,
            text,
            repeat: false,
            window: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn typing_edits_the_text() {
        let c = |c: &str| key(Key::Character(c.into()));
        let type_ = |old: &str, keys: &[KeyboardInput]| typed(old, keys, false, || {});
        assert_eq!(type_("ab", &[c("C"), key(Key::Space), c("é")]), "abC é");
        assert_eq!(type_("abé", &[key(Key::Backspace)]), "ab");
        assert_eq!(type_("", &[key(Key::Backspace), key(Key::ArrowLeft)]), "");
        assert_eq!(type_("", &vec![c("x"); 100]).len(), FIELD_LENGTH);
        let mut pasted = 0;
        assert_eq!(typed("at ", &[c("v"), c("b")], true, || pasted += 1), "at ");
        assert_eq!(pasted, 1);
        assert_eq!(fit("1.2.3.4\n"), "1.2.3.4");
    }

    #[test]
    fn the_selection_follows_its_line() {
        let list = |names: &[&str], bottom: &[&str]| -> Vec<Line> {
            let names = names.iter().map(|n| Line::button(*n, |_| {}));
            names.chain(bottom.iter().map(|n| Line::button(*n, |_| {}).at_bottom())).collect()
        };
        let old = list(&["Ada", "Ben"], &["Ready"]);
        assert_eq!(follow(&old, &list(&["New", "Ada", "Ben"], &["Ready"]), 1), 2);
        assert_eq!(follow(&old, &list(&["Ada", "Ben", "Cy"], &["Not ready"]), 2), 3);
        assert_eq!(follow(&old, &list(&["Ada"], &["Ready"]), 1), 1);
    }

    #[test]
    fn choices_are_next_to_each_other() {
        let card = |name| Line::card(name, "", Color::WHITE, false, |_| {});
        let choice = |name| Line::choice(name, false, |_| {});
        let all = vec![
            Line::text("Hello"),
            card("A"),
            card("B"),
            Line::heading("Skill"),
            choice("Easy"),
            choice("Hard"),
            Line::button("Go", |_| {}),
        ];
        let lines = Lines { title: String::new(), all };
        let item = Focus::Item;
        assert_eq!(lines.grid(), [vec![item(1), item(2)], vec![item(4), item(5)], vec![item(6)], vec![Focus::Back]]);
    }

    #[test]
    fn the_bottom_row_is_next_to_back() {
        let lines = Lines {
            title: String::new(),
            all: vec![
                Line::text("Hello"),
                Line::button("A", |_| {}),
                Line::text("Heading"),
                Line::button("Go", |_| {}).at_bottom(),
                Line::button("B", |_| {}),
            ],
        };
        assert_eq!(lines.intro(), 1);
        assert_eq!(lines.list().map(|(i, _)| i).collect::<Vec<_>>(), [1, 2, 4]);
        assert_eq!(lines.grid(), [vec![Focus::Item(1)], vec![Focus::Item(4)], vec![Focus::Back, Focus::Item(3)]]);
    }
}
