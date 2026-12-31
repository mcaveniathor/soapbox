# Build Relay

A run starts in the middle. Reach the right gate, then the left, and keep
alternating. Reaching the same gate twice in a row earns nothing. Each player
has their own count.

```text
  -7       -5                   0                   +5       +7
   |        |                   ■  ────────────────► |        |
   |        | ◄───────────────────────────────────── |        |
 edge    left gate           start              right gate  edge
```

## Give the rules enough information

We could store a count and a flag saying which gate is next. They could
disagree after a reset. Instead, even counts mean right and odd counts mean
left. The rule and the scoreboard both call `Runs::target`.

Replace **`src/rules.rs`** with this file. Keep the starter's controls,
main program and server. They still need the constants and `Steer`.

```rust
{{#include relay/rules.rs}}
```

Read the plugin from the top down.

1. Each copy registers the same components. The player can predict
   `Place`. Only the copy in charge writes `Runs`. For a remote runner,
   `Ease` describes how to draw positions between two updates.
2. `PlayerEnters` gives each player their own runner. Slots start at zero,
   so eight players fit between heights −3.5 and 3.5. The slot only picks
   a starting lane. Players can steer across lanes.
3. Each tick, `walk` rejects non-finite input and limits the length of the
   direction. A diagonal and a straight line have the same top speed.
4. The chain puts scoring after movement. Multiplying by the target's sign
   turns both directions into the same comparison. Incrementing the count
   immediately moves the target to the other end.
5. `Crossed` is a moment. A friend joining later needs the total, which
   is why `Runs` travels separately.

The starter's old scene still imports `Piece`. You can check the rules alone
before replacing the scene.

```sh
cargo test --no-default-features --test rules
```

## Draw the track

Replace **`src/scene.rs`** with this file. If you picked a different project
name, change the `relay::rules` import to your crate name.

```rust
{{#include relay/scene.rs}}
```

The gold square is yours. A white square belongs to another player.
A single camera covers both gates even in a narrow window. The gates and
label belong to the match, so they disappear together on the way back to
the menu. The label waits for your runner's score to arrive.

Run `cargo run`. The main menu now shows the new title.

![The Relay menu with Play selected, followed by Play online, Settings and Quit](relay/menu.png)

Choose **Play** and hold right. The label should change
to **Runs 1    Go left** and stay there even with the key held down.
Go left past the second stripe for **Runs 2**. Leave the match and play
again. You should see one label and a fresh count of zero.

![The gold runner beyond the right gate. The score reads Runs 1, Go left.](relay/crossing.png)

The log observer is a place to add [feedback](feedback.md). First,
[pin down exactly when a point is earned](test-relay.md).
