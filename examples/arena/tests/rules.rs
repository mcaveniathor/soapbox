//! Tick-by-tick rules and a guest reloading over a local connection.

use arena::rules::{self, ARENA, Fighter, Gun, Health, Pickup, PickupKind, Points, RADIUS, SHOT_SPEED, Steer, Weapon};
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

fn play() -> Playtest {
    let mut play = Playtest::new(arena::game(), |app| {
        app.add_plugins(rules::plugin);
    });
    play.start();
    play
}

/// Where the only fighter is.
fn place(play: &mut Playtest) -> Vec2 {
    let world = play.world_mut();
    world.query_filtered::<&Position, With<Fighter>>().single(world).unwrap().0
}

#[test]
fn walking_ends_at_the_edge() {
    let mut play = play();
    let start = place(&mut play);
    play.input(Steer { go: Vec2::Y, ..default() });
    play.ticks(32);
    let soon = place(&mut play);
    assert!(soon.y > start.y + 50.0, "from {start} to {soon}");
    play.input(Steer { go: Vec2::new(1.0, 1.0), ..default() });
    play.ticks(64 * 10);
    let corner = place(&mut play);
    assert!(corner.distance(ARENA - RADIUS) < 5.0, "ended up at {corner}");
}

#[test]
fn a_gun_has_to_reload() {
    let mut play = play();
    assert!(play.one::<Gun>().is_full());
    play.input(Steer { fire: true, ..default() });
    play.ticks(1);
    assert_eq!(play.one::<Gun>().shots, 1);
    assert!(play.one::<Gun>().is_empty());
    assert_eq!(play.one::<Gun>().percent(), 0);
    play.ticks(16);
    assert_eq!(play.one::<Gun>().shots, 1);
    assert_eq!(play.one::<Gun>().remaining(), 1);
    play.ticks(1);
    assert_eq!(play.one::<Gun>().shots, 2);
    play.input(Steer::default());
    play.ticks(2);
    let shots = play.one::<Gun>().shots;
    play.ticks(64);
    assert_eq!(play.one::<Gun>().shots, shots, "nobody fires any more");
    assert!(play.one::<Gun>().is_complete());
    assert_eq!(play.one::<Gun>().charges(), 1);
}

#[test]
fn the_carbine_stops_at_empty_and_refills_only_after_a_manual_reload() {
    let mut play = play();
    assert_eq!(play.one::<Gun>().weapon(), Weapon::Sidearm);
    play.input(Steer { go: Vec2::NEG_X, ..default() });
    play.ticks(41);
    assert_eq!(play.one::<Gun>().charges(), 12);
    assert_eq!(play.all::<Pickup>().iter().filter(|p| p.kind == PickupKind::Rack && p.ready()).count(), 1);

    play.input(Steer { reload: true, ..default() });
    play.ticks(1);
    assert!(!play.one::<Gun>().reloading());
    play.input(Steer { fire: true, ..default() });
    play.ticks(66);
    assert_eq!(play.one::<Gun>().charges(), 1);
    play.ticks(1);
    assert!(play.one::<Gun>().is_empty());
    play.ticks(80);
    assert_eq!(play.one::<Gun>().shots, 12);
    assert_eq!(play.one::<Gun>().progress(), 0.);

    play.input(Steer { reload: true, fire: true, ..default() });
    play.ticks(1);
    assert!(play.one::<Gun>().reloading());
    play.input(Steer { fire: true, ..default() });
    play.ticks(32);
    assert_eq!(play.one::<Gun>().progress(), 0.5);
    play.ticks(31);
    assert_eq!(play.one::<Gun>().shots, 12);
    assert!(play.one::<Gun>().is_empty());
    play.ticks(1);
    assert_eq!(play.one::<Gun>().shots, 13);
    assert_eq!(play.one::<Gun>().charges(), 11);
    play.input(Steer { reload: true, ..default() });
    play.ticks(65);
    assert_eq!(play.one::<Gun>().charges(), 12);
    assert!(!play.one::<Gun>().reloading());
}

