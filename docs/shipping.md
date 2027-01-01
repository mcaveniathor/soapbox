# Desktop builds and Steam

Start with a clean build of the generated game. Run the packaging script
from its root. The script replaces the platform's output directory, so keep
your original assets elsewhere.

```sh
cargo build --release
tools/package.sh
```

On Windows use `tools/package.ps1`. The result is under `dist/linux`,
`dist/macos` or `dist/windows`. If you set a different Cargo target
directory, pass the directory containing the release executable to
the script. Build the client and server separately. Each has its own list
of files, so packaging the client after the server still includes the font
license when the client uses the bundled font.

## Check the package away from the checkout

1. Look for the executable, required assets, the bundled font license
   if enabled and the Steam runtime if enabled. The game's `build.rs`
   uses [soapbox-build](https://docs.rs/soapbox-build/0.4.0/soapbox_build/)
   to produce the file list the scripts read. Add extra files to the build
   setup so subsequent packages include them. For example, after adding
   a gate sound, use `soapbox_build::Files::new().with("assets").copy();`
   so the package includes the whole assets directory.
2. Copy the output to an empty directory. Start there. Check the first menu,
   enter a level and trigger at least one sound. Missing assets can be
   invisible when the game runs from its source tree.
3. Change a binding and a volume, exit and launch again. Keep the game ID
   stable across updates so the settings still load.
4. If players can connect online, join a server running the intended
   protocol version. Check a mismatched build is refused before shipping
   a change to replicated types.

## Enable Steam

Generate with Steam enabled for the runtime and packaging templates.
Replace the starter's test ID 480 with the game's App ID in both the game
and its server. Call `Game::steam` before `build` so Steam can start before
the renderer. Handle `Steam::client()` returning `None` when Steam isn't
running. Decide which offline choices should stay usable.

Launch through Steam to test the overlay. On Linux the game uses X11
when started through Steam for overlay support. `SOAPBOX_WAYLAND=1`
opts out. Check controller pictures and rebinding on the devices you ship
for. For voice, set `Voice::mic_wanted` from push-to-talk. Recording needs
Steam and playback needs audio. Check the player's voice permissions before
diagnosing a silent microphone.

The generated `tools/steampipe/` files describe uploads. Check the app
and depot IDs and the package contents before using them. For an independent
match process, continue to [running servers](servers.md).
