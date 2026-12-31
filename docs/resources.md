# Resource management proposal

Start with a question a player can answer. **Should the crew burn the last
unit of fuel to keep the lights on, or use it to make a repair kit?**

The proposed `resources` feature keeps track of what each place holds, what
fits and which actions can finish. Games decide what supplies exist and who
gets first claim on them. This gives the [economy proposal](economy.md) a
foundation that also works in games without money.

## First playable example

A crew brings scrap and fuel back to a station. The station holds up to 12
scrap, 4 fuel and 2 repair kits. Once per second its generator can burn 1 fuel
for a second of light. The workshop can turn 3 scrap and 1 fuel into 1 kit.
Players can change which machine gets first use of the fuel.

Run these cases at a tick when both machines are due. Each row starts with
3 scrap and 1 fuel in storage.

| Kits before | First choice | What happens | Scrap, fuel, kits after |
| --- | --- | --- | --- |
| 0 | Lights | The generator runs. The workshop lacks fuel. | 3, 0, 0 |
| 0 | Repairs | The workshop makes a kit. The lights go out. | 0, 0, 1 |
| 2 | Repairs | The shelf is full. The generator can still run. | 3, 0, 2 |

The third case is the reason to put this in Soapbox. A failed operation must
leave every input available to the next rule **in the same tick**. The game
can explain the bottleneck to the player without guessing what went wrong.

## What goes where

| Game concept | Representation | Example |
| --- | --- | --- |
| Interchangeable units | A `Stockpile<K>` component on the entity that holds them | Fuel in a tank, ammunition in a depot, a team's building materials |
| A particular object | Soapbox [`Item`](../crates/soapbox/src/items.rs) | A dented fuel can with its own condition and holder |
| A container someone can carry | Both components on the same entity | Hand over the can and its remaining fuel goes with it |
| Shared rules and definitions | A game-defined Bevy `Resource` | Recipes, machine speeds, difficulty settings |
| Work in progress | A game component on the machine | Next production tick, power state, priority |

Use `Stockpile` in the prelude so Bevy's `Resource` keeps its usual meaning.
An ordinary component also gives a game many independent stores without a
global registry. A single counter such as a fighter's health can stay a simple
game component.

## Proposed API

The game supplies an ordered key type. A small enum works for a fixed list
of supplies. A game that loads definitions from files can use stable IDs.
Use whole `u64` units such as rounds, millilitres or watt-hours. The game
chooses the unit for each kind.

```rust
use Supply::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Supply { Scrap, Fuel, Kit }

let mut can = Stockpile::new([(Fuel, 2)])?;
let mut station = Stockpile::new([(Scrap, 12), (Fuel, 4), (Kit, 2)])?;

can.add(Fuel, 2)?;
station.add(Scrap, 3)?;
can.transfer(&mut station, Fuel, 1)?;
station.convert(&[(Scrap, 3), (Fuel, 1)], &[(Kit, 1)])?;

assert_eq!(station.amount(Kit), 1);
assert_eq!(can.amount(Fuel), 1);
```

| Operation | Contract |
| --- | --- |
| `new(limits)` | Start empty. Each listed kind has its own limit. Reject duplicate definitions. |
| `amount(kind)`, `room(kind)` | Report what is present and what still fits. Both are zero for unlisted kinds. |
| `add(kind, n)`, `take(kind, n)` | Create or consume exactly the requested quantity. |
| `transfer(&mut destination, kind, n)` | Move exactly that much between two stores. The total stays constant. |
| `convert(inputs, outputs)` | Consume and produce several quantities in one store as one operation. |

All changes return a result. A `StockError<K>` should identify a rejected
kind, a shortage, insufficient room or arithmetic overflow. Include amounts
where useful so a game can say “needs 3 scrap, have 2”. Keep the counts
private. An ordered map is a simple first implementation.

- Check every change before writing any count. For a recipe, sum repeated
  entries on each side with checked arithmetic. Require all inputs up front,
  then check capacity after consumption. A recipe cannot supply its own inputs.
- Reject unsupported kinds on writes. Zero units of a supported kind are a
  no-op. Resolve two distinct entities before transferring between them.
- A game that wants to pour as much as possible can explicitly move the
  minimum of the request, the source amount and the destination's room.
  Exact transfers keep a request for three units from silently moving two.
