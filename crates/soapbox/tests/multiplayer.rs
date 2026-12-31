//! Several copies of a small game in one process, talking over this
//! computer's own network.
#![cfg(all(feature = "direct-connect", feature = "playtest"))]

use std::time::Duration;

use serde::{Deserialize, Serialize};
use soapbox::multiplayer::*;
use soapbox::playtest::{OnlinePlaytest, Playtest};
use soapbox::prelude::*;

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
struct Ship(f32);

#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default, MapEntities)]
struct Steer(bool);

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Chat(String);

/// Every message that arrived.
#[derive(Resource, Default)]
struct Heard(Vec<String>);

fn rules(app: &mut App) {
    replicate!(app; Ship => predict());
    app.add_player_input::<Steer>().add_player_message::<Chat>().add_server_message::<Chat>();
    app.init_resource::<Heard>();
    app.add_observer(|joined: On<Add<Player>>, players: Query<&Player>, s: Res<Session>, mut commands: Commands| {
        if s.in_charge() {
            commands.spawn((Ship(0.0), players.get(joined.entity).unwrap().owns()));
        }
    });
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

/// How long anything here may take, in seconds.
const WITHIN: f32 = 20.0;

fn game() -> Game {
    Game::new("test", "Test", "1").max_players(4)
}

#[test]
fn replication_keeps_the_declared_order_and_rollback_condition() {
    use lightyear::prelude::{ComponentRegistry, PredictionRegistry};

    #[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
    struct Hull(u8);

    let play = Playtest::new(game(), |app| {
        replicate!(app;
            Hull,
            Ship => predict().with_rollback_condition(|a, b| (a.0 - b.0).abs() > 0.5),
        );
    });
    let world = play.world();
    let components = world.resource::<ComponentRegistry>();
    assert!(components.is_registered::<Hull>() && components.is_registered::<Ship>());
    assert!(world.component_id::<Hull>().unwrap() < world.component_id::<Ship>().unwrap());
    let prediction = world.resource::<PredictionRegistry>();
    let rollback = |x| prediction.should_rollback_check(Some(&Ship(0.0)), Some(&Ship(x)), Entity::PLACEHOLDER);
    assert!(!rollback(0.5));
    assert!(rollback(0.51));
}

fn copy(name: &str) -> Playtest {
    copy_of(game(), name)
}

fn copy_of(game: Game, name: &str) -> Playtest {
    let mut copy = Playtest::new(game, rules);
    copy.world_mut().resource_mut::<MultiplayerSettings>().name = name.into();
    copy
}

fn do_(app: &mut Playtest, f: impl FnOnce(&mut Commands)) {
    f(&mut app.world_mut().commands());
    app.world_mut().flush();
}

/// Ask to join, without waiting for the answer.
fn knock(online: &mut OnlinePlaytest, guest: usize, password: &str) {
    let to = JoinTo::Address(online.address());
    do_(&mut online[guest], |c| c.join_match(Join { to, password: password.into() }));
}

fn session(app: &Playtest) -> Session {
    *app.world().resource::<Session>()
}

fn screen(app: &Playtest) -> Screen {
    *app.world().resource::<State<Screen>>().get()
}

fn players(app: &mut Playtest) -> Vec<Player> {
    let mut players: Vec<Player> = app.all::<Player>().into_iter().cloned().collect();
    players.sort_by_key(|p| p.slot);
    players
}

fn names(app: &mut Playtest) -> Vec<String> {
    players(app).into_iter().map(|p| p.name).collect()
}

/// The entity of the player with this name.
fn find(app: &mut Playtest, name: &str) -> Entity {
    let mut query = app.world_mut().query::<(Entity, &Player)>();
    query.iter(app.world()).find(|(_, p)| p.name == name).unwrap().0
}

fn my_ship(app: &mut Playtest) -> Option<f32> {
    app.mine::<Ship>().map(|s| s.0)
}

fn why_left(app: &mut Playtest) -> Option<Refusal> {
    app.world_mut().resource_mut::<Messages<LeftMatch>>().drain().last().map(|m| m.0)
}

#[test]
fn four_play_and_one_joins_late() {
    let mut all = OnlinePlaytest::of(["Ada", "Ben", "Cy"].map(copy));
    all.host();
    assert_eq!((session(&all[0]), screen(&all[0])), (Session::Hosting, Screen::Lobby));
    all.until("Ada there", WITHIN, |all| names(&mut all[0]) == ["Ada"]);

    knock(&mut all, 1, "");
    knock(&mut all, 2, "");
    all.until("everyone in the lobby", WITHIN, |all| all.iter_mut().all(|app| names(app).len() == 3));
    all.until("joined", WITHIN, |all| session(&all[1]) == Session::Joined && screen(&all[1]) == Screen::Lobby);

    do_(&mut all[1], |c| c.set_ready(true));
    all.until("Ben ready on Cy's screen", WITHIN, |all| {
        players(&mut all[2]).iter().any(|p| p.name == "Ben" && p.ready)
    });

    do_(&mut all[2], |c| c.send_to_server(Chat("hi".into())));
    do_(&mut all[0], |c| c.send_to_server(Chat("yo".into())));
    all.until("chat", WITHIN, |all| all.iter().all(|a| a.world().resource::<Heard>().0.len() == 2));
    for app in &all {
        let mut heard = app.world().resource::<Heard>().0.clone();
        heard.sort();
        assert_eq!(heard, ["Ada: yo", "Cy: hi"]);
    }

    all.start();
    all[1].input(Steer(true));
    all.run(1.0);
    all[1].input(Steer(false));

    let dee = all.add(copy("Dee"));
    all.join(dee);
    all.until("Dee playing", WITHIN, |all| screen(&all[dee]) == Screen::Playing && names(&mut all[dee]).len() == 4);
    let slots: Vec<usize> = players(&mut all[dee]).iter().map(|p| p.slot).collect();
    assert_eq!(slots, [0, 1, 2, 3]);
    all.run(1.0);

    // Dee sees how far Ben got before they joined, and everyone agrees.
    let bens = my_ship(&mut all[1]).unwrap();
    assert!(bens > 40.0, "{bens}");
    for app in &mut all {
        let ships = app.all::<Ship>();
        assert!(ships.iter().any(|s| s.0 == bens), "Ben's ship is at {bens} on their own screen");
        assert_eq!(ships.len(), 4);
    }

    // Someone leaves, then the host does.
    do_(&mut all[2], |c| c.leave_match());
    all.until("Cy gone", WITHIN, |all| {
        names(&mut all[0]) == ["Ada", "Ben", "Dee"] && names(&mut all[1]) == ["Ada", "Ben", "Dee"]
    });
    let cy = &mut all[2];
    assert_eq!((session(cy), screen(cy), why_left(cy)), (Session::None, Screen::Menu, None));
    do_(&mut all[0], |c| c.leave_match());
    all.until("back at the menu", WITHIN, |all| all.iter().all(|a| screen(a) == Screen::Menu));
    assert!(matches!(why_left(&mut all[1]), Some(Refusal::Other(_))));
    assert_eq!(names(&mut all[1]), Vec::<String>::new());
}

#[test]
fn a_guest_can_rejoin_and_play_another_round_without_duplicate_characters() {
    let mut online = Playtest::online(2, game, rules);
    online.start();
    online[1].input(Steer(true));
    online.until("the guest moves on the host", WITHIN, |all| all[0].all::<Ship>().iter().any(|ship| ship.0 > 0.0));
    online[1].input(Steer(false));
    do_(&mut online[1], |c| c.leave_match());
    online.until("the old ship is gone", WITHIN, |all| {
        screen(&all[1]) == Screen::Menu
            && all[1].all::<Ship>().is_empty()
            && names(&mut all[0]) == ["Player 0"]
            && all[0].all::<Ship>().len() == 1
    });
    online.join(1);
    online.until("the guest has a fresh ship", WITHIN, |all| {
        all.iter_mut().all(|copy| {
            screen(copy) == Screen::Playing
                && names(copy) == ["Player 0", "Player 1"]
                && copy.all::<Ship>().len() == 2
                && my_ship(copy) == Some(0.0)
        })
    });
    do_(&mut online[0], |c| c.end_match());
    online.until("both return to the lobby", WITHIN, |all| all.iter().all(|copy| screen(copy) == Screen::Lobby));
    online.start();
    online[1].input(Steer(true));
    online.until("only the guest moves in round two", WITHIN, |all| {
        all.iter_mut().enumerate().all(|(index, copy)| {
            let ships = copy.all::<Ship>();
            ships.len() == 2
                && ships.iter().any(|s| s.0 > 0.0)
                && ships.iter().any(|s| s.0 == 0.0)
                && my_ship(copy).is_some_and(|distance| (distance > 0.0) == (index == 1))
        })
    });
}

#[test]
fn after_the_host_leaves_both_can_use_the_same_apps_for_a_new_session() {
    let mut online = Playtest::online(2, game, rules);
    online.start();
    online.until("both players have ships", WITHIN, |all| all.iter_mut().all(|copy| copy.all::<Ship>().len() == 2));
    do_(&mut online[0], |c| c.leave_match());
    online.until("both menus are clear of the previous session", WITHIN, |all| {
        all.iter_mut().all(|copy| {
            session(copy) == Session::None
                && screen(copy) == Screen::Menu
                && copy.all::<Player>().is_empty()
                && copy.all::<Ship>().is_empty()
        })
    });
    assert!(why_left(&mut online[1]).is_some());
    online.host();
    online.join(1);
    online.start();
    online.until("each player owns a fresh ship", WITHIN, |all| {
        all.iter_mut().all(|copy| {
            names(copy) == ["Player 0", "Player 1"] && copy.all::<Ship>().len() == 2 && my_ship(copy) == Some(0.0)
        })
    });
}

/// Two guests are playing when the host does this. How it ended for them.
fn host_ends_it(how: impl Fn(&mut App), act: impl Fn(&mut World)) -> Vec<Option<Refusal>> {
    let mut all = Playtest::online(3, game, |app| {
        rules(app);
        how(app);
    });
    all.start();
    act(all[0].world_mut());
    // Long before they would notice by themselves.
    all.until("the guests know", 1.0, |all| all[1..].iter().all(|a| session(a) == Session::None));
    all.copies()[1..].iter_mut().map(why_left).collect()
}

/// Tells the system below, which every copy has, that this one should go.
#[derive(Resource)]
struct LeaveNow;

fn leave_when_told(mut commands: Commands) {
    commands.remove_resource::<LeaveNow>();
    commands.leave_match();
}

#[test]
fn guests_know_at_once_that_the_host_left() {
    let ended = vec![Some(Refusal::Other("The host ended the match.".into())); 2];
    let told = |world: &mut World| world.insert_resource(LeaveNow);
    let leave = || leave_when_told.run_if(resource_exists::<LeaveNow>);
    // Whenever in a frame it is.
    let first = host_ends_it(|app| _ = app.add_systems(First, leave()), told);
    assert_eq!(first, ended, "in First");
    let update = host_ends_it(|app| _ = app.add_systems(Update, leave()), told);
    assert_eq!(update, ended, "in Update");
    let last = host_ends_it(|app| _ = app.add_systems(Last, leave()), told);
    assert_eq!(last, ended, "in Last");
}

#[test]
fn guests_know_at_once_that_the_host_quit() {
    let quit = |world: &mut World| _ = world.write_message(AppExit::Success);
    let ended = vec![Some(Refusal::Other("The host ended the match.".into())); 2];
    assert_eq!(host_ends_it(|_| (), quit), ended);
}

#[test]
fn the_host_knows_at_once_that_a_guest_quit() {
    let mut all = Playtest::online(2, game, rules);
    all.start();
    all[1].world_mut().write_message(AppExit::Success);
    all.until("the guest is gone", 1.0, |all| names(&mut all[0]) == ["Player 0"]);
}

#[test]
fn only_the_right_people_get_in() {
    let version = |version: &str| Game::new("test", "Test", version).max_players(4);
    let mut all = OnlinePlaytest::of([copy_of(version("2"), "Ada")]);
    all[0].world_mut().resource_mut::<MultiplayerSettings>().max_players = 2;
    let on = HostOn::Port(all.address().port());
    do_(&mut all[0], |c| c.host_match(Host { on, password: "sesame".into(), ..default() }));

    let refused = |all: &mut OnlinePlaytest, of: &str, password: &str| {
        let ben = all.add(copy_of(version(of), "Ben"));
        knock(all, ben, password);
        all.until("an answer", WITHIN, |all| session(&all[ben]) != Session::Joining);
        why_left(&mut all[ben])
    };
    assert_eq!(refused(&mut all, "1", "sesame"), Some(Refusal::Version("2".into())));
    assert_eq!(refused(&mut all, "2", "guess"), Some(Refusal::Password));

    let cy = all.add(copy_of(version("2"), "Cy"));
    knock(&mut all, cy, "sesame");
    all.until("Cy in", WITHIN, |all| session(&all[cy]) == Session::Joined);
    assert_eq!(refused(&mut all, "2", "sesame"), Some(Refusal::Full));

    let cy_there = find(&mut all[0], "Cy");
    do_(&mut all[0], |c| c.kick(cy_there, "too good"));
    all.until("Cy out", WITHIN, |all| session(&all[cy]) == Session::None);
    assert_eq!(why_left(&mut all[cy]), Some(Refusal::Kicked("too good".into())));
    assert_eq!(names(&mut all[0]), ["Ada"]);
    assert_eq!(all[0].all::<Ship>().len(), 1);

    // Nobody answers at an empty address.
    let mut alone = OnlinePlaytest::of([copy("Dee")]);
    knock(&mut alone, 0, "");
    alone.until("giving up", WITHIN, |all| session(&all[0]) == Session::None);
    assert!(matches!(why_left(&mut alone[0]), Some(Refusal::Other(_))));
}

#[test]
#[should_panic(expected = "copy 1 couldn't join: The match is full.")]
fn a_test_hears_why_someone_could_not_join() {
    Playtest::online(2, || game().max_players(1), rules);
}

#[test]
#[should_panic(expected = "copy 1: Joined, Lobby, players: Player 0, Player 1")]
fn a_test_that_waits_in_vain_says_what_everyone_was_doing() {
    Playtest::online(2, game, rules).until("pigs fly", 0.5, |_| false);
}

#[test]
#[should_panic(expected = "this copy plays with others")]
fn time_passes_for_everyone_or_no_one() {
    OnlinePlaytest::of([copy("Ada")])[0].ticks(1);
}

#[test]
fn a_duel_starts_when_the_opponent_arrives() {
    // Another version, but the same rules.
    let mut all = OnlinePlaytest::of([("Ada", "1.0"), ("Ben", "1.1")].map(|(name, version)| {
        copy_of(Game::new("test", "Test", version).online_version("7").max_players(2).start_when_full(), name)
    }));
    all.host();
    all.run(0.3);
    assert_eq!(screen(&all[0]), Screen::Lobby);
    all.join(1);
    all.until("both playing", WITHIN, |all| all.iter().all(|a| screen(a) == Screen::Playing));
}

#[test]
fn admins_can_remove_others() {
    let mut all = Playtest::online(3, game, rules);
    all.until("everyone there", WITHIN, |all| all.iter_mut().all(|app| names(app).len() == 3));

    let target = find(&mut all[1], "Player 2");
    do_(&mut all[1], |c| c.kick(target, ""));
    all.run(0.5);
    assert_eq!(names(&mut all[0]), ["Player 0", "Player 1", "Player 2"], "Player 1 isn't an admin");

    let admin = find(&mut all[0], "Player 1");
    all[0].world_mut().get_mut::<Player>(admin).unwrap().admin = true;
    do_(&mut all[1], |c| c.kick(target, ""));
    all.until("Player 2 out", WITHIN, |all| session(&all[2]) == Session::None);
    assert_eq!(names(&mut all[0]), ["Player 0", "Player 1"]);
}

#[test]
fn playing_alone_uses_the_same_rules() {
    let mut a = copy("Ada");
    a.ticks(6);
    assert_eq!(session(&a), Session::None);
    a.input(Steer(true));
    a.start();
    a.ticks(32);
    assert_eq!((session(&a), names(&mut a)), (Session::Local, vec!["Ada".to_string()]));
    assert!(my_ship(&mut a).unwrap() > 15.0);
    a.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Menu);
    a.ticks(6);
    assert_eq!((session(&a), names(&mut a).len(), my_ship(&mut a)), (Session::None, 0, None));
}

