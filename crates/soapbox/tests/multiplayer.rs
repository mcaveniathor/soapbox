//! Several copies of a small game in one process, talking over this
//! computer's own network.
#![cfg(feature = "direct-connect")]

use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use bevy::ecs::entity::MapEntities;
use serde::{Deserialize, Serialize};
use soapbox::multiplayer::*;
use soapbox::prelude::*;

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
struct Ship(f32);

#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default)]
struct Steer(bool);

impl MapEntities for Steer {
    fn map_entities<M: EntityMapper>(&mut self, _: &mut M) {}
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Chat(String);

/// What this copy's player is pressing.
#[derive(Resource, Default)]
struct Pressing(bool);

/// Every message that arrived.
#[derive(Resource, Default)]
struct Heard(Vec<String>);

fn rules(app: &mut App) {
    app.component::<Ship>().replicate().predict();
    app.add_player_input::<Steer>().add_player_message::<Chat>().add_server_message::<Chat>();
    app.init_resource::<Pressing>().init_resource::<Heard>();
    app.add_observer(|joined: On<Add<Player>>, players: Query<&Player>, s: Res<Session>, mut commands: Commands| {
        if s.in_charge() {
            commands.spawn((Ship(0.0), players.get(joined.entity).unwrap().owns()));
        }
    });
    app.add_systems(
        FixedPreUpdate,
        (|pressing: Res<Pressing>, mut input: Query<&mut ActionState<Steer>, With<InputMarker<Steer>>>| {
            for mut input in &mut input {
                input.0 = Steer(pressing.0);
            }
        })
        .in_set(WriteInput),
    );
    app.add_systems(FixedUpdate, |mut ships: Query<(&mut Ship, &ActionState<Steer>), Simulated>| {
        for (mut ship, input) in &mut ships {
            if input.0.0 {
                ship.0 += 1.0;
            }
        }
    });
    app.add_systems(
        Update,
        |mut said: MessageReader<FromPlayer<Chat>>,
         mut told: MessageReader<FromServer<Chat>>,
         players: Query<&Player>,
         mut heard: ResMut<Heard>,
         mut commands: Commands| {
            for said in said.read() {
                let name = &players.get(said.player).unwrap().name;
                commands.send_to(To::All, Chat(format!("{name}: {}", said.message.0)));
            }
            heard.0.extend(told.read().map(|m| m.0.0.clone()));
        },
    );
}

fn copy(name: &str, version: &str) -> App {
    copy_of(Game::new("test", "Test", version).max_players(4), name)
}

fn copy_of(game: Game, name: &str) -> App {
    let mut app = game.build_headless();
    rules(&mut app);
    app.world_mut().resource_mut::<MultiplayerSettings>().name = name.into();
    app.finish();
    app.cleanup();
    app
}

/// Run every copy side by side, in real time, until something is true of them.
fn until(apps: &mut [&mut App], what: &str, mut done: impl FnMut(&mut [&mut App]) -> bool) {
    let start = Instant::now();
    let mut next = start;
    while !done(apps) {
        assert!(start.elapsed() < Duration::from_secs(20), "never happened: {what}");
        for app in apps.iter_mut() {
            app.update();
        }
        next += Duration::from_secs_f64(1.0 / 64.0);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

fn run_for(apps: &mut [&mut App], seconds: f32) {
    let start = Instant::now();
    until(apps, "time passing", |_| start.elapsed().as_secs_f32() > seconds);
}

fn do_(app: &mut App, f: impl FnOnce(&mut Commands)) {
    f(&mut app.world_mut().commands());
    app.world_mut().flush();
}

fn host(app: &mut App, port: u16) {
    do_(app, |c| c.host_match(Host { on: HostOn::Port(port), ..default() }));
}

fn join(app: &mut App, port: u16, password: &str) {
    let to = JoinTo::Address(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port));
    do_(app, |c| c.join_match(Join { to, password: password.into() }));
}

fn session(app: &App) -> Session {
    *app.world().resource::<Session>()
}

fn screen(app: &App) -> Screen {
    *app.world().resource::<State<Screen>>().get()
}

fn players(app: &mut App) -> Vec<Player> {
    let mut query = app.world_mut().query::<&Player>();
    let mut players: Vec<Player> = query.iter(app.world()).cloned().collect();
    players.sort_by_key(|p| p.slot);
    players
}

fn names(app: &mut App) -> Vec<String> {
    players(app).into_iter().map(|p| p.name).collect()
}

fn my_ship(app: &mut App) -> Option<f32> {
    let mut query = app.world_mut().query_filtered::<&Ship, With<Controlled>>();
    query.iter(app.world()).next().map(|s| s.0)
}

fn why_left(app: &mut App) -> Option<Refusal> {
    app.world_mut().resource_mut::<Messages<LeftMatch>>().drain().last().map(|m| m.0)
}

#[test]
fn four_play_and_one_joins_late() {
    let port = 47311;
    let [mut a, mut b, mut c, mut d] = ["Ada", "Ben", "Cy", "Dee"].map(|name| copy(name, "1"));
    host(&mut a, port);
    run_for(&mut [&mut a], 0.2);
    assert_eq!((session(&a), screen(&a)), (Session::Hosting, Screen::Lobby));
    assert_eq!(names(&mut a), ["Ada"]);

    join(&mut b, port, "");
    join(&mut c, port, "");
    let all = &mut [&mut a, &mut b, &mut c];
    until(all, "everyone in the lobby", |all| all.iter_mut().all(|app| names(app).len() == 3));
    until(all, "joined", |all| session(all[1]) == Session::Joined && screen(all[1]) == Screen::Lobby);

    do_(all[1], |c| c.set_ready(true));
    until(all, "Ben ready on Cy's screen", |all| players(all[2]).iter().any(|p| p.name == "Ben" && p.ready));

    do_(all[2], |c| c.send_to_server(Chat("hi".into())));
    do_(all[0], |c| c.send_to_server(Chat("yo".into())));
    until(all, "chat", |all| all.iter().all(|a| a.world().resource::<Heard>().0.len() == 2));
    let mut heard = all[1].world().resource::<Heard>().0.clone();
    heard.sort();
    assert_eq!(heard, ["Ada: yo", "Cy: hi"]);

    do_(all[0], |c| c.start_match());
    until(all, "everyone playing", |all| all.iter().all(|a| screen(a) == Screen::Playing));

    all[1].world_mut().resource_mut::<Pressing>().0 = true;
    run_for(all, 1.0);
    all[1].world_mut().resource_mut::<Pressing>().0 = false;

    join(&mut d, port, "");
    let all = &mut [&mut a, &mut b, &mut c, &mut d];
    until(all, "Dee playing", |all| screen(all[3]) == Screen::Playing && names(all[3]).len() == 4);
    let slots: Vec<usize> = players(all[3]).iter().map(|p| p.slot).collect();
    assert_eq!(slots, [0, 1, 2, 3]);
    run_for(all, 1.0);

    // Dee sees how far Ben got before they joined, and everyone agrees.
    let bens = my_ship(all[1]).unwrap();
    assert!(bens > 40.0, "{bens}");
    for app in all.iter_mut() {
        let mut ships = app.world_mut().query::<&Ship>();
        assert!(ships.iter(app.world()).any(|s| s.0 == bens), "Ben's ship is at {bens} on their own screen");
        assert_eq!(ships.iter(app.world()).count(), 4);
    }

    // Someone leaves, then the host does.
    do_(all[2], |c| c.leave_match());
    until(all, "Cy gone", |all| names(all[0]) == ["Ada", "Ben", "Dee"] && names(all[1]) == ["Ada", "Ben", "Dee"]);
    assert_eq!((session(all[2]), screen(all[2]), why_left(all[2])), (Session::None, Screen::Menu, None));
    do_(all[0], |c| c.leave_match());
    until(all, "back at the menu", |all| all.iter().all(|a| screen(a) == Screen::Menu));
    assert!(matches!(why_left(all[1]), Some(Refusal::Other(_))));
    assert_eq!(names(all[1]), Vec::<String>::new());
}

#[test]
fn only_the_right_people_get_in() {
    let port = 47312;
    let mut a = copy("Ada", "2");
    a.world_mut().resource_mut::<MultiplayerSettings>().max_players = 2;
    do_(&mut a, |c| c.host_match(Host { on: HostOn::Port(port), password: "sesame".into(), ..default() }));

    let refused = |a: &mut App, version: &str, password: &str| {
        let mut b = copy("Ben", version);
        join(&mut b, port, password);
        until(&mut [a, &mut b], "an answer", |all| session(all[1]) != Session::Joining);
        why_left(&mut b)
    };
    assert_eq!(refused(&mut a, "1", "sesame"), Some(Refusal::Version("2".into())));
    assert_eq!(refused(&mut a, "2", "guess"), Some(Refusal::Password));

    let mut c = copy("Cy", "2");
    join(&mut c, port, "sesame");
    until(&mut [&mut a, &mut c], "Cy in", |all| session(all[1]) == Session::Joined);
    assert_eq!(refused(&mut a, "2", "sesame"), Some(Refusal::Full));

    let mut query = a.world_mut().query::<(Entity, &Player)>();
    let cy = query.iter(a.world()).find(|(_, p)| p.name == "Cy").unwrap().0;
    do_(&mut a, |c| c.kick(cy, "too good"));
    until(&mut [&mut a, &mut c], "Cy out", |all| session(all[1]) == Session::None);
    assert_eq!(why_left(&mut c), Some(Refusal::Kicked("too good".into())));
    assert_eq!(names(&mut a), ["Ada"]);
    let mut ships = a.world_mut().query::<&Ship>();
    assert_eq!(ships.iter(a.world()).count(), 1);

    // Nobody answers at an empty address.
    join(&mut c, 47399, "");
    until(&mut [&mut c], "giving up", |all| session(all[0]) == Session::None);
    assert!(matches!(why_left(&mut c), Some(Refusal::Other(_))));
}

#[test]
fn a_duel_starts_when_the_opponent_arrives() {
    let port = 47329;
    // Another version, but the same rules.
    let [mut a, mut b] = [("Ada", "1.0"), ("Ben", "1.1")].map(|(name, version)| {
        copy_of(Game::new("test", "Test", version).online_version("7").max_players(2).start_when_full(), name)
    });
    host(&mut a, port);
    run_for(&mut [&mut a], 0.3);
    assert_eq!(screen(&a), Screen::Lobby);
    join(&mut b, port, "");
    until(&mut [&mut a, &mut b], "both playing", |all| all.iter().all(|a| screen(a) == Screen::Playing));
}

#[test]
fn admins_can_remove_others() {
    let port = 47317;
    let [mut a, mut b, mut c] = ["Ada", "Ben", "Cy"].map(|name| copy(name, "1"));
    host(&mut a, port);
    join(&mut b, port, "");
    until(&mut [&mut a, &mut b], "Ben in", |all| session(all[1]) == Session::Joined);
    join(&mut c, port, "");
    until(&mut [&mut a, &mut b, &mut c], "Cy in", |all| names(all[1]).len() == 3);
    let find = |app: &mut App, name: &str| {
        let mut query = app.world_mut().query::<(Entity, &Player)>();
        query.iter(app.world()).find(|(_, p)| p.name == name).unwrap().0
    };

    let target = find(&mut b, "Cy");
    do_(&mut b, |c| c.kick(target, ""));
    run_for(&mut [&mut a, &mut b, &mut c], 0.5);
    assert_eq!(names(&mut a), ["Ada", "Ben", "Cy"], "Ben isn't an admin");

    let ben = find(&mut a, "Ben");
    a.world_mut().get_mut::<Player>(ben).unwrap().admin = true;
    do_(&mut b, |c| c.kick(target, ""));
    until(&mut [&mut a, &mut b, &mut c], "Cy out", |all| session(all[2]) == Session::None);
    assert_eq!(names(&mut a), ["Ada", "Ben"]);
}

#[test]
fn playing_alone_uses_the_same_rules() {
    let mut a = copy("Ada", "1");
    run_for(&mut [&mut a], 0.1);
    assert_eq!(session(&a), Session::None);
    a.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Playing);
    a.world_mut().resource_mut::<Pressing>().0 = true;
    run_for(&mut [&mut a], 0.5);
    assert_eq!((session(&a), names(&mut a)), (Session::Local, vec!["Ada".to_string()]));
    assert!(my_ship(&mut a).unwrap() > 15.0);
    a.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Menu);
    run_for(&mut [&mut a], 0.1);
    assert_eq!((session(&a), names(&mut a).len(), my_ship(&mut a)), (Session::None, 0, None));
}

