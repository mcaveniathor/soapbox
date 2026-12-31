//! The service, a server, and copies of the game that find it. With the feature
//! `web-server` they connect the way a browser does.
#![cfg(feature = "server")]

use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use arena::rules::Fighter;
use arena::{ID, VERSION, bot, rules};
use soapbox::multiplayer::{FindMatches, Join, JoinTo, LeftMatch, Listings, MultiplayerSettings, Refusal, RunBy};
use soapbox::prelude::*;

/// Whether the server is one for browsers.
const WEB: bool = cfg!(feature = "web-server");

/// Ends the program even if the test fails first.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(folder: &Path, args: &[&str]) -> Running {
    let mut command = Command::new(env!("CARGO_BIN_EXE_server"));
    let child = command.current_dir(folder).args(args).stdin(Stdio::null()).stdout(Stdio::null()).spawn();
    Running(child.unwrap())
}

/// The service is another program, and takes a moment to listen.
fn wait_for_service(port: u16) {
    let start = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(start.elapsed().as_secs() < 20, "the service didn't start");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn copy(name: &str, service: &str) -> App {
    let mut app = Game::new(ID, "Arena", VERSION).service(service).build_headless();
    app.add_plugins((rules::plugin, bot::plugin));
    app.world_mut().resource_mut::<MultiplayerSettings>().name = name.into();
    app.finish();
    app.cleanup();
    app
}

fn run_until(apps: &mut [App], what: &str, mut done: impl FnMut(&mut [App]) -> bool) {
    let start = Instant::now();
    let mut next = start;
    while !done(apps) {
        assert!(start.elapsed().as_secs() < 30, "never happened: {what}");
        for app in apps.iter_mut() {
            app.update();
        }
        next = (next + Duration::from_secs_f64(1.0 / 64.0)).max(Instant::now() - Duration::from_millis(50));
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

fn fighters(app: &mut App) -> Vec<String> {
    let mut found = app.world_mut().query::<&Fighter>();
    let mut names: Vec<_> = found.iter(app.world()).map(|f| f.name.clone()).collect();
    names.sort();
    names
}

/// Fifty players on one server. Takes a while, so it only runs when asked:
/// `cargo test -p arena --no-default-features -F server -- --ignored crowd`
#[test]
#[ignore = "slow"]
fn crowd() {
    let (http, udp) = (47361, 47362);
    let count: usize = std::env::var("PLAYERS").ok().and_then(|n| n.parse().ok()).unwrap_or(50);
    let url = format!("http://127.0.0.1:{http}");
    let folder = std::env::temp_dir().join(format!("soapbox-crowd-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let key = "a long and random text, of course";
    std::fs::write(folder.join("service.toml"), format!("listen = '127.0.0.1:{http}'\n[server_keys]\nx = '{key}'\n"))
        .unwrap();
    let settings = format!(
        "port = {udp}\nmax_players = {count}\nsteam = false\nweb = {WEB}\nservice_url = '{url}'\nservice_key = '{key}'\n"
    );
    std::fs::write(folder.join("server.toml"), settings).unwrap();
    let _service = start(&folder, &["--service"]);
    wait_for_service(http);
    let server = start(&folder, &[]);
    let mut apps: Vec<App> = (0..count).map(|i| copy(&format!("Bot {i:02}"), &url)).collect();
    std::thread::sleep(Duration::from_secs(1));
    // Not all in the same moment, as nobody can write passes that quickly.
    for n in 1..=count {
        apps[n - 1].world_mut().commands().quick_play();
        for app in &mut apps[..n] {
            app.update();
        }
    }
    run_until(&mut apps, "everyone in", |apps| apps.iter_mut().all(|app| fighters(app).len() == count));
    // How busy the server is, from Linux.
    let used = || -> f64 {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", server.0.id())).unwrap_or_default();
        let ticks = stat.rsplit(')').next().unwrap_or_default().split_whitespace().skip(11).take(2);
        ticks.filter_map(|t| t.parse::<f64>().ok()).sum::<f64>() / 100.0
    };
    let (before, start) = (used(), Instant::now());
    while start.elapsed().as_secs() < 10 {
        for app in &mut apps {
            app.update();
        }
    }
    let share = (used() - before) / start.elapsed().as_secs_f64();
    println!("{count} players keep {:.0}% of one processor core busy", share * 100.0);
    for app in &mut apps {
        assert_eq!(fighters(app).len(), count);
    }
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn players_find_and_join_a_server() {
    let (http, udp) = (47351, 47352);
    let url = format!("http://127.0.0.1:{http}");
    let folder = std::env::temp_dir().join(format!("soapbox-service-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let key = "a long and random text, of course";
    let service = format!("listen = '127.0.0.1:{http}'\nlog_file = 'service.log'\n[server_keys]\neurope = '{key}'\n");
    std::fs::write(folder.join("service.toml"), service).unwrap();
    let settings = |key: &str| {
        format!(
            "name = 'Europe 1'\nport = {udp}\nsteam = false\nweb = {WEB}\nlog_file = 'log.txt'\n\
             service_url = '{url}'\nservice_key = '{key}'\n"
        )
    };
    std::fs::write(folder.join("server.toml"), settings(key)).unwrap();
    std::fs::write(folder.join("fake.toml"), settings("a key that someone made up").replace(&udp.to_string(), "47353"))
        .unwrap();
    let _service = start(&folder, &["--service"]);
    wait_for_service(http);
    let server = start(&folder, &[]);
    let _fake = start(&folder, &["--config", "fake.toml"]);

    let mut apps = vec![copy("Ada", &url), copy("Ben", &url)];
    let mut asked = Instant::now() - Duration::from_secs(9);
    run_until(&mut apps, "a server in the list", |apps| {
        if asked.elapsed().as_secs() > 1 {
            asked = Instant::now();
            apps[0].world_mut().commands().find_matches();
        }
        !apps[0].world().resource::<Listings>().all.is_empty()
    });
    let list = apps[0].world().resource::<Listings>().all.clone();
    assert_eq!(list.len(), 1, "the one with a made-up key isn't listed: {list:?}");
    assert_eq!((list[0].name.as_str(), list[0].players, list[0].run_by), ("Europe 1", 0, RunBy::Official));

    for app in &mut apps {
        app.world_mut().commands().join_match(Join { to: list[0].to, password: String::new() });
    }
    run_until(&mut apps, "both playing", |apps| apps.iter_mut().all(|app| fighters(app) == ["Ada", "Ben"]));

    // The list follows, and a server that is gone leaves it. Ada and Ben keep
    // running while Cy looks, or the server drops them for being silent.
    apps.push(copy("Cy", &url));
    run_until(&mut apps, "a new count", |apps| {
        if asked.elapsed().as_secs() > 1 {
            asked = Instant::now();
            apps[2].world_mut().commands().find_matches();
        }
        apps[2].world().resource::<Listings>().all.first().is_some_and(|l| l.players == 2)
    });
    drop(server);
    let mut c = apps.pop().unwrap();
    run_until(&mut apps, "both out", |apps| apps.iter().all(|a| *a.world().resource::<Session>() == Session::None));
    c.world_mut().commands().join_match(Join { to: JoinTo::Listed(1), password: String::new() });
    let mut why = Vec::new();
    run_until(std::slice::from_mut(&mut c), "an answer", |apps| {
        why.extend(apps[0].world_mut().resource_mut::<Messages<LeftMatch>>().drain());
        !why.is_empty()
    });
    assert_eq!(why, [LeftMatch(Refusal::Other("That server isn't running anymore.".into()))]);
    let _ = std::fs::remove_dir_all(folder);
}