/// With 100 ms from one computer to the other and back.
#[test]
fn your_own_movement_does_not_wait_for_the_network() {
    let mut all = OnlinePlaytest::of(["Ada", "Ben"].map(|name| {
        let mut copy = copy(name);
        copy.world_mut().resource_mut::<MultiplayerSettings>().bad_network =
            Some(BadNetwork { delay: Duration::from_millis(50), jitter: Duration::from_millis(5), loss: 0.02 });
        copy
    }));
    all.host();
    all.join(1);
    all.start();
    all.until("a ship for Ben", WITHIN, |all| my_ship(&mut all[1]).is_some());
    all.run(1.5);

    let bens_on_adas = |app: &mut Playtest| {
        let mut ships = app.world_mut().query_filtered::<&Ship, Without<Controlled>>();
        ships.iter(app.world()).next().unwrap().0
    };
    assert_eq!(my_ship(&mut all[1]), Some(0.0));
    all[1].input(Steer(true));
    let mut last = 0.0;
    let mut moved_after = None;
    for frame in 0..64 {
        all.frame();
        let now = my_ship(&mut all[1]).unwrap();
        assert!(now >= last - 0.001, "jumped back from {last} to {now}");
        last = now;
        if now > 0.0 && moved_after.is_none() {
            moved_after = Some((frame, bens_on_adas(&mut all[0])));
        }
    }
    let (frame, on_adas) = moved_after.expect("moved");
    assert!(frame <= 3, "took {frame} frames");
    assert_eq!(on_adas, 0.0, "the host can't know yet");
    all[1].input(Steer(false));
    all.run(1.0);
    assert_eq!(my_ship(&mut all[1]).unwrap(), bens_on_adas(&mut all[0]));
}