/// With 100 ms from one computer to the other and back.
#[test]
fn your_own_movement_does_not_wait_for_the_network() {
    let port = 47313;
    let [mut a, mut b] = ["Ada", "Ben"].map(|name| copy(name, "1"));
    for app in [&mut a, &mut b] {
        app.world_mut().resource_mut::<MultiplayerSettings>().bad_network =
            Some(BadNetwork { delay: Duration::from_millis(50), jitter: Duration::from_millis(5), loss: 0.02 });
    }
    host(&mut a, port);
    join(&mut b, port, "");
    let all = &mut [&mut a, &mut b];
    until(all, "Ben in", |all| session(all[1]) == Session::Joined);
    do_(all[0], |c| c.start_match());
    until(all, "a ship each", |all| my_ship(all[1]).is_some() && screen(all[1]) == Screen::Playing);
    run_for(all, 1.5);

    let bens_on_adas = |app: &mut App| {
        let mut ships = app.world_mut().query_filtered::<&Ship, Without<Controlled>>();
        ships.iter(app.world()).next().unwrap().0
    };
    assert_eq!(my_ship(all[1]), Some(0.0));
    all[1].world_mut().resource_mut::<Pressing>().0 = true;
    let mut last = 0.0;
    let mut moved_after = None;
    for frame in 0..64 {
        run_for(all, 0.0);
        until(all, "a frame", {
            let mut ran = false;
            move |_| std::mem::replace(&mut ran, true)
        });
        let now = my_ship(all[1]).unwrap();
        assert!(now >= last - 0.001, "jumped back from {last} to {now}");
        last = now;
        if now > 0.0 && moved_after.is_none() {
            moved_after = Some((frame, bens_on_adas(all[0])));
        }
    }
    let (frame, on_adas) = moved_after.expect("moved");
    assert!(frame <= 3, "took {frame} frames");
    assert_eq!(on_adas, 0.0, "the host can't know yet");
    all[1].world_mut().resource_mut::<Pressing>().0 = false;
    run_for(all, 1.0);
    assert_eq!(my_ship(all[1]).unwrap(), bens_on_adas(all[0]));
}

