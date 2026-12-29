//! The server's own files: its settings, and who may not join.

use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::multiplayer::{Ban, Bans, Who};

/// What the person running a server can set.
#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    /// The name in the server list.
    pub name: String,
    /// The UDP port players join on.
    pub port: u16,
    /// The most players at once.
    pub max_players: usize,
    /// What players have to enter to join. Empty for none.
    pub password: String,
    /// Steam IDs of the players who may remove others from inside the game.
    pub admins: Vec<u64>,
    /// Players the server keeps out.
    pub ban_file: PathBuf,
    /// Where to keep a copy of the log. Empty for nowhere.
    pub log_file: PathBuf,
    /// Use Steam: players join through it, and the server is in its list.
    pub steam: bool,
    /// The UDP port Steam asks for the server's name and players on.
    pub steam_query_port: u16,
    /// A login token, so that the server keeps the same Steam ID.
    pub steam_token: String,
    /// Where the game's service is, if not where the game thinks it is.
    pub service_url: String,
    /// What makes this one of your servers. Empty for a server that the
    /// service doesn't know about.
    pub service_key: String,
    /// The name or address players reach the server at. Empty for the one
    /// the service hears from.
    pub public_host: String,
    /// Play the ranked matches that the service makes, and nothing else.
    pub ranked: bool,
    /// Let browsers join. Needs the service.
    pub web: bool,
    /// A certificate for `public_host` and its private key, as PEM files.
    pub web_certificate: PathBuf,
    /// See `web_certificate`.
    pub web_key: PathBuf,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            port: 7777,
            max_players: 0,
            password: String::new(),
            admins: Vec::new(),
            ban_file: "bans.txt".into(),
            log_file: PathBuf::new(),
            steam: true,
            steam_query_port: 27016,
            steam_token: String::new(),
            service_url: String::new(),
            service_key: String::new(),
            public_host: String::new(),
            ranked: false,
            web: false,
            web_certificate: PathBuf::new(),
            web_key: PathBuf::new(),
        }
    }
}

impl ServerConfig {
    /// The file a server without one starts with.
    fn template(title: &str, max_players: usize, steam: bool) -> String {
        let title = title.replace(['"', '\\'], "");
        let steam = if !steam {
            String::new()
        } else {
            "
# Use Steam: players join through it, whatever your router does, and the
# server is in its list. Turn it off to have players join by address.
steam = true

# The UDP port Steam asks for the server's name and players on. It has to be
# open to the internet for the server to be listed.
steam_query_port = 27016

# With a token from https://steamcommunity.com/dev/managegameservers the server
# keeps its Steam ID, so players can add it to their favourites. Without one it
# gets a new one each time it starts. Don't share it.
steam_token = \"\"
"
            .to_string()
        };
        let service = if cfg!(feature = "service") {
            "
# With a key from the game's service, this is one of its own servers: the
# service lists it, and players can only join through the list.
service_key = \"\"

# The name or address players reach this server at. Leave it empty if it's
# the one this server reaches the internet from.
public_host = \"\"

# Play the ranked matches that the service makes, and nothing else.
ranked = false
"
        } else {
            ""
        };
        let web = if cfg!(feature = "web") {
            "
# Let browsers join, on the same port. Needs the key above. Everyone has to
# come from the web version then, or a desktop version that can join it.
web = false

# A certificate for public_host and its private key, both as PEM files. If
# they're empty, the server makes its own, which not every browser accepts.
web_certificate = \"\"
web_key = \"\"
"
        } else {
            ""
        };
        format!(
            "# Settings for this server. It reads them when it starts.

# The name players see.
name = \"{title} server\"

# The UDP port players join on.
port = 7777

# The most players at once.
max_players = {max_players}

# What players have to enter to join. Leave it empty to let everyone in.
password = \"\"

# Steam IDs of the players who may remove others from inside the game, like
# [76561197960287930, 76561197960287931]. Only works with Steam, which vouches
# for who someone is.
admins = []

# Players the server keeps out, one on each line. The server adds to it.
ban_file = \"bans.txt\"

# Where to keep a copy of the log, such as \"server.log\".
log_file = \"\"
{steam}{service}{web}"
        )
    }

    /// Read the file, or write one to start from.
    pub(super) fn load(path: &Path, title: &str, max_players: usize, steam: bool) -> Result<Self, String> {
        let show = path.display();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let text = Self::template(title, max_players, steam);
                std::fs::write(path, &text).map_err(|e| format!("Can't write {show}: {e}"))?;
                println!("Wrote {show}. Change it to set the server up.");
                text
            }
            Err(e) => return Err(format!("Can't read {show}: {e}")),
        };
        let mut config: Self = toml::from_str(&text).map_err(|e| format!("Can't understand {show}:\n{e}"))?;
        if config.max_players == 0 {
            config.max_players = max_players;
        }
        config.steam &= steam;
        Ok(config)
    }
}

/// Read a ban file: `steam 76561197960287930` or `address 203.0.113.7` on each
/// line, with anything after a `#` for people to read.
pub(super) fn read_bans(text: &str) -> Bans {
    let bans = text.lines().filter_map(|line| {
        let (rule, about) = line.split_once('#').unwrap_or((line, ""));
        if rule.trim().is_empty() {
            return None;
        }
        let who = match rule.trim().split_once(char::is_whitespace) {
            Some(("steam", id)) => id.trim().parse().ok().map(Who::Steam),
            Some(("address", at)) => at.trim().parse::<IpAddr>().ok().map(Who::Address),
            _ => None,
        };
        let ban = who.map(|who| Ban { who, about: about.trim().into() });
        if ban.is_none() {
            bevy::log::warn!("Can't understand this line of the ban file: {line}");
        }
        ban
    });
    Bans(bans.collect())
}

/// The other way around.
pub(super) fn write_bans(bans: &Bans) -> String {
    let line = |ban: &Ban| {
        let who = match ban.who {
            Who::Steam(id) => format!("steam {id}"),
            Who::Address(at) => format!("address {at}"),
        };
        if ban.about.is_empty() { format!("{who}\n") } else { format!("{who} # {}\n", ban.about) }
    };
    bans.0.iter().map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_file_can_be_read() {
        let text = ServerConfig::template("My \"Game\"", 12, true);
        let config: ServerConfig = toml::from_str(&text).unwrap();
        let expected = ServerConfig { name: "My Game server".into(), max_players: 12, ..Default::default() };
        assert_eq!(config, expected);
        assert!(toml::from_str::<ServerConfig>(&ServerConfig::template("X", 1, false)).is_ok());
    }

    #[test]
    fn a_misspelt_setting_is_an_error() {
        let error = toml::from_str::<ServerConfig>("pasword = \"x\"").unwrap_err().to_string();
        assert!(error.contains("pasword"), "{error}");
    }

    #[test]
    fn bans_survive_being_written() {
        let text = "steam 76561197960287930 # Mallory: cheating\naddress 203.0.113.7\n";
        assert_eq!(write_bans(&read_bans(text)), text);
        assert_eq!(read_bans("# nobody\n\nsteam me\n").0.len(), 0);
    }
}
