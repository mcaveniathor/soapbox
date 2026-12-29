//! Finding matches to join.

use std::time::Duration;

use bevy::prelude::*;

use super::session::{Host, HostOn, Join, JoinTo, LeftMatch, Match, Session, SessionCommands};
use super::{Player, Refusal};
use crate::GameInfo;

/// A match someone could join.
#[derive(Clone, PartialEq, Debug)]
pub struct Listing {
    /// What its host called it.
    pub name: String,
    /// How many are playing.
    pub players: usize,
    /// How many fit, or 0 if that isn't known.
    pub max_players: usize,
    /// Whether it asks for a password.
    pub password: bool,
    /// The version of the game it runs.
    pub version: String,
    /// How long a message takes to get there and back, if known.
    pub ping: Option<Duration>,
    /// Who runs it.
    pub run_by: RunBy,
    /// How to join it.
    pub to: JoinTo,
}

impl Listing {
    /// Whether nobody else fits.
    pub fn full(&self) -> bool {
        self.max_players > 0 && self.players >= self.max_players
    }
}

/// Who runs a match.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum RunBy {
    /// The game's makers.
    Official,
    /// Anyone else with a dedicated server.
    Community,
    /// One of its players.
    Player,
}

/// The matches found so far. Fill it with
/// [`find_matches`](FindMatches::find_matches).
#[derive(Resource, Default, Debug)]
pub struct Listings {
    /// Everything found, in no order.
    pub all: Vec<Listing>,
    /// How many places haven't answered yet.
    pub(crate) waiting: usize,
}

impl Listings {
    /// Whether more could still turn up.
    pub fn searching(&self) -> bool {
        self.waiting > 0
    }

    /// Add what one place found, or nothing if it failed.
    #[cfg_attr(not(any(feature = "steam", feature = "server-list", feature = "service")), allow(dead_code))]
    pub(crate) fn found(&mut self, listings: impl IntoIterator<Item = Listing>) {
        self.all.extend(listings);
        self.waiting = self.waiting.saturating_sub(1);
    }
}

/// Finding matches.
pub trait FindMatches {
    /// Look for matches everywhere this copy of the game can. They appear in
    /// [`Listings`].
    fn find_matches(&mut self);
    /// Join the best match there is. If there is none, host one that others
    /// can find where that's possible, and keep looking while alone in it.
    fn quick_play(&mut self);
}

impl FindMatches for Commands<'_, '_> {
    fn find_matches(&mut self) {
        self.queue(find);
    }
    fn quick_play(&mut self) {
        self.insert_resource(QuickPlay::default());
        self.queue(find);
    }
}

/// Looking for any match. Removed when playing with someone, or on giving up.
#[derive(Resource, Default)]
pub(super) struct QuickPlay {
    /// When to look again, while waiting in our own.
    again: Option<Duration>,
    trying: Option<JoinTo>,
    /// The ones that didn't work out. They may be full by now, or gone.
    missed: Vec<JoinTo>,
}

/// Couldn't get into a match. Returns whether quick play goes on with another.
pub(super) fn try_another(world: &mut World) -> bool {
    let Some(mut quick) = world.get_resource_mut::<QuickPlay>() else { return false };
    let Some(missed) = quick.trying.take() else { return false };
    quick.missed.push(missed);
    true
}

/// How often someone waiting alone looks for others who do.
const LOOK_AGAIN: Duration = Duration::from_secs(8);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Listings>().add_systems(Update, (quick_play, stop_quick_play).chain());
}

/// Whether there is anywhere to look.
#[cfg_attr(not(feature = "client"), allow(dead_code))]
pub(super) fn can_find(world: &World) -> bool {
    #[cfg(feature = "steam")]
    if super::steam::needs_steam(world).is_ok() {
        return true;
    }
    #[cfg(feature = "server-list")]
    if world.contains_resource::<super::official::Official>() {
        return true;
    }
    #[cfg(feature = "service")]
    if world.contains_resource::<crate::service::Service>() {
        return true;
    }
    let _ = world;
    false
}

fn find(world: &mut World) {
    *world.resource_mut::<Listings>() = Listings::default();
    #[cfg(feature = "steam")]
    super::steam::find(world);
    #[cfg(feature = "server-list")]
    super::official::find(world);
    #[cfg(feature = "service")]
    crate::service::find(world);
}

