use night_shift::{Sensor, *};
use soapbox::{
    multiplayer::{BadNetwork, MultiplayerSettings},
    playtest::{OnlinePlaytest, Playtest},
    prelude::*,
};
use std::time::Duration;

fn press(play: &mut Playtest, order: Order) {
    let world = play.world_mut();
    world.commands().send_to_server(order);
    world.flush();
}

fn sidearm() -> Playtest {
    let mut play = Playtest::new(game(), rules);
    play.world_mut().insert_resource(Seed(17));
    play.start();
    play
}

// Keep the west guard so other sightings can't affect hit timing.
fn encounter(play: &mut Playtest, slot: usize) -> Vec2 {
    let world = play.world_mut();
    let others: Vec<_> = world
        .query::<(Entity, &Watch)>()
        .iter(world)
        .filter(|(_, w)| w.sensor != Sensor::Guard || room_at(w.at) != IVec2::NEG_X)
        .map(|(id, _)| id)
        .collect();
    for id in others {
        world.despawn(id);
    }
    let at = center(IVec2::NEG_X) - Vec2::X * 16.;
    world.query::<&mut Runner>().iter_mut(world).find(|r| r.slot == slot).unwrap().at = at;
    at
}

#[test]
fn shots_need_a_target_and_four_spaced_hits_disable_a_guard_temporarily() {
    let mut play = sidearm();
    press(&mut play, Order::Fire);
    play.ticks(1);
    assert!(play.one::<Gear>().gun.is_full());
    assert!(!play.one::<Job>().alarmed);
    encounter(&mut play, 0);
    press(&mut play, Order::Fire);
    press(&mut play, Order::Fire);
    play.ticks(1);
    assert!(play.one::<Job>().alarmed);
    assert_eq!(play.one::<Gear>().gun.charges(), 5);
    assert_eq!(play.one::<Guard>().health.current(), 3);
    play.ticks(FIRE_INTERVAL - 2);
    press(&mut play, Order::Fire);
    play.ticks(1);
    assert_eq!(play.one::<Guard>().health.current(), 3);
    for hp in [2, 1] {
        press(&mut play, Order::Fire);
        play.ticks(FIRE_INTERVAL);
        assert_eq!(play.one::<Guard>().health.current(), hp);
    }
    press(&mut play, Order::Fire);
    play.ticks(1);
    assert!(play.one::<Guard>().health.is_dead());
    assert_eq!(play.one::<Guard>().recovery, RECOVERY);
    press(&mut play, Order::Reload);
    play.ticks(RELOAD);
    assert_eq!(play.one::<Gear>().gun.reload_remaining(), 1);
    assert_eq!(play.one::<Gear>().gun.charges(), 2);
    play.ticks(1);
    assert!(play.one::<Gear>().gun.is_full());
    play.ticks(RECOVERY - RELOAD - 2);
    assert_eq!(play.one::<Guard>().recovery, 1);
    assert_eq!(play.one::<Gear>().health.current(), 4);
    play.ticks(1);
    assert_eq!(play.one::<Guard>().health.current(), 4);
    assert_eq!(play.one::<Guard>().aim.elapsed(), 1);
    play.ticks(AIM - 1);
    assert_eq!(play.one::<Gear>().health.current(), 3);
}

#[test]
fn the_last_round_starts_a_reload_that_extra_presses_cannot_skip_or_extend() {
    let mut play = sidearm();
    encounter(&mut play, 0);
    let world = play.world_mut();
    world.query::<&mut Gear>().single_mut(world).unwrap().gun.set_charges(1);
    press(&mut play, Order::Fire);
    play.ticks(1);
    assert_eq!(play.one::<Gear>().gun.reload_remaining(), RELOAD);
    assert!(play.one::<Gear>().gun.is_empty());
    play.ticks(RELOAD - 2);
    press(&mut play, Order::Reload);
    press(&mut play, Order::Fire);
    play.ticks(1);
    assert_eq!(play.one::<Guard>().health.current(), 3);
    assert_eq!(play.one::<Gear>().gun.reload_remaining(), 1);
    press(&mut play, Order::Fire);
    play.ticks(1);
    assert_eq!(play.one::<Guard>().health.current(), 2);
    assert_eq!(play.one::<Gear>().gun.charges(), 5);
}

