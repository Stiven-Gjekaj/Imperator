#!/usr/bin/env python3
"""Draw the portraits of the opponents.

Run it with `python3 scripts/make_portraits.py`. It writes one SVG file for
each opponent into `assets/portraits/`. This script contains all the shapes,
and each person is invented. `assets/opponents.json` has their names and
texts.

Each portrait has the same parts in the same order: the tile, the hair at
the back, the body, the head, the face, the hair at the front, and one thing
that tells who the person is.
"""

from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "assets" / "portraits"
INK = "#2b1320"
GOLD = "#e3bf6e"


def shape(path: str, fill: str, more: str = "") -> str:
    return f'<path d="{path}" fill="{fill}" {more}/>'.replace(" />", "/>")


def stroke(path: str, color: str = INK, width: float = 4) -> str:
    return (
        f'<path d="{path}" fill="none" stroke="{color}" stroke-width="{width}" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
    )


def circle(x: float, y: float, r: float, fill: str) -> str:
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="{fill}"/>'


def both(part: str) -> str:
    """A part on the left and the same part on the right."""
    return f'{part}<g transform="translate(256 0) scale(-1 1)">{part}</g>'


# The right half of the head is in the shadow.
HEAD = "M128 62C154 62 170 82 170 108C170 136 152 162 128 162C104 162 86 136 86 108C86 82 102 62 128 62Z"
HALF = "M128 62C154 62 170 82 170 108C170 136 152 162 128 162C138 140 140 90 128 62Z"
CHEST = "M36 262C38 212 62 194 104 188L152 188C194 194 218 212 220 262Z"


def head(skin: str, shade: str) -> str:
    ear = circle(86, 114, 10, skin)
    neck = shape("M108 146L148 146L152 194C142 208 114 208 104 194Z", shade)
    return neck + both(ear) + circle(170, 114, 10, shade) + shape(HEAD, skin) + shape(HALF, shade)


def eyes(y: float = 112, size: float = 4.6, lid: str = "") -> str:
    eye = circle(110, y, size, INK) + circle(111.6, y - 1.6, 1.5, "#ffffff")
    right = circle(146, y, size, INK) + circle(147.6, y - 1.6, 1.5, "#ffffff")
    return eye + right + (both(stroke(lid, INK, 3)) if lid else "")


def face(brow: str, mouth: str, color: str, nose: str, width: float = 4.5) -> str:
    return (
        both(stroke(brow, color, width))
        + stroke("M128 114L124 128L130 130", nose, 3)
        + stroke(mouth, INK, 3.5)
    )


def body(color: str, shade: str) -> str:
    return shape(CHEST, color) + shape("M128 196L152 188C194 194 218 212 220 262L128 262Z", shade)


def pip() -> str:
    """A young messenger with a cap and spots on the face."""
    hair = "#b5541f"
    scarf = shape("M96 184Q128 206 160 184L164 202Q128 222 92 202Z", "#e0b040")
    return (
        body("#3f7d6b", "#31665a")
        + head("#f3c9a5", "#e2ac86")
        + scarf
        + shape("M136 208L158 204L164 244L146 248Z", "#c99a30")
        + eyes(114, 5.6)
        + face("M102 100Q110 94 118 99", "M114 142Q128 154 142 142", hair, "#c98f69")
        + "".join(circle(x, y, 1.7, "#c9814f") for x, y in
                  ((98, 127), (104, 131), (108, 125), (149, 125), (153, 131), (159, 127)))
        + both(shape("M84 108Q80 84 94 74L106 84Q94 92 94 108Z", hair))
        + shape("M82 84C82 52 104 42 130 42C158 42 174 56 174 84Q128 70 82 84Z", "#8a3f5f")
        + shape("M130 42C158 42 174 56 174 84Q156 78 136 77Q144 60 130 42Z", "#70304c")
        + shape("M78 84Q128 64 178 84Q200 90 204 98Q170 92 128 84Q96 84 78 92Z", "#552038")
        + shape("M150 50Q166 22 188 18Q184 42 160 56Z", "#f2ead9")
        + stroke("M154 54Q168 36 184 22", "#cdbfa8", 2)
    )


