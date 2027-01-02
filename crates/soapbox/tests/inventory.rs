//! Check storage through the public inventory API.
#![cfg(feature = "inventory")]

use serde::{Deserialize, Serialize};
use soapbox::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Ore(u8);
impl Stackable for Ore {
    fn max_stack(&self) -> u32 {
        10
    }
}

#[test]
fn filling_and_splitting_preserve_variants_and_locked_slots() {
    let mut bag = Inventory::new(5);
    bag.insert(Ore(1), 14).unwrap();
    bag.swap(0, 3).unwrap();
    bag.set_locked(3, true).unwrap();
    bag.insert(Ore(1), 8).unwrap();
    assert_eq!(bag.at(1).unwrap().count(), 10);
    assert_eq!(bag.at(0).unwrap().count(), 2);
    bag.insert(Ore(2), 3).unwrap();
    bag.split(1, 4, 5).unwrap();
    assert_eq!(bag.merge(4, 0), Ok(5));
    assert_eq!(bag.merge(2, 0), Err(InventoryError::Incompatible));
    bag.compact();
    bag.sort_by_key(|ore| std::cmp::Reverse(ore.0));
    let contents: Vec<_> = bag.stacks().map(|(i, s)| (i, s.item().0, s.count())).collect();
    assert_eq!(contents, [(0, 2, 3), (1, 1, 10), (2, 1, 2), (3, 1, 10)]);
}

#[test]
fn failed_moves_are_atomic_and_partial_moves_report_the_amount() {
    let mut bag = Inventory::new(2);
    bag.insert(Ore(1), 10).unwrap();
    let mut chest = Inventory::new(2);
    chest.set_locked(1, true).unwrap();
    assert_eq!(chest.insert_partial(Ore(1), 6), 6);
    let before = (bag.clone(), chest.clone());
    assert_eq!(bag.transfer(0, &mut chest, 5), Err(InventoryError::Full));
    assert_eq!(bag.move_to(0, &mut chest, 1), Err(InventoryError::Locked));
    assert_eq!(bag.split(0, 1, 10), Err(InventoryError::Quantity));
    assert_eq!(bag.take(0, 0), Err(InventoryError::Quantity));
    assert_eq!(bag.move_slot(0, usize::MAX), Err(InventoryError::InvalidSlot));
    assert_eq!(chest.insert(Ore(1), 5), Err(InventoryError::Full));
    assert_eq!((bag.clone(), chest.clone()), before);
    assert_eq!(bag.transfer_partial(0, &mut chest), Ok(4));
    assert_eq!(chest.at(0).unwrap().count(), 10);
    assert_eq!(bag.at(0).unwrap().count(), 6);
    bag.insert(Ore(2), 3).unwrap();
    bag.move_to(1, &mut chest, 0).unwrap();
    assert_eq!(chest.at(0).unwrap().item(), &Ore(2));
    assert_eq!(bag.at(1).unwrap().count(), 10);
}

#[test]
fn a_saved_inventory_cannot_bypass_stack_limits() {
    let mut bag = Inventory::new(1);
    bag.insert(Ore(4), 5).unwrap();
    let mut value = serde_json::to_value(&bag).unwrap();
    assert_eq!(serde_json::from_value::<Inventory<Ore>>(value.clone()).unwrap(), bag);
    for n in [0, 11] {
        value["slots"][0]["stack"]["count"] = n.into();
        assert!(serde_json::from_value::<Inventory<Ore>>(value.clone()).is_err());
    }
}

#[test]
fn consumption_crosses_stacks_and_leaves_locked_items_alone() {
    let mut bag = Inventory::new(3);
    bag.insert(Ore(1), 25).unwrap();
    bag.set_locked(1, true).unwrap();
    assert_eq!(bag.consume(&Ore(1), 16), Err(InventoryError::Quantity));
    assert_eq!(bag.available(&Ore(1)), 15);
    bag.consume(&Ore(1), 13).unwrap();
    assert_eq!(bag.at(1).unwrap().count(), 10);
    assert_eq!(bag.take(2, 2).unwrap().into_parts(), (Ore(1), 2));
}

#[cfg(all(feature = "direct-connect", feature = "playtest", feature = "items"))]
#[test]
fn guests_see_split_stacks_follow_a_carried_bag() {
    use soapbox::playtest::Playtest;
    fn rules(app: &mut App) {
        app.component::<Inventory<Ore>>().replicate();
        app.add_systems(
            OnEnter(Screen::Playing),
            (|mut commands: Commands| {
                let mut bag = Inventory::new(3);
                bag.insert(Ore(2), 9).unwrap();
                commands.spawn_playing((bag, Item::default(), Replicate::to_clients(NetworkTarget::All)));
                commands.spawn_playing(Carrier { number: 0, places: 1 });
            })
            .run_if(in_charge),
        );
    }
    let mut online = Playtest::online(2, || Game::new("ore", "Ore", "1").max_players(2), rules);
    online.start();
    online.until("the bag reached the guest", 10., |copies| copies[1].all::<Inventory<Ore>>().len() == 1);
    let host = online[0].world_mut();
    let (id, mut bag) = host.query::<(Entity, &mut Inventory<Ore>)>().single_mut(host).unwrap();
    bag.split(0, 2, 4).unwrap();
    let mut state = bevy::ecs::system::SystemState::<Items>::new(host);
    assert!(state.get_mut(host).unwrap().take(0, id));
    online.until("the guest sees both stacks in the carried bag", 10., |copies| {
        let guest = copies[1].world_mut();
        guest.query::<(&Item, &Inventory<Ore>)>().iter(guest).any(|(item, bag)| {
            item.in_hands_of() == Some(0)
                && bag.at(0).map(ItemStack::count) == Some(5)
                && bag.at(2).map(ItemStack::count) == Some(4)
        })
    });
}

