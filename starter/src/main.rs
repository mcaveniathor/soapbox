// Release builds on Windows have no console window next to the game.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! An empty scene with everything around it already working: menus, pause,
//! saved settings and gamepads.
{%- if online %} What happens goes in `rules.rs`, and how it
//! looks in `scene.rs`.

mod controls;
mod scene;
{%- else %} Put your game in `scene.rs`.

mod scene;
{%- endif %}

use soapbox::prelude::*;
{%- if online %}

use {{crate_name}}::rules;
{%- endif %}

fn main() -> AppExit {
    // The first name is the folder settings are saved in; keep it once players have the game.
{%- if online %}
    let game = Game::new(rules::ID, rules::TITLE, rules::VERSION).max_players(rules::MAX_PLAYERS);
    let game = game.service(rules::SERVICE);
{%- else %}
    let game = Game::new(env!("CARGO_PKG_NAME"), "My Game", env!("CARGO_PKG_VERSION"));
{%- endif %}
{%- if steam %}
    #[cfg(feature = "steam")]
    let game = game.steam(480); // Valve's test game; put your own App ID here once you have one.
{%- endif %}
    game.settings::<GameplaySettings>()
        .build()
        .add_plugins({% if online %}(rules::plugin, scene::plugin, controls::plugin){% else %}scene::plugin{% endif %})
        .add_settings_rows(
            Tab::new("Gameplay"),
            [
                Row::slider("Turn speed", 0.0..=3.0, 0.1, |s: &mut GameplaySettings| &mut s.turn_speed)
                    .help("How fast the placeholder turns."),
                Row::toggle("Turn backwards", |s: &mut GameplaySettings| &mut s.turn_backwards),
            ],
        )
        .run()
}

/// The game's own saved settings.
#[derive(Resource, SettingsGroup, Reflect, Clone, PartialEq)]
#[reflect(Resource, SettingsGroup, Default)]
struct GameplaySettings {
    turn_speed: f32,
    turn_backwards: bool,
}

impl Default for GameplaySettings {
    fn default() -> Self {
        Self { turn_speed: 1.0, turn_backwards: false }
    }
}

impl GameplaySettings {
    /// Radians per second.
    fn turn(&self) -> f32 {
        if self.turn_backwards { -self.turn_speed } else { self.turn_speed }
    }
}