def tulla() -> str:
    """A baker with round cheeks, a white cap, and an apron."""
    hair = "#5a3320"
    return (
        shape("M78 108C70 150 84 172 100 178L156 178C172 172 186 150 178 108Z", hair)
        + body("#c96f4a", "#b05c3b")
        + shape("M86 192L100 189L106 262L72 262ZM170 192L156 189L150 262L184 262Z", "#f4ecdf")
        + shape("M92 222L164 222L170 262L86 262Z", "#f4ecdf")
        + head("#e9b68d", "#d69d74")
        + eyes(112, 4.6, "M101 110Q110 102 119 110")
        + face("M101 98Q110 92 119 97", "M112 138Q128 156 144 138Q128 144 112 138Z", hair, "#b97e55")
        + circle(101, 128, 8, "#e08f74")
        + circle(155, 128, 8, "#cf7f65")
        + shape("M84 106Q84 82 104 76L152 76Q172 82 172 106Q160 84 128 84Q96 84 84 106Z", hair)
        + shape("M90 78C64 66 74 34 100 42C108 22 148 22 156 42C182 34 192 66 166 78L164 88Q128 76 92 88Z", "#fbf6ec")
        + shape("M156 42C182 34 192 66 166 78L164 88Q150 82 136 81Q160 66 156 42Z", "#e4dac8")
        + stroke("M112 50Q110 62 114 70M142 50Q146 62 142 70", "#cfc3ae", 3)
    )


def bruno() -> str:
    """A fighter with no hair, a beard, a scar, and a shoulder plate."""
    beard = "#3a2620"
    return (
        shape("M28 262C30 206 60 188 104 184L152 184C196 188 226 206 228 262Z", "#c08a63")
        + shape("M152 184C196 188 226 206 228 262L128 262L128 198Z", "#a87350")
        + stroke("M78 190L168 262", "#5c3a26", 16)
        + shape("M30 262C28 214 46 190 82 186Q100 206 92 236Q84 254 76 262Z", "#8d94a3")
        + stroke("M38 232Q64 214 92 226M34 250Q60 236 86 246", "#656c7c", 4)
        + stroke("M44 208Q62 190 82 188", "#c3c8d2", 4)
        + head("#c9936c", "#b07b57")
        + shape("M86 112Q88 130 104 132Q128 124 152 132Q168 130 170 112C172 146 154 172 128 172C102 172 84 146 86 112Z", beard)
        + eyes(112, 4.4)
        + both(stroke("M100 100L119 105", beard, 7))
        + stroke("M128 114L123 128L131 130", "#8d5d3e", 3)
        + stroke("M116 144Q128 139 140 144", "#e7b495", 4)
        + stroke("M148 86L156 104M152 122L154 128", "#f0c8ab", 3.5)
        + stroke("M104 72Q114 66 124 66", "#e0b08c", 4)
    )


def vesna() -> str:
    """A hunter with a hood, a braid, and a bow on the back."""
    hair = "#d8a84a"
    return (
        stroke("M196 40Q246 130 196 262", "#6b4226", 8)
        + stroke("M196 40L196 262", "#e9dcc3", 2)
        + shape("M128 30C78 30 58 80 66 130C70 164 60 190 52 206L204 206C196 190 186 164 190 130C198 80 178 30 128 30Z", "#35553a")
        + shape("M128 30C178 30 198 80 190 130C186 164 196 190 204 206L150 206C176 150 170 70 128 30Z", "#294530")
        + body("#41684a", "#35553a")
        + shape("M128 46C94 46 78 78 80 118C80 148 100 172 128 172C156 172 176 148 176 118C178 78 162 46 128 46Z", "#1d3224")
        + head("#f0c6a0", "#dcab83")
        + eyes(113, 4.6, "M100 111Q108 104 119 109")
        + face("M100 99Q110 95 119 100", "M116 143Q128 147 141 141", "#a87a2c", "#c08c63")
        + shape("M128 60C104 60 86 78 85 112Q98 104 106 84Q128 92 150 80Q160 100 171 112C170 78 152 60 128 60Z", hair)
        + stroke("M94 134Q86 158 98 176Q106 194 96 216", hair, 14)
        + stroke("M88 152L100 160M92 172L106 172M94 192L108 190", "#a87a2c", 3)
        + circle(97, 218, 6, "#8a3f5f")
        + shape("M112 196L144 196L128 214Z", GOLD)
    )


