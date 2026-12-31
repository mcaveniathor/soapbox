# Releasing Soapbox

Release `soapbox` and `soapbox-build` together. Arena and generated games
stay private. The [publish workflow](../.github/workflows/publish.yml) runs
manually on `main`. Pushing a tag or merging a pull request never uploads a crate.

## Prepare a release

1. Choose an unused version. Check both crates.io and Git tags. Set the
   workspace version in `Cargo.toml`, update the example in
   `crates/soapbox-build/README.md`, and review the changes to `Cargo.lock`.
2. Run `tools/check.sh` and `tools/docs.sh`. Review the packaged files with
   `cargo package --list -p soapbox` and `cargo package --list -p soapbox-build`.
   Both need a README and both license files. Check the fonts and
   `assets/fonts/FiraSans-License.txt` in `soapbox`.
3. Merge the release changes and wait for CI on the release commit to pass.
   In [Publish to crates.io](https://github.com/mcaveniathor/soapbox/actions/workflows/publish.yml),
   select **Run workflow**, choose `main`, enter the exact version without
   the leading `v`, and leave **Verify both packages without uploading them**
   checked. Confirm that both packages build.

## One-time registry setup

[crates.io trusted publishing](https://crates.io/docs/trusted-publishing)
requires each crate to exist first. For the first release only, a maintainer
with a verified crates.io email should use a short-lived token with permission
to publish new crates on a trusted local machine. Never add it to GitHub.
From a clean checkout of the tested release commit, run the following in Bash
when ready to make the first release public.

```bash
(
  read -rsp 'Temporary crates.io token: ' CARGO_REGISTRY_TOKEN
  echo
  export CARGO_REGISTRY_TOKEN
  cargo publish --locked --registry crates-io -p soapbox-build -p soapbox
)
```

Revoke the temporary token. In the settings for each crate on crates.io,
add a GitHub Actions trusted publisher with these exact values.

| Field | Value |
| --- | --- |
| Repository owner | `mcaveniathor` |
| Repository | `soapbox` |
| Workflow filename | `publish.yml` |
| Environment | `crates-io` |

The GitHub environment permits only the branch `main`. Keep the environment
field set on both crates so this restriction also applies to the trust grant.

## Publish subsequent versions

Repeat the verified workflow run on the same commit with the dry-run box
cleared. The workflow builds both crates again. Only the upload job can
request an OIDC identity. The [Rust authentication action](https://github.com/rust-lang/crates-io-auth-action)
exchanges it for a temporary credential and revokes it at job completion.

Check both versions on crates.io before tagging the published commit
`v<version>`. If a run failed after an upload, check which versions are
already public before retrying. Published versions cannot be overwritten.
