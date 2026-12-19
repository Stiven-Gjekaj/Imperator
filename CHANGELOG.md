# Changelog

Each section lists the changes of one phase until the first release.

## Phase 0: The repository

- A Cargo workspace with nine library crates and three programs. The programs
  start and write a log line, but they do not play yet.
- A log on the standard error. `IMPERATOR_LOG` changes its level.
- `scripts/fetch_models.py` downloads the Maia-3 models and Stockfish, and
  checks the hash of each download.
- CI on Linux, macOS, and Windows.
