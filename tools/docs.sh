#!/usr/bin/env bash
# Build the Pages site. mdBook owns its output directory, so keep rustdoc's
# incremental build separate and assemble the site after both have finished.
set -euo pipefail
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-target}"

mdbook build --dest-dir "$target/book"
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features -p soapbox -p soapbox-build

site="$target/book/html"
# Preserve the existing /soapbox/ and /soapbox_build/ API paths. Older local
# builds may have a redirect at doc/index.html that would replace the book.
for file in "$target"/doc/*; do
    if [[ ${file##*/} != index.html ]]; then
        cp -R "$file" "$site/"
    fi
done
cp "$target"/book/markdown/*.md "$site/"
cp "$site/agents.md" "$site/llms.txt"
python3 tools/check_book.py "$site"
