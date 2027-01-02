//! Pack the three climbing parties' orders from one shared depot.
use Supply::*;
use soapbox::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Supply {
    Rope,
    Rations,
    Flask,
    Stove,
    Flare,
    Bandage,
    Boots,
    Map,
}

impl Stackable for Supply {
    fn max_stack(&self) -> u32 {
        match self {
            Rations | Bandage => 8,
            Flask | Flare => 4,
            _ => 1,
        }
    }
}

impl InventoryLabel for Supply {
    fn label(&self) -> &str {
        match self {
            Rope => "Rope",
            Rations => "Rations",
            Flask => "Flask",
            Stove => "Stove",
            Flare => "Flare",
            Bandage => "Bandage",
            Boots => "Boots",
            Map => "Map",
        }
    }
    fn category(&self) -> &str {
        match self {
            Rations | Flask => "Food",
            Flare | Bandage => "Rescue",
            _ => "Gear",
        }
    }
    fn accent(&self) -> Color {
        match self {
            Rations | Flask => GOLD,
            Flare | Bandage => CORAL,
            _ => MINT,
        }
    }
    fn tooltip(&self) -> &str {
        match self {
            Rope => "50 m of climbing rope",
            Rations => "One day of food per climber",
            Flask => "One litre of drinking water",
            Stove => "Compact gas stove",
            Flare => "Emergency signal",
            Bandage => "Sterile field dressing",
            Boots => "Insulated boots with crampons",
            Map => "Survey map of the north ridge",
        }
    }
}

const ORDERS: [(&str, [(Supply, u32); 3]); 3] = [
    ("Pine Pass", [(Rope, 1), (Rations, 4), (Flask, 2)]),
    ("Icefall", [(Boots, 1), (Bandage, 3), (Flare, 2)]),
    ("High Camp", [(Stove, 1), (Map, 1), (Rations, 4)]),
];

#[derive(Resource)]
struct Lodge {
    depot: Entity,
    pack: Entity,
    orders: Vec<InventoryRequest>,
    trip: usize,
    notice: String,
}

const MINT: Color = Color::srgb_u8(108, 225, 193);
const GOLD: Color = Color::srgb_u8(255, 200, 103);
const CORAL: Color = Color::srgb_u8(255, 131, 109);
const INK: Color = Color::srgb_u8(14, 29, 35);
const PAPER: Color = Color::srgb_u8(241, 242, 224);
const MUTED: Color = Color::srgb_u8(161, 184, 184);

fn main() -> AppExit {
    Game::new("outfitter", "Summit Supply", "1.0")
        .theme(Theme {
            panel: Color::srgb_u8(37, 61, 68),
            panel_text: PAPER,
            primary: MINT,
            primary_text: INK,
            outline: Color::srgb_u8(50, 79, 83),
            disabled: Color::srgb_u8(25, 44, 49),
            muted: MUTED,
            focus: GOLD,
            highlight: CORAL,
            ..default()
        })
        .build()
        .add_plugins(soapbox::inventory_ui::views::<Supply>)
        .insert_resource(ClearColor(INK))
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Camera2d);
        })
        .add_systems(OnEnter(Screen::Playing), open)
        .add_observer(|event: On<InventoryRequest>, mut lodge: ResMut<Lodge>| lodge.orders.push(*event.event()))
        .add_systems(FixedUpdate, pack.run_if(in_state(Screen::Playing)))
        .add_systems(Update, status.run_if(in_state(Screen::Playing)))
        .run()
}

fn depot() -> Inventory<Supply> {
    let mut bag = Inventory::new(12);
    for (item, n) in [(Rope, 1), (Rations, 8), (Flask, 4), (Flare, 4), (Stove, 1), (Bandage, 6), (Boots, 1), (Map, 1)] {
        bag.insert(item, n).unwrap();
    }
    bag.set_locked(11, true).unwrap();
    bag
}

