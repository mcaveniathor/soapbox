use super::*;
use crate::client::Ui;
use bevy::picking::hover::Hovered;

fn label(text: impl Into<String>, ui: &Ui, size: f32, color: Color) -> impl Bundle {
    (Text::new(text), ui.bold(size), TextColor(color), Pickable::IGNORE)
}

fn button(p: &mut ChildSpawnerCommands, hit: Hit, text: &str, active: bool, ui: &Ui) {
    let t = &ui.theme;
    p.spawn((
        hit,
        Hovered::default(),
        Node { padding: UiRect::axes(px(10), px(6)), border_radius: BorderRadius::all(px(5)), ..default() },
        BackgroundColor(if active { t.primary } else { t.panel }),
    ))
    .with_child(label(text, ui, 14., if active { t.primary_text } else { t.panel_text }));
}

fn row() -> Node {
    Node { width: percent(100), column_gap: px(5), row_gap: px(4), flex_wrap: FlexWrap::Wrap, ..default() }
}

pub(super) fn render(
    mut commands: Commands,
    ui: Res<Ui>,
    focus: Res<InventoryFocus>,
    views: Query<(Entity, Ref<InventoryView>)>,
    mut last: Local<Option<(Entity, InventorySlot)>>,
    mut editing: Local<Option<Entity>>,
) {
    let context = focus.active.zip(focus.context);
    let typing = focus.active.filter(|_| focus.typing);
    for (id, v) in &views {
        if !v.is_changed() && !ui.is_changed() && *last == context && *editing == typing {
            continue;
        }
        let indices = v.indices();
        let columns = v.columns(indices.len());
        let t = &ui.theme;
        commands.entity(id).despawn_children().with_children(|root| {
            root.spawn(Node {
                width: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                ..default()
            })
            .with_children(|p| {
                if v.tabs || v.searchable {
                    p.spawn(row()).with_children(|bar| {
                        if v.tabs {
                            button(bar, Hit(id, Choice::Tab(None)), "All", v.category.is_none(), &ui);
                            let mut categories = std::collections::BTreeSet::new();
                            for cell in &v.cells {
                                if v.slots.contains(&cell.index) && !cell.category.is_empty() {
                                    categories.insert(&cell.category);
                                }
                            }
                            for name in categories {
                                button(
                                    bar,
                                    Hit(id, Choice::Tab(Some(name.clone()))),
                                    name,
                                    v.category.as_ref() == Some(name),
                                    &ui,
                                );
                            }
                        }
                        button(bar, Hit(id, Choice::Sort), "A–Z", v.alphabetical, &ui);
                        if v.searchable {
                            let search =
                                if v.search.is_empty() { "Search".to_string() } else { format!("Find: {}", v.search) };
                            button(bar, Hit(id, Choice::Search), &search, typing == Some(id), &ui);
                        }
                    });
                }
                if indices.is_empty() {
                    p.spawn(label("No matches", &ui, 15., t.muted));
                }
                if v.layout == InventoryLayout::Radial {
                    p.spawn(Node { width: percent(100), height: px(v.height * 5.), ..default() }).with_children(
                        |ring| {
                            for (i, &index) in indices.iter().enumerate() {
                                let angle = std::f32::consts::TAU * i as f32 / indices.len() as f32;
                                let node = Node {
                                    position_type: PositionType::Absolute,
                                    width: percent(24),
                                    left: percent(38. + 37. * angle.sin()),
                                    top: percent(40. - 39. * angle.cos()),
                                    ..default()
                                };
                                slot(ring, &ui, id, &v, index, index + 1, node);
                            }
                        },
                    );
                } else {
                    let mut group = None;
                    for chunk in indices.chunks(columns) {
                        let first = &v.cells[chunk[0]];
                        if v.layout == InventoryLayout::Grouped && group != Some(&first.category) {
                            group = Some(&first.category);
                            let title = if first.count == 0 { "Empty" } else { &first.category };
                            p.spawn(label(title, &ui, 14., t.muted));
                        }
                        p.spawn(Node { flex_wrap: FlexWrap::NoWrap, ..row() }).with_children(|r| {
                            for (position, &index) in chunk.iter().enumerate() {
                                slot(
                                    r,
                                    &ui,
                                    id,
                                    &v,
                                    index,
                                    if v.layout == InventoryLayout::Hotbar { (position + 1) % 10 } else { index + 1 },
                                    Node { flex_grow: 1., flex_basis: px(0), min_width: px(0), ..default() },
                                );
                            }
                            for _ in chunk.len()..columns {
                                r.spawn(Node { flex_grow: 1., flex_basis: px(0), ..default() });
                            }
                        });
                    }
                }
                if let Some((owner, s)) = context
                    && owner == id
                    && v.cells.get(s.index).is_some()
                {
                    p.spawn(row()).with_children(|bar| {
                        button(bar, Hit(id, Choice::Use), "Use", true, &ui);
                        if v.cells[s.index].count > 1 {
                            button(bar, Hit(id, Choice::Split), "Split", false, &ui);
                        }
                        if v.target.is_some() {
                            button(bar, Hit(id, Choice::Transfer), "Transfer", false, &ui);
                        }
                    });
                }
            });
        });
    }
    *last = context;
    *editing = typing;
}

