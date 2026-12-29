//! Runs arena matches without playing. Its settings are in `server.toml`.

use arena::{ID, VERSION, rules};
use soapbox::prelude::*;

fn main() -> AppExit {
    let game = Game::new(ID, "Arena", VERSION).max_players(16);
    #[cfg(feature = "steam")]
    let game = game.steam(480);
    game.serve(|app| {
        app.add_plugins(rules::plugin);
    })
}
