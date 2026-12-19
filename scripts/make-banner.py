#!/usr/bin/env python3
"""Builds the logo and the banner of Imperator.

Run it from the root of the repository:

    python3 scripts/make-banner.py

It writes two files:

    assets/logo.svg     the mark on a purple tile
    assets/banner.svg   the mark, the name, and the tagline

The mark is a chess king in a laurel wreath. The king is the game. The
wreath is the sign of a Roman commander, and "imperator" is the Latin word
for a commander.

The name in the banner is a set of strokes, not text in a font. So the file
needs no font on the machine of the viewer, and each viewer sees the same
name. Only the tagline and the two numbers of the scale use a font, and
they use a monospace font stack.

The bars on the right of the banner are the scale of strength. The scale
goes from a beginner at 400 Elo to a master at 3000 Elo. The bright bar
with the dot is the level that the player selects.
"""

import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The palette. Purple, gold, and marble are the colors of a Roman emperor.
PURPLE = "#8e2a63"
PURPLE_DEEP = "#4a1238"
ROSE = "#e0569b"
GOLD = "#e3bf6e"
GOLD_DEEP = "#b98a3e"
MARBLE = "#f5eee1"
MUTED = "#a898a6"
PANEL_TOP = "#1e1721"
PANEL_BOTTOM = "#120e15"
EDGE = "#3b2e40"

MONO = "ui-monospace, SFMono-Regular, Menlo, Consolas, 'Liberation Mono', monospace"
NOTE = "<!-- scripts/make-banner.py writes this file. Change the script. -->"


def num(value):
    """A number with no zeros that the file does not need."""
    text = f"{value:.2f}".rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


# ---------------------------------------------------------------- the mark

WREATH_X, WREATH_Y, WREATH_R = 128, 132, 86

# The left branch has a pair of leaves at each of these angles on the circle
# of the wreath. An angle of 90 is the bottom of the circle and an angle of
# 180 is the left of it. One leaf of a pair points out of the circle and one
# leaf points into it. The leaves become smaller near the top.
PAIRS = (106, 128, 150, 172, 194, 216, 236)
TURN_OUT, TURN_IN = 36, -30
STEM_START, STEM_END = 94, 250


def leaf(angle, turn, size):
    """One leaf of the wreath. Its base is on the circle of the wreath."""
    rad = math.radians(angle)
    x = WREATH_X + WREATH_R * math.cos(rad)
    y = WREATH_Y + WREATH_R * math.sin(rad)
    return (
        f'<path d="M0 0 Q12 -12.5 28 0 Q12 12.5 0 0 Z" '
        f'transform="translate({num(x)} {num(y)}) '
        f'rotate({num(angle + 90 - turn)}) scale({num(size)})"/>'
    )


def leaves():
    """The leaves of the left branch, and one leaf at the end of the stem."""
    out = []
    for index, angle in enumerate(PAIRS):
        size = 1 - 0.3 * index / (len(PAIRS) - 1)
        out.append(leaf(angle, TURN_OUT, size))
        out.append(leaf(angle, TURN_IN, size * 0.8))
    out.append(leaf(STEM_END, 4, 0.72))
    return out


def branch():
    """The left branch of the wreath: the stem and the leaves."""
    start = math.radians(STEM_START)
    end = math.radians(STEM_END)
    x1 = WREATH_X + WREATH_R * math.cos(start)
    y1 = WREATH_Y + WREATH_R * math.sin(start)
    x2 = WREATH_X + WREATH_R * math.cos(end)
    y2 = WREATH_Y + WREATH_R * math.sin(end)
    stem = (
        f'<path d="M{num(x1)} {num(y1)} A{WREATH_R} {WREATH_R} 0 0 1 '
        f'{num(x2)} {num(y2)}" fill="none" stroke-width="3.5" stroke-linecap="round"/>'
    )
    return "\n        ".join([stem] + leaves())


