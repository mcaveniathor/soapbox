use super::*;
use crate::client::{Control, Controls};
use bevy::{
    input::{keyboard::KeyboardInput, mouse::AccumulatedMouseScroll},
    picking::hover::Hovered,
};
use bevy_enhanced_input::prelude::{Action, Binding, BindingOf, InputAction};

// Register defaults for rebinding. Only the focused view reads them via Controls.
#[derive(InputAction)]
#[action_output(bool)]
struct Shortcut;

const NUMBERS: [&str; 10] = [
    "Hotbar 1",
    "Hotbar 2",
    "Hotbar 3",
    "Hotbar 4",
    "Hotbar 5",
    "Hotbar 6",
    "Hotbar 7",
    "Hotbar 8",
    "Hotbar 9",
    "Hotbar 10",
];

pub(super) fn bindings(mut commands: Commands) {
    use GamepadButton as Pad;
    use KeyCode::*;
    for (name, key, pad) in [
        ("Inventory left", ArrowLeft, Pad::DPadLeft),
        ("Inventory right", ArrowRight, Pad::DPadRight),
        ("Inventory up", ArrowUp, Pad::DPadUp),
        ("Inventory down", ArrowDown, Pad::DPadDown),
        ("Next inventory", Tab, Pad::RightTrigger),
        ("Inventory select", Enter, Pad::South),
        ("Inventory split", KeyX, Pad::West),
        ("Inventory transfer", KeyT, Pad::North),
        ("Inventory cancel", Backspace, Pad::East),
        ("Inventory use", Space, Pad::LeftTrigger),
    ] {
        let action = commands.spawn(Action::<Shortcut>::new()).id();
        commands.spawn((BindingOf(action), Binding::from(key), Control(name)));
        commands.spawn((BindingOf(action), Binding::from(pad), Control(name)));
    }
    for (name, key) in
        NUMBERS.into_iter().zip([Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0])
    {
        let action = commands.spawn(Action::<Shortcut>::new()).id();
        commands.spawn((BindingOf(action), Binding::from(key), Control(name)));
    }
}

fn cycle(indices: &[usize], current: Option<usize>, step: isize) -> Option<usize> {
    if indices.is_empty() {
        return None;
    }
    let old = current.and_then(|i| indices.iter().position(|n| *n == i)).unwrap_or(0);
    Some(indices[(old as isize + step).rem_euclid(indices.len() as isize) as usize])
}

fn act(commands: &mut Commands, f: &mut InventoryFocus, v: &InventoryView, index: usize, choice: Choice) {
    let Some(cell) = v.cells.get(index) else { return };
    if cell.locked {
        return;
    }
    let here = v.slot(index);
    f.context = None;
    let request = match choice {
        Choice::Slot(_) => {
            if let Some(from) = f.selected.take() {
                if from == here {
                    return;
                }
                InventoryRequest::Move(from, here)
            } else {
                if cell.count > 0 {
                    f.selected = Some(here);
                }
                return;
            }
        }
        Choice::Transfer if cell.count > 0 => {
            let Some(target) = v.target else { return };
            InventoryRequest::Transfer(here, target)
        }
        Choice::Split if cell.count > 1 => {
            let Some(empty) = v.cells.iter().find(|c| v.slots.contains(&c.index) && !c.locked && c.count == 0) else {
                return;
            };
            InventoryRequest::Split(here, v.slot(empty.index))
        }
        Choice::Use if cell.count > 0 => InventoryRequest::Use(here),
        _ => return,
    };
    f.selected = None;
    commands.trigger(request);
}

