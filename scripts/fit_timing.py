# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy==2.3.5", "scipy==1.16.3"]
# ///
"""Calculates the weights of the think time from the moves of humans.

Run it from the root of the repository:

    imperator-cli timing games.pgn --games 8000 --csv moves.csv
    uv run scripts/fit_timing.py moves.csv

It writes `crates/timing/model.json`.

The clocks of Lichess have whole seconds. So a time of 3 in the file means a
time between 2.5 and 3.5 seconds. The fit finds the weights that make these
intervals the most probable.
"""

import argparse
import csv
import json
from pathlib import Path

import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm

ROOT = Path(__file__).resolve().parent.parent


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("csv", type=Path)
    path = parser.parse_args().csv
    with path.open() as file:
        names = next(csv.reader(file))[1:]
        rows = np.array([[float(x) for x in row] for row in csv.reader(file)])
    seconds, facts = rows[:, 0], rows[:, 1:]
    low = np.log(np.maximum(seconds - 0.5, 1e-9))
    high = np.log(seconds + 0.5)

    def loss(values):
        center, deviation = facts @ values[:-1], np.exp(values[-1])
        a = norm.cdf((low - center) / deviation)
        b = norm.cdf((high - center) / deviation)
        return -np.log(np.maximum(b - a, 1e-12)).mean()

    start = np.zeros(facts.shape[1] + 1)
    result = minimize(loss, start, method="L-BFGS-B", options={"maxfun": 100000})
    weights, deviation = result.x[:-1], float(np.exp(result.x[-1]))
    for name, weight in zip(names, weights):
        print(f"{name:>12} {weight:+.3f}")
    print(f"{'deviation':>12} {deviation:.3f}")
    model = {
        "weights": [round(float(w), 4) for w in weights],
        "deviation": round(deviation, 4),
    }
    target = ROOT / "crates/timing/model.json"
    target.write_text(json.dumps(model, indent=2) + "\n")
    print(f"wrote {target.relative_to(ROOT)} from {len(rows)} moves, {result.message}")


if __name__ == "__main__":
    main()
