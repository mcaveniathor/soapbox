# soapbox-build

Use this in the build script of a [Soapbox](https://docs.rs/soapbox/) game.
It copies the files the game needs next to the executable and writes their
names to `<package>.files` for the packaging scripts.

Add the helper to the game's `Cargo.toml`.

```toml
[build-dependencies]
soapbox-build = "0.3.0"
```

Create `build.rs` next to that file.

```rust
fn main() {
    soapbox_build::Files::new().copy();
}
```

Run `cargo build` in the game directory. With the default target directory,
look for `target/debug/<package>.files` and the files it lists. A release build
writes to `target/release` instead. The starter's `tools/package.sh` and
`tools/package.ps1` read the release list.

With Soapbox's `default-font` feature, this copies the Fira Sans license.
With `steam`, it copies the Steam runtime for the target platform. Set
`STEAM_SDK_LOCATION` to the SDK directory containing `redistributable_bin` to use your own SDK.

To ship your own files too, use paths relative to the game's `Cargo.toml`.
For example, `Files::new().with("assets").with_as("LICENSE", "Game-LICENSE").copy()`
copies the assets directory and renames the license. A missing file stops
the build.

[API reference](https://docs.rs/soapbox-build/) · [Source](https://github.com/mcaveniathor/soapbox/tree/v0.3.0/crates/soapbox-build)

Licensed under MIT or Apache-2.0, at your option.
