# Economy proposal

Start with [resource management](resources.md). This document keeps the
wallet design as a possible follow-up. First try representing credits as a
kind of supply and selling a kit through a two-way exchange. A dedicated
wallet earns its place if games need money-specific rules beyond those
operations. The API and implementation steps below are conditional on that
decision.

## What should a game be able to do?

Two players each earn 10 credits for bringing salvage home. A station has one
repair kit left, for 7 credits. Both players ask for it on the same tick.
Whoever gets the kit has 3 credits left. The other still has 10. If the first
player has no room, the second can buy it. If neither has room, the kit stays
on the shelf and both keep their money.

Use that example to test the first trade. It exercises rewards, spending,
scarce goods and multiplayer without committing every game to the same kind
of shop.

| Direction | What a game could do | Where to start |
| --- | --- | --- |
| Production and markets | Turn ore into parts, ship them between stations, change prices as stock falls | Start with stockpiles and conversions. Let the game set prices |
| Match economy | Pay bounties, pool team funds, buy repairs, trade a carried item | Try barter, then credits, then evaluate a dedicated wallet |
| Account progression | Earn credits across matches and buy permanent unlocks | Design a separate service operation for granting and spending, with durable receipts |

Trading a particular object has a useful boundary already. [Items](../crates/soapbox/src/items.rs)
decides whether something can change hands. The economy can decide whether
money can change hands. The game decides whether the exchange is allowed.

## If games need a dedicated wallet

Add an opt-in `economy = []` feature. A local game can use it without
networking, a window, physics, Steam or a service. With `multiplayer`, register
`Wallet` for replication. A game that also enables `items` can sell a carried
object. Keep the two features independent by letting the game supply the
delivery step.

Use a Bevy component with a private `u64` balance in the smallest unit the
game spends. One currency per game is enough for the first example. A player,
team, merchant or town can hold a wallet. An ordinary query gives rules mutable
access and lets a HUD read the balance.

| Proposed call | Effect |
| --- | --- |
| `Wallet::new(10)`, `wallet.balance()` | Set the opening amount and read the current amount |
| `wallet.credit(5)` | Create a reward if it fits |
| `wallet.spend(2)` | Remove money for a fee or upgrade |
| `wallet.transfer(&mut other, 2)` | Move money between two distinct wallets |
| `wallet.spend_if(7, deliver)` | Charge only if delivery succeeds |
| `wallet.transfer_if(&mut seller, 7, deliver)` | Pay a seller only if delivery succeeds |

Return `Result<(), PaymentError>` from changes. Distinguish insufficient
funds, overflow and failed delivery. Check both resulting balances before
calling `deliver`. Call it once, then write the balances only if it returns
`true`. A zero price still requires delivery. Reject a missing wallet or a
self-trade when resolving the entities, before calling these methods.

### Selling the last kit

The game looks up an active offer, verifies reach and resolves the buyer and
kit on the copy in charge. At that point the rule can be as short as this.

```rust
wallet.spend_if(price, || items.take(buyer.number, kit))?;
// Retire the offer now, so dropping the kit can't put it back on sale.
offer.sold = true;
```

Use `transfer_if` if a shop keeps the proceeds. For a sale between players,
also check the seller still holds the agreed item in their hands and use
`items.give(seller.number, buyer.number)` for delivery.

The callback must finish immediately and leave things unchanged on failure.
`Items::take` and `Items::give` have that property. Queuing a spawn with
`Commands` gives no such guarantee. The wallet cannot undo arbitrary changes
to the world. Keep multi-item baskets and trades that wait for confirmation
out of the first version.

## Playing together

1. **Create the wallet.** For a public balance that survives respawns, insert
   it on the [`Player`](../crates/soapbox/src/multiplayer/players.rs) in
   `PlayerEnters`. Remove it on leaving `Screen::Playing`, since the player
   can stay in the lobby. A disconnected player's wallet goes away with the
   entity. A reused slot inherits nothing. For a shared fund, use
   `commands.spawn_playing(team)` so the team goes away when the match ends.
2. **Ask to buy.** Use a game-defined [player message](../crates/soapbox/src/multiplayer/messages.rs)
   carrying an offer ID and revision. Resolve the buyer from `FromPlayer.player`
   and look up the current price, stock and permissions on the host or server.
   Reject stale offers so a price change never silently charges more.
