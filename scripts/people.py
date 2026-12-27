# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy==2.3.5"]
# ///
"""Finds the habits that one human keeps from game to game.

Run it from the root of the repository:

    imperator-cli people games.pgn --out people.jsonl
    uv run scripts/people.py people.jsonl

A lean is a number for one habit. The chance of a move is the chance of the
human model multiplied by exp(lean * habit). The script finds the leans of
each human in the even games and in the odd games. A habit is real if the two
halves agree. Then it uses the leans of one half to predict the other half.

It writes `crates/brain/person.json`, which describes the differences between
humans. A habit that is not real has no spread in this file.
"""

import argparse
import json
from collections import defaultdict
from pathlib import Path

import numpy as np

NAMES = (
    "attack trade capture check pawn knight bishop rook queen king castle "
    "forward center kingside risk long"
).split()
ROOT = Path(__file__).resolve().parent.parent
# From `scripts/form.py`: the spread in Elo, the part that stays for the next
# game, and the part that stays after one hour with no game.
FORM = {"elo": 33.0, "keep": 0.85, "hour": 0.5}
# The leans start after the opening, because the opening is a different habit.
OPENING = 16


def read(path):
    people = defaultdict(list)
    with path.open() as file:
        for line in file:
            row = json.loads(line)
            row["q"] = np.array([m[1] for m in row["moves"]])
            row["q"] /= row["q"].sum()
            row["x"] = np.array([m[2] for m in row["moves"]])
            row["names"] = [m[0] for m in row.pop("moves")]
            people[row["who"]].append(row)
    # The last human of a file can have only some of the games.
    return {k: rows for k, rows in people.items() if rows[-1]["game"] >= 19}


def fit(rows, ridge, middle=0.0):
    """The leans of one human, with a pull to the middle for each habit."""
    lean = np.zeros(len(NAMES)) + middle
    for _ in range(4):
        slope, curve = -ridge * (lean - middle), np.diag(ridge).astype(float)
        for row in rows:
            p = row["q"] * np.exp(row["x"] @ lean)
            p /= p.sum()
            mean = p @ row["x"]
            slope += row["x"][row["played"]] - mean
            curve += (row["x"] * p[:, None]).T @ row["x"] - np.outer(mean, mean)
        lean = lean + np.linalg.solve(curve, slope)
    return lean


def gain(rows, lean):
    """How much better the leans predict the moves, in nats for each move."""
    total = 0.0
    for row in rows:
        p = row["q"] * np.exp(row["x"] @ lean)
        total += np.log(p[row["played"]] / p.sum() / row["q"][row["played"]])
    return total / len(rows)


def leans(people):
    halves = {}
    for name, rows in people.items():
        late = [r for r in rows if r["ply"] >= OPENING and len(r["q"]) > 1]
        halves[name] = [[r for r in late if r["game"] % 2 == half] for half in (0, 1)]
    weak = np.full(len(NAMES), 4.0)
    pairs = np.array([[fit(half, weak) for half in both] for both in halves.values()])
    a, b = pairs[:, 0], pairs[:, 1]
    # A habit of all humans is a fault of the model, not a personality.
    shift = pairs.mean((0, 1))
    shared = ((a - a.mean(0)) * (b - b.mean(0))).mean(0)
    noise = ((a - b) ** 2).mean(0) / 2
    print(f"\nHabits of {len(halves)} humans, from half of the games")
    print(f"{'habit':>10}  {'all':>6}  {'spread':>6}  {'agree':>6}")
    for i, name in enumerate(NAMES):
        agree = np.corrcoef(a[:, i], b[:, i])[0, 1]
        spread = np.sqrt(max(shared[i], 0))
        print(f"{name:>10}  {shift[i]:+6.2f}  {spread:6.2f}  {agree:+6.2f}")
    print(f"By chance, agree is from -{2 / len(halves) ** 0.5:.2f} to +{2 / len(halves) ** 0.5:.2f}.")

    ridge = 1 / np.maximum(shared, 1e-3)
    scores = defaultdict(list)
    names = list(halves)
    for index, both in enumerate(halves.values()):
        stranger = halves[names[(index + 1) % len(names)]]
        for half in (0, 1):
            own = fit(both[half], ridge, shift)
            other = fit(stranger[half], ridge, shift)
            test = both[1 - half]
            scores["the same human"].append(gain(test, own))
            scores["a different human"].append(gain(test, other))
            scores["all humans"].append(gain(test, shift))
    print("\nBetter than the human model on games that the fit did not see")
    for name, values in scores.items():
        values = np.array(values).reshape(-1, 2).mean(1)
        error = values.std() / len(values) ** 0.5
        print(f"{name:>20}  {values.mean() * 1000:+6.2f} +-{error * 1000:.2f} millinats")
    full = np.array([fit(both[0] + both[1], ridge, shift) for both in halves.values()])
    print("\nPairs of habits that go together (correlation above 0.4)")
    table = np.corrcoef(full.T)
    for i in range(len(NAMES)):
        for j in range(i):
            if abs(table[i, j]) > 0.4:
                print(f"{NAMES[j]:>10} and {NAMES[i]:<10} {table[i, j]:+.2f}")
    # The noise is not in the product of two different halves.
    middle = pairs.mean((0, 1))
    cross = (a - a.mean(0)).T @ (b - b.mean(0)) / len(a)
    cross = (cross + cross.T) / 2
    limit = 2 / len(halves) ** 0.5
    real = [np.corrcoef(a[:, i], b[:, i])[0, 1] > limit for i in range(len(NAMES))]
    cross = cross * np.outer(real, real)
    values, vectors = np.linalg.eigh(cross)
    factor = vectors * np.sqrt(np.maximum(values, 0))
    print("Real habits:", ", ".join(n for n, yes in zip(NAMES, real) if yes))
    return {"middle": middle.round(3).tolist(), "factor": factor.round(4).tolist()}


