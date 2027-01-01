# Carrying items

A player drops a dented fuel can and someone else picks it up. The dent and
the two units of fuel should follow the can. Model the can as one entity
with an `Item`, a game-defined condition and a [stockpile](resources.md).
Moving the entire can changes only its holder. Pouring it changes two
quantities.

## Give a character hands

Enable `items`. It brings in `multiplayer` and works during local play too.
Add a `Carrier` on the copy in charge. For example, in a `PlayerEnters`
observer, add this component to the bundle for the player's character.

```rust
Carrier { number: enters.player.slot, places: 3 }
```

The number identifies one carrier in the match. Give non-player carriers
distinct numbers too. Place zero is `HANDS`. Three places give this player
two spare slots. Mark a bulky object with `Item { bulky: true, ..default() }`
to keep it out of those slots.

Spawn the can independently of the character so it can outlive its holder.
Give it `Item::default()` and, online, `Replicate::to_clients(NetworkTarget::All)`.
Soapbox registers `Item`. Register your own shared data, including the
concrete stockpile type, in the rules plugin.

## Resolve the request once

On the authority, check the sender, distance and permission to use the
object. Then use the `Items` system parameter in `FixedUpdate`. Let the
operation's result decide whether to play a cue.

| Call | Result |
| --- | --- |
| `items.take(by, can)` | Takes an unheld can if the carrier can free their hands |
| `items.swap(by, 1)` | Swaps the first spare slot with the hands if allowed |
| `items.give(by, other)` | Hands the object to the other carrier if they can accept it |
| `items.put_down(by)` | Returns the released entity, if any |
| `items.drop_all(by)` | Releases everything, useful when the character falls |

A take changes the item immediately. Two people reaching for the same
can in one tick can't both succeed. If the order matters, decide how to
order valid requests before calling `take`. When a carrier disappears,
Soapbox frees their items. The game decides where they land and when to
turn their ground colliders back on.

## Make the failure visible

Try a handoff to a player already holding a bulky crate. Even with a free
belt slot the crate cannot move out of their hands. Check that `give`
returns false, the sender keeps the can, the receiver keeps the crate and
no delivery sound plays. Then put down the crate and try again.

The [item tests](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/tests/items.rs)
exercise carrying and contention. For a can that still contains fuel after a
handoff, run the resource cases with `items` active as well.

```sh
cargo test -p soapbox --no-default-features --features playtest,items --test items
cargo test -p soapbox --no-default-features --features playtest,resources,items --test resources
```