#[cfg(feature = "voice-chat")]
#[test]
fn voices_reach_those_who_want_to_hear_them() {
    use soapbox::multiplayer::{TalkWith, VoiceSettings};
    let mut all = OnlinePlaytest::of(["Ada", "Ben", "Cy", "Dee"].map(|name| {
        let mut copy = copy(name);
        copy.world_mut().resource_mut::<VoiceSettings>().talk_with =
            if name == "Dee" { TalkWith::Off } else { TalkWith::Everyone };
        copy
    }));
    all.host();
    for guest in 1..4 {
        knock(&mut all, guest, "");
    }
    all.until("everyone is there", WITHIN, |all| all.iter_mut().all(|app| players(app).len() == 4));
    let talk = |app: &mut Playtest, on: bool| {
        let mut voice = app.world_mut().resource_mut::<Voice>();
        (voice.mic_wanted, voice.tone) = (on, Some(300.0));
    };
    let talking = |app: &mut Playtest| {
        let mut found = app.world_mut().query_filtered::<&Player, With<Speaking>>();
        let mut found: Vec<String> = found.iter(app.world()).map(|p| p.name.clone()).collect();
        found.sort();
        found.join(" ")
    };
    let hear = |all: &mut OnlinePlaytest| all.into_iter().map(talking).collect::<Vec<_>>();
    // Three at once: the host and two others. One wants nothing to do with it.
    for app in &mut all {
        talk(app, true);
    }
    all.run(1.0);
    assert_eq!(hear(&mut all), ["Ada Ben Cy", "Ada Ben Cy", "Ada Ben Cy", ""]);
    assert!(!all[3].world().resource::<Voice>().mic_on(), "nobody to talk to");

    // Ben mutes Cy, who still hears Ben. Ada stops.
    talk(&mut all[0], false);
    let cys = players(&mut all[1]).into_iter().find(|p| p.name == "Cy").unwrap();
    all[1].world_mut().resource_mut::<Voice>().mute(&cys, true);
    all.run(1.0);
    assert_eq!(hear(&mut all), ["Ben Cy", "Ben", "Ben Cy", ""]);

    // Ada puts Cy on another team, and Ben in the clear again.
    all[1].world_mut().resource_mut::<Voice>().mute(&cys, false);
    let cy = find(&mut all[0], "Cy");
    all[0].world_mut().entity_mut(cy).insert(VoiceGroup(1));
    all.run(1.0);
    assert_eq!(hear(&mut all), ["Ben", "Ben", "Cy", ""]);
}
