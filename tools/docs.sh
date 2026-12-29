#!/usr/bin/env bash
# Makes the documentation in target/doc, the way it is on
# https://mcaveniathor.github.io/soapbox/. Fails if a link in it is broken.
set -euo pipefail
cd "$(dirname "$0")/.."

RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features -p soapbox -p soapbox-build

# Rustdoc has no page for the top.
cat > "${CARGO_TARGET_DIR:-target}/doc/index.html" <<'HTML'
<!DOCTYPE html>
<html lang="en">
<meta charset="utf-8">
<title>Soapbox</title>
<meta http-equiv="refresh" content="0; url=soapbox/index.html">
<a href="soapbox/index.html">Soapbox's documentation</a>
</html>
HTML
