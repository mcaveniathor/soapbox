//! Several copies of a game in one test, playing with each other.

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::ops::{Index, IndexMut};
use std::sync::Mutex;
use std::time::Instant;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use super::Playtest;
use crate::multiplayer::{Entered, HostOn, LeftMatch, MultiplayerSettings, Player, Session, SessionCommands};
use crate::{Game, Screen};

/// How long joining and starting may take, in seconds. Joining gives up by
/// itself a little sooner, and says why.
const WITHIN: f32 = 20.0;

/// Copies of a game that play with each other over this computer's own
/// network. Made by [`Playtest::online`], or by [`of`](Self::of) if they
/// aren't all alike.
///
/// `online[0]` is the copy that hosts, and `online[1]` the first guest. Look
/// into them and give them input as in any [`Playtest`]; only time passes for
/// all of them at once, with [`run`](Self::run) and [`until`](Self::until).
///
/// That is real time, because the network code measures real delays. So these
/// tests take as long as they play, and don't come out exactly the same every
/// time. Wait for something with `until` instead of counting on a moment, and
/// test whatever doesn't need a second player with [`Playtest::new`].
pub struct OnlinePlaytest {
    copies: Vec<Playtest>,
    address: SocketAddr,
    /// When the next frame is due.
    next: Instant,
}

impl Playtest {
    /// Build this many copies of a game, let the first host and the others
    /// join. They are in the lobby then; go on with
    /// [`start`](OnlinePlaytest::start).
    ///
    /// Their players are called "Player 0", "Player 1" and so on, and have the
    /// [`slot`](Player::slot) with the same number.
    ///
    /// # Panics
    ///
    /// If someone can't join.
    #[track_caller]
    pub fn online(players: usize, game: impl Fn() -> Game, rules: impl Fn(&mut App)) -> OnlinePlaytest {
        let copies = (0..players).map(|i| {
            let mut copy = Playtest::new(game(), &rules);
            copy.world_mut().resource_mut::<MultiplayerSettings>().name = format!("Player {i}");
            copy
        });
        let mut online = OnlinePlaytest::of(copies);
        online.host();
        // One after another, so that everyone gets the same slot every time.
        for guest in 1..players {
            online.join(guest);
        }
        online
    }
}

impl OnlinePlaytest {
    /// Run these copies side by side, for tests in which they differ or don't
    /// all join. They are at the menu until they [`host`](Self::host) and
    /// [`join`](Self::join).
    ///
    /// # Panics
    ///
    /// If there are none.
    #[track_caller]
    pub fn of(copies: impl IntoIterator<Item = Playtest>) -> Self {
        let address = SocketAddr::new(Ipv4Addr::LOCALHOST.into(), free_port());
        let mut online = Self { copies: Vec::new(), address, next: Instant::now() };
        for copy in copies {
            online.add(copy);
        }
        assert!(!online.copies.is_empty(), "an online test needs a copy of the game");
        online
    }

    /// Bring in one more copy, for instance to join late. Returns its number.
    pub fn add(&mut self, mut copy: Playtest) -> usize {
        copy.online = true;
        copy.world_mut().insert_resource(TimeUpdateStrategy::Automatic);
        self.copies.push(copy);
        self.copies.len() - 1
    }

    /// Where the first copy hosts: on a port that nothing else used. For tests
    /// that host or join in their own way, such as with a password.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Let the first copy host, and wait until it is in the lobby.
    #[track_caller]
    pub fn host(&mut self) {
        let on = HostOn::Port(self.address.port());
        self[0].world_mut().commands().host_match(on);
        self.until("the first copy hosts", WITHIN, |copies| {
            let host = &mut copies[0];
            if let Some(why) = host.why_left() {
                panic!("copy 0 couldn't host: {why}");
            }
            session(host) == Session::Hosting && *host.world().resource::<State<Screen>>().get() == Screen::Lobby
        });
    }

    /// Let this copy join the first, and wait until it has.
    ///
    /// # Panics
    ///
    /// If it isn't let in.
    #[track_caller]
    pub fn join(&mut self, copy: usize) {
        let address = self.address;
        let world = self[copy].world_mut();
        world.commands().join_match(address);
        world.flush();
        self.until(&format!("copy {copy} joins"), WITHIN, |copies| session(&copies[copy]) != Session::Joining);
        if session(&self[copy]) != Session::Joined {
            let why = self[copy].why_left().unwrap_or_default();
            panic!("copy {copy} couldn't join: {why}");
        }
    }

