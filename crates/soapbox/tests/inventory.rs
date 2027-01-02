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