#[cfg(feature = "voice-chat")]
#[test]
fn voices_reach_those_who_want_to_hear_them() {
    use soapbox::multiplayer::{TalkWith, VoiceSettings};
    let port = 47323;
    let mut apps = ["Ada", "Ben", "Cy", "Dee"].map(|name| copy(name, "1.0"));
    for app in &mut apps {
        app.world_mut().resource_mut::<VoiceSettings>().talk_with = TalkWith::Everyone;
    }
    apps[3].world_mut().resource_mut::<VoiceSettings>().talk_with = TalkWith::Off;
    let [ada, ben, cy, dee] = &mut apps;
    let all = &mut [ada, ben, cy, dee];
    host(all[0], port);
    for app in &mut all[1..] {
        join(app, port, "");
    }
    until(all, "everyone is there", |all| all.iter_mut().all(|app| players(app).len() == 4));
    let talk = |app: &mut App, on: bool| {
        let mut voice = app.world_mut().resource_mut::<Voice>();
        (voice.mic_wanted, voice.tone) = (on, Some(300.0));
    };
    let talking = |app: &mut App| {
        let mut found = app.world_mut().query_filtered::<&Player, With<Speaking>>();
        let mut found: Vec<String> = found.iter(app.world()).map(|p| p.name.clone()).collect();
        found.sort();
        found.join(" ")
    };
    let hear = |all: &mut [&mut App]| all.iter_mut().map(|app| talking(app)).collect::<Vec<_>>();
    // Three at once: the host and two others. One wants nothing to do with it.
    for app in all.iter_mut() {
        talk(app, true);
    }
    run_for(all, 1.0);
    assert_eq!(hear(all), ["Ada Ben Cy", "Ada Ben Cy", "Ada Ben Cy", ""]);
    assert!(!all[3].world().resource::<Voice>().mic_on(), "nobody to talk to");

    // Ben mutes Cy, who still hears Ben. Ada stops.
    talk(all[0], false);
    let cys = players(all[1]).into_iter().find(|p| p.name == "Cy").unwrap();
    all[1].world_mut().resource_mut::<Voice>().mute(&cys, true);
    run_for(all, 1.0);
    assert_eq!(hear(all), ["Ben Cy", "Ben", "Ben Cy", ""]);

    // Ada puts Cy on another team, and Ben in the clear again.
    all[1].world_mut().resource_mut::<Voice>().mute(&cys, false);
    let mut on_adas = all[0].world_mut().query::<(Entity, &Player)>();
    let cy = on_adas.iter(all[0].world()).find(|(_, p)| p.name == "Cy").unwrap().0;
    all[0].world_mut().entity_mut(cy).insert(VoiceGroup(1));
    run_for(all, 1.0);
    assert_eq!(hear(all), ["Ben", "Ben", "Cy", ""]);
}
