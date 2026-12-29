use bevy::prelude::*;

/// Where the player is. The library moves between these; a game adds its own
/// steps inside [`Playing`](Screen::Playing) with Bevy's
/// [`SubStates`](bevy::prelude::SubStates).
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Reflect)]
pub enum Screen {
    /// The main menu.
    #[default]
    Menu,
    /// Waiting for other players.
    Lobby,
    /// In the game itself, paused or not.
    Playing,
}
