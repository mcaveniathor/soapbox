//! Which menu is open and what the player does with it. Drawing is in
//! `menu_view`.
//!
//! Open pages are kept in a stack: the main or pause menu at the bottom,
//! then whatever was opened from it. Every press, from any device, becomes an
//! [`Act`], and [`apply_acts`] is the only place that carries them out.

use std::sync::Arc;

use bevy::clipboard::{Clipboard, ClipboardPlugin};
use bevy::input::InputSystems;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use bevy::window::WindowFocused;

use super::input::PadNav;
use super::live::{Kind, Line, Lines, LivePage, typed};
use super::settings::SettingsPage;
use super::theme::Ui;
use crate::Screen;

pub(super) struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ClipboardPlugin>() {
            app.add_plugins(ClipboardPlugin);
        }
        app.init_resource::<MenuItems>()
            .init_resource::<SettingsPage>()
            .init_resource::<Menu>()
            .init_resource::<PauseMode>()
            .add_message::<UiSound>()
            .add_systems(OnEnter(Screen::Menu), open_main)
            .add_systems(OnExit(Screen::Menu), close)
            .add_systems(OnExit(Screen::Playing), close)
            .add_systems(OnExit(Screen::Lobby), close)
            // Early, so that the frame's gameplay systems know whether a menu took the input.
            .add_systems(
                PreUpdate,
                (
                    (type_text, read_input.run_if(menu_or_playing).run_if(presses_are_for_menu))
                        .chain()
                        .in_set(MenuInput::Read),
                    apply_acts.in_set(MenuInput::Apply),
                ),
            )
            .configure_sets(
                PreUpdate,
                (MenuInput::Read, MenuInput::Apply).chain().after(InputSystems).after(super::input::read_pad_nav),
            )
            .add_systems(Update, super::live::refresh.before(super::menu_view::DrawPage));
    }
}

/// When the menu takes the player's presses, in `PreUpdate`.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum MenuInput {
    Read,
    Apply,
}

/// Something the menu did. The `audio` feature plays a sound on each.
#[derive(Message, Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiSound {
    /// The selection moved.
    Move,
    /// A button was pressed.
    Confirm,
    /// A page was closed.
    Back,
    /// A setting was changed.
    Adjust,
}

/// What pausing does. Change it while the game runs, for example to
/// [`Overlay`](PauseMode::Overlay) during an online match.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PauseMode {
    /// Stop virtual time, which `Time`, `FixedUpdate` and physics run on.
    /// The menu also opens by itself when the window loses focus.
    #[default]
    Freeze,
    /// Only show the menu; the game carries on behind it.
    Overlay,
    /// The menu can't be opened.
    Off,
}

/// The buttons on the main and pause menus, top to bottom. To add one, use
/// [`add_menu_item`](super::AppClientExt::add_menu_item) or
/// [`add_pause_item`](super::AppClientExt::add_pause_item). Edit the lists to
/// rename, reorder or remove what's there; changes show the next time the
/// page opens.
#[derive(Resource, Clone)]
pub struct MenuItems {
    /// "Play", "Settings" and "Quit", unless changed.
    pub main: Vec<MenuItem>,
    /// "Resume", "Settings" and "Quit to menu", unless changed.
    pub pause: Vec<MenuItem>,
    /// Draws the top of the main menu instead of the game's name; see
    /// [`draw_title`](super::AppClientExt::draw_title).
    pub(super) title: Option<DrawTitle>,
}

pub(super) type DrawTitle = Arc<dyn Fn(&mut ChildSpawnerCommands, &Ui) + Send + Sync>;

impl Default for MenuItems {
    fn default() -> Self {
        use MenuAction as A;
        let mut main = vec![MenuItem::new("Play", A::GoTo(Screen::Playing)), MenuItem::new("Settings", A::Settings)];
        // A browser tab can't close itself.
        if cfg!(not(target_family = "wasm")) {
            main.push(MenuItem::new("Quit", A::QuitGame));
        }
        let pause = vec![
            MenuItem::new("Resume", A::Close),
            MenuItem::new("Settings", A::Settings),
            MenuItem::new("Quit to menu", A::GoTo(Screen::Menu)),
        ];
        Self { main, pause, title: None }
    }
}

/// A button on the main or pause menu.
#[derive(Clone)]
pub struct MenuItem {
    /// The text on the button.
    pub label: String,
    /// What pressing it does.
    pub action: MenuAction,
    /// When to show it. Asked each time the page opens; always, without one.
    pub only_if: Option<Arc<dyn Fn(&World) -> bool + Send + Sync>>,
    /// Draw it as a small link, so it doesn't compete with the others.
    pub small: bool,
    unusable: Option<Unusable>,
    /// What `unusable` said when the page opened.
    pub(super) why_not: Option<&'static str>,
}

