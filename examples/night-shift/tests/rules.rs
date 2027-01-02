use night_shift::{Sensor, *};
use soapbox::{playtest::Playtest, prelude::*};

#[test]
fn every_floor_has_a_reachable_key_an_isolated_vault_and_a_way_back() {
    assert_ne!(Floor::generate(1).map, Floor::generate(2).map);
    for seed in 0..2048 {
        let floor = Floor::generate(seed);
        assert_eq!(floor, Floor::generate(seed));
        assert_eq!(floor.map.rooms().len(), 12);
        let locked = floor.routes(BAY, Stage::Search);
        assert!(locked.distance_to(floor.office).unwrap() >= 2);
        assert_eq!(locked.path_to(floor.vault), None);
        assert_eq!(locked.reachable().len(), 11);
        assert!(floor.map.neighbors(floor.vault).all(|r| locked.path_to(r).is_some()));
        let escape = floor.routes(floor.vault, Stage::Open);
        for &room in floor.map.rooms() {
            assert!(escape.path_to(room).is_some(), "stranded on seed {seed}");
        }
    }
}

fn press(play: &mut Playtest, order: Order) {
    let world = play.world_mut();
    world.commands().send_to_server(order);
    world.flush();
}

fn go(play: &mut Playtest, step: Vec2) {
    play.input(Walk(step.normalize()));
    // After an alarm, fight back while following the route.
    let ticks = step.length().round() as u32;
    for t in (0..ticks).step_by(FIRE_INTERVAL as usize) {
        if play.one::<Job>().alarmed {
            press(play, Order::Fire);
        }
        play.ticks((ticks - t).min(FIRE_INTERVAL));
    }
    play.input(Walk::default());
}

fn visit(play: &mut Playtest, room: IVec2) {
    let from = room_at(play.one::<Runner>().at);
    let stage = play.one::<Job>().stage;
    let path = play.one::<Floor>().routes(from, stage).path_to(room).unwrap();
    for pair in path.windows(2) {
        go(play, center(pair[1] - pair[0]));
        assert_eq!(play.one::<Runner>().at, center(pair[1]));
    }
}

#[test]
fn a_solo_runner_can_unlock_drop_recover_and_deliver_both_bags_then_play_a_new_floor() {
    let mut play = Playtest::new(game(), rules);
    play.start();
    let floor = play.one::<Floor>().clone();
    press(&mut play, Order::Use);
    play.input(Walk(Vec2::NAN));
    play.ticks(2);
    assert_eq!(play.one::<Runner>().at, center(BAY));
    go(&mut play, Vec2::NEG_X * 100.);
    assert_eq!(play.one::<Runner>().at, center(BAY) - Vec2::X * 34.);
    go(&mut play, Vec2::X * 34.);
    let outside = floor.map.neighbors(floor.vault).next().unwrap();
    visit(&mut play, outside);
    let toward = center(floor.vault - outside);
    let approach = toward * 0.5 - toward.normalize() * 8.;
    go(&mut play, toward);
    press(&mut play, Order::Use);
    play.ticks(2);
    assert_eq!(play.one::<Job>().stage, Stage::Search);
    assert_eq!(play.one::<Runner>().at, center(outside) + approach);
    go(&mut play, -approach);
    visit(&mut play, floor.office);
    press(&mut play, Order::Use);
    play.ticks(2);
    assert_eq!(play.one::<Job>().stage, Stage::Card);
    visit(&mut play, outside);
    go(&mut play, approach);
    press(&mut play, Order::Use);
    play.ticks(2);
    assert_eq!(play.one::<Job>().stage, Stage::Open);
    go(&mut play, toward - approach);
    for remaining in [1, 0] {
        visit(&mut play, floor.vault);
        press(&mut play, Order::Use);
        play.ticks(2);
        let held = |p: &mut Playtest| p.all::<Item>().iter().filter(|i| i.in_hands_of() == Some(0)).count();
        assert_eq!(held(&mut play), 1);
        visit(&mut play, outside);
        press(&mut play, Order::Drop);
        play.ticks(2);
        assert_eq!(held(&mut play), 0);
        assert!(play.all::<Bag>().iter().any(|b| b.at == center(outside)));
        press(&mut play, Order::Use);
        play.ticks(2);
        visit(&mut play, BAY);
        press(&mut play, Order::Use);
        press(&mut play, Order::Use);
        play.ticks(2);
        assert_eq!(play.all::<Bag>().len(), remaining);
        assert!(!play.one::<Job>().complete());
        if remaining == 0 {
            play.ticks(64);
            assert!(play.one::<Job>().complete());
        }
    }
    press(&mut play, Order::Use);
    press(&mut play, Order::Use);
    // Let the local transport finish closing before starting another match.
    play.ticks(8);
    assert_eq!(*play.world().resource::<State<Screen>>().get(), Screen::Menu);
    assert!(play.all::<Floor>().is_empty());
    play.start();
    assert_ne!(play.one::<Floor>().map, floor.map);
    assert_eq!(play.one::<Job>(), &Job::default());
}

