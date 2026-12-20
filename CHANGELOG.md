# Changelog

Each section lists the changes of one release, newest first.

## 1.0.0 - 2026-12-20

The first release. Imperator plays like a human at each Elo level from 400 to
3000. Maia-3 predicts the move of a human, and Stockfish adds the strength.

In matches against Stockfish with a limited strength, the measured strength of
each level is within 75 Elo of its number. The scale is the `UCI_Elo` of
Stockfish. Nobody measured the levels against humans.

The archives do not contain Maia-3 or Stockfish. Run
`python3 scripts/fetch_models.py` in the extracted folder to download them.

**Not tested before this release:** a full game on a real screen with the real
mouse, and the speed on an NVIDIA card. The tests play full games on the local
board in a browser without a window, on macOS. On Linux, the programs cannot
read the screen or move the mouse.

The programs do not have a signature from Apple or Microsoft, so the system
can show a warning at the first start.

### Phase 0: The repository

- A Cargo workspace with nine library crates and three programs.
- A log on the standard error. `IMPERATOR_LOG` changes its level.
- `scripts/fetch_models.py` downloads the Maia-3 models and Stockfish, and
  checks the hash of each download.
- CI on Linux, macOS, and Windows.

### Phase 1: Maia-3

- `imperator-core` has the game, the Elo rating, and the location of the
  models.
- `imperator-maia` gives a probability for each legal move, and the chances of
  a win, a draw, and a loss. It has a temperature and a cache.
- The download script also gets the 79M model that sees the last eight
  positions.
- Golden tests compare each model with the original Maia-3 on 1,000 positions.

### Phase 2: The UCI engine

- `imperator-uci` plays in a chess GUI at an Elo from 400 to 3000.
- `imperator-stockfish` keeps one Stockfish process open, and starts it again
  if it stops.
- `imperator-brain` chooses a move. A low level uses Maia-3 only. A high level
  mixes the human moves with the moves of Stockfish.

### Phase 3: Calibration

- `imperator-cli calibrate` finds the style of each level with fastchess
  matches. `--verify` measures a table and does not change it.
- The download script gets fastchess with `--fastchess`.
- The table has a measured style for each level from 400 to 3000.
- Stockfish uses one thread for a move, as in the matches.
- The weight of Stockfish starts gradually. Before, the smallest weight added
  approximately 400 Elo.

### Phase 4: Timing

- `imperator-timing` gives the think time of a human. `scripts/fit_timing.py`
  calculates its weights from human games.
- The option `HumanTiming` of the UCI engine uses these times.
- `imperator-cli timing` compares the model with the clocks of a PGN file.

### Phase 5: Vision

- `imperator-vision` takes pictures of the screen, finds the board, reads the
  pieces, and follows the moves.
- A local board and a script make the screenshots for the tests.

### Phase 6: The mouse

- `imperator-control` moves the mouse on a curved path and plays a move with a
  drag or with two clicks.
- Escape pauses the program. Shift and Escape stop it.

### Phase 7: Play on the screen

- `imperator-otb play` plays one side or two sides on a board on the screen.
- `imperator-otb calibrate` learns the pieces of a theme.
- `imperator-otb watch` writes the moves of other players.
- A test plays full games on the local board in a browser without a window.

### Phase 8: Analysis

- `imperator-cli analyse` compares each move of a game with the moves of
  humans and Stockfish. It writes a table or JSON.
- `scripts/make_fp32.py` makes a model that is two times faster on a CPU.
- CI plays a short match with the 5M model.
