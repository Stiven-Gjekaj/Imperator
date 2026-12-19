# Changelog

Each section lists the changes of one phase until the first release.

## Phase 0: The repository

- A Cargo workspace with nine library crates and three programs. The programs
  start and write a log line, but they do not play yet.
- A log on the standard error. `IMPERATOR_LOG` changes its level.
- `scripts/fetch_models.py` downloads the Maia-3 models and Stockfish, and
  checks the hash of each download.
- CI on Linux, macOS, and Windows.

## Phase 1: Maia-3

- `imperator-core` has the game, the Elo rating, and the location of the
  models.
- `imperator-maia` gives a probability for each legal move, and the chances of
  a win, a draw, and a loss. It has a temperature and a cache.
- The download script also gets the 79M model that sees the last eight
  positions.
- Golden tests compare each model with the original Maia-3 on 1,000 positions.
