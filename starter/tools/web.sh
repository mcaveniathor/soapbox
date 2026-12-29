#!/usr/bin/env bash
# Build the game for browsers and put it in dist/web, ready to upload:
#
#   tools/web.sh
#
# Needs the browser target (rustup target add wasm32-unknown-unknown) and
# wasm-bindgen (cargo install wasm-bindgen-cli, in the version that Cargo.lock
# has). Makes the download smaller with wasm-opt, if you have it.
set -euo pipefail
cd "${GAME:-$(dirname "$0")/..}"

name="$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1)"
profile="${PROFILE:-release}"
features="${FEATURES:-web}"
target="${CARGO_TARGET_DIR:-$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')}"
out="${OUT:-dist/web}"
page="${PAGE:-web}"

cargo build --bin "$name" --target wasm32-unknown-unknown --no-default-features --features "$features" --profile "$profile"
folder="$profile"
[[ "$profile" == dev ]] && folder=debug

rm -rf "$out"
mkdir -p "$out"
wasm-bindgen --target web --no-typescript --out-name game --out-dir "$out" "$target/wasm32-unknown-unknown/$folder/$name.wasm"
if command -v wasm-opt > /dev/null; then
    wasm-opt -Os --all-features -o "$out/game_bg.wasm" "$out/game_bg.wasm"
fi
cp -R "$page/." "$out/"
if [[ -d assets ]]; then
    cp -R assets "$out/"
fi
# The page shows how much of the download is done.
size="$(wc -c < "$out/game_bg.wasm" | tr -d ' ')"
sed -i.bak "s/<html /<html data-size=\"$size\" /" "$out/index.html"
rm "$out/index.html.bak"

echo "built $out:"
ls -la "$out"
