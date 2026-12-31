# Screens, clocks and ownership

A useful first test of a level is to enter it twice. Leftover enemies,
duplicate labels and a blank main menu usually mean something was created
with the wrong lifetime.

## Pick a lifetime

| What should survive? | Where to create it | How it ends |
| --- | --- | --- |
| Camera behind the menus | `Startup`, ordinary `commands.spawn` | Replace it explicitly if the view changes |
| A track and its scoreboard | `OnEnter(Screen::Playing)`, `commands.spawn_playing` | Leaving play despawns both |
| A player's runner | `PlayerEnters`, `commands.spawn_for_player` | Player leaves or play ends |
| A round inside a match | A Bevy substate of `Screen::Playing` | Reset round state when that substate changes |

`Screen` has three states. A local game moves from `Menu` to `Playing`.
An online game can wait in `Lobby` first. Pausing leaves the game in
`Playing`. That is why closing a pause menu doesn't rebuild the level.

`spawn_playing` adds Bevy's `DespawnOnExit(Screen::Playing)` and returns
`EntityCommands`. Children and extra components work as on an ordinary
spawn. A resource inserted at level start still needs a reset or removal
of its own. Put the score on a match entity if it has the same lifetime.

## Choose a clock

- Use `FixedUpdate` for rules. The default is 64 steps per second.
  Configure another rate with `Game::tick_rate` on every copy. Multiply
  speeds by the fixed delta. Decide whether a reload lasts a number of
  ticks or a number of seconds before changing that rate.
- Use `Update` to show the resulting state. A frame can cover several
  fixed ticks or none. Polling a counter here can miss two events in
  one frame. Send [cues](feedback.md) for individual events.
- Virtual time stops during a freezing pause. A system in `Update` still
  runs. Read `Time<Real>` only for things that should continue, such as a
  menu animation. Gate raw gameplay input with `.run_if(menu_closed)`.

## Build only what the program needs

`Game::new(id, title, version)` collects decisions that precede startup.
Keep the ID stable so the settings directory stays the same. Register
settings before building. Then install your plugins on the returned Bevy app.

| Entry point | Initial screen | Use it for |
| --- | --- | --- |
| `build()` | Menu | A player with a window, controls and menus |
| `build_headless()` | Menu | A bot that joins or hosts as a player |
| `build_dedicated()` | Playing | A simulation with no local player |
| `Playtest::new(game, rules)` | Menu until `start()` | A repeatable test that advances on demand |

The generated server calls `Game::serve` to handle its configuration and
console. Both binaries import the same rules plugin from the game's library.
A server has no camera, keyboard or player's settings file. If a rule needs a
difficulty value, give it an explicit match configuration. A graphics slider
belongs to the player.
