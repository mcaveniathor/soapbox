//! Steam: starts it at the right moment, keeps the overlay working, and
//! shows the buttons of whichever controller Steam sees.
//!
//! Turn it on with [`Game::steam`](crate::Game::steam). If Steam isn't
//! running, the game still starts; [`Steam::client`] is then `None`.
//!
//! The Steam API library has to be next to the program. The `soapbox-build`
//! crate puts it there from the game's `build.rs`.

#[cfg(feature = "client")]
mod button_art;
#[cfg(feature = "client")]
mod overlay;
#[cfg(feature = "multiplayer")]
pub(crate) mod tags;

use bevy::prelude::*;

/// Steam's own API, for everything this library has no wrapper for.
pub use steamworks;

/// The connection to the Steam program on the player's machine.
///
/// Present whenever the game asked for Steam, even if it isn't running.
#[derive(Resource, Clone)]
pub struct Steam {
    client: Option<steamworks::Client>,
    app_id: u32,
    name: String,
    id: u64,
}

impl Steam {
    /// The Steam API, if Steam is running.
    pub fn client(&self) -> Option<&steamworks::Client> {
        self.client.as_ref()
    }

    /// The game's App ID.
    pub fn app_id(&self) -> u32 {
        self.app_id
    }

    /// The player's Steam name, or an empty string without Steam.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The player's 64-bit Steam ID, or 0 without Steam.
    pub fn id(&self) -> u64 {
        self.id
    }
}

/// Steam as it was started, before there is a log to write to.
#[cfg(feature = "client")]
pub(crate) struct Started {
    steam: Steam,
    error: Option<String>,
    forced_x11: bool,
}

/// Connect to Steam. The overlay only draws into a renderer that starts after
/// this, and a window that isn't Wayland's, so it has to come before Bevy's
/// plugins.
#[cfg(feature = "client")]
pub(crate) fn start(app_id: u32) -> Started {
    let forced_x11 = overlay::prefer_x11();
    let (client, error) = match steamworks::Client::init_app(app_id) {
        Ok(client) => (Some(client), None),
        // Its `Display` leaves out Steam's own explanation.
        Err(e) => (None, Some(format!("{e:?}"))),
    };
    let name = client.as_ref().map(|c| c.friends().name()).unwrap_or_default();
    let id = client.as_ref().map_or(0, |c| c.user().steam_id().raw());
    Started { steam: Steam { client, app_id, name, id }, error, forced_x11 }
}

#[cfg(feature = "client")]
impl Plugin for Started {
    fn build(&self, app: &mut App) {
        if self.forced_x11 {
            info!("Started by Steam on Wayland: using X11 so the overlay works");
        }
        match &self.error {
            None => info!("Steam is ready"),
            Some(e) => warn!("Playing without Steam: {e}"),
        }
        app.insert_resource(self.steam.clone());
        if let Some(_client) = &self.steam.client {
            #[cfg(feature = "multiplayer")]
            app.insert_resource(lightyear::prelude::SteamworksSockets::Client(_client.clone()));
            app.add_systems(First, run_callbacks).add_plugins(button_art::ButtonArtPlugin);
        }
    }
}

/// Steam delivers everything it has to say from here, once a frame.
#[cfg(feature = "client")]
fn run_callbacks(steam: Res<Steam>) {
    if let Some(client) = steam.client() {
        client.run_callbacks();
    }
}

#[cfg(feature = "client")]
pub(crate) use overlay::fullscreen_size;

/// Show Steam's on-screen keyboard. What the player types arrives like any
/// other typing. Only Big Picture and the Steam Deck have one.
#[cfg(feature = "client")]
pub(crate) fn show_keyboard(world: &World) {
    if let Some(client) = world.get_resource::<Steam>().and_then(Steam::client) {
        let kind = steamworks::FloatingGamepadTextInputMode::SingleLine;
        client.utils().show_floating_gamepad_text_input(kind, 0, 0, 0, 0, || {});
    }
}
