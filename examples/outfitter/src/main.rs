//! Pack the three climbing parties' orders from one shared depot.
use Supply::*;
use bevy::picking::hover::Hovered;
use soapbox::prelude::*;

items! {
    enum Supply {
        Rope { weight: 2000, value: 75, category: "Gear", accent: GEAR, tooltip: "50 m of climbing rope" },
        Rations { weight: 300, value: 8, stack: 8, category: "Food", accent: FOOD, tooltip: "One day of food per climber" },
        Flask { weight: 1000, value: 10, stack: 4, category: "Food", accent: FOOD, tooltip: "One litre of drinking water" },
        Stove { weight: 600, value: 40, category: "Gear", accent: GEAR, tooltip: "Compact gas stove" },
        Flare { weight: 150, value: 6, stack: 4, category: "Rescue", accent: RESCUE, tooltip: "Emergency signal" },
        Cloth { weight: 480, value: 12, category: "Rescue", accent: RESCUE, tooltip: "Roll of sterile cloth" },
        Bandage { weight: 80, value: 4, stack: 8, category: "Rescue", accent: RESCUE, tooltip: "Sterile field dressing" },
        Boots { weight: 1200, value: 90, category: "Gear", accent: GEAR, tooltip: "Insulated boots with crampons" },
        Map { weight: 50, value: 12, category: "Gear", accent: GEAR, tooltip: "Survey map of the north ridge" },
    }
}
recipes! { Supply { DRESSINGS: [Cloth => 1] => [Bandage => 6] } }
const GEAR: [u8; 3] = [108, 225, 193];
const FOOD: [u8; 3] = [255, 200, 103];
const RESCUE: [u8; 3] = [255, 131, 109];

// Quick transfers group supplies together. Dragging still allows manual placement.
impl SortableItem for Supply {
    type Key = (&'static str, &'static str);
    fn sort_key(&self) -> Self::Key {
        let spec = self.item_spec();
        (spec.category, spec.label)
    }
}

const LOAD_LIMIT: u64 = 6000;
struct PackLimit;
impl InventoryFilter<Supply> for PackLimit {
    fn accepts(&self, current: &Inventory<Supply>, pack: &Inventory<Supply>) -> bool {
        // A lower limit should still allow unloading an old pack.
        let load = pack.total_weight();
        load <= u128::from(LOAD_LIMIT) || load <= current.total_weight()
    }
}

const ORDERS: [(&str, [(Supply, u32); 3]); 3] = [
    ("Pine Pass", [(Rope, 1), (Rations, 4), (Flask, 2)]),
    ("Icefall", [(Boots, 1), (Bandage, 3), (Flare, 2)]),
    ("High Camp", [(Stove, 1), (Map, 1), (Rations, 4)]),
];

#[derive(Component, Copy, Clone)]
enum Trade {
    Buy,
    Sell,
    Claim,
    Craft,
}

#[derive(Resource)]
struct Lodge {
    rank: Experience,
    guild: Reputation,
    cache: LootContainer<Supply>,
    cash: u64,
    vendor: Offer<Supply>,
    trades: Vec<Trade>,
    depot: Entity,
    pack: Entity,
    orders: Vec<InventoryRequest>,
    trip: usize,
    notice: String,
}

const LEVELS: [u64; 3] = [100, 200, 300];
loot_table! { GuildParcel: Supply { entries: guaranteed(Flask,1..=1) } }
impl Lodge {
    fn new(depot: Entity, pack: Entity) -> Self {
        Self {
            rank: default(),
            guild: default(),
            cache: LootContainer::new(Inventory::new(1)),
            cash: 20,
            vendor: Offer { item: Flask, stock: 3, price: 10, resale: 6 },
            trades: vec![],
            depot,
            pack,
            orders: vec![],
            trip: 0,
            notice: String::new(),
        }
    }
    fn reward(&mut self) {
        self.trip += 1;
        self.rank.gain(100, &LEVELS);
        self.guild.change(10);
        self.cache.refill(&GuildParcel, self.trip as u64).unwrap();
        self.vendor.restock(1, 3);
    }
    fn claim(&mut self, stock: &mut Inventory<Supply>) -> Result<(), InventoryError> {
        if self.rank.points == 0 {
            return Err(InventoryError::Rejected);
        }
        self.cache.loot(0, 1, stock, |_| self.guild.relation(-10, 10) == Relation::Ally)?;
        self.rank.spend(1);
        if self.rank.points > 0 {
            self.cache.refill(&GuildParcel, (self.trip as u64 + 1) - u64::from(self.rank.points)).unwrap();
        }
        Ok(())
    }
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
        .add_systems(Update, (status, shop).run_if(in_state(Screen::Playing)))
        .run()
}

