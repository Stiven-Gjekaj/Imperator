# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy==2.3.5"]
# ///
"""Measures if humans have good days and bad days.

Run it from the root of the repository:

    uv run scripts/form.py games.pgn

The surprise of a game is the points of a human less the points that the two
ratings predict. With luck only, the surprises of two games have no relation.
The script multiplies the surprises of two games of the same human against two
different humans. The mean is the part of the surprise that the two games
share, as a variance. A good day gives a larger number for two games in the
same sitting than for two games on different days. A win also raises the
rating for the next game, so the number for two different days is below zero.
The column Elo uses the difference from that number.
"""

import argparse
from collections import defaultdict
from datetime import datetime
from pathlib import Path

import numpy as np

# The change of the expected points for one Elo, between equal players.
SLOPE = np.log(10) / 1600


def read(path):
    """Gives each human the list of (time, surprise, rival)."""
    people, tags = defaultdict(list), {}
    with path.open(encoding="utf-8", errors="replace") as file:
        for line in file:
            if line.startswith("["):
                name, _, rest = line[1:].partition(" ")
                tags[name] = rest.strip()[1:-2]
            elif line.startswith("1.") or line.startswith("1-") or line.startswith("0-"):
                add(people, tags)
                tags = {}
    return people


def add(people, tags):
    try:
        base = int(tags["TimeControl"].split("+")[0])
        white, black = int(tags["WhiteElo"]), int(tags["BlackElo"])
        change = [abs(int(tags[k])) for k in ("WhiteRatingDiff", "BlackRatingDiff")]
        points = {"1-0": 1.0, "0-1": 0.0, "1/2-1/2": 0.5}[tags["Result"]]
    except (KeyError, ValueError):
        return
    # A large change shows a rating that is not yet correct.
    if not 180 <= base <= 600 or max(change) > 20 or abs(white - black) > 300:
        return
    time = datetime.strptime(tags["UTCDate"] + tags["UTCTime"], "%Y.%m.%d%H:%M:%S")
    hours = time.timestamp() / 3600
    # White has a small advantage, and a constant removes it.
    surprise = points - 1 / (1 + 10 ** ((black - white - 25) / 400))
    people[tags["White"]].append((hours, surprise, tags["Black"]))
    people[tags["Black"]].append((hours, -surprise, tags["White"]))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("pgn", type=Path)
    people = read(parser.parse_args().pgn)
    groups = {
        "the next game": lambda gap, step: step == 1 and gap < 0.5,
        "2 to 3 games later": lambda gap, step: 2 <= step <= 3 and gap < 1,
        "4 to 8 games later": lambda gap, step: 4 <= step <= 8 and gap < 2,
        "2 to 6 hours later": lambda gap, step: 2 <= gap < 6,
        "12 hours or more": lambda gap, step: gap >= 12,
    }
    sums = {name: [] for name in groups}
    for games in people.values():
        if len(games) < 4:
            continue
        games.sort()
        own = {name: [0.0, 0] for name in groups}
        for i, (then, a, rival) in enumerate(games):
            for step, (now, b, other) in enumerate(games[i + 1 : i + 60], 1):
                if other == rival:
                    continue
                for name, test in groups.items():
                    if test(now - then, step):
                        own[name][0] += a * b
                        own[name][1] += 1
        for name, pair in own.items():
            if pair[1]:
                sums[name].append(pair)
    print(f"{'two games':>20}  {'pairs':>8}  {'shared variance':>16}  Elo")
    last = np.array(sums["12 hours or more"])
    ground = last[:, 0].sum() / last[:, 1].sum()
    for name, pairs in sums.items():
        pairs = np.array(pairs)
        mean = pairs[:, 0].sum() / pairs[:, 1].sum()
        # Each human is one sample, because the pairs of one human overlap.
        error = np.sqrt(((pairs[:, 0] - mean * pairs[:, 1]) ** 2).sum()) / pairs[:, 1].sum()
        elo = np.sqrt(max(mean - ground, 0)) / SLOPE
        print(
            f"{name:>20}  {int(pairs[:, 1].sum()):>8}  {mean:+.4f} +-{error:.4f}  {elo:4.0f}"
        )


if __name__ == "__main__":
    main()
