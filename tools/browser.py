#!/usr/bin/env python3
"""Build standalone WebGL2 game bundles for the Soapbox site."""

import argparse
import gzip
import hashlib
import os
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGET = "wasm32-unknown-unknown"
BUILD = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
GAMES = {
    "arena": "Arena",
    "town": "Alder Bay",
    "salvage": "Drift Salvage",
    "night-shift": "Night Shift",
    "outfitter": "Summit Supply",
}


def version():
    packages = tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]
    return next(p["version"] for p in packages if p["name"] == "wasm-bindgen")


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def package(game, directory):
    wasm = BUILD / TARGET / "release" / (game + ".wasm")
    run(
        "wasm-bindgen",
        "--target",
        "web",
        "--no-typescript",
        "--remove-name-section",
        "--out-name",
        "game",
        "--out-dir",
        directory,
        wasm,
    )
    binary = directory / "game_bg.wasm"
    # Pages cannot set custom Content-Encoding headers. Ship a gzip stream
    # as opaque bytes, inflated by the loader while the browser compiles.
    packed = directory / "game.bin"
    with binary.open("rb") as source, packed.open("wb") as dest:
        with gzip.GzipFile(fileobj=dest, mode="wb", compresslevel=6, mtime=0) as out:
            shutil.copyfileobj(source, out)
    binary.unlink()
    size = packed.stat().st_size
    if size > 64 * 1024**2:
        raise SystemExit(f"{game} exceeds the 64 MiB download budget")
    print(f"{game}: {size/1024**2:.1f} MiB", flush=True)
    assets = ROOT / "examples" / game / "assets"
    if assets.is_dir():
        shutil.copytree(assets, directory / "assets")
    # Keep cached JS bindings paired with the wasm module they were built for.
    digest = hashlib.sha256((directory / "game.js").read_bytes())
    with packed.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    template = (ROOT / "site/player/index.html").read_text()
    (directory / "index.html").write_text(
        template.replace("@BUILD@", digest.hexdigest()[:16])
        .replace("@TITLE@", GAMES[game])
        .replace("@SIZE@", str(size))
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", action="store_true", help="Print required wasm-bindgen version")
    parser.add_argument("--out", type=Path, default=BUILD / "play")
    parser.add_argument("games", nargs="*", metavar="GAME")
    args = parser.parse_args()
    if set(args.games) - GAMES.keys():
        parser.error("Choose from " + ", ".join(GAMES))
    if args.version:
        print(version())
        return
    if subprocess.check_output(["wasm-bindgen", "--version"], text=True).split()[1] != version():
        raise SystemExit(f"Install wasm-bindgen-cli {version()} to match Cargo.lock")
    for game in args.games or GAMES:
        old = args.out / game
        if old.is_symlink() or (
            old.exists() and not all((old / f).is_file() for f in ("game.bin", "game.js", "index.html"))
        ):
            raise SystemExit(f"Refusing to replace an unrelated directory: {old}")
        run(
            "cargo",
            "build",
            "--locked",
            "--target-dir",
            BUILD,
            "--release",
            "--target",
            TARGET,
            "-p",
            game,
            "--bin",
            game,
            "--no-default-features",
            "--features",
            "browser",
        )
        # Keep the previous build usable until both binding and validation finish.
        args.out.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=args.out) as tmp:
            stage = Path(tmp) / game
            stage.mkdir()
            package(game, stage)
            backup = Path(tmp) / "previous"
            if old.exists():
                old.rename(backup)
            try:
                stage.rename(old)
            except OSError:
                if backup.exists():
                    backup.rename(old)
                raise


if __name__ == "__main__":
    main()
