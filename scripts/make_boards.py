#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = ["chess==1.11.2"]
# ///
"""Take screenshots of the local board for the tests of the vision.

Run it with `uv run scripts/make_boards.py`. It needs Google Chrome or
Chromium. The browser runs without a window and with an empty profile.

Each theme gets one picture of the first position, with the name
<theme>.png. Each other picture has a random position, size, side, highlight,
and arrow. The file boards.json has the correct answer for each picture.
"""

import argparse
import base64
import json
import os
import random
import shutil
import subprocess
import tempfile
from pathlib import Path
from urllib.parse import urlencode

import chess

ROOT = Path(__file__).resolve().parent.parent
PAGE = ROOT / "tests" / "board" / "index.html"
SETS = ["burnett", "dejavu", "flat"]
THEMES = ["brown", "green", "blue", "purple", "gray"]
BROWSERS = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "google-chrome",
    "chromium",
    "chrome",
]


class Browser:
    """A browser without a window. The commands go through two pipes."""

    def __init__(self, program: str, profile: str) -> None:
        there, self.output = os.pipe()
        self.input, back = os.pipe()
        command = 'exec "$0" "$@" 3<&%d 4>&%d' % (there, back)
        self.process = subprocess.Popen(
            ["/bin/sh", "-c", command, program, "--headless", "--remote-debugging-pipe",
             f"--user-data-dir={profile}", "--no-first-run", "--disable-background-networking",
             "--hide-scrollbars", "about:blank"],
            pass_fds=(there, back), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        os.close(there)
        os.close(back)
        self.rest = b""
        self.count = 0
        self.session = None
        target = self.call("Target.createTarget", url="about:blank")["targetId"]
        self.session = self.call("Target.attachToTarget", targetId=target, flatten=True)["sessionId"]
        self.call("Page.enable")

    def read(self) -> dict:
        while b"\0" not in self.rest:
            part = os.read(self.input, 1 << 20)
            if not part:
                raise RuntimeError("the browser stopped")
            self.rest += part
        text, self.rest = self.rest.split(b"\0", 1)
        return json.loads(text)

    def call(self, method: str, **parameters) -> dict:
        self.count += 1
        message = {"id": self.count, "method": method, "params": parameters}
        if self.session:
            message["sessionId"] = self.session
        os.write(self.output, json.dumps(message).encode() + b"\0")
        while True:
            answer = self.read()
            if answer.get("id") == self.count:
                if "error" in answer:
                    raise RuntimeError(f"{method}: {answer['error']}")
                return answer["result"]

    def picture(self, options: dict, width: int, height: int, scale: int) -> bytes:
        self.call("Emulation.setDeviceMetricsOverride", width=width, height=height,
                  deviceScaleFactor=scale, mobile=False)
        # A change after # does not load the page, so a blank page is between.
        self.call("Page.navigate", url="about:blank")
        self.call("Page.navigate", url=f"{PAGE.as_uri()}#{urlencode(options)}")
        self.call("Runtime.evaluate", awaitPromise=True, expression="""new Promise((done) => {
            const test = () => document.querySelector(".piece") ? done() : setTimeout(test, 5);
            test(); })""")
        return base64.b64decode(self.call("Page.captureScreenshot", format="png")["data"])

    def close(self) -> None:
        self.session = None
        self.call("Browser.close")
        self.process.wait(timeout=20)


def position(source: random.Random) -> chess.Board:
    board = chess.Board()
    for _ in range(source.randint(1, 120)):
        moves = list(board.legal_moves)
        if not moves:
            break
        board.push(source.choice(moves))
    return board


def scene(source: random.Random) -> tuple[chess.Board, dict]:
    board = position(source)
    move = board.peek()
    options = {
        "fen": board.fen(),
        "last": move.uci()[:4],
        "flip": source.randint(0, 1),
        "labels": source.choice(["in", "out", "none"]),
        "page": source.choice(["#262421", "#ffffff", "#8899aa"]),
    }
    squares = chess.SQUARE_NAMES
    if source.random() < 0.4:
        pairs = [source.sample(squares, 2) for _ in range(source.randint(1, 2))]
        options["arrows"] = ",".join(a + b for a, b in pairs)
    if source.random() < 0.3 and any(board.legal_moves):
        options["chosen"] = chess.square_name(source.choice(list(board.legal_moves)).from_square)
    return board, options


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--count", type=int, default=24, help="the random positions")
    parser.add_argument("--folder", type=Path, default=ROOT / "tests" / "fixtures" / "boards")
    parser.add_argument("--browser", default=next(filter(shutil.which, BROWSERS), None))
    parser.add_argument("--seed", type=int, default=1)
    arguments = parser.parse_args()
    if not arguments.browser:
        parser.error("there is no browser: use --browser")
    source = random.Random(arguments.seed)
    arguments.folder.mkdir(parents=True, exist_ok=True)
    answers = []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        browser = Browser(arguments.browser, profile)
        themes = [(s, t) for s in SETS for t in THEMES]
        for index, (pieces, theme) in enumerate(themes):
            options = {"set": pieces, "theme": theme, "size": 60, "x": 24, "y": 24}
            picture = browser.picture(options, 528, 528, 1)
            (arguments.folder / f"{pieces}-{theme}.png").write_bytes(picture)
        for index in range(arguments.count):
            pieces, theme = themes[index % len(themes)]
            board, options = scene(source)
            size = source.choice([44, 50, 56.5, 60, 64, 71.25, 80])
            scale = source.choice([1, 1, 2])
            margin = source.randint(16, 60)
            options |= {"set": pieces, "theme": theme, "size": size, "x": margin, "y": margin}
            side = int(8 * size + 2 * margin)
            name = f"{index:03}.png"
            picture = browser.picture(options, side, side, scale)
            (arguments.folder / name).write_bytes(picture)
            answers.append({"picture": name, "theme": f"{pieces}-{theme}",
                            "board": board.board_fen(), "flip": bool(options["flip"])})
        browser.close()
    text = json.dumps(answers, indent=1) + "\n"
    (arguments.folder / "boards.json").write_text(text, encoding="utf-8")
    print(f"wrote {len(answers)} positions and {len(themes)} themes to {arguments.folder}")


if __name__ == "__main__":
    main()
