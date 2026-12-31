<div align="center">

![Imperator](assets/banner.svg)

### A chess game with an opponent that plays like a human at your level

_Play somebody at your level, then learn what players at your level do wrong._

[![Downloads](https://img.shields.io/github/downloads/Stiven-Gjekaj/Imperator/total?style=for-the-badge&label=downloads&labelColor=0f1115&color=f5b041&logo=github&logoColor=f5b041)](https://github.com/Stiven-Gjekaj/Imperator/releases)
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
> Nobody tested a game in two homes, a bot account on Lichess, or the screen
> player with the real mouse. [PROGRESS.md](PROGRESS.md) shows the evidence for
> each part.

---

## Overview

**Imperator** is a chess game with its own opponent and its own coach, for
each Elo level from 400 to 3000. All of it operates on your computer, with no
account and no network after the first start.

A usual engine at a low level plays strong moves and then makes a strange
error. Imperator asks a different question: what does a human at this level
play here? The [Maia-3](https://github.com/CSSLab/maia3) network learned the
answer from human games on Lichess. From level 2500, Stockfish removes the
weak moves.

## What it does

- **Plays against you** in its own window. Eight opponents from 500 to 2800
  have a name and a style, and you can make your own.
- **Is one person.** Your Imperator has its own habits, openings, and pace,
  from the spread of real players. It keeps them at each level, and it learns
  from its games. No other Imperator plays exactly like yours.
- **Reviews your games.** It shows the three moments that decided a game, the
  move that players 200 Elo higher find, and an explanation in words. Your
  errors return as puzzles.
- **Keeps a library** of your games, with search, statistics, a backup, and
  exports to PGN, PNG, SVG, GIF, video, and HTML.
- **Plays a friend** over the internet with an invite as text. The two programs
  connect directly, with no server of ours.
- **Plays on Lichess** as a bot account, through the Bot API.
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
account. The application plays on Lichess only with such an account, and it
gives no help during a game against a friend.

## Install

Download the application for your system from the
[latest release](https://github.com/Stiven-Gjekaj/Imperator/releases/latest):

| System | File |
|---|---|
| macOS on Apple silicon | `Imperator-<version>-macos-aarch64.dmg` |
| Windows on x86-64 | `Imperator-<version>-windows-x86_64.exe`, an installer |
| Linux on x86-64 and arm64 | `Imperator-<version>-linux-<processor>.AppImage` |

At the first start, the application downloads Maia-3 and Stockfish. It shows
the size and the license of each file first. The small model arrives first, so
you can play soon. The large model continues in the background.

The packages do not have a signature from Apple or Microsoft, so the system
can show a warning at the first start. `SHA256SUMS` has the hash of each file.

### The engine only

The archives `imperator-engine-...` have the three programs with no window,
for a chess GUI and the terminal.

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

In an archive, the programs are in the top folder, and not in
`target/release`. On Linux, the programs cannot read the screen or move the
mouse.

## Build from source

You need Rust 1.97 or later and Python 3.11 or later.

```bash
git clone https://github.com/Stiven-Gjekaj/Imperator
cd Imperator
python3 scripts/fetch_models.py
cargo build --release
cargo run --release -p imperator
```

The last command starts the application. The script downloads the 79M models (624 MB) and Stockfish 19 (approximately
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
| `Personality` | 0 | A number other than 0 gives a person with its own habits and openings. |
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

A level is a Lichess blitz rating. The levels from 800 to 2400 play from the
human model only, so they make the errors of humans with this rating. The
scale of Stockfish, `UCI_Elo`, is different. In matches against Stockfish, the
levels have these numbers:

| Level | `UCI_Elo` of Stockfish | Error | Games |
|---|---|---|---|
| 1100 | 1299 | 33 | 100 |
| 1200 | 1254 | 34 | 100 |
| 1300 | 1303 | 32 | 100 |
| 1400 | 1410 | 33 | 100 |
| 1500 | 1359 | 35 | 100 |
| 1600 | 1420 | 37 | 100 |
| 1700 | 1493 | 39 | 100 |
| 1800 | 1490 | 45 | 100 |
| 1900 | 1603 | 45 | 100 |
| 2000 | 1757 | 42 | 100 |
| 2100 | 1883 | 39 | 100 |
| 2200 | 1934 | 43 | 100 |
| 2300 | 1952 | 49 | 100 |
| 2400 | 2052 | 48 | 100 |
| 2500 | 2394 | 41 | 60 |
| 2600 | 2543 | 41 | 60 |

The application shows this rating in brackets, for example "2000 (1757)". Where
a level measured less than the level below it, the application shows the mean
of the two. Between two levels, it shows an estimate. Below 1100, Stockfish has
no rating.

From 2680, the levels did not change. They are within 75 Elo of their number
on the scale of Stockfish. Nobody measured a level in games against humans.

`crates/brain/calibration.json` has the style of each level. To measure the
levels again, download fastchess and start the matches. This takes some hours.

```bash
python3 scripts/fetch_models.py --fastchess
target/release/imperator-cli calibrate
target/release/imperator-cli calibrate --verify --games 200
```

The first of these two commands searches for the strength of Stockfish. It
replaces the human levels, so keep a copy of the file.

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
| `crates/match` | The rules of one game: the clocks, the offers, and the result. |
| `crates/opponents` | The characters and their styles. |
| `crates/models` | The download of the models. |
| `crates/coach` | The review, the explanations, and the training. |
| `crates/library` | The games and the other data, in SQLite. |
| `crates/export` | PGN, PNG, SVG, GIF, video, and HTML. |
| `crates/link` | The game with a friend over the network. |
| `crates/lichess` | The Lichess Bot API. |
| `apps/imperator` | The application with a window. |
| `apps/imperator-uci` | The UCI engine. |
| `apps/imperator-otb` | The play on the screen. |
| `apps/imperator-cli` | The analysis, the calibration, and the tools. |
| `scripts` | The scripts that download the models, make the data, and make the packages. |
| `packaging` | The files for the installer, the AppImage, and the stores. |
| `tests/board` | The local board for the tests. |
| `tests/fixtures` | The screenshots of the board, with the correct positions. |
| `assets` | The banner, the logo, and the pictures of the pieces. |
| `docs` | The documentation. |

## License

Imperator is free software under the
[GNU General Public License, version 3 or later](LICENSE). The application
uses Slint under the GPL version 3 only, so the application is under that
version. [assets/LICENSES.md](assets/LICENSES.md) has the source and the
license of each picture, sound, and crate.

Imperator does not contain Maia-3 or Stockfish. The script downloads them.
Maia-3 has the AGPL-3.0 license. Stockfish has the GPL-3.0 license.
