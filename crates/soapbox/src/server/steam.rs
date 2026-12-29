//! Steam without a player: the server logs in by itself, players reach it
//! through Steam's network, and it is in the server list.

use std::net::Ipv4Addr;

use bevy::prelude::*;
use lightyear::prelude::SteamworksSockets;
use steamworks::ServerMode;

use super::ServerConfig;
use crate::GameInfo;
use crate::multiplayer::Player;
use crate::steam::tags;

/// Steam as it was started, before there is a log to write to.
pub(super) struct Started {
    steam: std::sync::Mutex<Option<steamworks::Server>>,
    config: ServerConfig,
    app_id: u32,
}

pub(super) fn start(app_id: u32, game: &GameInfo, config: &ServerConfig) -> Result<Started, String> {
    // Steam finds out which game this is from here, or from a file next to
    // the program that would be easy to forget.
    // SAFETY: `serve` calls this before anything starts another thread.
    unsafe {
        std::env::set_var("SteamAppId", app_id.to_string());
        std::env::set_var("SteamGameId", app_id.to_string());
    }
    let (server, client) = steamworks::Server::init(
        Ipv4Addr::UNSPECIFIED,
        config.port,
        config.steam_query_port,
        ServerMode::Authentication,
        &game.online_version,
    )
    .map_err(|e| {
        let missing = if cfg!(target_os = "linux") {
            "\nIt needs Steam's steamclient.so in ~/.steam/sdk64, which SteamCMD has in its folder linux64."
        } else {
            ""
        };
        format!(
            "Can't start Steam: {e:?}{missing}\nSet `steam = false` in the settings to have players join by address instead."
        )
    })?;
    client.networking_utils().init_relay_network_access();
    Ok(Started { steam: std::sync::Mutex::new(Some(server)), config: config.clone(), app_id })
}

impl Plugin for Started {
    fn build(&self, app: &mut App) {
        let Some(server) = self.steam.lock().ok().and_then(|mut s| s.take()) else { return };
        let game = app.world().resource::<GameInfo>();
        server.set_product(&self.app_id.to_string());
        server.set_game_description(&game.title);
        server.set_mod_dir(&game.id);
        server.set_dedicated_server(true);
        server.set_server_name(&self.config.name);
        server.set_max_players(self.config.max_players as i32);
        server.set_password_protected(!self.config.password.is_empty());
        server.set_game_tags(&tags::write(game, 0));
        if self.config.steam_token.is_empty() {
            server.log_on_anonymous();
        } else {
            server.log_on(&self.config.steam_token);
        }
        server.set_advertise_server_active(true);
        app.insert_resource(SteamworksSockets::Server(server))
            .add_systems(First, |steam: Res<SteamworksSockets>| steam.run_callbacks())
            .add_systems(Update, (say_id, count_players));
    }
}

/// The ID is only known once Steam has answered.
fn say_id(
    steam: Res<SteamworksSockets>,
    #[cfg(feature = "service")] announce: Option<ResMut<crate::service::announce::Announce>>,
    mut last: Local<u64>,
) {
    let SteamworksSockets::Server(server) = &*steam else { return };
    let id = server.steam_id().raw();
    // Until then there is one with no account in it.
    if id != *last && id & 0xffff_ffff != 0 {
        *last = id;
        #[cfg(feature = "service")]
        if let Some(mut announce) = announce {
            announce.reach = crate::service::api::Reach::Steam(id);
        }
        info!("Players can join through Steam. The server's Steam ID is {id}");
    }
}

fn count_players(
    steam: Res<SteamworksSockets>,
    players: Query<(), With<Player>>,
    game: Res<GameInfo>,
    mut last: Local<usize>,
) {
    let SteamworksSockets::Server(server) = &*steam else { return };
    let now = players.iter().len();
    if now != *last {
        *last = now;
        server.set_game_tags(&tags::write(&game, now));
    }
}
