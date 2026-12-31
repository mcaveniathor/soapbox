# Releasing Soapbox

Publish `soapbox` and `soapbox-build` together. All four example games
and generated games stay private. The first public release was
[`v0.3.0`](https://github.com/mcaveniathor/soapbox/tree/v0.3.0).
Never reuse a published version or move an existing tag.

## Check the publisher

The [release workflow](https://github.com/mcaveniathor/soapbox/actions/workflows/publish.yml)
must be on the default branch before it can run. In the GitHub repository
settings, check that the `crates-io` environment allows only the `main` branch.
In the owner settings for **both** [soapbox](https://crates.io/crates/soapbox)
and [soapbox-build](https://crates.io/crates/soapbox-build), check the
[trusted publisher](https://crates.io/docs/trusted-publishing).

| GitHub Actions field | Value |
| --- | --- |
| Repository owner | `mcaveniathor` |
| Repository name | `soapbox` |
| Workflow filename | `publish.yml` |
| Environment | `crates-io` |

The environment name binds each grant to the branch restriction. Only the
upload job requests a GitHub OIDC identity. The Rust authentication action
exchanges it for a temporary credential and revokes it when the job ends.
No Cargo token belongs in repository secrets.

## Prepare the release

1. Start from the latest released code. Compare `main` with the last tag
   before choosing a version. Check that both manifests allow publication
   to `crates-io` and that all packages under `examples/` still have `publish = false`.
2. Update the workspace version, `starter/Cargo.toml.liquid`, both READMEs
   and versioned links in Rust docs and the starter. Add upgrade notes to
   `CHANGELOG.md`. Run `cargo check --workspace --locked` after refreshing
   and reviewing `Cargo.lock`. The starter tag and both crate versions must agree.
3. Run `tools/check.sh`, `tools/docs.sh` and the starter checks below.
   These generated projects use the local libraries.

   ```sh
   tools/starter.sh clippy -- -D warnings
   ONLINE=true DIMENSIONS=2D STEAM=false tools/starter.sh clippy -- -D warnings
   python3 tools/check_packages.py
   ```

4. From a clean release commit, inspect and build both archives.

   ```sh
   cargo package --list -p soapbox-build
   cargo package --list -p soapbox
   cargo publish --dry-run --locked --registry crates-io -p soapbox-build -p soapbox
   ```

   Each package needs its README and both licenses. Compare the licenses with
   the root copies. Check that `soapbox` contains the fonts and
   `assets/fonts/FiraSans-License.txt`. Use absolute URLs for repository
   guides in packaged READMEs. The registry resolves relative paths from
   each crate's directory.

## Publish and verify

1. Merge the release changes and wait for CI to pass on `main`.
2. In **Actions → Publish to crates.io → Run workflow**, select `main`,
   enter the workspace version without a leading `v` and leave the dry-run
   option checked. Check the run's commit and both package builds.
3. Run it again on the same commit with the dry-run option cleared.
   If the job fails during upload, check each crate separately before retrying.
   A published version cannot be replaced.
4. Verify both versions on crates.io. Tag the exact commit from the successful
   workflow run and push just that tag. In a fresh directory run the README's
   `cargo generate` command, enter the generated project and run `cargo check`.
   Verify that its lockfile resolves both crates from the registry.
5. After pushing the tag, update the book's release links, dependency examples,
   agent guide and the starter tag in `tools/relay.sh` together. The tutorial
   uses a published tag and crates, so check it with `tools/relay.sh` and
   the full site with `tools/docs.sh`. After deployment check the book,
   `llms.txt` and both API links on [Pages](https://mcaveniathor.github.io/soapbox/).
6. Check both READMEs on crates.io and each version's build on docs.rs.
   Corrections to a published README ship in the next version.
