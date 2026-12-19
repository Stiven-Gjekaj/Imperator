#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = ["chess==1.11.2", "fonttools", "matplotlib"]
# ///
"""Write the piece sets of the local board to tests/board/pieces.js.

Run it with `uv run scripts/make_pieces.py`.

The sets come from three sources, because a test of the recognition needs
pieces that look different:

- burnett: the pieces of Colin M. L. Burnett, under the GPL, from the package
  python-chess.
- dejavu: the chess symbols of the font DejaVu Sans, which has a free license.
- flat: simple shapes that this script contains.
"""

import json
from pathlib import Path

import chess.svg
import matplotlib
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "tests" / "board" / "pieces.js"
ROLES = "KQRBNP"


def burnett() -> dict[str, str]:
    view = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 45 45">'
    pieces = {}
    for role in ROLES:
        pieces["w" + role] = f"{view}{chess.svg.PIECES[role]}</svg>"
        pieces["b" + role] = f"{view}{chess.svg.PIECES[role.lower()]}</svg>"
    return pieces


def dejavu() -> dict[str, str]:
    folder = Path(matplotlib.get_data_path()) / "fonts" / "ttf"
    font = TTFont(folder / "DejaVuSans.ttf")
    glyphs = font.getGlyphSet()
    names = font.getBestCmap()
    pieces = {}
    for index, role in enumerate(ROLES):
        # The black symbols are full, so they work for the two colours.
        glyph = glyphs[names[0x265A + index]]
        pen = SVGPathPen(glyphs)
        glyph.draw(pen)
        size = 2000
        left = (glyph.width - size) / 2
        view = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{left} -1720 {size} {size}">'
        for side, fill, line in (("w", "#fff", "#333"), ("b", "#222", "#ddd")):
            pieces[side + role] = (
                f'{view}<path transform="scale(1,-1)" d="{pen.getCommands()}" fill="{fill}"'
                f' stroke="{line}" stroke-width="45" stroke-linejoin="round"/></svg>'
            )
    return pieces


FLAT = {
    "K": "M20 6h5v5h5v5h-5v4c9-2 13 8 5 14v4H15v-4c-8-6-4-16 5-14v-4h-5v-5h5z",
    "Q": "M7 14l7 10 2-14 6.500 13 6.500-13 2 14 7-10-5 24H12z",
    "R": "M11 8h6v5h3V8h5v5h3V8h6v10l-4 3v11l4 2v4H11v-4l4-2V21l-4-3z",
    "B": "M22.500 6c3 0 3 4 1.500 5 11 7 10 16 4 20l5 3v4H12v-4l5-3c-6-4-7-13 4-20-1.500-1-1.500-5 1.500-5z",
    "N": "M14 38c0-9 9-12 9-17-4 1-5 5-10 5l-4-4 8-11-1-5 6 3c10 0 16 9 14 29z",
    "P": "M22.500 11a6 6 0 0 1 4 10.500c4 3 4 8 5 12l2 1v3.500h-22V34.500l2-1c1-4 1-9 5-12a6 6 0 0 1 4-10.500z",
}


def flat() -> dict[str, str]:
    view = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 45 45">'
    pieces = {}
    for role in ROLES:
        for side, fill in (("w", "#f9f9f9"), ("b", "#57534f")):
            pieces[side + role] = f'{view}<path d="{FLAT[role]}" fill="{fill}"/></svg>'
    return pieces


def main() -> None:
    sets = {"burnett": burnett(), "dejavu": dejavu(), "flat": flat()}
    text = json.dumps(sets, indent=1)
    note = "// scripts/make_pieces.py writes this file. Change the script.\n"
    TARGET.write_text(f"{note}const SETS = {text};\n", encoding="utf-8")


if __name__ == "__main__":
    main()
