# Test a run

What happens if the player holds right for three seconds? A rule that checks
only whether the runner is beyond a gate could award points every tick.
A final score alone could also hide a one-tick delay.

Relay moves at four metres per second and uses the default 64 ticks per
second. That's exactly 1/16 metre per tick. From zero the runner reaches
the gate at five metres on tick 80. Check **both sides of the boundary**.

Append the following to **`tests/rules.rs`**. Keep the imports, `play()`
helper and both tests the starter supplied. They already check movement and
invalid input.

```rust
{{#include relay/tests.rs}}
```

Run the first test on its own, then all four.

```sh
cargo test --no-default-features --test rules staying_beyond
cargo test --no-default-features --test rules
```

The first test holds right past the gate until the runner stops at +7.
The return trip to −5 takes 12 metres, hence 192 ticks. There are no
physics contacts here and each step is exactly representable. For a ball
bouncing off a wall, check a range of positions instead.

The second test opens local network sockets. Only the guest steers.
`online.until` advances both copies together and waits for the score to
arrive. Holding right cannot score a second time, so the assertion remains
true even if the guest receives the update several frames later.

## Try breaking the rule

Temporarily change `>= GATE` to `> GATE`. Run the first test again.
The assertion at tick 80 should report zero. Put the equality back and
rerun the tests. You've checked that the test distinguishes touching a gate
from moving past it.

These tests say nothing about remapping a key or seeing the correct square.
[Play a match](match.md) to check that side.
