//! Views of an inventory. Register [`views`] for the game's item type and
//! spawn [`InventoryView`] on an empty UI node. Several views can read the
//! same container. They own their children, never the contents.
//!
//! Observe [`InventoryRequest`] and queue it for FixedUpdate. Check permissions,
//! distance and equipment rules before applying it. Online, send stable
//! container IDs to the host and validate there. Local UI entity IDs belong
//! only to the current world.

mod draw;
mod input;

use crate::{
    Screen,
    client::menu_closed,
    inventory::{Inventory, InventoryError, Stackable},
};
use bevy::prelude::*;
use std::ops::Range;

/// What to show for one item. Equality and stack limits stay in the rules.
pub trait InventoryLabel: Stackable + Send + Sync + 'static {
    /// Short name on a slot.
    fn label(&self) -> &str;
    /// Heading and filter tab.
    fn category(&self) -> &str {
        ""
    }
    /// Longer explanation while pointing at this item.
    fn tooltip(&self) -> &str {
        self.label()
    }
    /// Accent on occupied slots.
    fn accent(&self) -> Color {
        Color::srgb(0.4, 0.8, 0.74)
    }
}

/// Install once per item type on the windowed app returned by Game::build.
pub fn views<T: InventoryLabel>(app: &mut App) {
    // Cargo can enable the UI for every game in a workspace. Only games that
    // register views should see inventory actions on the controls page.
    if !app.is_plugin_added::<Shortcuts>() {
        app.add_plugins(Shortcuts);
    }
    app.add_systems(Update, refresh::<T>.in_set(ViewStep::Read));
}

struct Shortcuts;

impl Plugin for Shortcuts {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, input::bindings);
    }
}

#[derive(SystemSet, Debug, Clone, Copy, Eq, PartialEq, Hash)]
enum ViewStep {
    Read,
    Input,
    Draw,
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<InventoryFocus>()
        .configure_sets(
            Update,
            (ViewStep::Read, ViewStep::Input, ViewStep::Draw).chain().run_if(in_state(Screen::Playing)),
        )
        .add_systems(
            Update,
            (|mut focus: ResMut<InventoryFocus>| {
                focus.typing = false;
                focus.pressed = None;
            })
            .in_set(ViewStep::Input)
            .run_if(not(menu_closed)),
        )
        .add_systems(Update, input::interact.in_set(ViewStep::Input).run_if(menu_closed))
        .add_systems(Update, (draw::render, draw::highlight).chain().in_set(ViewStep::Draw))
        .add_systems(OnExit(Screen::Playing), |mut focus: ResMut<InventoryFocus>| *focus = default());
}

/// How to arrange slots. A view takes its width from its UI node.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryLayout {
    /// One row with number keys and wheel selection.
    Hotbar,
    /// Rows with this many columns.
    Grid(usize),
    /// One row per slot.
    #[default]
    List,
    /// A list with a heading for each category.
    Grouped,
    /// A ring of choices. Best for small ranges.
    Radial,
}

/// A physical location, independent of sorting and filtering.
/// Each generated slot node carries this component so games can add icons or replace its children.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventorySlot {
    /// Entity holding the inventory.
    pub owner: Entity,
    /// Index in the inventory.
    pub index: usize,
}

/// Intent from a player. The game decides whether to allow it.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryRequest {
    /// Move, merge or swap the two slots.
    Move(InventorySlot, InventorySlot),
    /// Split half into the first free slot in the view's physical range.
    Split(InventorySlot, InventorySlot),
    /// Move as much as fits to another container.
    Transfer(InventorySlot, Entity),
    /// The game defines what using an item does.
    Use(InventorySlot),
}

