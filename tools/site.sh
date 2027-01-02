#!/usr/bin/env bash
# Build and test the exact Pages artifact, including the repository URL prefix.
set -euo pipefail
cd "$(dirname "$0")/.."
site="${CARGO_TARGET_DIR:-target}/book/html"
tools/docs.sh
python3 tools/browser.py --out "$site/play"
cargo run --locked --manifest-path site/Cargo.toml -- "$site"

preview=$(mktemp -d)
ln -s "$(realpath "$site")" "$preview/soapbox"
port=${PORT:-8093}
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$preview" >"$preview/server.log" 2>&1 &
server=$!
trap 'kill "$server" || true; unlink "$preview/soapbox"; unlink "$preview/server.log"; rmdir "$preview"' EXIT
export SITE_URL="http://127.0.0.1:$port/soapbox/"
curl -fs --retry 5 --retry-connrefused -o /dev/null "$SITE_URL"
kill -0 "$server"
node site/smoke.cjs
