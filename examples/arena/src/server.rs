//! Runs arena matches without playing. Its settings are in `server.toml`.

use arena::rules;
use soapbox::prelude::*;

fn main() -> AppExit {
    let game = arena::game();
    #[cfg(feature = "steam")]
    let game = game.steam(480);
    game.serve(|app| {
        app.add_plugins(rules::plugin);
    })
}