type Unusable = Arc<dyn Fn(&World) -> Option<&'static str> + Send + Sync>;

/// What a [`MenuItem`] does.
#[derive(Clone)]
pub enum MenuAction {
    /// Move to another screen, which also closes the menu.
    GoTo(Screen),
    /// Open the settings page.
    Settings,
    /// Close the menu and carry on playing. Does nothing on the main menu.
    Close,
    /// Leave the program.
    QuitGame,
    /// Open a page the game draws; see [`MenuItem::page`].
    Page(Arc<Page>),
    /// Open a page that follows the game; see [`MenuItem::live`].
    Live(Arc<LivePage>),
    /// Run the game's own code; see [`MenuItem::run`].
    Run(Arc<dyn Fn(&mut Commands) + Send + Sync>),
}

/// A page the game draws, opened from a menu.
pub struct Page {
    pub(super) title: String,
    pub(super) draw: Box<dyn Fn(&mut ChildSpawnerCommands, &Ui) + Send + Sync>,
}

impl MenuItem {
    /// A button with one of the ready-made actions.
    pub fn new(label: &str, action: MenuAction) -> Self {
        Self { label: label.into(), action, only_if: None, small: false, unusable: None, why_not: None }
    }

    /// A button that runs the game's own code. The menu stays open; change
    /// the [`Screen`] or call [`MenuCommands::close_pause_menu`] to close it.
    ///
    /// ```no_run
    /// # use soapbox::prelude::*;
    /// # fn restart_level() {}
    /// # let mut app = App::new();
    /// app.add_pause_item(MenuItem::run("Restart", |commands| {
    ///     commands.run_system_cached(restart_level);
    ///     commands.close_pause_menu();
    /// }));
    /// ```
    pub fn run(label: &str, action: impl Fn(&mut Commands) + Send + Sync + 'static) -> Self {
        Self::new(label, MenuAction::Run(Arc::new(action)))
    }

    /// A button that opens a page, such as credits or how to play. `draw`
    /// adds what goes between the title and the back button.
    ///
    /// ```no_run
    /// # use soapbox::prelude::*;
    /// # let mut app = App::new();
    /// app.add_menu_item(MenuItem::page("Credits", |page, ui| {
    ///     page.spawn((Text::new("Made by us."), ui.bold(20.0), TextColor(ui.theme.text)));
    /// }));
    /// ```
    pub fn page(label: &str, draw: impl Fn(&mut ChildSpawnerCommands, &Ui) + Send + Sync + 'static) -> Self {
        Self::new(label, MenuAction::Page(Arc::new(Page { title: label.into(), draw: Box::new(draw) })))
    }
}

impl MenuItem {
    /// A button that opens a page whose lines follow the state of the game.
    pub fn live(label: &str, page: LivePage) -> Self {
        Self::new(label, MenuAction::Live(Arc::new(page)))
    }

    /// Leave the button out while this is false. Asked each time the page opens.
    pub fn only_if(mut self, shown: impl Fn(&World) -> bool + Send + Sync + 'static) -> Self {
        self.only_if = Some(Arc::new(shown));
        self
    }

    /// Draw it as a small link, for things like legal notices.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Grey the button out, with a few words saying why, while this returns
    /// them. Asked each time the page opens.
    ///
    /// ```no_run
    /// # use soapbox::prelude::*;
    /// # #[derive(Resource)] struct Save;
    /// # let continue_game = |_: &mut Commands| {};
    /// MenuItem::run("Continue", continue_game)
    ///     .unusable_when(|world| (!world.contains_resource::<Save>()).then_some("Nothing saved"));
    /// ```
    pub fn unusable_when(mut self, why: impl Fn(&World) -> Option<&'static str> + Send + Sync + 'static) -> Self {
        self.unusable = Some(Arc::new(why));
        self
    }

    /// Do what pressing it does, for opening a page from somewhere else.
    pub fn press(&self, world: &mut World) {
        run_action(world, self.action.clone());
    }
}

fn shown(items: &[MenuItem], world: &World) -> Vec<MenuItem> {
    let shown = items.iter().filter(|i| i.only_if.as_ref().is_none_or(|shown| shown(world))).cloned();
    shown.map(|i| MenuItem { why_not: i.unusable.as_ref().and_then(|why| why(world)), ..i }).collect()
}

pub(super) fn insert_above_settings(items: &mut Vec<MenuItem>, item: MenuItem) {
    let i = items.iter().position(|i| matches!(i.action, MenuAction::Settings)).unwrap_or(items.len());
    items.insert(i, item);
}

/// An open page.
#[derive(Clone)]
pub(super) enum Open {
    Main(Vec<MenuItem>, Option<DrawTitle>),
    Pause(Vec<MenuItem>, PauseMode),
    Settings,
    Page(Arc<Page>),
    Live(Arc<LivePage>),
}

