#!/usr/bin/env python3
"""Write the files for Homebrew, winget, and Flathub.

    python3 scripts/stores.py SHA256SUMS

`SHA256SUMS` comes from the release on GitHub, so start this script after the
release is public. The current folder must have the tag of the release. The
files go into `dist/stores/`, and a person sends them to each store:

- Homebrew: `imperator.rb` goes into the folder `Casks` of your own tap.
- winget: the three files go into a pull request to microsoft/winget-pkgs.
- Flathub: the two files go into a pull request to flathub/flathub.
"""

import json
import re
import shutil
import subprocess
import sys
import tomllib
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "packaging" / "stores"
VENDOR = "cargo/vendor"


def read_sums(text: str) -> dict:
    """The hash of each file in a list of `sha256sum`."""
    lines = [line.split(maxsplit=1) for line in text.splitlines() if line.strip()]
    return {name.lstrip("*"): value for value, name in lines}


def fill(text: str, values: dict) -> str:
    for name, value in values.items():
        text = text.replace(f"@{name}@", value)
    left = re.search(r"@[A-Z_]+@", text)
    if left:
        sys.exit(f"nothing gives a value for {left[0]}")
    return text


def crates(lock: str) -> list:
    """The sources of all crates, in the form that Flatpak reads."""
    sources = []
    for crate in tomllib.loads(lock)["package"]:
        if "source" not in crate:
            continue
        name, version, value = crate["name"], crate["version"], crate["checksum"]
        folder = f"{VENDOR}/{name}-{version}"
        sources.append({
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
            "sha256": value,
            "dest": folder,
        })
        sources.append({
            "type": "inline",
            "contents": json.dumps({"package": value, "files": {}}),
            "dest": folder,
            "dest-filename": ".cargo-checksum.json",
        })
    sources.append({
        "type": "inline",
        "contents": '[source.crates-io]\nreplace-with = "vendored-sources"\n\n'
        f'[source.vendored-sources]\ndirectory = "{VENDOR}"\n',
        "dest": "cargo",
        "dest-filename": "config.toml",
    })
    return sources


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    sums = read_sums(Path(sys.argv[1]).read_text(encoding="utf-8"))
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    version = cargo["workspace"]["package"]["version"]
    commit = subprocess.run(
        ["git", "rev-list", "-n", "1", f"v{version}"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    ).stdout.strip()
    values = {
        "VERSION": version,
        "DATE": date.today().isoformat(),
        "COMMIT": commit,
        "MACOS": sums[f"Imperator-{version}-macos-aarch64.dmg"],
        "WINDOWS": sums[f"Imperator-{version}-windows-x86_64.exe"].upper(),
    }
    out = ROOT / "dist" / "stores"
    shutil.rmtree(out, ignore_errors=True)
    for path in sorted(SOURCE.rglob("*.*")):
        target = out / path.relative_to(SOURCE)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(fill(path.read_text(encoding="utf-8"), values), encoding="utf-8")
        print(target.relative_to(ROOT))
    target = out / "flathub" / "cargo-sources.json"
    lock = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    target.write_text(json.dumps(crates(lock), indent=1) + "\n", encoding="utf-8")
    print(target.relative_to(ROOT))


if __name__ == "__main__":
    main()
