# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy==2.3.5", "scipy==1.16.3"]
# ///
"""Fits and tests the rating of a player from the moves of some games.

The games are the blitz games of November 2026 from the open database of
Lichess (CC0). Maia-3 is older than these games, and no other fit in this
repository uses them. The first 60 MB of the file are sufficient:

    curl -r 0-62914559 -o games.pgn.zst \\
        https://database.lichess.org/standard/lichess_db_standard_rated_2026-11.pgn.zst
    zstd -dc games.pgn.zst > games.pgn
    cargo run --release -p imperator-coach --example rating_data -- \\
        games.pgn models/maia3-79m.fp32.history.onnx moves.csv 260
    uv run scripts/fit_rating.py moves.csv

Most players have a rating near the middle, so each band of 200 Elo gives one
player in its turn until it has no more. The parameters are for this model
only, because a different model gives different probabilities.

Half of the players are for the fit, and the other half are for the test. No
player and no game is in both halves. The script writes the parameters and
the result of the test to `crates/coach/rating.json`.

We chose this rule before the test: a range is useful if it contains the true
rating of 75 to 85 percent of the players, and if its mean width is 500 Elo
or less.
"""

import argparse
import csv
import json
from collections import defaultdict
from pathlib import Path

import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm

ROOT = Path(__file__).resolve().parent.parent
GRID = np.arange(400, 2801, 20.0)
COUNTS = [1, 2, 3, 5, 10]
Z = norm.ppf(0.9)
WIDEST = 500


def basis(levels):
    """The weights that take the values at the levels to the fine grid."""
    weights = np.ones((len(GRID), len(levels)))
    for i, own in enumerate(levels):
        for other in np.delete(levels, i):
            weights[:, i] *= (GRID - other) / (own - other)
    return weights


def guess(sums, prior, power):
    """The mean and the variance of the level after some games."""
    center, deviation = prior
    log = power * sums - 0.5 * ((GRID - center) / deviation) ** 2
    chance = np.exp(log - log.max(axis=-1, keepdims=True))
    chance /= chance.sum(axis=-1, keepdims=True)
    mean = chance @ GRID
    return mean, chance @ GRID**2 - mean**2


def groups(games, count):
    """Sums each group of games. A player gives 10 / count groups."""
    players, total, levels = games.shape
    used = total // count * count
    return games[:, :used].reshape(players, -1, count, levels).sum(axis=2)


def predict(games, count, prior, values):
    power, shift, slope, floor, scale = values
    mean, variance = guess(groups(games, count), prior, np.exp(power))
    center = prior[0] + shift + slope * (mean - prior[0])
    return center, np.sqrt(np.exp(floor) ** 2 + np.exp(scale) * variance)


def test(games, elo, prior, values):
    rows = []
    for count in COUNTS:
        center, deviation = predict(games, count, prior, values)
        error = center - elo[:, None]
        inside = np.abs(error) <= Z * deviation
        rows.append(
            {
                "games": count,
                "samples": int(error.size),
                "inside": round(float(inside.mean()), 3),
                "width": round(float(2 * Z * deviation.mean())),
                "error": round(float(np.abs(error).mean())),
                "bias": round(float(error.mean())),
            }
        )
    return rows


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("csv", type=Path)
    parser.add_argument("--players", type=int, help="use only the first players")
    parser.add_argument("--dry", action="store_true", help="write no file")
    arguments = parser.parse_args()
    with arguments.csv.open() as file:
        reader = csv.reader(file)
        levels = np.array([float(name[1:]) for name in next(reader)[5:]])
        sums = defaultdict(lambda: np.zeros(len(levels)))
        ratings = defaultdict(dict)
        for row in reader:
            # The file can end in the middle of a line.
            if len(row) != 5 + len(levels) or not row[-1]:
                break
            player, game = int(row[0]), int(row[1])
            sums[player, game] += np.array(row[5:], dtype=float)
            ratings[player][game] = float(row[2])
    players = [player for player in ratings if len(ratings[player]) == 10]
    # The file can end in the middle of a player.
    players = [p for p in players if p < max(ratings)][: arguments.players]
    weights = basis(levels)
    games = np.array([[weights @ sums[p, g] for g in range(10)] for p in players])
    elo = np.array([np.mean(list(ratings[p].values())) for p in players])
    order = np.random.default_rng(7).permutation(len(players))
    half = len(players) // 2
    fit, held = order[:half], order[half:]
    prior = (elo[fit].mean(), elo[fit].std())
    print(f"{len(players)} players, {elo.min():.0f} to {elo.max():.0f}, "
          f"mean {prior[0]:.0f}, deviation {prior[1]:.0f}")

    def loss(values):
        total = 0
        for count in COUNTS:
            center, deviation = predict(games[fit], count, prior, values)
            total -= norm.logpdf(elo[fit][:, None], center, deviation).mean()
        return total

    # The default first steps from a zero are too small to find the minimum.
    start = np.array([0.0, 0.0, 1.0, 4.0, 0.0])
    steps = np.diag([0.5, 50.0, 0.2, 0.5, 0.5])
    result = minimize(loss, start, method="Nelder-Mead",
                      options={"initial_simplex": np.vstack([start, start + steps]),
                               "maxiter": 4000, "xatol": 1e-3, "fatol": 1e-6})
    print("fit:", result.message, "loss", round(loss(start), 4), "to", round(result.fun, 4))
    values = result.x
    print("without a game: width", round(2 * Z * prior[1]), "error",
          round(np.abs(elo[held] - prior[0]).mean()))
    for name, part in (("fit", fit), ("test", held)):
        print(name)
        for row in test(games[part], elo[part], prior, values):
            print("  ", row)
    for low, high in ((0, 1200), (1200, 1600), (1600, 2000), (2000, 4000)):
        band = held[(elo[held] >= low) & (elo[held] < high)]
        if len(band):
            print(f"test, {low} to {high}, {len(band)} players")
            for row in test(games[band], elo[band], prior, values):
                if row["games"] in (1, 10):
                    print("  ", row)

    rows = test(games[held], elo[held], prior, values)
    useful = [r["games"] for r in rows
              if 0.75 <= r["inside"] <= 0.85 and r["width"] <= WIDEST]
    power, shift, slope, floor, scale = values
    model = {
        "center": round(float(prior[0]), 1),
        "deviation": round(float(prior[1]), 1),
        "power": round(float(np.exp(power)), 4),
        "shift": round(float(shift), 1),
        "slope": round(float(slope), 4),
        "floor": round(float(np.exp(floor)), 1),
        "scale": round(float(np.exp(scale)), 4),
        # With no useful range, the program never shows a rating.
        "games": min(useful) if useful else None,
        "players": {"fit": len(fit), "test": len(held)},
        "test": rows,
    }
    print(json.dumps(model))
    if not arguments.dry:
        (ROOT / "crates/coach/rating.json").write_text(json.dumps(model, indent=2) + "\n")


if __name__ == "__main__":
    main()
