//! Your own service: one program that all copies of the game and all your
//! servers know. It lists the servers, lets players in and, with accounts,
//! keeps their ranks and unlocks.
//!
//! A game says where it is with [`Game::service`](crate::Game::service). The
//! service is the dedicated server program in another mode, started with
//! `--service`. Browser games need it, because a browser can't use Steam's
//! server list and has no other way to prove to a server who it is.
//!
//! Everything else keeps working while the service is down.

mod account;
#[cfg(feature = "dedicated-server")]
pub(crate) mod announce;
pub(crate) mod api;
#[cfg(feature = "service-host")]
pub(crate) mod host;
pub(crate) mod http;
#[cfg(feature = "client")]
pub(crate) mod menus;
mod profile;
#[cfg(feature = "dedicated-server")]
pub(crate) mod ranked;

use std::collections::BTreeMap;

use bevy::prelude::*;

use serde::{Deserialize, Serialize};

pub use account::{Account, AccountCommands, RankedSearch};
pub(crate) use profile::PublicKey;
pub use profile::{Profile, Rank, Unlock, Unlocks};

use crate::GameInfo;
use crate::multiplayer::{JoinTo, Listing, Listings, Refusal, RunBy};
use api::{AskPass, Listed, Pass};
use http::{Answer, Ask};

/// Where the service is.
#[derive(Resource, Clone, Debug)]
pub(crate) struct Service {
    /// Without a slash at the end.
    pub url: String,
}

impl Service {
    pub fn new(url: &str) -> Self {
        Self { url: url.trim_end_matches('/').into() }
    }

    pub fn ask<'a>(&self, path: &str, key: &'a str) -> Ask<'a> {
        Ask { url: format!("{}/{path}", self.url), key }
    }
}

/// The ranked match that this server has to play. It exists on the server,
/// from before the first player arrives until after the last one has left.
///
/// The rules of a ranked game react to [`RankedStarts`], play as usual, and
/// say who won with [`RankedCommands::end_ranked`]. The library takes care of
/// the rest: only these players get in, someone who loses their connection
/// can come back for two minutes, and if only one team is left it wins.
#[derive(Resource, Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct RankedMatch {
    /// The service's number for it.
    pub id: u64,
    /// Who plays.
    pub players: Vec<RankedPlayer>,
}

/// Someone in a ranked match, whether or not they are there yet.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct RankedPlayer {
    /// The same as [`Player::account`](crate::multiplayer::Player::account).
    pub account: u64,
    /// Their Steam ID, if they have one.
    pub steam_id: Option<u64>,
    /// Their name.
    pub name: String,
    /// Which team they are in, from 0. In a free-for-all, everyone has their own.
    pub team: usize,
}

impl crate::gameplay::TeamMember for RankedPlayer {
    type Team = usize;

    fn team(&self) -> usize {
        self.team
    }
}

impl RankedMatch {
    /// How many teams there are.
    pub fn teams(&self) -> usize {
        self.players.iter().map(|p| p.team + 1).max().unwrap_or_default()
    }

    /// The team of a player, by their account.
    pub fn team_of(&self, account: u64) -> Option<usize> {
        self.players.iter().find(|p| p.account == account).map(|p| p.team)
    }
}

/// Triggered on the server when everyone in a ranked match has arrived, or
/// had long enough to. The rules start over here.
#[derive(Event, Clone, Copy, Debug)]
pub struct RankedStarts;

/// How a ranked match ended.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct RankedResult {
    /// The place of each team, from 1. Teams with the same place drew. Leave
    /// it empty for a match that shouldn't count.
    pub places: Vec<u32>,
    pub(crate) stats: BTreeMap<u64, BTreeMap<String, u64>>,
}

impl RankedResult {
    /// The place of each team, in the order of their numbers.
    pub fn new(places: impl IntoIterator<Item = u32>) -> Self {
        Self { places: places.into_iter().collect(), ..default() }
    }

    /// Add to one of a player's numbers, which [`Unlock`]s depend on.
    pub fn count(mut self, account: u64, stat: &str, n: u64) -> Self {
        *self.stats.entry(account).or_default().entry(stat.into()).or_default() += n;
        self
    }
}

/// What the rules of a ranked game do.
pub trait RankedCommands {
    /// The ranked match is over. Does nothing if there is none, so the same
    /// rules can run everywhere.
    fn end_ranked(&mut self, result: RankedResult);
}

impl RankedCommands for Commands<'_, '_> {
    fn end_ranked(&mut self, result: RankedResult) {
        self.queue(|world: &mut World| {
            #[cfg(feature = "dedicated-server")]
            if world.contains_resource::<RankedMatch>() {
                ranked::end(world, result);
            }
            #[cfg(not(feature = "dedicated-server"))]
            let _ = (world, result);
        });
    }
}

/// What the service still has to answer.
#[derive(Resource, Default)]
struct Waiting {
    list: Option<Answer<Vec<Listed>>>,
    pass: Option<Answer<Pass>>,
}

pub(crate) fn plugin(app: &mut App) {
    account::plugin(app);
    app.init_resource::<Waiting>().add_systems(Update, (read_list, read_pass));
}

/// Look for servers.
pub(crate) fn find(world: &mut World) {
    let Some(service) = world.get_resource::<Service>() else { return };
    let list = service.ask("servers", "").get();
    world.resource_mut::<Waiting>().list = Some(list);
    world.resource_mut::<Listings>().waiting += 1;
}

fn read_list(mut waiting: ResMut<Waiting>, mut listings: ResMut<Listings>, game: Res<GameInfo>) {
    let Some(answer) = waiting.bypass_change_detection().list.as_ref().and_then(Answer::take) else { return };
    waiting.list = None;
    let servers = answer.unwrap_or_else(|why| {
        warn!("Couldn't get the list of servers: {why:?}");
        Vec::new()
    });
    debug!("{} servers of {}", servers.len(), game.title);
    let servers = servers.into_iter().map(|server| Listing {
        name: server.name,
        players: server.players,
        max_players: server.max_players,
        password: server.password,
        version: server.version,
        ping: None,
        run_by: RunBy::Official,
        to: JoinTo::Listed(server.id),
    });
    listings.found(servers);
}

/// Get a pass for a server in the list.
pub(crate) fn ask_pass(world: &mut World, server: u64) -> Result<(), Refusal> {
    let Some(service) = world.get_resource::<Service>() else {
        return Err(Refusal::Other("This game has no service to join through.".into()));
    };
    let pass = service.ask("pass", "").post(&AskPass { server });
    world.resource_mut::<Waiting>().pass = Some(pass);
    Ok(())
}

/// Stop waiting for one.
pub(crate) fn forget_pass(world: &mut World) {
    if let Some(mut waiting) = world.get_resource_mut::<Waiting>() {
        waiting.pass = None;
    }
}

fn read_pass(mut waiting: ResMut<Waiting>, mut commands: Commands) {
    let Some(answer) = waiting.bypass_change_detection().pass.as_ref().and_then(Answer::take) else { return };
    waiting.pass = None;
    if let Err(http::Failed::Unreachable(why)) = &answer {
        warn!("Couldn't get a pass: {why}");
    }
    let answer = answer.map_err(|why| Refusal::Other(why.to_string()));
    commands.queue(move |world: &mut World| crate::multiplayer::join_with_pass(world, answer));
}
