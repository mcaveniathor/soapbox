"""Build a generated client and server and inspect their desktop packages."""

import filecmp
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
GAME = ROOT / "target/starter-package/starter_test"
BUILD = ROOT / "target/debug"
SYSTEM, STEAM = {
    "linux": ("linux", "libsteam_api.so"),
    "win32": ("windows", "steam_api64.dll"),
    "darwin": ("macos", "libsteam_api.dylib"),
}[sys.platform]


def build(server):
    args = ["--no-default-features", "--features", "server", "--bin", "server"] if server else []
    subprocess.run(["cargo", "build", "--target-dir", BUILD.parent, *args], cwd=GAME, check=True)


def check(server):
    if SYSTEM == "windows":
        command = ["pwsh", "-File", "tools/package.ps1", "-Source", BUILD]
        if server:
            command.append("-Server")
    else:
        command = ["bash", "tools/package.sh", *(["--server"] if server else []), BUILD]
    subprocess.run(command, cwd=GAME, check=True)

    program = "server" if server else "starter_test"
    if SYSTEM == "windows":
        program += ".exe"
    expected = {
        program: BUILD / program,
        STEAM: BUILD / STEAM,
        "package-test-assets/maps/first.txt": GAME / "package-test-assets/maps/first.txt",
        "licenses/Game terms.txt": GAME / "terms.txt",
    }
    if not server:
        expected["FiraSans-License.txt"] = ROOT / "crates/soapbox/assets/fonts/FiraSans-License.txt"
    package = GAME / "dist" / (("server-" if server else "") + SYSTEM)
    with tempfile.TemporaryDirectory() as folder:
        # A symlink back to the build directory cannot travel with the game.
        copy = shutil.copytree(package, Path(folder) / "game", symlinks=True)
        files = {p.relative_to(copy).as_posix() for p in copy.rglob("*") if not p.is_dir()}
        if files != expected.keys():
            raise SystemExit(f"{package}: unexpected or missing files {files ^ expected.keys()}")
        for name, source in expected.items():
            if not source.stat().st_size or not filecmp.cmp(source, copy / name, shallow=False):
                raise SystemExit(f"{package}: wrong contents for {name}")
        if not os.access(copy / program, os.X_OK) or any(p.is_symlink() for p in copy.rglob("*")):
            raise SystemExit(f"{package}: expected a runnable program and no symlinks")


def main():
    # Windows can resolve a bare bash.exe to the WSL launcher before searching
    # PATH. Use the shell beside Git Bash's cygpath when running under Git Bash.
    cygpath = shutil.which("cygpath") if SYSTEM == "windows" else None
    bash = Path(cygpath).with_name("bash.exe") if cygpath else shutil.which("bash")
    if not bash:
        raise SystemExit("Run the package check from Bash (Git Bash on Windows).")
    env = dict(os.environ, OUT="package", DIMENSIONS="2D", ONLINE="true", STEAM="true", WEB="false")
    starter = subprocess.run(
        [bash, "tools/starter.sh", "metadata", "--no-deps", "--format-version=1"],
        cwd=ROOT,
        env=env,
        stdout=subprocess.PIPE,
    )
    if starter.returncode:
        sys.stderr.buffer.write(starter.stdout)
        starter.check_returncode()
    asset = GAME / "package-test-assets/maps/first.txt"
    asset.parent.mkdir(parents=True, exist_ok=True)
    asset.write_text("First level\n")
    (GAME / "terms.txt").write_text("Terms for the test game\n")
    script = GAME / "build.rs"
    files = '.with("package-test-assets").with_as("terms.txt", "licenses/Game terms.txt").copy();'
    script.write_text(script.read_text().replace(".copy();", files))
    # Exercise a dependency feature enabled directly by the game's defaults.
    manifest = GAME / "Cargo.toml"
    contents = manifest.read_text().replace('"soapbox/default-font", ', "")
    manifest.write_text(contents.replace('default = [', 'default = ["soapbox/default-font", '))
    stale = BUILD / "package-test-assets/maps/removed.txt"
    stale.parent.mkdir(parents=True, exist_ok=True)
    stale.write_text("No longer part of this game")
    build(server=False)
    build(server=True)
    # Packaging the client after the server must still include its font license.
    check(server=False)
    check(server=True)


if __name__ == "__main__":
    main()
