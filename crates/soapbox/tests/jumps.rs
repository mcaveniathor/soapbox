//! Someone who watches a teleport in three dimensions never sees anything
//! between the two places.
#![cfg(all(feature = "direct-connect", feature = "physics-3d"))]

use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use soapbox::multiplayer::lightyear::prelude::LocalTimeline;
use soapbox::multiplayer::{BadNetwork, Host, HostOn, Join, JoinTo, MultiplayerSettings};
use soapbox::physics::d3::AppPhysicsExt;
use soapbox::physics::d3::avian::prelude::*;
use soapbox::prelude::*;

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Traveller;

const HERE: Vec3 = Vec3::new(3.0, 1.0, -2.0);
const THERE: Vec3 = Vec3::new(40.0, -900.0, 60.0);

fn copy() -> App {
    let mut app = Game::new("jumps", "Jumps", "1").build_headless();
    app.component::<Traveller>().replicate();
    app.component::<Walker>().replicate();
    app.show_jumps_at_once::<100>();
    app.world_mut().resource_mut::<MultiplayerSettings>().bad_network =
        Some(BadNetwork { delay: Duration::from_millis(50), jitter: Duration::from_millis(10), loss: 0.02 });
    app.finish();
    app.cleanup();
    app
}

fn run_for(apps: &mut [App], seconds: f32, mut look: impl FnMut(&mut App)) {
    let start = Instant::now();
    while start.elapsed().as_secs_f32() < seconds {
        apps.iter_mut().for_each(App::update);
        look(&mut apps[1]);
        // Not in step with the ticks, like a monitor.
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_jump_is_never_seen_half_way_and_velocities_still_arrive() {
    let port = 47351;
    let mut apps = [copy(), copy()];
    apps[0].world_mut().commands().host_match(Host { on: HostOn::Port(port), ..default() });
    run_for(&mut apps, 0.2, |_| {});
    let to = JoinTo::Address(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port));
    apps[1].world_mut().commands().join_match(Join { to, password: String::new() });
    run_for(&mut apps, 1.5, |_| {});
    apps[0].world_mut().commands().start_match();
    let traveller = apps[0]
        .world_mut()
        .spawn((
            Traveller,
            RigidBody::Kinematic,
            CustomPositionIntegration,
            Position(HERE),
            LinearVelocity(Vec3::X),
            Replicate::to_clients(NetworkTarget::All),
            InterpolationTarget::to_clients(NetworkTarget::All),
        ))
        .id();
    run_for(&mut apps, 1.5, |_| {});

    let (mut half_way, mut arrivals, mut was_there) = (0, 0, false);
    for jump in 0..24 {
        let to = if jump % 2 == 0 { THERE } else { HERE };
        apps[0].world_mut().get_mut::<Position>(traveller).unwrap().0 = to;
        run_for(&mut apps, 0.3, |guest| {
            let world = guest.world_mut();
            let (at, speed) = world.query::<(&Position, &LinearVelocity)>().single(world).unwrap();
            assert_eq!(speed.0, Vec3::X);
            let (here, there) = (at.distance(HERE) < 0.1, at.distance(THERE) < 0.1);
            half_way += usize::from(!here && !there);
            if (here || there) && there != was_there {
                was_there = there;
                arrivals += 1;
            }
        });
    }
    assert_eq!((arrivals, half_way), (24, 0));
}

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Walker;

/// Every copy works out for itself when a player's own body jumps, and the one
/// in charge keeps correcting where it is, also right when it does.
#[test]
fn a_player_never_sees_their_own_jump_half_way() {
    let port = 47352;
    let mut apps = [copy(), copy()];
    for app in &mut apps {
        app.add_observer(|enters: On<PlayerEnters>, mut commands: Commands| {
            // With a speed, small corrections are smoothed.
            commands.spawn((Walker, Position(HERE), LinearVelocity(Vec3::X * 2.0), enters.player.owns()));
        });
        app.add_observer(|new: On<Add<Walker>>, mut commands: Commands| {
            commands.entity(new.entity).insert((RigidBody::Kinematic, CustomPositionIntegration));
        });
        app.add_systems(
            FixedUpdate,
            |mut walkers: Query<&mut Position, (With<Walker>, Simulated)>, time: Res<LocalTimeline>| {
                if time.tick().0.is_multiple_of(16) {
                    for mut at in &mut walkers {
                        let far = at.y < -450.0;
                        at.0 += if far { HERE - THERE } else { THERE - HERE };
                    }
                }
            },
        );
    }
    apps[0].add_systems(FixedUpdate, |mut walkers: Query<&mut Position, With<Walker>>, time: Res<LocalTimeline>| {
        if time.tick().0.is_multiple_of(5) {
            for mut at in &mut walkers {
                at.x += if time.tick().0.is_multiple_of(2) { 0.2 } else { -0.2 };
            }
        }
    });
    apps[0].world_mut().commands().host_match(Host { on: HostOn::Port(port), ..default() });
    run_for(&mut apps, 0.2, |_| {});
    let to = JoinTo::Address(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port));
    apps[1].world_mut().commands().join_match(Join { to, password: String::new() });
    run_for(&mut apps, 1.5, |_| {});
    apps[0].world_mut().commands().start_match();
    run_for(&mut apps, 1.5, |_| {});
    let (mut half_way, mut jumps, mut last) = (Vec::new(), 0, None);
    run_for(&mut apps, 8.0, |guest| {
        let world = guest.world_mut();
        let at = world.query_filtered::<&Position, (With<Walker>, With<Predicted>)>().single(world).unwrap();
        let (here, there) = (at.distance(HERE) < 2.0, at.distance(THERE) < 2.0);
        if !here && !there {
            half_way.push(at.0);
        }
        jumps += usize::from(last.replace(there).is_some_and(|before| before != there));
    });
    assert!(jumps > 20, "only {jumps} jumps");
    assert!(half_way.is_empty(), "seen {} times, as at {}", half_way.len(), half_way[0]);
}