def mark(prefix):
    """The mark in a box of 256 by 256. It returns the defs and the body.

    The prefix makes each id different, because the banner holds the mark
    and its own gradients in one file.
    """
    defs = f"""
    <linearGradient id="{prefix}tile" x1="0" y1="0" x2="0.35" y2="1">
      <stop offset="0" stop-color="{PURPLE}"/>
      <stop offset="1" stop-color="{PURPLE_DEEP}"/>
    </linearGradient>
    <radialGradient id="{prefix}halo" gradientUnits="userSpaceOnUse" cx="128" cy="120" r="96">
      <stop offset="0" stop-color="{ROSE}" stop-opacity="0.5"/>
      <stop offset="1" stop-color="{ROSE}" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="{prefix}laurel" gradientUnits="userSpaceOnUse" x1="128" y1="30" x2="128" y2="226">
      <stop offset="0" stop-color="#f6e2a8"/>
      <stop offset="0.55" stop-color="{GOLD}"/>
      <stop offset="1" stop-color="{GOLD_DEEP}"/>
    </linearGradient>
    <linearGradient id="{prefix}king" gradientUnits="userSpaceOnUse" x1="128" y1="56" x2="128" y2="204">
      <stop offset="0" stop-color="#ffffff"/>
      <stop offset="1" stop-color="#e6d8c4"/>
    </linearGradient>"""
    body = f"""
    <rect x="1.5" y="1.5" width="253" height="253" rx="56" fill="url(#{prefix}tile)" stroke="#b34a85" stroke-width="3"/>
    <circle cx="128" cy="120" r="96" fill="url(#{prefix}halo)"/>
    <g fill="url(#{prefix}laurel)" stroke="url(#{prefix}laurel)" stroke-width="0">
      <g>
        {branch()}
      </g>
      <g transform="translate(256 0) scale(-1 1)">
        {branch()}
      </g>
    </g>
    <g transform="translate(128 134) scale(0.88) translate(-128 -132)" fill="url(#{prefix}king)" stroke="url(#{prefix}king)" stroke-linejoin="round" stroke-linecap="round">
      <path d="M128 60 L128 88 M115 71 L141 71" fill="none" stroke-width="10"/>
      <path d="M104 99 Q128 88 152 99 L143 137 L113 137 Z" stroke-width="7"/>
      <rect x="102" y="145" width="52" height="11" rx="5.5" stroke="none"/>
      <path d="M116 164 L140 164 L148 184 L108 184 Z" stroke-width="6"/>
      <rect x="92" y="192" width="72" height="14" rx="7" stroke="none"/>
    </g>"""
    return defs, body


def logo():
    defs, body = mark("")
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256" role="img" aria-label="Imperator">
  <title>Imperator</title>
  {NOTE}
  <defs>{defs}
  </defs>
  <g>{body}
  </g>
