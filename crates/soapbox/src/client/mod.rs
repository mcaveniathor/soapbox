//! Everything a player sees and touches that isn't the game itself: the
//! window, saved settings, menus, pause, and gamepad support.
//!
//! The menus are drawn on whichever camera Bevy uses for its interface, so
//! the game must have a camera while the menu is open, too.

#[cfg(feature = "controls")]
mod controls;
mod input;
#[cfg(feature = "controls")]
mod key_names;
mod live;
mod menu;
mod menu_view;
mod prompts;
#[cfg(feature = "controls")]
mod rebind;
mod settings;
mod theme;
mod window;

use bevy::prelude::*;

#[cfg(feature = "controls")]
pub use controls::{Control, ControlSettings, Controls};
pub use input::{ActiveDevice, PadNav, PadStyle, on_steam_deck};
pub use live::{Line, LivePage};
pub use menu::{Menu, MenuAction, MenuCommands, MenuItem, MenuItems, PauseMode, UiSound, menu_closed, paused};
#[cfg(feature = "controls")]
pub use prompts::KeyNames;
pub use prompts::{ButtonArt, Prompt, hint, keycap};
pub use settings::{Row, Settings, SettingsPage, Tab};
pub use theme::{
    Entrance, MenuPart, PartState, PartStyle, Pop, Restyle, Shadow, Theme, Ui, back_out, hard_shadow, mix, spaced, tilt,
};
pub use window::{DisplayMode, WindowSettings};

pub(crate) use settings::SettingsSetup;
pub(crate) use window::primary_window;

/// What a game adds to the library's menus.
pub trait AppClientExt {
    /// Add rows to a tab of the settings page. Tabs appear in the order they
    /// are first used, after the library's own. Rows can be an array, a vector
    /// or an iterator and appear in the order given.
    ///
    /// ```no_run
    /// use soapbox::prelude::*;
    ///
    /// #[derive(Resource, SettingsGroup, Reflect, Clone, PartialEq)]
    /// #[reflect(Resource, SettingsGroup, Default)]
    /// struct GameplaySettings {
    ///     damage_numbers: bool,
    ///     auto_aim: bool,
    ///     aim: f32,
    /// }
    ///
    /// impl Default for GameplaySettings {
    ///     fn default() -> Self {
    ///         Self { damage_numbers: true, auto_aim: false, aim: 1.0 }
    ///     }
    /// }
    ///
    /// let mut app = Game::new("my_game", "My Game", "1.0").settings::<GameplaySettings>().build();
    /// app.add_settings_rows(Tab::new("Gameplay"), [
    ///     Row::toggle("Damage numbers", |s: &mut GameplaySettings| &mut s.damage_numbers),
    ///     Row::slider("Aim speed", 0.1..=2.0, 0.05, |s: &mut GameplaySettings| &mut s.aim)
    ///         .help("How fast the view turns.")
    ///         .inactive_when(|s| s.auto_aim.then_some("Auto aim on")),
    /// ]);
    /// ```
    ///
    /// # Panics
    ///
    /// If the settings group wasn't passed to [`Game::settings`](crate::Game::settings).
    fn add_settings_rows<G: Settings>(&mut self, tab: Tab, rows: impl IntoIterator<Item = Row<G>>) -> &mut Self;

    /// Take out a row of the settings page; see [`SettingsPage::remove`].
    fn remove_settings_row(&mut self, tab: Tab, label: &str) -> &mut Self;

    /// Add an input context of bevy_enhanced_input that is off while a menu is
    /// open, with everything in it let go. For one that also works in menus,
    /// such as push to talk in a lobby, use that library's `add_input_context`.
    ///
    /// Give its bindings a [`Control`], so that players can change them.
    #[cfg(feature = "controls")]
    fn add_controls<C: Component>(&mut self) -> &mut Self;

    /// Add a button to the main menu, above "Settings". To change the buttons
    /// that are already there, edit [`MenuItems`].
    fn add_menu_item(&mut self, item: MenuItem) -> &mut Self;

    /// Add a button to the pause menu, above "Settings".
    fn add_pause_item(&mut self, item: MenuItem) -> &mut Self;

    /// Draw the top of the main menu yourself, instead of the game's name.
    fn draw_title(&mut self, draw: impl Fn(&mut ChildSpawnerCommands, &Ui) + Send + Sync + 'static) -> &mut Self;
}

impl AppClientExt for App {
    fn add_settings_rows<G: Settings>(&mut self, tab: Tab, rows: impl IntoIterator<Item = Row<G>>) -> &mut Self {
        assert!(
            self.world().contains_resource::<G>(),
            "add `.settings::<{0}>()` to `Game` before adding rows for {0}",
            std::any::type_name::<G>()
        );
        self.world_mut().get_resource_or_init::<SettingsPage>().add(tab, rows);
        self
    }

    fn remove_settings_row(&mut self, tab: Tab, label: &str) -> &mut Self {
        self.world_mut().get_resource_or_init::<SettingsPage>().remove(tab, label);
        self
    }

    #[cfg(feature = "controls")]
    fn add_controls<C: Component>(&mut self) -> &mut Self {
        use bevy_enhanced_input::prelude::{EnhancedInputSystems, InputContextAppExt};
        let rest = controls::rest::<C>.after(menu::MenuInput::Apply).before(EnhancedInputSystems::Update);
        self.add_input_context::<C>().add_systems(PreUpdate, rest)
    }

    fn add_menu_item(&mut self, item: MenuItem) -> &mut Self {
        menu::insert_above_settings(&mut self.world_mut().get_resource_or_init::<MenuItems>().main, item);
        self
    }

    fn add_pause_item(&mut self, item: MenuItem) -> &mut Self {
        menu::insert_above_settings(&mut self.world_mut().get_resource_or_init::<MenuItems>().pause, item);
        self
    }

    fn draw_title(&mut self, draw: impl Fn(&mut ChildSpawnerCommands, &Ui) + Send + Sync + 'static) -> &mut Self {
        self.world_mut().get_resource_or_init::<MenuItems>().title = Some(std::sync::Arc::new(draw));
        self
    }
}

/// Everything in this module, added by [`Game::build`](crate::Game::build).
pub(crate) struct ClientPlugin {
    pub theme: Theme,
}

impl Plugin for ClientPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            theme::ThemePlugin { theme: self.theme.clone() },
            input::InputPlugin,
            prompts::PromptsPlugin,
            window::WindowSettingsPlugin,
            menu::MenuPlugin,
            menu_view::MenuViewPlugin,
        ));
        #[cfg(feature = "controls")]
        app.add_plugins(controls::ControlsPlugin);
    }
}