#[derive(Component)]
enum Readout {
    Manifest,
    Instructions,
    Hint,
}

fn open(mut commands: Commands, ui: Res<Ui>) {
    let depot = commands.spawn((depot(), DespawnOnExit(Screen::Playing))).id();
    let pack = commands.spawn((Inventory::<Supply>::new(5), DespawnOnExit(Screen::Playing))).id();
    commands.insert_resource(Lodge { depot, pack, orders: vec![], trip: 0, notice: String::new() });
    let column =
        |width| Node { width: percent(width), flex_direction: FlexDirection::Column, row_gap: px(10), ..default() };
    let text = |s: &str, size, color| (Text::new(s), ui.bold(size), TextColor(color));
    let full = || Node { width: percent(100), ..default() };
    commands
        .spawn((
            DespawnOnExit(Screen::Playing),
            Node {
                padding: UiRect::axes(percent(5), px(24)),
                height: percent(100),
                justify_content: JustifyContent::Center,
                ..column(100.)
            },
        ))
        .with_children(|root| {
            root.spawn(text("SUMMIT SUPPLY CO.     /     DISPATCH BOARD", 15., MINT));
            root.spawn((Readout::Manifest, Text::default(), ui.heading(29.), TextColor(PAPER)));
            root.spawn((Readout::Instructions, text("", 16., MUTED)));
            root.spawn(Node { column_gap: percent(3), margin: UiRect::vertical(px(8)), ..full() }).with_children(
                |row| {
                    row.spawn(column(60.)).with_children(|col| {
                        col.spawn(text("01    /    DEPOT     ·     SLOT 12 RESERVED", 16., GOLD));
                        col.spawn((
                            full(),
                            InventoryView::new::<Supply>(depot, InventoryLayout::Grid(3)).browse().transfer_to(pack),
                        ));
                    });
                    row.spawn(column(37.)).with_children(|col| {
                        col.spawn(text("02    /    EXPEDITION PACK", 16., GOLD));
                        let mut list = InventoryView::new::<Supply>(pack, InventoryLayout::List).transfer_to(depot);
                        list.order = 1;
                        col.spawn((full(), list));
                    });
                },
            );
            root.spawn(text("QUICK ACCESS    /    1–4 TO SELECT A DEPOT SLOT    ·    SPACE TO TRANSFER", 14., MINT));
            let mut hotbar = InventoryView::new::<Supply>(depot, InventoryLayout::Hotbar).slots(0..4).transfer_to(pack);
            hotbar.order = 2;
            root.spawn((full(), hotbar));
            root.spawn((Readout::Hint, text("", 16., PAPER)));
            let help =
                "Drag to move   ·   Shift-click or T to transfer   ·   Right-click or X to halve   ·   Tab to switch";
            root.spawn(text(help, 15., MUTED));
        });
}

fn dispatch(bag: &mut Inventory<Supply>, trip: usize) -> bool {
    let Some((_, order)) = ORDERS.get(trip) else {
        return false;
    };
    if order.iter().any(|(item, n)| bag.available(item) != u64::from(*n))
        || bag.stacks().any(|(_, s)| !order.iter().any(|(item, _)| item == s.item()))
    {
        return false;
    }
    for &(item, n) in order {
        bag.consume(&item, n).unwrap();
    }
    true
}

fn pack(mut lodge: ResMut<Lodge>, mut bags: Query<&mut Inventory<Supply>>) {
    if lodge.orders.is_empty() {
        return;
    }
    for request in std::mem::take(&mut lodge.orders) {
        let action = match request {
            InventoryRequest::Use(a) => {
                InventoryRequest::Transfer(a, if a.owner == lodge.depot { lodge.pack } else { lodge.depot })
            }
            other => other,
        };
        if let Err(error) = action.apply(&mut bags) {
            lodge.notice = match error {
                InventoryError::Full => "No room. Move a stack back or merge two smaller stacks.",
                InventoryError::Locked => "That slot is reserved.",
                _ => "That stack changed. Select it again.",
            }
            .into();
            continue;
        }
        lodge.notice.clear();
        if dispatch(&mut bags.get_mut(lodge.pack).unwrap(), lodge.trip) {
            lodge.notice = format!("{} dispatched!", ORDERS[lodge.trip].0);
            lodge.trip += 1;
        }
    }
}

