# Progress

This file records what is done, what is not done, and the evidence for each
item. Version 2 is first. Version 1 is below it.
The choices are in [docs/decisions.md](docs/decisions.md).
The items of version 2 are in [docs/SPEC.md](docs/SPEC.md).

## After version 2.2.0: the personality

On 2026-12-28, on the same computer:

- `cargo test --workspace`: 610 passed, 0 failed, 31 ignored.
- `cargo clippy` with warnings as errors, `cargo fmt --check`, the tests of the
  scripts, `scripts/texts.py --check`, and `scripts/licenses.py --check`: no
  problems.
- A script used the real application. A person is born and stays on the disk.
  A game at the table and a game of the screen player on a board in the memory
  each teach it one game. "Forget its games" keeps the person, and "Make a new
  person" gives a different one.
- [workbench/realism](workbench/realism) has the full output of the
  measurements. [docs/decisions.md](docs/decisions.md) has the results.

Not tested: a person after 50 or more real games, and the levels from 400 to
700.

## Version 2

### Evidence

On 2026-12-20, on macOS arm64 (Apple M5, 16 GB) with Rust 1.100:

- `cargo test --workspace`: 565 passed, 0 failed, 31 ignored.
- `cargo clippy --workspace --all-targets` with warnings as errors, and
  `cargo fmt --check`: no problems.
- `python3 -m unittest discover scripts`: 16 passed.
- `scripts/texts.py --check`: each of the 916 texts is in the translation
  file. `scripts/licenses.py --check`: the list has each of the 673 crates.