pub(super) fn interact(
    mut commands: Commands,
    mut focus: ResMut<InventoryFocus>,
    mut views: Query<(Entity, &mut InventoryView, &InheritedVisibility, &ComputedNode)>,
    hits: Query<(&Hit, &Hovered)>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    controls: Res<Controls>,
    scroll: Res<AccumulatedMouseScroll>,
    mut text: MessageReader<KeyboardInput>,
) {
    let f = &mut *focus;
    let mut available: Vec<_> = views
        .iter()
        .filter(|(_, v, vis, node)| !v.disabled && vis.get() && !node.is_empty())
        .map(|(id, v, _, _)| (v.order, id))
        .collect();
    available.sort_unstable();
    let valid = |id| available.iter().any(|&(_, e)| e == id);
    let Some(&(_, first)) = available.first() else {
        *f = InventoryFocus { hotbar: f.hotbar, ..default() };
        text.clear();
        return;
    };
    if !f.active.is_some_and(valid) {
        *f = InventoryFocus { active: Some(first), hotbar: f.hotbar, ..default() };
    }
    let shown = |s: InventorySlot| {
        available.iter().any(|&(_, id)| {
            let v = views.get(id).unwrap().1;
            v.owner == s.owner
                && v.slots.contains(&s.index)
                && v.cells.get(s.index).is_some_and(|c| !c.locked && c.count > 0)
        })
    };
    f.selected = f.selected.filter(|&s| shown(s));
    f.context = f.context.filter(|&s| shown(s));
    let can_drag = f.pressed.is_some_and(shown);
    let hover = hits.iter().find(|(h, over)| over.get() && valid(h.0)).map(|(h, _)| h);
    // A belt stays visible during ordinary play. Leave the gamepad and action keys to the game.
    let navigating = available.iter().any(|(_, id)| views.get(*id).unwrap().1.layout != InventoryLayout::Hotbar);
    let pressed = |name: &str| {
        if !navigating && !NUMBERS.contains(&name) {
            return false;
        }
        [false, true].into_iter().any(|pad| {
            controls.get(name, pad).any(|binding| match binding {
                Binding::Keyboard { key, .. } => keys.just_pressed(key),
                Binding::MouseButton { button, .. } => mouse.just_pressed(button),
                Binding::GamepadButton(button) => pads.iter().any(|p| p.just_pressed(button)),
                _ => false,
            })
        })
    };
    let left = mouse.just_pressed(MouseButton::Left);
    let right = mouse.just_pressed(MouseButton::Right);
    if f.typing && !left && !right {
        f.tooltip.clear();
        f.cursor = None;
        let mut v = views.get_mut(f.active.unwrap()).unwrap().1;
        for event in text.read().filter(|e| e.state.is_pressed()) {
            match event.key_code {
                KeyCode::Backspace => {
                    v.search.pop();
                }
                KeyCode::Enter => f.typing = false,
                _ => {
                    if let Some(s) = &event.text {
                        for c in s.chars().filter(|c| !c.is_control()) {
                            if v.search.chars().count() < 24 {
                                v.search.push(c);
                            }
                        }
                    }
                }
            }
        }
        return;
    }
    text.clear();
    if pressed("Inventory cancel") {
        f.selected = None;
        f.context = None;
        f.pressed = None;
        return;
    }
    let mut active = f.active.unwrap();
    let mut direct = None;
    if pressed("Next inventory") {
        let next = (available.iter().position(|&(_, id)| id == active).unwrap() + 1) % available.len();
        active = available[next].1;
        f.context = None;
    }
    let digit = NUMBERS.iter().position(|name| pressed(name));
    if (digit.is_some() || scroll.delta.y != 0.)
        && let Some(&(_, id)) =
            available.iter().find(|(_, id)| views.get(*id).unwrap().1.layout == InventoryLayout::Hotbar)
    {
        let bar = views.get(id).unwrap().1;
        let list = bar.indices();
        direct = if let Some(i) = digit {
            list.get(i).copied()
        } else {
            let enabled: Vec<_> = list.into_iter().filter(|&i| !bar.cells[i].locked).collect();
            cycle(
                &enabled,
                f.hotbar.filter(|s| s.owner == bar.owner).map(|s| s.index),
                if scroll.delta.y > 0. { -1 } else { 1 },
            )
        };
        if direct.is_some() {
            active = id;
            f.context = None;
        }
    }
    if left || right {
        f.typing = false;
        f.pressed = None;
        if let Some(Hit(id, choice)) = hover {
            active = *id;
            let mut v = views.get_mut(active).unwrap().1;
            match choice {
                Choice::Sort => {
                    v.alphabetical = !v.alphabetical;
                    f.context = None;
                }
                Choice::Tab(cat) => {
                    v.category = cat.clone();
                    f.context = None;
                    f.selected = None;
                }
                Choice::Search => {
                    f.typing = true;
                    f.context = None;
                }
                Choice::Slot(i) => {
                    direct = Some(*i);
                    f.context = None;
                    if let Some(cell) = v.cells.get(*i)
                        && !cell.locked
                    {
                        if right {
                            if cell.count > 1 {
                                act(&mut commands, f, &v, *i, Choice::Split);
                            } else if cell.count == 1 {
                                f.context = Some(v.slot(*i));
                            }
                        } else if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
                            act(&mut commands, f, &v, *i, Choice::Transfer);
                        } else {
                            f.pressed = Some(v.slot(*i));
                        }
                    }
                }
                action => {
                    if let Some(s) = f.context {
                        act(&mut commands, f, &v, s.index, action.clone());
                    }
                }
            }
        } else {
            f.selected = None;
            f.context = None;
        }
    }
    if mouse.just_pressed(MouseButton::Middle)
        && let Some(Hit(id, Choice::Slot(i))) = hover
    {
        let v = views.get(*id).unwrap().1;
        active = *id;
        direct = Some(*i);
        f.context = v.cells.get(*i).is_some_and(|c| !c.locked && c.count > 0).then_some(v.slot(*i));
    }
    if mouse.just_released(MouseButton::Left)
        && let Some(from) = f.pressed.take()
        && let Some(Hit(id, Choice::Slot(i))) = hover
    {
        active = *id;
        let v = views.get(active).unwrap().1;
        if from != v.slot(*i) {
            if can_drag {
                f.selected = Some(from);
            } else {
                return;
            }
        }
        act(&mut commands, f, v, *i, Choice::Slot(*i));
        direct = Some(*i);
    }
    let v = views.get(active).unwrap().1;
    let list: Vec<_> = v.indices().into_iter().filter(|&i| !v.cells[i].locked).collect();
    let step = if pressed("Inventory right") {
        1
    } else if pressed("Inventory left") {
        -1
    } else if pressed("Inventory down") {
        v.columns(list.len()) as isize
    } else if pressed("Inventory up") {
        -(v.columns(list.len()) as isize)
    } else {
        0
    };
    if step != 0 {
        f.context = None;
    }
    let current = if v.layout == InventoryLayout::Hotbar {
        f.hotbar.filter(|s| s.owner == v.owner)
    } else {
        f.cursor.filter(|s| f.active == Some(active) && s.owner == v.owner)
    }
    .map(|s| s.index);
    f.active = Some(active);
    f.cursor = direct.filter(|i| list.contains(i)).or_else(|| cycle(&list, current, step)).map(|i| v.slot(i));
    if let Some(s) = f.cursor {
        if v.layout == InventoryLayout::Hotbar {
            f.hotbar = Some(s);
        }
        for (name, choice) in [
            ("Inventory select", Choice::Slot(s.index)),
            ("Inventory split", Choice::Split),
            ("Inventory transfer", Choice::Transfer),
            ("Inventory use", Choice::Use),
        ] {
            if pressed(name) {
                act(&mut commands, f, v, s.index, choice);
                break;
            }
        }
    }
    let (id, index) = match hover {
        Some(Hit(id, Choice::Slot(i))) if step == 0 => (*id, Some(*i)),
        _ => (active, f.cursor.map(|s| s.index)),
    };
    f.tooltip = index.and_then(|i| views.get(id).ok()?.1.cells.get(i)).map(|c| c.tooltip.clone()).unwrap_or_default();
}
