#!/usr/bin/env python3
"""Downloads the Maia-3 models and Stockfish into the `models` folder.

Run it from any folder:

    python3 scripts/fetch_models.py                 the 79M model and Stockfish
    python3 scripts/fetch_models.py --size 5m       a smaller model
    python3 scripts/fetch_models.py --fastchess     also the match program
    python3 scripts/fetch_models.py --check         no download, only a check

Each download has a fixed version and a fixed SHA-256 hash. The script refuses
a file with a different hash. It does not download a correct file again.

The authors of Maia-3 publish PyTorch files only. The ONNX files come from
https://huggingface.co/bqrio/maia3-onnx, which converts them. Maia-3 has the
AGPL-3.0 license. Stockfish has the GPL-3.0 license.

Only the calibration needs fastchess. It has the MIT license.
"""

import argparse
import hashlib
import platform
import shutil
import sys
import tarfile
import tempfile
import urllib.request
import zipfile
from pathlib import Path
from typing import NamedTuple

MODELS = Path(__file__).resolve().parent.parent / "models"

MAIA_URL = (
    "https://huggingface.co/bqrio/maia3-onnx/resolve/"
    "923df9a2e9396b54a09b168bb858ebbd5e5b76bc/"
)
MAIA = {
    "5m": {
        "maia3-5m.fp16.onnx": "ca22fc3031975932e693f9758149302efc177749165443ed52de828add8864fa",
        "maia3-5m.fp32.onnx": "02944645ab2454f628aa814887e5d4bdcd1b4f58b1aed6cfdbd1bbfbc55b7e4a",
    },
    "23m": {
        "maia3-23m.fp16.onnx": "c093e4c54ead1ca51a4a52135c0f21f64b8639a0469d128fea0d0cdeb6fac1c7",
        "maia3-23m.fp32.onnx": "b0469eda3eba7b934de4c7356768f0dc4fd640aa45ae5df031cd1efd6b63545d",
    },
    "79m": {
        "maia3-79m.fp16.onnx": "f0a383dbca0223dd9101bcc45a4094aaecfa45d535fc89b0064cdbbe30f06243",
        # This file also sees the last positions of the game. The others see
        # only the position now.
        "maia3-79m.fp16.history.onnx": "7cbad622698119e446a86ba9be8b50c0164c1755c8ac8a3a8fea478859f1df51",
        "maia3-79m.fp32.onnx": "fbdf7d32b41184c1fb6f352ed901c4cf1b60e93a71b6708c5e9e4c7ca0805c04",
    },
}


class Build(NamedTuple):
    """One archive with a program. `name` is the file without its suffix."""

    name: str
    suffix: str
    sha256: str


class Tool(NamedTuple):
    """A program that the script can download."""

    name: str
    url: str
    license: str
    builds: dict


STOCKFISH = Tool(
    "stockfish",
    "https://github.com/official-stockfish/Stockfish/releases/download/sf_19/",
    "stockfish/Copying.txt",
    {
        ("darwin", "arm64"): Build(
            "stockfish-macos-universal",
            ".tar.gz",
            "a1f0e3bcc5a6927a11fe6fc8e54a779754645f3c2bae2cf13420fd1957adaa77",
        ),
        ("linux", "x86-64"): Build(
            "stockfish-linux-x86-64-universal",
            ".tar.gz",
            "9defc0d4e55d49c65a6d042f3e571a39fcea499ade6dbe741b53b8c65e03611f",
        ),
        ("linux", "arm64"): Build(
            "stockfish-linux-arm64-universal",
            ".tar.gz",
            "fe26cfd1d9db4c8af3d21e24d9ff34cacb31c1f940085a7583da11796f2bac01",
        ),
        ("windows", "x86-64"): Build(
            "stockfish-windows-x86-64-universal",
            ".zip",
            "3c8bf1f9ea66a09350a40df4f632288285ac206d99f33ab5842c408fc30b48a7",
        ),
        ("windows", "arm64"): Build(
            "stockfish-windows-arm64-universal",
            ".zip",
            "8372ad3f0d7276deb2c70f801f541ec7db463219fc6d9c7592864e542aa4f401",
        ),
    },
)
STOCKFISH.builds[("darwin", "x86-64")] = STOCKFISH.builds[("darwin", "arm64")]