/// What is selected on the open page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Focus {
    /// A button of the main or pause menu, or a line of a live page.
    Item(usize),
    /// The row of tab names on the settings page.
    Tabs,
    /// A row of the open settings tab.
    Row(usize),
    Back,
    ResetTab,
}

/// The menus: which page is open and what is selected on it.
#[derive(Resource)]
pub struct Menu {
    /// Open pages, each with the selection to go back to.
    stack: Vec<(Open, Focus)>,
    pub(super) focus: Focus,
    /// What is on the open page, if it's a live one.
    pub(super) lines: Lines,
    pub(super) tab: usize,
    /// Goes up whenever a different page has to be drawn.
    pub(super) drawn_page: u32,
    /// Whether that page should pop in, or just appear (a tab changed).
    pub(super) animate: bool,
    pub(super) pending: Vec<Act>,
    /// A menu was open at some point this frame.
    took_input: bool,
    /// Pausing stopped virtual time, so closing has to start it again.
    froze_time: bool,
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            stack: Vec::new(),
            focus: Focus::Item(0),
            lines: Lines::default(),
            tab: 0,
            drawn_page: 0,
            animate: true,
            pending: Vec::new(),
            took_input: false,
            froze_time: false,
        }
    }
}

/// Open and close menus from systems and button actions.
/// Use [`Menu`] directly when you have the world.
pub trait MenuCommands {
    /// Open a page on top of the current one. Pass a shared page to open it again later.
    fn show_page(&mut self, page: impl Into<Arc<LivePage>>);
    /// Show a message with a back button.
    fn show_notice(&mut self, title: &str, text: impl Into<String>);
    /// Go back one page as if the player pressed Back.
    fn menu_back(&mut self);
    /// Close the pause menu and its pages. Resume time if the menu stopped it.
    fn close_pause_menu(&mut self);
    /// Open the settings page at its first tab.
    fn open_settings(&mut self);
}

impl MenuCommands for Commands<'_, '_> {
    fn show_page(&mut self, page: impl Into<Arc<LivePage>>) {
        let page = page.into();
        self.queue(move |world: &mut World| Menu::show(world, page));
    }

    fn show_notice(&mut self, title: &str, text: impl Into<String>) {
        self.show_page(notice(title, text.into()));
    }

    fn menu_back(&mut self) {
        self.queue(Menu::back);
    }

    fn close_pause_menu(&mut self) {
        self.queue(Menu::close);
    }

    fn open_settings(&mut self) {
        self.queue(Menu::settings);
    }
}

fn notice(title: &str, text: String) -> LivePage {
    LivePage::new(title, move |_| vec![Line::text(&text)])
}

impl Menu {
    /// Whether any menu is showing.
    pub fn is_open(&self) -> bool {
        !self.stack.is_empty()
    }

    /// Whether the pause menu, or a page opened from it, is showing.
    pub fn is_paused(&self) -> bool {
        matches!(self.stack.first(), Some((Open::Pause(..), _)))
    }

    /// Close the pause menu and let time run.
    pub fn close(world: &mut World) {
        if world.resource::<Menu>().is_paused() {
            close_all(world);
        }
    }

    /// Open a page on top of whatever is open.
    pub fn show(world: &mut World, page: Arc<LivePage>) {
        world.resource_mut::<Menu>().open(Open::Live(page));
    }

    /// Open a page that only says something.
    pub fn notice(world: &mut World, title: &str, text: impl Into<String>) {
        Self::show(world, Arc::new(notice(title, text.into())));
    }

    /// Close this page and everything opened from it, if it is open.
    pub fn hide(world: &mut World, page: &Arc<LivePage>) {
        let mut menu = world.resource_mut::<Menu>();
        let at = menu.stack.iter().position(|(open, _)| matches!(open, Open::Live(p) if Arc::ptr_eq(p, page)));
        if let Some(at) = at {
            menu.focus = menu.stack[at].1;
            menu.stack.truncate(at);
            menu.redraw(true);
        }
    }

    /// Close the page on top, as if the player had.
    pub fn back(world: &mut World) {
        back(world);
    }

    /// Open the settings page.
    pub fn settings(world: &mut World) {
        run_action(world, MenuAction::Settings);
    }

    /// Whether the player is typing into the open page, so that letters
    /// aren't shortcuts.
    pub fn typing(&self) -> bool {
        matches!(self.page(), Some(Open::Live(_))) && self.lines.field(self.focus).is_some()
    }

    #[cfg(feature = "controls")]
    pub(super) fn shows(&self, page: &Arc<LivePage>) -> bool {
        matches!(self.page(), Some(Open::Live(open)) if Arc::ptr_eq(open, page))
    }