impl InventoryRequest {
    /// Apply a move, split or transfer after the game checks access to both containers.
    /// Handle Use in the game first. It returns [`InventoryError::Incompatible`] here.
    pub fn apply<T: Stackable + Send + Sync + 'static>(
        self,
        bags: &mut Query<&mut Inventory<T>>,
    ) -> Result<(), InventoryError> {
        self.apply_inner(bags, None)
    }

    /// Stage the operation and check each resulting container before committing it.
    /// The callback receives the owner, current inventory and proposed inventory.
    /// Return false to reject the whole operation, including a partial transfer.
    /// Still check player permissions before calling this method.
    pub fn apply_filtered<T: Stackable + Send + Sync + 'static>(
        self,
        bags: &mut Query<&mut Inventory<T>>,
        accepts: impl Fn(Entity, &Inventory<T>, &Inventory<T>) -> bool,
    ) -> Result<(), InventoryError> {
        self.apply_inner(bags, Some(&accepts))
    }

    fn apply_inner<T: Stackable + Send + Sync + 'static>(
        self,
        bags: &mut Query<&mut Inventory<T>>,
        filter: Option<&dyn Fn(Entity, &Inventory<T>, &Inventory<T>) -> bool>,
    ) -> Result<(), InventoryError> {
        use InventoryError::InvalidSlot;
        use InventoryRequest::*;
        let (a, b) = match self {
            Move(a, b) | Split(a, b) => (a.owner, b.owner),
            Transfer(a, b) => (a.owner, b),
            Use(_) => return Err(InventoryError::Incompatible),
        };
        if a == b {
            let mut bag = bags.get_mut(a).map_err(|_| InvalidSlot)?;
            let change = |bag: &mut Inventory<T>| match self {
                Move(from, to) => bag.move_slot(from.index, to.index),
                Split(from, to) => {
                    let n = bag.at(from.index).ok_or(InventoryError::Empty)?.count() / 2;
                    bag.split(from.index, to.index, n)
                }
                _ => Err(InvalidSlot),
            };
            return match filter {
                Some(check) => bag.try_update(&|old: &Inventory<T>, next: &Inventory<T>| check(a, old, next), change),
                None => change(&mut bag),
            };
        }
        let [mut from, mut to] = bags.get_many_mut([a, b]).map_err(|_| InvalidSlot)?;
        let change = |from: &mut Inventory<T>, to: &mut Inventory<T>| match self {
            Move(source, target) => from.move_to(source.index, to, target.index),
            Transfer(source, _) => from.transfer_partial(source.index, to).map(|_| ()),
            _ => Err(InvalidSlot),
        };
        match filter {
            Some(check) => from.try_exchange(
                &mut to,
                &|old: &Inventory<T>, next: &Inventory<T>| check(a, old, next),
                &|old: &Inventory<T>, next: &Inventory<T>| check(b, old, next),
                change,
            ),
            None => change(&mut from, &mut to),
        }
    }
}

/// Local navigation and selection. Read this to draw game-specific feedback.
#[derive(Resource, Default)]
pub struct InventoryFocus {
    /// Current keyboard or gamepad cursor.
    pub cursor: Option<InventorySlot>,
    /// Last selected hotbar slot.
    pub hotbar: Option<InventorySlot>,
    /// First slot in a two-click move.
    pub selected: Option<InventorySlot>,
    /// A description for a game-owned tooltip or status line.
    pub tooltip: String,
    active: Option<Entity>,
    pressed: Option<InventorySlot>,
    context: Option<InventorySlot>,
    /// While true, pause gameplay shortcuts so typing only edits the filter.
    pub typing: bool,
}

#[derive(Clone, Default, PartialEq)]
struct Cell {
    index: usize,
    count: u32,
    label: String,
    category: String,
    tooltip: String,
    accent: Color,
    locked: bool,
}

/// An interactive projection. Set a range for a belt or equipment strip,
/// or pair two views with [`Self::transfer_to`] for a chest and backpack.
#[derive(Component)]
#[require(Node)]
pub struct InventoryView {
    /// Entity with an Inventory component.
    pub owner: Entity,
    /// Change this at runtime to switch layouts.
    pub layout: InventoryLayout,
    /// Physical indices shown, clipped to capacity.
    pub slots: Range<usize>,
    /// Destination for quick transfer.
    pub target: Option<Entity>,
    /// Sort labels without changing storage.
    pub alphabetical: bool,
    /// Show category tabs.
    pub tabs: bool,
    /// Selected category, or all.
    pub category: Option<String>,
    /// Case-insensitive label filter.
    pub search: String,
    /// Show a clickable search field.
    pub searchable: bool,
    /// Optional slot names in physical order, for equipment such as boots and helmets.
    pub slot_names: Vec<String>,
    /// Slot height in logical pixels.
    pub height: f32,
    /// Silently ignore input and dim this view.
    pub disabled: bool,
    /// Smaller numbers receive keyboard focus first.
    pub order: i32,
    kind: std::any::TypeId,
    cells: Vec<Cell>,
}

