//! Draws the page that `menu` says is open, and keeps it up to date.

use bevy::input::mouse::MouseWheel;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::ui_widgets::{Slider, SliderRange, SliderStep, SliderThumb, SliderValue, TrackClick, ValueChange};

use super::live::{Kind, Line, Lines};
use super::menu::{Act, DrawTitle, Focus, Menu, MenuItem, Open, PauseMode};
#[cfg(feature = "controls")]
use super::prompts::fixed_keycap;
use super::prompts::{Prompt, hint};
use super::settings::{AnyRow, RowView, SettingsPage};
use super::theme::{Entrance, MenuPart, PartState, PartStyle, Ui, spaced};
use crate::GameInfo;

const ROW_GAP: f32 = 7.0;
/// Room inside the scrolling list for shadows and the selected row's shift.
const LIST_PADDING: f32 = 12.0;
/// How far one notch of the mouse wheel scrolls.
const WHEEL_STEP: f32 = 49.0;

pub(super) struct MenuViewPlugin;

/// Where the page is drawn, in `Update`.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct DrawPage;

impl Plugin for MenuViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                draw_page.run_if(resource_changed::<Menu>.or_else(resource_changed::<Ui>)),
                (update_rows, scroll_to_selection, scroll_with_wheel).run_if(any_with_component::<RowList>),
                update_fields,
                style_focusables,
            )
                .chain()
                .in_set(DrawPage),
        );
    }
}

/// The open page's topmost entity.
#[derive(Component)]
struct PageRoot;

/// Something that can be selected, with its animation state.
#[derive(Component)]
struct Focusable {
    focus: Focus,
    /// What it was when it was drawn.
    state: PartState,
    /// Eases between 0 (not selected) and 1 (selected).
    hot: f32,
    /// Seconds to wait before appearing; `None` to just be there.
    delay: Option<f32>,
    born: Option<f32>,
}

/// Text of a [`Focusable`], recoloured along with it.
#[derive(Component)]
struct FocusLabel;

/// The scrolling list of settings rows.
#[derive(Component)]
struct RowList;
#[derive(Component)]
struct RowValue(usize);
#[derive(Component)]
struct RowNote(usize);
#[derive(Component)]
struct RowSlider(usize);
#[derive(Component)]
struct RowThumb(usize);
/// A settings row whose value has no effect right now.
#[derive(Component, PartialEq)]
struct RowInactive(bool);
#[derive(Component)]
struct HelpText;
/// What a field of a live page holds, by line.
#[derive(Component)]
struct FieldText(usize);

/// Replace the page when a different one is open.
fn draw_page(
    mut commands: Commands,
    menu: Res<Menu>,
    ui: Res<Ui>,
    game: Res<GameInfo>,
    settings: Res<SettingsPage>,
    old: Query<Entity, With<PageRoot>>,
    old_list: Query<&ScrollPosition, With<RowList>>,
    mut drawn: Local<u32>,
) {
    let same = *drawn == menu.drawn_page;
    if same && !ui.is_changed() {
        return;
    }
    *drawn = menu.drawn_page;
    // The same page in another style, or with other content, stays where it is.
    let animate = menu.animate && !same;
    let scroll = old_list.single().ok().filter(|_| !animate).cloned().unwrap_or_default();
    for e in &old {
        commands.entity(e).despawn();
    }
    let Some(page) = menu.page() else { return };
    let fill = ui.style(MenuPart::Page).fill;
    let faded = |by: f32| fill.with_alpha(fill.alpha() * by);
    let mut root = commands.spawn((
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        GlobalZIndex(50),
        PageRoot,
        MenuPart::Page,
    ));
    // Darken what's behind. On a main menu at the side, only where the text is.
    let from_side = |to: fn(Vec<ColorStop>) -> LinearGradient| {
        let stops = [(0.85, 0), (0.45, 45), (0.1, 80)];
        BackgroundGradient(vec![to(stops.map(|(by, at)| ColorStop::new(faded(by), percent(at))).to_vec()).into()])
    };
    match (page, ui.theme.main_menu) {
        (Open::Main(..), AlignItems::Start | AlignItems::FlexStart) => root.insert(from_side(LinearGradient::to_right)),
        (Open::Main(..), AlignItems::End | AlignItems::FlexEnd) => root.insert(from_side(LinearGradient::to_left)),
        (Open::Main(..) | Open::Pause(_, PauseMode::Overlay), _) => root.insert(BackgroundColor(faded(0.45))),
        _ => root.insert(BackgroundColor(faded(0.7))),
    };
    let draw = Draw { ui: &ui, animate, scroll, focus: menu.focus };
    root.with_children(|root| {
        match page {
            Open::Main(items, title) => draw.main(root, &game, items, title.as_ref()),
            Open::Pause(items, mode) => draw.pause(root, items, *mode),
            Open::Settings => draw.settings(root, &settings, menu.tab),
            Open::Live(page) => draw.live(root, &menu.lines, &page.back, page.select_last),
            Open::Page(page) => {
                root.spawn(draw.column(AlignItems::Center)).with_children(|col| {
                    draw.title(col, MenuPart::Title, &page.title, 1.0);
                    col.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: px(10),
                        margin: UiRect::vertical(px(24)),
                        ..default()
                    })
                    .with_children(|body| (page.draw)(body, &ui));
                    draw.button(col, (Focus::Back, MenuPart::Back, PartState::default(), 0.1), "Back");
                });
            }
        }
        draw.footer(root, page, &game);
    });
}

