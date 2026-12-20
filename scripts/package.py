#!/usr/bin/env python3
"""Make the archive of a release for one target, and try the archive.

    cargo build --release --locked --target aarch64-apple-darwin
    python3 scripts/package.py aarch64-apple-darwin

The archive goes into `dist/`. It has the three programs, the pictures of the
pieces, the scripts that get the models, and the documents. It does not have
Maia-3 or Stockfish. The user downloads them with `scripts/fetch_models.py`.

`--try` extracts the archive into an empty folder, downloads the smallest
model and Stockfish there, and asks the engine for a move at a low level and
at a high level.
"""

import argparse
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PROGRAMS = ["imperator-uci", "imperator-otb", "imperator-cli"]
FILES = [
    "LICENSE",
    "README.md",
    "CHANGELOG.md",
    "PROGRESS.md",
    "docs/decisions.md",
    "assets/banner.svg",
    "scripts/fetch_models.py",
    "scripts/make_fp32.py",
]
FOLDERS = ["assets/templates"]


def version() -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "(.+)"', text, re.MULTILINE)[1]


def package(target: str) -> Path:
    built = ROOT / "target" / target / "release"
    suffix = ".exe" if "windows" in target else ""
    name = f"imperator-{version()}-{target}"
    with tempfile.TemporaryDirectory() as temporary:
        folder = Path(temporary) / name
        for file in FILES:
            (folder / file).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / file, folder / file)
        for part in FOLDERS:
            shutil.copytree(ROOT / part, folder / part)
        for program in PROGRAMS:
            shutil.copy(built / (program + suffix), folder)
        # ONNX Runtime can need a library next to the program on Windows.
        for library in built.glob("*.dll"):
            shutil.copy(library, folder)
        form = "zip" if suffix else "gztar"
        return Path(shutil.make_archive(ROOT / "dist" / name, form, temporary, name))


def ask(engine: Path, elo: int) -> str:
    """Asks the engine for a first move."""
    process = subprocess.Popen(
        [engine], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
    )
    process.stdin.write(
        f"uci\nsetoption name UCI_Elo value {elo}\nisready\n"
        "position startpos\ngo depth 1\n"
    )
    process.stdin.flush()
    for line in process.stdout:
        if line.startswith("bestmove "):
            process.communicate("quit\n", timeout=60)
            return line.split()[1]
    sys.exit(f"the engine stopped at level {elo} and gave no move")


def attempt(archive: Path) -> None:
    with tempfile.TemporaryDirectory() as temporary:
        shutil.unpack_archive(archive, temporary)
        (folder,) = Path(temporary).iterdir()
        suffix = ".exe" if archive.suffix == ".zip" else ""
        script = folder / "scripts" / "fetch_models.py"
        subprocess.run([sys.executable, script, "--size", "5m"], check=True)
        for program in PROGRAMS[1:]:
            subprocess.run([folder / (program + suffix), "--version"], check=True)
        for elo in (1500, 2800):
            print(f"level {elo} plays {ask(folder / ('imperator-uci' + suffix), elo)}")


def main():
    parser = argparse.ArgumentParser(description="Make the archive of a release.")
    parser.add_argument("target", help="the Rust target, such as aarch64-apple-darwin")
    parser.add_argument("--try", dest="attempt", action="store_true", help="try it")
    arguments = parser.parse_args()
    archive = package(arguments.target)
    print(archive)
    if arguments.attempt:
        attempt(archive)


if __name__ == "__main__":
    main()