impl InventoryView {
    /// Read the given container using the registered item type.
    pub fn new<T: InventoryLabel>(owner: Entity, layout: InventoryLayout) -> Self {
        Self {
            owner,
            layout,
            slots: 0..usize::MAX,
            target: None,
            alphabetical: false,
            tabs: false,
            category: None,
            search: String::new(),
            searchable: false,
            slot_names: Vec::new(),
            height: 48.,
            disabled: false,
            order: 0,
            kind: std::any::TypeId::of::<T>(),
            cells: Vec::new(),
        }
    }
    /// Restrict this view to part of the container.
    pub fn slots(mut self, slots: Range<usize>) -> Self {
        self.slots = slots;
        self
    }
    /// Enable quick transfers.
    pub fn transfer_to(mut self, target: Entity) -> Self {
        self.target = Some(target);
        self
    }
    /// Show tabs and a text filter.
    pub fn browse(mut self) -> Self {
        self.tabs = true;
        self.searchable = true;
        self
    }
    /// Physical indices in display order.
    pub fn indices(&self) -> Vec<usize> {
        let search = self.search.to_lowercase();
        let mut cells: Vec<_> = self
            .cells
            .iter()
            .filter(|c| {
                self.slots.contains(&c.index)
                    && self.category.as_ref().is_none_or(|k| &c.category == k && c.count > 0)
                    && (search.is_empty() || c.label.to_lowercase().contains(&search))
            })
            .collect();
        if self.alphabetical {
            cells.sort_by_key(|c| (c.count == 0, &c.label));
        }
        if self.layout == InventoryLayout::Grouped {
            cells.sort_by_key(|c| (c.count == 0, &c.category));
        }
        cells.iter().map(|c| c.index).collect()
    }
    fn slot(&self, index: usize) -> InventorySlot {
        InventorySlot { owner: self.owner, index }
    }
    fn columns(&self, n: usize) -> usize {
        match self.layout {
            InventoryLayout::Grid(k) => k.max(1).min(n.max(1)),
            InventoryLayout::Hotbar => n.max(1),
            _ => 1,
        }
    }
}

fn refresh<T: InventoryLabel>(bags: Query<Ref<Inventory<T>>>, mut views: Query<&mut InventoryView>) {
    for mut view in &mut views {
        if view.kind != std::any::TypeId::of::<T>() {
            continue;
        }
        let Ok(bag) = bags.get(view.owner) else {
            if !view.cells.is_empty() {
                view.cells.clear();
            }
            continue;
        };
        if !bag.is_changed() && !view.is_changed() {
            continue;
        }
        let cells = (0..bag.capacity())
            .map(|index| {
                let mut cell = Cell { index, locked: bag.locked(index), ..default() };
                if let Some(stack) = bag.at(index) {
                    let item = stack.item();
                    cell.label = item.label().into();
                    cell.category = item.category().into();
                    cell.tooltip = item.tooltip().into();
                    cell.accent = item.accent();
                    cell.count = stack.count();
                }
                cell
            })
            .collect::<Vec<_>>();
        if view.cells != cells {
            view.cells = cells;
        }
    }
}

#[derive(Component, Clone, PartialEq)]
struct Hit(Entity, Choice);

#[derive(Clone, PartialEq)]
enum Choice {
    Slot(usize),
    Sort,
    Tab(Option<String>),
    Search,
    Use,
    Split,
    Transfer,
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::{keyboard::KeyboardInput, mouse::AccumulatedMouseScroll};
    use bevy::picking::hover::Hovered;

    #[derive(Clone, PartialEq, Eq)]
    struct Thing(&'static str, &'static str);
    impl Stackable for Thing {
        fn max_stack(&self) -> u32 {
            8
        }
    }
    impl InventoryLabel for Thing {
        fn label(&self) -> &str {
            self.0
        }
        fn category(&self) -> &str {
            self.1
        }
    }

    fn setup() -> (App, Entity) {
        let mut app = App::new();
        app.add_systems(Update, refresh::<Thing>);
        let mut bag = Inventory::new(5);
        bag.insert(Thing("Tea", "Drink"), 5).unwrap();
        bag.insert(Thing("Axe", "Tool"), 1).unwrap();
        bag.insert(Thing("Milk", "Drink"), 2).unwrap();
        bag.set_locked(3, true).unwrap();
        let id = app.world_mut().spawn(bag).id();
        (app, id)
    }