def recognize(people):
    """Finds the owner of the odd games from the leans of the even games."""
    halves = []
    for rows in people.values():
        late = [r for r in rows if r["ply"] >= OPENING and len(r["q"]) > 1]
        halves.append([[r for r in late if r["game"] % 2 == half] for half in (0, 1)])
    # The pull is strong, because the leans come from few games.
    ridge = np.full(len(NAMES), 40.0)
    found = [fit(first, ridge) for first, _ in halves]
    table = np.array([[gain(second, lean) for lean in found] for _, second in halves])
    # Some leans are good for each player. That is not a sign of the owner.
    table = table - table.mean(0)
    count = len(table)
    place = np.array([(row >= row[i]).sum() for i, row in enumerate(table)])
    pairs = np.mean([table[i, i] > table[i, j] for i in range(count) for j in range(count) if i != j])
    error = np.std([(place - 1) / (count - 1)]) / count**0.5
    print(f"\nRecognize one of {count} players from the habits only")
    print(f"the correct player of two: {pairs * 100:.0f}% +-{error * 100:.0f} (chance 50%)")
    print(f"the correct player first: {np.mean(place == 1) * 100:.0f}% (chance {100 / count:.0f}%)")


def openings(people):
    """How often a human repeats its own move in a position it saw before."""
    print("\nThe same opening move as in an earlier game (% of moves)")
    print(f"{'move':>10}  {'human':>6}  {'model':>6}  {'n':>6}")
    groups = ((0, 2), (2, 6), (6, 10), (10, 16))
    loyalty = []
    for low, high in groups:
        human, model = [], []
        for rows in people.values():
            seen = {}
            for row in sorted(rows, key=lambda r: (r["game"], r["ply"])):
                if not low <= row["ply"] < high:
                    continue
                move = row["names"][row["played"]]
                old = seen.get(row["key"])
                if old is not None:
                    human.append(move == old)
                    chance = [q for q, m in zip(row["q"], row["names"]) if m == old]
                    model.append(sum(chance))
                seen[row["key"]] = move
        if human:
            print(
                f"{f'{low // 2 + 1} to {high // 2}':>10}  {np.mean(human) * 100:6.1f}"
                f"  {np.mean(model) * 100:6.1f}  {len(human):>6}"
            )
            # Two games have the same move if the human plays its favorite in
            # the two, or by chance.
            r, m = np.mean(human), np.mean(model)
            chance = float(np.sqrt(max(r - m, 0) / (1 - m)))
            loyalty.append({"before": high, "chance": round(chance, 3)})
    return loyalty


def pace(people):
    """How much the speed of a human differs from the time model."""
    pairs = []
    for rows in people.values():
        some = [r for r in rows if r["seconds"] is not None and len(r["q"]) > 1]
        ratio = lambda r: np.log((r["seconds"] + 0.3) / (r["median"] + 0.3))
        pairs.append(
            [np.mean([ratio(r) for r in some if r["game"] % 2 == half]) for half in (0, 1)]
        )
    a, b = np.array(pairs).T
    spread = np.sqrt(((a - a.mean()) * (b - b.mean())).mean())
    print(f"\nPace: agree {np.corrcoef(a, b)[0, 1]:+.2f}, spread x{np.exp(spread):.2f},")
    print(f"all humans x{np.exp((a.mean() + b.mean()) / 2):.2f} of the time model")
    return round(float(spread), 3)


