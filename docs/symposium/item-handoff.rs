use bevy::ecs::system::SystemState;
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

fn main() {
    let mut play = Playtest::new(Game::new("relay", "Relay", "1"), |_| {});
    play.start();
    let world = play.world_mut();
    for number in [0, 1] {
        world.spawn(Carrier { number, places: 2 });
    }
    let torch = world.spawn(Item::default()).id();
    let crate_id = world.spawn(Item { bulky: true, ..default() }).id();
    let mut state = SystemState::<Items>::new(world);
    let mut items = state.get_mut(world).unwrap();

    assert!(items.take(0, torch));
    assert!(items.take(1, crate_id));
    assert!(!items.give(0, 1));
    assert_eq!(items.in_hands(0), Some(torch));

    // A torch fits on the belt, so the reverse handoff can succeed.
    assert!(items.give(1, 0));
    assert_eq!(items.in_hands(1), None);
    assert_eq!(items.in_hands(0), Some(crate_id));
    assert_eq!(items.at(0, 1), Some(torch));
}