#[test]
fn a_knockout_returns_the_carbine_carrier_to_the_sidearm() {
    let mut play = play();
    let pad = play.all::<Pickup>().into_iter().find(|p| p.at.x > 0.).unwrap().at;
    let target = play
        .world_mut()
        .spawn((
            Fighter { slot: 1, name: "Dummy".into() },
            Health(1),
            Points::default(),
            Gun::default(),
            Position(pad),
            Rotation::default(),
            RigidBody::Static,
        ))
        .id();
    play.ticks(4);
    assert_eq!(play.world().get::<Gun>(target).unwrap().charges(), 12);
    play.input(Steer { aim: std::f32::consts::PI, fire: true, ..default() });
    play.until("the shot knocks out the carrier", 2., |world| world.get::<Health>(target).unwrap().0 == 4);
    assert_eq!(play.world().get::<Gun>(target).unwrap().weapon(), Weapon::Sidearm);
    assert!(play.world().get::<Position>(target).unwrap().0.x < -500.);
    assert!(play.all::<Pickup>().iter().any(|p| matches!(p.kind, PickupKind::Dropped { rounds: 12, .. })));
}

#[test]
fn one_fighter_claims_a_contested_carbine_and_the_pad_restocks() {
    let mut play = play();
    let at = play.all::<Pickup>().into_iter().find(|p| p.kind == PickupKind::Rack).unwrap().at;
    let world = play.world_mut();
    let mut fighter = |slot| world.spawn((Fighter { slot, name: slot.to_string() }, Position(at), Gun::default())).id();
    let second = fighter(2);
    let first = fighter(1);
    play.ticks(1);
    assert_eq!(play.world().get::<Gun>(first).unwrap().charges(), 12);
    play.ticks(511);
    assert_eq!(play.world().get::<Gun>(second).unwrap().weapon(), Weapon::Sidearm);
    play.ticks(1);
    assert_eq!(play.world().get::<Gun>(second).unwrap().charges(), 12);
}

#[cfg(feature = "direct-connect")]
#[test]
fn the_guest_and_host_agree_on_pickup_reload_switch_and_drop() {
    let mut online = Playtest::online(2, arena::game, rules::plugin);
    online.start();
    let guest_gun = |copy: &mut Playtest| {
        let world = copy.world_mut();
        world.query::<(&Fighter, &Gun)>().iter(world).find(|(fighter, _)| fighter.slot == 1).map(|(_, gun)| *gun)
    };
    online.until("the guest has spawned", 5., |copies| copies[1].mine::<Gun>().is_some());
    let pad = online[0].all::<Pickup>().into_iter().find(|p| p.at.x < 0.).unwrap().at;
    let world = online[0].world_mut();
    let start = world.query::<(&Fighter, &Position)>().iter(world).find(|(fighter, _)| fighter.slot == 1).unwrap().1.0;
    online[1].input(Steer { go: (pad - start).normalize(), ..default() });
    online.until("both see the carbine and the empty pad", 6., |copies| {
        copies.iter_mut().all(|copy| {
            guest_gun(copy).is_some_and(|gun| gun.charges() == 12)
                && copy.all::<Pickup>().iter().any(|p| p.at.x < 0. && !p.ready())
        })
    });
    online[1].input(Steer { aim: std::f32::consts::PI, fire: true, ..default() });
    online.until("both see the empty magazine", 5., |copies| {
        copies.iter_mut().all(|copy| guest_gun(copy).is_some_and(|gun| gun.shots == 12 && gun.is_empty()))
    });
    online[1].input(Steer { reload: true, ..default() });
    online.until("both see the reload start", 3., |copies| {
        copies.iter_mut().all(|copy| guest_gun(copy).is_some_and(|gun| gun.reloading()))
    });
    online[1].input(Steer::default());
    online.until("both see the fresh magazine", 4., |copies| {
        copies.iter_mut().all(|copy| guest_gun(copy).is_some_and(|gun| gun.charges() == 12 && gun.shots == 12))
    });
    online[1].input(Steer { switch: true, ..default() });
    online.until("both see the carbine stowed", 3., |copies| {
        copies.iter_mut().all(|copy| {
            guest_gun(copy).is_some_and(|gun| {
                gun.weapon() == Weapon::Sidearm && gun.spare() == Some(Weapon::Carbine { rounds: 12, reload_ticks: 0 })
            })
        })
    });
    online[1].input(Steer { drop_carbine: true, ..default() });
    online.until("both see the released gun", 3., |copies| {
        copies.iter_mut().all(|copy| {
            guest_gun(copy).is_some_and(|gun| gun.spare().is_none())
                && copy.all::<Pickup>().iter().any(|p| matches!(p.kind, PickupKind::Dropped { rounds: 12, .. }))
        })
    });
}

