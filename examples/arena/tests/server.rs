//! The server program itself, with four copies of the game playing on it.
#![cfg(feature = "server")]

use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use arena::rules::{Fighter, Points};
use arena::{bot, rules};
use soapbox::multiplayer::{Join, JoinTo, LeftMatch, MultiplayerSettings, Refusal};
use soapbox::prelude::*;

/// Ends the server even if the test fails first.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn copy(name: &str) -> App {
    let mut app = arena::game().build_headless();
    app.add_plugins((rules::plugin, bot::plugin));
    app.world_mut().resource_mut::<MultiplayerSettings>().name = name.into();
    app.finish();
    app.cleanup();
    app
}

fn join(app: &mut App, port: u16, password: &str) {
    let to = JoinTo::Address(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port));
    app.world_mut().commands().join_match(Join { to, password: password.into() });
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

fn fighters(app: &mut App) -> Vec<(String, Vec2, u32)> {
    let mut found = app.world_mut().query::<(&Fighter, &Position, &Points)>();
    let mut all: Vec<_> = found.iter(app.world()).map(|(f, at, p)| (f.name.clone(), at.0, p.0)).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

fn names(app: &mut App) -> Vec<String> {
    fighters(app).into_iter().map(|f| f.0).collect()
}

#[test]
fn four_play_on_a_server() {
    let port = 47341;
    let folder = std::env::temp_dir().join(format!("soapbox-server-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let settings = format!("name = 'Test'\nport = {port}\npassword = 'pw'\nlog_file = 'log.txt'\nsteam = false\n");
    std::fs::write(folder.join("server.toml"), settings).unwrap();
    let mut server = Running(
        Command::new(env!("CARGO_BIN_EXE_server"))
            // The assertions below need the server's info messages even with a quiet parent.
            .env("RUST_LOG", "warn,soapbox=info")
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut console = server.0.stdin.take().unwrap();
    let mut apps = ["Ada", "Ben", "Cy", "Dee"].map(copy);
    // The server needs a moment to start.
    run_for(&mut apps, 1.0);
    for app in &mut apps {
        join(app, port, "pw");
    }
    run_for(&mut apps, 3.0);
    let before = fighters(&mut apps[0]);
    assert_eq!(names(&mut apps[0]), ["Ada", "Ben", "Cy", "Dee"]);
    run_for(&mut apps, 8.0);
    let after = fighters(&mut apps[3]);
    for (then, now) in before.iter().zip(&after) {
        assert!(then.1.distance(now.1) > 1.0, "{} never moved", now.0);
    }
    assert!(after.iter().map(|f| f.2).sum::<u32>() > 0, "nobody was hit: {after:?}");

    writeln!(console, "ban dee").unwrap();
    run_for(&mut apps, 1.5);
    assert_eq!(names(&mut apps[0]), ["Ada", "Ben", "Cy"]);
    let bans = std::fs::read_to_string(folder.join("bans.txt")).unwrap();
    assert_eq!(bans, "address 127.0.0.1 # Dee\n");
    // Bans are by address here, so nobody on this computer gets back in.
    join(&mut apps[3], port, "pw");
    run_for(&mut apps, 1.5);
    assert_eq!(*apps[3].world().resource::<Session>(), Session::None);

    writeln!(console, "stop").unwrap();
    let mut left = Vec::new();
    for _ in 0..200 {
        run_for(&mut apps[..3], 1.0 / 64.0);
        left.extend(apps[0].world_mut().resource_mut::<Messages<LeftMatch>>().drain());
    }
    assert!(matches!(&left[..], [LeftMatch(Refusal::Other(why))] if why.contains("shutting down")), "{left:?}");
    assert!(server.0.wait().unwrap().success());
    let log = std::fs::read_to_string(folder.join("log.txt")).unwrap();
    for line in ["Players can join on UDP port 47341", "Removed Dee", "Ada left", "Stopping"] {
        assert!(log.contains(line), "{line:?} isn't in the log:\n{log}");
    }
    let _ = std::fs::remove_dir_all(folder);
}
