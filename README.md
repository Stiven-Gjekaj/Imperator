<div align="center">

![Imperator](assets/banner.svg)

### A chess bot that plays like a human at your level

_Maia-3 predicts the move of a human. Stockfish adds the strength._

![Rust](https://img.shields.io/badge/rust-66bb6a?style=for-the-badge&logo=rust&logoColor=0f1115)
![Windows](https://img.shields.io/badge/windows-81a4f0?style=for-the-badge&logo=windows&logoColor=0f1115)
![macOS](https://img.shields.io/badge/macos-f5b041?style=for-the-badge&logo=apple&logoColor=0f1115)
![Linux](https://img.shields.io/badge/linux-f28a3d?style=for-the-badge&logo=linux&logoColor=0f1115)
[![GPL-3.0 licence](https://img.shields.io/badge/gpl--3.0_licence-ef5350?style=for-the-badge&logoColor=0f1115)](LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Stiven-Gjekaj/Imperator/ci.yml?branch=main&style=for-the-badge&label=ci&labelColor=e8f5e9&color=e8f5e9)](https://github.com/Stiven-Gjekaj/Imperator/actions/workflows/ci.yml)

<p align="center">
  <a href="#overview"><b>Overview</b></a> |
  <a href="#what-it-will-do"><b>Features</b></a> |
  <a href="#fair-play"><b>Fair play</b></a> |
  <a href="#build-from-source"><b>Build</b></a> |
  <a href="PROGRESS.md"><b>Roadmap</b></a> |
  <a href="docs/decisions.md"><b>Decisions</b></a>
</p>

</div>

---

> [!NOTE]
> **Imperator does not play yet.** Maia-3 operates and agrees with the
> original model. The next step is the UCI engine.
> [PROGRESS.md](PROGRESS.md) shows what is done and what is next.

---

## Overview

**Imperator** is a chess bot for each Elo level from 400 to 3000.

A usual engine at a low level plays strong moves and then makes a strange
error. Imperator asks a different question: what does a human at this level
play here? The [Maia-3](https://github.com/CSSLab/maia3) network learned the
answer from human games on Lichess. At high levels, Stockfish removes the
weak moves.

## What it will do

- **Play as a UCI engine** in a chess GUI, at the Elo that you set.
- **Analyse your games.** It shows what a human at your level plays next to
  the best move of Stockfish, and it marks the positions where humans at that
  level usually make an error.
- **Play on a board on your screen.** It reads a local board, where both sides
  use the same device, and moves the pieces with the mouse.

## Fair play

Do not use Imperator in a game against another person who does not know about
it. Chess sites do not permit this. To play online, use the
[Lichess Bot API](https://lichess.org/api#tag/Bot) with a registered bot
account.

## Build from source

You need Rust 1.97 or later and Python 3.11 or later.

```bash
git clone https://github.com/Stiven-Gjekaj/Imperator
cd Imperator
python3 scripts/fetch_models.py
cargo build --release
```

The script downloads the 79M models (624 MB) and Stockfish 19 (approximately
80 MB) into `models/`. To get a smaller model, use `--size 23m`
or `--size 5m`.

To make a faster build for your own processor only:

```bash
RUSTFLAGS="-C target-cpu=native" cargo build --release
```

Run the tests:

```bash
cargo test --workspace
python3 -m unittest discover scripts
```

Compare the models with the original Maia-3. This needs the 5M and the 79M
models:

```bash
cargo test --release -p imperator-maia -- --ignored
```

Each program writes its log to the standard error. Set `IMPERATOR_LOG` to
change the level, for example `IMPERATOR_LOG=debug`.

## Project layout

| Path | What it holds |
|---|---|
| `crates/core` | The types and the setup that each part shares. |
| `crates/maia` | The Maia-3 network. |
| `crates/stockfish` | The Stockfish process. |
| `crates/brain` | The choice of a move for an Elo level. |
| `crates/timing` | The think time. |
| `crates/vision` | The reader of the board on the screen. |
| `crates/control` | The mouse. |
| `crates/uci` | The UCI protocol. |
| `crates/analysis` | The reports. |
| `apps/imperator-uci` | The UCI engine. |
| `apps/imperator-otb` | The play on the screen. |
| `apps/imperator-cli` | The analysis, the calibration, and the tools. |
| `scripts` | The scripts that download the models, make the golden data, and draw the banner. |
| `assets` | The banner and the logo. |
| `docs` | The documentation. |

## License

Imperator is free software under the
[GNU General Public License, version 3 or later](LICENSE).

Imperator does not contain Maia-3 or Stockfish. The script downloads them.
Maia-3 has the AGPL-3.0 license. Stockfish has the GPL-3.0 license.