#[test]
fn a_guest_can_get_the_card_and_a_late_arrival_sees_the_floor_access_and_alarm() {
    let floor = (2..500)
        .map(Floor::generate)
        .find(|f| f.office == IVec2::ZERO && f.routes(BAY, Stage::Search).distance_to(f.office) == Some(2))
        .unwrap();
    let mut online = Playtest::online(2, game, record_signals);
    online[0].world_mut().insert_resource(Seed(floor.seed));
    online.start();
    online[1].input(Walk(Vec2::X));
    online
        .until("guest reaches office", 8., |all| all[0].all::<Runner>().iter().any(|p| p.slot == 1 && p.at.x >= -10.));
    online[1].input(Walk::default());
    press(&mut online[1], Order::Use);
    online.until("crew shares access", 8., |all| {
        all.iter_mut().all(|p| p.all::<Job>().iter().any(|j| j.stage == Stage::Card))
    });
    online.until("waiting in the office raises the alarm on both copies", 12., |all| {
        all.iter_mut().all(|p| p.one::<Job>().alarmed)
    });
    online.until("the alarm cue identifies a local observer on each copy", 3., |all| {
        all.iter().all(|p| {
            let world = p.world();
            matches!(world.resource::<Signals>().alarms.as_slice(), [Some(id)] if world.get::<Watch>(*id).is_some())
        })
    });
    let late = online.add(Playtest::new(game(), record_signals));
    online.join(late);
    online.until("new player has same floor, card and security", 8., |all| {
        all.iter_mut().all(|p| {
            p.all::<Floor>() == [&floor]
                && p.all::<Job>().iter().any(|j| j.stage == Stage::Card && j.alarmed)
                && p.all::<Watch>().iter().filter(|w| w.sensor == Sensor::Guard).count() == 2
                && p.all::<Watch>().iter().filter(|w| w.sensor == Sensor::Camera).count() == 2
                && p.all::<Bag>().len() == 2
        })
    });
    assert!(online[late].world().resource::<Signals>().alarms.is_empty());
}

#[test]
fn replacing_the_seed_between_jobs_starts_a_new_sequence() {
    let mut play = Playtest::new(game(), rules);
    for seed in [1, 41, 41] {
        play.world_mut().insert_resource(Seed(seed));
        play.start();
        assert_eq!(play.one::<Floor>(), &Floor::generate(seed));
        play.world_mut().commands().leave_match();
        play.world_mut().flush();
        play.ticks(8);
    }
}

// A straight hall lets both players drive into the door without timing turns over UDP.
fn hall() -> Floor {
    (0..10_000)
        .map(Floor::generate)
        .find(|floor| {
            floor.vault == IVec2::new(2, 0)
                && floor.office.y == 0
                && floor.routes(BAY, Stage::Open).distance_to(floor.vault) == Some(4)
        })
        .expect("a straight route through the office to the vault")
}

