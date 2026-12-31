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

/// Spawn things that go away when the game leaves [`Screen::Playing`].
pub trait PlayCommands {
    /// Spawn a bundle with `DespawnOnExit(Screen::Playing)`.
    fn spawn_playing(&mut self, bundle: impl Bundle) -> EntityCommands<'_>;

    /// Give a player something to move for this match. Call this on the
    /// copy in charge, usually in a [`PlayerEnters`](crate::multiplayer::PlayerEnters) observer.
    /// It goes away when the player leaves or the match ends.
    #[cfg(feature = "multiplayer")]
    fn spawn_for_player(&mut self, player: &crate::multiplayer::Player, bundle: impl Bundle) -> EntityCommands<'_>;
}

impl PlayCommands for Commands<'_, '_> {
    fn spawn_playing(&mut self, bundle: impl Bundle) -> EntityCommands<'_> {
        self.spawn((bundle, DespawnOnExit(Screen::Playing)))
    }

    #[cfg(feature = "multiplayer")]
    fn spawn_for_player(&mut self, player: &crate::multiplayer::Player, bundle: impl Bundle) -> EntityCommands<'_> {
        self.spawn_playing((bundle, player.owns()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;

    #[test]
    fn leaving_play_removes_only_the_entities_spawned_for_it() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin)).insert_state(Screen::Playing);
        app.update();
        let mut commands = app.world_mut().commands();
        let camera = commands.spawn_empty().id();
        let level = commands.spawn_playing(Name::new("Level")).id();
        app.update();
        assert!(app.world().get::<Name>(level).is_some());
        app.world_mut().commands().set_state(Screen::Menu);
        app.world_mut().flush();
        app.update();
        assert!(app.world().get_entity(level).is_err());
        assert!(app.world().get_entity(camera).is_ok());
    }
}
