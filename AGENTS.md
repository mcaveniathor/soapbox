# Working on Soapbox

Soapbox is a library on top of Bevy: menus, saved settings, graphics, sound, Steam, multiplayer and servers for games. What it does and how games use it is in [README.md](README.md). This file is for changing the library itself.

## Where things are

| Path | What |
| --- | --- |
| `crates/soapbox` | The library. `src/game.rs` puts everything together, `src/lib.rs` has the feature table and the prelude |
| `crates/soapbox-build` | Called from a game's `build.rs`; puts Steam's library next to the program |
| `examples/arena` | A small online shooter that uses nearly everything. Look here for how a part is meant to be used |
| `examples/salvage` | Drift Salvage, a cooperative repair game with shared cargo and tools |
| `examples/town` | Alder Bay, a single-player city builder with roads, production and saved towns |
| `examples/night-shift` | Night Shift, a cooperative heist with generated rooms, guard patrols and crew abilities |
| `examples/outfitter` | Summit Supply, a packing game with stacks, a depot grid, a list and a hotbar |
| `starter/` | The `cargo-generate` template for new games. Not in the workspace |
| `docs/SUMMARY.md` | The Soapbox Book. [Guide for agents editing games](docs/agents.md) is also published as `llms.txt` |
| `docs/relay/` | Source files shared by the book's tutorial and its tests |
| `docs/servers.md` | Running servers, the service and browser builds |

For a release, follow [the release guide](docs/releasing.md). The workspace,
starter, READMEs and versioned links must agree. All example games stay private.

## Check a change

The first build takes a while. Start with the narrowest command that covers the change:

```sh
cargo fmt --check
cargo clippy -p soapbox --all-targets --no-default-features --features <feature> -- -D warnings
cargo test -p soapbox --all-features <name of a test>
tools/check.sh quick    # everything at once, and all tests
tools/check.sh          # also each feature on its own; takes much longer
tools/docs.sh           # mdBook 0.5.4, rustdoc and local link checks (Python 3)
tools/relay.sh          # published starter and book examples (cargo-generate, network and local ports)
python3 tools/check_packages.py  # package a generated client and server (cargo-generate)
python3 tools/check_recipes.py   # published book recipes (Python 3.11+, network and local ports)
```

- A missing `cfg` only shows in the combination that lacks it. After touching one, lint the feature on its own and also `--no-default-features`.
- `tests/shots.rs`, `tests/projectiles.rs` and `tests/nearby.rs` need physics in two dimensions only, so `--all-features` skips them: `cargo test -p soapbox --no-default-features --features playtest,direct-connect,physics-2d --test nearby --test shots --test projectiles`.
- Test rules with `Playtest` (`src/playtest.rs`): no window, no waiting, and the same every time. `examples/arena/tests/rules.rs` shows how, and `cargo test -p arena --no-default-features --test rules` runs it.
- Exercise client input without a window with `cargo test -p arena --lib controls::tests` and `cargo test -p town --bin town`. For the other games, run `cargo test -p town --no-default-features --test rules`, `cargo test -p salvage --no-default-features --test rules` and `cargo test -p night-shift --no-default-features`. The guest tests need local ports.
- Check slotted storage with `cargo test -p soapbox --no-default-features --features inventory --test inventory`, views with `cargo test -p soapbox --no-default-features --features inventory-ui --lib inventory_ui` and the packing game with `cargo test -p outfitter`.
- Who carries what is in `src/items.rs`, and `cargo test -p soapbox --no-default-features --features playtest,items --test items` checks it.
- Test online play with `Playtest::online` (`src/playtest/online.rs`), which hosts on a free port and lets the others join. These tests run in real time and take seconds each, so use them only for what needs a second player.
- Check stocks, trades and online item handoffs with `cargo test -p soapbox --no-default-features --features playtest,resources,items,direct-connect --test resources --test items`. The online cases need local ports.
- After touching `starter/`: `tools/starter.sh clippy -- -D warnings`, also with `DIMENSIONS=2D`, `STEAM=false` or `ONLINE=true` in front. It needs `cargo-generate`.

To see a change, let a script play and take pictures:

```sh
mkdir -p target/shots
SOAPBOX_PRESS=3:pad:South,5:pad:Start SOAPBOX_SHOTS=$PWD/target/shots:2,7 SOAPBOX_EXIT=8 \
    cargo run -p arena --features dev-tools
```

That needs a screen. What it can press is at the top of `crates/soapbox/src/dev_tools.rs`.

For book changes, run `mdbook serve` at the root while editing. Keep
chapters in `docs/SUMMARY.md`. Put Relay code in `docs/relay/` and include
it from the chapters. Run `tools/docs.sh` before publishing. It assembles
`target/book/html` with HTML, expanded Markdown, `llms.txt` and both API
references. Pushes to `main` deploy that directory through the CI workflow.

## Rules

- **Without a window, too.** `build_dedicated` and `build_headless` run without rendering, input or menus. Code outside `client`, `graphics`, `audio`, `scene`, `feel` and `dev_tools` can't assume any of them.
- **Rules and looks stay apart.** What happens in a game runs in `FixedUpdate`, on the copy in charge and early on a player's own copy. How it looks only reads that.
- **What happens once is a cue.** For a shot or a hit, rules call `play_cue`, and looks have an observer on `Cue`. Don't compare counters to find out, and don't shake, flash or play sounds from rules: those also run when a player's copy corrects its last ticks.
- **Settings are the player's.** `GraphicsSettings` and the other groups say what the player wants, and systems copy it to cameras, lights and sounds. The file can be edited by hand, so clamp numbers when they are used.
- **Bevy stays reachable.** `Game::build` returns a normal `App`. Use what Bevy has before writing it again, and don't hide it.
- **Desktop comes first.** Browser builds are an optional extra. New effects can be for desktop only, as long as browser builds leave them out; see `fit_browser` in `src/graphics/mod.rs`. `tools/check.sh web` checks browser builds; the other checks skip them.

## Adding a feature

1. `crates/soapbox/Cargo.toml`: the feature, with a comment that says what it adds. Make dependencies optional.
2. `src/lib.rs`: the module behind its `cfg`, a row in the feature table, and what most games need in the prelude.
3. `src/game.rs`: add its plugin in `build`, and in `no_window` if servers need it.
4. `README.md`: a row in its table.
5. `tools/check.sh`: its name in the list of features.

## Style

- Every public item has a doc comment, or the lint fails. Say what it does for a game, in plain words and short sentences.
- Comments give the reason, not what the line does.
- Test names say what is true: `volumes_multiply_and_survive_a_broken_file`.
- Unit tests sit at the end of their file. Whole games go in `tests/`.

## Common mistakes

- With both `physics-2d` and `physics-3d`, only 3D runs and the prelude has neither. `--all-features` does that.
- In a game with multiplayer, move physics things by `Position`, `Rotation` or velocity. `Transform` only shows them.
- `bevy_enhanced_input::prelude` has names that the prelude also has, such as `ActionState`. In a game with multiplayer, import the ones you need one by one.
- Bindings with a `Control` belong to the player. Don't compare them with a fixed key; ask `Controls`, or read the action.
- Settings groups have to be added with `Game::settings` before `build`, because the file is read once, before the window opens.
- `starter/src/main.rs`, `starter/Cargo.toml.liquid` and a few others have `cargo-generate` placeholders, so Cargo and rustfmt can't read them. `starter/cargo-generate.toml` lists which.
- Bevy, lightyear and Avian have to fit together. Don't update one of them alone.
- Bevy changes a lot between versions. Look at the source of the version in `Cargo.lock`, not at what you remember.