fn runner_x(copy: &mut Playtest, slot: usize) -> f32 {
    copy.all::<Runner>().iter().find(|p| p.slot == slot).unwrap().at.x
}

fn predicted_x(guest: &mut Playtest) -> f32 {
    let world = guest.world_mut();
    world.query_filtered::<&Runner, (With<Predicted>, With<Controlled>)>().single(world).unwrap().at.x
}

fn bag_state(copy: &mut Playtest, number: usize) -> Option<(Vec2, Option<usize>)> {
    let world = copy.world_mut();
    world
        .query::<(&Bag, &Item)>()
        .iter(world)
        .find(|(bag, _)| bag.number == number)
        .map(|(bag, item)| (bag.at, item.in_hands_of()))
}

#[test]
fn the_guest_stops_at_the_lock_and_leaves_a_recoverable_bag_on_disconnect() {
    let floor = hall();
    let vault = center(floor.vault);
    let office = center(floor.office);
    let stop = vault.x - SIZE.x / 2. - 8.;
    let mut online = Playtest::online(2, game, rules);
    online[0].world_mut().insert_resource(Seed(floor.seed));
    online.start();
    for player in &mut online {
        player.input(Walk(Vec2::X));
    }
    online.until("guest reaches the card", 8., |all| runner_x(&mut all[0], 1) >= office.x - 8.);
    online[1].input(Walk::default());
    press(&mut online[1], Order::Use);
    online.until("both see the card", 8., |all| all.iter_mut().all(|p| p.one::<Job>().stage == Stage::Card));
    online[1].input(Walk(Vec2::X));
    online.until("both press against the locked door", 8., |all| {
        assert!(predicted_x(&mut all[1]) <= stop);
        runner_x(&mut all[0], 0) == stop && runner_x(&mut all[0], 1) == stop && predicted_x(&mut all[1]) == stop
    });
    online[0].input(Walk::default());
    // Keep walking on the guest for several more ticks, including prediction.
    for _ in 0..12 {
        online.frame();
        assert_eq!(predicted_x(&mut online[1]), stop);
        assert_eq!(runner_x(&mut online[0], 1), stop);
    }

    press(&mut online[0], Order::Use);
    online.until("guest walks through after the host unlocks", 6., |all| {
        if all[1].one::<Job>().stage != Stage::Open {
            assert_eq!(predicted_x(&mut all[1]), stop);
        }
        runner_x(&mut all[0], 1) >= vault.x - 19. && predicted_x(&mut all[1]) > stop
    });
    online[1].input(Walk::default());
    press(&mut online[1], Order::Use);
    let pickup = vault - Vec2::X * 10.;
    online.until("guest carries the west bag", 5., |all| {
        all.iter_mut().all(|p| bag_state(p, 0) == Some((pickup, Some(1))))
    });
    online[1].input(Walk(Vec2::NEG_X));
    online.until("guest carries it away from the vault", 5., |all| runner_x(&mut all[0], 1) < stop);
    let guest = online[1].world_mut();
    guest.commands().leave_match();
    guest.flush();
    online.until("the bag is free at its last pickup spot", 8., |all| {
        all[0].all::<Runner>().len() == 1 && bag_state(&mut all[0], 0) == Some((pickup, None))
    });
    online[0].input(Walk(Vec2::X));
    online.until("host reaches the recovered bag", 5., |all| runner_x(&mut all[0], 0) >= pickup.x - 6.);
    online[0].input(Walk::default());
    press(&mut online[0], Order::Use);
    online.until("host picks up the same bag", 5., |all| bag_state(&mut all[0], 0) == Some((pickup, Some(0))));
    assert_eq!(bag_state(&mut online[0], 1), Some((vault + Vec2::X * 10., None)));
}

