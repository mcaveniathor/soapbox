//! Runs matches without playing, for servers. The first start writes
//! `server.toml`, which has all its settings. With `--service` it is the
//! service that finds servers and keeps ranks.

use soapbox::prelude::*;

use {{crate_name}}::rules;

fn main() -> AppExit {
    let game = Game::new(rules::ID, rules::TITLE, rules::VERSION).max_players(rules::MAX_PLAYERS);
    let game = game.service(rules::SERVICE);
{%- if steam %}
    // The game's App ID, not that of the server on Steam.
    let game = game.steam(480);
{%- endif %}
    game.serve(|app| {
        app.add_plugins(rules::plugin);
    })
}