3. **Settle in order.** Run rewards and then purchases in `FixedUpdate` with
   `.run_if(in_charge)` when multiplayer is enabled. Process requests one at
   a time. The first valid request wins. If a game needs a different tie-break,
   it orders requests before settlement. A sold offer stays closed even if a
   request is repeated. For repeatable purchases, give each intended order a
   sequence number and ignore duplicates per buyer for the match.
4. **Show the result.** Replicate the current balance without prediction.
   The example uses public balances because Soapbox sends `Player` to everyone.
   Keep a private balance on a separate entity sent only to its owner. Use
   `To::Player` for a private refusal and [`play_cue`](../crates/soapbox/src/cues.rs)
   for a public effect after success. Late arrivals see the current state
   without replaying old sales.

The game owns opening grants, rewards, prices, access rules, restocking and
the interface. Keep account balances separate. Today's [service profile](../crates/soapbox/src/service/profile.rs)
reports stats and checks unlock thresholds. Spending across sessions would
require the service to check and record a purchase once, even across retries
and simultaneous sessions. A signed snapshot alone cannot do that.

## Implementation order

1. **Wallet and arithmetic.** Add the feature in `crates/soapbox/Cargo.toml`,
   implement `src/economy.rs` under that crate, and expose the module, common
   types and feature table row in `src/lib.rs`. Document the delivery contract.
   Unit-test exact spending, zero prices, insufficient funds, overflow on either
   credit or transfer, conservation on transfers and callback invocation counts.
2. **A playable rule without a window.** Add `crates/soapbox/tests/economy.rs`
   with `Playtest`. Earn credits and spend them on a repair without items.
   With `items`, run the last-kit scenario through the actual purchase rule in
   both request orders. Check balances, ownership, offer state and failed
   delivery with full hands. Include a seller at the balance limit.
3. **Online play.** With `economy` and `multiplayer`, derive serialization for
   `Wallet` and register `app.component::<Wallet>().replicate()` after multiplayer
   in both `Game::build` and `no_window` in `src/game.rs`. Keep registration
   identical on all copies. In `Playtest::online`, send a real guest request.
   Verify the correct buyer pays once, a stale request fails and a late joiner
   sees the outcome. Use `until` for network convergence. Check reset and slot reuse.
4. **Make it easy to adopt.** Add the feature row and a short example to
   `README.md`. Add the feature and combinations below to `tools/check.sh`.
   Keep Arena's victory points independent of spendable money. A game should
   be able to adopt the module without changing how it scores a win.

### Checks for the implementation

```sh
cargo fmt --check
cargo clippy -p soapbox --all-targets --no-default-features -- -D warnings
cargo clippy -p soapbox --all-targets --no-default-features --features economy -- -D warnings
cargo test -p soapbox --no-default-features --features economy --lib economy
cargo test -p soapbox --no-default-features --features playtest,economy --test economy
cargo test -p soapbox --no-default-features --features playtest,economy,items --test economy
cargo test -p soapbox --no-default-features --features playtest,economy,items,direct-connect --test economy
tools/check.sh quick
tools/docs.sh
```

## What to try next

Use the same station to find out which additions would earn a place in the
library. Each experiment can start in game code.

- **A shop that can run out of money.** Give the station 20 credits. Have
  it buy salvage for 5 and sell kits for 7. Its fifth salvage purchase must
  fail until someone buys a kit. This exercises a closed economy using just
  transfers. The total across the station and players should stay constant.
- **A workshop.** Sell the kits made in the [station example](resources.md).
  Check that a sale frees shelf space for the next production cycle.
- **Prices that change.** Charge 7 while two or more kits remain and 10 for
  the last one. Give each price change a new offer revision. Test that the
  buyer who saw 7 must accept 10 before paying. A fixed price and a changing
  price can share the same payment code.
- **More than one currency.** Try a game that earns both gold and faction
  tokens. If they must never mix, compare typed wallets with a game-defined
  currency enum. A purchase requiring both would need all costs checked before
  delivery. Two calls to `spend` can leave the buyer half charged.
