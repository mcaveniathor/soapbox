# Cameras and lighting

Relay's track measures 14 by 7 metres between its outer limits.
`Camera2dRig::new(16.0, 9.0)` keeps the whole track in view with room
around it. At zoom 1, a wider window reveals more on the sides. A taller
window reveals more above and below. Neither crops a gate.

## Follow a player in a large level

With `2d`, spawn the rig and `MainCamera` at startup. The rig supplies
`Camera2d`. When the local runner appears, set `rig.follow = Some(entity)`.
Choose a `lag` in seconds or set it to zero for immediate tracking.
Use `bounds` to prevent the view going past the level edges. Clear the
target when play ends and choose the next runner on re-entry.

The rig reads the target transform in `PostUpdate`. Update the runner's
display from the simulation first. Avoid a second camera system that writes
the rig's transform each frame. If the HUD should stay put, place it in
screen UI as Relay does.

## Light a 3D room

With `3d` and `graphics`, split the decisions between the level designer and
the player.

| Decision | Set it on |
| --- | --- |
| Which camera receives effects | `MainCamera` beside `Camera3d` |
| Which sun receives shadow settings | `KeyLight` beside a directional light |
| Which point and spot lights compete for shadows | `Lamp` on each candidate |
| Fog, haze, shadow distance and sky | The scene's `SceneLook` resource |
| How much the player's machine should draw | `GraphicsSettings` in the settings menu |

A lamp that loses its shadow can shine through a wall. Keep the range close
to the size of the room. Test the level on a low preset before deciding a
wall needs another light. In a checkout, run
`cargo run -p soapbox --example room -F ray-tracing` to try the
[room example](https://github.com/mcaveniathor/soapbox/blob/v0.3.0/crates/soapbox/examples/room.rs).

## Give a door two sides

Put `Areas` on the common parent of the building and its lamps. Describe
rooms in that parent's local coordinates. Each `Area` can contain several
boxes. In the following example the hall is index 0 and the cellar is 1.

```rust
let hall = Area(vec![Aabb3d::new(Vec3::ZERO, Vec3::new(4.0, 2.0, 4.0))]);
let cellar = Area(vec![Aabb3d::new(Vec3::new(0.0, -4.2, 0.0), Vec3::new(4.0, 2.0, 4.0))]);
let hatch = Opening {
    at: Aabb3d::new(Vec3::new(0.0, -2.1, 0.0), Vec3::new(0.5, 0.1, 0.5)),
    between: [Some(0), Some(1)],
    open: 1.0,
    glass: false,
};
let rooms = Areas { areas: vec![hall, cellar], openings: vec![hatch] };
```

As the hatch closes, reduce `rooms.openings[0].open` toward zero.
`seen_from` describes visibility. `heard_from` returns the apparent direction,
distance, gain and muffling of a sound. Glass admits light while muffling
sound like a shut door. Try listening to a machine in the cellar from the
hall while opening and closing the hatch. [Spatial sound](feedback.md)
uses the same layout.
