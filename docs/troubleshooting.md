# Troubleshooting and upgrades

## Start with the symptom

| Symptom | First check | How to verify the fix |
| --- | --- | --- |
| Window opens with no menu | A camera must be alive at startup. A level camera may arrive too late. | Start, play, leave and play again. Count cameras on the second visit. |
| Two score labels after restarting | Check for an ordinary spawn in `OnEnter`. Use `spawn_playing` for match UI. | Enter the same level twice. |
| Player keeps moving behind a menu | Check for raw input, a stale action or an unregistered context. An online overlay keeps time moving. | Hold forward, pause, release and resume. |
| Setting resets on launch | Register the group before `build`, keep the game ID stable and check the file for that ID. | Change the value, quit normally and relaunch. |
| Guest sees a runner but can't move it | Check ownership in `PlayerEnters`, the local `InputMarker` and the `Simulated` filter. | Observe the guest's input on the host, then its position. |
| Guest scores twice or hears two shots | Look for a predicted side effect or two observers. Keep scoring authoritative and effects on cues. | Compare counts on both copies and listen during a correction. |
| Body jumps back after moving | Change Avian position, rotation or velocity. Check that a replicated physics body has `RigidBody` on the authority. | Read `Position` before inspecting the displayed transform. |
| Physics types missing from the prelude | Both dimensions enabled means only 3D runs and neither set is re-exported there. | Inspect the feature tree and rebuild with one dimension. |
| Server fails on a missing UI type | Check the shared library for client imports and the binary's required features. | Build the server with defaults off. |
| Audio plays in the editor but disappears from a package | Check the asset path and the file list written by `build.rs`. | Run from a copy of the packaged directory. |

## Upgrade one game at a time

1. Record a passing rules test and the current client and server feature
   sets. Read the release tag that matches `Cargo.lock`. A checkout of
   `main` may have older or newer APIs than the release.
2. Keep `soapbox` and `soapbox-build` together. Check the Bevy, Lightyear,
   Avian and enhanced input versions selected by the new release. Compare a
   newly generated starter with your manifests and plugin setup before
   changing a working game.
3. Keep the game's ID and test loading a copy of an existing settings
   file. Check changed defaults, hand-edited values and renamed controls.
4. Compare shared types, registration order, tick rate and rules between
   versions. Change the online compatibility version when old builds
   cannot safely join. Try connecting a real guest and joining a match
   already in progress.
5. Run the [tests](testing.md) for each target you support. Inspect the
   [packaged game](shipping.md) from outside the source tree.

## When a build uses too much space

The starter keeps line numbers in game code and omits dependency debug
information. Put the same profiles in the workspace root of an existing game.

```toml
[profile.dev]
debug = "line-tables-only"

[profile.dev.package."*"]
debug = false
```

Use `CARGO_PROFILE_DEV_DEBUG=full cargo build` when a debugger needs
variables in the game itself. Full dependency debug information can make
linking large test suites expensive. Start with one relevant test binary.
