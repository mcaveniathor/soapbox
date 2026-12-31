#!/usr/bin/env bash
# Makes a game from starter/ the way a developer would, but against the
# library in this folder, then runs a cargo command on it:
#
#   tools/starter.sh run --features dev-tools
#   tools/starter.sh clippy -- -D warnings
#   DIMENSIONS=2D STEAM=false ONLINE=true tools/starter.sh run
#   WEB=true tools/starter.sh build --target wasm32-unknown-unknown --no-default-features --features web
#
# Needs cargo-generate (cargo install cargo-generate).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/target/starter${OUT:+-$OUT}"
rm -rf "$out/starter_test"
mkdir -p "$out"

cargo generate --path "$root/starter" --name starter_test --define dimensions="${DIMENSIONS:-3D}" --define steam="${STEAM:-true}" --define online="${ONLINE:-false}" --define web="${WEB:-false}" --destination "$out" --vcs none --no-workspace --silent

cd "$out/starter_test"
# Git Bash on Windows says /d/folder, which Cargo doesn't find.
lib="$root"
if command -v cygpath >/dev/null; then lib="$(cygpath -m "$root")"; fi
# Keep the version requirement so Cargo also checks it against the local crates.
sed -i.bak "s|^\(soapbox[a-z-]*\) = { version|\1 = { path = \"$lib/crates/\1\", version|" Cargo.toml
rm Cargo.toml.bak

# Same place for build output, so the library's dependencies are built once.
export CARGO_TARGET_DIR="$root/target"
exec cargo "$@"
