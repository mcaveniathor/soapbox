//! Things that are far away aren't sent, and a player who is moved far away is
//! there at once.
#![cfg(all(feature = "direct-connect", feature = "physics-2d", not(feature = "physics-3d")))]

use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use soapbox::multiplayer::{Host, HostOn, Join, JoinTo};
use soapbox::physics::d2::OnlyNearby;
use soapbox::prelude::*;

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Tree(u8);

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Body(usize);

fn copy() -> App {
    let mut app = Game::new("nearby", "Nearby", "1").build_headless();
    app.component::<Tree>().replicate();
    app.component::<Body>().replicate();
    app.add_observer(|enters: On<PlayerEnters>, mut commands: Commands| {
        let slot = enters.player.slot;
        let at = Position(Vec2::new(slot as f32 * 1000.0, 0.0));
        commands.spawn((Body(slot), at, OnlyNearby(100.0), enters.player.owns()));
    });
    app.add_observer(|added: On<Add<Body>>, mut commands: Commands| {
        commands.entity(added.entity).insert(RigidBody::Kinematic);
    });
    app.finish();
    app.cleanup();
    app
}

fn run_for(apps: &mut [App], seconds: f32) {
    let start = Instant::now();
    while start.elapsed().as_secs_f32() < seconds {
        apps.iter_mut().for_each(App::update);
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn trees(app: &mut App) -> Vec<u8> {
    let mut trees: Vec<u8> = app.world_mut().query::<&Tree>().iter(app.world()).map(|t| t.0).collect();
    trees.sort();
    trees
}

fn bodies(app: &mut App) -> Vec<usize> {
    app.world_mut().query::<&Body>().iter(app.world()).map(|b| b.0).collect()
}

#[test]
fn only_what_is_near_is_sent() {
    let port = 47331;
    let mut apps = [copy(), copy()];
    apps[0].world_mut().commands().host_match(Host { on: HostOn::Port(port), ..default() });
    run_for(&mut apps, 0.2);
    let to = JoinTo::Address(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port));
    apps[1].world_mut().commands().join_match(Join { to, password: String::new() });
    run_for(&mut apps, 1.0);
    apps[0].world_mut().commands().start_match();
    run_for(&mut apps, 0.5);
    for (i, x) in [0.0, 950.0, 1200.0].into_iter().enumerate() {
        let all = Replicate::to_clients(NetworkTarget::All);
        apps[0].world_mut().spawn((Tree(i as u8), Position(Vec2::new(x, 0.0)), OnlyNearby(100.0), all));
    }
    run_for(&mut apps, 0.5);
    assert_eq!(trees(&mut apps[0]), [0, 1, 2]);
    assert_eq!(trees(&mut apps[1]), [1]);
    assert_eq!(bodies(&mut apps[1]), [1], "their own body, but not the host's");

    // The guest walks on.
    let world = apps[0].world_mut();
    let mut bodies_there = world.query::<(&Body, &mut Position)>();
    bodies_there.iter_mut(world).find(|(b, _)| b.0 == 1).unwrap().1.x = 1190.0;
    run_for(&mut apps, 0.5);
    assert_eq!(trees(&mut apps[1]), [2]);
    // And is out.
    let world = apps[0].world_mut();
    let mut bodies_there = world.query::<(Entity, &Body)>();
    let body = bodies_there.iter(world).find(|(_, b)| b.0 == 1).unwrap().0;
    world.despawn(body);
    run_for(&mut apps, 0.5);
    assert_eq!(trees(&mut apps[1]), [0, 1, 2], "someone who only watches sees everything");
}

#[test]
fn a_teleport_does_not_glide() {
    let port = 47339;
    let mut apps = [copy(), copy()];
    apps[0].world_mut().commands().host_match(Host { on: HostOn::Port(port), ..default() });
    run_for(&mut apps, 0.2);
    let to = JoinTo::Address(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port));
    apps[1].world_mut().commands().join_match(Join { to, password: String::new() });
    run_for(&mut apps, 1.0);
    apps[0].world_mut().commands().start_match();
    run_for(&mut apps, 1.0);
    let x = |app: &mut App| {
        let world = app.world_mut();
        world.query::<(&Body, &Position)>().iter(world).find(|(b, _)| b.0 == 1).unwrap().1.x
    };
    assert_eq!(x(&mut apps[1]), 1000.0);
    let world = apps[0].world_mut();
    world.query::<(&Body, &mut Position)>().iter_mut(world).find(|(b, _)| b.0 == 1).unwrap().1.x = 5000.0;
    let start = Instant::now();
    while x(&mut apps[1]) == 1000.0 {
        assert!(start.elapsed().as_secs() < 2, "it never moved");
        apps.iter_mut().for_each(App::update);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(x(&mut apps[1]), 5000.0);
}
