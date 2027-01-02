#!/usr/bin/env bash
# Lint and test everything:
#
#   tools/check.sh          # also each feature on its own, which takes a while
#   tools/check.sh quick    # only everything at once
#   tools/check.sh web      # only what browser builds need, which the others skip
#
# A missing `cfg` only shows in the combination that lacks it.
set -euo pipefail
cd "$(dirname "$0")/.."

lint() {
    echo "== $*"
    cargo clippy --all-targets "$@" -- -D warnings
}

# Browser builds are an extra, so the usual checks don't wait for them.
if [[ "${1:-}" == web ]]; then
    lint -p soapbox --no-default-features --features browser
    cargo clippy -p soapbox --target wasm32-unknown-unknown --lib --no-default-features --features browser,save-games -- -D warnings
    for game in arena town night-shift salvage outfitter; do
        cargo clippy -p "$game" --bin "$game" --target wasm32-unknown-unknown \
            --no-default-features --features browser -- -D warnings
    done
    lint -p soapbox --no-default-features --features web
    lint -p soapbox --no-default-features --features dedicated-server,service,web
    lint -p arena --no-default-features --features web
    lint -p arena --no-default-features --features web-server
    cargo test -p arena --no-default-features --features web-server --test service
    cargo build -p arena --target wasm32-unknown-unknown --no-default-features --features web
    exit
fi

cargo fmt --check
# Games built together share dependency features and prelude exports.
cargo check --locked --workspace --all-targets
lint -p soapbox-build
if [[ "${1:-}" != quick ]]; then
    lint -p soapbox --no-default-features
    for features in \
        client controls graphics 2d 3d ray-tracing upscaling audio feel steam default-font dev-tools playtest \
        multiplayer save-games client,save-games playtest,save-games abilities combat generation navigation patrol perception interactions interactions,controls items inventory inventory-ui resources direct-connect server-list voice-chat physics-2d physics-3d \
        dedicated-server service service-host \
        feel,2d feel,3d,audio client,steam client,multiplayer client,steam,multiplayer \
        client,service,direct-connect client,audio,steam,voice-chat \
        multiplayer,physics-2d multiplayer,physics-3d \
        dedicated-server,steam dedicated-server,service
    do
        lint -p soapbox --no-default-features --features "$features"
    done
    lint -p arena --no-default-features
    lint -p arena --no-default-features --features server
    lint -p arena --features steam,dev-tools
fi
lint -p outfitter --all-features
cargo test -p outfitter
cargo test -p soapbox --no-default-features --features inventory --test inventory
cargo test -p soapbox --no-default-features --features inventory,playtest,items,direct-connect --test inventory
cargo test -p soapbox --no-default-features --features inventory-ui --lib inventory_ui
lint -p night-shift --all-features
cargo test -p night-shift --bin night-shift
cargo test -p night-shift --no-default-features
cargo test -p soapbox --no-default-features --features abilities,combat,generation,navigation,perception,patrol --lib
lint -p salvage --all-features
lint -p town --all-features
cargo test -p town --bin town
cargo test -p arena --lib
cargo test -p town --no-default-features --test rules
cargo test -p soapbox --no-default-features --features save-games --lib save_games
cargo test -p soapbox --no-default-features --features playtest,save-games --test autosave
cargo test -p soapbox --no-default-features --features interactions --lib interactions
cargo test -p salvage --no-default-features --test rules
lint -p soapbox --all-features
cargo test -p soapbox --no-default-features
cargo test -p soapbox --all-features
cargo test -p soapbox --no-default-features --features physics-3d --test no_window
# With physics in three dimensions only, as games have it.
cargo test -p soapbox --no-default-features --features direct-connect,physics-3d --test jumps
# Playing a game in a test, with as little as possible and with physics in two dimensions.
cargo test -p soapbox --no-default-features --features playtest --test playtest
cargo test -p soapbox --no-default-features --features playtest,multiplayer,physics-2d --test playtest
cargo test -p soapbox --no-default-features --features playtest,items --test items
cargo test -p soapbox --no-default-features --features resources --lib resources
cargo test -p soapbox --no-default-features --features playtest,resources --test resources
cargo test -p soapbox --no-default-features --features playtest,resources,items --test resources
cargo test -p soapbox --no-default-features --features playtest,resources,items,direct-connect --test resources --test items
# These tests need physics in two dimensions only.
cargo test -p soapbox --no-default-features --features playtest,direct-connect,physics-2d --test nearby --test shots --test projectiles
# Projectiles also work without multiplayer.
cargo test -p soapbox --no-default-features --features playtest,physics-2d --test projectiles
cargo test -p soapbox-build
# Whole matches, with real servers and a service.
cargo test -p arena --no-default-features --features server
cargo test -p arena --no-default-features --features direct-connect --test bots
