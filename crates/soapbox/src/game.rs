use std::time::Duration;

#[cfg(feature = "client")]
use bevy::app::PluginGroupBuilder;
use bevy::app::{PanicHandlerPlugin, ScheduleRunnerPlugin};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use crate::Screen;
use crate::rng::Seed;

#[cfg(feature = "client")]
use crate::client::{self, SettingsSetup, Theme};

/// What the game is called, available to every system.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct GameInfo {
    /// Short name used for folders, such as the one settings are saved in.
    pub id: String,
    /// The name players see.
    pub title: String,
    /// The game's own version, shown in the menu.
    pub version: String,
    /// What copies of the game must have in common to play together. The
    /// version, unless [`Game::online_version`] says otherwise.
    pub online_version: String,
    /// Shown next to the version; see [`Game::small_print`].
    pub small_print: String,
}

impl GameInfo {
    pub(crate) fn new(id: &str, title: &str, version: &str) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            version: version.into(),
            online_version: version.into(),
            small_print: String::new(),
        }
    }
}

/// Collects what has to be known before the window opens, then builds the
/// [`App`]. Everything else is added to that `App` as in any Bevy game.
pub struct Game {
    info: GameInfo,
    ticks_per_second: f64,
    #[cfg(feature = "client")]
    settings: SettingsSetup,
    #[cfg(feature = "client")]
    theme: Theme,
    #[cfg(feature = "client")]
    default_plugins: Option<PluginsHook>,
    #[cfg(feature = "steam")]
    steam: Option<u32>,
    #[cfg(feature = "multiplayer")]
    max_players: usize,
    #[cfg(feature = "multiplayer")]
    start_when_full: bool,
    #[cfg(feature = "server-list")]
    official: Option<String>,
    #[cfg(feature = "service")]
    service: Option<crate::service::Service>,
    #[cfg(feature = "service")]
    service_key: Option<crate::service::PublicKey>,
    #[cfg(feature = "service")]
    unlocks: crate::service::Unlocks,
}

#[cfg(feature = "client")]
type PluginsHook = Box<dyn FnOnce(PluginGroupBuilder) -> PluginGroupBuilder>;

impl Game {
    /// Start describing a game.
    ///
    /// `id` names the folder settings are saved in, so don't change it after
    /// release. Pass `env!("CARGO_PKG_VERSION")` as `version`: only the
    /// game's own crate can read its version.
    ///
    /// # Panics
    ///
    /// If `id` is not made of letters, digits, `_`, `-` and `.`, starting
    /// with a letter or digit.
    pub fn new(id: &str, title: &str, version: &str) -> Self {
        assert!(
            valid_id(id),
            "Game id {id:?} must be letters, digits, '_', '-' or '.', starting with a letter or digit"
        );
        Self {
            info: GameInfo::new(id, title, version),
            ticks_per_second: 64.0,
            #[cfg(feature = "client")]
            settings: SettingsSetup::default(),
            #[cfg(feature = "client")]
            theme: Theme::default(),
            #[cfg(feature = "client")]
            default_plugins: None,
            #[cfg(feature = "steam")]
            steam: None,
            #[cfg(feature = "multiplayer")]
            max_players: 8,
            #[cfg(feature = "multiplayer")]
            start_when_full: false,
            #[cfg(feature = "server-list")]
            official: None,
            #[cfg(feature = "service")]
            service: None,
            #[cfg(feature = "service")]
            service_key: None,
            #[cfg(feature = "service")]
            unlocks: default(),
        }
    }

    /// Which copies of the game can play together: those with the same text
    /// here. Without this, only the same version can, so every update splits
    /// the players until all have it. If you use this, change it whenever
    /// the rules or messages change.
    pub fn online_version(mut self, version: &str) -> Self {
        self.info.online_version = version.into();
        self
    }

    /// A few words next to the version in the corner of every menu.
    pub fn small_print(mut self, text: &str) -> Self {
        self.info.small_print = text.into();
        self
    }

    #[cfg(feature = "dedicated-server")]
    pub(crate) fn info(&self) -> &GameInfo {
        &self.info
    }

