# Resource management

Start with a question a player can answer. **Should the crew burn the last
unit of fuel to keep the lights on, or use it to make a repair kit?**

The optional `resources` feature keeps track of what each place holds, what
fits and which actions can finish. Games decide what supplies exist and who
gets first claim on them. Games can [trade supplies](economy.md) by barter
or use credits as another kind of supply.

## A station with two machines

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

A failed operation leaves every input available to the next rule **in the
same tick**. The error tells the game what prevented the operation.

## What goes where

| Game concept | Representation | Example |
| --- | --- | --- |
| Interchangeable units | A `Stockpile<K>` component on the entity that holds them | Fuel in a tank, ammunition in a depot, a team's building materials |
| A particular object | Soapbox [`Item`](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/items.rs) | A dented fuel can with its own condition and holder |
| A container someone can carry | Both components on the same entity | Hand over the can and its remaining fuel goes with it |
| Shared rules and definitions | A game-defined Bevy `Resource` | Recipes, machine speeds, difficulty settings |
| Work in progress | A game component on the machine | Next production tick, power state, priority |

A game can have many independent stores. Each one belongs to an entity.
A single counter such as a fighter's health can stay a simple game component.

A carrier needs a [`Carrier`](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/items.rs) with a unique number.
Put `Item` and `Stockpile` on the can. Passing the can with `Items::give`
changes who holds the entity. Pouring with `Stockpile::transfer` changes the
quantity in each container. Use the first operation when the player hands
over the whole can and the second when they keep it.

## Using a stockpile

Enable `resources` on the `soapbox` dependency. It works without a window,
networking or `items`. The component has no systems to install.

The game supplies a key type that implements `Ord`. Recipes and trades also need `Clone`.
A small enum works for a fixed list of supplies. A game that loads
definitions from files can use stable IDs.
Use whole `u64` units such as rounds, millilitres or watt-hours. The game
chooses the unit for each kind.

```rust
use soapbox::prelude::*;
use Supply::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Supply { Scrap, Fuel, Kit }

fn deliver_and_build() -> Result<(), StockError<Supply>> {
    let mut can = Stockpile::new([(Fuel, 2)])?;
    let mut station = Stockpile::new([(Scrap, 12), (Fuel, 4), (Kit, 2)])?;

    can.add(Fuel, 2)?;
    station.add(Scrap, 3)?;
    can.transfer(&mut station, Fuel, 1)?;
    station.convert(&[(Scrap, 3), (Fuel, 1)], &[(Kit, 1)])?;

    assert_eq!(station.amount(Kit), 1);
    assert_eq!(can.amount(Fuel), 1);
    Ok(())
}
```

| Operation | Contract |
| --- | --- |
| `new(limits)` | Start empty. Each listed kind has its own limit. Reject duplicate definitions. |
| `amount(kind)`, `room(kind)` | Report what is present and what still fits. Both are zero for unlisted kinds. |
| `add(kind, n)`, `take(kind, n)` | Create or consume exactly the requested quantity. |
| `transfer(&mut destination, kind, n)` | Move exactly that much between two stores. The total stays constant. |
| `convert(inputs, outputs)` | Consume and produce several quantities in one store as one operation. |
| `exchange(&mut other, give, receive)` | Swap supplies between two stores. Both sides must be able to complete the trade. |

On failure the stock stays unchanged. For a trade, `ExchangeError::Caller`
or `ExchangeError::Other` identifies the stockpile that failed and wraps its
`StockError<K>`. Other operations return the stock error directly. Match it
to explain what the player needs.

```rust
match station.convert(&[(Scrap, 3), (Fuel, 1)], &[(Kit, 1)]) {
    Ok(()) => println!("Made a kit"),
    Err(StockError::Shortage { kind, needed, available }) => {
        println!("Need {needed} {kind:?}, have {available}");
    }
    Err(error) => println!("{error}"),
}
```

- `Duplicate` reports a second limit for the same kind. `Unsupported` reports
  a write to an unlisted kind, even a write of zero.