    /// The selected line of a live page.
    #[cfg(feature = "controls")]
    pub(super) fn selected_line(&self) -> Option<&Line> {
        let Focus::Item(i) = self.focus else { return None };
        self.lines.all.get(i).filter(|_| matches!(self.page(), Some(Open::Live(_))))
    }

    /// Forget what the player did since the last frame.
    #[cfg(feature = "controls")]
    pub(super) fn drop_input(&mut self) {
        if !self.pending.is_empty() {
            self.pending.clear();
        }
    }

    pub(super) fn page(&self) -> Option<&Open> {
        self.stack.last().map(|(page, _)| page)
    }

    fn open(&mut self, page: Open) {
        let focus = match page {
            Open::Main(..) | Open::Pause(..) | Open::Live(_) => Focus::Item(0),
            Open::Settings => Focus::Row(0),
            Open::Page(_) => Focus::Back,
        };
        self.stack.push((page, std::mem::replace(&mut self.focus, focus)));
        self.redraw(true);
    }

    pub(super) fn redraw(&mut self, animate: bool) {
        self.drawn_page += 1;
        self.animate = animate;
    }

    /// Everything that can be selected, as rows of columns.
    fn grid(&self, settings: &SettingsPage) -> Vec<Vec<Focus>> {
        match self.page() {
            None => vec![],
            Some(Open::Main(items, _) | Open::Pause(items, _)) => {
                (0..items.len()).map(|i| vec![Focus::Item(i)]).collect()
            }
            Some(Open::Page(_)) => vec![vec![Focus::Back]],
            Some(Open::Live(_)) => self.lines.grid(),
            Some(Open::Settings) => {
                let rows = settings.tabs.get(self.tab).map_or(0, |(_, rows)| rows.len());
                let mut grid = vec![vec![Focus::Tabs]];
                grid.extend((0..rows).map(|i| vec![Focus::Row(i)]));
                grid.push(vec![Focus::Back, Focus::ResetTab]);
                grid
            }
        }
    }
}

/// Run condition: no menu is open. Put it on systems that read the player's
/// input. It also holds back the frame in which a menu closes, so the press
/// that closed it doesn't reach the game.
pub fn menu_closed(menu: Res<Menu>) -> bool {
    !menu.is_open() && !menu.took_input
}

/// Run condition: the pause menu is open. True for both
/// [`PauseMode::Freeze`] and [`PauseMode::Overlay`].
pub fn paused(menu: Res<Menu>) -> bool {
    menu.is_paused()
}

fn menu_or_playing(menu: Res<Menu>, screen: Res<State<Screen>>) -> bool {
    menu.is_open() || *screen.get() == Screen::Playing
}

/// Not while the player chooses a key for something.
fn presses_are_for_menu(#[cfg(feature = "controls")] rebinding: Option<Res<super::rebind::Rebinding>>) -> bool {
    #[cfg(feature = "controls")]
    return super::rebind::not_waiting(rebinding);
    #[cfg(not(feature = "controls"))]
    true
}

/// One thing the player did in a menu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Act {
    /// The mouse went there.
    Focus(Focus),
    /// Keys or a gamepad went there, which also picks a choice.
    Move(Focus),
    Press(Focus),
    /// Change a settings row by one step.
    Step(usize, i32),
    SetSlider(usize, f32),
    SelectTab(usize),
    /// Move this many tabs to the right.
    SwitchTab(i32),
    Back,
    /// Close every page at once.
    CloseAll,
    Pause,
}

/// The place `(dx, dy)` away from `focus`, wrapping around. Rows of different
/// lengths keep the column where they can.
fn neighbour(grid: &[Vec<Focus>], focus: Focus, dx: i32, dy: i32) -> Option<Focus> {
    let (r, c) = grid
        .iter()
        .enumerate()
        .find_map(|(r, row)| row.iter().position(|&f| f == focus).map(|c| (r, c)))
        .unwrap_or((0, 0));
    let row = grid.get((r as i32 + dy).rem_euclid(grid.len().max(1) as i32) as usize)?;
    let c = c.min(row.len() - 1) as i32;
    Some(row[(c + dx).rem_euclid(row.len() as i32) as usize])
}

fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    pad: Res<PadNav>,
    settings: Res<SettingsPage>,
    mode: Res<PauseMode>,
    mut focus_changes: MessageReader<WindowFocused>,
    mut menu: ResMut<Menu>,
) {
    let lost_focus = focus_changes.read().any(|e| !e.focused);
    let mut acts = Vec::new();
    if !menu.is_open() {
        let asked = keys.just_pressed(KeyCode::Escape) || pad.start;
        if asked || (lost_focus && *mode == PauseMode::Freeze) {
            acts.push(Act::Pause);
        }
    } else {
        // While typing, letters are text.
        let typing = menu.typing();
        let pressed = |key, letter| keys.just_pressed(key) || (!typing && keys.just_pressed(letter));
        let up = pressed(KeyCode::ArrowUp, KeyCode::KeyW) || pad.up;
        let down =
            pressed(KeyCode::ArrowDown, KeyCode::KeyS) || (typing && keys.just_pressed(KeyCode::Tab)) || pad.down;
        let left = pressed(KeyCode::ArrowLeft, KeyCode::KeyA) || pad.left;
        let right = pressed(KeyCode::ArrowRight, KeyCode::KeyD) || pad.right;
        let (dx, dy) = (right as i32 - left as i32, down as i32 - up as i32);
        match menu.focus {
            Focus::Row(i) if dx != 0 => acts.push(Act::Step(i, dx)),
            Focus::Tabs if dx != 0 => acts.push(Act::SwitchTab(dx)),
            now if (dx, dy) != (0, 0) => {
                let next = neighbour(&menu.grid(&settings), now, dx, dy);
                acts.extend(next.filter(|&f| f != now).map(Act::Move));
            }
            _ => {}
        }
        if matches!(menu.page(), Some(Open::Settings)) {
            if keys.any_just_pressed([KeyCode::KeyE, KeyCode::Tab, KeyCode::PageDown]) || pad.next_tab {
                acts.push(Act::SwitchTab(1));
            }
            if keys.any_just_pressed([KeyCode::KeyQ, KeyCode::PageUp]) || pad.prev_tab {
                acts.push(Act::SwitchTab(-1));
            }
        }
        if keys.just_pressed(KeyCode::NumpadEnter) || pressed(KeyCode::Enter, KeyCode::Space) || pad.confirm {
            acts.push(Act::Press(menu.focus));
        }
        if pressed(KeyCode::Escape, KeyCode::Backspace) || pad.back {
            acts.push(Act::Back);
        }
        if pad.start && menu.is_paused() {
            acts.push(Act::CloseAll);
        }
    }
    if !acts.is_empty() {
        menu.pending.append(&mut acts);
    }
}

/// Typing into a field of a live page.
fn type_text(
    mut pressed: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    menu: Res<Menu>,
    mut clipboard: ResMut<Clipboard>,
    mut pasting: Local<Option<bevy::clipboard::ClipboardRead>>,
    mut commands: Commands,
) {
    let pressed: Vec<KeyboardInput> = pressed.read().cloned().collect();
    let field = menu.typing().then(|| menu.lines.field(menu.focus)).flatten();
    let Some((old, _, _, set)) = field else {
        *pasting = None;
        return;
    };
    let ctrl = [KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight];
    let held = keys.any_pressed(ctrl);
    let mut asked = false;
    let mut new = typed(old, &pressed, held, || asked = true);
    if asked {
        *pasting = Some(clipboard.fetch_text());
    }
    // Some systems take a moment to answer.
    if let Some(answer) = pasting.as_mut().and_then(|p| p.poll_result()) {
        *pasting = None;
        new = super::live::fit(&(new + &answer.unwrap_or_default()));
    }
    if new != old {
        let set = set.clone();
        commands.queue(move |world: &mut World| set(world, new));
    }
}

/// Carry out everything the player did since the last frame.
fn apply_acts(world: &mut World) {
    let mut menu = world.resource_mut::<Menu>();
    let took_input = menu.is_open();
    if menu.took_input != took_input {
        menu.took_input = took_input;
    }
    if menu.pending.is_empty() {
        return;
    }
    for act in std::mem::take(&mut menu.pending) {
        // Whatever an earlier press closed can't take a later one.
        let open = world.resource::<Menu>().is_open();
        if open || act == Act::Pause {
            apply(world, act);
        }
    }
    let mut menu = world.resource_mut::<Menu>();
    menu.took_input |= menu.is_open();
}

