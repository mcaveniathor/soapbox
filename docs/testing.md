# Playtests and screenshots

Choose the smallest test that can observe the failure. A score that changes
one tick too early needs a clock you can step. A label hidden behind a menu
needs a rendered frame.

## Play a rule

Put `soapbox` with `default-features = false` and `features = ["playtest"]`
in the game's dev-dependencies. The online starter does this already.
Import `soapbox::playtest::Playtest` explicitly.

- Pass a fresh `Game` and the same rules plugin used by the game to
  `Playtest::new`. The test waits in the menu. Change the fixture here,
  then call `start()` to enter play.
- With multiplayer, `input(value)` supplies the registered type until you
  replace it. Release a held action by sending its resting value.
- Advance by `ticks(n)` for an exact rule or use
  `until("the door opens", 2.0, predicate)` for a bounded wait. The
  predicate gets a mutable world so it can create queries.
- Use `one::<T>()` when exactly one should exist. Use `all::<T>()` for a
  collection and `mine::<T>()` for a locally controlled entity online.
  Filter by marker when a component like `Position` is also on scenery.

Playtest starts with `Seed(1)`. Use the seed for repeatable randomness.
Try another seed to exercise different starts. When diagnosing a failure,
record the seed, the input sequence and the first failing tick. Moving a
target into place sets up a shot. Directly decrementing its health would
skip the rule under test.

## Play across the network

Use `playtest,direct-connect` when you need an actual guest. See the
[Relay tests](test-relay.md) for a full example. Index zero hosts.
`online.run` and `online.until` advance all copies together in real time.
They need permission to bind local ports. Wait for the result you care
about on both sides. For a late join, add another copy with `online.add`,
join it with `online.join` and check state that existed before it connected.

## Check what the player sees

Run this from the generated Relay directory with a display available.

```sh
mkdir -p shots
SOAPBOX_PRESS=4:pad:South,6:hold:D:2.0,10:hold:A:3.5 \
SOAPBOX_SHOTS="$PWD/shots:3,5,9,14" SOAPBOX_EXIT=15 \
    cargo run --features dev-tools
```

Open `shots/shot_01.png` through `shot_04.png`. With the default bindings
look for the menu, the fresh track, one run on the right and two runs
on the left. Script times are seconds after launch. On a slow first run
leave extra time before pressing Play. For a saved custom binding, use
that player's key or a clean test configuration.

`SOAPBOX_PRESS` also accepts `5:Escape`, `6:click:640:360`,
`7:type:hello` and `8:move:200:-50`. A simulated pad can check a button
prompt. Check actual vibration on a physical device. Leave `dev-tools`
out of release builds.
