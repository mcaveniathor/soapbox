# Gameplay in four games

> **Development version.** Run these examples from a checkout of
> [Soapbox on main](https://github.com/mcaveniathor/soapbox/tree/main).
> These examples use APIs added after 0.3.0. The
> [Relay tutorial](start.md) still uses the published release.

Pick a game by the rule you want to try. Run the command from the workspace
root and choose **Play**.

| Game | Run | Try this |
| --- | --- | --- |
| [Arena](https://github.com/mcaveniathor/soapbox/tree/main/examples/arena) | `cargo run -p arena` | Pick up a cyan carbine, shoot, reload and switch weapons halfway through. |
| [Drift Salvage](https://github.com/mcaveniathor/soapbox/tree/main/examples/salvage) | `cargo run -p salvage` | Start a repair and pass the spanner to another pilot. Check the crew still has the supplies. |
| [Alder Bay](https://github.com/mcaveniathor/soapbox/tree/main/examples/town) | `cargo run -p town` | Extend the long road one tile to the right. Build a cottage above it, remove the road and watch the bed count. |
| [Night Shift](https://github.com/mcaveniathor/soapbox/tree/main/examples/night-shift) | `cargo run -p night-shift` | Whistle behind a wall and watch a guard investigate. Sneak back through an open door. |

The [gameplay module](soapbox/gameplay/index.html) works without a window.
Implement a trait on the type that already holds the state. Each game
chooses which systems run the rule and where to store the result.

## From a press to a reload

In [Arena's controls](https://github.com/mcaveniathor/soapbox/blob/main/examples/arena/src/controls.rs),
`bevy_enhanced_input` handles bindings and decides when an action starts.
A rendered frame can contain zero fixed ticks or several. After enhanced
input applies the frame's actions, `remember_presses` keeps each start
until `steer` writes the next fixed input. Opening a menu clears pending
presses. A held trigger continues to request shots on later ticks.

The [weapon rules](https://github.com/mcaveniathor/soapbox/blob/main/examples/arena/src/rules.rs)
then answer three different questions.

| Question | State on the gun | Decision |
| --- | --- | --- |
| Is there a round left? | `HasCharges` | Spend one round per shot. A dry carbine waits for a manual reload. |
| Can it fire this tick? | `HasCooldown` | Apply the firing delay even across a weapon swap. |
| Did the reload finish? | `TimedAction` | Refill once on completion. Switching cancels the reload and preserves the rounds left. |

Use **R** to reload, **Q** to switch and **G** to drop the carbine with
its remaining ammunition. These are the default keyboard bindings.
A bot can make the same requests. The server checks them on its own copy.

At a round restart, fighters return to their starting spots with full
health and shields. The reset clears their velocity, shots in flight and
dropped guns. The same reset runs when ranked warmup ends.

## Checking a request twice

A preview can go stale. Two cottages can each look affordable when the
town has five timber left. The first order spends all five. The second
must fail before spending any coins.

[Alder Bay's rules](https://github.com/mcaveniathor/soapbox/blob/main/examples/town/src/lib.rs)
use `Requirement` for the site, road access and funds, in that order.
`Town::check` returns the first failure for the pointer hint. `Town::build`
checks the same plan again when it reaches the front of the queue.
The **Pause** button stops the town clock while still allowing construction.

[Drift Salvage](https://github.com/mcaveniathor/soapbox/blob/main/examples/salvage/src/lib.rs)
has the same problem with two players. The client uses
[`Interactions`](soapbox/interactions/index.html) to offer an action.
The host resolves the sender's pilot, repeats the search and checks reach,
supplies and the spanner throughout the repair. A handoff on the final
tick cancels the work before the recipe consumes the fuel and patch.

## What a guard can see and hear

In [Night Shift](https://github.com/mcaveniathor/soapbox/blob/main/examples/night-shift/src/security.rs),
the crew can walk through the getaway shutters. The shutters stop guards,
sight and sound. Opening the vault changes all three.

- [Generation](soapbox/generation/index.html) gives each floor a seeded
  layout. `RoomGrid::can_stand` checks the runner's size against the open
  doors. `wall_sections` builds the boxes that block sight.
- [Perception](soapbox/perception/index.html) checks a guard's range and
  viewing angle before testing the walls. `LineOfSight` clips the visible cone
  against those same walls. A sound can travel around a corner through open
  doors. `loudest_noise` compares the distance traveled with each sound's range.
- [Patrol](soapbox/patrol/index.html) remembers where to resume after an
  investigation. The guard finishes the current leg before using
  [navigation](soapbox/navigation/index.html) to choose the next room.

After the alarm, a guard needs uninterrupted sight of the same player to
fire. The [Scout ability](soapbox/abilities/index.html) can hide several
players for one charge. Losing sight clears the guard's
[`AimLock`](soapbox/combat/struct.AimLock.html) on that tick. The host
decides who was hidden before it resolves the shot.

## Reusing rules across games

| Trait | Arena | Another use |
| --- | --- | --- |
| `TriggerZone` | `ZoneOccupants` counts uninterrupted ticks inside the clinic. Leaving resets treatment. | Alder Bay checks park coverage by counting horizontal and vertical blocks. |
| `Regenerating` | A shield recovers its first cell five seconds after the last hit, then one every two seconds. | The town's timber production depends on the number of connected sawmills. |
| `LootTable` | A crate offers a shield cell and draws a weighted bonus on the host. | Each grove's timber yield comes from the town seed and lot index. Clearing a lot pays only once. |
| `SteeringAgent` | Bots pursue opponents, orbit them and evade while reloading at close range. | The salvage drone uses `arrive` to brake beside the pilot carrying the can or spanner. |

## Saving and testing

Enable [`save-games`](soapbox/save_games/index.html) to store versioned
snapshots. In Alder Bay, choose **Esc → Save town** and then **Continue
town** from the main menu. The save preserves the map, the time left in
the day and the timber timer. The town rebuilds road access from the map.

In Drift Salvage the host saves a checkpoint. Guest equipment returns
to the deck on load. A partial repair must be started again. The manual
save and autosave have separate slots.

Run the rules without a display. Guest tests in Drift Salvage and Night Shift use local ports.

```sh
cargo test -p arena --no-default-features --test rules
cargo test -p salvage --no-default-features --test rules
cargo test -p town --no-default-features --test rules
cargo test -p night-shift --no-default-features
```

To test the boundary between frames and ticks, run the client tests too.
They exercise quick taps, mouse and stick aiming, and a click after closing
a menu without moving the pointer.

```sh
cargo test -p arena --lib controls::tests
cargo test -p town --bin town
cargo test -p night-shift --bin night-shift
```
