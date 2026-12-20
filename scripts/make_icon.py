#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow==12.0.0", "resvg-py==0.2.4"]
# ///
"""Write the icon of the application from `assets/logo.svg`.

Run it with `uv run scripts/make_icon.py`. It writes into `assets/icon/`:

- `imperator.icns` for macOS. The tile has free space around it, as the
  other icons of macOS.
- `imperator.ico` for Windows, with the sizes from 16 to 256.
- `imperator.svg` and `png/<size>.png` for Linux.

The laurel is not clear in a small icon. Thus the icons with 48 pixels or
less have a larger king and no laurel.
"""

import io
import re
from pathlib import Path

import resvg_py
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "icon"
SMALL = 48
LINUX = (16, 24, 32, 48, 64, 128, 256, 512)
WINDOWS = (16, 20, 24, 32, 40, 48, 64, 128, 256)
MAC = (16, 32, 64, 128, 256, 512, 1024)


def large() -> str:
    logo = (ROOT / "assets" / "logo.svg").read_text()
    return re.sub(r"\n\s*<!--.*?-->", "", logo)


def small() -> str:
    """The logo with a larger king and no laurel."""
    logo, laurel = re.subn(
        r'<g fill="url\(#laurel\)".*?</g>\s*</g>\s*(?=<g transform="translate\(128 134\))',
        "", large(), flags=re.DOTALL,
    )
    logo, king = re.subn(
        r'translate\(128 134\) scale\(0\.88\) translate\(-128 -132\)',
        "translate(128 128) scale(1.3) translate(-128 -133)", logo,
    )
    if (laurel, king) != (1, 1):
        raise SystemExit("the logo has a new structure, so change this script")
    return logo


def paint(size: int, part: float = 1) -> Image.Image:
    """The icon with this size. The tile has this part of the side."""
    tile = round(size * part / 2) * 2
    svg = small() if size <= SMALL else large()
    png = resvg_py.svg_to_bytes(svg_string=svg, width=tile, height=tile)
    icon = Image.new("RGBA", (size, size))
    icon.paste(Image.open(io.BytesIO(bytes(png))), ((size - tile) // 2,) * 2)
    return icon


def main() -> None:
    (OUT / "png").mkdir(parents=True, exist_ok=True)
    (OUT / "imperator.svg").write_text(large())
    for size in LINUX:
        paint(size).save(OUT / "png" / f"{size}.png", optimize=True)

    windows = [paint(size) for size in WINDOWS]
    windows[-1].save(
        OUT / "imperator.ico",
        sizes=[(size, size) for size in WINDOWS],
        append_images=windows[:-1],
    )
    # Apple gives 824 of 1024 pixels to the tile. A small icon needs more.
    mac = [paint(size, 0.9 if size <= 32 else 824 / 1024) for size in MAC]
    mac[-1].save(OUT / "imperator.icns", append_images=mac[:-1])


if __name__ == "__main__":
    main()
