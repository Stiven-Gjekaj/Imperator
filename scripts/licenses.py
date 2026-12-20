"""Collect the licenses of all crates in the application.

This writes `assets/CRATES.txt`, the list that the application shows. With
`--check` it writes nothing, and it fails if the list is old. With `--texts` it
writes the text of each license into one file for a package.

    python3 scripts/licenses.py
    python3 scripts/licenses.py --check
    python3 scripts/licenses.py --texts dist/CRATE-LICENSES.txt
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIST = ROOT / "assets/CRATES.txt"
NAMES = ("license", "licence", "copying", "copyright", "notice", "unlicense")


# The systems that get a package.
TARGETS = (
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
)


def cargo(*words: str) -> str:
    """Run cargo and give its answer."""
    order = ["cargo", *words, "--locked"]
    run = subprocess.run(order, cwd=ROOT, check=True, capture_output=True)
    return run.stdout.decode("utf-8")


def crates() -> list:
    """Give each crate that a package can have inside it.

    The tree knows the features for each system. A crate that only a test or
    the build uses is not in it.
    """
    used = set()
    for target in TARGETS:
        tree = ["tree", "--workspace", "-e", "normal", "--target", target]
        for line in cargo(*tree, "--prefix", "none", "-f", "{p}").splitlines():
            if line:
                name, version = line.split()[:2]
                used.add((name, version.removeprefix("v")))
    data = json.loads(cargo("metadata", "--format-version", "1"))
    found = [
        one
        for one in data["packages"]
        if one["source"] and (one["name"], one["version"]) in used
    ]
    return sorted(found, key=lambda one: (one["name"], one["version"]))


def license_of(crate: dict) -> str:
    """Give the license as the crate tells it."""
    text = crate["license"] or f"see {crate['license_file']}"
    return " ".join(text.replace("/", " OR ").split())


def files(crate: dict) -> list:
    """Give the files of a crate that have a license."""
    folder = Path(crate["manifest_path"]).parent
    # Some crates have the code of a different project in `upstream`.
    folders = [one for one in (folder, folder / "upstream") if one.is_dir()]
    return sorted(
        path
        for one in folders
        for path in one.iterdir()
        if path.is_file() and path.name.lower().startswith(NAMES)
    )


def texts(found: list) -> str:
    """Write each text one time, with the crates that use it."""
    users: dict = {}
    none = []
    for crate in found:
        name = f"{crate['name']} {crate['version']}"
        all_files = files(crate)
        if not all_files:
            none.append(f"{name}: {license_of(crate)}, {crate['repository']}")
        for path in all_files:
            text = path.read_text(encoding="utf-8", errors="replace").strip()
            users.setdefault(text, []).append(name)
    line = "=" * 78
    parts = [
        f"{line}\n{', '.join(dict.fromkeys(names))}\n{line}\n\n{text}\n"
        for text, names in users.items()
    ]
    if none:
        head = "These crates name their license only. The folder licenses has the text."
        parts.append(f"{line}\n{head}\n{line}\n\n" + "\n".join(none) + "\n")
    return "\n".join(parts)


def main(words: list) -> int:
    """Run the script."""
    found = crates()
    lines = [f"{one['name']} {one['version']}: {license_of(one)}" for one in found]
    text = "\n".join(lines) + "\n"
    if words == ["--check"]:
        if LIST.exists() and LIST.read_text(encoding="utf-8") == text:
            print(f"The list has all {len(found)} crates.")
            return 0
        print("The list is old. Start: python3 scripts/licenses.py")
        return 1
    if words[:1] == ["--texts"]:
        Path(words[1]).write_text(texts(found), encoding="utf-8")
        return 0
    LIST.write_text(text, encoding="utf-8")
    print(f"{len(found)} crates are in {LIST.relative_to(ROOT)}.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
