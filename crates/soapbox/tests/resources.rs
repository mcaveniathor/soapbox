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
    Credit,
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

// The station sets the terms. One request either settles now or leaves the
// same supplies available to the next customer on this tick.
#[derive(Clone, Copy)]
enum Offer {
    BuyKit,
    Barter,
    SellScrap,
}

impl Offer {
    fn trade(self, crew: &mut Stock, shop: &mut Stock) -> Result<(), ExchangeError<Supply>> {
        match self {
            Self::BuyKit => crew.exchange(shop, &[(Credit, 7)], &[(Kit, 1)]),
            Self::Barter => crew.exchange(shop, &[(Scrap, 3)], &[(Kit, 1)]),
            Self::SellScrap => crew.exchange(shop, &[(Scrap, 1)], &[(Credit, 5)]),
        }
    }
}

#[derive(Message)]
struct Order(Entity, Offer);

fn sell(
    mut orders: MessageReader<Order>,
    mut crews: Query<&mut Stock, Without<Priority>>,
    mut shops: Query<&mut Stock, With<Priority>>,
) {
    for &Order(who, offer) in orders.read() {
        let mut crew = crews.get_mut(who).unwrap();
        let mut shop = shops.single_mut().unwrap();
        let _ = offer.trade(&mut crew, &mut shop);
    }
}

fn supplies(credit_limit: u64, credits: u64, kits: u64) -> Stock {
    let mut stock = Stock::new([(Credit, credit_limit), (Kit, 2), (Scrap, 12), (Fuel, 4)]).unwrap();
    stock.add(Credit, credits).unwrap();
    stock.add(Kit, kits).unwrap();
    stock
}

fn market(stock: Stock) -> (Playtest, Entity) {
    let mut play = Playtest::new(Game::new("station", "Station", "1").tick_rate(4.0), |app| {
        let rules = (run_machines, sell).chain();
        #[cfg(feature = "multiplayer")]
        let rules = rules.run_if(in_charge);
        app.add_message::<Order>().add_cue::<MadeKit>().add_systems(FixedUpdate, rules);
    });
    play.start();
    let shop = play.world_mut().spawn((Priority::Repairs, stock)).id();
    (play, shop)
}

#[test]
fn the_first_buyer_with_room_gets_the_last_kit_if_the_till_has_room() {
    for (kits, limit) in [([0, 0], 7), ([2, 0], 7), ([2, 2], 7), ([0, 0], 6)] {
        for order in [[0, 1], [1, 0]] {
            let (mut play, shop) = market(supplies(limit, 0, 1));
            let buyers = kits.map(|n| play.world_mut().spawn(supplies(10, 10, n)).id());
            for i in order {
                play.world_mut().write_message(Order(buyers[i], Offer::BuyKit));
            }
            play.ticks(1);
            let winner = order.into_iter().find(|&i| kits[i] < 2 && limit >= 7);
            for (i, buyer) in buyers.into_iter().enumerate() {
                let bought = u64::from(winner == Some(i));
                let expected = supplies(10, 10 - 7 * bought, kits[i] + bought);
                assert_eq!(play.world().get::<Stock>(buyer), Some(&expected));
            }
            let sold = u64::from(winner.is_some());
            assert_eq!(play.world().get::<Stock>(shop), Some(&supplies(limit, 7 * sold, 1 - sold)));
        }
    }
}

#[test]
fn bartering_for_a_kit_supplies_the_workshop_for_its_next_cycle() {
    let mut stock = supplies(0, 0, 2);
    stock.add(Fuel, 1).unwrap();
    let (mut play, shop) = market(stock);
    play.world_mut()
        .entity_mut(shop)
        .insert(Machines { cycle: Timer::from_seconds(1.0, TimerMode::Repeating), lit: false });
    let mut crew = supplies(0, 0, 0);
    crew.add(Scrap, 3).unwrap();
    let buyer = play.world_mut().spawn(crew).id();
    play.world_mut().write_message(Order(buyer, Offer::Barter));
    play.ticks(3);
    assert_eq!(play.world().get::<Stock>(buyer), Some(&supplies(0, 0, 1)));
    let shop_stock = play.world().get::<Stock>(shop).unwrap();
    assert_eq!([Kit, Scrap, Fuel].map(|kind| shop_stock.amount(kind)), [1, 3, 1]);
    play.ticks(1);
    assert_eq!(play.world().get::<Stock>(shop), Some(&supplies(0, 0, 2)));
}

