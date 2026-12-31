//! A station where the generator and the workshop share the last unit of fuel.
#![cfg(all(feature = "resources", feature = "playtest"))]

use Supply::*;
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "multiplayer", derive(serde::Serialize, serde::Deserialize))]
enum Supply {
    Scrap,
    Fuel,
    Kit,
}

type Stock = Stockpile<Supply>;

fn can(units: u64) -> Stock {
    let mut stock = Stock::new([(Fuel, 4)]).unwrap();
    stock.add(Fuel, units).unwrap();
    stock
}

fn station(kits: u64) -> Stock {
    let mut stock = Stock::new([(Scrap, 12), (Fuel, 4), (Kit, 2)]).unwrap();
    stock.add(Scrap, 3).unwrap();
    stock.add(Kit, kits).unwrap();
    stock
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "multiplayer", derive(serde::Serialize, serde::Deserialize))]
enum Priority {
    Lights,
    Repairs,
}

#[derive(Component)]
struct Machines {
    cycle: Timer,
    lit: bool,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "multiplayer", derive(serde::Serialize, serde::Deserialize))]
struct MadeKit;

#[derive(Resource, Default)]
struct Seen(u32);

fn deliver(mut cans: Query<&mut Stock, Without<Priority>>, mut stations: Query<&mut Stock, With<Priority>>) {
    if let Ok(mut station) = stations.single_mut() {
        for mut can in &mut cans {
            let units = can.amount(Fuel).min(station.room(Fuel));
            can.transfer(&mut station, Fuel, units).unwrap();
        }
    }
}

fn run_machines(
    time: Res<Time<Fixed>>,
    mut stations: Query<(Entity, &Priority, &mut Machines, &mut Stock)>,
    mut commands: Commands,
) {
    for (entity, first, mut machines, mut stock) in &mut stations {
        if !machines.cycle.tick(time.delta()).just_finished() {
            continue;
        }
        let order = match first {
            Priority::Lights => [Priority::Lights, Priority::Repairs],
            Priority::Repairs => [Priority::Repairs, Priority::Lights],
        };
        for machine in order {
            match machine {
                Priority::Lights => machines.lit = stock.take(Fuel, 1).is_ok(),
                Priority::Repairs => {
                    if stock.convert(&[(Scrap, 3), (Fuel, 1)], &[(Kit, 1)]).is_ok() {
                        commands.play_cue(entity, MadeKit);
                    }
                }
            }
        }
    }
}

#[test]
fn delivery_precedes_production_and_a_blocked_workshop_leaves_fuel_for_the_lights() {
    for (first, kits, lit, amounts) in [
        (Priority::Lights, 0, true, [3, 0, 0]),
        (Priority::Repairs, 0, false, [0, 0, 1]),
        (Priority::Repairs, 2, true, [3, 0, 2]),
    ] {
        let mut play = Playtest::new(Game::new("station", "Station", "1").tick_rate(4.0), |app| {
            let rules = (deliver, run_machines).chain();
            #[cfg(feature = "multiplayer")]
            let rules = rules.run_if(in_charge);
            app.add_systems(FixedUpdate, rules).add_cue::<MadeKit>().init_resource::<Seen>();
            app.add_observer(|_: On<Cue<MadeKit>>, mut seen: ResMut<Seen>| seen.0 += 1);
        });
        play.start();
        let machines = Machines { cycle: Timer::from_seconds(1.0, TimerMode::Repeating), lit: false };
        let id = play.world_mut().spawn((first, machines, station(kits))).id();
        play.ticks(3);
        assert_eq!(play.one::<Stock>(), &station(kits));
        let delivery = play.world_mut().spawn(can(1)).id();
        play.ticks(1);
        assert_eq!(play.world().get::<Stock>(delivery), Some(&can(0)));
        let stock = play.world().get::<Stock>(id).unwrap();
        assert_eq!([Scrap, Fuel, Kit].map(|kind| stock.amount(kind)), amounts);
        assert_eq!(play.one::<Machines>().lit, lit);
        assert_eq!(play.world().resource::<Seen>().0, u32::from(amounts[2] > kits));
        // A delivery between cycles stays in storage until the next cycle.
        play.world_mut().spawn(can(1));
        play.ticks(1);
        assert_eq!(play.world().get::<Stock>(id).unwrap().amount(Fuel), 1);
        assert_eq!(play.one::<Machines>().lit, lit);
    }
}

