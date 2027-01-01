# Trading supplies

Enable [`resources`](resources.md) to trade between two stockpiles. The
caller gives the first list and receives the second. With `exchange`, if
either side lacks supplies or space, both keep everything they had. Two
separate transfers can leave a half-finished trade.

```rust
use soapbox::prelude::*;
use Supply::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Supply { Credit, Kit, Scrap, Fuel }

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut crew = Stockpile::new([(Scrap, 3), (Kit, 2), (Credit, 10)])?;
    let mut station = Stockpile::new([(Scrap, 12), (Kit, 2), (Fuel, 4), (Credit, 20)])?;
    crew.add(Scrap, 3)?;
    crew.add(Credit, 10)?;
    station.add(Kit, 2)?;
    station.add(Fuel, 1)?;

    crew.exchange(&mut station, &[(Scrap, 3)], &[(Kit, 1)])?;
    station.convert(&[(Scrap, 3), (Fuel, 1)], &[(Kit, 1)])?;
    crew.exchange(&mut station, &[(Credit, 7)], &[(Kit, 1)])?;

    assert_eq!((crew.amount(Kit), crew.amount(Credit)), (2, 3));
    assert_eq!((station.amount(Kit), station.amount(Credit)), (1, 7));
    Ok(())
}
```

## The station's first trade

The [workshop](resources.md) holds two kits, one fuel and no scrap. Its kit
shelf is full. A crew offers three scrap for one kit. If the station accepts,
the crew gets a kit and the workshop has both the materials and the space to
make another one on its next cycle.

The crew pays seven credits for the next kit. The sale still frees shelf space,
but the workshop has to find scrap elsewhere. A station that buys scrap can
run out of credits. These choices give the game different economies with the
same exchange rule.

| What the game wants | What works today |
| --- | --- |
| Issue a bounty | `crew.add(Credit, 10)` creates credits up to the limit |
| Charge a fee that leaves circulation | `crew.take(Credit, 2)` removes credits |
| Pay the crew from a finite treasury | `treasury.transfer(&mut crew, Credit, 10)` moves existing credits |
| Craft a kit | `station.convert(&[(Scrap, 3), (Fuel, 1)], &[(Kit, 1)])` changes one stockpile |
| Sell a kit from finite stock | `crew.exchange(&mut station, &[(Credit, 7)], &[(Kit, 1)])` settles both sides together |

Only the first two rows change the total number of credits. A game that
wants a fixed money supply can fund the station once and pay every reward
from its treasury.

## When a trade fails

Two calls to `transfer` can fail halfway through a sale. If payment succeeds
and the buyer's shelf is full, the seller keeps both the money and the kit.
Use one [`exchange`](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/resources.rs) for the whole sale.

Both stockpiles must accept every listed kind, including entries of zero.
For a gift, pass an empty list on one side. Repeated entries add up, and
each side must have everything it offers before receiving anything. Giving
up scrap frees room for scrap only.

The caller is checked first. For `crew.exchange(&mut station, price, goods)`,
`ExchangeError::Caller` reports a problem with the crew's stock and
`ExchangeError::Other` reports a problem at the station. Both contain a
`StockError`. For example, these two errors let the game explain who ran
out of space.

```rust
match crew.exchange(&mut station, &[(Credit, 7)], &[(Kit, 1)]) {
    Ok(()) => println!("Bought a kit"),
    Err(ExchangeError::Caller(StockError::NoRoom { .. })) => println!("Your pack is full"),
    Err(ExchangeError::Other(StockError::NoRoom { .. })) => println!("The till is full"),
    Err(error) => println!("{error}"),
}
```

The operation changes the two stockpiles immediately. It does not reserve
supplies for a future tick, deliver a unique item or change a third store.
In Bevy, borrow two distinct entities before calling it.

## The last kit in a match

Two buyers each have ten credits. The station has one kit, an empty till
and room for seven credits. Both buyers ask for the kit on the same tick.
The price is seven. These are the acceptance cases in request order.

| Starting condition | First buyer pays | Second buyer pays | Station ends with |
| --- | ---: | ---: | --- |
| Both have room | 7 | 0 | 7 credits, 0 kits |
| Only the second has room | 0 | 7 | 7 credits, 0 kits |
| Neither has room | 0 | 0 | 0 credits, 1 kit |
| The till can only hold six credits | 0 | 0 | 0 credits, 1 kit |

The game owns prices, permissions, production order and how to break ties.
For this station, run deliveries, production and then purchases in
`FixedUpdate`. A sale frees space for the next production cycle. The first
valid request wins. The game can order requests explicitly if arrival order
would give a player an advantage.

### Online play

- Send an offer ID, revision and order number through a
  [player message](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/multiplayer/messages.rs). Resolve
  the buyer from `FromPlayer.player`. Look up the price and goods on the copy
  in charge and check access, range and stock there.
- Process requests with `.run_if(in_charge)`. Remember processed order numbers
  per player for the match, including rejected orders. Retrying an order
  after a restock must never turn an earlier refusal into a purchase.
- Change the offer revision when the terms change. If the last kit costs ten
  instead of seven, decline an order quoting the old revision. Let the player
  accept the new price.
- Register `replicate!(app; Stockpile<Supply>)` on every copy.
  The [resource playtest](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/tests/resources.rs) shows a guest
  request and a late arrival. Keep stock authoritative. Send private results
  with `To::Player` and use [cues](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/cues.rs) for public
  effects after success. A late joiner needs current counts and offers.
- Replication visibility applies to the whole stockpile. For a public shelf
  and a private till, use separate entities. That sale touches more than two
  stores and falls outside this first operation.

## Run the examples

The [unit tests](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/resources.rs) check conservation,
limits and failed exchanges. The [station playtests](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/tests/resources.rs)
run the last-kit cases in both request orders, restock after barter and
pay for salvage from a finite till. The online test checks that a guest
pays once and a late arrival sees the result.

```sh
cargo test -p soapbox --no-default-features --features resources --lib resources
cargo test -p soapbox --no-default-features --features resources,playtest --test resources
cargo test -p soapbox --no-default-features --features resources,playtest,direct-connect --test resources
```

## When to add an economy module

Consider a separate feature when two games need the same rules for offers,
reservations or trade confirmation. Keep the following cases distinct.

- **Unique items.** A particular tool with wear belongs to
  [`Items`](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/items.rs). A sale must check payment
  and the actual handoff together. A failed `Items::give` must leave the
  buyer's money intact. Counting a kit and handing over a unique object
  are different operations.
- **Private or restricted funds.** Try a separate stockpile with its own
  visibility first. A wallet becomes useful if games need spending limits,
  holds or a payment history across several kinds of purchase.
- **Persistent accounts.** The [service profile](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/src/service/profile.rs)
  reports stats and unlocks. Spending across matches would require a service
  that records the charge and grant together and returns the same result
  across retries. Keep that work separate from match simulation.
