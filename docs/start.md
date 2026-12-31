# Start a project

Install Rust 1.97.1 or newer. On Debian or Ubuntu the desktop build also
needs `libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev`.
The first build compiles Bevy and can take a while.

## Generate Relay

Run this in the directory where you keep games. Choose the name **relay**
so the imports in the next chapter work unchanged.

```sh
cargo install cargo-generate --locked
cargo generate --git https://github.com/mcaveniathor/soapbox --tag v0.3.0 starter \
    --name relay --define dimensions=2D --define steam=false \
    --define online=true --define web=false
cd relay
cargo run
```

Choose **Play**. Move the square with the arrow keys, WASD or the left
stick. Hold left Shift or the left trigger to slow down. Press Escape or
Start to pause. Change **Gameplay → Turn speed** and resume. The square
should spin at a different rate while taking just as long to cross the screen.

We chose online support so the starter separates the rules from the window.
Play works locally with no account or service. If you just want a rotating
square and menus, omit the four `--define` options, answer the prompts and
choose offline play. That template leaves out the shared rules, server and
online tests. The rest of the Relay tutorial uses the online layout.

| File | What to look for |
| --- | --- |
| `src/main.rs` | Registers settings, then builds the app and installs plugins |
| `src/controls.rs` | Turns each device's actions into `Steer` |
| `src/rules.rs` | Creates a piece for each player and advances `Place` |
| `src/scene.rs` | Keeps a camera alive and draws each piece at its current place |
| `tests/rules.rs` | Steers the piece without a keyboard |
| `src/bin/server.rs` | Runs the same rules without the scene or controls |

Next, [give the square a goal](relay.md).

## Add Soapbox to a Bevy app

Skip the generator if you already have a game. For a desktop 3D game,
merge these entries into the existing manifest. Keep Bevy as a direct
dependency so derives can find it. Check which Bevy features your own
plugins need before disabling defaults.

```toml
[dependencies]
bevy = { version = "0.20.1", default-features = false }
soapbox = "0.3.0"

[build-dependencies]
soapbox-build = "0.3.0"
```

Call the helper in `build.rs`. It puts the bundled font license and, when
enabled, the Steam runtime beside the executable.

```rust
fn main() {
    soapbox_build::Files::new().copy();
}
```

Let `Game::build` install the default plugins once. Add your game's plugins to
the returned app. If you already spawn a camera, mark it with `MainCamera`
and bring it up at startup instead of creating a second one.

```rust
use soapbox::prelude::*;

fn main() -> AppExit {
    Game::new("harbour", "Harbour", env!("CARGO_PKG_VERSION"))
        .build()
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera3d::default(), MainCamera));
        })
        .run()
}
```

Start with the menu visible. Move level creation to
`OnEnter(Screen::Playing)` and check that returning to the menu leaves the
camera alive. Then move input and pause handling over, one system at a
time. See [screens and clocks](lifecycle.md) for the boundaries.
