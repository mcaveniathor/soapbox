# Soapbox recipes for Symposium

Each recipe is a complete `src/main.rs` for a separate Rust 2024 project.
Put its dependency lines under `[dependencies]` in `Cargo.toml` and use
`cargo run`. You can also [build the skill](#build-the-skill) to give a
coding agent the same examples, their source references and Cargo results.

| Recipe | What to check |
| --- | --- |
| [Saved controls](#saved-controls) | A menu choice and a new key survive a restart |
| [Match cleanup](#match-cleanup) | The profile survives and each round gets one flag |
| [Dedicated loop](#dedicated-loop) | A headless simulation starts in play and stops itself |
| [One cue](#one-cue) | A bell rings on tick three and stays silent afterward |
| [Guest movement](#guest-movement) | The host sees movement when only the guest presses forward |
| [Guest reply](#guest-reply) | Only the sender receives the reply |
| [Projectile hit](#projectile-hit) | A shot travels for several ticks before hitting a wall |
| [Item handoff](#item-handoff) | A bulky item blocks a handoff in one direction |
| [Stockpile trade](#stockpile-trade) | A buyer with a full bag keeps the money |

These examples target the published **soapbox 0.4.0** on desktop.
In an existing game, check `Cargo.lock` and `cargo tree -e features -i soapbox`
first. A path or Git override can have the same version and different code.
Keep the game's own [feature choices](features.md) when adapting a recipe.

## Saved controls

A setting needs a place in the file and a row in the menu. Register
`Gameplay` before `build` reads the file. Add its rows to the returned
Bevy app. The camera must exist while the main menu is open.

```toml
soapbox = { version = "=0.4.0", default-features = false, features = ["2d", "controls", "default-font"] }
bevy = { version = "=0.20.1", default-features = false }
bevy_enhanced_input = { version = "=0.27.2", default-features = false }
```

```rust
{{#include symposium/saved-controls.rs}}
```

In Settings, turn off **Show hints** under **Gameplay** and change **Jump**
from Space to another key. Quit and reopen the same game. Check both values.
The example only configures the menu. When you add a jump rule, read the
[action](controls.md) so the new key works. Before shipping, use
[soapbox-build](shipping.md) to include the bundled font's license.

## Match cleanup

Use `spawn_playing` for a level, flag or other object that belongs to
one match. A profile belongs to the player across rounds. This test
[leaves play](lifecycle.md) and starts a second match to catch leaked
objects as well as accidental cleanup.

```toml
soapbox = { version = "=0.4.0", default-features = false, features = ["playtest"] }
bevy = { version = "=0.20.1", default-features = false }
```

```rust
{{#include symposium/match-cleanup.rs}}
```

## Dedicated loop

With default features off, the core can run a simulation without a window.
Check that each tick runs in `Screen::Playing` and request a clean exit
after eight ticks. This program opens no network listener. See
[running servers](servers.md) for a server that accepts players.

```toml
soapbox = { version = "=0.4.0", default-features = false }
bevy = { version = "=0.20.1", default-features = false }
```

```rust
{{#include symposium/dedicated-loop.rs}}
```

## One cue

Spawn the bell after `start` so the transition into play cannot consume
part of the countdown. The observer counts [cues](feedback.md) without
needing an audio device. Checking only the final count would miss an early
or late ring.

```toml
soapbox = { version = "=0.4.0", default-features = false, features = ["playtest"] }
bevy = { version = "=0.20.1", default-features = false }
```

```rust
{{#include symposium/fixed-tick-cue.rs}}
```

## Guest movement

A guest can predict movement before the host sees its input. To check that
the input arrived, read the host's world. This example needs local UDP
ports. The two copies run in real time, so wait for a result with a deadline.

```toml
soapbox = { version = "=0.4.0", default-features = false, features = ["playtest", "direct-connect"] }
bevy = { version = "=0.20.1", default-features = false }
serde = { version = "=1.0.230", features = ["derive"] }
```

```rust
{{#include symposium/guest-movement.rs}}
```

Only the guest moves here. If other players or bots can move too, identify
the [guest's piece](multiplayer.md) before checking the distance.

## Guest reply

The guest asks for its slot. The host looks up the sender using the
`Player` entity supplied by Soapbox. The request carries no player ID.
Address the answer to that entity and check both inboxes. This example
also requires local UDP ports.

```toml
soapbox = { version = "=0.4.0", default-features = false, features = ["playtest", "direct-connect"] }
bevy = { version = "=0.20.1", default-features = false }
serde = { version = "=1.0.230", features = ["derive"] }
```

```rust
{{#include symposium/guest-reply.rs}}
```

## Projectile hit

The wall starts ten metres away. At 20 metres per second the shot should
still be in flight after 16 ticks, a quarter of a second. The test launches
directly to isolate the flight. In a game, launch from `FixedUpdate` and
apply damage on `ProjectileHit`. Use `ProjectileEnd` for the visual effect
because a shot can also expire. See [a shot in Arena](shots.md).

```toml
soapbox = { version = "=0.4.0", default-features = false, features = ["playtest", "physics-2d"] }
bevy = { version = "=0.20.1", default-features = false }
```

```rust
{{#include symposium/projectile-hit.rs}}
```

## Item handoff

Both [carriers](items.md) have hands and a belt slot. One holds a bulky
crate that cannot go on the belt. Try passing the torch to that carrier,
then try passing the crate in the opposite direction. The test borrows
`Items` directly through Bevy's `SystemState`. In a match, check reach
and request ownership on the authority before calling `give`.

```toml
soapbox = { version = "=0.4.0", default-features = false, features = ["playtest", "items"] }
bevy = { version = "=0.20.1", default-features = false }
```

```rust
{{#include symposium/item-handoff.rs}}
```

## Stockpile trade

The crew can afford the kit but already carries one. A pair of transfers
could charge the crew before delivery fails. Use one [exchange](economy.md)
and check both inventories on rejection. Use the kit to make room and retry.

```toml
soapbox = { version = "=0.4.0", default-features = false, features = ["resources"] }
```

```rust
{{#include symposium/stockpile-trade.rs}}
```

## Build the skill

[Symposiast](https://github.com/mcaveniathor/symposiast) collects the
published crate and source at its recorded commit. It checks the citations
and compiles each recipe in its own Cargo project.
[Symposium](https://symposium.dev/) makes the resulting skill available
in games that resolve `soapbox==0.4.0`.

Use a checkout of `main` with the 0.4.0 recipes. The `v0.4.0` tag still
contains the previous recipes. Install Python 3.11 or newer, the
[desktop prerequisites](start.md),
Symposium (`cargo agents` 0.5.1) and Symposiast with focused collection.
Check `symposiast collect --help` for `--focus`. Some 0.1.0 builds predate
that option. If you're building from a sibling Symposiast checkout,
select its binary from the Soapbox root.

```sh
(cd ../symposiast && cargo build --locked)
export SYMPOSIAST="$PWD/../symposiast/target/debug/symposiast"
```

With that variable set or a compatible `symposiast` on your path, run

```sh
python3 tools/symposium.py
```

The first run needs crates.io and GitHub. The script imports the
checked-in guidance and the Rust files above. It makes no calls to an
analysis agent. Read the collection warnings in the generated skill.
The collector prioritises multiplayer, physics, playtests, match
lifecycle and the modules cited by the recipes. It allows up to 96 files,
96 KiB each and 896 KiB in total.
The skill records which documentation examples were adapted, supported
a recipe or were skipped. Changing the collection order can change source
and example IDs. Review the citations and coverage before importing again.
A compiled recipe passed Cargo checks. Run it separately to test behaviour.

- `target/symposium/soapbox-0-4-0/` is the portable plugin. Keep its
  manifests, skill, evidence, lockfiles and licenses together.
- `target/symposiast/soapbox-0.4.0-guide/` is the full local bundle. Its
  `verification` directory contains the generated Cargo projects.

To run the bell example with its recorded dependency versions, use

```sh
cd target/symposiast/soapbox-0.4.0-guide/verification/fixed-tick-cue
cargo run --locked
```

If you set `CARGO_TARGET_DIR`, look there instead of `target`. To rebuild
with cached sources and crates, choose a fresh destination from the
repository root, for example
`python3 tools/symposium.py --offline --output target/rebuilt/soapbox-0-4-0`.
When updating the guide for another release, collect that release and
recheck each source range, feature set and recipe.

## Use the skill in a game

If you're new to Symposium, run `cargo agents init` to configure your agent.
Copy the portable plugin directory into a permanent registry folder outside
`target`. For example, if the plugin is at
`/home/me/game-skills/soapbox-0-4-0`, append the following to Symposium's
`~/.symposium/config.toml` (or the file under `SYMPOSIUM_HOME`). Substitute
your own absolute path to the parent folder.

```toml
[[registry]]
name = "game-skills"
path = "/home/me/game-skills"
```

From the **game's workspace**, run

```sh
cargo agents sync
cargo agents status
```

Check that the Soapbox skill matches the locked version. Reload the agent
session if needed. Try asking it to use `stockpile-trade` to write a test
for a full shop till. The expected error now comes from
`ExchangeError::Other`. Both balances should still be unchanged.

For local MCP lookup and version warnings, you can instead install the full
bundle from the Soapbox checkout and sync in the game.

```sh
"${SYMPOSIAST:-symposiast}" install target/symposiast/soapbox-0.4.0-guide
```

Keep the selected executable available. Choose one installation method
because both supply the same skill. The portable plugin needs no runtime
server or hook.