- Recipes sum repeated entries on each side. All inputs must be available
  up front. `NoRoom` reports space left after consumption, so inputs can
  free space for outputs of the same kind. `Overflow` reports a total
  exceeding `u64::MAX`.
- To pour as much as possible, transfer the minimum of the request, the
  source amount and the destination's room. Use two distinct entities.

## Declare fixed recipes and trades

Use the supply enum above. Each left side lists what the caller spends.
The right side lists what the caller makes or receives.

```rust
recipes! { Supply { REPAIR: [Scrap => 3, Fuel => 1] => [Kit => 1] } }
trades! { Supply { REFUEL: [Scrap => 2] => [Fuel => 1] } }

struct Workshop { powered: bool }

impl CraftingStation<Supply> for Workshop {
    type Batch = StaticRecipe<Supply>;
    fn recipes(&self) -> &[Self::Batch] { &[REPAIR] }
    fn allows(&self, _: &Self::Batch) -> bool { self.powered }
}
```

Use `workshop.craftable(&station)` to list each available recipe with its
original index. A player may choose after the power goes out. Call
`workshop.craft_at(index, &mut station)` to recheck the station, ingredients
and output space. An error leaves the supplies intact. Keep indices stable.
Drift Salvage checks the pilot still holds the spanner on the final tick.

For the trade, use `station.can_trade(&other, &REFUEL)` to preview and
`station.trade(&mut other, &REFUEL)` to commit. You can also construct
`StaticRecipe` and `StaticTradeOffer` directly, or implement `Recipe` and
`TradeOffer` when the quantities change at runtime.

## Running the station

**Game rules.** In `FixedUpdate`, apply deliveries first. On production ticks,
read the crew's priority and try the two operations in that order in one
system. The generator calls `take(Fuel, 1)`. The workshop calls `convert`.
Try the second operation even when the first fails. Use the game's tick rate
for the interval. A blocked workshop retries on its next scheduled cycle.
Keep lighting effects and sounds in presentation code. Play a [cue](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/cues.rs)
once when a kit is made.

**Online play.** Run those rules with `.run_if(in_charge)` when multiplayer
is enabled. A guest can request a delivery or a priority change. Resolve the
sender through [`FromPlayer`](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/multiplayer/messages.rs),
verify their access to the station and can, and check quantities on the copy
in charge. A priority change is a request to set a value, so repeating it
has the same effect. For transfers, reject repeated order IDs per sender.

**Replication.** With `multiplayer`, derive Serde's `Serialize` and
`Deserialize` for the supply type. Soapbox implements them for the stockpile.
Register the concrete type on every copy, including dedicated servers.

```rust
replicate!(app; Stockpile<Supply>);
```

Spawn the station on the copy in charge with
`Replicate::to_clients(NetworkTarget::All)` to share its contents. Register
and replicate the priority component too. A late joiner sees the current
quantities and priority without replaying old cues. See the
[multiplayer example](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/multiplayer/mod.rs) for setup.

**Lifetime.** Stock belongs to its container. A dropped can keeps its fuel.
Use `commands.spawn_playing(station)` for a station that starts fresh each match.
If supplies should survive a player's departure, store them on the team or
move them before removing the player. The library should never infer an
owner from a reused player slot.

## Try the station rules

The [playtests](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/tests/resources.rs) run the three cases
above. With `items` they also check a handoff and a drop. With `direct-connect`
a guest requests a transfer and a third player joins after it completes.

```sh
cargo test -p soapbox --no-default-features --features resources,playtest --test resources
cargo test -p soapbox --no-default-features --features resources,playtest,items,direct-connect --test resources
```

## Where to go after the station

| Next game requirement | Design question to answer first |
| --- | --- |
| A repair takes ten seconds | Are materials consumed at the start, reserved until completion or returned on cancellation? |
| Pumps feed several tanks | How should scarce flow be split, and can incoming fuel leave again in the same tick? |
| A factory runs unattended | Which blocked inputs, full outputs and production rates should the player see? |
| A trader offers a price for ten seconds | Should the station reserve stock or let the first buyer claim it? |