fn depot() -> Inventory<Supply> {
    let mut bag = Inventory::new(12);
    for (item, n) in [(Rope, 1), (Rations, 8), (Flask, 4), (Flare, 4), (Stove, 1), (Cloth, 1), (Boots, 1), (Map, 1)] {
        bag.insert(item, n).unwrap();
    }
    bag.set_locked(11, true).unwrap();
    bag
}

#[derive(Component)]
enum Readout {
    Shop,
    Load,
    Manifest,
    Instructions,
    Hint,
}

fn open(mut commands: Commands, ui: Res<Ui>) {
    let depot = commands.spawn((depot(), DespawnOnExit(Screen::Playing))).id();
    let pack = commands.spawn((Inventory::<Supply>::new(5), DespawnOnExit(Screen::Playing))).id();
    commands.insert_resource(Lodge::new(depot, pack));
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
                        col.spawn((Readout::Load, text("", 16., GOLD)));
                        let mut list = InventoryView::new::<Supply>(pack, InventoryLayout::List).transfer_to(depot);
                        list.order = 1;
                        col.spawn((full(), list));
                    });
                },
            );
            root.spawn(Node { column_gap: px(18), ..full() }).with_children(|row| {
                row.spawn((Readout::Shop, text("", 15., GOLD)));
                for (trade, label) in [
                    (Trade::Buy, "[ Buy flask $10 ]"),
                    (Trade::Sell, "[ Sell flask $6 ]"),
                    (Trade::Craft, "[ Cut cloth → 6 bandages ]"),
                    (Trade::Claim, "[ Guild parcel • 1 pt ]"),
                ] {
                    row.spawn((trade, Hovered::default(), text(label, 15., MINT)));
                }
            });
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
    bag.fulfill(order, true).is_ok()
}

fn shop(mouse: Res<ButtonInput<MouseButton>>, buttons: Query<(&Trade, &Hovered)>, mut lodge: ResMut<Lodge>) {
    if mouse.just_pressed(MouseButton::Left)
        && let Some((action, _)) = buttons.iter().find(|(_, h)| h.get())
    {
        lodge.trades.push(*action);
    }
}