#[derive(Resource, Default)]
struct Signals {
    sounds: Vec<Vec2>,
    alarms: Vec<Option<Entity>>,
}

fn record_signals(app: &mut App) {
    rules(app);
    app.init_resource::<Signals>().add_observer(|cue: On<Cue<Signal>>, mut log: ResMut<Signals>| match cue.what {
        Signal::Sound(at) => log.sounds.push(at),
        Signal::Alarm(_) => log.alarms.push(cue.by),
        Signal::Shot { .. } | Signal::Revived(_) | Signal::Support(..) => {}
    });
}

fn security_job() -> Playtest {
    let mut play = Playtest::new(game(), record_signals);
    play.world_mut().insert_resource(Seed(17));
    play.start();
    play
}

#[test]
fn a_bay_whistle_is_visible_but_inaudible_to_guards_and_recharges_on_tick_64() {
    let mut play = security_job();
    press(&mut play, Order::Whistle);
    play.ticks(63);
    press(&mut play, Order::Whistle);
    play.ticks(1);
    assert_eq!(play.world().resource::<Signals>().sounds, [center(BAY)]);
    press(&mut play, Order::Whistle);
    play.ticks(1);
    assert_eq!(play.world().resource::<Signals>().sounds, [center(BAY); 2]);
    assert!(play.all::<Watch>().iter().all(|w| w.investigating.is_none()));
}

#[test]
fn the_host_limits_guest_whistles_and_both_copies_see_each_accepted_sound() {
    let mut online = Playtest::online(2, game, record_signals);
    online[0].world_mut().insert_resource(Seed(17));
    online.start();
    online.until("guest has its runner and the patrols", 5., |all| {
        all[1].all::<Runner>().len() == 2 && all[1].all::<Watch>().len() == 4
    });
    let guest = online[1].world_mut();
    let (guard, start) = guest
        .query::<(Entity, &Watch)>()
        .iter(guest)
        .find(|(_, w)| w.sensor == Sensor::Guard)
        .map(|(id, w)| (id, w.at))
        .unwrap();
    let at = online[0].all::<Runner>().into_iter().find(|r| r.slot == 1).unwrap().at;
    press(&mut online[1], Order::Whistle);
    press(&mut online[1], Order::Whistle);
    online.until("host accepts a guest whistle", 3., |all| !all[0].world().resource::<Signals>().sounds.is_empty());
    let accepted = online[0].tick();
    online.until("the patrol moves on the guest and the host cooldown expires", 3., |all| {
        all[0].tick() >= accepted + 64 && all[1].world().get::<Watch>(guard).unwrap().at != start
    });
    for copy in &online {
        assert_eq!(copy.world().resource::<Signals>().sounds, [at]);
    }
    press(&mut online[1], Order::Whistle);
    online.until("both hear the next guest whistle", 3., |all| {
        all.iter().all(|p| p.world().resource::<Signals>().sounds == [at; 2])
    });
}

#[test]
fn replaying_the_same_inputs_reproduces_every_watch_and_the_job() {
    let mut a = security_job();
    let mut b = security_job();
    for tick in 0..512 {
        for play in [&mut a, &mut b] {
            match tick {
                0 => play.input(Walk(Vec2::X)),
                70 => press(play, Order::Whistle),
                252 => {
                    play.input(Walk::default());
                    press(play, Order::Use);
                }
                _ => {}
            }
            play.ticks(1);
        }
        assert_eq!(a.all::<Watch>(), b.all::<Watch>(), "tick {tick}");
        assert_eq!(a.one::<Job>(), b.one::<Job>(), "tick {tick}");
    }
    assert_eq!(a.one::<Job>().stage, Stage::Card);
    assert!(a.one::<Job>().alarmed);
}