</svg>
"""


# ---------------------------------------------------------------- the name

# One unit of a letter. All the letters are capitals, as on a Roman stone.
# The top of a letter is 0 and the baseline is 80.
BASE = 80
HALF = 40
PEN = 12  # the width of the stroke


def glyph_i(x):
    return [f"M{num(x)} 0 L{num(x)} {BASE}"], 0


def glyph_m(x):
    return [
        f"M{num(x)} {BASE} L{num(x)} 0 L{num(x + 34)} 58 "
        f"L{num(x + 68)} 0 L{num(x + 68)} {BASE}"
    ], 68


def glyph_p(x):
    return [
        f"M{num(x)} {BASE} L{num(x)} 0 L{num(x + 20)} 0 "
        f"A21 21 0 0 1 {num(x + 20)} 42 L{num(x)} 42"
    ], 41


def glyph_e(x):
    return [
        f"M{num(x + 40)} 0 L{num(x)} 0 L{num(x)} {BASE} L{num(x + 40)} {BASE}",
        f"M{num(x)} {HALF} L{num(x + 32)} {HALF}",
    ], 40


def glyph_r(x):
    return [
        f"M{num(x)} {BASE} L{num(x)} 0 L{num(x + 20)} 0 "
        f"A21 21 0 0 1 {num(x + 20)} 42 L{num(x)} 42",
        f"M{num(x + 18)} 42 L{num(x + 43)} {BASE}",
    ], 43


def glyph_a(x):
    # The bar of the A is not in this list. The banner paints it in gold.
    return [f"M{num(x)} {BASE} L{num(x + 33)} 0 L{num(x + 66)} {BASE}"], 66


def glyph_t(x):
    return [
        f"M{num(x)} 0 L{num(x + 56)} 0",
        f"M{num(x + 28)} 0 L{num(x + 28)} {BASE}",
    ], 56


def glyph_o(x):
    return [
        f"M{num(x + 80)} {HALF} A{HALF} {HALF} 0 1 0 {num(x)} {HALF} "
        f"A{HALF} {HALF} 0 1 0 {num(x + 80)} {HALF} Z"
    ], 80


# Each letter of the name, and the space after it.
NAME = (
    (glyph_i, 27),
    (glyph_m, 27),
    (glyph_p, 19),
    (glyph_e, 23),
    (glyph_r, 20),
    (glyph_a, 14),
    (glyph_t, 10),
    (glyph_o, 24),
    (glyph_r, 0),
)

A_BAR_Y = 56  # the height of the bar of the A


def wordmark():
    """The strokes of the name, the bar of the A, and the width."""
    paths, x, bar = [], 0, None
    for glyph, space in NAME:
        shapes, width = glyph(x)
        if glyph is glyph_a:
            inset = 33 * (BASE - A_BAR_Y) / BASE
            bar = f"M{num(x + inset)} {A_BAR_Y} L{num(x + 66 - inset)} {A_BAR_Y}"
        paths.extend(shapes)
        x += width + space
    return paths, bar, x


# -------------------------------------------------------------- the banner

WIDTH, HEIGHT = 1000, 240
SCALE = 0.83  # from the units of a letter to the units of the banner
NAME_X, NAME_Y = 218, 62

BARS = 12  # the number of bars in the scale of strength
BAR_WIDTH, BAR_STEP = 8, 14
BAR_LOW, BAR_HIGH = 12, 92  # the height of the first bar and of the last bar
SCALE_BASE = 158  # the bottom of the bars
CHOSEN = 7  # the bar of the level that the player selects


def scale(x):
    """The scale of strength: bars that go up from 400 Elo to 3000 Elo."""
    out = []
    for index in range(BARS):
        height = BAR_LOW + (BAR_HIGH - BAR_LOW) * (index / (BARS - 1)) ** 1.2
        bx = x + index * BAR_STEP
        top = SCALE_BASE - height
        if index == CHOSEN:
            out.append(
                f'<rect x="{num(bx)}" y="{num(top)}" width="{BAR_WIDTH}" '
                f'height="{num(height)}" rx="4" fill="{MARBLE}"/>'
            )
            out.append(
                f'<circle cx="{num(bx + BAR_WIDTH / 2)}" cy="{num(top - 13)}" '
                f'r="4.5" fill="{GOLD}"/>'
            )
        else:
            out.append(
                f'<rect x="{num(bx)}" y="{num(top)}" width="{BAR_WIDTH}" '
                f'height="{num(height)}" rx="4" fill="url(#rise)"/>'
            )
    end = x + (BARS - 1) * BAR_STEP + BAR_WIDTH
    out.append(
        f'<text x="{num(x)}" y="{SCALE_BASE + 24}" font-family="{MONO}" '
        f'font-size="13" letter-spacing="1" fill="{MUTED}">400</text>'
    )
    out.append(
        f'<text x="{num(end)}" y="{SCALE_BASE + 24}" text-anchor="end" '
        f'font-family="{MONO}" font-size="13" letter-spacing="1" '
        f'fill="{MUTED}">3000</text>'
    )
    return "\n    ".join(out), end


def banner():
    mark_defs, mark_body = mark("m-")
    paths, bar, name_width = wordmark()
    strokes = "\n      ".join(f'<path d="{d}"/>' for d in paths)
    name_px = name_width * SCALE
    rule_x = NAME_X + name_px + 36
    scale_x = rule_x + 38
    bars, scale_end = scale(scale_x)
    label = "Imperator. Plays like a human at your level."
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {HEIGHT}" width="{WIDTH}" height="{HEIGHT}" role="img" aria-label="{label}">
  <title>{label}</title>
  {NOTE}
  <defs>{mark_defs}
    <linearGradient id="panel" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="{PANEL_TOP}"/>
      <stop offset="1" stop-color="{PANEL_BOTTOM}"/>
    </linearGradient>
    <linearGradient id="ink" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="{num(name_width)}" y2="{BASE}">
      <stop offset="0" stop-color="#ffffff"/>
      <stop offset="0.5" stop-color="{MARBLE}"/>
      <stop offset="1" stop-color="#e2d2b8"/>
    </linearGradient>
    <linearGradient id="rise" gradientUnits="userSpaceOnUse" x1="{num(scale_x)}" y1="0" x2="{num(scale_end)}" y2="0">
      <stop offset="0" stop-color="{PURPLE}"/>
      <stop offset="0.55" stop-color="{ROSE}"/>
      <stop offset="1" stop-color="{GOLD}"/>
    </linearGradient>
    <radialGradient id="warm" gradientUnits="userSpaceOnUse" cx="112" cy="120" r="440" gradientTransform="translate(0 60) scale(1 0.5)">
      <stop offset="0" stop-color="{ROSE}" stop-opacity="0.17"/>
      <stop offset="1" stop-color="{ROSE}" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="fade" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#fff" stop-opacity="0"/>
      <stop offset="0.5" stop-color="#fff" stop-opacity="0.2"/>
      <stop offset="1" stop-color="#fff" stop-opacity="1"/>
    </linearGradient>
    <pattern id="board" width="48" height="48" patternUnits="userSpaceOnUse">
      <rect width="24" height="24" fill="{MARBLE}" fill-opacity="0.03"/>
      <rect x="24" y="24" width="24" height="24" fill="{MARBLE}" fill-opacity="0.03"/>
    </pattern>
    <mask id="board-mask">
      <rect width="{WIDTH}" height="{HEIGHT}" fill="url(#fade)"/>
    </mask>
    <clipPath id="frame">
      <rect x="1" y="1" width="{WIDTH - 2}" height="{HEIGHT - 2}" rx="22"/>
    </clipPath>
    <filter id="glow" x="-10%" y="-40%" width="120%" height="180%">
      <feGaussianBlur stdDeviation="7" result="blur"/>
      <feComponentTransfer in="blur" result="soft">
        <feFuncA type="linear" slope="0.28"/>
      </feComponentTransfer>
      <feMerge><feMergeNode in="soft"/><feMergeNode in="SourceGraphic"/></feMerge>
    </filter>
  </defs>
  <rect x="1" y="1" width="{WIDTH - 2}" height="{HEIGHT - 2}" rx="22" fill="url(#panel)" stroke="{EDGE}" stroke-width="2"/>
  <g clip-path="url(#frame)">
    <rect width="{WIDTH}" height="{HEIGHT}" fill="url(#board)" mask="url(#board-mask)"/>
    <rect width="{WIDTH}" height="{HEIGHT}" fill="url(#warm)"/>
  </g>
  <g transform="translate(48 56) scale(0.5)">{mark_body}
  </g>
  <g transform="translate({NAME_X} {NAME_Y}) scale({SCALE})" filter="url(#glow)">
    <g fill="none" stroke="url(#ink)" stroke-width="{PEN}" stroke-linecap="round" stroke-linejoin="round">
      {strokes}
    </g>
    <path d="{bar}" fill="none" stroke="{GOLD}" stroke-width="{PEN}" stroke-linecap="round"/>
  </g>
  <text x="{NAME_X - 3}" y="178" font-family="{MONO}" font-size="16" letter-spacing="2.2" fill="{MUTED}">Plays like a human at your level.</text>
  <rect x="{num(rule_x)}" y="64" width="2" height="112" rx="1" fill="{EDGE}"/>
  <g>
    {bars}
  </g>
</svg>
"""


def main():
    files = {
        "assets/logo.svg": logo(),
        "assets/banner.svg": banner(),
    }
    for name, text in files.items():
        path = ROOT / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        print(f"wrote {name}")


if __name__ == "__main__":
    main()
