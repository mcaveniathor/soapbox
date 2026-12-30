//! Who carries what, on the copy in charge.
#![cfg(all(feature = "items", feature = "playtest"))]

use bevy::ecs::system::SystemState;
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

fn play() -> Playtest {
    let mut play = Playtest::new(Game::new("test", "Test", "1"), |_| {});
    play.start();
    play
}

/// Does something with the items, as a rule would.
fn with<R>(play: &mut Playtest, what: impl FnOnce(&mut Items) -> R) -> R {
    let mut state = SystemState::<Items>::new(play.world_mut());
    what(&mut state.get_mut(play.world_mut()).unwrap())
}

/// Someone with room for one thing in their hands and two on their belt.
fn someone(play: &mut Playtest, number: usize) -> Entity {
    play.world_mut().spawn(Carrier { number, places: 3 }).id()
}

fn thing(play: &mut Playtest, bulky: bool) -> Entity {
    play.world_mut().spawn(Item { bulky, ..default() }).id()
}

#[test]
fn only_one_of_two_gets_what_both_reach_for() {
    let mut play = play();
    someone(&mut play, 4);
    someone(&mut play, 7);
    let torch = thing(&mut play, false);
    with(&mut play, |items| {
        assert!(items.take(7, torch));
        assert!(!items.take(4, torch) && !items.take(7, torch));
        assert_eq!((items.in_hands(4), items.in_hands(7)), (None, Some(torch)));
    });
}

#[test]
fn what_was_in_the_hands_goes_on_the_belt_while_there_is_room() {
    let mut play = play();
    someone(&mut play, 0);
    let things = [(); 4].map(|_| thing(&mut play, false));
    with(&mut play, |items| {
        assert!(things[..3].iter().all(|thing| items.take(0, *thing)));
        assert!(!items.take(0, things[3]), "both hands and the belt are full");
        assert_eq!(items.in_hands(0), Some(things[2]));
        assert_eq!((items.at(0, 1), items.at(0, 2)), (Some(things[0]), Some(things[1])));
        assert!(items.swap(0, 1));
        assert_eq!((items.in_hands(0), items.at(0, 1)), (Some(things[0]), Some(things[2])));
        assert_eq!(items.put_down(0), Some(things[0]));
        assert!(items.take(0, things[3]));
    });
}

#[test]
fn something_bulky_stays_in_the_hands() {
    let mut play = play();
    someone(&mut play, 0);
    let (chest, torch) = (thing(&mut play, true), thing(&mut play, false));
    with(&mut play, |items| {
        assert!(items.take(0, torch) && items.take(0, chest));
        assert!(!items.swap(0, 1) && !items.swap(0, 2) && !items.free_hands(0));
        assert_eq!((items.in_hands(0), items.at(0, 1)), (Some(chest), Some(torch)));
        assert!(!items.swap(0, 0) && !items.swap(0, 3), "there is no such place on a belt");
    });
}

#[test]
fn things_are_handed_over_to_free_hands_only() {
    let mut play = play();
    someone(&mut play, 0);
    someone(&mut play, 1);
    let (chest, other) = (thing(&mut play, true), thing(&mut play, true));
    with(&mut play, |items| {
        assert!(items.take(0, chest) && items.take(1, other));
        assert!(!items.give(0, 1) && !items.give(0, 0) && !items.give(0, 9));
        assert_eq!(items.in_hands(0), Some(chest));
        items.put_down(1);
        assert!(items.give(0, 1));
        assert_eq!((items.in_hands(0), items.in_hands(1)), (None, Some(chest)));
    });
}

#[test]
fn whoever_leaves_or_falls_leaves_everything_behind() {
    let mut play = play();
    let (gone, _) = (someone(&mut play, 0), someone(&mut play, 1));
    let things = [(); 4].map(|_| thing(&mut play, false));
    with(&mut play, |items| {
        assert!(items.take(0, things[0]) && items.take(0, things[1]));
        assert!(items.take(1, things[2]) && items.take(1, things[3]));
        assert_eq!(items.drop_all(1).len(), 2);
        assert!(items.take(1, things[2]));
    });
    play.world_mut().despawn(gone);
    play.ticks(1);
    let held = |play: &mut Playtest, thing| play.world_mut().get::<Item>(thing).unwrap().held;
    assert_eq!((held(&mut play, things[0]), held(&mut play, things[1])), (None, None));
    assert_eq!(held(&mut play, things[2]), Some(Held { by: 1, place: HANDS }));
}