fn apply(world: &mut World, act: Act) {
    let sound = match act {
        Act::Focus(focus) => {
            world.resource_mut::<Menu>().focus = focus;
            UiSound::Move
        }
        Act::Move(focus) => {
            world.resource_mut::<Menu>().focus = focus;
            if let Focus::Item(i) = focus {
                pick(world, i);
            }
            UiSound::Move
        }
        Act::Press(focus) => match press(world, focus) {
            Some(sound) => sound,
            None => return,
        },
        Act::Step(row, dir) => {
            with_row(world, row, |r, world| r.step(world, dir));
            UiSound::Adjust
        }
        Act::SetSlider(row, value) => {
            world.resource_mut::<Menu>().focus = Focus::Row(row);
            // Dragging sends one of these every frame: silent.
            return with_row(world, row, |r, world| r.set_slider(world, value));
        }
        Act::SelectTab(tab) => {
            select_tab(world, tab);
            UiSound::Move
        }
        Act::SwitchTab(dir) => {
            let tabs = world.resource::<SettingsPage>().tabs.len() as i32;
            let tab = (world.resource::<Menu>().tab as i32 + dir).rem_euclid(tabs) as usize;
            select_tab(world, tab);
            UiSound::Move
        }
        Act::Back => {
            if !back(world) {
                return;
            }
            UiSound::Back
        }
        Act::CloseAll => {
            close_all(world);
            UiSound::Back
        }
        Act::Pause => {
            let mode = *world.resource::<PauseMode>();
            let playing = *world.resource::<State<Screen>>().get() == Screen::Playing;
            if mode == PauseMode::Off || !playing || world.resource::<Menu>().is_open() {
                return;
            }
            let items = shown(&world.resource::<MenuItems>().pause, world);
            let mut time = world.resource_mut::<Time<Virtual>>();
            // If the game had already stopped time, it's the game's to start again.
            let freeze = mode == PauseMode::Freeze && !time.is_paused();
            if freeze {
                time.pause();
            }
            let mut menu = world.resource_mut::<Menu>();
            menu.froze_time = freeze;
            menu.open(Open::Pause(items, mode));
            UiSound::Confirm
        }
    };
    world.write_message(sound);
}

/// Open a tab, keeping the selection on the tab names if it was there.
fn select_tab(world: &mut World, tab: usize) {
    let mut menu = world.resource_mut::<Menu>();
    menu.tab = tab;
    menu.redraw(false);
    if menu.focus != Focus::Tabs {
        menu.focus = Focus::Row(0);
    }
}

fn with_row(world: &mut World, row: usize, f: impl FnOnce(&dyn super::settings::AnyRow, &mut World)) {
    let tab = world.resource::<Menu>().tab;
    let row = world.resource::<SettingsPage>().tabs.get(tab).and_then(|(_, rows)| rows.get(row)).cloned();
    if let Some(row) = row {
        f(&*row, world);
    }
}

/// Press a button or row, and say what it should sound like.
fn press(world: &mut World, focus: Focus) -> Option<UiSound> {
    world.resource_mut::<Menu>().focus = focus;
    match focus {
        Focus::Item(i) => {
            if let Some(Open::Live(_)) = world.resource::<Menu>().page() {
                return press_line(world, i);
            }
            let item = match world.resource::<Menu>().page() {
                Some(Open::Main(items, _) | Open::Pause(items, _)) => items.get(i).cloned(),
                _ => None,
            };
            let item = item?;
            if item.why_not.is_some() {
                return Some(UiSound::Back);
            }
            run_action(world, item.action);
            Some(UiSound::Confirm)
        }
        Focus::Tabs => None,
        Focus::Row(i) => {
            // A slider has no "next" value to go to.
            let mut stepped = false;
            let mut opens = None;
            with_row(world, i, |r, world| {
                opens = r.page();
                if opens.is_none() && r.slider().is_none() {
                    r.step(world, 1);
                    stepped = true;
                }
            });
            if let Some(page) = opens {
                Menu::show(world, page);
                return Some(UiSound::Confirm);
            }
            stepped.then_some(UiSound::Adjust)
        }
        Focus::Back => back(world).then_some(UiSound::Back),
        Focus::ResetTab => {
            let tab = world.resource::<Menu>().tab;
            let rows = world.resource::<SettingsPage>().tabs.get(tab).map(|(_, rows)| rows.clone());
            for row in rows.into_iter().flatten() {
                row.reset(world);
            }
            Some(UiSound::Confirm)
        }
    }
}

/// Choose line `i` of a live page, if it is one of a few to choose from.
fn pick(world: &mut World, i: usize) -> bool {
    let menu = world.resource::<Menu>();
    let line = matches!(menu.page(), Some(Open::Live(_))).then(|| menu.lines.all.get(i)).flatten();
    let Some(Kind::Card { pick, .. } | Kind::Choice { pick, .. }) = line.map(|l| l.kind.clone()) else {
        return false;
    };
    pick(&mut world.commands());
    world.flush();
    true
}

fn press_line(world: &mut World, i: usize) -> Option<UiSound> {
    let menu = world.resource::<Menu>();
    let line = menu.lines.all.get(i)?.clone();
    match line.kind {
        Kind::Button(action) if !line.disabled => {
            action(&mut world.commands());
            world.flush();
            Some(UiSound::Confirm)
        }
        #[cfg(feature = "controls")]
        Kind::Place { pick, .. } => {
            pick(&mut world.commands());
            world.flush();
            Some(UiSound::Confirm)
        }
        Kind::Card { .. } | Kind::Choice { .. } => pick(world, i).then_some(UiSound::Confirm),
        Kind::Field { .. } => {
            #[cfg(feature = "steam")]
            if world.resource::<super::ActiveDevice>().gamepad {
                crate::steam::show_keyboard(world);
                return Some(UiSound::Confirm);
            }
            // Done with this one: on to the next.
            let next = neighbour(&menu.lines.grid(), Focus::Item(i), 0, 1)?;
            world.resource_mut::<Menu>().focus = next;
            Some(UiSound::Move)
        }
        _ => None,
    }
}

