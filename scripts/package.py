#!/usr/bin/env python3
"""Make the files of a release for one target, and try them.

    cargo build --release --locked --target aarch64-apple-darwin
    python3 scripts/package.py aarch64-apple-darwin

The files go into `dist/`:

- The application with the window: a disk image for macOS, an installer for
  Windows, or an AppImage for Linux. It downloads the models itself.
- The archive of the engine, `imperator-engine-...`, for people who use a
  different window. It has the three programs without a window, the pictures
  of the pieces, the scripts that get the models, and the documents. The user
  downloads the models with `scripts/fetch_models.py`.

No file has Maia-3 or Stockfish in it. Each file has the licenses of all
parts.

`--try` extracts the archive into an empty folder, downloads the smallest
model and Stockfish there, and asks the engine for a move at a low level and
at a high level. It also looks into the package of the application.

The installer needs Inno Setup 6. The AppImage needs `mksquashfs`, and the
script downloads the part that starts it and checks its hash. On macOS,
`CODESIGN_IDENTITY` gives the name of a certificate. Without it, the
application has a local signature, and macOS asks the person before the first
start.
"""

import argparse
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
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
ID = "io.github.stiven_gjekaj.Imperator"
# The part of an AppImage that opens it, from the project AppImage.
RUNTIME = "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-"
RUNTIMES = {
    "x86_64": "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
    "aarch64": "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444",
}


def version() -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "(.+)"', text, re.MULTILINE)[1]


def built(target: str) -> Path:
    folder = ROOT / "target" / target / "release"
    return folder if folder.is_dir() else ROOT / "target" / "release"


def licenses(folder: Path) -> None:
    """Writes the license of each part: our own, the assets, and the crates."""
    folder.mkdir(parents=True, exist_ok=True)
    shutil.copy(ROOT / "LICENSE", folder / "LICENSE.txt")
    shutil.copy(ROOT / "assets" / "LICENSES.md", folder / "ASSETS.md")
    shutil.copytree(ROOT / "assets" / "licenses", folder, dirs_exist_ok=True)
    script = ROOT / "scripts" / "licenses.py"
    subprocess.run([sys.executable, script, "--texts", folder / "CRATES.txt"], check=True)


def run(*words) -> None:
    subprocess.run([str(word) for word in words], check=True)


def application(target: str) -> Path:
    """Makes the package of the application with the window."""
    (ROOT / "dist").mkdir(exist_ok=True)
    system = "macos" if "apple" in target else "windows" if "windows" in target else "linux"
    name = f"Imperator-{version()}-{system}-{target.split('-')[0]}"
    make = {"macos": disk_image, "windows": installer, "linux": app_image}[system]
    with tempfile.TemporaryDirectory() as temporary:
        return make(target, Path(temporary), name)


def disk_image(target: str, temporary: Path, name: str) -> Path:
    disk = temporary / "disk"
    contents = disk / "Imperator.app" / "Contents"
    resources = contents / "Resources"
    (contents / "MacOS").mkdir(parents=True)
    resources.mkdir()
    shutil.copy(built(target) / "imperator", contents / "MacOS")
    shutil.copy(ROOT / "assets/icon/imperator.icns", resources)
    shutil.copytree(ROOT / "assets/templates", resources / "assets/templates")
    licenses(resources / "licenses")
    plist = (ROOT / "packaging/Info.plist").read_text(encoding="utf-8")
    facts = subprocess.run(
        ["vtool", "-show-build", contents / "MacOS/imperator"],
        check=True, capture_output=True, text=True,
    ).stdout
    oldest = re.search(r"minos ([\d.]+)", facts)[1]
    plist = plist.replace("@VERSION@", version()).replace("@SYSTEM@", oldest)
    (contents / "Info.plist").write_text(plist, encoding="utf-8")
    sign = os.environ.get("CODESIGN_IDENTITY")
    options = ["--options", "runtime", "--timestamp"] if sign else []
    run("codesign", "--force", *options, "--sign", sign or "-", contents.parent)
    run("codesign", "--verify", "--strict", contents.parent)
    (disk / "Applications").symlink_to("/Applications")
    image = ROOT / "dist" / f"{name}.dmg"
    run("hdiutil", "create", "-quiet", "-ov", "-volname", "Imperator",
        "-srcfolder", disk, "-fs", "HFS+", "-format", "ULMO", image)
    return image