#[test]
fn cover_breaks_guard_aim_and_a_solo_wipe_ends_the_job_without_payout() {
    let mut play = sidearm();
    let at = encounter(&mut play, 0);
    press(&mut play, Order::Fire);
    play.ticks(63);
    assert_eq!(play.one::<Guard>().aim.elapsed(), 63);
    assert_eq!(play.one::<Gear>().health.current(), 4);
    let world = play.world_mut();
    world.query::<&mut Runner>().single_mut(world).unwrap().at = center(BAY);
    play.ticks(1);
    assert_eq!(play.one::<Guard>().aim.elapsed(), 0);
    let world = play.world_mut();
    world.query::<&mut Runner>().single_mut(world).unwrap().at = at;
    press(&mut play, Order::Fire);
    play.ticks(64);
    assert_eq!(play.one::<Gear>().health.current(), 3);
    play.ticks(192);
    assert!(play.one::<Job>().failed);
    assert!(!play.one::<Job>().complete());
    assert_eq!(play.one::<Job>().payout(), 0);
    press(&mut play, Order::Use);
    play.ticks(8);
    assert_eq!(*play.world().resource::<State<Screen>>().get(), Screen::Menu);
}

#[test]
fn a_guest_can_fight_drop_a_bag_when_downed_and_get_revived_by_the_host() {
    let mut online = OnlinePlaytest::of([0, 1].map(|_| {
        let mut copy = Playtest::new(game(), rules);
        copy.world_mut().resource_mut::<MultiplayerSettings>().bad_network =
            Some(BadNetwork { delay: Duration::from_millis(50), ..default() });
        copy
    }));
    online.host();
    online.join(1);
    online[0].world_mut().insert_resource(Seed(17));
    online.start();
    online.until("both players spawn", 5., |all| all.iter_mut().all(|p| p.all::<Gear>().len() == 2));
    let at = encounter(&mut online[0], 1);
    // Stage an injured carrier in the hall, then use real network orders and guard fire.
    let world = online[0].world_mut();
    world.query::<&mut Job>().single_mut(world).unwrap().stage = Stage::Open;
    world.query::<&mut Bag>().iter_mut(world).find(|b| b.number == 0).unwrap().at = at;
    let (_, mut kit) = world.query::<(&Runner, &mut Gear)>().iter_mut(world).find(|(r, _)| r.slot == 1).unwrap();
    damage(&mut kit.health, 3);
    press(&mut online[1], Order::Use);
    online.until("guest has the bag", 5., |all| {
        all.iter_mut().all(|p| p.all::<Item>().iter().any(|i| i.in_hands_of() == Some(1)))
    });
    press(&mut online[1], Order::Fire);
    online.until("the guest's shot hit on both copies", 5., |all| {
        all.iter_mut().all(|p| p.one::<Job>().alarmed && p.all::<Guard>().iter().any(|g| g.health.current() == 3))
    });
    online.until("guest is down and the bag is on the floor", 5., |all| {
        all.iter_mut().all(|p| {
            p.all::<Gear>().iter().any(|g| g.health.is_dead())
                && p.all::<Item>().iter().all(|i| i.in_hands_of().is_none())
                && p.all::<Bag>().iter().any(|b| b.number == 0 && b.at == at)
        })
    });
    assert!(!online[0].one::<Job>().finished());
    press(&mut online[1], Order::Use);
    press(&mut online[1], Order::Fire);
    online[1].input(Walk(Vec2::Y));
    press(&mut online[0], Order::Use);
    online.run(0.30);
    assert!(online[1].mine::<Runner>().unwrap().down);
    assert_eq!(online[1].mine::<Runner>().unwrap().at, at);
    let world = online[0].world_mut();
    let (guest, gear) = world.query::<(&Runner, &Gear)>().iter(world).find(|(r, _)| r.slot == 1).unwrap();
    assert_eq!(guest.at, at);
    assert!(gear.health.is_dead());
    assert_eq!(gear.gun.charges(), 5);
    assert!(world.query::<&Item>().iter(world).all(|i| i.held.is_none()));
    world.query::<&mut Runner>().iter_mut(world).find(|r| r.slot == 0).unwrap().at = at - Vec2::X * 8.;
    online[1].input(Walk::default());
    press(&mut online[0], Order::Use);
    online.until("reviving", 2., |all| all[0].mine::<Gear>().unwrap().revive.is_some());
    let world = online[0].world_mut();
    world.query::<&mut Runner>().iter_mut(world).find(|r| r.slot == 0).unwrap().at = at - Vec2::X * 30.;
    online.run(0.6);
    assert!(online[0].mine::<Gear>().unwrap().revive.is_none());
    assert!(online[1].mine::<Runner>().unwrap().down);
    let world = online[0].world_mut();
    world.query::<&mut Runner>().iter_mut(world).find(|r| r.slot == 0).unwrap().at = at - Vec2::X * 8.;
    press(&mut online[0], Order::Use);
    online.until("revive takes priority over the loose bag", 5., |all| {
        all.iter_mut().all(|p| {
            p.all::<Gear>().iter().any(|g| g.health.current() == 2) && p.all::<Item>().iter().all(|i| i.held.is_none())
        })
    });
    assert_eq!(online[1].mine::<Gear>().unwrap().health.current(), 2);
    online.until("movement resumes after the revive", 3., |all| {
        all[1].input(Walk(Vec2::Y));
        let predicted = all[1].mine::<Runner>().unwrap();
        !predicted.down
            && predicted.at.y > at.y + 2.
            && all[0].all::<Runner>().iter().any(|r| r.slot == 1 && r.at.y > at.y + 2.)
    });
}