fn run_action(world: &mut World, action: MenuAction) {
    match action {
        MenuAction::GoTo(screen) => {
            // Leaving the screen closes the menu (see `MenuPlugin`).
            world.resource_mut::<NextState<Screen>>().set(screen);
        }
        MenuAction::Settings => {
            let mut menu = world.resource_mut::<Menu>();
            menu.tab = 0;
            menu.open(Open::Settings);
        }
        MenuAction::Close => Menu::close(world),
        MenuAction::QuitGame => {
            world.write_message(AppExit::Success);
        }
        MenuAction::Page(page) => world.resource_mut::<Menu>().open(Open::Page(page)),
        MenuAction::Live(page) => Menu::show(world, page),
        MenuAction::Run(run) => {
            run(&mut world.commands());
            world.flush();
        }
    }
}

/// Close the top page. The main menu itself stays. Returns whether it did anything.
fn back(world: &mut World) -> bool {
    let mut menu = world.resource_mut::<Menu>();
    if let Some(Open::Live(page)) = menu.page() {
        let on_back = page.on_back.clone();
        // The page under everything else, such as the lobby, stays until its screen ends.
        if menu.stack.len() > 1 {
            let (_, focus) = menu.stack.pop().unwrap_or((Open::Settings, Focus::Back));
            menu.focus = focus;
            menu.redraw(true);
        }
        if let Some(on_back) = on_back {
            on_back(&mut world.commands());
            world.flush();
        }
        return true;
    }
    match menu.page() {
        None | Some(Open::Main(..) | Open::Live(_)) => false,
        Some(Open::Pause(..)) => {
            close_all(world);
            true
        }
        Some(Open::Settings | Open::Page(_)) => {
            if let Some((_, focus)) = menu.stack.pop() {
                menu.focus = focus;
                menu.redraw(true);
            }
            true
        }
    }
}

fn close_all(world: &mut World) {
    let mut menu = world.resource_mut::<Menu>();
    menu.stack.clear();
    menu.redraw(true);
    if std::mem::take(&mut menu.froze_time) {
        world.resource_mut::<Time<Virtual>>().unpause();
    }
}

fn open_main(world: &mut World) {
    let items = world.resource::<MenuItems>();
    let (items, title) = (shown(&items.main, world), items.title.clone());
    let mut menu = world.resource_mut::<Menu>();
    menu.stack.clear();
    menu.open(Open::Main(items, title));
}

