// Release builds on Windows have no console window next to the game.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use arena::{UNLOCKS, bot, controls, look, rules};
use soapbox::prelude::*;

fn main() -> AppExit {
    let game = arena::game();
    #[cfg(feature = "steam")]
    let game = game.steam(480);
    // A real game has the address of its own list here.
    #[cfg(feature = "direct-connect")]
    let game = match std::env::args().skip_while(|a| a != "--servers").nth(1) {
        Some(url) => game.official_servers(&url),
        None => game,
    };
    let after = |name: &str| std::env::args().skip_while(|a| a != name).nth(1);
    #[cfg(any(not(target_family = "wasm"), feature = "web"))]
    let game = game.service(&after("--service").unwrap_or_default());
    let mut app = game.unlocks(UNLOCKS).settings::<controls::HintSettings>().build();
    // Without Steam, on a service with test_accounts.
    if let Some(name) = after("--account") {
        app.world_mut().commands().sign_in_for_testing(&name);
    }
    #[cfg(all(target_family = "wasm", feature = "browser", not(feature = "web")))]
    if let Some(window) = web_sys::window()
        && let Ok(search) = window.location().search()
        && let Ok(params) = web_sys::UrlSearchParams::new_with_str(&search)
    {
        let mode = match params.get("mode").as_deref() {
            Some("domination") => rules::Mode::Domination,
            Some("skirmish") => rules::Mode::Skirmish,
            _ => rules::Mode::Survival,
        };
        app.insert_resource(mode);
    }
    app.add_plugins((rules::plugin, look::plugin));
    // A hum instead of the microphone, and everyone hears it.
    if std::env::args().any(|a| a == "--hum") {
        app.world_mut().resource_mut::<Voice>().tone = Some(220.0);
        app.world_mut().resource_mut::<Voice>().mic_wanted = true;
        app.world_mut().resource_mut::<soapbox::multiplayer::VoiceSettings>().talk_with =
            soapbox::multiplayer::TalkWith::Everyone;
    }
    // For trying things out with fewer people than it takes.
    if std::env::args().any(|a| a == "--bot") {
        app.add_plugins(bot::plugin);
    } else {
        app.add_plugins(controls::plugin).add_settings_rows(Tab::CONTROLS, controls::HintSettings::rows());
    }
    app.run()
}
