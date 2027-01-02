# Choose features

Choose features for each binary. A desktop client usually needs a window.
The server and tests can use the same rules without opening one. Start by
checking the [release manifest](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/crates/soapbox/Cargo.toml)
against your lockfile.

## Start with a working combination

| Target | Soapbox features with defaults disabled |
| --- | --- |
| Minimal rules, screens, seeds and cues | None |
| Desktop 3D with the usual defaults | `client,graphics,3d,audio,default-font` |
| Desktop 2D equivalent | `client,graphics,2d,audio,default-font` |
| Solo stockpile tests | `resources,playtest` |
| Two headless copies using local sockets | `playtest,direct-connect` |
| Physics tests for a 2D online shooter | `physics-2d,playtest,direct-connect` |
| Standalone match server | `dedicated-server` plus your shared rule features |

For example, this is a 2D client with editable keys. The explicit Bevy
dependency makes its derives available. Soapbox selects the Bevy features
it needs.

```toml
[dependencies]
bevy = { version = "0.20.1", default-features = false }
soapbox = { version = "0.4.0", default-features = false, features = [
    "2d", "graphics", "audio", "default-font", "controls",
] }
bevy_enhanced_input = { version = "0.27.2", default-features = false }

[build-dependencies]
soapbox-build = "0.4.0"
```

Use the [build script](start.md#add-soapbox-to-a-bevy-app) for the font.
When using both a client and a server, put the client-only entries behind a
feature in the game's own manifest. See the
[starter manifest](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/starter/Cargo.toml.liquid)
for how the game forwards its features to Soapbox.

## Add the parts you need

| Game requirement | Enable | Consequence |
| --- | --- | --- |
| A window and menus | `client` | Supplies settings, pause and gamepad navigation. Pick a renderer too. |
| Rebindable actions | `controls` | Enables client. Register an input context. |
| Camera effects | `graphics` | Mark the scene's main camera. |
| Advanced 3D rendering | `ray-tracing` or `upscaling` | Both enable graphics and 3D. Upscaling replaces anti-aliasing and is inactive while tracing rays. |
| Sound, prompts and feedback | `audio`, `default-font`, `feel` as needed | Each enables client. Bursts need a renderer. Spatial emitters need 3D and audio. |
| Bodies and collision | `physics-2d` or `physics-3d` | Independent of rendering. Choose one dimension. |
| A shared simulation | `multiplayer` | Add Serde with derives for shared types. Choose a transport. |
| Join by address on desktop | `direct-connect` | Enables multiplayer and UDP. |
| Steam overlay and transport | `steam` | Set an app ID and use the build helper. Add multiplayer for online play. |
| Talk during a match | `voice-chat` | Enables multiplayer. Add Steam to record and audio to listen. |
| Choose nearby actions | `interactions` | Rank targets and explain why an action is unavailable. |
| Save checkpoints | `save-games` | Validate saves and schedule autosaves. |
| Generate rooms and find paths | `generation`, `navigation` | Use either independently. |
| Patrol, see and hear | `patrol`, `perception` | Combine guard routes with sight and noise checks. |
| Fight or use abilities | `combat`, `abilities` | Choose health and reload rules, limited charges or both. |
| Carry unique objects | `items` | Enables multiplayer even for local play. |
| Organize slots and stacks | `inventory` | Works without a window. |
| Draw inventory panels | `inventory-ui` | Includes `inventory` and `controls`. See [Inventories and hotbars](inventory.md). |
| Count, convert or trade supplies | `resources` | Can run alone. Add items for carried containers. |
| Mark official servers | `server-list` | Supply a listing URL to the game. |
| Run matches without a player | `dedicated-server` | Includes direct connections and server configuration. |
| Use or host the matchmaking service | `service` or `service-host` | Hosting includes the service client and dedicated server. |
| Connect from a browser | `web` | Includes service support. Build the matching server too. |
| Test a game | `playtest` or `dev-tools` | Step rules headlessly or script a real client. |

A generated game's `--features server` is a feature of that game. In a
Soapbox checkout, `-p soapbox --features dedicated-server` selects the
library feature directly. Run `cargo tree -e features -i soapbox` with your
build flags to see which dependency enabled a feature.
