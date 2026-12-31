# Releasing Soapbox

Release `soapbox` and `soapbox-build` together. Arena and generated games
are private packages.

1. Set the version in the workspace `Cargo.toml`, `starter/Cargo.toml.liquid`,
   the root README and `crates/soapbox-build/README.md`. Update the starter tag
   in the README too. Run `cargo check --workspace` and review `Cargo.lock`.
2. Run `tools/check.sh` and `tools/docs.sh`. Check a generated game with
   `tools/starter.sh clippy -- -D warnings` and an online game with
   `ONLINE=true DIMENSIONS=2D STEAM=false tools/starter.sh clippy -- -D warnings`.
   These checks use the local crates with the version requirements from the
   template.
3. Compare each crate's `LICENSE-MIT` and `LICENSE-APACHE` with the root copies.
   Commit the release changes, then inspect and build the packages.

   ```sh
   cargo package --list -p soapbox-build
   cargo package --list -p soapbox
   cargo publish --dry-run --locked -p soapbox-build
   cargo publish --dry-run --locked -p soapbox
   ```

   Each package should include its README and both licenses. Check that
   `soapbox` also contains the fonts and `assets/fonts/FiraSans-License.txt`.
4. When ready to publish, run each publish command without `--dry-run`.
   Once both versions are available, push the matching `v<version>` tag
   on the tested commit. Follow the README in a fresh directory to check
   that a generated game builds from crates.io.