- Keep different kinds in separate compartments initially. A cargo hold
  with one shared weight limit would need weights and a check of the final
  combined load. Add that rule when a game needs it.

## Running the station

**Game rules.** In `FixedUpdate`, apply deliveries first. On production ticks,
read the crew's priority and try the two operations in that order in one
system. The generator calls `take(Fuel, 1)`. The workshop calls `convert`.
Try the second operation even when the first fails. Use the game's tick rate
for the interval. A blocked workshop retries on its next scheduled cycle.
Keep lighting effects and sounds in presentation code. Play a [cue](../crates/soapbox/src/cues.rs)
once when a kit is made.

**Online play.** Run those rules with `.run_if(in_charge)` when multiplayer
is enabled. A guest can request a delivery or a priority change. Resolve the
sender through [`FromPlayer`](../crates/soapbox/src/multiplayer/messages.rs),
verify their access to the station and can, and check quantities on the copy
in charge. A priority change is a request to set a value, so repeating it
has the same effect. For transfers, reject repeated order IDs per sender.

**Replication.** Follow the [multiplayer component example](../crates/soapbox/src/multiplayer/mod.rs).
With multiplayer, provide serialization for `Stockpile<K>` when the key supports
it. The game registers `app.component::<Stockpile<Supply>>().replicate()` in
its shared rules plugin on every copy. The game knows the concrete key type.
Soapbox needs no central registration or background system for this design.
Send public station stock and priority to all players, without prediction.
A late joiner sees current quantities and machine state without old cues.

**Lifetime.** Stock belongs to its container. A dropped can keeps its fuel.
Use `commands.spawn_playing(station)` for a station that starts fresh each match.
If supplies should survive a player's departure, store them on the team or
move them before removing the player. The library should never infer an
owner from a reused player slot.

## Implementation and acceptance

1. **Quantities and transfers.** Add `resources = []` in
   `crates/soapbox/Cargo.toml`, `src/resources.rs` in that crate, and the
   conditional module, prelude exports and feature row in `src/lib.rs`.
   Test exact limits, empty sources, rejected kinds, overflow and conservation.
   A rejected transfer must leave both stores unchanged.
2. **Production and scarcity.** Add `convert` and test repeated inputs,
   overlapping inputs and outputs, and a full output compartment. In
   `crates/soapbox/tests/resources.rs`, use [`Playtest`](../crates/soapbox/src/playtest.rs)
   to run the three station cases above through real rules. Also deliver fuel
   on a production tick and verify that an idle tick consumes nothing.
3. **Carrying and sharing.** With `items`, pass a partly filled can between
   players and drop it. With `direct-connect`, use `Playtest::online` to send
   a guest request, reject an unauthorized transfer, and verify the host,
   guest and late joiner agree. Use `until` for network convergence.
4. **Adoption.** Document the station in the module and add a feature row to
   `README.md`. Add the isolated feature and combinations to `tools/check.sh`.
   Keep the default feature set unchanged.

Planned implementation checks

```sh
cargo fmt --check
cargo clippy -p soapbox --all-targets --no-default-features -- -D warnings
cargo clippy -p soapbox --all-targets --no-default-features --features resources -- -D warnings
cargo test -p soapbox --no-default-features --features resources --lib resources
cargo test -p soapbox --no-default-features --features resources,playtest --test resources
cargo test -p soapbox --no-default-features --features resources,playtest,items --test resources
cargo test -p soapbox --no-default-features --features resources,playtest,items,direct-connect --test resources
tools/check.sh quick
tools/docs.sh
```

## Where to go after the station

| Next game requirement | Design question to answer first |
| --- | --- |
| A repair takes ten seconds | Are materials consumed at the start, reserved until completion or returned on cancellation? |
| Pumps feed several tanks | How should scarce flow be split, and can incoming fuel leave again in the same tick? |
| A factory runs unattended | Which blocked inputs, full outputs and production rates should the player see? |
| A trader exchanges fuel for scrap or credits | Can both stores accept the complete swap, including capacity freed by what each side gives up? |

Try barter before introducing a wallet. A two-store exchange must check both
sides and commit together. Two sequential transfers can leave one side unpaid.
Once that works, credits can be another resource kind. Add a separate wallet
only if money needs distinct rules such as private balances or a payment history.