#[cfg(feature = "items")]
#[test]
fn a_half_full_can_keeps_its_fuel_when_handed_over_and_dropped() {
    let mut play = Playtest::new(Game::new("station", "Station", "1"), |_| {});
    play.start();
    let world = play.world_mut();
    for number in 0..2 {
        world.spawn(Carrier { number, places: 1 });
    }
    let id = world.spawn((Item::default(), can(2))).id();
    let mut state = bevy::ecs::system::SystemState::<Items>::new(world);
    let mut items = state.get_mut(world).unwrap();
    assert!(items.take(0, id));
    assert!(items.give(0, 1));
    assert_eq!(items.in_hands(1), Some(id));
    assert_eq!(world.get::<Stock>(id), Some(&can(2)));
    assert_eq!(state.get_mut(world).unwrap().put_down(1), Some(id));
    assert_eq!(world.get::<Item>(id).unwrap().held, None);
    assert_eq!(world.get::<Stock>(id), Some(&can(2)));
}

#[cfg(feature = "direct-connect")]
mod online {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize, Clone, Debug)]
    struct Pour {
        owner: usize,
        order: u64,
    }

    #[derive(Component)]
    struct Can {
        owner: usize,
        last_order: u64,
    }

    #[derive(Resource, Default)]
    struct Accepted(Vec<bool>);

    fn setup(mut commands: Commands) {
        let public = || Replicate::to_clients(NetworkTarget::All);
        commands.spawn_playing((station(0), Priority::Repairs, public()));
        for owner in 0..2 {
            commands.spawn_playing((Can { owner, last_order: 0 }, can(3), public()));
        }
    }

    fn pour(
        mut requests: MessageReader<FromPlayer<Pour>>,
        players: Query<&Player>,
        mut cans: Query<(&mut Can, &mut Stock), Without<Priority>>,
        mut stations: Query<&mut Stock, With<Priority>>,
        mut accepted: ResMut<Accepted>,
    ) {
        for request in requests.read() {
            let Pour { owner, order } = request.message;
            let allowed = players.get(request.player).is_ok_and(|player| player.slot == owner);
            let poured = if allowed
                && let Some((mut can, mut stock)) = cans.iter_mut().find(|(can, _)| can.owner == owner)
                && order > can.last_order
                && let Ok(mut station) = stations.single_mut()
            {
                can.last_order = order;
                stock.transfer(&mut station, Fuel, 1).is_ok()
            } else {
                false
            };
            accepted.0.push(poured);
        }
    }

    fn rules(app: &mut App) {
        app.component::<Stock>().replicate();
        app.component::<Priority>().replicate();
        app.add_player_message::<Pour>()
            .init_resource::<Accepted>()
            .add_systems(OnEnter(Screen::Playing), setup.run_if(in_charge))
            .add_systems(FixedUpdate, pour.run_if(in_charge));
    }

    fn game() -> Game {
        Game::new("station", "Station", "1").max_players(3)
    }

    #[test]
    fn a_guest_can_only_pour_once_from_their_own_can_and_late_arrivals_see_it() {
        let mut online = Playtest::online(2, game, rules);
        online.start();
        online
            .until("both see the full delivery", 10.0, |all| all.iter_mut().all(|copy| copy.all::<Stock>().len() == 3));
        let guest = online[1].world_mut();
        for owner in [0, 1, 1] {
            guest.commands().send_to_server(Pour { owner, order: 1 });
        }
        guest.flush();
        online.until("all three requests reached the host", 10.0, |all| {
            all[0].world().resource::<Accepted>().0.len() == 3
        });
        assert_eq!(online[0].world().resource::<Accepted>().0, [false, true, false]);
        let host = online[0].world_mut();
        for (can, stock) in host.query::<(&Can, &Stock)>().iter(host) {
            assert_eq!(stock.amount(Fuel), if can.owner == 0 { 3 } else { 2 });
        }

        let late = online.add(Playtest::new(game(), rules));
        online.join(late);
        let mut expected = station(0);
        expected.add(Fuel, 1).unwrap();
        online.until("everyone sees the station and both cans", 10.0, |all| {
            all.iter_mut().all(|copy| {
                let stock = copy.all::<Stock>();
                stock.len() == 3 && stock.contains(&&expected) && stock.contains(&&can(2)) && stock.contains(&&can(3))
            })
        });
        for copy in &mut online {
            assert_eq!(*copy.one::<Priority>(), Priority::Repairs);
        }
    }
}
