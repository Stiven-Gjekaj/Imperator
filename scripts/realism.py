# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy==2.3.5"]
# ///
"""Compares the moves of the levels with the moves of humans.

Run it from the root of the repository:

    imperator-cli realism games.pgn --out moves.jsonl
    uv run scripts/realism.py moves.jsonl

A loss is the part of a point that a move costs, from the evaluation of
Stockfish. A blunder loses 0.15 or more. The numbers of a level are exact for
the positions in the file, because the script uses the chance of each move.
The value after the sign +- is the standard error of the difference between
the level and the humans.
"""

import argparse
import json
from pathlib import Path

import numpy as np

BLUNDER = 0.15
# Below this number of seconds, a human must hurry.
HURRY = 30


def read(path):
    with path.open() as file:
        rows = [json.loads(line) for line in file]
    rows = [row for row in rows if row["played"] is not None]
    for row in rows:
        moves = row["moves"]
        loss = np.array([m["loss"] for m in moves])
        level = np.array([m["level"] for m in moves])
        model = np.array([m["human"] for m in moves])
        # Stockfish can leave out a move at the end of its search.
        row["loss"], row["p"] = loss, level / level.sum()
        row["q"] = model / model.sum()
    return rows


def facts(row):
    """The numbers of one position: human, level, model alone."""
    played, loss, human = row["played"], row["loss"], row["q"]
    one = np.zeros(len(loss))
    one[played] = 1
    top = np.zeros(len(loss))
    top[human.argmax()] = 1
    rare = human < 0.02
    out = {}
    for name, chance in (("human", one), ("level", row["p"]), ("model", human)):
        out[name] = {
            "loss": chance @ loss,
            "blunder": chance @ (loss >= BLUNDER),
            "best": chance @ (loss <= 0.005),
            "usual": chance @ top,
            "rare": chance @ rare,
            "same": chance[played],
        }
    return out


def line(name, rows, key, scale=100):
    values = {
        who: np.array([row["facts"][who][key] for row in rows])
        for who in ("human", "level", "model")
    }
    mean = {who: v.mean() * scale for who, v in values.items()}
    error = (values["level"] - values["human"]).std() / len(rows) ** 0.5 * scale
    print(
        f"{name:>22} {len(rows):>5}  {mean['human']:6.1f}  {mean['level']:6.1f}"
        f"  {mean['model']:6.1f}   {mean['level'] - mean['human']:+6.1f} +-{error:.1f}"
    )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("jsonl", type=Path)
    rows = read(parser.parse_args().jsonl)
    for row in rows:
        row["facts"] = facts(row)
    levels = sorted({row["level"] for row in rows})
    head = f"{'':>22} {'n':>5}  {'human':>6}  {'level':>6}  {'model':>6}   difference"

    titles = {
        "loss": "Mean loss of a move (hundredths of a point)",
        "blunder": "Blunders (% of moves)",
        "best": "Best moves (% of moves)",
        "usual": "The most probable human move (% of moves)",
        "rare": "Moves that fewer than 2% of humans play (% of moves)",
        "same": "The same move as the human (% of moves; human is 100)",
    }
    for key, title in titles.items():
        print(f"\n{title}\n{head}")
        for level in levels:
            line(str(level), [r for r in rows if r["level"] == level], key)

    groups = {
        "clock below 30 s": lambda r: r["left"] < HURRY,
        "clock 30 s or more": lambda r: r["left"] >= HURRY,
        "after own loss": lambda r: r["swing"] < -0.15,
        "after a gift": lambda r: r["swing"] > 0.15,
        "quiet before": lambda r: abs(r["swing"]) <= 0.15,
        "opening, ply < 20": lambda r: r["ply"] < 20,
        "middle": lambda r: r["ply"] >= 20 and r["pieces"] > 6,
        "end, 6 pieces or fewer": lambda r: r["pieces"] <= 6,
        "winning": lambda r: r["best"] > 0.8,
        "even": lambda r: 0.2 <= r["best"] <= 0.8,
        "losing": lambda r: r["best"] < 0.2,
        "a checkmate in one": lambda r: r["mate"],
    }
    parts = [(low, high) for low, high in ((0, 1250), (1250, 1850), (1850, 4000))]
    for low, high in parts:
        some = [r for r in rows if low <= r["level"] < high]
        if not some:
            continue
        names = ", ".join(str(x) for x in levels if low <= x < high)
        print(f"\nBlunders (% of moves), levels {names}\n{head}")
        for name, test in groups.items():
            group = [r for r in some if test(r)]
            if len(group) >= 20:
                line(name, group, "blunder")

    print(f"\nThink time (seconds)\n{'':>22} {'n':>5}  human: median mean  level: median mean")
    for level in levels:
        some = [r for r in rows if r["level"] == level]
        for name, test in (("", lambda r: True), (" hurry", lambda r: r["left"] < HURRY)):
            group = [r for r in some if test(r)]
            if len(group) < 20:
                continue
            a = np.array([r["seconds"] for r in group])
            b = np.array([r["think"] for r in group])
            print(
                f"{str(level) + name:>22} {len(group):>5}  {np.median(a):13.1f} {a.mean():4.1f}"
                f"  {np.median(b):13.1f} {b.mean():4.1f}"
            )


if __name__ == "__main__":
    main()
