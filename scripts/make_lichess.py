#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow==12.0.0", "resvg-py==0.2.4"]
# ///
"""Take the pieces, the boards, and the sounds of Lichess with a free license.

Get the files of https://github.com/lichess-org/lila at the commit `COMMIT`.
Then run `uv run scripts/make_lichess.py <folder of lila>`. The script needs
`ffmpeg` for the sounds. It writes `assets/pieces/`, `assets/boards/`,
`assets/sounds/`, and the Lichess part of `assets/boards.json`.

`COPYING.md` of lila gives the license of each file. This script has a fixed
list of names, so a set with another license never comes in. The changes are:

- mono has one picture for the two sides. The script makes a white piece and
  a black piece of it, with a border.
- A board with two plain colors becomes two colors and no picture.
- newspaper becomes a PNG picture.
- The sounds become WAV files with one channel and less volume.
"""

import io
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

import resvg_py
from PIL import Image, ImageStat

COMMIT = "f821455a3f04bf47ddf20845d6c79c9d10a106bf"
ASSETS = Path(__file__).resolve().parent.parent / "assets"

PIECES = (
    "merida", "mpchess", "chessnut", "letter", "pirouetti", "pixel", "shapes",
    "rhosgfx", "fantasy", "spatial", "celtic", "kiwen-suwi", "firi",
)
PLAIN = ("blue.png", "brown.png", "green.png", "ic.png", "purple.png", "ncf-board.png")
PICTURES = (
    "blue2.jpg", "blue3.jpg", "blue-marble.jpg", "canvas2.jpg", "green-plastic.png",
    "grey.jpg", "horsey.jpg", "leather.jpg", "maple.jpg", "maple2.jpg", "marble.jpg",
    "metal.jpg", "newspaper.png", "olive.jpg", "pink-pyramid.png", "purple-diag.png",
    "wood.jpg", "wood2.jpg", "wood3.jpg", "wood4.jpg",
)
NAMES = {"ic": "IC", "ncf-board": "NCF"}
SOUNDS = ("futuristic", "nes", "piano", "sfx")
EVENTS = {
    "move": "Move",
    "capture": "Capture",
    "check": "Check",
    "end": "GenericNotify",
    "low_time": "LowTime",
}
# The peak of our own sounds, in decibels.
PEAK = -12.0


def source(folder: Path, name: str) -> Path:
    """A real file of lila. A link can go to a file with another license."""
    path = folder / "public" / name
    if path.is_symlink() or not path.is_file():
        raise SystemExit(f"{path} is not a file")
    return path


def mono(text: str, white: bool) -> str:
    """A piece with a color and with a border around it."""
    start, rest = text.split(">", 1)
    shapes = rest.removesuffix("</svg>")
    fill, edge = ("#fff", "#222") if white else ("#333", "#eee")
    border = re.sub(r' stroke-width="[\d.]+"', "", shapes).replace("#888", edge)
    border = f'<g stroke-linejoin="round" stroke-width="3.5">{border}</g>'
    return f"{start}>{border}{shapes.replace('#888', fill)}</svg>"


def pieces(folder: Path) -> None:
    for name in (*PIECES, "mono"):
        out = ASSETS / "pieces" / name
        out.mkdir(parents=True, exist_ok=True)
        for side in "wb":
            for role in "KQRBNP":
                piece = out / f"{side}{role}.svg"
                if name == "mono":
                    text = source(folder, f"piece/mono/{role}.svg").read_text("utf-8").strip()
                    piece.write_text(mono(text, side == "w") + "\n", "utf-8")
                else:
                    shutil.copyfile(source(folder, f"piece/{name}/{side}{role}.svg"), piece)


def colors(image: Image.Image) -> dict[str, str]:
    """The mean colors of the squares, and the signs of Lichess."""
    image = image.convert("RGB").resize((800, 800), Image.Resampling.BOX)
    means = []
    for shade in (0, 1):
        total = [0.0, 0.0, 0.0]
        for index in range(64):
            x, y = index % 8, index // 8
            if (x + y) % 2 == shade:
                square = image.crop((x * 100 + 15, y * 100 + 15, x * 100 + 85, y * 100 + 85))
                total = [a + b / 32 for a, b in zip(total, ImageStat.Stat(square).mean)]
        means.append(total)
    light, dark = means
    if sum(light) <= sum(dark):
        raise SystemExit("the first square of a board is not light")
    # A green sign is not clear on a green board.
    green = dark[1] > dark[0] + 8 and dark[1] > dark[2] + 8
    return {
        "light": "#" + "".join(f"{round(value):02x}" for value in light),
        "dark": "#" + "".join(f"{round(value):02x}" for value in dark),
        "last_move": "#009bc769" if green else "#9bc70069",
        "selected": "#14551e80",
        "check": "#e0342f",
        "legal": "#14551e80",
        "premove": "#141e5580",
        "arrow": "#15781bcc",
        "circle": "#15781bcc",
    }


def boards(folder: Path) -> None:
    out = ASSETS / "boards"
    out.mkdir(parents=True, exist_ok=True)
    made = []
    for file in sorted((*PLAIN, *PICTURES)):
        name = file.split(".")[0]
        if name == "newspaper":
            svg = source(folder, "images/board/svg/newspaper.svg").read_text("utf-8")
            png = bytes(resvg_py.svg_to_bytes(svg_string=svg, width=1024, height=1024))
            image = Image.open(io.BytesIO(png)).convert("RGB")
            image.quantize(32).save(out / file, optimize=True)
        else:
            image = Image.open(source(folder, f"images/board/{file}"))
            if file in PICTURES:
                shutil.copyfile(image.filename, out / file)
        board = {
            "id": name,
            "name": NAMES.get(name, name.replace("-", " ").capitalize()),
            "pieces": "classic",
            "colors": colors(image),
        }
        if file in PICTURES:
            board["picture"] = file
        made.append(board)
    path = ASSETS / "boards.json"
    names = {board["id"] for board in made}
    own = [board for board in json.loads(path.read_text("utf-8")) if board["id"] not in names]
    path.write_text(json.dumps(own + made, indent=2) + "\n", "utf-8")


def sounds(folder: Path) -> None:
    for name in SOUNDS:
        out = ASSETS / "sounds" / name
        out.mkdir(parents=True, exist_ok=True)
        for event, file in EVENTS.items():
            path = source(folder, f"sound/{name}/{file}.ogg")
            tool = ["ffmpeg", "-hide_banner", "-nostdin", "-i", str(path), "-ac", "1"]
            report = subprocess.run(
                [*tool, "-af", "volumedetect", "-f", "null", "-"],
                check=True, capture_output=True, text=True,
            ).stderr
            peak = float(re.search(r"max_volume: (-?[\d.]+) dB", report)[1])
            change = (
                f"volume={PEAK - peak:.1f}dB,areverse,"
                "silenceremove=start_periods=1:start_threshold=-60dB,"
                "afade=t=in:d=0.005,areverse"
            )
            subprocess.run(
                [*tool, "-loglevel", "error", "-y", "-af", change, "-ar", "44100",
                 "-c:a", "pcm_s16le", "-map_metadata", "-1", "-bitexact",
                 str(out / f"{event}.wav")],
                check=True,
            )


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    folder = Path(sys.argv[1])
    commit = subprocess.run(
        ["git", "-C", str(folder), "rev-parse", "HEAD"],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    if commit != COMMIT:
        raise SystemExit(f"this is commit {commit}, and the licenses are known for {COMMIT}")
    pieces(folder)
    boards(folder)
    sounds(folder)


if __name__ == "__main__":
    main()
