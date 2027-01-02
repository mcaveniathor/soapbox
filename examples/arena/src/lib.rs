//! A small top-down shooter. The rules know nothing about windows or who is
//! in charge, so the same ones run alone, hosted, and on a server.

pub mod bot;
#[cfg(feature = "client")]
pub mod controls;
#[cfg(feature = "client")]
pub mod look;
pub mod rules;

use soapbox::prelude::Unlock;

/// What players get in ranked matches. The game would show each on their fighter.
pub const UNLOCKS: [Unlock; 3] = [
    Unlock { title: "Fighter with a hat", stat: "matches", goal: 1 },
    Unlock { title: "Golden gun", stat: "takedowns", goal: 50 },
    Unlock { title: "Crown", stat: "wins", goal: 10 },
];

/// The settings folder, and what tells this game's matches from others'.
pub const ID: &str = "soapbox_arena";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Clients and servers need the same inputs and replicated weapon state.
pub fn game() -> soapbox::Game {
    soapbox::Game::new(ID, "Arena", VERSION)
        .online_version(concat!(env!("CARGO_PKG_VERSION"), "-objectives"))
        .max_players(16)
}