def tempers(people):
    """Looks if the change of the pace after a loss is a personality."""
    pairs = []
    for rows in people.values():
        halves = []
        for half in (0, 1):
            some = [
                r
                for r in rows
                if r["game"] % 2 == half and r["seconds"] is not None and len(r["q"]) > 1
                and r["left"] >= 40 and 0.1 < r["points"] < 0.9
            ]
            ratio = lambda r: np.log((r["seconds"] + 0.3) / (r["median"] + 0.3))
            loss = [ratio(r) for r in some if r["swing"] < -0.1]
            rest = [ratio(r) for r in some if abs(r["swing"]) < 0.05]
            halves.append((np.mean(loss) - np.mean(rest), len(loss)) if len(loss) > 4 else (np.nan, 0))
        pairs.append(halves)
    pairs = np.array(pairs)
    good = ~np.isnan(pairs[:, :, 0]).any(1)
    a, b = pairs[good, 0, 0], pairs[good, 1, 0]
    print(f"\nPace after a loss, against the usual pace: {good.sum()} humans,")
    print(f"mean x{np.exp((a.mean() + b.mean()) / 2):.2f}, agree {np.corrcoef(a, b)[0, 1]:+.2f}")
    spread = np.sqrt(max(((a - a.mean()) * (b - b.mean())).mean(), 0))
    return {"mean": round(float((a.mean() + b.mean()) / 2), 3), "spread": round(float(spread), 3)}


def surprise(rows):
    """The best temperature and the time of some moves."""
    grid = np.arange(0.6, 1.81, 0.05)
    logs = np.array(
        [
            [np.log((w := r["q"] ** (1 / t))[r["played"]] / w.sum()) for t in grid]
            for r in rows
        ]
    )
    times = [
        np.log((r["seconds"] + 0.3) / (r["median"] + 0.3))
        for r in rows
        if r["seconds"] is not None
    ]
    rng = np.random.default_rng(1)
    again = [
        grid[logs[rng.integers(0, len(rows), len(rows))].mean(0).argmax()] for _ in range(200)
    ]
    low, high = np.percentile(again, [5, 95])
    return grid[logs.mean(0).argmax()], low, high, np.exp(np.mean(times))


def mood(people):
    """Looks at the moves after a loss, and at the moves with a short clock."""
    groups = defaultdict(list)
    for rows in people.values():
        games = defaultdict(list)
        for row in rows:
            games[row["game"]].append(row)
        for game in games.values():
            game.sort(key=lambda r: r["ply"])
            for i, row in enumerate(game):
                if row["ply"] < 12 or len(row["q"]) < 2 or not 0.1 < row["points"] < 0.9:
                    continue
                recent = [game[j]["swing"] for j in range(max(i - 5, 0), i + 1)][::-1]
                left = row["left"]
                if left is not None and left < 10:
                    groups["clock below 10 s"].append(row)
                elif left is not None and left < 20:
                    groups["clock 10 to 20 s"].append(row)
                elif left is not None and left < 40:
                    groups["clock 20 to 40 s"].append(row)
                elif recent[0] < -0.15:
                    groups["1st move after a loss"].append(row)
                elif len(recent) > 1 and recent[1] < -0.15:
                    groups["2nd move after a loss"].append(row)
                elif any(x < -0.15 for x in recent[2:4]):
                    groups["3rd or 4th move after"].append(row)
                elif any(x < -0.15 for x in recent[4:]):
                    groups["5th or 6th move after"].append(row)
                elif recent[0] > 0.15:
                    groups["1st move after a gift"].append(row)
                elif max(map(abs, recent)) < 0.08:
                    groups["quiet game"].append(row)
    print("\nMood: a temperature above 1 is a human that is more random than the model")
    print(f"{'':>22}  {'n':>6}  temperature (90% range)  time / model")
    found = {}
    for name in sorted(groups):
        rows = groups[name]
        best, low, high, time = surprise(rows)
        found[name] = best
        print(f"{name:>22}  {len(rows):>6}  {best:.2f} ({low:.2f} to {high:.2f})        x{time:.2f}")
    # The middle of each group of clocks, and the end of the effect.
    clocks = {5: "clock below 10 s", 15: "clock 10 to 20 s", 30: "clock 20 to 40 s"}
    quiet = found["quiet game"]
    hurry = [[left, round(float(max(found[n] / quiet, 1)), 3)] for left, n in clocks.items()]
    return [*hurry, [60, 1.0]]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("jsonl", type=Path)
    parser.add_argument(
        "--compare",
        type=Path,
        help="a file of `people --born`: compares it with the same humans, and writes nothing",
    )
    arguments = parser.parse_args()
    people = read(arguments.jsonl)
    if arguments.compare:
        born = read(arguments.compare)
        games = {name: max(r["game"] for r in rows) for name, rows in born.items()}
        same = {
            name: [r for r in people[name] if r["game"] <= games[name]]
            for name in born
            if name in people
        }
        born = {name: born[name] for name in same}
        for title, group in (("HUMANS", same), ("PERSONALITIES", born)):
            print(f"\n{title}")
            recognize(group)
            openings(group)
        return
    person = leans(people)
    person["loyalty"] = openings(people)
    person["pace"] = pace(people)
    person["loss"] = tempers(people)
    person["hurry"] = mood(people)
    person["form"] = FORM
    lines = [f"  {json.dumps(key)}: {json.dumps(value)}" for key, value in person.items()]
    target = ROOT / "crates/brain/person.json"
    target.write_text("{\n" + ",\n".join(lines) + "\n}\n")
    print(f"\nwrote {target.relative_to(ROOT)} from {len(people)} humans")


if __name__ == "__main__":
    main()