struct Draw<'a> {
    ui: &'a Ui,
    animate: bool,
    /// Where a list starts out.
    scroll: ScrollPosition,
    focus: Focus,
}

/// What can be selected, what it looks like, and when it appears.
type Start = (Focus, MenuPart, PartState, f32);

impl Draw<'_> {
    /// A page's main column: everything above the footer.
    fn column(&self, align: AlignItems) -> Node {
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            top: px(0),
            bottom: self.ui.style(MenuPart::Footer).height,
            padding: UiRect::axes(px(40), px(20)),
            flex_direction: FlexDirection::Column,
            align_items: align,
            justify_content: JustifyContent::Center,
            ..default()
        }
    }

    fn title(&self, p: &mut ChildSpawnerCommands, part: MenuPart, text: &str, size: f32) {
        self.ui.title_with(p, part, self.ui.style(part).sized(size), text, self.animate);
    }

    /// Spawn something that can be selected: hovering selects it, clicking
    /// presses it. `change` adjusts the part's own node.
    fn focusable(
        &self,
        p: &mut ChildSpawnerCommands,
        (focus, part, state, delay): Start,
        change: impl FnOnce(Node) -> Node,
        children: impl FnOnce(&mut ChildSpawnerCommands, &PartStyle),
    ) {
        let style = self.ui.theme.style(part, state);
        let hidden = if self.animate { Vec2::ZERO } else { Vec2::ONE };
        p.spawn((
            change(style.node()),
            style.colors(),
            part,
            // What was selected before a redraw doesn't have to grow again.
            Focusable {
                focus,
                state,
                hot: if !self.animate && focus == self.focus { 1.0 } else { 0.0 },
                delay: self.animate.then_some(delay),
                born: None,
            },
            UiTransform { scale: hidden, rotation: Rot2::degrees(style.tilt), ..default() },
        ))
        // Moving, not being under the pointer: a page that opens under a
        // resting mouse shouldn't take the selection from a gamepad.
        .observe(move |_: On<PointerMove>, mut menu: ResMut<Menu>| {
            if menu.focus != focus && focus != Focus::Tabs {
                menu.pending.push(Act::Focus(focus));
            }
        })
        .observe(move |click: On<PointerClick>, mut menu: ResMut<Menu>| {
            if click.button == PointerButton::Primary && focus != Focus::Tabs {
                menu.pending.push(Act::Press(focus));
            }
        })
        .with_children(|p| children(p, &style));
    }

    /// The main text of a part.
    fn label(&self, p: &mut ChildSpawnerCommands, style: &PartStyle, text: &str) {
        p.spawn((
            Text::new(style.cased(text)),
            self.ui.heading(style.text_size),
            spaced(style.letter_spacing),
            TextColor(style.text),
            FocusLabel,
            Pickable::IGNORE,
        ));
    }

    /// Why something can't be used, small.
    fn remark(&self, style: &PartStyle, text: &str, size: f32, color: Color) -> impl Bundle + use<> {
        (
            Text::new(style.cased(text)),
            self.ui.bold(size),
            spaced(if style.uppercase { 1.0 } else { 0.0 }),
            TextColor(color),
            Pickable::IGNORE,
        )
    }

    fn button(&self, p: &mut ChildSpawnerCommands, start: Start, text: &str) {
        self.focusable(p, start, |node| node, |b, style| self.label(b, style, text));
    }

    /// The scrolling list on a page.
    fn list(&self) -> impl Bundle + use<> {
        (
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(ROW_GAP),
                padding: UiRect::all(px(LIST_PADDING)),
                margin: UiRect::top(px(8)),
                max_width: percent(100),
                min_height: px(0),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            self.scroll.clone(),
            RowList,
        )
    }

    fn items(&self, col: &mut ChildSpawnerCommands, items: &[MenuItem], centred: bool) {
        for (i, item) in items.iter().enumerate() {
            let delay = 0.08 + i as f32 * 0.05;
            let state = PartState { index: i, disabled: item.why_not.is_some(), ..default() };
            if item.small {
                self.focusable(
                    col,
                    (Focus::Item(i), MenuPart::Link, state, delay),
                    |node| Node { margin: UiRect::top(px(16)), ..node },
                    |b, style| self.label(b, style, &item.label),
                );
                continue;
            }
            let node = |node| Node {
                margin: UiRect::top(px(12)),
                column_gap: px(24),
                justify_content: match (item.why_not, centred) {
                    (Some(_), _) => JustifyContent::SpaceBetween,
                    (None, true) => JustifyContent::Center,
                    (None, false) => JustifyContent::Start,
                },
                ..node
            };
            self.focusable(col, (Focus::Item(i), MenuPart::Item, state, delay), node, |b, style| {
                self.label(b, style, &item.label);
                if let Some(why) = item.why_not {
                    b.spawn(self.remark(style, why, style.note_size, self.ui.theme.muted));
                }
            });
        }
    }

    fn main(&self, root: &mut ChildSpawnerCommands, game: &GameInfo, items: &[MenuItem], title: Option<&DrawTitle>) {
        let side = self.ui.theme.main_menu;
        root.spawn(self.column(side)).with_children(|col| {
            if let Some(draw) = title {
                draw(col, self.ui);
            } else {
                // Smaller for long names, so they stay on one line.
                let fits = 1400.0 / game.title.chars().count().max(1) as f32;
                let size = fits.max(36.0) / self.ui.style(MenuPart::GameTitle).text_size;
                self.title(col, MenuPart::GameTitle, &game.title, size.min(1.0));
            }
            col.spawn((Node { height: px(24), ..default() }, Pickable::IGNORE));
            self.items(col, items, side == AlignItems::Center);
        });
    }

    fn pause(&self, root: &mut ChildSpawnerCommands, items: &[MenuItem], mode: PauseMode) {
        let overlay = mode == PauseMode::Overlay;
        root.spawn(self.column(AlignItems::Center)).with_children(|col| {
            self.title(col, MenuPart::Title, if overlay { "Game in progress" } else { "Paused" }, 1.35);
            if overlay {
                col.spawn((
                    Text::new("The game carries on while this menu is open."),
                    self.ui.italic(19.0),
                    TextColor(self.ui.theme.text),
                    Node { margin: UiRect::top(px(16)), ..default() },
                    Pickable::IGNORE,
                ));
            }
            col.spawn((Node { height: px(16), ..default() }, Pickable::IGNORE));
            self.items(col, items, true);
        });
    }

    fn settings(&self, root: &mut ChildSpawnerCommands, page: &SettingsPage, open: usize) {
        let theme = &self.ui.theme;
        root.spawn(Node { justify_content: JustifyContent::Start, ..self.column(AlignItems::Center) }).with_children(
            |col| {
                self.title(col, MenuPart::Title, "Settings", 1.0);

                col.spawn(Node {
                    column_gap: px(16),
                    row_gap: px(10),
                    margin: UiRect::top(px(20)),
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|tabs| {
                    for (i, (tab, _)) in page.tabs.iter().enumerate() {
                        let state = PartState { open: i == open, index: i, ..default() };
                        let start = (Focus::Tabs, MenuPart::Tab, state, 0.05 + i as f32 * 0.04);
                        tabs.spawn(Node::default())
                            .observe(move |click: On<PointerClick>, mut menu: ResMut<Menu>| {
                                if click.button == PointerButton::Primary {
                                    menu.pending.push(Act::SelectTab(i));
                                }
                            })
                            .with_children(|t| self.button(t, start, tab.name()));
                    }
                });

                col.spawn(self.list()).with_children(|list| {
                    for (i, row) in page.tabs.get(open).into_iter().flat_map(|(_, rows)| rows).enumerate() {
                        self.row(list, i, &**row);
                    }
                });

                col.spawn((
                    Text::new(""),
                    self.ui.italic(18.0),
                    TextColor(theme.text),
                    TextLayout::justify(Justify::Center),
                    Node {
                        margin: UiRect::top(px(4)),
                        max_width: px(780),
                        min_height: px(24),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    HelpText,
                    Pickable::IGNORE,
                ));

                col.spawn(Node { column_gap: px(22), margin: UiRect::top(px(12)), flex_shrink: 0.0, ..default() })
                    .with_children(|buttons| {
                        let state = PartState::default();
                        self.button(buttons, (Focus::Back, MenuPart::Back, state, 0.2), "Back");
                        self.button(buttons, (Focus::ResetTab, MenuPart::Button, state, 0.24), "Reset tab");
                    });
            },
        );
    }

    /// Name on the left; on the right why it's inactive, a slider if it is
    /// one, and the value between two arrows.
    fn row(&self, list: &mut ChildSpawnerCommands, i: usize, row: &dyn AnyRow) {
        let ui = self.ui;
        let state = PartState { index: i, ..default() };
        let start = (Focus::Row(i), MenuPart::Row, state, 0.08 + (i as f32 * 0.03).min(0.3));
        let node = |node: Node| Node {
            // The arrow at the end is a box itself.
            padding: UiRect { right: px(6), ..node.padding },
            justify_content: JustifyContent::SpaceBetween,
            ..node
        };
        self.focusable(list, start, node, |r, style| {
            self.label(r, style, row.label());
            r.spawn((
                Node { align_items: AlignItems::Center, column_gap: px(10), ..default() },
                Pickable { should_block_lower: false, is_hoverable: false },
            ))
            .with_children(|right| {
                right.spawn((self.remark(style, "", style.note_size * 0.77, ui.theme.note), RowNote(i)));
                if let Some(range) = row.slider() {
                    self.slider(right, i, range);
                }
                let page = row.page().is_some();
                if !page {
                    self.arrow(right, i, -1);
                }
                right.spawn((
                    Text::new(""),
                    ui.heading(style.text_size * 0.95),
                    TextColor(style.text),
                    TextLayout::justify(Justify::Center),
                    Node { width: px(if page { 226 } else { 150 }), ..default() },
                    RowValue(i),
                    FocusLabel,
                    Pickable::IGNORE,
                ));
                if !page {
                    self.arrow(right, i, 1);
                }
            });
        });
    }

    /// A clickable < or > that steps the row, without also pressing it.
    fn arrow(&self, p: &mut ChildSpawnerCommands, row: usize, dir: i32) {
        let style = self.ui.style(MenuPart::Arrow);
        p.spawn((style.node(), style.colors(), MenuPart::Arrow))
            .observe(move |mut click: On<PointerClick>, mut menu: ResMut<Menu>| {
                click.propagate(false);
                if click.button == PointerButton::Primary {
                    menu.pending.push(Act::Step(row, dir));
                }
            })
            .with_children(|a| {
                a.spawn((
                    Text::new(if dir < 0 { "<" } else { ">" }),
                    self.ui.heading(style.text_size),
                    TextColor(style.text),
                    Pickable::IGNORE,
                ));
            });
    }

    /// A bar on Bevy's own slider widget. The setting is what counts:
    /// dragging changes it, and `update_rows` then moves the handle.
    fn slider(&self, p: &mut ChildSpawnerCommands, row: usize, (lo, hi, step): (f32, f32, f32)) {
        let bar = self.ui.style(MenuPart::SliderBar);
        let handle = self.ui.style(MenuPart::SliderHandle);
        p.spawn((
            Node { width: bar.width, height: handle.height, align_items: AlignItems::Center, ..default() },
            Slider { track_click: TrackClick::Snap, ..default() },
            SliderRange::new(lo, hi),
            SliderStep(step),
            SliderValue(lo),
            RowSlider(row),
        ))
        .observe(move |change: On<ValueChange<f32>>, mut menu: ResMut<Menu>| {
            menu.pending.push(Act::SetSlider(row, change.value));
        })
        // A click on the bar is not a click on the row.
        .observe(|mut click: On<PointerClick>| click.propagate(false))
        .with_children(|s| {
            s.spawn((Node { width: percent(100), ..bar.node() }, bar.colors(), MenuPart::SliderBar, Pickable::IGNORE));
            // As far as the handle's left edge can go.
            s.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    right: handle.width,
                    height: percent(100),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|track| {
                track.spawn((
                    Node { position_type: PositionType::Absolute, ..handle.node() },
                    handle.colors(),
                    MenuPart::SliderHandle,
                    SliderThumb,
                    RowThumb(row),
                    Pickable::IGNORE,
                ));
            });
        });
    }

    /// An introduction, a list of buttons and fields, and more buttons next to "Back".
    fn live(&self, root: &mut ChildSpawnerCommands, lines: &Lines, back: &str, select_last: bool) {
        let theme = &self.ui.theme;
        root.spawn(self.column(AlignItems::Center)).with_children(|col| {
            self.title(col, MenuPart::Title, &lines.title, 1.0);
            col.spawn((Node { height: px(14), flex_shrink: 0.0, ..default() }, Pickable::IGNORE));
            for line in &lines.all[..lines.intro()] {
                col.spawn((
                    Text::new(&line.label),
                    self.ui.bold(20.0),
                    TextColor(theme.text),
                    TextLayout::justify(Justify::Center),
                    Node { margin: UiRect::top(px(8)), max_width: px(780), flex_shrink: 0.0, ..default() },
                    Pickable::IGNORE,
                ));
            }
            #[cfg(feature = "controls")]
            let columns = lines.rows().iter().map(|row| row.len() - 1).max().unwrap_or(0);
            col.spawn(self.list()).with_children(|list| {
                for (n, row) in lines.rows().into_iter().enumerate() {
                    let delay = 0.08 + (n as f32 * 0.03).min(0.3);
                    #[cfg(feature = "controls")]
                    if let [(_, control), places @ ..] = &row[..]
                        && matches!(control.kind, Kind::Control)
                    {
                        self.control(list, control, places, columns, delay);
                        continue;
                    }
                    match row[..] {
                        [(i, line)] if !line.is_choice() => self.line(list, i, line, delay),
                        _ => self.choices(list, &row, delay),
                    }
                }
            });
            let node = Node { column_gap: px(22), margin: UiRect::top(px(16)), flex_shrink: 0.0, ..default() };
            col.spawn(node).with_children(|buttons| {
                self.button(buttons, (Focus::Back, MenuPart::Back, PartState::default(), 0.2), back);
                for (i, line) in lines.all.iter().enumerate().filter(|(_, l)| l.bottom) {
                    let main = select_last && i + 1 == lines.all.len();
                    let part = if main { MenuPart::MainButton } else { MenuPart::Button };
                    let state = PartState { disabled: line.disabled, index: i, ..default() };
                    self.button(buttons, (Focus::Item(i), part, state, 0.24), &line.label);
                }
            });
        });
    }

    /// What something is called, and the keys for it.
    #[cfg(feature = "controls")]
    fn control(
        &self,
        list: &mut ChildSpawnerCommands,
        control: &Line,
        places: &[(usize, &Line)],
        columns: usize,
        delay: f32,
    ) {
        const WIDTH: Val = Val::Px(170.0);
        let ui = self.ui;
        let style = ui.style(MenuPart::Row);
        let node = Node {
            padding: UiRect { right: px(6), ..style.node().padding },
            justify_content: JustifyContent::SpaceBetween,
            flex_shrink: 0.0,
            ..style.node()
        };
        list.spawn((node, Pickable::IGNORE)).with_children(|r| {
            r.spawn((
                Text::new(style.cased(&control.label)),
                ui.heading(style.text_size),
                spaced(style.letter_spacing),
                TextColor(style.text),
                Pickable::IGNORE,
            ));
            r.spawn((
                Node { align_items: AlignItems::Center, column_gap: px(10), ..default() },
                Pickable { should_block_lower: false, is_hoverable: false },
            ))
            .with_children(|right| {
                right.spawn(self.remark(&style, &control.note, style.note_size, ui.theme.note));
                for (i, line) in places {
                    let Kind::Place { cap, waiting, .. } = &line.kind else { continue };
                    let state = PartState { open: *waiting, index: *i, ..default() };
                    let node = |node| Node {
                        width: WIDTH,
                        height: px(36),
                        padding: UiRect::ZERO,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..node
                    };
                    self.focusable(right, (Focus::Item(*i), MenuPart::Choice, state, delay), node, |b, style| {
                        if *waiting {
                            self.label(b, style, "...");
                        } else {
                            fixed_keycap(b, cap.clone(), 16.0);
                        }
                    });
                }
                // The first keys are all below each other.
                for _ in places.len()..columns {
                    right.spawn((Node { width: WIDTH, ..default() }, Pickable::IGNORE));
                }
            });
        });
    }

    /// Cards or small choices next to each other.
    fn choices(&self, list: &mut ChildSpawnerCommands, row: &[(usize, &Line)], delay: f32) {
        let ui = self.ui;
        let theme = &ui.theme;
        let cards = row.iter().any(|(_, l)| matches!(l.kind, Kind::Card { .. }));
        list.spawn((
            Node {
                column_gap: px(if cards { 44 } else { 16 }),
                margin: UiRect::vertical(px(14)),
                align_items: AlignItems::Center,
                align_self: AlignSelf::Center,
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|r| {
            for (n, (i, line)) in row.iter().enumerate() {
                let (focus, delay) = (Focus::Item(*i), delay + n as f32 * 0.05);
                match &line.kind {
                    Kind::Card { text, fill, chosen, .. } => {
                        let state = PartState { open: *chosen, color: Some(*fill), index: *i, ..default() };
                        let node = |node| Node { flex_direction: FlexDirection::Column, row_gap: px(10), ..node };
                        self.focusable(r, (focus, MenuPart::Card, state, delay), node, |card, style| {
                            self.label(card, style, &line.label);
                            card.spawn((
                                Text::new(text),
                                ui.bold(style.note_size),
                                TextColor(style.text),
                                TextLayout::justify(Justify::Center),
                                FocusLabel,
                                Pickable::IGNORE,
                            ));
                            if *chosen && !line.note.is_empty() {
                                self.tag(card, &line.note);
                            }
                        });
                    }
                    Kind::Choice { chosen, .. } => {
                        let state = PartState { open: *chosen, index: *i, ..default() };
                        let node = |node| Node { column_gap: px(10), ..node };
                        self.focusable(r, (focus, MenuPart::Choice, state, delay), node, |b, style| {
                            self.check_box(b, *chosen);
                            self.label(b, style, &line.label);
                        });
                    }
                    _ => {
                        r.spawn((
                            Text::new(ui.style(MenuPart::Choice).cased(&line.label)),
                            ui.heading(24.0),
                            TextColor(theme.text),
                            Node { margin: UiRect::right(px(8)), ..default() },
                            Pickable::IGNORE,
                        ));
                    }
                }
            }
        });
    }

    /// A label over the top edge of a card.
    fn tag(&self, card: &mut ChildSpawnerCommands, text: &str) {
        let style = self.ui.style(MenuPart::Tag);
        card.spawn((
            Node { position_type: PositionType::Absolute, top: px(-22), ..style.node() },
            style.colors(),
            MenuPart::Tag,
            Pickable::IGNORE,
        ))
        .with_children(|t| {
            t.spawn((
                Text::new(style.cased(text)),
                self.ui.heading(style.text_size),
                TextColor(style.text),
                Pickable::IGNORE,
            ));
        });
    }

    fn check_box(&self, p: &mut ChildSpawnerCommands, checked: bool) {
        let style = self.ui.theme.style(MenuPart::CheckBox, PartState { open: checked, ..default() });
        p.spawn((style.node(), style.colors(), MenuPart::CheckBox, Pickable::IGNORE)).with_children(|b| {
            match self.ui.theme.check_mark {
                _ if !checked => {}
                "" => {
                    let radius = BorderRadius::all(px(style.corner * 0.5));
                    let node = Node { width: percent(60), height: percent(60), border_radius: radius, ..default() };
                    b.spawn((node, BackgroundColor(style.text), Pickable::IGNORE));
                }
                mark => {
                    b.spawn((
                        Text::new(mark),
                        self.ui.heading(style.text_size),
                        TextColor(style.text),
                        Pickable::IGNORE,
                    ));
                }
            }
        });
    }

    fn line(&self, list: &mut ChildSpawnerCommands, i: usize, line: &Line, delay: f32) {
        let ui = self.ui;
        let between = |node| Node { justify_content: JustifyContent::SpaceBetween, ..node };
        if matches!(line.kind, Kind::Text | Kind::Heading) {
            let style = ui.style(MenuPart::Row);
            let text = if matches!(line.kind, Kind::Heading) { style.cased(&line.label) } else { line.label.clone() };
            list.spawn((between(style.node()), Pickable::IGNORE)).with_children(|r| {
                r.spawn((Text::new(text), ui.bold(18.0), TextColor(ui.theme.text), Pickable::IGNORE));
            });
            return;
        }
        let state = PartState { disabled: line.disabled, index: i, ..default() };
        self.focusable(list, (Focus::Item(i), MenuPart::Row, state, delay), between, |r, style| {
            self.label(r, style, &line.label);
            if !matches!(line.kind, Kind::Field { .. }) {
                let note = Text::new(style.cased(&line.note));
                r.spawn((note, ui.bold(style.note_size), TextColor(ui.theme.note), Pickable::IGNORE));
                return;
            }
            let field = ui.style(MenuPart::Field);
            let node = Node { justify_content: JustifyContent::Start, overflow: Overflow::clip(), ..field.node() };
            r.spawn((node, field.colors(), MenuPart::Field, Pickable::IGNORE)).with_children(|f| {
                f.spawn((
                    Text::new(""),
                    ui.bold(field.text_size),
                    TextColor(field.text),
                    TextLayout::linebreak(LineBreak::NoWrap),
                    FieldText(i),
                    Pickable::IGNORE,
                ));
            });
        });
    }

    fn footer(&self, root: &mut ChildSpawnerCommands, page: &Open, game: &GameInfo) {
        let ui = self.ui;
        let style = ui.style(MenuPart::Footer);
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(0),
                width: percent(100),
                justify_content: JustifyContent::SpaceBetween,
                ..style.node()
            },
            style.colors(),
            MenuPart::Footer,
        ))
        .with_children(|foot| {
            foot.spawn(Node { align_items: AlignItems::Center, ..default() }).with_children(|h| {
                hint(h, ui, &[Prompt::UP, Prompt::DOWN], "Move");
                if matches!(page, Open::Settings) {
                    hint(h, ui, &[Prompt::LEFT, Prompt::RIGHT], "Change");
                    hint(h, ui, &[Prompt::PREV_TAB, Prompt::NEXT_TAB], "Tab");
                } else {
                    hint(h, ui, &[Prompt::CONFIRM], "Select");
                }
                match page {
                    Open::Main(..) => {}
                    Open::Pause(..) => hint(h, ui, &[Prompt::BACK], "Resume"),
                    Open::Settings | Open::Page(_) | Open::Live(_) => hint(h, ui, &[Prompt::BACK], "Back"),
                }
                if let Open::Live(page) = page {
                    for (prompt, what) in &page.hints {
                        hint(h, ui, &[*prompt], what);
                    }
                }
            });
            let about = match game.small_print.as_str() {
                "" => format!("{} v{}", style.cased(&game.title), game.version),
                text => format!("{} v{}  ·  {text}", style.cased(&game.title), game.version),
            };
            foot.spawn((
                Text::new(about),
                ui.bold(style.note_size),
                spaced(style.letter_spacing),
                TextColor(ui.theme.muted),
                Pickable::IGNORE,
            ));
        });
    }
}

