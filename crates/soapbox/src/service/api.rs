//! What the game, its servers and the service say to each other. All of it is
//! JSON over HTTP.

#[cfg(feature = "dedicated-server")]
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A secret of 32 bytes. Whoever has a server's can write passes for it.
pub(crate) type Key = [u8; 32];

#[cfg(feature = "dedicated-server")]
/// From a server to the service, every few seconds while it runs.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct Announcement {
    /// Different each time the server starts.
    pub id: u64,
    pub name: String,
    pub version: String,
    pub players: usize,
    pub max_players: usize,
    pub password: bool,
    pub reach: Reach,
    /// It plays ranked matches and nothing else.
    pub ranked: bool,
}

/// What the service wants a server to do.
#[cfg(feature = "dedicated-server")]
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub(crate) struct Orders {
    /// The match to play, until the service has its result.
    pub ranked: Option<super::RankedMatch>,
}

/// From a server to the service: how a ranked match ended.
#[cfg(feature = "dedicated-server")]
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Report {
    pub id: u64,
    /// The place of each team, from 1. Empty if the match didn't count.
    pub places: Vec<u32>,
    pub players: Vec<PlayerReport>,
}

#[cfg(feature = "dedicated-server")]
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct PlayerReport {
    pub account: u64,
    /// They never came, or left and didn't come back in time.
    pub left: bool,
    /// What to add to their numbers.
    pub stats: BTreeMap<String, u64>,
}

#[cfg(feature = "dedicated-server")]
/// How players get to a server.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) enum Reach {
    /// By address, with a pass. An empty host is where the announcement came from.
    Address { host: String, port: u16, key: Key },
    /// The same, for browsers.
    Web { host: String, port: u16, key: Key, certificate: Certificate },
    /// Through Steam, which has its own passes.
    Steam(u64),
}

/// How players know that they reached the right server.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Certificate {
    /// Its SHA-256 hash, in hexadecimal.
    pub hash: String,
    /// The server made it itself, so browsers have to be told to accept it.
    pub self_signed: bool,
}

/// A server in the list.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Listed {
    pub id: u64,
    pub name: String,
    pub version: String,
    pub players: usize,
    pub max_players: usize,
    pub password: bool,
}

/// What the game writes into its Steam tickets, so that nobody can use one
/// that was meant for something else.
#[cfg(any(feature = "steam", feature = "service-host"))]
pub(crate) const STEAM_IDENTITY: &str = "soapbox";

/// Proof of who a player is.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) enum SignIn {
    /// A ticket from Steam, in hexadecimal.
    Steam(String),
    /// Nothing but a name. Only a service that is set up for testing takes it.
    Test(String),
}

/// The service knows who this is now.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct SignedIn {
    /// What to say with every request from here on.
    pub key: String,
    pub profile: SignedProfile,
}

/// A [`Profile`](super::Profile) that others can check without asking the service.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct SignedProfile {
    /// The profile as JSON. The signature is for these exact characters.
    pub text: String,
    /// In hexadecimal.
    pub signature: String,
}

/// From a player who is looking for a ranked match, every other second.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct AskRanked {
    pub version: String,
}

/// How the search is going.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) enum Search {
    /// Not enough people of about the same rank yet.
    Waiting,
    /// There are enough, but every server is busy.
    NoServer,
    /// Go there. Also said to someone who left a match that is still going.
    Found(Pass),
}

/// From a player who wants to join a server.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct AskPass {
    pub server: u64,
}

/// What gets a player into a server.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) enum Pass {
    /// Lightyear's own kind, in hexadecimal. Good for one player and a short time.
    Token { token: String, web: Option<WebAddress> },
    /// Steam knows who the player is.
    Steam(u64),
}

/// Where a browser finds a server.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct WebAddress {
    pub url: String,
    pub certificate: Certificate,
}

/// Who a pass was made for. Only the service can write one, so the server
/// believes it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Holder {
    /// 0 for guests.
    pub account: u64,
    /// 0 without one.
    pub steam_id: u64,
    pub name: String,
}

/// How much room a pass has for this.
const HOLDER_BYTES: usize = 256;

impl Holder {
    #[cfg_attr(not(feature = "service-host"), allow(dead_code))]
    pub fn write(&self) -> [u8; HOLDER_BYTES] {
        let mut bytes = [0; HOLDER_BYTES];
        bytes[..8].copy_from_slice(&self.account.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.steam_id.to_le_bytes());
        // The rest stays zero, which no name contains.
        let name = &self.name.as_bytes()[..self.name.len().min(HOLDER_BYTES - 16)];
        bytes[16..16 + name.len()].copy_from_slice(name);
        bytes
    }

    pub fn read(bytes: &[u8; HOLDER_BYTES]) -> Self {
        let number = |at: usize| bytes[at..at + 8].iter().rev().fold(0, |n, b| n << 8 | u64::from(*b));
        let name = bytes[16..].split(|b| *b == 0).next().unwrap_or_default();
        Self { account: number(0), steam_id: number(8), name: String::from_utf8_lossy(name).into() }
    }
}

/// Bytes as text.
#[cfg(any(test, feature = "steam", feature = "service-host", all(feature = "web", feature = "dedicated-server")))]
pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u8>> = text.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect();
    digits.filter(|d| d.len().is_multiple_of(2)).map(|d| d.chunks(2).map(|pair| pair[0] << 4 | pair[1]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_says_who_holds_it() {
        let ada = Holder { account: 7, steam_id: 90_071_992_547_409_920, name: "Ada é".into() };
        assert_eq!(Holder::read(&ada.write()), ada);
        assert_eq!(Holder::read(&[0; 256]), Holder::default());
    }

    #[test]
    fn hex_goes_both_ways() {
        assert_eq!(from_hex(&to_hex(&[0, 171, 255])), Some(vec![0, 171, 255]));
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex("zz"), None);
    }
}
