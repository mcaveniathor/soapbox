# Soapbox

The parts every game needs, on top of [Bevy](https://bevy.org): saved settings,
menus, pause, gamepads, graphics and sound settings. Steam, multiplayer, servers
and ranks are there when a game wants them. A new game starts from an empty scene
with all of that already working.

It is made for desktop games. Browser builds are an extra: they can't do every
effect, and they are tested less.

## Start a game

```sh
cargo install cargo-generate
cargo generate --git https://github.com/mcaveniathor/soapbox starter
```

It asks whether the game is 2D or 3D, whether it uses Steam, whether it is
played online and whether to build it for browsers too. Then `cargo run` in the
new folder. `src/scene.rs` has a camera, a light, some ground and a cube to
replace. An online game also has `src/rules.rs`, which runs the same way alone,
for a host and on a server.

Its debug builds have [less debug information](#debug-information) than usual.

`examples/arena` is a small shooter that uses nearly everything here. The
[documentation](https://mcaveniathor.github.io/soapbox/) describes every type and
function, as of the latest `main`.

To add Soapbox to a game you already have:

```toml
[dependencies]
soapbox = { git = "https://github.com/mcaveniathor/soapbox", branch = "main" }
bevy = { version = "0.20.1", default-features = false }
```

Soapbox is young. Things will still change between versions,
and so far it has only been tried on Linux.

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

Game::new("my_game", "My Game", env!("CARGO_PKG_VERSION"))
    .settings::<GameplaySettings>()   // saved between runs
    .theme(Theme { primary: Color::srgb(0.8, 0.3, 0.1), ..default() })
    .build()                          // an `App`; carry on as usual
    .add_settings_rows(Tab::new("Gameplay"), GameplaySettings::rows())
    .add_systems(OnEnter(Screen::Playing), start)
    .run()
```

- **Screens.** `Screen` is `Menu`, `Lobby` or `Playing`. Add your own steps
  inside `Playing` with Bevy's `SubStates`.
- **Camera.** The menus are drawn on the game's camera, so there must be one
  while the menu is open.
- **Pause.** Escape or Start stops virtual time, which `Time`, `FixedUpdate`
  and physics use. Set `PauseMode::Overlay` when the game has to carry on, as
  in an online match. Put `.run_if(menu_closed)` on systems that read input.
- **Menus.** `add_menu_item` and `add_pause_item` add buttons and pages; edit
  the `MenuItems` resource to change the ones already there. A `LivePage` works
  out what is on it as the game changes, and can have large cards to choose
  between. `draw_title` replaces the name at the top of the main menu.
- **Settings.** Use `settings!` for saved defaults and menu rows. Fields without a row are still saved.
- **Controls.** With the feature `controls`, keys belong to actions from
  [bevy_enhanced_input](https://crates.io/crates/bevy_enhanced_input). Players can
  change the ones that have a name; see [below](#keys-that-players-can-change).
- **Looks.** The menus are plain until you give them a `Theme`: colours, outlines,
  corners, shadows, tilt, capitals, how things appear. `Theme::restyle` changes
  single parts, such as only the main menu's buttons. Setting `Ui::theme` while
  the game runs redraws the open page. Your own interface can match with
  `Ui::style`. For what a theme can't describe, such as pictures, every part has a
  `MenuPart` component to find it by. `cargo run -p soapbox --example looks -F 2d`
  switches between three looks.
- **Sounds.** Give a sound a `Mix` and it follows the volume settings. A `Loop`
  fades in and out between screens.
- **Graphics.** Put `MainCamera` on the camera and `KeyLight` on the sun, and the
  graphics settings apply to them. `SceneLook` holds the fog, haze and shadow
  distance that suit the scene. Browser builds leave out what WebGL can't do:
  ambient occlusion, TAA, contact shadows, light shafts, depth of field and
  motion blur.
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

Turn on the feature `controls`, and add the library that it builds on to the
game's own `Cargo.toml`:

```toml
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

Read `Action<Jump>` like any other boolean action from
[bevy_enhanced_input](https://docs.rs/bevy_enhanced_input). For movement
or other custom actions, put a `Control` next to each rebindable key.
You can mix them with `{on_foot()}` in the same list.

The settings then have a page that lists them. It says when two of them are on the
same key, and what players choose is saved. `add_controls` also turns the actions
off while a menu is open. In your own interface, `Prompt::control(Jump::LABEL)` is a
keycap with whatever key the player has for it, or the button while they use a
gamepad.

In an online game, let the actions fill in the input that `add_player_input` sends.
`examples/arena/src/controls.rs` does that.

## Shake, rumble, flash

When something happens that players should notice, the rules play a cue. The looks
say what it does, with the feature `feel`:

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

let mut station = Stockpile::new([(Scrap, 12), (Fuel, 4), (Kit, 2)]).unwrap();
station.add(Scrap, 3).unwrap();
station.add(Fuel, 1).unwrap();
station.convert(&[(Scrap, 3), (Fuel, 1)], &[(Kit, 1)]).unwrap();
assert_eq!(station.amount(Kit), 1);
```

Use `transfer` to move supplies one way. For a trade, use
`crew.exchange(&mut station, &[(Scrap, 3)], &[(Kit, 1)])` to give three scrap
for one kit. If either side lacks supplies or space, both keep what they had.
See [trading supplies](docs/economy.md) for prices and online purchases.

With `items`, put a stockpile on a fuel can so its contents go with it when
it changes hands.
See [resource management](docs/resources.md) for handling shortages, shared
stock and online play.

## Test the rules

With the feature `playtest`, a test plays the game without a window, tick by
tick and as fast as the computer can. It does the same every time:

```toml
[dev-dependencies]
soapbox = { git = "...", branch = "main", default-features = false, features = ["playtest"] }
```

```rust
#[test]
fn steering_moves_the_piece() {
    let mut play = Playtest::new(Game::new(ID, TITLE, VERSION), rules::plugin);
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
    let mut online = Playtest::online(2, || Game::new(ID, TITLE, VERSION), rules::plugin);
    online.start();
    online[1].input(Steer(Vec2::X));
    online.until("the host sees it", 5.0, |copies| copies[0].all::<Place>().iter().any(|at| at.0.x > 3.0));
}
```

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

The rules of the game are written once. They run on one copy of the game, which
is in charge, and the others send it their input:

```rust
replicate!(app; Piece, Place => predict());       // sent to everyone
app.add_player_input::<Steer>();                  // sent to the copy in charge
app.add_observer(give_piece);                     // on `PlayerEnters`
app.add_systems(FixedUpdate, walk);               // with the filter `Simulated`
```

`replicate!` registers components in order. Every copy needs the same list.
Here the player’s copy predicts `Place`.

Playing alone, hosting for friends and running on a server all go through those
same rules. The menus for hosting, finding and joining matches, the lobby,
passwords, and removing and muting players are part of the library.
The docs of `soapbox::multiplayer` have the whole example. A game for two can
use `.max_players(2).start_when_full()`, and its matches start by themselves.

Copies of the game can only play together if they have the same version. Give
`.online_version("3")` to let updates that don't change the rules play with
older ones.

- **Items.** With `items`, people carry things: one in their hands, and more in
  as many other places as the game gives them. Rules use `Items` to take, put
  away, hand over and drop, and everyone sees the same. When two people reach
  for one thing, one of them gets it, and whoever leaves the match leaves theirs
  behind. What the items are, do and look like is up to the game.
- **Physics.** `physics-2d` and `physics-3d` keep Avian's bodies in step.
  `Shots` tests a shot against where the shooter saw everyone. `Projectiles`
  does the same for shots that take time to arrive, and lets them fall if you
  add `.with_gravity(1.0)`. It works without multiplayer too.
  `OnlyNearby` sends each player only what is near them.
- **Voice.** Set `Voice::mic_wanted` while the push-to-talk key is down. Players
  talk with friends only, until they change it.
- **Servers, ranks and browser games.** See [docs/servers.md](docs/servers.md).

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
| `audio` | yes | Volumes, fading loops, menu sounds |
| `feel` | | Shake, rumble, flashes, particles and sounds for cues, and settings for them |
| `steam` | | Steam, its overlay and controller pictures |
| `multiplayer` | | Hosting, joining, players, shared state, prediction, a lobby |
| `items` | | Things that people pick up, carry, hand over and put down |
| `resources` | | Store, transfer, convert and trade supplies |
| `direct-connect` | | Join by address, without Steam |
| `voice-chat` | | Players talk to each other. Talking needs `steam` |
| `physics-2d`, `physics-3d` | | Avian physics that also works online, fair shots and projectiles |
| `dedicated-server` | | A server program with settings, admins, bans and a log |
| `server-list` | | Marks your own servers in the list, from a file you host |
| `service` | | Finds servers, ranks, unlocks and ranked matches through your own service |
| `service-host` | | That service, as a mode of the server program |
| `web` | | Browser builds that play online, and servers for them |
| `default-font` | yes | Fira Sans, built into the program |
| `dev-tools` | | Scripted input and screenshots, for testing |
| `playtest` | | Tests that play the game without a window |

Each Soapbox version works with one Bevy version. This one is for Bevy 0.20.

## Debug information

With everything that a debugger can use, one debug build of a game takes
gigabytes of memory and disk. So the `Cargo.toml` of a game from the starter,
and the one here, only keep what backtraces need for line numbers in their own
code, and nothing for dependencies:

```toml
[profile.dev]
debug = "line-tables-only"

[profile.dev.package."*"]
debug = false
```

To see variables in a debugger, build with all of it for once:

```sh
CARGO_PROFILE_DEV_DEBUG=full cargo build
```

To look into Bevy and other dependencies too, which builds all of them again:

```sh
cargo --config profile.dev.debug=true --config 'profile.dev.package."*".debug=true' build
```

Or write `debug = true` in both places, to keep it that way. A game that only
depends on Soapbox isn't affected, because Cargo takes profiles from the game's
own `Cargo.toml`. There, the lines above are worth copying.

## Work on Soapbox

- [Releasing Soapbox](docs/releasing.md) covers packaging and publishing both crates.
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

Soapbox is under the [MIT](LICENSE-MIT) or the [Apache 2.0](LICENSE-APACHE)
license, whichever you prefer. Unless you say otherwise, what you contribute is
under both, without further conditions.

Fira Sans is under the SIL Open Font License. Its license is in
`crates/soapbox/assets/fonts` and has to ship with games that use
`default-font`.
