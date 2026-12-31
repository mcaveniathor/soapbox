# Soapbox for coding agents

> Use this guide when editing a game that depends on Soapbox 0.3.0
> (Bevy 0.20.1). For changes to the library, read the checkout's root
> AGENTS.md. A generated game's AGENTS.md describes its chosen features.

The [Symposium recipes](symposium.md) include standalone programs for
settings, match cleanup, cues, networking, physics, inventory and trades.
If the Soapbox skill is installed, check its release and feature list
before adapting a recipe.

## Establish the target before editing

1. Find the workspace root, game package, binaries and their
   `required-features`. Read the game's instructions, manifest, lockfile
   and entry point. Inspect `git status --short` for work to preserve.
2. Check `cargo tree -e features -i soapbox` with the same package and
   feature flags as the failing build. Use the resolved crate source for
   signatures. [Release source](https://github.com/mcaveniathor/soapbox/tree/v0.3.0)
   and [rustdoc](https://docs.rs/soapbox/0.3.0/soapbox/) cover 0.3.0.
   Check path and Git overrides before relying on either.
3. Identify the owning entity, how long it should live, which copy can
   write it and what a late joiner should see. Preserve the game's
   existing plugin layout. The paths below refer to the online starter.
   Offline starters put the scene in `src/scene.rs` and omit the online
   rules, controls, tests and server files.

For a checkout of `main`, see [the development games](gameplay.md) for
fixed-tick input, interruptible work, saved checkpoints and grid placement.
Verify the dependency revision before using those APIs in a released game.

## Find the right file

| Task | Edit first | Check |
| --- | --- | --- |
| Add a saved preference | `src/main.rs`, `settings!`, `Game::settings` before build, rows after | Clamp on use. Restart with the same game ID. [Menus](menus.md) |
| Add a binding | `src/controls.rs`, `buttons!` or `Control`, then the input writer | Rebind, pause, release and resume. Use `Prompt::control`. [Controls](controls.md) |
| Add movement | `src/rules.rs`, registered input, `FixedUpdate`, `Simulated` | Validate finite values and limits. Test zero and oversized input. [Relay](relay.md) |
| Award damage or score | Shared rules, authority only, replicated component | Two copies agree. Late join sees the current value. [Authority](multiplayer.md) |
| Add a sound, flash or shake | Register and play a cue in rules. Observe it in the client scene. | One effect per action, no client dependencies on the server. [Cues](feedback.md) |
| Add a physical object | One Avian dimension. Change position, rotation or velocity. | Compare simulation and display. [Arena](shots.md) |
| Add inventory or trade | `Items` for identity, `Stockpile` for amounts, `exchange` for barter | Check a failed handoff or full destination leaves both sides unchanged. [Items](items.md), [supplies](resources.md), [trade](economy.md) |
| Package a client or server | `build.rs`, manifest and generated `tools/` | Check a clean package. Keep private service keys out of builds and logs. [Servers](servers.md) |

## Preserve these boundaries

- Install Soapbox through `Game`, then add Bevy plugins on the returned app.
  Keep a startup camera alive for menus. Use `spawn_playing` for match
  objects and `spawn_for_player` from `PlayerEnters` for owned ones.
- Keep network types in the shared library. Register components, player
  input, cues and messages in the same order on all copies. Derive
  `MapEntities` for input and mark entity fields with `#[entities]`.
- Write local intent through `add_input_systems` on `InputMarker` entities.
  A predicted system may run again. Keep side effects out of it except
  for `play_cue`. Use `in_charge` for authoritative rules. Resolve request
  identity from `FromPlayer.player` and validate access on the authority.
- Keep the server build free of window, UI, keyboard, renderer and audio
  requirements. One physics dimension per game. Check the
  [feature combinations](features.md) before adding dependencies.

## Verify in the right directory

In a generated game, run the relevant commands from its root.

```sh
cargo clippy --all-targets -- -D warnings
cargo test
# Online starter only
cargo test --no-default-features --test rules
cargo check --no-default-features --features server --bin server
```

In a Soapbox checkout, use package names and the smallest matching set.

```sh
cargo test -p arena --no-default-features --test rules
cargo test -p soapbox --no-default-features --features playtest,items --test items
cargo test -p soapbox --no-default-features --features playtest,resources,items,direct-connect --test resources
cargo test -p soapbox --no-default-features --features playtest,direct-connect,physics-2d --test nearby --test shots --test projectiles
```

Use [Playtest](test-relay.md) for tick boundaries. Use `Playtest::online`
for replication, with local ports and a bounded wait. A passing headless
test doesn't check menus, bindings or rendering. For a visible change,
[capture the client](testing.md) and inspect the relevant frames. Report
the feature set, commands, observed behaviour and anything unverified.

The [book](https://mcaveniathor.github.io/soapbox/) publishes this guide
as [llms.txt](https://mcaveniathor.github.io/soapbox/llms.txt). Resolve the
relative Markdown links above against the site's root for complete chapters
with the tutorial source expanded.