    #[cfg(feature = "dedicated-server")]
    pub(crate) fn most_players(&self) -> usize {
        self.max_players
    }

    #[cfg(all(feature = "dedicated-server", feature = "steam"))]
    pub(crate) fn steam_app(&self) -> Option<u32> {
        self.steam
    }

    /// Use Steam, with the game's App ID. 480 is Valve's test game, for trying
    /// things out before you have your own.
    #[cfg(feature = "steam")]
    pub fn steam(mut self, app_id: u32) -> Self {
        self.steam = Some(app_id);
        self
    }

    /// Save a settings group between runs. It is loaded before the window
    /// opens and is then a normal resource; changes are saved by themselves.
    ///
    /// The type needs `#[reflect(Resource, SettingsGroup, Default)]`. Add rows
    /// for it to the settings page with
    /// [`add_settings_rows`](client::AppClientExt::add_settings_rows).
    #[cfg(feature = "client")]
    pub fn settings<G: client::Settings>(mut self) -> Self {
        self.settings.add::<G>();
        self
    }

    /// Colours and shape of the menus.
    #[cfg(feature = "client")]
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Change Bevy's `DefaultPlugins` before they are added, for example to
    /// configure the renderer. The window is already set up from the saved
    /// settings; replacing `WindowPlugin` here undoes that.
    #[cfg(feature = "client")]
    pub fn default_plugins(mut self, edit: impl FnOnce(PluginGroupBuilder) -> PluginGroupBuilder + 'static) -> Self {
        self.default_plugins = Some(Box::new(edit));
        self
    }

    /// The most players that fit in a match. 8 unless changed.
    #[cfg(feature = "multiplayer")]
    pub fn max_players(mut self, max_players: usize) -> Self {
        assert!(max_players > 0, "a match needs room for a player");
        self.max_players = max_players;
        self
    }

    /// A match starts by itself as soon as it is full, instead of when the
    /// host says so. For duels, where nobody else can come.
    #[cfg(feature = "multiplayer")]
    pub fn start_when_full(mut self) -> Self {
        self.start_when_full = true;
        self
    }

    /// Show your own servers as official ones, and prefer them for quick play.
    /// `url` is a text file you host that has a line for each of them: `steam`
    /// and its Steam ID, or `address`, its address and port, and its name.
    #[cfg(feature = "server-list")]
    pub fn official_servers(mut self, url: &str) -> Self {
        self.official = Some(url.into());
        self
    }

    /// Where the game's [`service`](crate::service) is, such as
    /// `https://play.example.com`. An empty `url` is no service, or in a
    /// browser, the place the page came from.
    #[cfg(feature = "service")]
    pub fn service(mut self, url: &str) -> Self {
        if !url.is_empty() || cfg!(target_family = "wasm") {
            self.service = Some(crate::service::Service::new(url));
        }
        self
    }

    /// The public key of the service, which it says when it starts. With it,
    /// every match can show players' ranks and unlocks, also those on
    /// servers of other people, and nobody can make them up.
    ///
    /// # Panics
    ///
    /// If it isn't one.
    #[cfg(feature = "service")]
    pub fn service_key(mut self, key: &str) -> Self {
        self.service_key = Some(crate::service::PublicKey::read(key).expect("this isn't a service's public key"));
        self
    }

    /// What players can unlock in ranked matches. The menus list it, and
    /// [`Profile::has`](crate::service::Profile::has) says who has it.
    #[cfg(feature = "service")]
    pub fn unlocks(mut self, unlocks: impl IntoIterator<Item = crate::service::Unlock>) -> Self {
        self.unlocks = crate::service::Unlocks(unlocks.into_iter().collect());
        self
    }

    /// How often `FixedUpdate` runs, in every copy of the game. It is also how
    /// often a program built with [`build_dedicated`](Self::build_dedicated)
    /// updates. 64 times per second unless changed.
    ///
    /// # Panics
    ///
    /// If `ticks_per_second` is not a positive number.
    pub fn tick_rate(mut self, ticks_per_second: f64) -> Self {
        assert!(ticks_per_second.is_finite() && ticks_per_second > 0.0, "tick rate must be positive");
        self.ticks_per_second = ticks_per_second;
        self
    }

