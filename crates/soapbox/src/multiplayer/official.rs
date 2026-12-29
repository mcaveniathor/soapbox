//! Your own servers, from a short file you host. A community server can copy
//! a name, but it can't get into this list.

use std::collections::HashSet;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;

use super::listing::{Listing, Listings, RunBy};
use super::session::JoinTo;
use crate::GameInfo;

/// The list, and where it comes from.
#[derive(Resource)]
pub(super) struct Official {
    pub url: String,
    answer: Arc<Mutex<Option<Result<String, String>>>>,
    servers: Vec<Server>,
    steam_ids: HashSet<u64>,
}

#[derive(Clone, PartialEq, Debug)]
enum Server {
    Steam(u64),
    Address(SocketAddr, String),
}

impl Official {
    pub fn new(url: String) -> Self {
        Self { url, answer: default(), servers: Vec::new(), steam_ids: HashSet::new() }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, (receive, mark).chain().run_if(resource_exists::<Official>));
}

/// Ask for the list again.
pub(super) fn find(world: &mut World) {
    let Some(official) = world.get_resource::<Official>() else { return };
    let answer = official.answer.clone();
    ehttp::fetch(ehttp::Request::get(&official.url), move |got| {
        let text = match got {
            Ok(got) if got.ok => got.text().map(String::from).ok_or("it isn't text".into()),
            Ok(got) => Err(format!("{} {}", got.status, got.status_text)),
            Err(e) => Err(e),
        };
        *answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
    });
    world.resource_mut::<Listings>().waiting += 1;
}

/// Each line is `steam 90071992547409920`, or `address play.example.com:7777 Name`
/// for a server that doesn't use Steam. Anything after a `#` is ignored.
fn read(text: &str) -> Vec<Server> {
    let line = |line: &str| {
        let line = line.split('#').next()?.trim();
        let (kind, rest) = line.split_once(' ')?;
        match kind {
            "steam" => rest.trim().parse().ok().map(Server::Steam),
            "address" => {
                let (address, name) = rest.trim().split_once(' ').unwrap_or((rest.trim(), "Official server"));
                let address = address.to_socket_addrs().ok()?.find(SocketAddr::is_ipv4)?;
                Some(Server::Address(address, name.trim().into()))
            }
            _ => None,
        }
    };
    text.lines().filter_map(line).collect()
}

fn receive(mut official: ResMut<Official>, mut listings: ResMut<Listings>, game: Res<GameInfo>) {
    let Some(answer) = official.bypass_change_detection().answer.lock().ok().and_then(|mut a| a.take()) else { return };
    match answer {
        Ok(text) => official.servers = read(&text),
        // The last list is better than none.
        Err(why) => warn!("Couldn't get the list of official servers from {}: {why}", official.url),
    }
    official.steam_ids =
        official.servers.iter().filter_map(|s| if let Server::Steam(id) = s { Some(*id) } else { None }).collect();
    let by_address = official.servers.iter().filter_map(|server| match server {
        Server::Address(address, name) => Some(Listing {
            name: name.clone(),
            players: 0,
            max_players: 0,
            password: false,
            version: game.online_version.clone(),
            ping: None,
            run_by: RunBy::Official,
            to: JoinTo::Address(*address),
        }),
        _ => None,
    });
    let by_address: Vec<Listing> = by_address.collect();
    listings.found(by_address);
}

/// Steam's list doesn't know which servers are ours.
fn mark(official: Res<Official>, mut listings: ResMut<Listings>) {
    if !official.is_changed() && !listings.is_changed() {
        return;
    }
    #[cfg(feature = "steam")]
    {
        let ours = |to: &JoinTo| matches!(to, JoinTo::Steam(id) if official.steam_ids.contains(id));
        if listings.all.iter().any(|l| l.run_by == RunBy::Community && ours(&l.to)) {
            for listing in listings.all.iter_mut().filter(|l| ours(&l.to)) {
                listing.run_by = RunBy::Official;
            }
        }
    }
    let _ = (&mut listings, &official);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_can_have_both_kinds() {
        let text = "# ours\nsteam 90071992547409920 # Frankfurt\naddress 203.0.113.7:7777 Main street\nsteam x\nwhat\n";
        let main = Server::Address("203.0.113.7:7777".parse().unwrap(), "Main street".into());
        assert_eq!(read(text), [Server::Steam(90_071_992_547_409_920), main]);
    }
}