/// Keep the open tab in step with the settings: values, notes, sliders and help.
fn update_rows(
    world: &mut World,
    values: &mut QueryState<(&RowValue, &mut Text)>,
    notes: &mut QueryState<(&RowNote, &mut Text)>,
    help: &mut QueryState<&mut Text, With<HelpText>>,
    sliders: &mut QueryState<(Entity, &RowSlider, &SliderValue, &SliderRange)>,
    thumbs: &mut QueryState<(&RowThumb, &mut Node)>,
    rows: &mut QueryState<(Entity, &Focusable, Option<&RowInactive>)>,
) {
    let menu = world.resource::<Menu>();
    let row_style = world.resource::<Ui>().style(MenuPart::Row);
    let Some((_, tab)) = world.resource::<SettingsPage>().tabs.get(menu.tab) else { return };
    let views: Vec<RowView> = tab.iter().map(|r| r.view(world)).collect();
    let help_text = match menu.focus {
        Focus::Row(i) => tab.get(i).map(|r| r.help().to_string()).unwrap_or_default(),
        Focus::ResetTab => "Put everything on this tab back to its default.".into(),
        _ => String::new(),
    };

    for (value, mut text) in values.iter_mut(world) {
        if let Some(view) = views.get(value.0) {
            text.set_if_neq(Text(row_style.cased(&view.value)));
        }
    }
    for (note, mut text) in notes.iter_mut(world) {
        if let Some(view) = views.get(note.0) {
            text.set_if_neq(Text(row_style.cased(view.inactive.unwrap_or_default())));
        }
    }
    for mut text in help.iter_mut(world) {
        text.set_if_neq(Text(help_text.clone()));
    }

    let mut moved = Vec::new();
    let mut lefts = Vec::new();
    for (entity, slider, value, range) in sliders.iter(world) {
        let Some(now) = views.get(slider.0).and_then(|v| v.slider) else { continue };
        lefts.push((slider.0, percent(range.thumb_position(now) * 100.0)));
        if value.0 != now {
            moved.push((entity, SliderValue(now)));
        }
    }
    for (thumb, mut node) in thumbs.iter_mut(world) {
        if let Some(&(_, left)) = lefts.iter().find(|(i, _)| *i == thumb.0)
            && node.left != left
        {
            node.left = left;
        }
    }
    let mut greyed = Vec::new();
    for (entity, item, was) in rows.iter(world) {
        let Focus::Row(i) = item.focus else { continue };
        let now = RowInactive(views.get(i).is_some_and(|v| v.inactive.is_some()));
        if was != Some(&now) {
            greyed.push((entity, now));
        }
    }
    world.insert_batch(moved);
    world.insert_batch(greyed);
}