def installer(target: str, temporary: Path, name: str) -> Path:
    files = temporary / "files"
    files.mkdir()
    shutil.copy(built(target) / "imperator.exe", files)
    shutil.copy(ROOT / "LICENSE", files / "LICENSE.txt")
    shutil.copytree(ROOT / "assets/templates", files / "assets/templates")
    licenses(files / "licenses")
    compiler = shutil.which("iscc") or r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
    run(compiler, "/Qp", f"/DVersion={version()}", f"/DFiles={files}", f"/DBaseName={name}",
        f"/DOut={ROOT / 'dist'}", f"/DIcon={ROOT / 'assets/icon/imperator.ico'}",
        ROOT / "packaging/imperator.iss")
    return ROOT / "dist" / f"{name}.exe"


def app_image(target: str, temporary: Path, name: str) -> Path:
    folder = temporary / "folder"
    share = folder / "usr/share"
    (folder / "usr/bin").mkdir(parents=True)
    shutil.copy(built(target) / "imperator", folder / "usr/bin")
    shutil.copy(ROOT / "packaging/AppRun", folder)
    entry = ROOT / f"packaging/{ID}.desktop"
    facts = ROOT / f"packaging/{ID}.metainfo.xml"
    for path, part in [(entry, "applications"), (facts, "metainfo")]:
        (share / part).mkdir(parents=True)
        shutil.copy(path, share / part)
    shutil.copy(entry, folder)
    for picture in (ROOT / "assets/icon/png").glob("*.png"):
        size = f"{picture.stem}x{picture.stem}"
        place = share / "icons/hicolor" / size / "apps"
        place.mkdir(parents=True)
        shutil.copy(picture, place / f"{ID}.png")
    shutil.copy(ROOT / "assets/icon/png/256.png", folder / f"{ID}.png")
    (folder / ".DirIcon").symlink_to(f"{ID}.png")
    licenses(share / "licenses/imperator")

    machine = target.split("-")[0]
    with urllib.request.urlopen(RUNTIME + machine, timeout=60) as answer:
        runtime = answer.read()
    if hashlib.sha256(runtime).hexdigest() != RUNTIMES[machine]:
        sys.exit("the part that starts the AppImage has a wrong hash")
    files = temporary / "files"
    run("mksquashfs", folder, files, "-root-owned", "-noappend", "-quiet",
        "-comp", "zstd", "-Xcompression-level", "19")
    image = ROOT / "dist" / f"{name}.AppImage"
    image.write_bytes(runtime + files.read_bytes())
    image.chmod(0o755)
    return image


def package(target: str) -> Path:
    suffix = ".exe" if "windows" in target else ""
    name = f"imperator-engine-{version()}-{target}"
    with tempfile.TemporaryDirectory() as temporary:
        folder = Path(temporary) / name
        for file in FILES:
            (folder / file).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / file, folder / file)
        for part in FOLDERS:
            shutil.copytree(ROOT / part, folder / part)
        licenses(folder / "licenses")
        for program in PROGRAMS:
            shutil.copy(built(target) / (program + suffix), folder)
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


def open_application(package: Path) -> None:
    """Looks at the package as a person gets it."""
    # The limit of docs/SPEC.md for the download, without the models.
    size = package.stat().st_size
    print(f"{package.name} has {size / 1e6:.1f} MB")
    if size > 60e6:
        sys.exit("the download is larger than 60 MB")
    with tempfile.TemporaryDirectory() as temporary:
        place = Path(temporary)
        if package.suffix == ".dmg":
            run("hdiutil", "attach", "-quiet", "-nobrowse", "-readonly",
                "-mountpoint", place, package)
            try:
                run("codesign", "--verify", "--strict", place / "Imperator.app")
                run(place / "Imperator.app/Contents/MacOS/imperator", "--version")
            finally:
                run("hdiutil", "detach", "-quiet", place)
        elif package.suffix == ".exe":
            run(package, "/VERYSILENT", "/SUPPRESSMSGBOXES", "/CURRENTUSER", f"/DIR={place / 'app'}")
            run(place / "app" / "imperator.exe", "--version")
            run(place / "app" / "unins000.exe", "/VERYSILENT", "/SUPPRESSMSGBOXES")
        else:
            subprocess.run([package, "--appimage-extract"], check=True, cwd=place,
                           stdout=subprocess.DEVNULL)
            run(place / "squashfs-root" / "AppRun", "--version")


def main():
    parser = argparse.ArgumentParser(description="Make the files of a release.")
    parser.add_argument("target", help="the Rust target, such as aarch64-apple-darwin")
    parser.add_argument("--try", dest="attempt", action="store_true", help="try it")
    arguments = parser.parse_args()
    archive = package(arguments.target)
    window = application(arguments.target)
    print(archive)
    print(window)
    if arguments.attempt:
        attempt(archive)
        open_application(window)


if __name__ == "__main__":
    main()
