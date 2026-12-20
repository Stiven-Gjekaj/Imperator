#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = ["chess==1.11.2", "fonttools==4.60.1", "matplotlib==3.10.6"]
# ///
"""Write the piece sets and the board themes of the application.

Run it with `uv run scripts/make_sets.py`. It writes `assets/pieces/` and
`assets/boards.json`.

Each piece is one SVG file with a box of 45 by 45, and its name is the color
and the letter, for example `wK.svg`. The sets are:

- classic: the pieces of Colin M. L. Burnett, under the GPL, from the package
  python-chess.
- print: the chess symbols of the font DejaVu Sans, which has a free license.
- legion: flat shapes that this script contains.
- marble: pieces in the style of the logo that this script contains.

`assets/LICENSES.md` has the source and the license of each one.
"""

import json
from pathlib import Path

import chess.svg
import matplotlib
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
PIECES = ROOT / "assets" / "pieces"
BOARDS = ROOT / "assets" / "boards.json"
ROLES = "KQRBNP"
OPEN = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 45 45" width="45" height="45">'

Pieces = dict[str, str]


def num(value: float) -> str:
    """A number with no zeros that the file does not need."""
    return f"{value:.2f}".rstrip("0").rstrip(".")


def classic() -> Pieces:
    pieces = {}
    for role in ROLES:
        pieces["w" + role] = f"{OPEN}{chess.svg.PIECES[role]}</svg>"
        pieces["b" + role] = f"{OPEN}{chess.svg.PIECES[role.lower()]}</svg>"
    return pieces


def symbols() -> Pieces:
    folder = Path(matplotlib.get_data_path()) / "fonts" / "ttf"
    font = TTFont(folder / "DejaVuSans.ttf")
    glyphs = font.getGlyphSet()
    names = font.getBestCmap()
    # The symbols have one baseline, so one scale and one height fit them all.
    scale = 45 / 1990
    pieces = {}
    for index, role in enumerate(ROLES):
        # The black symbols are full, so they work for the two colors.
        glyph = glyphs[names[0x265A + index]]
        pen = SVGPathPen(glyphs, ntos=num)
        left = 22.5 - glyph.width * scale / 2
        glyph.draw(TransformPen(pen, (scale, 0, 0, -scale, left, 39)))
        path = pen.getCommands()
        for side, fill, line in (("w", "#ffffff", "#2b2b2b"), ("b", "#262626", "#e8e8e8")):
            pieces[side + role] = (
                f'{OPEN}<path d="{path}" fill="{fill}" stroke="{line}"'
                f' stroke-width="1.1" stroke-linejoin="round"/></svg>'
            )
    return pieces


# ------------------------------------------------------- the sets of this file

# The box of these drawings is 100 by 100. The middle is at 50.
Point = tuple[float, float]


def mirrored(start: Point, *steps: tuple[Point, ...]) -> str:
    """A closed path with the same left and right side.

    The steps go down the left side. A step with one point is a line, and a
    step with three points is a curve.
    """

    def text(points: list[Point]) -> str:
        letter = "L" if len(points) == 1 else "C"
        return letter + " ".join(f"{num(x)} {num(y)}" for x, y in points)

    def flip(point: Point) -> Point:
        return 100 - point[0], point[1]

    down, up, last = [], [], start
    for step in steps:
        down.append(text(list(step)))
        back = [*reversed(step[:-1]), last]
        up.append(text([flip(point) for point in back]))
        last = step[-1]
    x, y = flip(last)
    middle = f"L{num(x)} {num(y)}"
    return f"M{num(start[0])} {num(start[1])}{''.join(down)}{middle}{''.join(reversed(up))}Z"


