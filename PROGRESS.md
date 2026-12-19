# Progress

This file is the plan to version 1.0.0.
It records what is done, what is next, and the evidence for each item.
The choices are in [docs/decisions.md](docs/decisions.md).

A box with an `x` is done.
A box without an `x` is not done.
Each phase ends with something that runs.
A human examines each phase before the next phase starts.

## Evidence

On 2026-12-19, on macOS arm64 with Rust 1.100:

- `cargo build --release`: passed.
- `cargo test --workspace`: 5 passed.
- `cargo clippy` with warnings as errors, and `cargo fmt --check`: no problems.
- `python3 -m unittest discover scripts`: 8 passed.
- `scripts/fetch_models.py`: both 79M files and Stockfish 19 are present with
  the correct hashes. Stockfish starts and answers.
- Not tested here: the script with a real download on Windows and on Linux.

Maia-3 in ONNX Runtime against the original PyTorch model, on 1,000 positions:

| Model | Same first move | Largest error of a probability |
|---|---|---|
| 5M fp16 | 998 | 0.0040 |
| 5M fp32 | 1000 | 0.000005 |
| 79M fp16 | 996 | 0.0047 |
| 79M fp32 | 1000 | 0.000006 |
| 79M fp16 with history | 996 | 0.0042 |

The time of one prediction on the CPU of an Apple M5, with no cache, from
`cargo bench -p imperator-maia`:

| Model | Median |
|---|---|
| 5M fp32 | 3.5 ms |
| 79M fp32 | 12.8 ms |
| 79M fp16 | 28.4 ms |
| 79M fp16 with history | 27.9 ms |

TensorRT and CUDA are not tested. They need a machine with an NVIDIA card.

## The design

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

## Phase 0: The repository

- [x] Add the workspace with one crate for each part.
- [x] Send the log to the standard error with `tracing`.
- [x] Add CI for the format, the lints, and the tests.
- [x] Add `scripts/fetch_models.py` for Maia-3 (fp16 and fp32) and Stockfish.
- [x] **Done when:** `cargo build --release` passes and the models are present.

## Phase 1: Maia-3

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

## Phase 2: The UCI engine and the brain

- [ ] Add `uci`, `isready`, `position`, `go`, `stop`, and `setoption` with
      `UCI_Elo`, `Temperature`, and `HumanTiming`.
- [ ] Keep one Stockfish process open with `MultiPV` and `go nodes`. The
      default is all physical cores but one, and 512 MB of hash.
- [ ] Add the Elo policy. Call Stockfish only when the level needs it.
- [ ] **Done when:** 200 games in Cute Chess at 800, 1500, and 2400 have no
      illegal move and no crash.

## Phase 3: Calibration

- [ ] Add `imperator-cli calibrate`. It plays matches with fastchess against
      Stockfish at known `UCI_Elo` levels.
- [ ] Write a table from the target Elo to the temperature, the Stockfish
      weight, and the blunder rate, from 400 to 3000 in steps of 100.
- [ ] **Done when:** the measured strength is within 75 Elo of the target, or
      within 150 Elo below 600 and above 2600.

## Phase 4: Timing

- [ ] Calculate the think time from the policy entropy, the number of legal
      moves, the change of the evaluation, the clock, and the move number.
- [ ] Play forced moves and recaptures immediately. Add log-normal variation.
- [ ] **Done when:** a histogram of the times looks like human games at a
      similar Elo.

## Phase 5: Vision

- [ ] Capture only the board, 20 to 30 times each second.
- [ ] Find the grid one time, then lock it. Find it again if the window moves.
- [ ] Find the orientation from the labels or from the first position.
- [ ] Add a command that cuts the piece templates out of the first position.
- [ ] Compare only the squares that changed.
- [ ] Find the move from the change, and check it with `shakmaty`. If no legal
      move fits, scan the full board. If that fails, pause and tell the user.
- [ ] Handle highlights, arrows, and a turned board.
- [ ] **Done when:** all of 200 screenshots in 3 or more themes give the
      correct FEN, and a full board takes less than 5 ms.

## Phase 6: The mouse

- [ ] Convert a square to a point on the screen.
- [ ] Drag a piece on a curved path. Use two clicks if a drag fails.
- [ ] Choose the piece of a promotion.
- [ ] Check the move on the screen. Try one more time, then pause.
- [ ] Add a key that pauses or stops at any time.
- [ ] **Done when:** 20 full games on the local board have no wrong click.

## Phase 7: Play on the screen

- [ ] Connect the vision, the brain, the timing, and the mouse.
- [ ] Let the user choose the sides and the Elo of each side.
- [ ] **Done when:** a full game runs with no help at two Elo settings.

## Phase 8: Analysis

- [ ] Read a PGN file or a live position.
- [ ] Show the human probability of each move next to the Stockfish evaluation
      and the best line.
- [ ] Mark the moves where humans at that level usually make an error.
- [ ] Write a table in the terminal and JSON.
- [ ] **Done when:** a PGN file with 40 moves takes less than 2 seconds.

## The time budget

| Stage | Target (p50) | Measured |
|---|---|---|
| Capture of the board | below 3 ms | not yet |
| Recognition of the changed squares | below 2 ms | not yet |
| Maia-3 on the GPU, with no cache | below 5 ms | no GPU here. 27.9 ms on the CPU of an Apple M5 |
| Stockfish at a high Elo | the configured nodes or time | not yet |
| All computation, without the deliberate delay | below 20 ms | not yet |

Measure with `tracing` spans first.
Do not make code faster without a benchmark that shows the gain.

## Tests

- Unit tests: the encoding, the decoding, the legal moves, the Elo policy, and
  the conversion of squares to points.
- Golden tests: fixed positions with the moves of the original Maia-3.
- Vision tests: screenshots with a known FEN in `tests/fixtures/boards/`.
- Match tests: short fastchess matches in CI on the CPU.
- Perft: the standard positions.

## Risks

| Risk | Answer |
|---|---|
| The ONNX input format is not as expected | Compare with the original model before other code uses it. |
| A sample from the model is weaker than its label | Use the calibration table, not the label. |
| A site changes its page | Use one configuration for each site, and check each move on the screen. |
| TensorRT is hard to install on Windows | Use CUDA, then the CPU. |
| Two rating scales get mixed | Use Lichess blitz inside, and convert only in the user interface. |