    #[test]
    fn sorting_grouping_and_search_only_change_the_requested_view() {
        let (mut app, bag) = setup();
        let mut list = InventoryView::new::<Thing>(bag, InventoryLayout::Grouped);
        list.alphabetical = true;
        let id = app.world_mut().spawn(list).id();
        let hotbar = app.world_mut().spawn(InventoryView::new::<Thing>(bag, InventoryLayout::Hotbar).slots(1..3)).id();
        app.update();
        let indices = |app: &App, id| app.world().get::<InventoryView>(id).unwrap().indices();
        assert_eq!(indices(&app, id), [2, 0, 1, 3, 4]);
        assert_eq!(indices(&app, hotbar), [1, 2]);
        {
            let mut view = app.world_mut().get_mut::<InventoryView>(id).unwrap();
            view.category = Some("Drink".into());
            view.search = "TE".into();
        }
        assert_eq!(indices(&app, id), [0]);
        app.world_mut().get_mut::<Inventory<Thing>>(bag).unwrap().swap(0, 1).unwrap();
        app.update();
        assert_eq!(indices(&app, id), [1]);
        app.world_mut().despawn(bag);
        app.update();
        assert!(indices(&app, hotbar).is_empty());
    }

    #[derive(Default, Resource)]
    struct Log(Vec<InventoryRequest>);

    fn interactive(layout: InventoryLayout) -> (App, Entity, Entity) {
        let (mut app, owner) = setup();
        app.init_resource::<InventoryFocus>()
            .init_resource::<Log>()
            .init_resource::<crate::client::Controls>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseScroll>()
            .add_message::<KeyboardInput>()
            .add_observer(|e: On<InventoryRequest>, mut log: ResMut<Log>| log.0.push(*e.event()))
            .add_systems(Update, input::interact.after(refresh::<Thing>));
        let id = app
            .world_mut()
            .spawn((
                InventoryView::new::<Thing>(owner, layout),
                InheritedVisibility::VISIBLE,
                ComputedNode { size: Vec2::splat(90.), ..default() },
            ))
            .id();
        (app, owner, id)
    }

    #[test]
    fn wheel_skips_locked_slots_and_hiding_the_bar_keeps_the_selection() {
        let (mut app, owner, id) = interactive(InventoryLayout::Hotbar);
        app.world_mut().get_mut::<InventoryView>(id).unwrap().slots = 2..5;
        app.update();
        let selected = |app: &App| app.world().resource::<InventoryFocus>().hotbar.unwrap().index;
        assert_eq!(selected(&app), 2);
        app.world_mut().resource_mut::<AccumulatedMouseScroll>().delta.y = -1.;
        app.update();
        assert_eq!(selected(&app), 4);
        app.world_mut().resource_mut::<AccumulatedMouseScroll>().delta.y = 0.;
        app.world_mut().entity_mut(id).insert(InheritedVisibility::HIDDEN);
        app.update();
        assert_eq!(selected(&app), 4);
        app.world_mut().entity_mut(id).insert(InheritedVisibility::VISIBLE);
        app.update();
        assert_eq!(app.world().resource::<InventoryFocus>().cursor, Some(InventorySlot { owner, index: 4 }));
    }

    #[test]
    fn drag_and_split_request_physical_slots_without_touching_storage() {
        let (mut app, owner, id) = interactive(InventoryLayout::Grid(2));
        let a = app.world_mut().spawn((Hit(id, Choice::Slot(0)), Hovered(true))).id();
        let b = app.world_mut().spawn((Hit(id, Choice::Slot(2)), Hovered(false))).id();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.update();
        app.world_mut().entity_mut(a).insert(Hovered(false));
        app.world_mut().entity_mut(b).insert(Hovered(true));
        {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.release(MouseButton::Left);
        }
        app.update();
        {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.press(MouseButton::Right);
        }
        app.update();
        let slot = |index| InventorySlot { owner, index };
        assert_eq!(
            app.world().resource::<Log>().0,
            [InventoryRequest::Move(slot(0), slot(2)), InventoryRequest::Split(slot(2), slot(4))]
        );
        assert_eq!(app.world().get::<Inventory<Thing>>(owner).unwrap().at(2).unwrap().count(), 2);
    }
}