/// What the fields hold, with a caret in the selected one.
fn update_fields(
    menu: Res<Menu>,
    ui: Res<Ui>,
    time: Res<Time<Real>>,
    mut fields: Query<(&FieldText, &mut Text, &mut TextColor)>,
) {
    let text_color = ui.style(MenuPart::Field).text;
    for (field, mut text, mut color) in &mut fields {
        let focus = Focus::Item(field.0);
        let Some((value, hint, secret, _)) = menu.lines.field(focus) else { continue };
        let mut show = if secret { "•".repeat(value.chars().count()) } else { value.to_string() };
        let hinted = value.is_empty() && menu.focus != focus;
        if hinted {
            show = hint.into();
        } else if menu.focus == focus && time.elapsed_secs().fract() < 0.6 {
            show.push('|');
        }
        text.set_if_neq(Text(show));
        color.set_if_neq(TextColor(if hinted { ui.theme.muted } else { text_color }));
    }
}

/// Where the list has to be scrolled to for a row to be in view that is
/// `height` tall and `top` below the start of the list.
fn scroll_for(top: f32, height: f32, now: f32, view: f32) -> f32 {
    let (from, to) = (top - LIST_PADDING, top + height + LIST_PADDING);
    // The top wins if the list is shorter than a row.
    now.max(to - view).min(from)
}