/// Leaving the main menu, or the game.
fn close(world: &mut World) {
    close_all(world);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<Screen>()
            .add_message::<WindowFocused>()
            .add_message::<KeyboardInput>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<PadNav>()
            .add_plugins(MenuPlugin);
        app.update();
        app
    }

    /// Press a gamepad control for one frame.
    fn pad(app: &mut App, press: impl Fn(&mut PadNav)) {
        press(&mut app.world_mut().resource_mut::<PadNav>());
        app.update();
        *app.world_mut().resource_mut::<PadNav>() = PadNav::default();
    }

    fn screen(app: &App) -> Screen {
        *app.world().resource::<State<Screen>>().get()
    }

    fn frozen(app: &App) -> bool {
        app.world().resource::<Time<Virtual>>().is_paused()
    }

    fn start_playing(app: &mut App) {
        pad(app, |p| p.confirm = true);
        app.update();
        assert_eq!(screen(app), Screen::Playing);
    }

    #[test]
    fn moving_wraps_and_keeps_the_column() {
        use Focus::*;
        let grid = [vec![Tabs], vec![Row(0)], vec![Back, ResetTab]];
        assert_eq!(neighbour(&grid, Tabs, 0, -1), Some(Back));
        assert_eq!(neighbour(&grid, ResetTab, 0, 1), Some(Tabs));
        assert_eq!(neighbour(&grid, Back, 1, 0), Some(ResetTab));
        assert_eq!(neighbour(&grid, ResetTab, 1, 0), Some(Back));
        assert_eq!(neighbour(&[], Tabs, 0, 1), None);
    }

    #[test]
    fn a_gamepad_alone_can_play_pause_and_quit_to_the_menu() {
        let mut app = app();
        assert!(app.world().resource::<Menu>().is_open());
        start_playing(&mut app);
        assert!(!app.world().resource::<Menu>().is_open());

        pad(&mut app, |p| p.start = true);
        assert!(app.world().resource::<Menu>().is_paused() && frozen(&app));
        pad(&mut app, |p| p.start = true);
        assert!(!app.world().resource::<Menu>().is_open() && !frozen(&app));

        pad(&mut app, |p| p.start = true);
        pad(&mut app, |p| p.up = true); // Wraps to the last button.
        pad(&mut app, |p| p.confirm = true);
        app.update();
        assert_eq!(screen(&app), Screen::Menu);
        assert!(app.world().resource::<Menu>().is_open() && !frozen(&app));
    }

    #[test]
    fn menu_commands_keep_page_order_and_resume_play() {
        let mut app = app();
        start_playing(&mut app);
        pad(&mut app, |p| p.start = true);
        let world = app.world_mut();
        let page = Arc::new(LivePage::new("Help", |_| vec![]));
        let mut commands = world.commands();
        commands.open_settings();
        commands.show_page(page.clone());
        commands.show_notice("Saved", "Changes applied");
        world.flush();
        let Some(Open::Live(notice)) = world.resource::<Menu>().page() else { panic!("missing notice") };
        assert_eq!((notice.title)(world), "Saved");
        assert_eq!((notice.lines)(world)[0].label, "Changes applied");
        world.commands().menu_back();
        world.flush();
        assert!(matches!(world.resource::<Menu>().page(), Some(Open::Live(p)) if Arc::ptr_eq(p, &page)));
        world.commands().menu_back();
        world.flush();
        assert!(matches!(world.resource::<Menu>().page(), Some(Open::Settings)));
        assert!(world.resource::<Time<Virtual>>().is_paused());
        world.commands().close_pause_menu();
        world.flush();
        assert!(!world.resource::<Menu>().is_open());
        assert!(!frozen(&app));
    }

    #[test]
    fn going_back_returns_to_the_button_that_led_there() {
        let mut app = app();
        start_playing(&mut app);
        pad(&mut app, |p| p.start = true);
        pad(&mut app, |p| p.down = true);
        pad(&mut app, |p| p.confirm = true);
        assert!(matches!(app.world().resource::<Menu>().page(), Some(Open::Settings)));
        pad(&mut app, |p| p.back = true);
        let menu = app.world().resource::<Menu>();
        assert!(menu.is_paused() && matches!(menu.page(), Some(Open::Pause(..))));
        assert_eq!(menu.focus, Focus::Item(1));
        assert!(frozen(&app));
    }

    #[test]
    fn overlay_keeps_time_running_and_off_does_nothing() {
        let mut app = app();
        start_playing(&mut app);
        app.insert_resource(PauseMode::Overlay);
        app.world_mut().write_message(WindowFocused { window: Entity::PLACEHOLDER, focused: false });
        app.update();
        assert!(!app.world().resource::<Menu>().is_open());
        pad(&mut app, |p| p.start = true);
        assert!(app.world().resource::<Menu>().is_paused() && !frozen(&app));
        pad(&mut app, |p| p.back = true);
        app.insert_resource(PauseMode::Off);
        pad(&mut app, |p| p.start = true);
        assert!(!app.world().resource::<Menu>().is_open());
    }

    #[test]
    fn losing_the_window_pauses() {
        let mut app = app();
        start_playing(&mut app);
        app.world_mut().write_message(WindowFocused { window: Entity::PLACEHOLDER, focused: false });
        app.update();
        assert!(frozen(&app));
    }

    #[test]
    fn time_the_game_stopped_stays_stopped() {
        let mut app = app();
        start_playing(&mut app);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        pad(&mut app, |p| p.start = true);
        pad(&mut app, |p| p.back = true);
        assert!(frozen(&app));
    }

    #[test]
    fn the_press_that_closes_a_menu_does_not_reach_the_game() {
        #[derive(Resource, Default)]
        struct Frames(u32);
        let mut app = app();
        app.init_resource::<Frames>().add_systems(Update, (|mut f: ResMut<Frames>| f.0 += 1).run_if(menu_closed));
        start_playing(&mut app);
        pad(&mut app, |p| p.start = true);
        let before = app.world().resource::<Frames>().0;
        pad(&mut app, |p| p.confirm = true); // Resume
        assert!(!app.world().resource::<Menu>().is_open());
        assert_eq!(app.world().resource::<Frames>().0, before);
        app.update();
        assert_eq!(app.world().resource::<Frames>().0, before + 1);
    }

    #[test]
    fn game_buttons_go_above_settings_and_run() {
        #[derive(Resource)]
        struct Ran;
        let mut items = MenuItems::default();
        insert_above_settings(&mut items.main, MenuItem::run("Go", |c| c.insert_resource(Ran)));
        let labels: Vec<_> = items.main.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["Play", "Go", "Settings", "Quit"]);

        let mut app = app();
        run_action(app.world_mut(), items.main[1].action.clone());
        assert!(app.world().contains_resource::<Ran>());
    }
}