- The ignored tests that need the models or Stockfish: all passed.
- `cargo check` for `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, and
  `aarch64-unknown-linux-gnu`: no problems.
- `scripts/package.py aarch64-apple-darwin --try`: the disk image opens, and
  the engine archive plays a move at 1500 and at 2800.
- The window: a script clicks through the real application with the Slint
  test interface. It played or opened each of these: a game of two people, a
  promotion, a turn of the board, a draw offer, a premove, a resignation,
  blindfold, Chess960, odds, the ladder, a start from an opening, a takeback,
  a restart and a continue after a stop, "play again", each export, the
  endgame practice, "guess the move", the opening practice, a game only with
  the keyboard, a Tab through each control, the scale 1.6, a window of 480
  pixels, the dark theme, own pieces and own colors, a theme file, a change of
  a key, a backup and a restore, a game with a friend between two
  applications on this computer, and a Lichess bot against a local server.

### The levels

The same seed gives the same moves in version 1 and version 2. On 200
positions at each of the levels 500, 1000, 1500, 2000, 2400, and 2800:

| Model | Same move |
|---|---|
| 79M fp32 with history | 1,200 of 1,200 |
| 79M fp16 with history | 1,183 of 1,200 |

Version 2 keeps an fp16 model as fp32 numbers in the memory. This is the
cause of the 17 different moves. The model still agrees with the original
Maia-3 on 998 of 1,000 first moves.

Each built-in opponent in 200 games, at most 75 moves each:

| Character | Opponent | Games | Measured | Error | Standard error |
|---|---|---|---|---|---|
| pip (500) | Imperator 700 | 200 | 513 | +13 | 22 |
| tulla (800) | Imperator 1000 | 200 | 761 | -39 | 27 |
| bruno (1100) | Stockfish 1320 | 200 | 1153 | +53 | 25 |
| vesna (1400) | Stockfish 1400 | 200 | 1346 | -54 | 23 |
| marek (1700) | Stockfish 1700 | 200 | 1728 | +28 | 23 |
| sabira (2000) | Stockfish 2000 | 200 | 1958 | -42 | 23 |
| corvin (2400) | Stockfish 2400 | 200 | 2407 | +7 | 22 |
| noctara (2800) | Stockfish 2800 | 200 | 2809 | +9 | 19 |

Each one is within 75 Elo of its label. Stockfish has no level below 1320, so
the two lowest characters play against a lower level of Imperator.

This table is for version 2.2.0 and earlier. After it, the levels from 800 to
2400 play only from the human model, and they are weaker against Stockfish.
Five opponents have a new measurement, in 100 games each:

| Character | Opponent | Measured | Standard error |
|---|---|---|---|
| bruno (1100) | Stockfish 1320 | 1254 | 33 |
| vesna (1400) | Stockfish 1400 | 1379 | 33 |
| marek (1700) | Stockfish 1700 | 1582 | 35 |
| sabira (2000) | Stockfish 2000 | 1752 | 40 |
| corvin (2400) | Stockfish 2400 | 2016 | 50 |

### The budgets

A release build with the 79M fp16 model, on an Apple M5:

| What | Target | Measured |
|---|---|---|
| Start until the board is there | below 1 s | 0.11 to 0.12 s. The first start after the build took 1.32 s. |
| A click until the piece moves | below 16 ms | about 3 ms, and 8 ms for the picture |
| A bot move, without the human delay | below 50 ms | 12.7 ms at 1500 and 2000, 37.2 ms at 2400 (p95 39.9 ms), 34.7 ms at 2800 |
| Memory during a game | below 1 GB | 449 MB. At 2800: 450 MB and 158 MB for Stockfish. 738 MB for a moment while the model loads. |
| Processor when nobody plays | below 1 percent | 0.0 percent. 0.2 percent while a person thinks in a game. |
| The download without models | below 60 MB | 22.2 MB for the disk image |
| Search in 10,000 games | below 100 ms | below 100 ms |

A review of 40 moves shows its first results before 0.5 s and is complete
after 3.48 s.

The time of one prediction, with no cache:

| Model | Version 1 | Version 2 |
|---|---|---|
| 79M fp16 with history | 29.0 ms | 12.9 ms |
| 79M fp32 with history | 12.7 ms | 12.5 ms |
| 79M fp16 | 31.0 ms | 13.8 ms |
| 79M fp32 | 15.1 ms | 14.1 ms |
| 5M fp32 | 3.9 ms | 3.5 ms |

### The items

Each item of [docs/SPEC.md](docs/SPEC.md) has code and tests, except where the
table says something different. "Window" means that a script also used the
item in the real application.

| Items | State |
|---|---|
| F1 to F6 | Done. The download of the real files was tested with the addresses of the release. |
| B1 to B11 | Done, window. |
| P1 to P16 | Done, window. Nobody saw the message of the adaptive level (P11) in the window. |
| O1 to O5 | Done. The table above measures O1. |
| C1 to C13 | Done, window. Nobody heard the voice of C13. |
| T1 to T6 | Done, window. The download of the puzzle database (311 MB) was not tested in the application. |
| L1 to L6 | Done, window. |
| E1 to E8 | Done, window. Nobody dragged a real file onto the window for E1. |
| U1 to U7 | Done, window. Nobody heard the sounds of U3. |
| N1 to N9 | Done between two applications on one computer. The test in two homes is not done. |
| I1 to I6 | Done against a local server. No game on Lichess, because that needs a bot account of the author. |
| S1 to S3 | Done. S4 is not done: it needs a real screen and a real mouse. |
| A1 to A9 | Done, window. Nobody used a screen reader for A6. A7 has English only. |
| K1, K2 | Done for macOS. The release workflow of 2.0.0 built the Windows installer and the two AppImages. Nobody installed them on a real computer. |
| K3 | Not done. A signature needs a certificate that costs money. `CODESIGN_IDENTITY` in `scripts/package.py` is the place for it. |
| K4 | Done. |
| K5 | The files for Homebrew, winget, and Flathub are in `packaging/stores`. Nobody sent them to the stores. |

### Not tested

- A game in two homes over the internet.
- A bot account on Lichess with 50 casual games.
- The screen player on a real screen with the real mouse.
- Five people who do not know the project.
- The Windows installer and the AppImage on a real computer.
- The sound, the voice, the system key store, and a screen reader.

## Version 1

This part is the plan to version 1.0.0.
A box with an `x` is done.
A box without an `x` is not done.
Each phase ended with something that runs.

### Evidence

On 2026-12-19 and 2026-12-20, on macOS arm64 (Apple M5) with Rust 1.100:

- `cargo test --workspace`, `cargo clippy` with warnings as errors, and
  `cargo fmt --check`: no problems at each commit.
- `python3 -m unittest discover scripts`: 9 passed.
- `scripts/fetch_models.py`: both 79M files, Stockfish 19, and fastchess are
  present with the correct hashes.
- The UCI engine: 204 games in fastchess between the levels 800, 1500, and
  2400. Each game had a normal end, with no illegal move.
- The think time: on 2,000 moves that the fit did not see, 5.6 percent of the
  moves are in a different row of the histogram than the human moves. Before
  the fit, it was 33.3 percent of 6,000 moves.
- The vision: 200 of 200, 300 of 300, and 24 of 24 screenshots of the local
  board gave the correct position. They have 15 themes: 3 sets of pieces with
  5 colors each.
- The mouse: 20 full games on the local board in a browser without a window
  had no click without an effect. Ten used drags at 800 against 1500, and ten
  used clicks at 1900 against 2500.
- The program on the screen: one more game with human times and a human mouse
  speed, at 1100 against 2200, had no error. `imperator-otb` also starts with
  the real screen, mouse, and keyboard.

Not tested:

- A full game with the real screen and the real mouse. The screen was locked.
- Windows and Linux, except for the jobs of CI. The match job of CI did not
  run on GitHub.
- TensorRT and CUDA. They need a machine with an NVIDIA card.
- A chess site. The tests use the local board only.

Maia-3 in ONNX Runtime against the original PyTorch model, on 1,000 positions:

| Model | Same first move | Largest error of a probability |
|---|---|---|
| 5M fp16 | 998 | 0.0040 |
| 5M fp32 | 1000 | 0.000005 |
| 79M fp16 | 996 | 0.0047 |
| 79M fp32 | 1000 | 0.000006 |
| 79M fp16 with history | 998 | 0.0040 |
| 79M fp32 with history | 1000 | 0.0014 |

The time of one prediction on the CPU of an Apple M5, with no cache, from
`cargo bench -p imperator-maia`:

| Model | Median |
|---|---|
| 5M fp32 | 3.9 ms |
| 79M fp32 with history | 12.7 ms |
| 79M fp32 | 15.1 ms |
| 79M fp16 with history | 29.0 ms |
| 79M fp16 | 31.0 ms |

### The design

```text
 FEN or PGN file      UCI from a GUI      screen reader
        |                    |                  |
        +--------------------+------------------+
                             |
                    validator (shakmaty)
                             |
                           brain
        below 600     Maia-3 at 600, higher temperature, blunders
        600 to 2000   a sample from Maia-3
        2000 to 2600  the moves that Maia-3 and Stockfish share
        above 2600    the best Stockfish moves, weighted by Maia-3
                             |
                  timing (human think time)
                             |
        +--------------------+------------------+
        |                    |                  |
   UCI bestmove            mouse         analysis report