#[test]
fn invalid_input_cannot_move_the_fighter_or_spend_a_shot() {
    let mut play = play();
    let start = place(&mut play);
    play.input(Steer { go: Vec2::splat(f32::INFINITY), aim: f32::NAN, fire: true, ..default() });
    play.ticks(3);
    assert_eq!(place(&mut play), start);
    assert_eq!(play.one::<Gun>().shots, 0);
    assert!(play.one::<Gun>().is_full());
}

#[test]
fn only_simulated_guns_count_down() {
    let mut play = play();
    let world = play.world_mut();
    let mine = world.query_filtered::<Entity, With<Gun>>().single(world).unwrap();
    world.get_mut::<Gun>(mine).unwrap().restart();
    let mut remote = Gun::default();
    remote.set_remaining(3);
    let remote = world.spawn(remote).id();
    play.ticks(3);
    assert_eq!(play.world().get::<Gun>(mine).unwrap().remaining(), 14);
    assert_eq!(play.world().get::<Gun>(remote).unwrap().remaining(), 3);
}

#[test]
fn a_shot_hurts_when_it_arrives() {
    let mut play = play();
    let world = play.world_mut();
    let far = 180.0;
    // In the middle, between the walls above and below.
    let fighter = world.query_filtered::<Entity, With<Fighter>>().single(world).unwrap();
    world.entity_mut(fighter).insert(Position(Vec2::new(-far / 2.0, 0.0)));
    let dummy = (Fighter { slot: 1, name: "Dummy".into() }, Health(4), Points::default(), Gun::default());
    let body = (Position(Vec2::new(far / 2.0, 0.0)), Rotation::default(), RigidBody::Static);
    let dummy = world.spawn((dummy, body)).id();
    play.ticks(4);
    let health = move |world: &mut World| world.get::<Health>(dummy).unwrap().0;
    play.input(Steer { fire: true, ..default() });
    play.ticks(4);
    play.input(Steer::default());
    assert_eq!(health(play.world_mut()), 4, "it is still on its way");
    let start = play.tick();
    play.until("it arrives", 2.0, |world| health(world) == 3);
    let took = (play.tick() - start + 4) as f32 / 64.0;
    let expected = (far - RADIUS) / SHOT_SPEED;
    assert!((took - expected).abs() < 0.05, "took {took} seconds, not {expected}");
}

#[test]
fn the_round_reports_the_same_order_as_the_scoreboard() {
    let mut play = play();
    play.input(Steer { go: Vec2::NEG_X, ..default() });
    play.ticks(54);
    play.input(Steer::default());
    assert_eq!(play.one::<Gun>().charges(), 12);
    let world = play.world_mut();
    for (slot, points) in [(3, 5), (2, 9), (1, 5)] {
        world.spawn((Fighter { slot, name: format!("P{slot}") }, Points(points)));
    }
    play.ticks(1);
    assert!(play.one::<rules::Round>().winner.is_none());
    let world = play.world_mut();
    let mut fighters = world.query::<(&Fighter, &mut Points)>();
    fighters.iter_mut(world).find(|(f, _)| f.slot == 2).unwrap().1.0 += 1;
    play.ticks(1);
    assert_eq!(play.one::<rules::Round>().winner.as_deref(), Some("P2"));
    let world = play.world_mut();
    let displayed: Vec<_> = scoreboard(fighters.iter(world)).into_iter().map(|(f, p)| (f.slot, p)).collect();
    assert_eq!(displayed, [(2, 10), (1, 5), (3, 5), (0, 0)]);
    let mut results = world.resource_mut::<Messages<rules::RoundOver>>();
    assert_eq!(results.drain().next().unwrap().standings, displayed);
    assert_eq!(play.one::<rules::Round>().phase, RoundPhase::Celebrating(320));
    play.ticks(319);
    assert_eq!(play.one::<rules::Round>().winner.as_deref(), Some("P2"));
    play.ticks(1);
    assert!(play.one::<rules::Round>().winner.is_none());
    assert!(play.all::<Points>().iter().all(|p| p.score() == 0));
    assert_eq!(play.one::<Gun>().weapon(), Weapon::Sidearm);
    assert!(play.all::<Pickup>().iter().all(|p| p.ready()));
}

