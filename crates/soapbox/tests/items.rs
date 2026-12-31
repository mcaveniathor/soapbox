//! Who carries what, on the copy in charge and on guests.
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

#[test]
fn a_new_carrier_with_the_same_number_starts_empty_even_between_ticks() {
    let mut play = play();
    let gone = someone(&mut play, 1);
    someone(&mut play, 2);
    let [torch, key, map] = [(); 3].map(|_| thing(&mut play, false));
    with(&mut play, |items| {
        assert!(items.take(1, torch) && items.take(1, key));
        assert!(items.take(2, map));
    });

    play.world_mut().despawn(gone);
    someone(&mut play, 1);
    assert_eq!(play.all::<Item>().len(), 3);
    with(&mut play, |items| {
        assert_eq!(items.held(torch), None);
        assert_eq!(items.held(key), None);
        assert_eq!(items.in_hands(2), Some(map));
        assert!(items.take(1, key));
    });
    play.ticks(1);
    assert_eq!(with(&mut play, |items| items.in_hands(1)), Some(key));
}

#[test]
fn an_item_created_for_a_missing_carrier_is_free_on_the_next_tick() {
    let mut play = play();
    play.world_mut().spawn(Item { held: Some(Held { by: 7, place: HANDS }), ..default() });
    play.ticks(1);
    assert_eq!(play.one::<Item>().held, None);
}

#[cfg(feature = "direct-connect")]
mod online {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Resource)]
    struct Gear {
        torch: Entity,
        chest: Entity,
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    enum Request {
        TakeTorch,
        TakeChest,
        GiveTo(usize),
    }

    fn setup(mut commands: Commands) {
        let mut spawn = |bulky| {
            commands.spawn_playing((Item { bulky, ..default() }, Replicate::to_clients(NetworkTarget::All))).id()
        };
        let gear = Gear { torch: spawn(false), chest: spawn(true) };
        commands.insert_resource(gear);
    }

    fn handle(
        mut requests: MessageReader<FromPlayer<Request>>,
        players: Query<&Player>,
        gear: Res<Gear>,
        mut items: Items,
    ) {
        for request in requests.read() {
            let slot = players.get(request.player).unwrap().slot;
            match request.message {
                Request::TakeTorch => assert!(items.take(slot, gear.torch)),
                Request::TakeChest => assert!(items.take(slot, gear.chest)),
                Request::GiveTo(other) => assert!(items.give(slot, other)),
            }
        }
    }

    fn rules(app: &mut App) {
        app.add_player_message::<Request>()
            .add_observer(|enters: On<PlayerEnters>, mut commands: Commands| {
                commands.spawn_for_player(&enters.player, Carrier { number: enters.player.slot, places: 2 });
            })
            .add_systems(OnEnter(Screen::Playing), setup.run_if(in_charge))
            .add_systems(FixedUpdate, handle.run_if(in_charge).run_if(in_state(Screen::Playing)));
    }

    fn game() -> Game {
        Game::new("items", "Items", "1").max_players(3)
    }

    fn ask(copy: &mut Playtest, request: Request) {
        let world = copy.world_mut();
        world.commands().send_to_server(request);
        world.flush();
    }

    fn sees(copy: &mut Playtest, torch: Option<Held>, chest: Option<Held>) -> bool {
        let items = copy.all::<Item>();
        items.len() == 2
            && items.contains(&&Item { bulky: false, held: torch })
            && items.contains(&&Item { bulky: true, held: chest })
    }

    #[test]
    fn late_arrivals_see_the_handoff_and_a_reused_slot_starts_empty() {
        let mut online = Playtest::online(2, game, rules);
        online.start();
        let hands = |by| Some(Held { by, place: HANDS });
        let belt = Some(Held { by: 1, place: 1 });
        ask(&mut online[0], Request::TakeChest);
        ask(&mut online[1], Request::TakeTorch);
        online.until("both see the pickups", 10.0, |all| all.iter_mut().all(|copy| sees(copy, hands(1), hands(0))));

        ask(&mut online[0], Request::GiveTo(1));
        online.until("the torch moves to the belt", 10.0, |all| all.iter_mut().all(|copy| sees(copy, belt, hands(1))));
        let late = online.add(Playtest::new(game(), rules));
        online.join(late);
        online.until("the late arrival sees both items", 10.0, |all| sees(&mut all[late], belt, hands(1)));

        let guest = online[1].world_mut();
        guest.commands().leave_match();
        guest.flush();
        online.until("the host and remaining guest see both items released", 10.0, |all| {
            sees(&mut all[0], None, None) && sees(&mut all[late], None, None)
        });

        let next = online.add(Playtest::new(game(), rules));
        online.join(next);
        online.until("the new player sees both items free", 10.0, |all| {
            all[next].mine::<Player>().is_some_and(|player| player.slot == 1) && sees(&mut all[next], None, None)
        });
        ask(&mut online[next], Request::TakeTorch);
        online.until("the new player picks up just the torch", 10.0, |all| {
            [0, late, next].into_iter().all(|i| sees(&mut all[i], hands(1), None))
        });
    }
}

#[test]
fn equipping_checks_the_place_the_item_and_its_occupant() {
    struct Belt;
    impl Equippable for Belt {
        type Slot = usize;
        fn compatible_with(&self, place: &usize) -> bool {
            *place != HANDS
        }
    }

    let mut play = play();
    someone(&mut play, 1);
    someone(&mut play, 2);
    let (a, b, large) = (thing(&mut play, false), thing(&mut play, false), thing(&mut play, true));
    with(&mut play, |items| {
        assert!(!items.equip(1, HANDS, a, &Belt));
        assert!(!items.equip(1, 3, a, &Belt));
        assert!(!items.equip(3, 1, a, &Belt));
        assert!(!items.equip(1, 1, large, &Belt));
        assert!(items.equip(1, 1, a, &Belt));
        assert!(!items.equip(2, 1, a, &Belt));
        assert!(!items.equip(1, 1, b, &Belt));
        assert_eq!(items.at(1, 1), Some(a));
        assert_eq!(items.held(b), None);
    });
}