/// Scroll when the selection moves out of view, but not when the player
/// scrolls away from it.
fn scroll_to_selection(
    menu: Res<Menu>,
    mut list: Query<(Entity, &ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<RowList>>,
    items: Query<(Entity, &Focusable, &ComputedNode, &UiGlobalTransform)>,
    parents: Query<&ChildOf>,
    mut last: Local<Option<(Focus, f32)>>,
) {
    let Ok((list, node, place, mut scroll)) = list.single_mut() else {
        *last = None;
        return;
    };
    let selected =
        items.iter().find(|(e, i, ..)| i.focus == menu.focus && parents.iter_ancestors(*e).any(|above| above == list));
    let Some((_, _, item, item_place)) = selected else {
        *last = None;
        return;
    };
    let scale = node.inverse_scale_factor();
    // The size also matters: it is zero until the first layout.
    let (view, height) = (node.size().y * scale, item.size().y * scale);
    if view <= 0.0 || height <= 0.0 || last.replace((menu.focus, view)) == Some((menu.focus, view)) {
        return;
    }
    let below = (item_place.translation.y - place.translation.y) * scale;
    let top = below + (view - height) / 2.0 + scroll.y;
    let y = scroll_for(top, height, scroll.y, view);
    if (scroll.y - y).abs() > 0.5 {
        scroll.y = y;
    }
}

fn scroll_with_wheel(
    mut wheel: MessageReader<MouseWheel>,
    mut list: Query<(&ComputedNode, &mut ScrollPosition), With<RowList>>,
) {
    use bevy::input::mouse::MouseScrollUnit;
    let by: f32 = wheel.read().map(|w| if w.unit == MouseScrollUnit::Line { w.y * WHEEL_STEP } else { w.y }).sum();
    let Ok((node, mut scroll)) = list.single_mut() else { return };
    if by != 0.0 {
        let hidden = (node.content_size().y - node.size().y) * node.inverse_scale_factor();
        scroll.y = (scroll.y - by).clamp(0.0, hidden.max(0.0));
    }
}

/// Animate the selection, and what appears.
fn style_focusables(
    real: Res<Time<Real>>,
    menu: Res<Menu>,
    ui: Res<Ui>,
    mut items: Query<(
        Entity,
        &mut Focusable,
        &MenuPart,
        Option<&RowInactive>,
        &mut UiTransform,
        &mut BorderColor,
        &mut BoxShadow,
        &mut BackgroundColor,
    )>,
    children: Query<&Children>,
    mut labels: Query<&mut TextColor, With<FocusLabel>>,
) {
    let theme = &ui.theme;
    let now = real.elapsed_secs();
    let ease = 1.0 - (-real.delta_secs() * 16.0).exp();
    for (entity, mut item, part, inactive, mut transform, mut border, mut shadow, mut fill) in &mut items {
        // All tabs are one stop for the keyboard. Only the open one shows it.
        let focused = item.focus == menu.focus && (*part != MenuPart::Tab || item.state.open);
        item.hot += (if focused { 1.0 } else { 0.0 } - item.hot) * ease;
        let born = *item.born.get_or_insert(now);
        let (scale, from) = match item.delay {
            Some(delay) => theme.entrance.at(now - born - delay),
            None => Entrance::None.at(0.0),
        };

        let state = PartState { inactive: inactive.is_some_and(|i| i.0), ..item.state };
        let style = theme.style(*part, state);
        let style = style.toward(theme.style(*part, PartState { selected: true, ..state }), item.hot);
        let shift = style.shift + from;
        transform.set_if_neq(UiTransform {
            translation: Val2::px(shift.x, shift.y),
            scale: Vec2::splat(style.scale * scale),
            rotation: Rot2::degrees(style.tilt),
        });
        fill.set_if_neq(BackgroundColor(style.fill));
        border.set_if_neq(BorderColor::all(style.outline));
        shadow.set_if_neq(style.shadow.into());
        for child in children.iter_descendants(entity) {
            if let Ok(mut colour) = labels.get_mut(child) {
                colour.set_if_neq(TextColor(style.text));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Theme;
    use super::*;

    #[test]
    fn scrolling_shows_the_whole_selected_row() {
        let view = 200.0;
        let show = |i: usize, now| scroll_for(LIST_PADDING + i as f32 * 49.0, 42.0, now, view);
        assert_eq!(show(0, 0.0), 0.0);
        assert_eq!(show(1, 0.0), 0.0);
        // Row 5 is below the view: scroll just far enough.
        let y = show(5, 0.0);
        assert_eq!(y, 5.0 * 49.0 + 66.0 - 200.0);
        // Moving back up one row stays put, and going to the first returns.
        assert_eq!(show(4, y), y);
        assert_eq!(show(0, y), 0.0);
    }

    /// An open main menu, drawn.
    fn app(theme: Theme) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<crate::Screen>()
            .add_message::<bevy::window::WindowFocused>()
            .add_message::<bevy::input::keyboard::KeyboardInput>()
            .add_message::<MouseWheel>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<super::super::PadNav>()
            .init_resource::<SettingsPage>()
            .insert_resource(Ui {
                theme,
                bold: default(),
                italic: default(),
                heading: default(),
                slanted_heading: default(),
            })
            .insert_resource(GameInfo {
                id: "test".into(),
                title: "Test".into(),
                version: "1".into(),
                online_version: "1".into(),
                small_print: String::new(),
            })
            .add_plugins((super::super::menu::MenuPlugin, MenuViewPlugin));
        app.update();
        app.update();
        app
    }

    fn items(app: &mut App) -> Vec<Entity> {
        let mut parts = app.world_mut().query::<(Entity, &MenuPart)>();
        parts.iter(app.world()).filter(|(_, p)| **p == MenuPart::Item).map(|(e, _)| e).collect()
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).collect()
    }

    #[test]
    fn a_new_theme_redraws_the_open_page() {
        let mut app = app(Theme::default());
        let before = items(&mut app);
        assert!(!before.is_empty() && texts(&mut app).contains(&"Settings".to_string()));
        app.update();
        assert_eq!(items(&mut app), before, "nothing changed, so nothing is drawn again");

        app.world_mut().resource_mut::<Ui>().theme = Theme { uppercase: true, corner: 9.0, ..default() };
        app.update();
        let after = items(&mut app);
        assert_eq!(after.len(), before.len());
        assert!(texts(&mut app).contains(&"SETTINGS".to_string()));
        let world = app.world();
        assert_eq!(world.get::<Node>(after[0]).unwrap().border_radius, BorderRadius::all(px(9)));
        // It is just there, instead of appearing like a page that was opened.
        assert_eq!(world.get::<UiTransform>(after[0]).unwrap().scale, Vec2::ONE);
    }

    #[test]
    fn restyling_reaches_one_part_and_its_selection() {
        let theme = Theme { entrance: Entrance::None, ..default() }.restyle(|part, state, style| {
            if part == MenuPart::Item {
                style.height = px(99);
                style.shift.x = if state.selected { 30.0 } else { 0.0 };
            }
        });
        assert_ne!(theme.style(MenuPart::Row, default()).height, px(99));
        let mut app = app(theme);
        // Long enough for the selection to have moved over.
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(500)));
        for _ in 0..5 {
            app.update();
        }
        let items = items(&mut app);
        let world = app.world();
        assert_eq!(world.get::<Node>(items[0]).unwrap().height, px(99));
        let moved = |e| match world.get::<UiTransform>(e).unwrap().translation.x {
            Val::Px(x) => x,
            other => panic!("{other:?}"),
        };
        assert!((moved(items[0]) - 30.0).abs() < 0.1 && moved(items[1]) == 0.0);
    }
}