#[test]
fn switching_cancels_reload_and_a_dropped_carbine_keeps_its_magazine() {
    let mut play = play();
    play.input(Steer { go: Vec2::NEG_X, ..default() });
    play.ticks(41);
    play.input(Steer { fire: true, ..default() });
    play.ticks(1);
    play.input(Steer { reload: true, ..default() });
    play.ticks(1);
    assert!(play.one::<Gun>().reloading());
    play.input(Steer { switch: true, ..default() });
    play.ticks(70);
    assert_eq!(play.one::<Gun>().weapon(), Weapon::Sidearm);
    let used = Weapon::Carbine { rounds: 11, reload_ticks: 0 };
    assert_eq!(play.one::<Gun>().spare(), Some(used));
    play.input(Steer::default());
    play.ticks(1);
    play.input(Steer { switch: true, ..default() });
    play.ticks(1);
    assert_eq!(play.one::<Gun>().weapon(), used);
    play.input(Steer { drop_carbine: true, ..default() });
    play.ticks(1);
    play.input(Steer::default());
    play.ticks(3);
    assert_eq!(play.one::<Gun>().weapon(), Weapon::Sidearm);
    assert!(play.one::<Gun>().spare().is_none());
    let at = place(&mut play);
    let other =
        play.world_mut().spawn((Fighter { slot: 1, name: "Receiver".into() }, Position(at), Gun::default())).id();
    play.ticks(1);
    assert_eq!(play.world().get::<Gun>(other).unwrap().weapon(), used);
    assert!(play.all::<Pickup>().iter().all(|p| !matches!(p.kind, PickupKind::Dropped { .. })));
}

#[test]
fn speed_applies_for_exactly_four_seconds_of_movement() {
    let mut play = play();
    let world = play.world_mut();
    let fighter = world.query_filtered::<Entity, With<Fighter>>().single(world).unwrap();
    world.entity_mut(fighter).insert(Position(Vec2::ZERO));
    play.ticks(1);
    assert_eq!(play.one::<rules::Boosts>().0[0].ticks_left(), 256);
    play.ticks(255);
    play.input(Steer { go: Vec2::X, ..default() });
    play.ticks(1);
    assert!(play.one::<rules::Boosts>().0.is_empty());
    assert_eq!(play.world().get::<LinearVelocity>(fighter).unwrap().0, 390. * Vec2::X);
    play.ticks(1);
    assert_eq!(play.world().get::<LinearVelocity>(fighter).unwrap().0, 260. * Vec2::X);
}

#[test]
fn an_unclaimed_drop_expires_and_leaves_the_pads_in_play() {
    let mut play = play();
    play.input(Steer { go: Vec2::NEG_X, ..default() });
    play.ticks(54);
    play.input(Steer { drop_carbine: true, ..default() });
    play.ticks(1);
    play.input(Steer::default());
    play.ticks(30 * 64 - 1);
    assert!(play.all::<Pickup>().iter().any(|p| matches!(p.kind, PickupKind::Dropped { .. })));
    play.ticks(1);
    let pickups = play.all::<Pickup>();
    assert_eq!(pickups.len(), 4);
    assert!(
        pickups.iter().all(|p| p.ready() && matches!(p.kind, PickupKind::Rack | PickupKind::Speed | PickupKind::Crate))
    );
}

fn fighter(play: &mut Playtest) -> Entity {
    let world = play.world_mut();
    world.query_filtered::<Entity, With<Fighter>>().single(world).unwrap()
}

#[test]
fn a_shield_stops_two_hits_and_even_unshielded_hits_restart_the_delay() {
    let mut play = play();
    let target = fighter(&mut play);
    let at = place(&mut play);
    let hp = play.one::<Health>().0;
    let hit = || ProjectileHit {
        target,
        shooter: Entity::PLACEHOLDER,
        at,
        normal: Vec2::X,
        velocity: -Vec2::X,
        projectile: Projectile::new(at, -Vec2::X),
    };
    play.world_mut().trigger(hit());
    play.world_mut().trigger(hit());
    assert!(play.one::<rules::Shield>().is_empty());
    assert_eq!(play.one::<Health>().0, hp);
    play.ticks(100);
    play.world_mut().trigger(hit());
    assert_eq!(play.one::<Health>().0, hp - 1);
    play.ticks(319);
    assert!(play.one::<rules::Shield>().is_empty());
    play.ticks(1);
    assert_eq!(play.one::<rules::Shield>().charges(), 1);
    play.ticks(128);
    assert!(play.one::<rules::Shield>().is_full());
}

