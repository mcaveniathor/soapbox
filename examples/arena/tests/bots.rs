//! Four copies of the game, each played by the computer, over this
//! computer's own network.
#![cfg(feature = "direct-connect")]

use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use arena::rules::{Fighter, Points};
use arena::{ID, VERSION, bot, rules};
use soapbox::multiplayer::{Host, HostOn, Join, JoinTo, MultiplayerSettings};
use soapbox::prelude::*;

fn copy(name: &str) -> App {
    let mut app = Game::new(ID, "Arena", VERSION).build_headless();
    app.add_plugins((rules::plugin, bot::plugin));
    app.world_mut().resource_mut::<MultiplayerSettings>().name = name.into();
    app.finish();
    app.cleanup();
    app
}

fn run_for(apps: &mut [App], seconds: f32) {
    let start = Instant::now();
    let mut next = start;
    while start.elapsed().as_secs_f32() < seconds {
        for app in apps.iter_mut() {
            app.update();
        }
        next += Duration::from_secs_f64(1.0 / 64.0);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

/// Everyone's name, place and points, in order.
fn state(app: &mut App) -> Vec<(String, Vec2, u32)> {
    let mut fighters = app.world_mut().query::<(&Fighter, &Position, &Points)>();
    let mut all: Vec<_> = fighters.iter(app.world()).map(|(f, at, p)| (f.name.clone(), at.0, p.0)).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

#[test]
fn four_bots_fight() {
    let port = 47331;
    let mut apps = ["Ada", "Ben", "Cy", "Dee"].map(copy);
    apps[0].world_mut().commands().host_match(Host { on: HostOn::Port(port), ..default() });
    run_for(&mut apps[..1], 0.2);
    let to = JoinTo::Address(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port));
    for guest in &mut apps[1..] {
        guest.world_mut().commands().join_match(Join { to, password: String::new() });
    }
    run_for(&mut apps, 1.5);
    apps[0].world_mut().commands().start_match();
    run_for(&mut apps, 1.0);
    let before = state(&mut apps[0]);
    assert_eq!(before.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["Ada", "Ben", "Cy", "Dee"]);
    run_for(&mut apps, 10.0);
    let after = state(&mut apps[0]);
    for (then, now) in before.iter().zip(&after) {
        assert!(then.1.distance(now.1) > 1.0, "{} never moved", now.0);
        assert!(now.1.abs().cmple(rules::ARENA).all(), "{} left the arena: {}", now.0, now.1);
    }
    assert!(after.iter().map(|f| f.2).sum::<u32>() > 0, "nobody was hit: {after:?}");
    // Whoever just went down is somewhere else for a moment.
    let mut agreed = [false; 4];
    for _ in 0..10 {
        run_for(&mut apps, 0.1);
        let all: Vec<_> = apps.iter_mut().map(state).collect();
        for (i, agreed) in agreed.iter_mut().enumerate() {
            *agreed |= all.iter().all(|seen| seen[i].1.distance(all[0][i].1) < 60.0);
        }
    }
    assert_eq!(agreed, [true; 4], "everyone sees everyone in the same place");
}