fn status(
    lodge: Res<Lodge>,
    focus: Res<InventoryFocus>,
    bags: Query<&Inventory<Supply>>,
    mut labels: Query<(&mut Text, &Readout)>,
) {
    let Ok(pack) = bags.get(lodge.pack) else {
        return;
    };
    for (mut label, manifest) in &mut labels {
        let line = if matches!(manifest, Readout::Manifest) {
            ORDERS.get(lodge.trip).map_or_else(
                || "All three teams are on the trail!   Esc to return to the menu".into(),
                |(name, items)| {
                    let order = items
                        .iter()
                        .map(|(item, n)| format!("{}   {}/{n}", item.label(), pack.available(item)))
                        .collect::<Vec<_>>()
                        .join("    +    ");
                    format!("0{}   {name}      /      {order}", lodge.trip + 1)
                },
            )
        } else if matches!(manifest, Readout::Instructions) {
            if let Some((_, order)) = ORDERS.get(lodge.trip) {
                if let Some((_, extra)) = pack.stacks().find(|(_, s)| !order.iter().any(|(item, _)| item == s.item())) {
                    format!(
                        "Return {} to the depot. This team only needs the three supplies above.",
                        extra.item().label()
                    )
                } else if let Some((item, n)) = order.iter().find(|(item, n)| pack.available(item) > u64::from(*n)) {
                    format!("Too much {}. Split the stack and keep {n} in the pack.", item.label())
                } else {
                    "Pack the exact order to send the team out. Each count shows packed / required.".into()
                }
            } else {
                "All orders delivered.".into()
            }
        } else {
            format!("{}      {}", focus.tooltip, lodge.notice)
        };
        label.set_if_neq(Text::new(line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_teams_can_leave_from_one_depot() {
        let mut app = App::new();
        let stock = app.world_mut().spawn(depot()).id();
        let bag = app.world_mut().spawn(Inventory::<Supply>::new(5)).id();
        app.insert_resource(Lodge { depot: stock, pack: bag, orders: vec![], trip: 0, notice: String::new() })
            .add_systems(FixedUpdate, pack);
        let slot = |index| InventorySlot { owner: stock, index };
        // The same split and quick transfer requests that a player sends.
        for (trip, steps) in [
            [(0, None), (1, Some(0)), (2, Some(1))],
            [(6, None), (5, Some(2)), (3, Some(5))],
            [(4, None), (7, None), (0, None)],
        ]
        .into_iter()
        .enumerate()
        {
            for (index, empty) in steps {
                let mut lodge = app.world_mut().resource_mut::<Lodge>();
                if let Some(to) = empty {
                    lodge.orders.push(InventoryRequest::Split(slot(index), slot(to)));
                }
                lodge.orders.push(InventoryRequest::Transfer(slot(index), bag));
                app.world_mut().run_schedule(FixedUpdate);
            }
            assert_eq!(app.world().resource::<Lodge>().trip, trip + 1);
            assert_eq!(app.world().get::<Inventory<Supply>>(bag).unwrap().stacks().count(), 0);
        }
    }

    #[test]
    fn extra_gear_keeps_the_whole_order_in_the_pack() {
        let mut bag = Inventory::new(5);
        for (item, n) in ORDERS[0].1 {
            bag.insert(item, n).unwrap();
        }
        bag.insert(Map, 1).unwrap();
        let before = bag.clone();
        assert!(!dispatch(&mut bag, 0));
        assert_eq!(before, bag);
    }
}