#[test]
fn leaving_the_clinic_interrupts_treatment() {
    let mut play = play();
    let id = fighter(&mut play);
    play.world_mut().entity_mut(id).insert((Position(rules::CLINIC), Health(1)));
    play.ticks(63);
    play.world_mut().entity_mut(id).insert(Position(Vec2::ZERO));
    play.ticks(1);
    play.world_mut().entity_mut(id).insert(Position(rules::CLINIC));
    play.ticks(63);
    assert_eq!(play.one::<Health>().0, 1);
    play.ticks(1);
    assert_eq!(play.one::<Health>().0, 2);
}

#[test]
fn a_crate_gives_a_cell_and_a_bonus_without_replacing_a_carbine() {
    let mut play = play();
    let id = fighter(&mut play);
    let pad = play.all::<Pickup>().into_iter().find(|p| p.kind == PickupKind::Rack).unwrap().at;
    play.world_mut().entity_mut(id).insert(Position(pad));
    play.ticks(1);
    let weapon = play.one::<Gun>().weapon();
    assert!(matches!(weapon, Weapon::Carbine { .. }));
    let at = play.all::<Pickup>().into_iter().find(|p| p.kind == PickupKind::Crate).unwrap().at;
    let mut player = play.world_mut().entity_mut(id);
    player.get_mut::<rules::Shield>().unwrap().spend_and_delay(2);
    player.insert(Position(at));
    play.ticks(1);
    assert_eq!(play.one::<rules::Shield>().charges(), 1);
    assert_eq!(play.one::<Gun>().weapon(), weapon);
    assert_eq!(play.one::<rules::Boosts>().0.len(), 1);
    assert!(play.all::<Pickup>().iter().any(|p| p.kind == PickupKind::Crate && !p.ready()));
}

#[test]
fn restarting_a_round_restores_the_fighter_even_while_moving() {
    let mut play = play();
    let id = fighter(&mut play);
    let start = place(&mut play);
    let hp = play.one::<Health>().0;
    play.world_mut().entity_mut(id).insert((Health(1), Position(Vec2::new(230., 260.)), Points(10)));
    play.ticks(320);
    assert_eq!(play.one::<Health>().0, 1);
    assert_ne!(place(&mut play), start);
    play.input(Steer { go: Vec2::X, aim: 1., ..default() });
    play.ticks(1);
    assert_eq!(play.one::<rules::Round>().phase, RoundPhase::Playing);
    assert_eq!(play.one::<Health>().0, hp);
    assert_eq!(place(&mut play), start);
    assert_eq!(play.world().get::<LinearVelocity>(id).unwrap().0, Vec2::ZERO);
    assert_eq!(*play.world().get::<Rotation>(id).unwrap(), Rotation::default());
}

#[test]
fn ranked_play_starts_without_warmup_damage_or_shots() {
    let mut play = play();
    let start = place(&mut play);
    let hp = play.one::<Health>().0;
    let id = fighter(&mut play);
    play.world_mut().entity_mut(id).insert((Health(1), Position(Vec2::new(230., 260.))));
    play.input(Steer { fire: true, ..default() });
    play.ticks(1);
    assert_eq!(play.one::<Projectiles>().flying(), 1);
    play.world_mut().trigger(RankedStarts);
    assert_eq!(play.one::<Projectiles>().flying(), 0);
    assert_eq!(play.one::<Health>().0, hp);
    assert_eq!(place(&mut play), start);
}

#[test]
fn holding_the_point_scores_and_standing_in_every_barrage_loses() {
    for mode in [rules::Mode::Domination, rules::Mode::Survival] {
        let mut p = Playtest::new(arena::game(), move |app| {
            app.insert_resource(mode).add_plugins(rules::plugin);
        });
        p.start();
        let w = p.world_mut();
        w.query_filtered::<&mut Position, With<Fighter>>().single_mut(w).unwrap().0 = Vec2::ZERO;
        if mode == rules::Mode::Domination {
            p.ticks(160);
            assert_eq!(p.one::<Points>().0, 1);
        } else {
            p.ticks(600);
            assert_eq!(p.one::<rules::Round>().winner.as_deref(), Some("Barrage"));
        }
    }
}
