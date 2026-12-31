# Controls and prompts

Follow **Move slowly** through the
[starter's controls](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/starter/src/controls.rs).
A keyboard and a controller use different buttons. By the time a rule runs,
both have produced the same short direction vector.

## From a device to a rule

1. The `controls` feature supplies the settings page and the connection to
   `bevy_enhanced_input`. The game lists that crate directly as well.
   For Soapbox 0.3.0 use version `0.27.2` with defaults disabled.
2. `app.add_controls::<InMatch>()` registers an action context. The
   starter spawns it once at startup. Its actions return to rest while a
   menu is open. This lets the player navigate without moving a runner.
3. `buttons!` declares named boolean actions. A custom vector action like
   `Go` can combine WASD, arrows and the left stick. Pair each rebindable
   key with a `Control`, such as `(KeyCode::KeyW, Control("Move up"))`.
4. The rules register `app.add_player_input::<Steer>()` on every copy.
   On the player, `app.add_input_systems(steer)` runs in `WriteInput`
   during `FixedPreUpdate`. It fills `ActionState<Steer>` only on entities
   marked with `InputMarker<Steer>`.
5. The starter halves a length-limited vector when Slow is held. A rule
   still checks the received vector. Anyone can send input without using
   the game's controls.

A held direction can be read on every tick. For a one-time action, a
press and release can fall between two fixed ticks. See how the development
version of [Arena remembers a reload press](gameplay.md#from-a-press-to-a-reload)
and consumes it once.

## Add a brake to Relay

In `src/controls.rs`, add a row beside `Slow` inside `match_buttons`.

```rust
Brake("Brake") => [KeyCode::Space, GamepadButton::South],
```

Add `brake: Single<&Action<Brake>>` to `steer`'s parameters. After
computing `direction`, before the loop over local entities, add this line.

```rust
let direction = if ***brake { Vec2::ZERO } else { direction };
```

This works because Relay already understands a request to stand still.
A brake that consumes fuel would need a new input field and a rule that
checks the tank, including on the server.

For an on-screen hint, import `soapbox::client::{Prompt, hint}`. Inside a
`with_children` callback with a `ChildSpawnerCommands` named `parent`
and a `Res<Ui>` named `ui`, draw the current binding.

```rust
hint(parent, &ui, &[Prompt::control(Brake::LABEL)], Brake::LABEL);
```

Rebind Brake, then move while pressing the old key and the new one.
The prompt and the action should agree after a restart. Use
`soapbox::client::KeyNames` when you need the binding in text.

Import specific enhanced input types. A second glob import can make
`ActionState` ambiguous. For a push-to-talk action that should keep working
in the lobby, see the separate context in
[Arena's controls](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/examples/arena/src/controls.rs).
