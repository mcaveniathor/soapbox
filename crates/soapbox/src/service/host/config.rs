//! The service's settings.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::service::api::to_hex;

/// What the person running the service can set.
#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub(super) struct ServiceConfig {
    /// Where it listens.
    pub listen: SocketAddr,
    /// A folder with the browser build, to serve along with the rest.
    pub web_folder: PathBuf,
    /// Where to keep a copy of the log. Empty for nowhere.
    pub log_file: PathBuf,
    /// The file with everyone's ranks.
    pub database: PathBuf,
    /// The folder for copies of it. Empty for none.
    pub backup_folder: PathBuf,
    /// Hours between two copies.
    pub backup_hours: f64,
    /// How many copies to keep.
    pub backups: usize,
    /// The game's Steam App ID, to check who players are.
    pub steam_app: u32,
    /// A key for Steam's Web API that belongs to the game's publisher.
    pub steam_key: String,
    /// Don't let in those whom Steam's or the game's own anti-cheat banned.
    pub keep_out_banned: bool,
    /// Let anyone be anyone. Only for trying things out.
    pub test_accounts: bool,
    /// How many people play a ranked match.
    pub ranked_players: usize,
    /// How many teams they form. As many as there are players for a free-for-all.
    pub ranked_teams: usize,
    /// How many ranked matches someone plays before they see a tier.
    pub placement_matches: u32,
    /// The tiers.
    pub tiers: Vec<Tier>,
    /// Each of your servers' names and keys.
    pub server_keys: BTreeMap<String, String>,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([127, 0, 0, 1], 8080)),
            web_folder: PathBuf::new(),
            log_file: PathBuf::new(),
            database: "service.db".into(),
            backup_folder: "backups".into(),
            backup_hours: 6.0,
            backups: 28,
            steam_app: 0,
            steam_key: String::new(),
            keep_out_banned: true,
            test_accounts: false,
            ranked_players: 4,
            ranked_teams: 4,
            placement_matches: 5,
            tiers: [("Bronze", -100.0), ("Silver", 10.0), ("Gold", 16.0), ("Platinum", 22.0), ("Diamond", 28.0)]
                .map(|(name, from)| Tier { name: name.into(), from })
                .into(),
            server_keys: BTreeMap::new(),
        }
    }
}

/// A tier, which players see instead of their exact skill.
#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Tier {
    pub name: String,
    /// The lowest skill in it. New players start near 8, the best end up near 40.
    pub from: f64,
}

/// Anything shorter could be guessed.
const SHORTEST_KEY: usize = 24;

impl ServiceConfig {
    fn template(key: &str, steam_app: u32) -> String {
        format!(
            "# Settings for the game's service. It reads them when it starts.

# Where it listens. It speaks plain HTTP: put a web server such as Caddy in
# front of it, which adds HTTPS.
listen = \"127.0.0.1:8080\"

# A folder with the game's browser build, to serve at the same address.
web_folder = \"\"

# Where to keep a copy of the log, such as \"service.log\".
log_file = \"\"

# The file with everyone's ranks and unlocks, and where copies of it go. Copy
# those to another machine as well: losing them all loses every rank. To go
# back to one, stop the service, put it in the database's place and delete the
# files next to it that end in -wal and -shm.
database = \"service.db\"
backup_folder = \"backups\"
backup_hours = 6
backups = 28

# For signing in with Steam: the game's App ID, and a Web API key from a group
# in Steamworks that has the game. Never put that key into the game.
steam_app = {steam_app}
steam_key = \"\"
keep_out_banned = true

# Let anyone sign in with any name, for trying things out without Steam.
test_accounts = false

# How many people play a ranked match, and in how many teams. For everyone
# against everyone, make both the same.
ranked_players = 4
ranked_teams = 4

# How many ranked matches someone plays before they see a tier.
placement_matches = 5

# The tiers, from the lowest skill in each. New players start near 8, and the
# best end up near 40.
tiers = [
    {{ name = \"Bronze\", from = -100 }},
    {{ name = \"Silver\", from = 10 }},
    {{ name = \"Gold\", from = 16 }},
    {{ name = \"Platinum\", from = 22 }},
    {{ name = \"Diamond\", from = 28 }},
]

# A name and a key for each of your servers. The same key goes into the
# server's own file, as service_key. Keep them secret: with one, a server
# counts as yours. Any long random text will do.
[server_keys]
server-1 = \"{key}\"
"
        )
    }

    /// Read the file, or write one to start from.
    pub fn load(path: &Path, steam_app: u32) -> Result<Self, String> {
        let show = path.display();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let text = Self::template(&to_hex(&crate::multiplayer::random_key()), steam_app);
                std::fs::write(path, &text).map_err(|e| format!("Can't write {show}: {e}"))?;
                println!("Wrote {show}, with a key for your first server.");
                text
            }
            Err(e) => return Err(format!("Can't read {show}: {e}")),
        };
        let config: Self = toml::from_str(&text).map_err(|e| format!("Can't understand {show}:\n{e}"))?;
        if config.ranked_teams < 2 || !config.ranked_players.is_multiple_of(config.ranked_teams) {
            return Err(format!(
                "ranked_players in {show} has to be a multiple of ranked_teams, which has to be 2 or more."
            ));
        }
        if !config.backup_hours.is_finite() || config.backup_hours < 0.01 {
            return Err(format!("backup_hours in {show} is too small."));
        }
        match config.server_keys.iter().find(|(_, key)| key.len() < SHORTEST_KEY) {
            Some((name, _)) => Err(format!("The key of {name} in {show} needs at least {SHORTEST_KEY} characters.")),
            None => Ok(config),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_file_can_be_read() {
        let config: ServiceConfig = toml::from_str(&ServiceConfig::template("abc", 480)).unwrap();
        let expected = ServiceConfig {
            steam_app: 480,
            server_keys: [("server-1".to_string(), "abc".to_string())].into(),
            ..Default::default()
        };
        assert_eq!(config, expected);
    }
}
