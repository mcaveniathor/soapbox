//! Things that are far away aren't sent, and a player who is moved far away is
//! there at once.
#![cfg(all(feature = "direct-connect", feature = "playtest", feature = "physics-2d", not(feature = "physics-3d")))]

use serde::{Deserialize, Serialize};
use soapbox::physics::d2::OnlyNearby;
use soapbox::playtest::{OnlinePlaytest, Playtest};
use soapbox::prelude::*;

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Tree(u8);

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Body(usize);

/// Something happened to a tree.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Falls(u8);

#[derive(Resource, Default)]
struct Fallen(Vec<u8>);

fn rules(app: &mut App) {
    app.add_cue::<Falls>().init_resource::<Fallen>();
    app.add_observer(|tree: On<Cue<Falls>>, mut fallen: ResMut<Fallen>| fallen.0.push(tree.what.0));
    app.component::<Tree>().replicate();
    app.component::<Body>().replicate();
    app.add_observer(|enters: On<PlayerEnters>, mut commands: Commands| {
        let slot = enters.player.slot;
        let at = Position(Vec2::new(slot as f32 * 1000.0, 0.0));
        commands.spawn_for_player(&enters.player, (Body(slot), at, OnlyNearby(100.0)));
    });
    app.add_observer(|added: On<Add<Body>>, mut commands: Commands| {
        commands.entity(added.entity).insert(RigidBody::Kinematic);
    });
}

/// Two in a match that has just started.
fn play() -> OnlinePlaytest {
    let mut online = Playtest::online(2, || Game::new("nearby", "Nearby", "1"), rules);
    online.start();
    online
}

fn trees(app: &mut Playtest) -> Vec<u8> {
    let mut trees: Vec<u8> = app.all::<Tree>().into_iter().map(|t| t.0).collect();
    trees.sort();
    trees
}

fn bodies(app: &mut Playtest) -> Vec<usize> {
    app.all::<Body>().into_iter().map(|b| b.0).collect()
}

#[test]
fn only_what_is_near_is_sent() {
    let mut online = play();
    online.run(0.5);
    for (i, x) in [0.0, 950.0, 1200.0].into_iter().enumerate() {
        let all = Replicate::to_clients(NetworkTarget::All);
        online[0].world_mut().spawn((Tree(i as u8), Position(Vec2::new(x, 0.0)), OnlyNearby(100.0), all));
    }
    online.run(0.5);
    assert_eq!(trees(&mut online[0]), [0, 1, 2]);
    assert_eq!(trees(&mut online[1]), [1]);
    assert_eq!(bodies(&mut online[1]), [1], "their own body, but not the host's");

    // The guest walks on.
    let world = online[0].world_mut();
    let mut bodies_there = world.query::<(&Body, &mut Position)>();
    bodies_there.iter_mut(world).find(|(b, _)| b.0 == 1).unwrap().1.x = 1190.0;
    online.run(0.5);
    assert_eq!(trees(&mut online[1]), [2]);
    // And is out.
    let world = online[0].world_mut();
    let mut bodies_there = world.query::<(Entity, &Body)>();
    let body = bodies_there.iter(world).find(|(_, b)| b.0 == 1).unwrap().0;
    world.despawn(body);
    online.run(0.5);
    assert_eq!(trees(&mut online[1]), [0, 1, 2], "someone who only watches sees everything");
}

#[test]
fn cues_of_what_is_far_away_are_not_sent() {
    let mut online = play();
    online.run(0.5);
    let world = online[0].world_mut();
    let trees = [(0, 0.0), (1, 950.0)].map(|(i, x)| {
        let all = Replicate::to_clients(NetworkTarget::All);
        (world.spawn((Tree(i), Position(Vec2::new(x, 0.0)), OnlyNearby(100.0), all)).id(), i)
    });
    online.run(0.5);
    let world = online[0].world_mut();
    for (tree, i) in trees {
        world.commands().play_cue(tree, Falls(i));
    }
    world.flush();
    online.run(0.5);
    assert_eq!(online[0].world().resource::<Fallen>().0, [0, 1]);
    assert_eq!(online[1].world().resource::<Fallen>().0, [1]);
}

#[test]
fn a_teleport_does_not_glide() {
    let mut online = play();
    online.run(1.0);
    let x = |app: &mut Playtest| {
        let world = app.world_mut();
        world.query::<(&Body, &Position)>().iter(world).find(|(b, _)| b.0 == 1).unwrap().1.x
    };
    assert_eq!(x(&mut online[1]), 1000.0);
    let world = online[0].world_mut();
    world.query::<(&Body, &mut Position)>().iter_mut(world).find(|(b, _)| b.0 == 1).unwrap().1.x = 5000.0;
    online.until("it moves", 2.0, |copies| x(&mut copies[1]) != 1000.0);
    // What is shown lies between two ticks, and working that out rounds a little.
    let there = x(&mut online[1]);
    assert!((there - 5000.0).abs() < 0.01, "it was at {there} on the way");
}
