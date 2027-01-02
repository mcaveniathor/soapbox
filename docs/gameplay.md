# Gameplay in five games

Use a checkout of the workspace for these examples.

Pick a game by the rule you want to try. Run the command from the workspace
root and choose **Play**.

| Game | Run | Try this |
| --- | --- | --- |
| [Arena](https://github.com/mcaveniathor/soapbox/tree/v0.4.0/examples/arena) | `cargo run -p arena` | Pick up a cyan carbine, shoot, reload and switch weapons halfway through. |
| [Drift Salvage](https://github.com/mcaveniathor/soapbox/tree/v0.4.0/examples/salvage) | `cargo run -p salvage` | Start a repair and pass the spanner to another pilot. Check the crew still has the supplies. |
| [Alder Bay](https://github.com/mcaveniathor/soapbox/tree/v0.4.0/examples/town) | `cargo run -p town` | Extend the long road one tile to the right. Build a cottage above it, remove the road and watch the bed count. |
| [Night Shift](https://github.com/mcaveniathor/soapbox/tree/v0.4.0/examples/night-shift) | `cargo run -p night-shift` | Whistle behind a wall and watch a guard investigate. Sneak back through an open door. |

The fifth game, [Summit Supply](inventory.md), combines exact orders,
crafting, trading and guild rewards. Run `cargo run -p outfitter`.

The [gameplay module](soapbox/gameplay/index.html) works without a window.
Implement a trait on the type that already holds the state. Each game
chooses which systems run the rule and where to store the result.

## Try a different Arena mode

Set the mode on the host. Guests learn it from the replicated round.
Ranked games and the default mode use the usual takedown scoring.

| Run | Objective |
| --- | --- |
| `ARENA_MODE=domination cargo run -p arena` | Hold the center square alone for 96 ticks to capture it. Stay for one point per second. First to ten wins. |
| `ARENA_MODE=survival cargo run -p arena` | Move out of the red squares before impact. Survive six waves together. A single knockout ends the round. |

Call `CapturePoint::advance` once per fixed tick with a side and a rate
for every eligible occupant. Arena gives each player a separate side.
Use a team ID instead to let teammates add their rates. Opposing sides
freeze progress. The game awards points separately from ownership.

For waves, pass the number of active dangers to `Encounter::advance`.
When it returns a budget, spawn that wave once. Arena spends the budget
on warning squares around each fighter. A cleared wave starts the break.

## From a press to a reload

In [Arena's controls](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/examples/arena/src/controls.rs),
`bevy_enhanced_input` handles bindings and decides when an action starts.
A rendered frame can contain zero fixed ticks or several. After enhanced
input applies the frame's actions, `remember_presses` keeps each start
until `steer` writes the next fixed input. Opening a menu clears pending
presses. A held trigger continues to request shots on later ticks.

The [weapon rules](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/examples/arena/src/rules.rs)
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

[Alder Bay's rules](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/examples/town/src/lib.rs)
use `Requirement` for the site, road access and funds, in that order.
`Town::check` returns the first failure for the pointer hint. `Town::build`
checks the same plan again when it reaches the front of the queue.
Roads go down immediately. Buildings reserve their site and materials in a
`ProductionQueue`. The **Pause** button lets you plan while work stops.
Each building takes 64 simulation steps. Clear a reserved site to refund
the job. The queue survives a save, including work already done.

For a factory, put a recipe ID in each job. Spend the inputs when accepting
the job. Pass a capacity check to `advance` and add the returned output
immediately. A full destination leaves the finished job at the front.
On cancellation, use the returned ID to refund the reserved inputs.

`Calendar::tick` advances the day after 320 steps. Fast speed runs three
steps per tick. Seasons last seven days. The autumn fair on day 15 and
every 28 days thereafter pays five coins per connected market.

[Drift Salvage](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/examples/salvage/src/lib.rs)
has the same problem with two players. The client uses
[`Interactions`](soapbox/interactions/index.html) to offer an action.
The host resolves the sender's pilot, repeats the search and checks reach,
supplies and the spanner throughout the repair. A handoff on the final
tick cancels the work before the recipe consumes the fuel and patch.
Each nearby pilot contributes one unit of work per tick via `contribute`.

Fly below the wrecks and stay near the lower edge. The leak builds up
`Exposure` and drains the suit's air (`Need`). Frost halves thrust after
a second. Empty air reduces thrust to a quarter. Fly up to recover.

## What a guard can see and hear

In [Night Shift](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/examples/night-shift/src/security.rs),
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

Each observer keeps a `Threat` table. Visible runners gain threat while
old threat decays. Only visible candidates can be selected. A stable slot
breaks ties. For shots and rescues, `nearest_visible` tests range and cover.

Press Use beside a downed runner. The host advances a `Channel` for 32 ticks
while both stay in reach and sight. Completion calls `HitPoints::revive`.
Load both bags and gather the crew in the bay for 64 uninterrupted ticks
to finish `Extraction`. The optional quiet contract is a `Quest`. An alarm
branches to a loud escape, a wipe fails it, and a quiet escape pays a
one-time $5,000 bonus.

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
