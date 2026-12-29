//! The "Ranked" page.

use std::sync::{Arc, LazyLock};

use bevy::prelude::*;

use super::{Account, AccountCommands, RankedSearch, Service, Unlocks};
use crate::client::{Line, LivePage, Menu};

type Shared = LazyLock<Arc<LivePage>>;

/// The button that leads here, for those who can have an account.
pub(crate) fn line(world: &World) -> Option<Line> {
    let possible = world.contains_resource::<Service>() && world.resource::<Account>().possible();
    possible.then(|| Line::page("Ranked", RANKED.clone()))
}

/// Open the page, such as after a match.
pub(crate) fn show(world: &mut World) {
    Menu::show(world, RANKED.clone());
}

fn plural(n: u32, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

static RANKED: Shared = LazyLock::new(|| {
    let page = LivePage::new("Ranked", |world| {
        let account = world.resource::<Account>();
        let Some(profile) = account.profile() else {
            return vec![Line::text(account.problem().unwrap_or("Signing in..."))];
        };
        let rank = &profile.rank;
        let mut lines = Vec::new();
        lines.push(Line::text(match &rank.tier {
            Some(tier) => tier.clone(),
            None => format!("{} until you have a rank", plural(rank.matches_until_tier, "more match", "more matches")),
        }));
        if rank.matches > 0 {
            lines.push(Line::text(format!("{} played, {} won", plural(rank.matches, "match", "matches"), rank.wins)));
        }
        if let Some(problem) = account.problem() {
            lines.push(Line::text(problem));
        }
        if !world.resource::<Unlocks>().0.is_empty() {
            lines.push(Line::page("Unlocks", UNLOCKS.clone()));
        }
        lines.push(Line::page("Delete my online data", DELETE.clone()));
        lines.push(Line::button("Find a ranked match", |commands| commands.find_ranked()).at_bottom());
        lines
    });
    Arc::new(page.select_last())
});

static UNLOCKS: Shared = LazyLock::new(|| {
    Arc::new(LivePage::new("Unlocks", |world| {
        let profile = world.resource::<Account>().profile();
        let have = |stat: &str| profile.map(|p| p.stat(stat)).unwrap_or_default();
        let line = |unlock: &super::Unlock| {
            let have = have(unlock.stat);
            let note =
                if have >= unlock.goal { "Unlocked".into() } else { format!("{have}/{} {}", unlock.goal, unlock.stat) };
            Line::button(unlock.title, |_| {}).note(note)
        };
        world.resource::<Unlocks>().0.iter().map(line).collect()
    }))
});

static DELETE: Shared = LazyLock::new(|| {
    Arc::new(LivePage::new("Delete my online data", |_| {
        vec![
            Line::text("This deletes your rank, unlocks and match history for good."),
            Line::button("Delete", |commands| {
                commands.delete_account();
                commands.queue(|world: &mut World| Menu::back(world));
            })
            .at_bottom(),
        ]
    }))
});

/// What to say while looking for a match.
pub(crate) fn searching(world: &World) -> Option<String> {
    let search = world.get_resource::<RankedSearch>()?;
    let waited = search.waited(world.resource::<Time<Real>>().elapsed()).as_secs();
    let what =
        if search.needs_server() { "Waiting for a free server..." } else { "Looking for players of your rank..." };
    Some(format!("{what} {}:{:02}", waited / 60, waited % 60))
}
