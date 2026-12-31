#!/usr/bin/env bash
# Put a release build and the files it needs in dist/<system>/, ready to upload:
#
#   cargo build --release
#   tools/package.sh [folder of the build]
#
# or the server program in dist/server-<system>/:
#
#   cargo build --release --bin server --no-default-features --features server
#   tools/package.sh --server [folder of the build]
set -euo pipefail
cd "$(dirname "$0")/.."

name="$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1)"
program="$name"
kind=""
if [[ "${1:-}" == --server ]]; then
    program=server
    kind=server-
    shift
fi
src="${1:-target/release}"
case "$(uname -s)" in
    Linux) out="dist/${kind}linux" exe="$program" ;;
    Darwin) out="dist/${kind}macos" exe="$program" ;;
    MINGW* | MSYS* | CYGWIN*) out="dist/${kind}windows" exe="$program.exe" ;;
    *) echo "error: don't know how to package for $(uname -s)" >&2; exit 1 ;;
esac

# build.rs writes this list.
list="$src/$name.package-files"
if [[ -n "$kind" ]]; then list="$src/$name.server.package-files"; fi
if [[ ! -f "$list" ]]; then list="$src/$name.files"; fi
if [[ ! -f "$list" || ! -f "$src/$exe" ]]; then
    echo "error: no build in $src; see the top of this script" >&2
    exit 1
fi

rm -rf "$out"
mkdir -p "$out"
cp "$src/$exe" "$out/"
while IFS= read -r file; do
    mkdir -p "$(dirname "$out/$file")"
    cp -R "$src/$file" "$out/$file"
done < "$list"

echo "packaged $out:"
ls -la "$out"