FASTCHESS = Tool(
    "fastchess",
    "https://github.com/Disservin/fastchess/releases/download/v1.8.3-alpha/",
    "{build}/LICENSE",
    {
        ("darwin", "arm64"): Build(
            "fastchess-mac-arm64",
            ".tar",
            "f7a812354d5c5944c0c8070c6fc492077589f98560412a977bb077cee4f441d8",
        ),
        ("linux", "x86-64"): Build(
            "fastchess-linux-x86-64",
            ".tar",
            "7ab4879eda78de88f210d87c04c65f9ea274d20e18d4f1745c6a3ddd8ef35d7e",
        ),
        ("windows", "x86-64"): Build(
            "fastchess-windows-x86-64",
            ".zip",
            "e4c66cceec4122d0638022da55e6841487a1dd9a4819685893749dbd7c645033",
        ),
    },
)


class FetchError(Exception):
    """A problem that the user can read."""


def find_build(tool, system, machine):
    """The archive of a tool for a platform."""
    cpu = {"amd64": "x86-64", "x86_64": "x86-64", "aarch64": "arm64"}
    machine = machine.lower()
    key = (system.lower(), cpu.get(machine, machine))
    if key not in tool.builds:
        raise FetchError(f"There is no {tool.name} archive for {system} on {machine}.")
    return tool.builds[key]


def members(tool, build, suffix):
    """The program and the license in the archive of a tool."""
    if tool is STOCKFISH:
        return f"stockfish/{build.name}{suffix}", tool.license
    return f"{build.name}/{tool.name}{suffix}", tool.license.format(build=build.name)


def matches(path, sha256):
    """True if the file exists and has the hash."""
    if not path.is_file():
        return False
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest() == sha256


def download(url, target, sha256):
    """Downloads a file. It returns False if the correct file is there."""
    if matches(target, sha256):
        return False
    target.parent.mkdir(parents=True, exist_ok=True)
    part = target.with_name(target.name + ".part")
    try:
        with urllib.request.urlopen(url) as response, part.open("wb") as file:
            shutil.copyfileobj(response, file, 1 << 20)
        if not matches(part, sha256):
            raise FetchError(f"{url} does not have the expected hash.")
        part.replace(target)
    except OSError as error:
        raise FetchError(f"The download of {url} failed: {error}") from error
    finally:
        part.unlink(missing_ok=True)
    return True


def extract(archive, program, license, target):
    """Takes a program and its license out of an archive."""
    target.parent.mkdir(parents=True, exist_ok=True)
    wanted = {program: target, license: target.parent / Path(license).name}
    for member, path in wanted.items():
        if archive.suffix == ".zip":
            with zipfile.ZipFile(archive) as file, file.open(member) as source:
                save(source, path)
        else:
            with tarfile.open(archive) as file, file.extractfile(member) as source:
                save(source, path)
    target.chmod(0o755)


def save(source, path):
    with path.open("wb") as file:
        shutil.copyfileobj(source, file)


def fetch_tool(tool, folder, check):
    build = find_build(tool, platform.system(), platform.machine())
    suffix = ".exe" if platform.system() == "Windows" else ""
    target = folder / f"{tool.name}{suffix}"
    # The hash is for the archive, so this file records which archive is here.
    stamp = folder / "archive.sha256"
    if target.is_file() and stamp.is_file() and stamp.read_text() == build.sha256:
        print(f"present  {target.name}")
        return True
    if check:
        print(f"missing  {target.name}")
        return False
    with tempfile.TemporaryDirectory() as temporary:
        archive = Path(temporary) / (build.name + build.suffix)
        download(tool.url + archive.name, archive, build.sha256)
        extract(archive, *members(tool, build, suffix), target)
    stamp.write_text(build.sha256)
    print(f"fetched  {target.name}")
    return True


def fetch_maia(folder, size, check):
    complete = True
    for name, sha256 in MAIA[size].items():
        if check:
            present = matches(folder / name, sha256)
            complete = complete and present
            print(f"{'present' if present else 'missing'}  {name}")
        else:
            new = download(MAIA_URL + name, folder / name, sha256)
            print(f"{'fetched' if new else 'present'}  {name}")
    return complete


def main():
    parser = argparse.ArgumentParser(
        description="Download the Maia-3 models and Stockfish into the models folder."
    )
    parser.add_argument("--size", choices=MAIA, default="79m", help="the Maia-3 size")
    parser.add_argument(
        "--fastchess", action="store_true", help="also get the match program"
    )
    parser.add_argument("--check", action="store_true", help="only check the files")
    arguments = parser.parse_args()
    try:
        complete = fetch_maia(MODELS, arguments.size, arguments.check)
        for tool in (STOCKFISH, FASTCHESS):
            if tool is STOCKFISH or arguments.fastchess:
                there = fetch_tool(tool, MODELS / tool.name, arguments.check)
                complete = complete and there
    except FetchError as error:
        sys.exit(str(error))
    sys.exit(0 if complete else 1)


if __name__ == "__main__":
    main()