fn quick_play(
    quick: Option<ResMut<QuickPlay>>,
    listings: Res<Listings>,
    session: Res<Session>,
    game: Res<GameInfo>,
    time: Res<Time<Real>>,
    players: Query<&Player>,
    ours: Option<Res<OwnListing>>,
    mut left: MessageWriter<LeftMatch>,
    mut commands: Commands,
) {
    let Some(mut quick) = quick else { return };
    let waiting = *session == Session::Hosting && players.iter().len() == 1;
    if *session != Session::None && !waiting {
        return;
    }
    if let Some(at) = quick.again {
        if time.elapsed() < at {
            return;
        }
        quick.again = None;
        commands.queue(find);
        return;
    }
    if listings.searching() || listings.is_changed() {
        return;
    }
    let ours = ours.filter(|_| waiting).map(|o| o.0);
    let left_to_try: Vec<Listing> = listings.all.iter().filter(|l| !quick.missed.contains(&l.to)).cloned().collect();
    if let Some(found) = best(&left_to_try, &game.online_version, ours) {
        quick.trying = Some(found.to);
        commands.join_match(Join { to: found.to, password: String::new() });
    } else if waiting {
        quick.again = Some(time.elapsed() + LOOK_AGAIN);
    } else if let Some(on) = host_for_anyone() {
        quick.again = Some(time.elapsed() + LOOK_AGAIN);
        commands.host_match(Host { on, ..default() });
    } else {
        commands.remove_resource::<QuickPlay>();
        left.write(LeftMatch(Refusal::Other("There are no open matches right now.".into())));
    }
}

/// Where others can find a match hosted by a player, if anywhere.
fn host_for_anyone() -> Option<HostOn> {
    #[cfg(feature = "steam")]
    return Some(HostOn::SteamPublic);
    #[cfg(not(feature = "steam"))]
    None
}

/// Our own match, as others would find it.
#[derive(Resource)]
pub(super) struct OwnListing(pub JoinTo);

fn stop_quick_play(
    quick: Option<Res<QuickPlay>>,
    session: Res<Session>,
    players: Query<(), With<Player>>,
    matches: Query<&Match>,
    left: MessageReader<LeftMatch>,
    mut commands: Commands,
) {
    let in_company = *session == Session::Joined || players.iter().len() > 1 || matches.iter().any(|m| m.playing);
    if quick.is_some() && (in_company || !left.is_empty()) {
        commands.remove_resource::<QuickPlay>();
    }
}

/// The match to send someone to who just wants to play: an official one
/// before any other, and then the fullest, so that people end up together.
///
/// Two people who each wait in a match of their own find each other's. Only
/// the one whose number is higher moves, or they would swap places.
fn best<'a>(all: &'a [Listing], version: &str, ours: Option<JoinTo>) -> Option<&'a Listing> {
    let number = |to: &JoinTo| -> Option<u64> {
        match to {
            #[cfg(feature = "steam")]
            JoinTo::Lobby(id) => Some(*id),
            #[allow(unreachable_patterns)]
            _ => None,
        }
    };
    let mine = ours.as_ref().and_then(number);
    all.iter()
        .filter(|l| !l.full() && !l.password && l.version == version && Some(l.to) != ours)
        .filter(|l| match (mine, number(&l.to)) {
            (Some(mine), Some(theirs)) if l.players <= 1 => theirs < mine,
            _ => true,
        })
        .min_by_key(|l| (l.run_by, std::cmp::Reverse(l.players), l.ping.unwrap_or(Duration::MAX), number(&l.to)))
}

#[cfg(all(test, feature = "steam"))]
mod tests {
    use super::*;

    fn lobby(id: u64, players: usize) -> Listing {
        Listing {
            name: String::new(),
            players,
            max_players: 4,
            password: false,
            version: "1".into(),
            ping: None,
            run_by: RunBy::Player,
            to: JoinTo::Lobby(id),
        }
    }

    fn pick(all: &[Listing], ours: Option<u64>) -> Option<JoinTo> {
        best(all, "1", ours.map(JoinTo::Lobby)).map(|l| l.to)
    }

    #[test]
    fn of_two_people_waiting_only_one_moves() {
        let all = [lobby(20, 1), lobby(10, 1)];
        assert_eq!(pick(&all, Some(10)), None);
        assert_eq!(pick(&all, Some(20)), Some(JoinTo::Lobby(10)));
        assert_eq!(pick(&all, None), Some(JoinTo::Lobby(10)));
        assert_eq!(pick(&[lobby(20, 2)], Some(10)), Some(JoinTo::Lobby(20)), "but both join a match with company");
    }

    #[test]
    fn quick_play_skips_what_it_cannot_join() {
        let full = lobby(1, 4);
        let locked = Listing { password: true, ..lobby(2, 3) };
        let old = Listing { version: "0".into(), ..lobby(3, 3) };
        let official = Listing { run_by: RunBy::Official, ..lobby(5, 0) };
        let mut all = vec![full, locked, old];
        assert_eq!(pick(&all, None), None);
        all.extend([lobby(4, 3), official]);
        assert_eq!(pick(&all, None), Some(JoinTo::Lobby(5)));
    }
}
