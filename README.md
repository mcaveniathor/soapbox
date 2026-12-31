# Soapbox

Soapbox adds menus, pause, saved settings, gamepad support, graphics and audio
to [Bevy](https://bevy.org) games. Turn on multiplayer, Steam or dedicated
servers as needed. Your game still runs in a normal Bevy `App`.

This guide covers the [published 0.3.0 release](https://github.com/mcaveniathor/soapbox/tree/v0.3.0).
Use that tag for the examples below. The default branch may differ.

Soapbox 0.3 uses Bevy 0.20.1 and requires Rust 1.97.1 or newer. Desktop comes
first. Browser builds have fewer effects and get less testing.

[The Soapbox Book](https://mcaveniathor.github.io/soapbox/) ·
[Guide for coding agents](https://mcaveniathor.github.io/soapbox/agents.html) ·
[API reference](https://docs.rs/soapbox/0.3.0/soapbox/) · [Features](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/README.md#features) ·
[Arena example](https://github.com/mcaveniathor/soapbox/tree/v0.3.0/examples/arena) ·
[Server guide](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/docs/servers.md)

The [Relay tutorial](https://mcaveniathor.github.io/soapbox/start.html)
builds a small multiplayer game from the starter and tests it without a window.
For plain Markdown, start at [llms.txt](https://mcaveniathor.github.io/soapbox/llms.txt).
The [Symposium guide](https://mcaveniathor.github.io/soapbox/symposium.html)
includes nine standalone recipes and instructions for building a coding
agent skill with Symposiast.

## Start a game

```sh
cargo install cargo-generate
cargo generate --git https://github.com/mcaveniathor/soapbox --tag v0.3.0 starter
```

Enter a project name and change into the generated directory before running
`cargo run`. Choose 2D or 3D and whether to enable Steam, online play and
browser builds. Replace the sample scene in `src/scene.rs`. In an online game,
`src/rules.rs` runs the same rules in solo play, on a host and on a server.
For online games, set the default keys in `src/controls.rs`. Players can
change them in Settings.

The starter keeps [less debug information](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/README.md#debug-information) to save memory.

## Add Soapbox to an existing game

Add the following entries to `Cargo.toml`. Bevy's derives need `bevy` by name.
Soapbox enables the Bevy features it uses.

```toml
[dependencies]
soapbox = "0.3.0"
bevy = { version = "0.20.1", default-features = false }

[build-dependencies]
soapbox-build = "0.3.0"
```

In `build.rs`, copy the bundled font license and, when enabled, Steam's
library next to the executable. See [soapbox-build](https://docs.rs/soapbox-build/)
for adding your own files.

```rust
fn main() {
    soapbox_build::Files::new().copy();
}
```

In `src/main.rs`, spawn a camera at startup so the menu can draw before play begins.

```rust
use soapbox::prelude::*;

fn main() -> AppExit {
    Game::new("my_game", "My Game", env!("CARGO_PKG_VERSION"))
        .build()
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera3d::default(), MainCamera));
        })
        .run()
}
```

For a server or a test without a window, set `default-features = false` on
`soapbox`. A game that uses neither Steam nor the bundled font can omit the
build script and its dependency.

## How it works

`Game` collects what has to be known before the window opens, and builds a
normal Bevy `App`:

```rust
use soapbox::prelude::*;

settings! {
    struct GameplaySettings {
        auto_aim: bool = false => toggle("Auto aim"),
        speed: f32 = 1.0 => slider("Aim speed", 0.1..=2.0, 0.1)
            .help("How fast the view turns."),
        last_level: u32 = 1,
    }
}

fn main() -> AppExit {
    Game::new("my_game", "My Game", env!("CARGO_PKG_VERSION"))
        .settings::<GameplaySettings>()
        .theme(Theme { primary: Color::srgb(0.8, 0.3, 0.1), ..default() })
        .build()
        .add_settings_rows(Tab::new("Gameplay"), GameplaySettings::rows())
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera3d::default(), MainCamera));
        })
        .run()
}
```

- **Screens.** `Screen` is `Menu`, `Lobby` or `Playing`. Add your own steps
  inside `Playing` with Bevy's `SubStates`. Use `commands.spawn_playing(bundle)`
  for things that should disappear when you leave `Playing`. It returns Bevy's
  `EntityCommands`, so you can still call `.insert(...)` or `.with_children(...)`.
- **Camera.** The menus are drawn on the game's camera, so there must be one
  while the menu is open.
- **Pause.** Escape or Start stops virtual time, which `Time`, `FixedUpdate`
  and physics use. Set `PauseMode::Overlay` when the game has to carry on, as
  in an online match. Put `.run_if(menu_closed)` on systems that read input.
- **Menus.** `add_menu_item` and `add_pause_item` add buttons and pages; edit
  the `MenuItems` resource to change the ones already there. A `LivePage` works
  out what is on it as the game changes, and can have large cards to choose
  between. `draw_title` replaces the name at the top of the main menu.
  From a system or button action, use `commands.show_page(page)`,
  `commands.show_notice("Saved", "You can quit now.")` or `commands.open_settings()`.
  `commands.menu_back()` goes back one page. `commands.close_pause_menu()`
  closes the whole pause menu and resumes play.
- **Settings.** `settings!` declares a resource, its defaults and its rows.
  Use `toggle`, `slider` or `choice`, or leave the row out to save a field
  like `last_level` without showing it. Register the group with `Game::settings`
  before `build` so it loads from disk. Afterward, `add_settings_rows` takes
  the generated rows or your own array, vector or iterator of `Row` values.
- **Controls.** With the feature `controls`, keys belong to actions from
  [bevy_enhanced_input](https://crates.io/crates/bevy_enhanced_input). Players can
  change the ones that have a name; see [below](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/README.md#keys-that-players-can-change).
- **Looks.** The menus are plain until you give them a `Theme`: colours, outlines,
  corners, shadows, tilt, capitals, how things appear. `Theme::restyle` changes
  single parts, such as only the main menu's buttons. Setting `Ui::theme` while
  the game runs redraws the open page. Your own interface can match with
  `Ui::style`. For what a theme can't describe, such as pictures, every part has a
  `MenuPart` component to find it by. `cargo run -p soapbox --example looks -F 2d`
  switches between three looks.
- **Sounds.** Give a sound a `Mix` and it follows the volume settings. A `Loop`
  fades in and out between screens. An `Emitter` comes from where it is, with an
  echo, and is muffled as much as you say. With `Areas`, it goes around corners
  and through doors. A `Hum` goes on while a machine runs, as loud and as fast as
  you set it. `soapbox::synth` makes sounds from numbers, for when there is no
  recording yet. All of it plays
  through [`bevy_seedling`](https://docs.rs/bevy_seedling), whose nodes you can
  use too. Leave Bevy's own `audio` feature off.
- **Graphics.** Put `MainCamera` on the camera and `KeyLight` on the sun, and the
  graphics settings apply to them. `SceneLook` holds the fog, haze and shadow
  distance that suit the scene. Put `Lamp` on point and spot lights, and the
  closest of them cast shadows, as many as the settings allow. Textures of glTF
  models get their mipmaps when they are loaded. Browser builds leave out what WebGL can't do:
  ambient occlusion, TAA, contact shadows, light shafts, depth of field and
  motion blur.
- `Areas` describes the rooms of a building and the doors between them. Lamps
  whose light nobody can see are turned off, and `seen_from` says which rooms
  can be seen from a place. `heard_from` does the same for sounds, which
  `Emitter` uses.
- **Ray tracing.** With the feature `ray-tracing`, the settings have a row for it.
  Everything with a `StandardMaterial` takes part, except what has `NotRayTraced`.
  `SceneLook::sky` is its light from the sky.
- **Upscaling.** With the feature `upscaling`, the settings have a row for FSR 3.1,
  which draws at a lower resolution and rebuilds the picture. It takes the place of
  anti-aliasing. Contact shadows, light shafts, depth of field and motion blur are
  off with it, and it is off while rays are traced.
- **No window.** `build_dedicated()` runs the same game without a window,
  graphics or menus.

Settings are saved to `settings.toml` in a folder named after the game's id:
`~/.config` on Linux, `~/Library/Preferences` on macOS and `%LocalAppData%` on
Windows.

## Keys that players can change

Enable `controls` on the existing Soapbox dependency. Add the input library
under `[dependencies]` alongside Bevy.

```toml
soapbox = { version = "0.3.0", features = ["controls"] }
bevy_enhanced_input = { version = "0.27.2", default-features = false }
```

Use `buttons!` to give each button action a name and default bindings.
The trigger here fires only when pressed at least halfway.

```rust
use bevy_enhanced_input::prelude::{Actions, Down};
use soapbox::prelude::*;

#[derive(Component, Clone, Default)]
struct OnFoot;

buttons! {
    on_foot {
        Jump("Jump") => [KeyCode::Space, GamepadButton::South],
        Shoot("Shoot") => [MouseButton::Left, GamepadButton::RightTrigger2 => Down::new(0.5)],
    }
}

fn controls(app: &mut App) {
    app.add_controls::<OnFoot>().add_systems(Startup, |mut commands: Commands| {
        commands.spawn_scene(bsn! { OnFoot Actions<OnFoot> [{on_foot()}] });
    });
}
```

Register `controls` with `.add_plugins(controls)` on the built app.
Read `Action<Jump>` like any other boolean action from
[bevy_enhanced_input](https://docs.rs/bevy_enhanced_input). For movement
or other custom actions, put a `Control` next to each rebindable key.
You can mix them with `{on_foot()}` in the same list.

The settings then have a page that lists them. It says when two of them are on the
same key, and what players choose is saved. `add_controls` also turns the actions
off while a menu is open. In your own interface, `Prompt::control(Jump::LABEL)` is a
keycap with whatever key the player has for it, or the button while they use a
gamepad. For a text, `KeyNames` says what the key is called.

In an online game, register the input type with `app.add_player_input::<Steer>()`
on every copy. Where a person or bot plays, use `app.add_input_systems(steer)`
to fill in `ActionState<Steer>` on entities with `InputMarker<Steer>`.
This runs in `WriteInput` of `FixedPreUpdate`. A system that reads keys directly
can use `app.add_input_systems(steer.run_if(menu_closed))`. See
`examples/arena/src/controls.rs` for an example using actions.

## Shake, rumble, flash

Rules send a cue in `FixedUpdate`. An observer turns it into feedback on the
client. This excerpt uses `feel`, `audio` and either `2d` or `3d`. The game
provides `Sounds` with a loaded `Handle<AudioSample>` for the shot.

```rust
#[derive(Serialize, Deserialize, Clone)]        // the first two for multiplayer
struct Shot { from: Vec2, to: Vec2 }

app.add_cue::<Shot>();                          // with the rules
commands.play_cue(shooter, Shot { from, to });  // in `FixedUpdate`

// With the looks. `mine` is whether this player fired.
app.add_observer(|shot: On<Cue<Shot>>, sounds: Res<Sounds>, mut feel: Feel| {
    feel.burst(shot.what.to.extend(1.0), Burst::new(Color::WHITE, 8, 200.0, 4.0))
        .sound(sounds.shot.clone(), 0.6);
    if shot.mine {
        feel.shake(0.2).rumble(0.0, 0.4, 0.1);
    }
});
```

Online, every player gets each cue once. Whoever fired sees it at once, and the
others see it when it happens on their screen. `Feel` also has `flash`, and
`nearness` for making what is far away weaker. Players can turn the shaking, the
flashes and the rumbling down in the settings. The looks in
`examples/arena/src/look.rs` have more.

## Supplies

Enable `resources` to give a tank, a station or a team a `Stockpile`. Each
kind of supply has its own limit. A workshop can turn scrap and fuel into a
repair kit in one step. If the shelf is full, the generator can still burn
the fuel on the same tick.

```rust
use soapbox::prelude::*;
use Supply::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Supply { Scrap, Fuel, Kit }

fn main() -> Result<(), StockError<Supply>> {
    let mut station = Stockpile::new([(Scrap, 12), (Fuel, 4), (Kit, 2)])?;
    station.add(Scrap, 3)?;
    station.add(Fuel, 1)?;
    station.convert(&[(Scrap, 3), (Fuel, 1)], &[(Kit, 1)])?;
    assert_eq!(station.amount(Kit), 1);
    Ok(())
}
```

Use `transfer` to move supplies one way. For a trade, use
`crew.exchange(&mut station, &[(Scrap, 3)], &[(Kit, 1)])` to give three scrap
for one kit. If either side lacks supplies or space, both keep what they had.
See [trading supplies](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/docs/economy.md) for prices and online purchases.

With `items`, put a stockpile on a fuel can so its contents go with it when
it changes hands.
See [resource management](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/docs/resources.md) for handling shortages, shared
stock and online play.

## Test the rules

With the feature `playtest`, a test plays the game without a window, tick by
tick and as fast as the computer can. It does the same every time:

```toml
[dev-dependencies]
soapbox = { version = "0.3.0", default-features = false, features = ["playtest"] }
```

In the online starter, add this test to `tests/rules.rs`. That file imports
`Playtest`, the prelude, `rules`, `Steer` and `Place`. The rules register `Steer`
with `add_player_input` so the test can supply input.

```rust
#[test]
fn steering_moves_the_piece() {
    let mut play = Playtest::new(Game::new(rules::ID, rules::TITLE, rules::VERSION), rules::plugin);
    play.start();
    play.input(Steer(Vec2::X));     // until it is given something else
    play.ticks(64);                 // a second
    assert!(play.one::<Place>().0.x > 1.0);
}
```

`play.until("someone wins", 60.0, |world| ...)` waits for something, and says so
if it never happens. Make every `Rng` from the `Seed` resource, which is the same
in every test. `examples/arena/tests/rules.rs` has more.

With `direct-connect` too, a test can play with several copies of the game over
this computer's own network. That is in real time, so it takes as long as it plays:

```rust
#[test]
fn the_host_sees_a_guest_move() {
    let mut online = Playtest::online(2, || Game::new(rules::ID, rules::TITLE, rules::VERSION), rules::plugin);
    online.start();
    online[1].input(Steer(Vec2::X));
    online.until("the host sees it", 5.0, |copies| copies[0].all::<Place>().iter().any(|at| at.0.x > 3.0));
    for copy in &mut online {
        copy.input(Steer(Vec2::ZERO));
    }
}
```

Loop over `&online` to read each copy, host first. Use `&mut online` to give
input or query the worlds, and `&mut online.copies()[1..]` for just the guests.

## Steam

`.steam(app_id)` starts Steam before the window and the renderer, which its
overlay needs. If Steam isn't running, the game starts without it and
`Steam::client()` is `None`. For anything the library has no wrapper for, use
`soapbox::steam::steamworks`.

The `soapbox-build` crate, called from the game's `build.rs`, puts Steam's
library next to the program. `tools/package.sh` (or `package.ps1` on Windows)
in a new game then collects a release build in `dist/`, and
`tools/steampipe/app_build.vdf` uploads it.

On Linux the overlay only works on X11, so a game started by Steam uses that
even on a Wayland desktop. `SOAPBOX_WAYLAND=1` turns that off.

## Multiplayer

Enable `multiplayer` and add `serde = { version = "1", features = ["derive"] }`
to the game's dependencies. One copy runs the authoritative rules. The other
copies send input and predict movement. This excerpt uses `Piece`, `Place` and
`walk` from the [online starter](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/starter/src/rules.rs).

```rust
use serde::{Deserialize, Serialize};
use soapbox::prelude::*;

#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default, MapEntities)]
struct Steer(Vec2);

fn rules(app: &mut App) {
    replicate!(app; Piece, Place => predict());
    app.add_player_input::<Steer>()
        .add_observer(give_piece)
        .add_systems(FixedUpdate, walk); // with the filter `Simulated`
}

fn give_piece(enters: On<PlayerEnters>, mut commands: Commands) {
    commands.spawn_for_player(&enters.player, (Piece { slot: enters.player.slot }, Place::default()));
}
```

`replicate!` registers components in order. Every copy needs the same list.
Here each copy receives `Piece` and `Place`, and the player's own copy predicts
`Place`. After `=>` you can chain Lightyear methods just as you would after
`app.component::<Place>().replicate()`.

Derive `MapEntities` on the input even if it has no entity references. Mark
fields that contain them with `#[entities]` so they map to each copy's world.
`spawn_for_player` gives the player control, replicates the entity and removes
it when the player leaves or the match ends. Use `player.owns()` directly for
something that should stay with the player between matches.

With `direct-connect`, the host calls `commands.host_match(HostOn::Port(7000))`
and a guest calls `commands.join_match(address)` with a `SocketAddr`. A server
listing already has a destination, so `commands.join_match(listing.to)` works
too. Pass a full `soapbox::multiplayer::Host` or `soapbox::multiplayer::Join`
to include a password.

Playing alone, hosting for friends and running on a server all go through those
same rules. The menus for hosting, finding and joining matches, the lobby,
passwords, and removing and muting players are part of the library.
The docs of `soapbox::multiplayer` have the whole example. A game for two can
use `.max_players(2).start_when_full()`, and its matches start by themselves.

Copies of the game can only play together if they have the same version. Give
`.online_version("3")` to let updates that don't change the rules play with
older ones.

- **Physics.** `physics-2d` and `physics-3d` keep Avian's bodies in step. The
  `Position` of something without a `RigidBody` isn't sent.
  `Shots` tests a shot against where the shooter saw everyone. `Projectiles`
  does the same for shots that take time to arrive, and lets them fall if you
  add `.with_gravity(1.0)`. It works without multiplayer too.
  `OnlyNearby` sends each player only what is near them, and
  `show_jumps_at_once` keeps teleports from being smoothed.
- **Items.** With `items`, people carry things: one in their hands, and more in
  as many other places as the game gives them. Rules use `Items` to take, put
  away, hand over and drop, and everyone sees the same. When two people reach
  for one thing, one of them gets it, and whoever leaves the match leaves theirs
  behind. What the items are, do and look like is up to the game.
- **Voice.** Set `Voice::mic_wanted` while the push-to-talk key is down. Players
  talk with friends only, until they change it. In 3D, `VoiceFrom` lets a voice
  come from the head of a figure.
- **Servers, ranks and browser games.** See the [server guide](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/docs/servers.md).

It is built on [lightyear](https://github.com/cBournhonesque/lightyear), and
everything that can do is still available.

## Features

| Feature | Default | Adds |
| --- | --- | --- |
| (none) | | `build_dedicated`, `Screen`, random numbers, cues |
| `client` | yes | Window, saved settings, menus, pause, gamepads |
| `controls` | | Keys that players can change, and prompts that show them |
| `graphics` | yes | Quality and effects settings, presets, FPS counter |
| `3d` | yes | Bevy's 3D renderer |
| `ray-tracing` | | Ray-traced lighting, for graphics cards that can |
| `upscaling` | | FSR 3.1: faster at high resolutions, on graphics cards of every make |
| `2d` | | Bevy's 2D renderer, and a camera that follows and fits the window |
| `audio` | yes | Volumes, fading loops, menu sounds, sounds that go through doors and echo |
| `feel` | | Shake, rumble, flashes, particles and sounds for cues, and settings for them |
| `steam` | | Steam, its overlay and controller pictures |
| `multiplayer` | | Hosting, joining, players, shared state, prediction, a lobby |
| `items` | | Things that people pick up, carry, hand over and put down |
| `resources` | | Store, transfer, convert and trade supplies |
| `direct-connect` | | Join by address, without Steam |
| `voice-chat` | | Players talk to each other. Talking needs `steam` and listening needs `audio` |
| `physics-2d`, `physics-3d` | | Avian physics that also works online, fair shots and projectiles |
| `dedicated-server` | | A server program with settings, admins, bans and a log |
| `server-list` | | Marks your own servers in the list, from a file you host |
| `service` | | Finds servers, ranks, unlocks and ranked matches through your own service |
| `service-host` | | That service, as a mode of the server program |
| `web` | | Browser builds that play online, and servers for them |
| `default-font` | yes | Fira Sans, built into the program |
| `dev-tools` | | Scripted input and screenshots, for testing |
| `playtest` | | Tests that play the game without a window |

For a 2D game, disable defaults and enable `2d`, `graphics`, `audio` and
`default-font`. Use one physics dimension per game. With both physics features
enabled, only the 3D plugin runs and the prelude exports neither physics API.
The `items` feature enables `multiplayer`. Stockpiles work independently with
`resources`, including in a headless game.

## Debug information

Full debug information can take gigabytes of memory and disk space. This
workspace and the starter keep line numbers for backtraces in your code and
turn off debug information for dependencies. To use the same settings in an
existing game, add these profiles to the game's `Cargo.toml`.

```toml
[profile.dev]
debug = "line-tables-only"

[profile.dev.package."*"]
debug = false
```

To inspect variables in your game, enable full debug information for one build.

```sh
CARGO_PROFILE_DEV_DEBUG=full cargo build
```

To inspect Bevy and other dependencies too, rebuild them with debug information.

```sh
cargo --config profile.dev.debug=true --config 'profile.dev.package."*".debug=true' build
```

To keep this setting, set `debug = true` in both sections.

## Work on Soapbox

Run these commands from a repository checkout. See [the release guide](https://github.com/mcaveniathor/soapbox/blob/main/docs/releasing.md) for packaging and publishing.

- To edit the book, run `cargo install mdbook --version 0.5.4 --locked`,
  then run `mdbook serve`. Chapters are listed in `docs/SUMMARY.md`.
  Run `tools/docs.sh` with Python 3 available to build and check the full
  Pages site, including both API references. Preview it with
  `python3 -m http.server --bind 127.0.0.1 --directory target/book/html`.
  `tools/relay.sh` uses cargo-generate, network access and local ports to
  check the tutorial against the published starter. CI deploys the site
  from `main` using GitHub Actions as the Pages source.
- `tools/check.sh` lints every feature on its own and runs the tests. The first
  run takes a while. `tools/check.sh quick` only does everything at once.
  Neither builds for browsers; `tools/check.sh web` does, and needs
  `rustup target add wasm32-unknown-unknown`.
- `cargo run -p arena` plays the example. `-- --bot` plays by itself.
- `cargo run -p soapbox --example room -F ray-tracing` shows the graphics settings.
- `tools/starter.sh run` makes a game from `starter/` against the library in
  this folder and runs it. It needs `cargo-generate`.
- `dev-tools` plays a script and saves screenshots, so a change can be checked
  without touching anything:

  ```sh
  mkdir -p shots
  SOAPBOX_PRESS=3:pad:South,5:pad:Start SOAPBOX_SHOTS=$PWD/shots:2,7 SOAPBOX_EXIT=8 \
      tools/starter.sh run --features dev-tools
  ```

On Linux, building needs `libasound2-dev libudev-dev libwayland-dev
libxkbcommon-dev`.

## License

Soapbox is under the [MIT](https://github.com/mcaveniathor/soapbox/blob/main/LICENSE-MIT)
or the [Apache 2.0](https://github.com/mcaveniathor/soapbox/blob/main/LICENSE-APACHE)
license, whichever you prefer. Unless you say otherwise, what you contribute is
under both, without further conditions.

Fira Sans is under the SIL Open Font License. Its license is in
`crates/soapbox/assets/fonts` and has to ship with games that use
`default-font`.