    /// Let the host start the match, and wait until everyone who joined is on
    /// [`Screen::Playing`] and has had their `PlayerEnters`. What the rules
    /// give them for it reaches the guests a moment later.
    #[track_caller]
    pub fn start(&mut self) {
        self[0].world_mut().commands().start_match();
        self.until("everyone plays", WITHIN, |copies| {
            let world = copies[0].world_mut();
            let waiting = world.query_filtered::<(), (With<Player>, Without<Entered>)>().iter(world).count();
            let mut there = copies.iter().filter(|copy| session(copy).online());
            waiting == 0 && there.all(|copy| *copy.world().resource::<State<Screen>>().get() == Screen::Playing)
        });
    }

    /// Let this many seconds pass.
    pub fn run(&mut self, seconds: f32) {
        let start = Instant::now();
        while start.elapsed().as_secs_f32() < seconds {
            self.frame();
        }
    }

    /// Let time pass until something is true of the copies. `what` is for the
    /// message if it never is.
    ///
    /// # Panics
    ///
    /// If it isn't true after this many seconds.
    #[track_caller]
    pub fn until(&mut self, what: &str, seconds: f32, mut done: impl FnMut(&mut [Playtest]) -> bool) {
        let start = Instant::now();
        while !done(&mut self.copies) {
            if start.elapsed().as_secs_f32() >= seconds {
                panic!("waited {seconds} seconds until {what}, and gave up.{}", self.describe());
            }
            self.frame();
        }
    }

    /// Update every copy once, then wait until the next update is due. There
    /// are as many in a second as the game has ticks. A copy that quit, with
    /// `AppExit`, stands still from then on.
    pub fn frame(&mut self) {
        for copy in &mut self.copies {
            if !copy.quit {
                copy.app.update();
                copy.quit = copy.app.should_exit().is_some();
            }
        }
        self.next += self[0].world().resource::<Time<Fixed>>().timestep();
        let now = Instant::now();
        // A computer that can't keep up doesn't have to make up for it.
        self.next = self.next.max(now);
        std::thread::sleep(self.next - now);
    }

    /// Visit every copy, the host first.
    pub fn iter(&self) -> std::slice::Iter<'_, Playtest> {
        self.copies.iter()
    }

    /// Visit every copy to give it input or query its world, the host first.
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, Playtest> {
        self.copies.iter_mut()
    }

    /// Every copy, the host first. Use this for a slice such as `&mut online.copies()[1..]`.
    /// To visit them all, loop over `&online` or `&mut online`.
    pub fn copies(&mut self) -> &mut [Playtest] {
        &mut self.copies
    }

    /// What every copy is doing, for when it isn't what the test expected.
    fn describe(&mut self) -> String {
        let mut text = String::new();
        for (i, copy) in self.copies.iter_mut().enumerate() {
            let screen = *copy.world().resource::<State<Screen>>().get();
            let session = session(copy);
            let mut players: Vec<_> = copy.all::<Player>().iter().map(|p| (p.slot, p.name.clone())).collect();
            players.sort();
            let names: Vec<_> = players.into_iter().map(|(_, name)| name).collect();
            let quit = if copy.quit { "quit, " } else { "" };
            text += &format!("\n  copy {i}: {quit}{session:?}, {screen:?}, players: {}", names.join(", "));
        }
        text
    }
}

impl<'a> IntoIterator for &'a OnlinePlaytest {
    type Item = &'a Playtest;
    type IntoIter = std::slice::Iter<'a, Playtest>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut OnlinePlaytest {
    type Item = &'a mut Playtest;
    type IntoIter = std::slice::IterMut<'a, Playtest>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl Index<usize> for OnlinePlaytest {
    type Output = Playtest;
    fn index(&self, copy: usize) -> &Playtest {
        &self.copies[copy]
    }
}

impl IndexMut<usize> for OnlinePlaytest {
    fn index_mut(&mut self, copy: usize) -> &mut Playtest {
        &mut self.copies[copy]
    }
}

impl Playtest {
    /// The reason that the menu would show for the last match that ended.
    fn why_left(&self) -> Option<String> {
        self.world().resource::<Messages<LeftMatch>>().iter_current_update_messages().last().map(|m| m.0.to_string())
    }
}

fn session(copy: &Playtest) -> Session {
    *copy.world().resource::<Session>()
}

/// A port that nothing uses, and that no other test in this program got.
fn free_port() -> u16 {
    static TAKEN: Mutex<Option<HashSet<u16>>> = Mutex::new(None);
    let mut taken = TAKEN.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let port = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|socket| socket.local_addr());
        let port = port.expect("this computer has a free port").port();
        if taken.get_or_insert_default().insert(port) {
            return port;
        }
    }
}
