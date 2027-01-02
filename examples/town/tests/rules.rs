//! Each plan goes through the same order queue as a mouse click.
use soapbox::playtest::Playtest;
use soapbox::prelude::*;
use town::{
    DAY, HALL,
    Lot::*,
    Order::{self, Build, Speed},
    Pace, SLOT, Town, WIDTH, game, rules,
};

fn at(x: usize, y: usize) -> usize {
    y * WIDTH + x
}

fn send(play: &mut Playtest, orders: impl IntoIterator<Item = Order>) {
    for order in orders {
        play.world_mut().write_message(order);
    }
    play.ticks(1);
}

fn paused() -> Playtest {
    let mut play = Playtest::new(game(), rules);
    play.start();
    send(&mut play, [Speed(Pace::Paused)]);
    play
}

fn build_for(play: &mut Playtest, ticks: u32) {
    send(play, [Speed(Pace::Normal)]);
    play.ticks(ticks - 1);
    send(play, [Speed(Pace::Paused)]);
}

#[test]
fn clearing_a_paused_project_refunds_the_reservation() {
    let mut play = paused();
    let before = play.one::<Town>().clone();
    send(&mut play, [Build(at(10, 4), Home)]);
    play.ticks(80);
    assert_eq!(play.one::<Town>().projects().len(), 1);
    send(&mut play, [Build(at(10, 4), Grass)]);
    assert_eq!(*play.one::<Town>(), before);
}

#[test]
fn invalid_orders_leave_the_map_and_both_balances_untouched() {
    let mut play = paused();
    let town = play.one::<Town>().clone();
    let sites = [(0, Home), (HALL, Grass), (at(10, 3), Home), (at(9, 4), Road), (at(10, 4), Hall), (usize::MAX, Road)];
    for &(i, tool) in &sites {
        assert!(town.check(i, tool).is_err());
    }
    send(&mut play, sites.map(|(i, tool)| Build(i, tool)));
    play.ticks(DAY);
    assert_eq!(*play.one::<Town>(), town);
    let world = play.world_mut();
    world.query::<&mut Town>().single_mut(world).unwrap().coins = 17;
    send(&mut play, [Build(at(10, 4), Home)]);
    assert_eq!(play.one::<Town>().coins, 17);
    assert_eq!(play.one::<Town>().lots()[at(10, 4)], Grass);
}

#[test]
fn two_valid_previews_cannot_spend_the_same_timber() {
    let mut play = paused();
    let world = play.world_mut();
    world.query::<&mut Town>().single_mut(world).unwrap().lumber.set_charges(5);
    let first = at(10, 4);
    let second = at(4, 3);
    let town = play.one::<Town>();
    assert_eq!(town.check(first, Home), Ok(()));
    assert_eq!(town.check(second, Home), Ok(()));
    let before = town.lots()[second];
    send(&mut play, [Build(first, Home), Build(second, Home)]);
    build_for(&mut play, 64);
    let town = play.one::<Town>();
    assert_eq!((town.lots()[first], town.lots()[second]), (Home, before));
    assert_eq!((town.coins, town.lumber.charges()), (117, 0));
    assert_eq!(town.check(second, Home), Err("Wait for more timber"));
}

#[test]
fn a_broken_road_takes_its_houses_offline_until_reconnected() {
    let mut play = paused();
    let road = at(10, 4);
    let home = at(10, 3);
    send(&mut play, [Build(road, Road), Build(home, Home)]);
    build_for(&mut play, 64);
    let town = play.one::<Town>();
    assert_eq!((town.coins, town.lumber.charges(), town.network().economy.beds), (114, 37, 16));
    send(&mut play, [Build(road, Grass)]);
    let town = play.one::<Town>();
    assert_eq!(town.coins, 115);
    assert_eq!(town.lots()[home], Home);
    let e = town.network().economy;
    assert_eq!((e.offline, e.beds), (1, 12));
    send(&mut play, [Build(road, Road)]);
    let e = play.one::<Town>().network().economy;
    assert_eq!((e.offline, e.beds), (0, 16));
    assert!(!town::neighbors(WIDTH - 1).any(|n| n == WIDTH));
}