LEGION_FOOT = "M27 79H73Q79 79 79 85V88Q79 91 76 91H24Q21 91 21 88V85Q21 79 27 79Z"
LEGION = {
    "K": (
        "M46 8H54V15H61V22H54V30H46V22H39V15H46Z",
        mirrored((50, 29), ((42, 25), (25, 27), (24, 41)), ((23, 53), (34, 59), (33, 76)), ((33, 79),)),
        LEGION_FOOT,
    ),
    "Q": (
        mirrored((50, 18), ((42, 43),), ((31, 23),), ((31, 46),), ((17, 32),), ((33, 76),), ((33, 79),)),
        *(f"M{num(x - 4.6)} {num(y)}a4.6 4.6 0 1 0 9.2 0a4.6 4.6 0 1 0 -9.2 0Z"
          for x, y in ((16, 30), (31, 20), (50, 14), (69, 20), (84, 30))),
        LEGION_FOOT,
    ),
    "R": (
        "M27 18H38V26H45V18H55V26H62V18H73V37L66 43L69 79H31L34 43L27 37Z",
        LEGION_FOOT,
    ),
    "B": (
        "M44.5 15a5.5 5.5 0 1 0 11 0a5.5 5.5 0 1 0 -11 0Z",
        mirrored((50, 19), ((40, 25), (28, 38), (29, 50)), ((30, 58), (36, 61), (36, 64)),
                 ((37, 70), (35, 76), (33, 79))),
        LEGION_FOOT,
    ),
    "N": (
        "M31 79C30 64 47 59 48 46C42 49 38 50 35 55C32 60 28 61 24 59L18 54"
        "C16 52 16 49 18 46L30 29L28 14L41 21C61 19 74 37 72 60C71 68 70 74 70 79Z",
        LEGION_FOOT,
    ),
    "P": (
        mirrored((50, 24), ((39, 24), (33, 40), (43, 47)), ((35, 50), (35, 54), (41, 54)),
                 ((41, 65), (37, 73), (31, 79))),
        "M31 79H69Q75 79 75 85V88Q75 91 72 91H28Q25 91 25 88V85Q25 79 31 79Z",
    ),
}
# The lines inside a piece: the path and the width.
LEGION_LINES = {
    "K": ("M34 67Q50 62 66 67",),
    "Q": ("M32 68Q50 62 68 68",),
    "R": ("M35 43H65", "M33.5 69H66.5"),
    "B": ("M50 33V49M43 41H57", "M36 64H64"),
    "N": ("M55 31C62 39 64 48 62 58",),
    "P": (),
}


def legion() -> Pieces:
    pieces = {}
    for role in ROLES:
        for side, fill, edge, line in (
            ("w", "#fbf7ef", "#352c3a", "#352c3a"),
            ("b", "#443a4b", "#1a151e", "#d9cfe0"),
        ):
            body = "".join(f'<path d="{path}"/>' for path in LEGION[role])
            lines = "".join(
                f'<path d="{path}" fill="none" stroke="{line}"/>' for path in LEGION_LINES[role]
            )
            eye = f'<circle cx="38" cy="33" r="3" fill="{line}" stroke="none"/>' if role == "N" else ""
            pieces[side + role] = (
                f'{OPEN}<g transform="scale(.45)" fill="{fill}" stroke="{edge}" stroke-width="3.6"'
                f' stroke-linejoin="round" stroke-linecap="round">{body}{lines}{eye}</g></svg>'
            )
    return pieces


# Each part of a marble piece: the path, and the width of its round border.
MARBLE_BASE = [
    ("M41.5 70H58.5L63 80H37Z", 4),
    ("M29 89.5H71", 8.5),
]
MARBLE_COLLAR = [("M36 61.5H64", 7)]
MARBLE = {
    "K": [
        ("M50 9V25M42 15.5H58", 6),
        ("M34.5 33Q50 25.5 65.5 33L60 52.5H40Z", 4.5),
        *MARBLE_COLLAR,
        *MARBLE_BASE,
    ],
    "Q": [
        ("M27.5 22L39.5 35L50 17L60.5 35L72.5 22L62 52.5H38Z", 4.5),
        ("M27.5 20V20.1M50 13.5V13.6M72.5 20V20.1", 9),
        *MARBLE_COLLAR,
        *MARBLE_BASE,
    ],
    "R": [
        ("M32 20H39V28H46.5V20H53.5V28H61V20H68V35L62 41V52.5H38V41L32 35Z", 4),
        *MARBLE_COLLAR,
        *MARBLE_BASE,
    ],
    "B": [
        ("M50 12.5V12.6", 9),
        ("M50 20.5C60 27 67 41 61 52.5H39C33 41 40 27 50 20.5Z", 4.5),
        *MARBLE_COLLAR,
        *MARBLE_BASE,
    ],
    "N": [
        ("M39 52.5C39 46 47 43 49 38C43 39 40 41 37 45C34 48 30 47 27 43.5"
         "C25 41 26 39 28 36L37 25L36 14L44.5 19.5C60 19 69 34 64 52.5Z", 4.5),
        *MARBLE_COLLAR,
        *MARBLE_BASE,
    ],
    "P": [
        ("M50 41.9V42", 25),
        ("M39.5 61.5H60.5", 7),
        ("M44 70H56L61 80H39Z", 4),
        ("M33 89.5H67", 8.5),
    ],
}
MARBLE_LINES = {
    "B": "M50 29V43M44 35.5H56",
    "N": "M52.5 27C57 32 59 39 58 46",
}