#[test]
fn sneaking_is_silent_and_a_whistle_draws_guards_until_they_finish_searching() {
    let mut play = security_job();
    play.input(Walk(Vec2::X * 0.5));
    play.ticks(132);
    play.input(Walk::default());
    let at = play.one::<Runner>().at;
    assert_eq!(at, center(BAY) + Vec2::X * 66.);
    assert!(play.world().resource::<Signals>().sounds.is_empty());
    assert!(play.all::<Watch>().iter().all(|w| w.investigating.is_none()));
    press(&mut play, Order::Whistle);
    press(&mut play, Order::Whistle);
    play.ticks(2);
    assert_eq!(play.world().resource::<Signals>().sounds, [at]);
    assert!(play.all::<Watch>().iter().any(|w| w.investigating == Some(room_at(at))));
    assert!(play.all::<Watch>().iter().all(|w| w.sensor == Sensor::Guard || w.investigating.is_none()));
    go(&mut play, Vec2::NEG_X * 66.);
    assert_eq!(play.world().resource::<Signals>().sounds, [at, at - Vec2::X * 22.]);
    play.ticks(700);
    assert!(!play.one::<Job>().alarmed);
    assert!(play.all::<Watch>().iter().all(|w| w.investigating.is_none() && w.suspicion == 0.));
}

#[test]
fn a_sustained_sighting_raises_one_alarm_and_the_bay_is_safe() {
    let mut play = security_job();
    play.ticks(768);
    assert!(play.all::<Watch>().iter().all(|w| w.suspicion == 0.));
    // Start a sighting at point blank range, independent of route timing.
    let guard = play.all::<Watch>().into_iter().find(|w| w.sensor == Sensor::Guard).unwrap().at;
    let world = play.world_mut();
    world.query::<&mut Runner>().single_mut(world).unwrap().at = guard;
    play.ticks(95);
    assert!(!play.one::<Job>().alarmed);
    assert!(play.all::<Watch>().iter().any(|w| w.suspicion == 95. / 96.));
    play.ticks(1);
    assert!(play.one::<Job>().alarmed);
    play.ticks(128);
    assert_eq!(play.world().resource::<Signals>().alarms.len(), 1);
    let world = play.world_mut();
    world.query::<&mut Runner>().single_mut(world).unwrap().at = center(BAY);
    play.ticks(96);
    assert!(play.all::<Watch>().iter().all(|w| w.suspicion == 0.));
    assert!(play.one::<Job>().alarmed);
}

// Same route twice. On the loud run move as soon as the camera calls the guards.
fn take_on_seed_zero(wait_for_alarm: bool) -> u32 {
    let mut play = Playtest::new(game(), rules);
    play.world_mut().insert_resource(Seed(0));
    play.start();
    let floor = play.one::<Floor>().clone();
    visit(&mut play, floor.office);
    press(&mut play, Order::Use);
    play.ticks(2);
    if wait_for_alarm {
        play.until("office camera triggers the alarm", 12., |world| {
            world.query::<&Job>().single(world).unwrap().alarmed
        });
    }
    let outside = floor.map.neighbors(floor.vault).next().unwrap();
    visit(&mut play, outside);
    let toward = center(floor.vault - outside);
    let approach = toward * 0.5 - toward.normalize() * 8.;
    go(&mut play, approach);
    press(&mut play, Order::Use);
    play.ticks(2);
    go(&mut play, toward - approach);
    for trip in 1..=2 {
        visit(&mut play, floor.vault);
        press(&mut play, Order::Use);
        play.ticks(2);
        visit(&mut play, BAY);
        press(&mut play, Order::Use);
        play.ticks(2);
        if trip == 1 {
            assert_eq!(play.one::<Job>().payout(), 10_000);
        }
    }
    play.ticks(64);
    assert!(play.one::<Job>().complete());
    play.one::<Job>().payout()
}

#[test]
fn the_crew_can_finish_after_an_alarm_but_only_a_quiet_job_earns_the_bonus() {
    assert_eq!(take_on_seed_zero(false), 25_000);
    assert_eq!(take_on_seed_zero(true), 20_000);
}