#[test]
fn one_magazine_cannot_silence_both_guards_on_seed_17() {
    let mut play = sidearm();
    play.input(Walk(Vec2::X));
    play.ticks(68);
    play.input(Walk::default());
    assert!(!play.one::<Job>().alarmed);
    for _ in 0..6 {
        press(&mut play, Order::Fire);
        play.ticks(FIRE_INTERVAL);
    }
    assert_eq!(play.all::<Guard>().iter().filter(|g| g.health.is_dead()).count(), 1);
    assert!(play.one::<Gear>().gun.is_empty());
    assert_eq!(play.one::<Gear>().spares, 1);
    assert!(!play.one::<Gear>().health.is_injured());
    play.ticks(40);
    assert_eq!(play.one::<Gear>().health.current(), 3);
    assert!(play.one::<Gear>().gun.reload_remaining() > 0);
}

#[test]
fn a_disabled_guard_ignores_whistles_and_resumes_its_beat_without_a_stale_target() {
    let mut play = sidearm();
    let at = encounter(&mut play, 0);
    for _ in 0..3 {
        press(&mut play, Order::Fire);
        play.ticks(FIRE_INTERVAL);
        assert_eq!(play.one::<Watch>().investigating, Some(room_at(at)));
    }
    press(&mut play, Order::Fire);
    play.ticks(1);
    let post = play.one::<Watch>().at;
    assert_eq!(play.one::<Watch>().investigating, None);
    // The adjacent room is in whistle range. Leave before the guard wakes.
    let world = play.world_mut();
    world.query::<&mut Runner>().single_mut(world).unwrap().at = Vec2::ZERO;
    press(&mut play, Order::Whistle);
    play.ticks(2);
    let world = play.world_mut();
    world.query::<&mut Runner>().single_mut(world).unwrap().at = center(BAY);
    play.ticks(RECOVERY - 3);
    assert_eq!(play.one::<Watch>().at, post);
    assert_eq!(play.one::<Watch>().investigating, None);
    play.ticks(1);
    assert_eq!(play.one::<Watch>().investigating, None);
    assert_eq!(play.one::<Watch>().suspicion, 0.);
    play.ticks(40);
    assert!(play.one::<Watch>().at.x > post.x);
    assert_eq!(play.one::<Watch>().investigating, None);
}

#[test]
fn partial_reloads_spend_one_spare_and_only_the_bay_restocks_them() {
    let mut play = sidearm();
    encounter(&mut play, 0);
    for spare in [1, 0] {
        press(&mut play, Order::Fire);
        play.ticks(1);
        press(&mut play, Order::Reload);
        press(&mut play, Order::Reload);
        play.ticks(RELOAD + 1);
        assert!(play.one::<Gear>().gun.is_full());
        assert_eq!(play.one::<Gear>().spares, spare);
    }
    press(&mut play, Order::Fire);
    play.ticks(1);
    press(&mut play, Order::Reload);
    play.ticks(1);
    assert_eq!(play.one::<Gear>().gun.reload_remaining(), 0);
    assert_eq!(play.one::<Gear>().gun.charges(), 5);
    let world = play.world_mut();
    world.query::<&mut Runner>().single_mut(world).unwrap().at = center(BAY);
    play.ticks(1);
    assert_eq!(play.one::<Gear>().spares, SPARES);
}

