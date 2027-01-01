"""Build the book's recipes as a portable Symposium plugin for Soapbox 0.4.0."""

import argparse
import json
import os
import shutil
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
GUIDE = ROOT / "docs/symposium"
VERSION = "0.4.0"
SYMPOSIAST = os.environ.get("SYMPOSIAST", "symposiast")
# Priority order and limits determine the frozen source and example IDs.
COLLECTION = [
    "--focus", "src/multiplayer",
    "--focus", "src/physics",
    "--focus", "src/playtest",
    "--focus", "src/screen.rs",
    "--focus", "tests/no_window.rs",
    "--focus", "tests/projectiles.rs",
    "--focus", "tests/nearby.rs",
    "--focus", "src/cues.rs",
    "--focus", "src/game.rs",
    "--focus", "src/items.rs",
    "--focus", "src/resources.rs",
    "--focus", "src/rng.rs",
    "--focus", "src/client/controls.rs",
    "--focus", "src/client/settings.rs",
    "--max-files", "96",
    "--max-file-kib", "96",
    "--max-evidence-kib", "896",
]
CHECKSUM = "65e357b2e7ae1e9c8a91dc7b7703b95995092e3aa55b820083a4f7e15437a190"


def analysis(bundle):
    evidence = json.loads((bundle / "bundle.json").read_text())
    release = evidence["release"]
    if (release["name"], release["version"], release["checksum"]) != ("soapbox", VERSION, CHECKSUM):
        raise SystemExit(f"Expected the published soapbox {VERSION} in {bundle}")

    guide = json.loads((GUIDE / f"soapbox-{VERSION}.json").read_text())
    # A different collection order can leave valid line numbers pointing at the wrong file.
    urls = {source["id"]: source["url"] for source in evidence["sources"]}
    for key, path in guide.pop("sources").items():
        if not urls.get(key, "").endswith("/" + path):
            raise SystemExit(f"Review citations for {key}. Expected {path}, got {urls.get(key)}")
    for recipe in guide["recipes"]:
        recipe["code"] = (GUIDE / (recipe["id"] + ".rs")).read_text()
    return guide


def export(bundle, output):
    output.parent.mkdir(parents=True, exist_ok=True)
    # Symposium validates a registry root. Keep unrelated plugins out of this check.
    with TemporaryDirectory(dir=output.parent) as registry:
        plugin = Path(registry) / output.name
        subprocess.run([SYMPOSIAST, "export-registry", bundle, "--output", plugin], check=True)
        for notice in ("LICENSE-APACHE", "LICENSE-MIT"):
            shutil.copyfile(ROOT / notice, plugin / notice)
        subprocess.run(
            ["cargo", "agents", "plugin", "validate", registry, "--no-check-crates"],
            env={**os.environ, "SYMPOSIUM_HOME": str(bundle.parent / "validation")},
            check=True,
        )
        plugin.rename(output)
    print(f"Validated Symposium plugin at {output}")


def main():
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true", help="Reuse collected evidence and cached crates")
    parser.add_argument(
        "--output", type=Path, default=target / "symposium/soapbox-0-4-0",
        help="New directory for the portable plugin",
    )
    args = parser.parse_args()
    if args.output.exists():
        parser.error(f"{args.output} exists. Choose a new --output directory.")

    help_text = subprocess.check_output([SYMPOSIAST, "collect", "--help"], text=True)
    if "--focus" not in help_text:
        parser.error("Set SYMPOSIAST to a build with focused collection. See docs/symposium.md.")

    work = target / "symposiast"
    bundle = work / f"soapbox-{VERSION}-guide"
    if not (bundle / "bundle.json").is_file():
        if args.offline:
            parser.error(f"No collected release at {bundle}. Run once without --offline.")
        subprocess.run(
            [SYMPOSIAST, "collect", "soapbox", "--version", VERSION, *COLLECTION, "--output", bundle],
            check=True,
        )

    source = work / f"soapbox-{VERSION}-guide.json"
    source.write_text(json.dumps(analysis(bundle), indent=2) + "\n")
    # Separate verification lets Cargo work offline after the first collection.
    subprocess.run([SYMPOSIAST, "analyze", bundle, "--analysis", source, "--skip-verify"], check=True)
    verify = [SYMPOSIAST, "verify", bundle, "--timeout", "900"]
    if args.offline:
        verify.append("--offline")
    subprocess.run(verify, check=True)
    export(bundle, args.output)


if __name__ == "__main__":
    main()