def marek() -> str:
    """A guard with a helmet and a large mustache."""
    hair = "#8a8580"
    return (
        body("#4a5f8a", "#3b4d73")
        + shape("M68 200Q128 232 188 200L192 222Q128 256 64 222Z", "#a9b0bd")
        + shape("M128 216Q160 214 188 200L192 222Q160 238 128 239Z", "#868e9e")
        + head("#e3b48f", "#cc9a75")
        + eyes(114, 4.2)
        + face("M100 103Q110 99 119 105", "M122 149L134 149", hair, "#aa7853", 6)
        + shape("M128 132C116 128 104 138 92 134C96 150 118 152 128 142C138 152 160 150 164 134C152 138 140 128 128 132Z", hair)
        + shape("M80 100C76 54 100 36 128 36C156 36 180 54 176 100L162 100Q160 90 128 90Q96 90 94 100Z", "#b9c0cc")
        + shape("M128 36C156 36 180 54 176 100L162 100Q160 90 138 90Q146 60 128 36Z", "#939bab")
        + shape("M78 88Q128 72 178 88L178 100Q128 84 78 100Z", "#6f778a")
        + shape("M80 98L96 98L98 150Q84 146 80 124Z", "#a9b0bd")
        + shape("M176 98L160 98L158 150Q172 146 176 124Z", "#7f8798")
        + "".join(circle(x, y, 2.6, GOLD) for x, y in ((92, 89), (110, 85), (128, 84), (146, 85), (164, 89)))
        + shape("M120 40Q96 8 128 6Q160 8 136 40Z", "#b3303a")
    )


def sabira() -> str:
    """A merchant with a head cloth, gold earrings, and a ledger."""
    cloth, shade = "#1f8a8c", "#176d70"
    return (
        shape("M128 34C84 34 66 74 74 122C78 158 66 186 58 204L198 204C190 186 178 158 182 122C190 74 172 34 128 34Z", shade)
        + body("#7a3b6b", "#632e57")
        + shape("M104 188L128 226L152 188L164 192L128 248L92 192Z", GOLD)
        + head("#b97a50", "#a06640")
        + eyes(112, 4.8, "M99 111Q108 102 120 110")
        + face("M99 98Q110 91 120 97", "M114 141Q126 150 143 138", "#2a1712", "#7d4b2d")
        + shape("M128 44C96 44 78 70 82 116Q90 84 128 78Q166 84 174 116C178 70 160 44 128 44Z", cloth)
        + shape("M128 44C160 44 178 70 174 116Q168 92 144 81Q146 58 128 44Z", shade)
        + stroke("M84 104Q94 80 128 74Q162 80 172 104", GOLD, 4)
        + shape("M128 60L136 71L128 84L120 71Z", "#d4496a")
        + both(circle(86, 132, 6, GOLD))
        + both(stroke("M86 118L86 126", GOLD, 2.5))
        + circle(150, 130, 2, "#2a1712")
    )