    /// Build the game with a window, menus and saved settings.
    #[cfg(feature = "client")]
    pub fn build(mut self) -> App {
        #[cfg(feature = "steam")]
        let steam = self.steam.map(crate::steam::start);
        let mut app = App::new();
        app.insert_resource(self.info.clone()).insert_resource(Seed::random());
        // Bevy reads the settings file once, when its plugin is added, and
        // only for groups registered by then. The window needs the result.
        self.settings.add::<client::WindowSettings>();
        #[cfg(feature = "controls")]
        self.settings.add::<client::ControlSettings>();
        #[cfg(feature = "graphics")]
        self.settings.add::<crate::graphics::GraphicsSettings>();
        #[cfg(feature = "audio")]
        self.settings.add::<crate::audio::AudioSettings>();
        #[cfg(feature = "feel")]
        self.settings.add::<crate::feel::FeelSettings>();
        #[cfg(feature = "multiplayer")]
        self.settings.add::<crate::multiplayer::OnlineSettings>();
        #[cfg(feature = "voice-chat")]
        self.settings.add::<crate::multiplayer::VoiceSettings>();
        self.settings.load(&mut app, &self.info.id);
        let window = client::primary_window(&mut app, &self.info.title);
        let mut plugins = DefaultPlugins.set(window).set(log());
        if let Some(edit) = self.default_plugins.take() {
            plugins = edit(plugins);
        }
        app.add_plugins(plugins)
            .insert_resource(Time::<Fixed>::from_hz(self.ticks_per_second))
            .init_state::<Screen>()
            .add_plugins(client::ClientPlugin { theme: self.theme });
        #[cfg(feature = "inventory-ui")]
        app.add_plugins(crate::inventory_ui::plugin);
        #[cfg(feature = "steam")]
        if let Some(steam) = steam {
            app.add_plugins(steam);
        }
        #[cfg(feature = "multiplayer")]
        app.add_plugins(crate::multiplayer::MultiplayerPlugin {
            max_players: self.max_players,
            start_when_full: self.start_when_full,
            ticks_per_second: self.ticks_per_second,
            dedicated: false,
            #[cfg(feature = "server-list")]
            official: self.official,
            #[cfg(feature = "service")]
            service: self.service,
            #[cfg(feature = "service")]
            service_key: self.service_key,
            #[cfg(feature = "service")]
            unlocks: self.unlocks,
            menus: true,
        });
        #[cfg(all(feature = "interactions", feature = "controls"))]
        app.add_plugins(crate::interactions::plugin);
        #[cfg(feature = "save-games")]
        app.add_plugins(crate::save_games::plugin);
        #[cfg(feature = "items")]
        app.add_plugins(crate::items::plugin);
        add_physics(&mut app, true);
        #[cfg(feature = "graphics")]
        app.add_plugins(crate::graphics::GraphicsPlugin);
        #[cfg(feature = "audio")]
        app.add_plugins(crate::audio::AudioPlugin);
        #[cfg(any(feature = "2d", feature = "3d"))]
        app.add_plugins(crate::scene::ScenePlugin);
        #[cfg(feature = "feel")]
        app.add_plugins(crate::feel::FeelPlugin);
        #[cfg(feature = "dev-tools")]
        app.add_plugins(crate::dev_tools::DevToolsPlugin);
        app
    }

    /// Build the game with no window, graphics, sound or menus: for
    /// dedicated servers and tests. Works the same with or without the
    /// `client` feature, and starts in [`Screen::Playing`].
    ///
    /// Settings groups hold their defaults; the player's file is not read.
    pub fn build_dedicated(self) -> App {
        self.no_window(Screen::Playing, true, Some(log()), true)
    }