fn slot(
    p: &mut ChildSpawnerCommands,
    ui: &Ui,
    id: Entity,
    v: &InventoryView,
    index: usize,
    number: usize,
    mut node: Node,
) {
    let c = &v.cells[index];
    let t = &ui.theme;
    let disabled = c.locked || v.disabled;
    node.height = px(v.height);
    node.border = UiRect::all(px(2));
    node.border_radius = BorderRadius::all(px(6));
    node.padding = UiRect::horizontal(px(8));
    node.column_gap = px(6);
    node.align_items = AlignItems::Center;
    node.overflow = Overflow::clip();
    p.spawn((
        Hit(id, Choice::Slot(index)),
        v.slot(index),
        Hovered::default(),
        node,
        BorderColor::all(t.outline),
        BackgroundColor(if disabled { t.disabled } else { t.panel }),
    ))
    .with_children(|s| {
        let name = v.slot_names.get(index).cloned().unwrap_or_else(|| format!("{number:02}"));
        s.spawn(label(name, ui, 12., t.muted));
        if c.count > 0 {
            s.spawn((
                Node { width: px(4), height: percent(45), border_radius: BorderRadius::all(px(2)), ..default() },
                BackgroundColor(c.accent),
                Pickable::IGNORE,
            ));
            s.spawn(label(&c.label, ui, 16., if disabled { t.muted } else { t.panel_text }));
        }
        if disabled || c.count > 1 {
            let qty = if disabled { "Locked".into() } else { format!("×{}", c.count) };
            s.spawn((label(qty, ui, 14., t.muted), Node { margin: UiRect::left(Val::Auto), ..default() }));
        }
    });
}

pub(super) fn highlight(
    ui: Res<Ui>,
    focus: Res<InventoryFocus>,
    views: Query<&InventoryView>,
    mut hits: Query<(&Hit, &Hovered, &mut BorderColor)>,
) {
    for (Hit(id, choice), hover, mut border) in &mut hits {
        let Choice::Slot(i) = choice else { continue };
        let Ok(v) = views.get(*id) else { continue };
        let slot = Some(v.slot(*i));
        let t = &ui.theme;
        let color = if focus.selected == slot {
            t.primary
        } else if hover.get() || (focus.active == Some(*id) && focus.cursor == slot) {
            t.focus
        } else if v.layout == InventoryLayout::Hotbar && focus.hotbar == slot {
            t.highlight
        } else {
            t.outline
        };
        border.set_if_neq(BorderColor::all(color));
    }
}
