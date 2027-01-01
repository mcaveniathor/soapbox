"""Run the book's standalone examples against the published crate (Python 3.11+)."""

import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]


def main():
    chapter = (ROOT / "docs/symposium.md").read_text()
    guide = json.loads((ROOT / "docs/symposium/soapbox-0.4.0.json").read_text())
    examples = re.findall(r"```toml\n([^`]+)```\n\n```rust\n{{#include symposium/([\w-]+)\.rs}}", chapter)
    recipes = {recipe["id"]: recipe for recipe in guide["recipes"]}
    if set(recipes) != {name for _, name in examples} or len(examples) != len(recipes) or not examples:
        raise SystemExit("The book and the Symposium guide must list the same recipes once")
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    target.mkdir(parents=True, exist_ok=True)
    for deps, name in examples:
        recipe = recipes[name]
        expected = {
            "soapbox": {
                "version": "=0.4.0",
                "default_features": recipe["default_features"],
                "features": recipe["features"],
            },
            **recipe["dependencies"],
        }
        actual = tomllib.loads(deps)
        for dep in actual.values():
            dep["default_features"] = dep.pop("default-features", True)
            dep.setdefault("features", [])
        if actual != expected:
            raise SystemExit(f"{name}: book dependencies differ from the skill")
        print(f"Checking {name}", flush=True)
        with tempfile.TemporaryDirectory(dir=target) as folder:
            project = Path(folder)
            (project / "Cargo.toml").write_text(
                f'[package]\nname = "recipe-{name}"\nversion = "0.0.0"\nedition = "2024"\n'
                f"[workspace]\n[dependencies]\n{deps}"
            )
            (project / "src").mkdir()
            (project / "src/main.rs").write_bytes((ROOT / f"docs/symposium/{name}.rs").read_bytes())
            # The controls example opens a window and waits for the player.
            command = "check" if name == "saved-controls" else "build"
            subprocess.run(["cargo", command, "--target-dir", target], cwd=project, check=True)
            if command == "build":
                suffix = ".exe" if os.name == "nt" else ""
                subprocess.run(
                    [target / "debug" / f"recipe-{name}{suffix}"], cwd=project, timeout=45, check=True
                )


if __name__ == "__main__":
    main()
