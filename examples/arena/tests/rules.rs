//! The rules, played alone and tick by tick.

use arena::rules::{ARENA, Fighter, Gun, Health, Points, RADIUS, SHOT_SPEED, Steer};
use arena::{ID, VERSION, rules};
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

fn play() -> Playtest {
    let mut play = Playtest::new(Game::new(ID, "Arena", VERSION), |app| {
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
    play.input(Steer { fire: true, ..default() });
    play.ticks(64);
    // A shot, then 16 ticks without one.
    let shots = play.one::<Gun>().shots;
    assert!((3..=4).contains(&shots), "{shots} shots in a second");
    play.input(Steer::default());
    play.ticks(2);
    let shots = play.one::<Gun>().shots;
    play.ticks(64);
    assert_eq!(play.one::<Gun>().shots, shots, "nobody fires any more");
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