    /// Like [`build_dedicated`](Self::build_dedicated), for a program that
    /// stops and writes its log in its own way.
    #[cfg(feature = "dedicated-server")]
    pub(crate) fn build_server(self) -> App {
        self.no_window(Screen::Playing, true, Some(crate::server::log_plugin()), false)
    }

    /// Like [`build_dedicated`](Self::build_dedicated), but as a player: it
    /// starts in [`Screen::Menu`] and, with multiplayer, can host and join
    /// matches. For computer players, and for tests with many copies of the
    /// game. For tests with one, there is `Playtest`, with the feature `playtest`.
    pub fn build_headless(self) -> App {
        self.no_window(Screen::Menu, false, Some(log()), true)
    }

    /// Like [`build_headless`](Self::build_headless), for tests, of which many
    /// run in one program. That can only have one log.
    #[cfg(feature = "playtest")]
    pub(crate) fn build_playtest(self) -> App {
        static LOGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let first = !LOGS.swap(true, std::sync::atomic::Ordering::Relaxed);
        self.no_window(Screen::Menu, false, first.then(log), false)
    }

    fn no_window(self, first: Screen, dedicated: bool, log: Option<LogPlugin>, ctrl_c: bool) -> App {
        let mut app = App::new();
        app.insert_resource(self.info)
            .insert_resource(Seed::random())
            .add_plugins((
                MinimalPlugins
                    .set(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1.0 / self.ticks_per_second))),
                PanicHandlerPlugin,
                TransformPlugin,
                AssetPlugin::default(),
                StatesPlugin,
            ))
            .insert_resource(Time::<Fixed>::from_hz(self.ticks_per_second))
            .insert_state(first);
        if let Some(log) = log {
            app.add_plugins(log);
        }
        // Avian makes colliders from meshes.
        #[cfg(feature = "physics-3d")]
        app.add_plugins(bevy::mesh::MeshPlugin);
        // Ctrl+C runs the game's exit systems instead of killing it.
        #[cfg(any(all(unix, not(target_os = "horizon")), windows))]
        if ctrl_c {
            app.add_plugins(bevy::app::TerminalCtrlCHandlerPlugin);
        }
        #[cfg(feature = "client")]
        self.settings.use_defaults(&mut app);
        #[cfg(feature = "multiplayer")]
        app.add_plugins(crate::multiplayer::MultiplayerPlugin {
            max_players: self.max_players,
            start_when_full: self.start_when_full,
            ticks_per_second: self.ticks_per_second,
            dedicated,
            #[cfg(feature = "server-list")]
            official: self.official,
            #[cfg(feature = "service")]
            service: self.service,
            #[cfg(feature = "service")]
            service_key: self.service_key,
            #[cfg(feature = "service")]
            unlocks: self.unlocks,
            menus: false,
        });
        let _ = (dedicated, ctrl_c);
        #[cfg(feature = "save-games")]
        app.add_plugins(crate::save_games::plugin);
        #[cfg(feature = "items")]
        app.add_plugins(crate::items::plugin);
        add_physics(&mut app, !dedicated);
        app
    }
}

/// After multiplayer, which it adds what it sends to.
fn add_physics(app: &mut App, looks: bool) {
    // Both would move the same `Transform`s.
    #[cfg(feature = "physics-2d")]
    if !cfg!(feature = "physics-3d") {
        app.add_plugins(crate::physics::d2::PhysicsPlugin { looks });
    }
    #[cfg(feature = "physics-3d")]
    app.add_plugins(crate::physics::d3::PhysicsPlugin { looks });
    let _ = (app, looks);
}

/// The usual log, without what is only of use to the authors of a library.
pub(crate) fn log() -> LogPlugin {
    // It says so for every input that arrives late, which is normal on a bad network.
    LogPlugin { filter: format!("{},lightyear_debug=off", bevy::log::DEFAULT_FILTER), ..default() }
}

fn valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_safe_folder_names() {
        for good in ["my_game", "com.example.game", "game-2", "2048"] {
            assert!(valid_id(good), "{good}");
        }
        for bad in ["", "..", "../x", "a/b", "a\\b", "my game", ".hidden"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }
}