#[test]
fn a_sale_lets_the_station_pay_for_more_scrap() {
    let (mut play, shop) = market(supplies(20, 20, 1));
    let mut stock = supplies(30, 0, 0);
    stock.add(Scrap, 5).unwrap();
    let crew = play.world_mut().spawn(stock).id();
    for _ in 0..5 {
        play.world_mut().write_message(Order(crew, Offer::SellScrap));
    }
    play.ticks(1);
    let counts = |play: &Playtest, id| {
        let stock = play.world().get::<Stock>(id).unwrap();
        [Credit, Scrap, Kit].map(|kind| stock.amount(kind))
    };
    assert_eq!(counts(&play, crew), [20, 1, 0]);
    assert_eq!(counts(&play, shop), [0, 4, 1]);
    play.world_mut().write_message(Order(crew, Offer::BuyKit));
    play.world_mut().write_message(Order(crew, Offer::SellScrap));
    play.ticks(1);
    assert_eq!(counts(&play, crew), [18, 0, 1]);
    assert_eq!(counts(&play, shop), [2, 5, 0]);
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

    #[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct KitOffer {
        revision: u64,
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    struct Buy {
        revision: u64,
        order: u64,
    }

    #[derive(Component, Default)]
    struct LastOrder(u64);

    fn buy(
        mut requests: MessageReader<FromPlayer<Buy>>,
        mut buyers: Query<(&mut Stock, &mut LastOrder), With<Player>>,
        mut shops: Query<(&KitOffer, &mut Stock), Without<Player>>,
        mut accepted: ResMut<Accepted>,
    ) {
        for request in requests.read() {
            let Ok((mut buyer, mut last)) = buyers.get_mut(request.player) else { continue };
            let Ok((offer, mut shop)) = shops.single_mut() else { continue };
            let Buy { revision, order } = request.message;
            // A refused order stays refused if the guest sends it again with a new price.
            let fresh = order > last.0;
            last.0 = last.0.max(order);
            let sold = fresh && revision == offer.revision && Offer::BuyKit.trade(&mut buyer, &mut shop).is_ok();
            accepted.0.push(sold);
        }
    }

    fn shop_rules(app: &mut App) {
        app.component::<Stock>().replicate();
        app.component::<KitOffer>().replicate();
        app.add_player_message::<Buy>()
            .init_resource::<Accepted>()
            .add_observer(|enters: On<PlayerEnters>, mut commands: Commands| {
                commands.entity(enters.entity).insert((supplies(20, 20, 0), LastOrder::default()));
            })
            .add_systems(
                OnEnter(Screen::Playing),
                (|mut commands: Commands| {
                    commands.spawn_playing((
                        KitOffer { revision: 2 },
                        supplies(20, 0, 2),
                        Replicate::to_clients(NetworkTarget::All),
                    ));
                })
                .run_if(in_charge),
            )
            .add_systems(FixedUpdate, buy.run_if(in_charge));
    }

    #[test]
    fn stale_and_repeated_orders_never_charge_the_guest_and_late_arrivals_see_the_sale() {
        let mut online = Playtest::online(2, game, shop_rules);
        online.start();
        online.until("the guest sees the offer", 10.0, |all| !all[1].all::<KitOffer>().is_empty());
        let guest = online[1].world_mut();
        // Both sides could afford two sales. Only the second order is valid.
        for (order, revision) in [(1, 1), (1, 2), (2, 2), (2, 2)] {
            guest.commands().send_to_server(Buy { order, revision });
        }
        guest.flush();
        online.until("all orders were processed", 10.0, |all| all[0].world().resource::<Accepted>().0.len() == 4);
        assert_eq!(online[0].world().resource::<Accepted>().0, [false, false, true, false]);

        let late = online.add(Playtest::new(game(), shop_rules));
        online.join(late);
        online.until("everyone sees exactly one sale", 10.0, |all| {
            all.iter_mut().all(|copy| {
                let world = copy.world_mut();
                let mut listings = world.query::<(&KitOffer, &Stock)>();
                let mut buyers = world.query::<(&Player, &Stock)>();
                let Ok((offer, shop)) = listings.single(world) else { return false };
                offer.revision == 2
                    && *shop == supplies(20, 7, 1)
                    && buyers.iter(world).count() == 3
                    && buyers.iter(world).all(|(player, stock)| {
                        *stock == if player.slot == 1 { supplies(20, 13, 1) } else { supplies(20, 20, 0) }
                    })
            })
        });
    }
}