items! {
    #[derive(Serialize,Deserialize)]
    enum Kit {
        Map,
        Lamp { weight:300, value:8, label:"Oil lamp" },
        Fuel { weight:200, value:2, stack:4, category:"Supplies" },
        Lead { weight:u64::MAX, value:u64::MAX, stack:2 },
    }
}

#[test]
fn weight_limits_include_locked_slots_and_zero_weight_items_still_need_space() {
    let mut bag = Inventory::new(4);
    assert_eq!(bag.encumbrance(0), 0.);
    bag.insert(Kit::Lamp, 1).unwrap();
    bag.set_locked(0, true).unwrap();
    bag.insert(Kit::Fuel, 5).unwrap();
    assert_eq!(bag.total_weight(), 1300);
    assert_eq!(bag.total_value(), 18);
    assert_eq!(bag.encumbrance(650), 2.);
    assert_eq!(bag.room_under(&Kit::Fuel, 1299), 0);
    assert_eq!(bag.room_under(&Kit::Fuel, 1700), 2);
    assert_eq!(bag.room_under(&Kit::Map, 1300), 1);
    bag.insert(Kit::Lead, 2).unwrap();
    assert_eq!(bag.total_value(), 18 + 2 * u128::from(u64::MAX));
    assert_eq!(bag.room_under(&Kit::Map, u64::MAX), 0);
    assert_eq!(bag.total_weight(), 1300 + 2 * u128::from(u64::MAX));
    let saved = serde_json::to_string(&bag).unwrap();
    assert_eq!(serde_json::from_str::<Inventory<Kit>>(&saved).unwrap(), bag);
}

#[cfg(feature = "inventory-ui")]
#[test]
fn item_labels_fall_back_to_the_variant_and_tooltips_to_the_label() {
    assert_eq!(Kit::Map.label(), "Map");
    assert_eq!(Kit::Lamp.tooltip(), "Oil lamp");
    assert_eq!(Kit::Fuel.category(), "Supplies");
}

#[test]
fn rejected_swaps_and_failed_batches_preserve_both_inventories() {
    let mut a = Inventory::new(2);
    let mut b = Inventory::new(2);
    a.insert(Kit::Fuel, 2).unwrap();
    b.insert(Kit::Lamp, 1).unwrap();
    let before = (a.clone(), b.clone());
    let fuel_only = |_: &Inventory<Kit>, bag: &Inventory<Kit>| bag.stacks().all(|(_, s)| s.item() == &Kit::Fuel);
    let any = |_: &Inventory<Kit>, _: &Inventory<Kit>| true;
    assert_eq!(a.try_exchange(&mut b, &fuel_only, &any, |a, b| a.move_to(0, b, 0)), Err(InventoryError::Rejected));
    assert_eq!(a.try_exchange(&mut b, &any, &fuel_only, |a, b| a.transfer(0, b, 1)), Err(InventoryError::Rejected));
    assert_eq!(
        a.try_update(&any, |a| {
            a.consume(&Kit::Fuel, 1)?;
            a.insert(Kit::Lamp, 3)
        }),
        Err(InventoryError::Full)
    );
    assert_eq!((a.clone(), b.clone()), before);
    a.try_exchange(&mut b, &fuel_only, &any, |a, b| a.transfer(0, b, 1)).unwrap();
    assert_eq!(a.available(&Kit::Fuel), 1);
    assert_eq!(b.available(&Kit::Fuel), 1);
}

#[derive(Clone, PartialEq, Eq)]
struct Pick(u32);
impl Stackable for Pick {
    fn max_stack(&self) -> u32 {
        2
    }
}
impl Durable for Pick {
    fn durability(&self) -> u32 {
        self.0
    }
    fn max_durability(&self) -> u32 {
        10
    }
    fn set_durability(&mut self, n: u32) {
        self.0 = n;
    }
}

#[test]
fn wear_changes_only_one_tool_and_repair_stops_at_full_condition() {
    let mut bag = Inventory::new(2);
    bag.insert(Pick(10), 2).unwrap();
    assert_eq!(bag.wear(0, 1), Err(InventoryError::Quantity));
    bag.split(0, 1, 1).unwrap();
    bag.set_locked(0, true).unwrap();
    assert_eq!(bag.wear(0, 1), Err(InventoryError::Locked));
    assert_eq!(bag.wear(1, u32::MAX), Ok(10));
    assert!(bag.at(1).unwrap().item().is_broken());
    bag.repair(1, 5).unwrap();
    assert_eq!(bag.at(1).unwrap().item().condition(), 0.5);
    assert_eq!(bag.repair(1, u32::MAX), Ok(5));
    assert_eq!(bag.at(0).unwrap().item().durability(), 10);
}