```

The stages on the screen are threads: capture, recognize, brain, timing, act.
Bounded channels connect them.
The brain answers immediately.
Then the timing model waits, so the delay is never part of the computation.

### Phase 0: The repository

- [x] Add the workspace with one crate for each part.
- [x] Send the log to the standard error with `tracing`.
- [x] Add CI for the format, the lints, and the tests.
- [x] Add `scripts/fetch_models.py` for Maia-3 (fp16 and fp32) and Stockfish.
- [x] **Done when:** `cargo build --release` passes and the models are present.

### Phase 1: Maia-3

- [x] Encode a position and the two Elo values into the input tensors.
- [x] Decode the move logits, keep the legal moves, and apply a softmax with a
      temperature.
- [x] Use TensorRT, then CUDA, then the CPU. Warm up at the start. CoreML is
      available, but it is not automatic, because it is slower here.
- [x] Add an LRU cache. The key holds the positions that the model sees and
      the two Elo values.
- [x] The first move agrees with the original Python model on 99 percent of
      1,000 test positions.
- [ ] The p50 time is below 5 ms on an RTX 5060. This needs that machine.

### Phase 2: The UCI engine and the brain

- [x] Add `uci`, `isready`, `position`, `go`, `stop`, and `setoption` with
      `UCI_Elo`, `Temperature`, and `HumanTiming`.
- [x] Keep one Stockfish process open with `MultiPV` and `go nodes`. The
      default is one thread, as in the matches, and 512 MB of hash.
- [x] Add the Elo policy. Call Stockfish only when the level needs it.
- [x] **Done when:** 200 games at 800, 1500, and 2400 have no illegal move and
      no crash. fastchess played them, not Cute Chess.

### Phase 3: Calibration

- [x] Add `imperator-cli calibrate`. It plays matches with fastchess against
      Stockfish at known `UCI_Elo` levels.
- [x] Write a table from the target Elo to the temperature, the Stockfish
      weight, and the blunder rate, from 400 to 3000 in steps of 100.
- [x] **Done when:** the measured strength is within 75 Elo of the target, or
      within 150 Elo below 600 and above 2600. The last measurement of each
      level is inside this limit.

| Level | Games | Measured | Error | Standard error |
|---|---|---|---|---|
| 3000 | 100 | 2986 | -14 | 25 |
| 2900 | 100 | 2859 | -41 | 27 |
| 2800 | 100 | 2793 | -7 | 27 |
| 2700 | 100 | 2748 | +48 | 29 |
| 2600 | 200 | 2586 | -14 | 21 |
| 2500 | 200 | 2502 | +2 | 21 |
| 2400 | 200 | 2381 | -19 | 21 |
| 2300 | 200 | 2286 | -14 | 22 |
| 2200 | 200 | 2203 | +3 | 23 |
| 2100 | 100 | 2059 | -41 | 32 |
| 2000 | 100 | 1976 | -24 | 33 |
| 1900 | 100 | 1883 | -17 | 33 |
| 1800 | 100 | 1779 | -21 | 33 |
| 1700 | 100 | 1683 | -17 | 33 |
| 1600 | 100 | 1534 | -66 | 34 |
| 1500 | 100 | 1490 | -10 | 33 |
| 1400 | 200 | 1412 | +12 | 23 |
| 1300 | 100 | 1303 | +3 | 32 |
| 1200 | 100 | 1127 | -73 | 37 |
| 1100 | 100 | 1117 | +17 | 38 |
| 1000 | 100 | 1002 | +2 | 37 |
| 900 | 100 | 868 | -32 | 39 |
| 800 | 100 | 768 | -32 | 38 |
| 700 | 100 | 634 | -66 | 36 |
| 600 | 100 | 552 | -48 | 35 |
| 500 | 100 | 502 | +2 | 29 |
| 400 | 100 | 450 | +50 | 28 |

How to read this table:

- The games are new. The calibration did not see them.
- A level from 1100 plays against Stockfish with `UCI_Elo`. A level below 1100
  plays against the Imperator level that is 200 above it, so the errors add up.
- The first check of 27 levels had six levels outside the limit: 1400 and 2200
  to 2600. Two faults in the choice of a move caused the errors from 2200 to
  2600. These levels have a new calibration after the fix.
- The first measurement of 1400 was 1506 in 100 games. The style of the level
  did not change. The table shows the second measurement, with 200 games. The
  two together give approximately 1440.
- Between the levels of the table, 2150 measured 2181 in 100 games. In 200
  games each, 2640 measured 2597, 2679 measured 2644, and 2680 measured 2727.
- The levels 1600, 1200, and 700 are near the limit. With 100 games, the
  standard error is too large to prove that they are inside it.
- The scale is the scale of Stockfish. Nobody measured the levels against
  humans.

### Phase 4: Timing

- [x] Calculate the think time from the policy entropy, the number of legal
      moves, the change of the evaluation, the clock, and the move number.
- [x] Play forced moves and recaptures fast. Add log-normal variation.
- [x] **Done when:** a histogram of the times looks like human games at a
      similar Elo.

### Phase 5: Vision

- [x] Capture only the board, approximately 25 times each second.
- [x] Find the grid one time, then lock it. Find it again if the window moves.
- [x] Find the orientation from the first position. The program does not read
      the labels.
- [x] Add a command that cuts the piece templates out of the first position.
- [x] Compare only the squares that changed.
- [x] Find the move from the change, and check it with `shakmaty`. If no legal
      move fits, scan the full board. If that fails, wait and tell the user.
- [x] Handle highlights, arrows, and a turned board.
- [x] **Done when:** all of 200 screenshots in 3 or more themes give the
      correct FEN, and a full board takes less than 5 ms.

### Phase 6: The mouse

- [x] Convert a square to a point on the screen.
- [x] Drag a piece on a curved path. Use two clicks if a drag fails.
- [x] Choose the piece of a promotion.
- [x] Check the move on the screen. Try one more time, then pause.
- [x] Add a key that pauses or stops at any time.
- [x] **Done when:** 20 full games on the local board have no wrong click.

### Phase 7: Play on the screen

- [x] Connect the vision, the brain, the timing, and the mouse.
- [x] Let the user choose the sides and the Elo of each side.
- [x] A full game runs with no help at two Elo settings, in a browser without
      a window.
- [ ] The same game runs on a real screen with the real mouse.

### Phase 8: Analysis

- [x] Read a PGN file or one position.
- [x] Show the human probability of each move next to the Stockfish evaluation
      and the best line.
- [x] Mark the moves where humans at that level usually make an error.
- [x] Write a table in the terminal and JSON.
- [x] **Done when:** a PGN file with 40 moves takes less than 2 seconds. It
      took between 1.35 and 1.65 seconds in 5 runs, with the fp32 model.

### The time budget

| Stage | Target (p50) | Measured |
|---|---|---|
| Capture of the board | below 3 ms | 15.7 ms on macOS for 576 x 576 points |
| Recognition of one move | below 2 ms | 0.4 ms at 480 pixels, 0.9 ms at 960 pixels |
| Maia-3 on the GPU, with no cache | below 5 ms | no NVIDIA card here. 12.7 ms on the CPU of an Apple M5 |
| Stockfish at a high Elo | the configured nodes or time | 25 ms for 50,000 nodes on one thread |
| All computation, without the deliberate delay | 12.4 ms with Maia-3 only, 37 ms with Stockfish |

The capture misses its target on macOS. The program takes a picture each
40 ms, so this does not slow down a game.

The computation misses its target from level 2200, because these levels use
Stockfish. More threads are faster, but they reach a lower depth with the same
nodes, and the level is then not correct.

Measure with `tracing` spans first.
Do not make code faster without a benchmark that shows the gain.

### Tests

- Unit tests: the encoding, the decoding, the legal moves, the Elo policy, and
  the conversion of squares to points.
- Golden tests: fixed positions with the moves of the original Maia-3.
- Vision tests: screenshots with a known FEN in `tests/fixtures/boards/`.
- Match tests: short fastchess matches in CI on the CPU.
- End-to-end tests: full games on the local board in a browser.
- Perft: the standard positions.

### Risks

| Risk | Answer |
|---|---|
| The ONNX input format is not as expected | Compare with the original model before other code uses it. |
| A sample from the model is weaker than its label | Use the calibration table, not the label. |
| A site changes its page | Use one configuration for each site, and check each move on the screen. |
| TensorRT is hard to install on Windows | Use CUDA, then the CPU. |
| Two rating scales get mixed | Use Lichess blitz inside, and convert only in the user interface. |
