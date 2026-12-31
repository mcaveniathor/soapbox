# soapbox-build

Use this in the build script of a [Soapbox](https://docs.rs/soapbox/0.4.0/soapbox/) game.
It copies the files the game needs next to the executable and writes their
names to a manifest for the packaging scripts.

Add the helper to the game's `Cargo.toml`.

```toml
[build-dependencies]
soapbox-build = "0.4.0"
```

Create `build.rs` next to that file.

```rust
fn main() {
    soapbox_build::Files::new().copy();
}
```

Run `cargo build` in the game directory. Look in `target/debug` for the
executable and its file list. A release build writes to `target/release`.

| Build | File list |
| --- | --- |
| Game client | `<package>.package-files` |
| Server built with the game's `server` feature | `<package>.server.package-files` |

With both `client` and `server` enabled, the helper writes both lists.
The [starter scripts](https://github.com/mcaveniathor/soapbox/tree/v0.4.0/starter/tools)
read the matching list so building a server after a client preserves the
client's file list. Each line names one file, so leftover assets in a shared
build directory stay out of the package. Use separate target directories
for games that write different contents to the same path. Older scripts
can still read the top-level names in `<package>.files`.

With Soapbox's `default-font` feature, this copies the Fira Sans license.
With `steam`, it copies the Steam runtime for the target platform. Set
`STEAM_SDK_LOCATION` to the SDK directory containing `redistributable_bin` to use your own SDK.

To ship your own files too, use paths relative to the game's `Cargo.toml`.
For example, `Files::new().with("assets").with_as("LICENSE", "licenses/Game.txt").copy()`
copies the assets directory and puts the license in a new subdirectory. A missing file stops
the build.

[API reference](https://docs.rs/soapbox-build/0.4.0/soapbox_build/) · [Source](https://github.com/mcaveniathor/soapbox/tree/v0.4.0/crates/soapbox-build)

Licensed under MIT or Apache-2.0, at your option.
