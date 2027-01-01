#!/usr/bin/env bash
# Build the book's game from the published starter, as a reader would.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
mkdir -p "$CARGO_TARGET_DIR"
CARGO_TARGET_DIR=$(cd "$CARGO_TARGET_DIR" && pwd)
out=$(mktemp -d "$CARGO_TARGET_DIR/relay.XXXXXXXX")
cargo generate --git https://github.com/mcaveniathor/soapbox --tag v0.4.0 starter \
    --name relay --define dimensions=2D --define steam=false --define online=true --define web=false \
    --destination "$out" --vcs none --no-workspace --silent
cp docs/relay/{rules,scene}.rs "$out/relay/src/"
cat docs/relay/tests.rs >> "$out/relay/tests/rules.rs"
cd "$out/relay"
cargo check
cargo check --no-default-features --features server --bin server
cargo test --no-default-features --test rules