#[test]
fn a_park_improves_only_nearby_cottages_and_bonuses_do_not_stack() {
    let mut play = paused();
    send(&mut play, [Build(at(5, 5), Park)]);
    build_for(&mut play, 64);
    // One home is two blocks north and another is one block east.
    assert_eq!(play.one::<Town>().network().economy.beds, 16);
    send(&mut play, [Build(at(4, 3), Park)]);
    build_for(&mut play, 64);
    assert_eq!(play.one::<Town>().network().economy.beds, 16);
}

#[test]
fn clearing_the_same_woods_again_cannot_farm_timber() {
    let mut play = paused();
    let town = play.one::<Town>();
    let i = town.lots().iter().enumerate().position(|(i, &lot)| lot == Grove && town.check(i, Road).is_ok()).unwrap();
    send(&mut play, [Build(i, Road)]);
    let wood = play.one::<Town>().lumber.charges();
    assert!((44..=47).contains(&wood));
    send(&mut play, [Build(i, Grass), Build(i, Road)]);
    assert_eq!(play.one::<Town>().lumber.charges(), wood);
}

#[test]
fn three_times_speed_runs_the_same_economy_in_a_third_of_the_ticks() {
    let mut slow = paused();
    let mut fast = paused();
    send(&mut slow, [Speed(Pace::Normal)]);
    slow.ticks(3 * DAY - 1);
    send(&mut fast, [Speed(Pace::Fast)]);
    fast.ticks(DAY - 1);
    for play in [&mut slow, &mut fast] {
        send(play, [Speed(Pace::Paused)]);
    }
    assert_eq!(slow.one::<Town>(), fast.one::<Town>());
    let t = slow.one::<Town>();
    assert_eq!((t.day, t.coins, t.residents, t.lumber.charges()), (4, 167, 12, 63));
}

#[test]
fn a_saved_town_resumes_with_the_same_map_and_production_clock() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = paused();
    send(&mut play, [Build(at(10, 4), Mill), Speed(Pace::Normal)]);
    play.ticks(30);
    send(&mut play, [Speed(Pace::Paused)]);
    let saves = SaveGames::in_dir(dir.path());
    saves.save(SLOT, play.one::<Town>()).unwrap();
    let mut other = Playtest::new(game(), rules);
    other.world_mut().insert_resource(saves);
    town::resume(other.world_mut()).unwrap();
    other.ticks(2);
    assert_eq!(other.one::<Town>(), play.one::<Town>());
    for p in [&mut play, &mut other] {
        send(p, [Speed(Pace::Normal)]);
        p.ticks(DAY);
    }
    assert_eq!(other.one::<Town>(), play.one::<Town>());
    let mut invalid = play.one::<Town>().clone();
    invalid.lumber.set_charges(121);
    assert!(invalid.validate().is_err());
}

#[test]
fn the_town_can_earn_its_charter_and_keep_playing() {
    let mut play = paused();
    send(&mut play, [Speed(Pace::Fast)]);
    play.ticks(10 * DAY);
    let mut plans = vec![Speed(Pace::Paused)];
    for (x, y) in [(10, 4), (11, 4), (12, 4), (3, 4), (7, 5), (7, 6), (7, 7)] {
        plans.push(Build(at(x, y), Road));
    }
    for (x, y, lot) in [
        (10, 3, Market),
        (11, 3, Market),
        (11, 5, Farm),
        (12, 5, Farm),
        (5, 5, Park),
        (3, 3, Home),
        (3, 5, Home),
        (4, 3, Home),
        (10, 5, Home),
        (12, 3, Home),
    ] {
        plans.push(Build(at(x, y), lot));
    }
    send(&mut play, plans);
    build_for(&mut play, 640);
    let town = play.one::<Town>();
    assert!(!town.chartered);
    assert_eq!(town.network().economy.capacity(), 32);
    send(&mut play, [Speed(Pace::Fast)]);
    play.ticks(4 * DAY);
    let town = play.one::<Town>();
    assert!(town.chartered);
    assert_eq!(town.residents, 32);
    send(&mut play, [Build(at(12, 5), Grass)]);
    play.ticks(DAY);
    let town = play.one::<Town>();
    assert!(town.chartered);
    assert!(town.residents < 32);
}