#[test]
fn returning_to_the_bay_with_no_ammo_starts_a_timed_reload() {
    let mut play = sidearm();
    encounter(&mut play, 0);
    let world = play.world_mut();
    let mut kit = world.query::<&mut Gear>().single_mut(world).unwrap();
    kit.spares = 0;
    kit.gun.set_charges(1);
    press(&mut play, Order::Fire);
    play.ticks(FIRE_INTERVAL);
    press(&mut play, Order::Fire);
    play.ticks(1);
    assert!(play.one::<Gear>().gun.is_empty());
    assert_eq!(play.one::<Gear>().gun.reload_remaining(), 0);
    assert_eq!(play.one::<Guard>().health.current(), 3);

    let world = play.world_mut();
    world.query::<&mut Runner>().single_mut(world).unwrap().at = center(BAY);
    play.ticks(1);
    assert_eq!(play.one::<Gear>().gun.reload_remaining(), RELOAD);
    play.ticks(RELOAD - 1);
    assert!(play.one::<Gear>().gun.is_empty());
    play.ticks(1);
    assert!(play.one::<Gear>().gun.is_full());
    assert_eq!(play.one::<Gear>().spares, SPARES);
}

fn injured_crew(guest_at: Vec2) -> OnlinePlaytest {
    let mut online = Playtest::online(2, game, rules);
    online[0].world_mut().insert_resource(Seed(17));
    online.start();
    online.until("both runners replicated", 5., |all| all.iter_mut().all(|p| p.all::<Gear>().len() == 2));
    let at = encounter(&mut online[0], 0);
    let world = online[0].world_mut();
    for (mut runner, mut gear) in world.query::<(&mut Runner, &mut Gear)>().iter_mut(world) {
        runner.at = if runner.slot == 0 { at } else { guest_at };
        damage(&mut gear.health, 3);
    }
    let bag = world.query::<(Entity, &Bag)>().iter(world).find(|(_, b)| b.number == 0).unwrap().0;
    world.despawn(bag);
    let mut job = world.query::<&mut Job>().single_mut(world).unwrap();
    job.stage = Stage::Open;
    job.stowed[0] = true;
    press(&mut online[0], Order::Fire);
    online.until("host falls first", 4., |all| {
        all.iter_mut().all(|p| p.all::<Runner>().iter().any(|r| r.slot == 0 && r.down))
    });
    assert!(online.iter_mut().all(|p| p.one::<Job>().payout() == 10_000));
    online
}

#[test]
fn the_second_knockdown_ends_the_job_on_both_copies_and_forfeits_the_bag() {
    let mut online = injured_crew(center(IVec2::NEG_X) - Vec2::new(16., 1.));
    online.until("crew wiped", 4., |all| {
        all.iter_mut().all(|p| p.one::<Job>().failed && p.all::<Gear>().iter().all(|g| g.health.is_dead()))
    });
    for p in &mut online {
        assert_eq!(p.one::<Job>().payout(), 0);
        assert_eq!(p.all::<Runner>().len(), 2);
    }
}

#[test]
fn losing_the_last_standing_guest_ends_the_downed_hosts_job() {
    let mut online = injured_crew(center(BAY));
    let guest = online[1].world_mut();
    guest.commands().leave_match();
    guest.flush();
    online.until("host alone and down", 6., |all| all[0].all::<Runner>().len() == 1 && all[0].one::<Job>().failed);
    assert_eq!(online[0].one::<Job>().payout(), 0);
    press(&mut online[0], Order::Use);
    online.until("downed host can leave results", 6., |all| {
        *all[0].world().resource::<State<Screen>>().get() == Screen::Lobby
    });
}

#[test]
fn two_simultaneous_hits_on_the_last_health_point_play_one_shot() {
    #[derive(Resource, Default)]
    struct Shots(u32);
    let mut play = Playtest::new(game(), |app| {
        rules(app);
        app.init_resource::<Shots>().add_observer(|cue: On<Cue<Signal>>, mut shots: ResMut<Shots>| {
            if matches!(cue.what, Signal::Shot { hostile: true, .. }) {
                shots.0 += 1;
            }
        });
    });
    play.world_mut().insert_resource(Seed(17));
    play.start();
    let world = play.world_mut();
    world.query::<&mut Job>().single_mut(world).unwrap().alarmed = true;
    damage(&mut world.query::<&mut Gear>().single_mut(world).unwrap().health, 3);
    world.query::<&mut Runner>().single_mut(world).unwrap().at = Vec2::X * 10.;
    for mut watch in world.query_filtered::<&mut Watch, With<Guard>>().iter_mut(world) {
        watch.at = Vec2::ZERO;
        watch.facing = Vec2::X;
    }
    play.ticks(AIM - 1);
    assert_eq!(play.all::<Guard>().iter().filter(|g| g.aim.remaining() == 1).count(), 2);
    play.ticks(2);
    assert!(play.one::<Job>().failed);
    assert_eq!(play.world().resource::<Shots>().0, 1);
}
