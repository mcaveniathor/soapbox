//! Four accounts queue, land on one ranked server, play a round and see new
//! ranks, though the service is down when the round ends.
#![cfg(feature = "server")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use arena::rules::{Fighter, Points};
use arena::{UNLOCKS, bot, rules};
use soapbox::multiplayer::{FindMatches, LeftMatch, Listings, MultiplayerSettings, Refusal};
use soapbox::prelude::*;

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
    // The test waits for both failed and successful delivery messages in the server log.
    command.env("RUST_LOG", "warn,soapbox::service::ranked=info");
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
    let mut app = arena::game().service(service).build_headless();
    app.add_plugins((rules::plugin, bot::plugin));
    app.world_mut().resource_mut::<MultiplayerSettings>().name = name.into();
    app.world_mut().commands().sign_in_for_testing(name);
    app.finish();
    app.cleanup();
    app
}

fn run_until(apps: &mut [App], seconds: u64, what: &str, mut done: impl FnMut(&mut [App]) -> bool) {
    let start = Instant::now();
    let mut next = start;
    while !done(apps) {
        assert!(start.elapsed().as_secs() < seconds, "never happened: {what}");
        for app in apps.iter_mut() {
            app.update();
        }
        next = (next + Duration::from_secs_f64(1.0 / 64.0)).max(Instant::now() - Duration::from_millis(50));
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

fn fighters(app: &mut App) -> usize {
    app.world_mut().query::<&Fighter>().iter(app.world()).count()
}

fn scores(app: &mut App) -> Vec<(String, u32, Vec2)> {
    let mut all = app.world_mut().query::<(&Fighter, &Points, &Position)>();
    all.iter(app.world()).map(|(fighter, points, at)| (fighter.name.clone(), points.0, at.0.round())).collect()
}

fn profile(app: &App) -> Option<Profile> {
    app.world().resource::<Account>().profile().cloned()
}

fn why_left(app: &mut App) -> Option<Refusal> {
    app.world_mut().resource_mut::<Messages<LeftMatch>>().drain().last().map(|l| l.0)
}

#[test]
fn four_accounts_play_a_ranked_match() {
    let (http, udp) = (47371, 47372);
    let url = format!("http://127.0.0.1:{http}");
    let folder = std::env::temp_dir().join(format!("soapbox-ranked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let key = "a long and random text, of course";
    let service = format!(
        "listen = '127.0.0.1:{http}'\ntest_accounts = true\nplacement_matches = 1\nlog_file = 'service.log'\n\
         [server_keys]\neurope = '{key}'\n"
    );
    std::fs::write(folder.join("service.toml"), service).unwrap();
    let settings = format!(
        "name = 'Ranked 1'\nport = {udp}\nsteam = false\nranked = true\nlog_file = 'log.txt'\n\
         service_url = '{url}'\nservice_key = '{key}'\n"
    );
    std::fs::write(folder.join("server.toml"), settings).unwrap();
    let service = start(&folder, &["--service"]);
    wait_for_service(http);
    let _server = start(&folder, &[]);

    let mut apps = ["Ada", "Ben", "Cy", "Dee"].map(|name| copy(name, &url));
    run_until(&mut apps, 20, "everyone signed in", |apps| apps.iter().all(|app| profile(app).is_some()));
    assert_eq!(profile(&apps[0]).unwrap().rank.matches, 0);

    // Three aren't enough.
    for app in &mut apps[..3] {
        app.world_mut().commands().find_ranked();
    }
    apps[3].world_mut().commands().find_matches();
    let wait = Instant::now();
    run_until(&mut apps, 20, "waiting", |_| wait.elapsed().as_secs() > 5);
    assert_eq!(apps.iter_mut().map(fighters).sum::<usize>(), 0);
    assert_eq!(apps[3].world().resource::<Listings>().all, [], "ranked servers aren't in the list");
    apps[3].world_mut().commands().find_ranked();
    run_until(&mut apps, 30, "everyone in one match", |apps| apps.iter_mut().all(|app| fighters(app) == 4));

    // Without a server's key, nobody can say how it ended.
    let mut fake = TcpStream::connect(("127.0.0.1", http)).unwrap();
    let body = r#"{"id":1,"places":[1,2,3,4],"players":[]}"#;
    write!(
        fake,
        "POST /server/report HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\n\
         Authorization: Bearer guess\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    fake.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 401"), "{answer}");

    // The service goes away. The match doesn't notice.
    drop(service);
    let log = || std::fs::read_to_string(folder.join("log.txt")).unwrap_or_default();
    let mut updates = 0;
    run_until(&mut apps, 240, "a result that can't be sent", |apps| {
        updates += 1;
        if updates % 640 == 0 {
            println!("{:?}", scores(&mut apps[0]));
        }
        log().contains("doesn't have the result")
    });
    assert!(folder.join("results/1.json").exists());
    let _service = start(&folder, &["--service"]);
    let mut over = [false; 4];
    run_until(&mut apps, 40, "everyone out", |apps| {
        for (app, over) in apps.iter_mut().zip(&mut over) {
            *over |= why_left(app) == Some(Refusal::Over);
        }
        over == [true; 4]
    });
    run_until(&mut apps, 40, "the result with the service", |_| log().contains("The service has the result"));
    assert!(!folder.join("results/1.json").exists());
    for app in &mut apps {
        app.world_mut().commands().refresh_profile();
    }
    run_until(&mut apps, 20, "new ranks", |apps| {
        apps.iter().all(|app| profile(app).is_some_and(|p| p.rank.matches == 1))
    });
    let profiles: Vec<Profile> = apps.iter().filter_map(profile).collect();
    assert_eq!(profiles.iter().map(|p| p.rank.wins).sum::<u32>(), 1, "{profiles:?}");
    assert!(profiles.iter().all(|p| p.rank.tier.is_some() && p.has(&UNLOCKS[0]) && !p.has(&UNLOCKS[2])));
    assert!(profiles.iter().map(|p| p.stat("takedowns")).max() == Some(10), "{profiles:?}");

    // Going away for good.
    apps[0].world_mut().commands().delete_account();
    run_until(&mut apps, 20, "deleted", |apps| profile(&apps[0]).is_none());
    assert!(std::fs::read_dir(folder.join("backups")).unwrap().count() > 0);
    let _ = std::fs::remove_dir_all(folder);
}
