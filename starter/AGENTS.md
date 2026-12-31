# Working on this game

It is made with [Bevy](https://bevy.org) and [Soapbox](https://github.com/mcaveniathor/soapbox/tree/v0.3.0#readme), which already has the window, menus, pause, saved settings, gamepad menus, graphics settings and sound volumes{% if online %}, and hosting, joining and the lobby{% endif %}. Look in Soapbox's README before building something of that kind. `examples/arena` in its repository is a whole small game.

The [Soapbox agent guide](https://mcaveniathor.github.io/soapbox/llms.txt)
maps tasks to files, features and checks. The [book](https://mcaveniathor.github.io/soapbox/)
walks through a game built from the online starter. Check the version in
`Cargo.lock` before copying examples.

## Where things are

| Path | What |
| --- | --- |
| `src/main.rs` | Puts the game together, and has its own settings with their rows in the menu |
{%- if online %}
| `src/rules.rs` | What happens: who moves where, who wins. Runs alone, for a host and on a server |
| `src/scene.rs` | What it looks like |
| `src/controls.rs` | The player's keys and buttons, and the input they turn into |
| `src/bin/server.rs` | The server program |
| `tests/rules.rs` | Tests that play the rules without a window |
{%- else %}
| `src/scene.rs` | The game: a camera, something to look at and a placeholder to replace |
{%- endif %}
| `tools/` | Packaging{% if web %}, and the browser build{% endif %} |

## Dependencies

This game uses the published `soapbox` library and `soapbox-build` helper. Keep
their versions together. The helper writes a file list for the packaging scripts.
{% if online %}The [server guide](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/docs/servers.md) covers hosting, service keys and ranked matches.
{% endif %}
## Check a change

```sh
cargo clippy --all-targets -- -D warnings
cargo test
{%- if online %}
cargo clippy --no-default-features --features server -- -D warnings
{%- endif %}
```

To see it, let a script play and take pictures:

```sh
mkdir -p target/shots
SOAPBOX_PRESS=3:pad:South SOAPBOX_SHOTS=$PWD/target/shots:2,5 SOAPBOX_EXIT=6 \
    cargo run --features dev-tools
```

`3:pad:South` presses that gamepad button after 3 seconds, which picks "Play" in the menu. Keys (`4:Escape`), typing (`5:type:hello`) and clicks (`6:click:640:360`) work too, with commas between them. It needs a screen. Use `4:hold:W:1.5` to hold W for 1.5 seconds and `6:move:200:-50` to move the mouse right and up. The simulated gamepad supports button presses.

## Rules

- `Screen` is `Menu`, `Lobby` or `Playing`. Start the game in `OnEnter(Screen::Playing)`. Use `commands.spawn_playing(bundle)` for things that go away when play ends. Add steps inside `Playing` with Bevy's `SubStates`.
- There must always be a camera, also at the menu, which is drawn on it. Put `MainCamera` on it{% if dimensions == "3D" %} and `KeyLight` on the sun{% endif %}, so that the graphics settings apply.
{%- if online %}
- Pausing stops `Time`. The actions in `src/controls.rs` are off while a menu is open; other systems that read input need `.run_if(menu_closed)`.
- Add button actions to `buttons!` in `src/controls.rs`, with keyboard and gamepad defaults. Show the player's binding with `Prompt::control(Slow::LABEL)`. Give custom bindings a `Control` so players can change them too.
{%- else %}
- Pausing stops `Time`. Systems that read input also need `.run_if(menu_closed)`.
- Read both the keyboard and `Gamepad`s. For keys that players can change, turn on `soapbox/controls`; Soapbox's README shows how.
{%- endif %}
- Give sounds a `Mix`, or play them with `sound(...)`, so that they follow the volume settings.
- Use `Rng` with a seed for anything random that has to come out the same again.
- Declare defaults and rows together with `settings!`. Register the group with `Game::settings` before `build`, then pass its `rows()` to `add_settings_rows`.
{%- if online %}

## Playing online

One copy of the game is in charge, and the others send it their input. The rules are written once:

- Rules go in `src/rules.rs`, in `FixedUpdate`, and know nothing about windows, meshes or sounds. The server is built without those.
- Movement uses the filter `Simulated`, so that a player's own piece reacts at once. Those systems can run again for the same tick: no sounds, effects or messages in them.
- Damage, scores and spawning get `.run_if(in_charge)`.
- Give each player something to move in an observer of `PlayerEnters` with `commands.spawn_for_player(&enters.player, bundle)`.
- Register shared components with `replicate!` in `rules::plugin`. Every copy needs the same list in the same order.
- Input comes from someone else's computer. Check that numbers are finite and in range.
- Derive `MapEntities` for input and mark entity references with `#[entities]`. Use `app.add_input_systems(steer)` to write `ActionState`. Rules never read keys.
- Test every rule in `tests/rules.rs` with `Playtest`. `cargo test --no-default-features --test rules` runs only those.
- Types that are sent belong in the library part (`src/lib.rs` and its modules), not in a program.
{%- endif %}

## Common mistakes

- `Cargo.toml` turns off Bevy's default features. If something of Bevy's seems to be missing, its feature probably has to be added there.
- Debug builds only have line numbers for backtraces. For a debugger, build with `CARGO_PROFILE_DEV_DEBUG=full`, or write `debug = true` under `[profile.dev]` in `Cargo.toml`.
- Keep Bevy at the version that Soapbox is made for.
- Bevy changes a lot between versions. Look at the source or docs of the version in `Cargo.lock`, not at what you remember.
- The first argument of `Game::new` names the folder of the player's settings. Don't change it after a release.
- `dev-tools` is for testing. Leave it out of what you ship.
