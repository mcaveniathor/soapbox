# Cues, sound and feel

Hold right in Relay and leave the square beyond the first gate. The label
keeps showing **Runs 1**. A bell should ring once. Those two behaviours use
different inputs.

- The label reads `Runs`, which stays on the runner.
- The bell observes `Cue<Crossed>`, which arrives once for a crossing.

## Give a crossing a sound

Put a short WAV you own at `assets/gate.wav`. Include the directory
in [the build script](shipping.md#check-the-package-away-from-the-checkout). Relay's client already has
`audio`. In `src/scene.rs`, replace the log observer with this one.
Keep the existing `.add_observer(celebrate)`.

```rust
fn celebrate(crossing: On<Cue<Crossed>>, assets: Res<AssetServer>, mut commands: Commands) {
    if crossing.mine {
        commands.spawn(sound(assets.load("gate.wav"), Bus::Effects, 0.6));
    }
}
```

For a sound that needs to start on the very first frame, load the asset
ahead of time and keep the handle in a resource. `sound` gives the sample
a mix, so changing Effects or Master affects it. Soapbox uses
`bevy_seedling`. Leave Bevy's own audio feature off.

## Predict an action without playing it twice

Relay awards points only on the copy in charge. In Arena, firing is also
predicted locally. The rules register the cue type with `app.add_cue`
on every copy and call `commands.play_cue(shooter, shot)` in `FixedUpdate`.
This lets the library recognise the same shot during a correction.
An observer runs after the fixed loop. A prediction can still turn out to
be wrong, so keep irreversible outcomes such as spending stock in the rules.

`Cue::by` can be absent or the entity can already be gone. Include the
impact position in the cue if the effect needs it. Entity references inside
the payload aren't remapped. With multiplayer, `mine` lets you limit
rumble to the player involved. Enable `feel` on the client for `Feel`'s
shake, flash and rumble methods. Players can turn them down independently.

## Choose how long a sound lives

| Sound | How to play it |
| --- | --- |
| A gate bell | One `sound` on the Effects bus |
| A menu loop | `SamplePlayer`, `Mix::new(Bus::Music, 0.7)` and `Loop::during([Screen::Menu, Screen::Lobby])` |
| A running fan | A seamless sample in `Hum`. Call `set(level, speed)` as the motor changes |
| A fan in another room | With `3d` and `audio`, give the source an `Emitter` and a world position |

An emitter's `reach` is the distance at which it plays at its own
loudness. Doubling the distance halves that loudness. Use `muffled`
for the source's own enclosure and [Areas](scene.md) for walls and
doors. Check the mix with a quiet master volume and with effects muted.