def corvin() -> str:
    """A general with one eye, a dark coat, and a raven feather."""
    hair = "#d9d5d0"
    return (
        shape("M60 262C58 196 76 168 100 166L156 166C180 168 198 196 196 262Z", "#191521")
        + body("#2c2a3d", "#211f30")
        + shape("M92 178L128 240L164 178L190 196L160 262L96 262L66 196Z", "#3d3a54")
        + shape("M164 178L190 196L160 262L128 262L128 240Z", "#312e45")
        + stroke("M92 178L128 240L164 178", GOLD, 4)
        + both(stroke("M54 212L88 204M50 226L84 218", GOLD, 5))
        + head("#dba888", "#c48f6f")
        + shape("M88 122Q92 160 128 168Q164 160 168 122Q160 142 146 138Q128 132 110 138Q96 142 88 122Z", hair)
        + circle(110, 112, 4.6, INK) + circle(111.6, 110.4, 1.5, "#ffffff")
        + stroke("M84 92L174 124", "#191521", 4)
        + shape("M132 103Q146 98 161 106Q162 126 147 128Q133 124 132 103Z", "#191521")
        + both(stroke("M101 100L119 102", "#a39d97", 5.5))
        + stroke("M128 114L123 128L131 130", "#a06e50", 3)
        + stroke("M116 149Q128 146 139 150", INK, 3.5)
        + shape("M84 112C78 70 100 50 130 50C160 50 178 72 172 112Q166 88 150 78Q120 84 104 74Q90 88 84 112Z", hair)
        + shape("M130 50C160 50 178 72 172 112Q166 88 150 78Q156 62 130 50Z", "#b9b4ae")
        + shape("M162 72Q196 50 204 14Q168 22 154 62Z", "#191521")
        + stroke("M158 68Q184 46 200 20", "#5b5578", 2.5)
    )


def noctara() -> str:
    """The empress, with a laurel wreath of gold and a purple cloak."""
    hair, shade = "#1c1226", "#120a1a"
    leaf = "M0 0Q8 -9 20 0Q8 9 0 0Z"
    places = ((86, 106, -100), (84, 92, -72), (88, 78, -50), (97, 66, -32), (110, 57, -14))
    wreath = "".join(
        f'<path d="{leaf}" transform="translate({x} {y}) rotate({turn})" fill="{GOLD}"/>'
        f'<path d="{leaf}" transform="translate({x} {y}) rotate({turn + 60}) scale(.75)" fill="#b98a3e"/>'
        for x, y, turn in places
    )
    return (
        shape("M128 40C80 40 64 84 72 130C76 166 64 200 50 222L206 222C192 200 180 166 184 130C192 84 176 40 128 40Z", hair)
        + shape("M128 40C176 40 192 84 184 130C180 166 192 200 206 222L150 222C172 150 168 80 128 40Z", shade)
        + body("#8e2a63", "#6f1f4d")
        + shape("M102 188Q128 226 154 188L166 191Q128 252 90 191Z", "#f2e6d2")
        + stroke("M90 192Q128 252 166 192", GOLD, 5)
        + circle(128, 223, 10, GOLD) + circle(128, 223, 5.5, "#d4496a")
        + head("#e8c3a8", "#d1a488")
        + eyes(112, 4.8, "M98 110Q108 102 120 111")
        + face("M99 98Q111 90 120 98", "M117 143Q128 140 139 143Q128 150 117 143Z", hair, "#b27f62")
        + shape("M128 58C98 56 82 82 85 118Q94 96 128 72Q162 96 171 118C174 82 158 56 128 58Z", hair)
        + both(wreath)
        + shape("M128 46L135 57L128 68L121 57Z", "#d4496a")
    )


PEOPLE = {
    "pip": (pip, "#f0dcae", "#e2bf7c"),
    "tulla": (tulla, "#f3d3bf", "#e2a98c"),
    "bruno": (bruno, "#e6c2b0", "#c98a74"),
    "vesna": (vesna, "#cfe0c4", "#9dbd92"),
    "marek": (marek, "#ccd6ea", "#98a9cb"),
    "sabira": (sabira, "#f2dfb4", "#dcb56a"),
    "corvin": (corvin, "#cfc9dc", "#968eb0"),
    "noctara": (noctara, "#e7bcd3", "#b8709a"),
}


def portrait(name: str) -> str:
    draw, light, dark = PEOPLE[name]
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">'
        f'<defs><linearGradient id="tile" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{light}"/>'
        f'<stop offset="1" stop-color="{dark}"/></linearGradient>'
        '<clipPath id="edge"><path d="M0 0H256V256H0Z"/></clipPath></defs>'
        '<rect width="256" height="256" fill="url(#tile)"/>'
        '<circle cx="128" cy="118" r="96" fill="#ffffff" fill-opacity=".28"/>'
        f'<g clip-path="url(#edge)">{draw()}</g></svg>\n'
    )


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for name in PEOPLE:
        (OUT / f"{name}.svg").write_text(portrait(name))


if __name__ == "__main__":
    main()