def marble() -> Pieces:
    pieces = {}
    for role in ROLES:
        for side, top, low, edge, gold in (
            ("w", "#ffffff", "#e2d2b8", "#4a1238", "#b98a3e"),
            ("b", "#84305f", "#3a0d29", "#1d0616", "#f0d48c"),
        ):
            def layer(extra: float) -> str:
                return "".join(
                    f'<path d="{path}" stroke-width="{num(width + extra)}"/>'
                    for path, width in MARBLE[role]
                )

            detail = ""
            if role in MARBLE_LINES:
                detail += (
                    f'<path d="{MARBLE_LINES[role]}" fill="none" stroke="{gold}" stroke-width="3"/>'
                )
            if role == "N":
                detail += f'<circle cx="40" cy="30" r="2.6" fill="{gold}" stroke="none"/>'
            fill = f"m{side}{role}"
            pieces[side + role] = (
                f'{OPEN}<defs><linearGradient id="{fill}" gradientUnits="userSpaceOnUse" x1="50"'
                f' y1="8" x2="50" y2="94"><stop offset="0" stop-color="{top}"/>'
                f'<stop offset="1" stop-color="{low}"/></linearGradient></defs>'
                f'<g transform="scale(.45)" stroke-linejoin="round" stroke-linecap="round">'
                f'<g fill="{edge}" stroke="{edge}">{layer(5)}</g>'
                f'<g fill="url(#{fill})" stroke="url(#{fill})">{layer(0)}</g>{detail}</g></svg>'
            )
    return pieces


# ---------------------------------------------------------------- the boards

# The order of the colors: light, dark, last move, selected square, check,
# legal move, premove, arrow, and circle. A color with eight digits is
# transparent.
COLORS = ["light", "dark", "last_move", "selected", "check", "legal", "premove", "arrow", "circle"]
THEMES = [
    ("imperial", "Imperial", "marble",
     "#f1e7dc", "#b48ba8", "#e3bf6e99", "#e0569b80", "#e0342f", "#2e0b2359", "#4f7fb880", "#d98b1fcc", "#2f9e6ecc"),
    ("walnut", "Walnut", "classic",
     "#f0d9b5", "#b58863", "#cdd26a99", "#64992b80", "#e0342f", "#1e1e1e4d", "#3f6fae80", "#e08a00cc", "#15781bcc"),
    ("forest", "Forest", "legion",
     "#ecedd3", "#6f9455", "#f2e05499", "#e8b93080", "#dd3b34", "#1c2a144d", "#3f6fae80", "#e58a13cc", "#2b5fadcc"),
    ("harbor", "Harbor", "classic",
     "#e3ebf1", "#7a9bb5", "#9fd0c999", "#4fa6a380", "#dc3a36", "#1224334d", "#9a66b380", "#e08a00cc", "#1f7a4dcc"),
    ("slate", "Slate", "legion",
     "#d7d9de", "#868c98", "#a9c27699", "#e3b34180", "#dc3a36", "#16181d59", "#4f7fb880", "#e08a00cc", "#1f7a4dcc"),
    ("night", "Night", "marble",
     "#aeabbd", "#6f6b85", "#c9a64c80", "#d0619b80", "#ef4b45", "#0d0b1466", "#5d92d480", "#f0a53acc", "#4cc38acc"),
]


def boards() -> str:
    themes = [
        {"id": key, "name": name, "pieces": pieces, "colors": dict(zip(COLORS, colors, strict=True))}
        for key, name, pieces, *colors in THEMES
    ]
    # The other boards come from `make_lichess.py`.
    names = {theme["id"] for theme in themes}
    others = json.loads(BOARDS.read_text(encoding="utf-8")) if BOARDS.exists() else []
    themes += [theme for theme in others if theme["id"] not in names]
    return json.dumps(themes, indent=2) + "\n"


def main() -> None:
    sets = {"classic": classic(), "print": symbols(), "legion": legion(), "marble": marble()}
    for name, pieces in sets.items():
        folder = PIECES / name
        folder.mkdir(parents=True, exist_ok=True)
        for piece, text in pieces.items():
            (folder / f"{piece}.svg").write_text(text + "\n", encoding="utf-8")
    BOARDS.write_text(boards(), encoding="utf-8")


if __name__ == "__main__":
    main()
