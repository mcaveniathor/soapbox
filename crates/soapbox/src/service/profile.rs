//! What is known about a player.

use std::collections::BTreeMap;

use bevy::prelude::*;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

use super::api::{SignedProfile, from_hex};

/// A player's rank and numbers, on the word of the service.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Reflect)]
pub struct Profile {
    /// The service's number for them.
    pub account: u64,
    /// Their Steam ID, if they signed in with Steam.
    pub steam_id: Option<u64>,
    /// Their name when they last signed in.
    pub name: String,
    /// How they do in ranked matches.
    pub rank: Rank,
    /// What the game's ranked servers counted, such as `wins`.
    pub stats: BTreeMap<String, u64>,
    /// When the service wrote this, in seconds since 1970.
    pub written: i64,
}

/// How someone does in ranked matches.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Reflect)]
pub struct Rank {
    /// Such as "Gold". Nothing until they have played enough.
    pub tier: Option<String>,
    /// How many matches are left until there is a tier.
    pub matches_until_tier: u32,
    /// How many they played.
    pub matches: u32,
    /// How many they won.
    pub wins: u32,
}

/// Something that players get for what they did in ranked matches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unlock {
    /// What to call it on the list of unlocks.
    pub title: &'static str,
    /// Which of the [`Profile::stats`] it takes. `matches` and `wins` are
    /// always there; your rules count others with
    /// [`RankedResult::count`](super::RankedResult::count).
    pub stat: &'static str,
    /// How many of those.
    pub goal: u64,
}

impl Profile {
    /// How many of these they have.
    pub fn stat(&self, name: &str) -> u64 {
        self.stats.get(name).copied().unwrap_or_default()
    }

    /// Whether they got it.
    pub fn has(&self, unlock: &Unlock) -> bool {
        self.stat(unlock.stat) >= unlock.goal
    }
}

/// Everything there is to unlock, from [`Game::unlocks`](crate::Game::unlocks).
#[derive(Resource, Clone, Default, Debug)]
pub struct Unlocks(pub Vec<Unlock>);

/// The key that profiles are checked with. It isn't a secret.
#[derive(Resource, Clone, Debug)]
pub(crate) struct PublicKey(pub VerifyingKey);

impl PublicKey {
    pub fn read(text: &str) -> Option<Self> {
        VerifyingKey::from_bytes(&from_hex(text)?.try_into().ok()?).ok().map(Self)
    }

    /// The profile, if the service really wrote it.
    pub fn check(&self, signed: &SignedProfile) -> Option<Profile> {
        let signature = Signature::from_slice(&from_hex(&signed.signature)?).ok()?;
        self.0.verify_strict(signed.text.as_bytes(), &signature).ok()?;
        serde_json::from_str(&signed.text).ok()
    }
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};

    use super::*;
    use crate::service::api::to_hex;

    #[test]
    fn only_the_service_can_write_a_profile() {
        let service = SigningKey::from_bytes(&[7; 32]);
        let key = PublicKey::read(&to_hex(service.verifying_key().as_bytes())).unwrap();
        let rank = Rank { tier: Some("Silver".into()), matches_until_tier: 0, matches: 9, wins: 4 };
        let stats = [("wins".to_string(), 4)].into();
        let ada = Profile { account: 3, steam_id: None, name: "Ada".into(), rank, stats, written: 1 };
        let text = serde_json::to_string(&ada).unwrap();
        let signature = to_hex(&service.sign(text.as_bytes()).to_bytes());
        assert_eq!(key.check(&SignedProfile { text: text.clone(), signature: signature.clone() }), Some(ada.clone()));
        let better = text.replace("Silver", "Gold");
        assert_eq!(key.check(&SignedProfile { text: better, signature }), None);
        assert!(ada.has(&Unlock { title: "Hat", stat: "wins", goal: 4 }));
        assert!(!ada.has(&Unlock { title: "Cape", stat: "wins", goal: 5 }));
        assert!(!ada.has(&Unlock { title: "Boots", stat: "kills", goal: 1 }));
    }
}