fn pack(mut lodge: ResMut<Lodge>, mut bags: Query<&mut Inventory<Supply>>) {
    if lodge.orders.is_empty() && lodge.trades.is_empty() {
        return;
    }
    let lodge = &mut *lodge;
    for action in std::mem::take(&mut lodge.trades) {
        let mut stock = bags.get_mut(lodge.depot).unwrap();
        let result = match action {
            Trade::Claim => lodge.claim(&mut stock),
            Trade::Craft => stock.craft(&DRESSINGS),
            Trade::Buy => lodge.vendor.buy(&mut stock, &mut lodge.cash, 1),
            Trade::Sell => lodge.vendor.sell(&mut stock, &mut lodge.cash, 1),
        };
        lodge.notice = match result {
            Ok(()) => "Depot stock updated".into(),
            Err(e) => e.to_string(),
        };
    }
    if lodge.orders.is_empty() {
        return;
    }
    for request in std::mem::take(&mut lodge.orders) {
        let action = match request {
            InventoryRequest::Use(a)
                if a.owner == lodge.depot
                    && bags.get(a.owner).is_ok_and(|b| b.at(a.index).is_some_and(|s| s.item() == &Cloth)) =>
            {
                lodge.notice = match bags.get_mut(a.owner).unwrap().craft(&DRESSINGS) {
                    Ok(()) => "Cut six bandages.".into(),
                    Err(e) => e.to_string(),
                };
                continue;
            }
            InventoryRequest::Use(a) => {
                InventoryRequest::Transfer(a, if a.owner == lodge.depot { lodge.pack } else { lodge.depot })
            }
            other => other,
        };
        if let Err(error) =
            action.apply_filtered(&mut bags, |owner, old, bag| owner != lodge.pack || PackLimit.accepts(old, bag))
        {
            lodge.notice = match error {
                InventoryError::Rejected => "Over the 6 kg limit. Split the stack or return supplies.",
                InventoryError::Full => "No room. Move a stack back or merge two smaller stacks.",
                InventoryError::Locked => "That slot is reserved.",
                _ => "That stack changed. Select it again.",
            }
            .into();
            continue;
        }
        lodge.notice.clear();
        let mut expedition = bags.get_mut(lodge.pack).unwrap();
        if matches!(action, InventoryRequest::Transfer(_,target) if target==lodge.pack) {
            expedition.sort();
        }
        if dispatch(&mut expedition, lodge.trip) {
            lodge.notice = format!("{} dispatched!", ORDERS[lodge.trip].0);
            lodge.reward();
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
        let line = if matches!(manifest, Readout::Shop) {
            format!(
                "Lv {}   {} pt   Guild +{}   ${}   Stock {}",
                lodge.rank.level(&LEVELS),
                lodge.rank.points,
                lodge.guild.0,
                lodge.cash,
                lodge.vendor.stock
            )
        } else if matches!(manifest, Readout::Load) {
            format!(
                "02   /   PACK      {:.2} / {} kg     ·     ${}",
                pack.total_weight() as f32 / 1000.,
                LOAD_LIMIT / 1000,
                pack.total_value()
            )
        } else if matches!(manifest, Readout::Manifest) {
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
                match pack.check_order(order, true) {
                    Err(OrderIssue::Excess(item, n)) => {
                        format!("Return {n} × {} to the depot. Split the stack if needed.", item.label())
                    }
                    Err(OrderIssue::Missing(Bandage, _))
                        if bags.get(lodge.depot).is_ok_and(|b| b.available(&Cloth) > 0) =>
                    {
                        "Use the cloth in the depot to cut bandages, then split the stack.".into()
                    }
                    Err(OrderIssue::Missing(item, n)) => format!("Add {n} × {} to the pack.", item.label()),
                    _ => "Pack the exact order to send the team out.".into(),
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
        app.insert_resource(Lodge::new(stock, bag)).add_systems(FixedUpdate, pack);
        let slot = |index| InventorySlot { owner: stock, index };
        // The same split and quick transfer requests that a player sends.
        for (trip, steps) in [
            [(0, None), (1, Some(0)), (2, Some(1))],
            [(6, None), (2, Some(5)), (3, Some(2))],
            [(4, None), (7, None), (0, None)],
        ]
        .into_iter()
        .enumerate()
        {
            if trip == 1 {
                app.world_mut().resource_mut::<Lodge>().orders.push(InventoryRequest::Use(slot(5)));
                app.world_mut().run_schedule(FixedUpdate);
            }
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
    fn dispatch_unlocks_one_guild_parcel_and_full_depots_keep_the_point() {
        let mut l = Lodge::new(Entity::PLACEHOLDER, Entity::PLACEHOLDER);
        let mut bag = depot();
        assert!(l.claim(&mut bag).is_err());
        l.reward();
        assert_eq!(l.claim(&mut Inventory::new(0)), Err(InventoryError::Full));
        l.claim(&mut bag).unwrap();
        assert_eq!(l.rank.points, 0);
        assert_eq!(bag.available(&Flask), 5);
        assert!(l.claim(&mut bag).is_err());
    }

    #[test]
    fn an_overloaded_pack_can_be_unloaded_but_cannot_get_heavier() {
        let mut bag = Inventory::new(5);
        bag.insert(Flask, 8).unwrap();
        assert_eq!(bag.try_update(&PackLimit, |b| b.insert(Map, 1)), Err(InventoryError::Rejected));
        bag.try_update(&PackLimit, |b| b.consume(&Flask, 1)).unwrap();
        assert_eq!(bag.total_weight(), 7000);
        assert_eq!(bag.total_value(), 70);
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
