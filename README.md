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
  <a href="#what-it-does"><b>Features</b></a> |
  <a href="#use-it-in-a-chess-gui"><b>Use</b></a> |
  <a href="#fair-play"><b>Fair play</b></a> |
  <a href="#install"><b>Install</b></a> |
  <a href="#build-from-source"><b>Build</b></a> |
  <a href="PROGRESS.md"><b>Roadmap</b></a> |
  <a href="docs/decisions.md"><b>Decisions</b></a>
</p>

</div>

---

> [!NOTE]
> Nobody tested a full game on a real screen with the real mouse, and the speed
> on an NVIDIA card is not known. [PROGRESS.md](PROGRESS.md) shows the evidence
> for each part.

---

## Overview

**Imperator** is a chess bot for each Elo level from 400 to 3000.

A usual engine at a low level plays strong moves and then makes a strange
error. Imperator asks a different question: what does a human at this level
play here? The [Maia-3](https://github.com/CSSLab/maia3) network learned the
answer from human games on Lichess. At high levels, Stockfish removes the
weak moves.

## What it does

- **Plays as a UCI engine** in a chess GUI, at the Elo that you set.
- **Analyses your games.** It shows what a human at your level plays next to
  the best move of Stockfish, and it marks the positions where humans at that
  level usually make an error.
- **Plays on a board on your screen.** It reads a local board, where both sides
  use the same device, and moves the pieces with the mouse.

## Fair play

Do not use Imperator in a game against another person who does not know about
it. Chess sites do not permit this. To play online, use the
[Lichess Bot API](https://lichess.org/api#tag/Bot) with a registered bot
account.

## Install

1. Download the archive for your system from the
   [latest release](https://github.com/Stiven-Gjekaj/Imperator/releases/latest),
   and extract it. There are archives for macOS on Apple silicon, Windows on
   x86-64, and Linux on x86-64 and arm64.
2. Download Maia-3 and Stockfish into the same folder. This needs Python 3.11
   or later, and approximately 700 MB. On Windows, write `python` and not
   `python3`.

   ```bash
   python3 scripts/fetch_models.py
   ```

3. Add `imperator-uci` to your chess GUI.

The programs do not have a signature from Apple or Microsoft, so the system
can show a warning at the first start. `SHA256SUMS` has the hash of each
archive. In an archive, the programs are in the top folder, and not in
`target/release`. On Linux, the programs cannot read the screen or move the
mouse.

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

On a computer with no NVIDIA card, convert the model with
[uv](https://docs.astral.sh/uv/). The program is then two times faster:

```bash
uv run scripts/make_fp32.py
```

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

Play 21 full games on the local board in a browser without a window. This
needs Google Chrome:

```bash
cargo test --release -p imperator-otb --test chrome -- --ignored --test-threads=1
```

Each program writes its log to the standard error. Set `IMPERATOR_LOG` to
change the level, for example `IMPERATOR_LOG=debug`.

## Use it in a chess GUI

Add the program `target/release/imperator-uci` as a UCI engine. These options
are different from the options of other engines:

| Option | Default | What it does |
|---|---|---|
| `UCI_Elo` | 1500 | The level, from 400 to 3000. It is a Lichess blitz rating. |
| `OpponentElo` | 0 | The rating of the other player. 0 is the same level. |
| `Temperature` | 100 | How much the moves vary, in percent of the usual value. |
| `HumanTiming` | false | Waits as long as a human before each move. |
| `Nodes` | 50000 | The nodes of Stockfish for each move at a high level. |
| `Seed` | 0 | A number other than 0 gives the same moves each time. |

## Analyse a game

```bash
target/release/imperator-cli analyse game.pgn
```

The table shows each move, the part of the humans at that level who play it,
the evaluation, and the best move. `--json` writes JSON. `--fen` analyses one
position.

## Play on the screen

This is for a board that two players use on one computer.

1. On macOS, permit your terminal to use Screen Recording and Accessibility.
   These are in System Settings, Privacy & Security.
2. Open a local board. The file `tests/board/index.html` is one.
3. Show the first position, and let the program learn the pieces. This is not
   necessary for the board in this repository, because it has the theme
   `local/burnett-brown`.

   ```bash
   target/release/imperator-otb calibrate --theme mysite/mytheme
   ```

4. Start the program for Black, for White, or for the two sides.

   ```bash
   target/release/imperator-otb play --theme local/burnett-brown --black 1500
   ```

**Escape** pauses the program and gives you the mouse. The next Escape starts
it again. **Shift and Escape** stop it. If the board does not show a legal
position, the program waits and tells you.

`watch` writes the moves on the board and does not touch the mouse.

## Measure the levels

In matches against Stockfish, each level is within 75 Elo of its number.
[PROGRESS.md](PROGRESS.md#phase-3-calibration) has the table. The scale is the
`UCI_Elo` of Stockfish. Nobody measured the levels against humans.

`crates/brain/calibration.json` has the style of each level. To measure the
levels again, download fastchess and start the matches. This takes some hours.

```bash
python3 scripts/fetch_models.py --fastchess
target/release/imperator-cli calibrate
target/release/imperator-cli calibrate --verify --games 200
```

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
| `scripts` | The scripts that download the models and make the data. |
| `tests/board` | The local board for the tests. |
| `tests/fixtures` | The screenshots of the board, with the correct positions. |
| `assets` | The banner, the logo, and the pictures of the pieces. |
| `docs` | The documentation. |

## License

Imperator is free software under the
[GNU General Public License, version 3 or later](LICENSE).

Imperator does not contain Maia-3 or Stockfish. The script downloads them.
Maia-3 has the AGPL-3.0 license. Stockfish has the GPL-3.0 license.
