//! Someone who watches a teleport in three dimensions never sees anything
//! between the two places.
#![cfg(all(feature = "direct-connect", feature = "physics-3d"))]

use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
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
