# Decisions

This file records each choice for Imperator.
Add a new choice at the end.
Do not remove an old choice.
Mark it as replaced.
The plan is in [PROGRESS.md](../PROGRESS.md).

## 2026-12-19: Scope

- Imperator has three uses: analysis, matches between engines, and play on a
  local board on the screen where both sides use the same device.
- It does not play rated or online games against other people through the
  normal player page of a site.
- For online play, use the Lichess Bot API with a registered bot account.
- The first version does not train a model, does not read a physical board,
  and does not play chess variants.

## 2026-12-19: The parts

| Area | Choice | Reason |
|---|---|---|
| Language | Rust | It is fast, and the bot is one process with no Python. |
| Human model | Maia-3 as ONNX | It needs no training, and one model covers each level. |
| Inference | `ort`: TensorRT or CUDA on an RTX 5060, CoreML on a Mac, then the CPU | It answers in a few milliseconds. |
| Strong engine | Stockfish as a UCI process that stays open | It is the strongest engine. |
| Chess rules | `shakmaty` and `shakmaty-uci` | They are correct and fast. |
| Screen | `xcap` | It uses the capture API of each system. |
| Vision | Template matching with `image` and `imageproc` | It needs no training data. |
| Mouse | `enigo` | It operates on each system. |
| Threads | Standard threads and `crossbeam-channel` | They are simple and have a low cost. |
| Measurement | `tracing` and `criterion` | We measure before we make the code faster. |

## 2026-12-19: The rating scale

- Each Elo value inside Imperator is a Lichess blitz rating.
- Only the user interface converts a rating to a different scale.

## 2026-12-19: The name

- The project, the crates, and the programs use the name Imperator.
- The plan also used the name "humanfish". That name is not in use.
- The `crates/uci` package has the name `imperator-protocol`, because the
  program has the name `imperator-uci`.

## 2026-12-19: The license

- Imperator has the GPL-3.0-or-later license. The `shakmaty` crate has the
  same license.
- Maia-3 has the AGPL-3.0 license. The first plan said Apache 2.0, and that
  was not correct.
- The repository and its releases do not contain the Maia-3 files. The user
  downloads them with `scripts/fetch_models.py`.

## 2026-12-19: The source of the ONNX files

- The authors of Maia-3 publish PyTorch files only.
- The ONNX files come from
  [bqrio/maia3-onnx](https://huggingface.co/bqrio/maia3-onnx), because it has
  fp16 and fp32 files and it documents the inputs and the outputs.
- The script fixes the revision and the SHA-256 hash of each file.
- Another person made these files. Thus phase 1 must compare them with the
  original PyTorch model before other code uses them.
- The default size is 79M, the most accurate one. Phase 1 measures its time.
- These files see the current position only. A separate fp16 file accepts the
  last eight positions. Phase 1 decides if Imperator needs it.

## 2026-12-19: The build for one machine

- The release profile uses `lto = "fat"`, `codegen-units = 1`, and
  `panic = "abort"`.
- `target-cpu=native` is not in the repository, because a program from such a
  build can stop on a different processor. The README gives the command.

## 2026-12-19: The model that sees the history

- The default is the 79M fp16 model that sees the last eight positions.
- Maia-3 learned with the history. With and without it, the first move is the
  same on only 84.6 percent of 970 positions.
- The fp32 model is two times faster on a CPU, but it does not see the
  history.

## 2026-12-19: The CPU on a Mac

- This replaces the choice of CoreML on a Mac.
- CoreML needs approximately 51 ms for the 79M fp32 model on an Apple M5. The
  CPU needs 12.8 ms. CoreML does not load the fp16 models.
- `ort` adds CoreML on macOS without a request. The code sets the policy
  `PreferCPU` to prevent this.
- A build with the `coreml` feature can still ask for CoreML.

## 2026-12-19: The choice of a move

- The weight of a move is its human probability, changed by the temperature,
  multiplied by `exp(-sf_weight * loss)`. The loss is the part of a point that
  the move costs, from the evaluation of Stockfish.
- The calibration decides which levels use Stockfish. A level with the weight 0
  does not start it.
- A level from 2680 plays only moves from the five best lines of Stockfish.
- A level below 2680 that uses Stockfish can also play a different move. The
  program assumes that such a move costs 0.2 of a point more than the fifth
  line. Without these moves, the smallest weight added approximately 400 Elo,
  and no weight gave the levels from 2200 to 2500.
- The weights below 2680 and from 2680 have different meanings, so the program
  does not mix them. The table has the levels 2679 and 2680 for this reason.
- Below 600, the model plays at 600. A higher temperature and careless moves
  make it weaker.
- Stockfish uses 50,000 nodes for a move. A larger number makes the
  calibration too slow. 200,000 nodes gave 63 games in 15 minutes.
- Stockfish uses one thread for a move. With nine threads, the same 50,000
  nodes reached depth 5 or 6, and not 9 or 10. The analysis of a game still
  uses all physical cores but one.

## 2026-12-19: Matches with fastchess

- fastchess plays the matches, and not Cute Chess. It has no window, and it
  has builds for each system.
- The opponent is Stockfish with `UCI_Elo`. Its range is from 1320 to 3190.
- A level below 1100 plays against the level that is 200 above it, because
  Stockfish has no level there. The errors of these levels add up.
- Stockfish chooses its weak move at a small depth and then searches to the
  end of its time. The matches stop it at that depth. The moves are the same,
  and the match takes less time.
- The scale of `UCI_Elo` comes from games between engines. It is not the
  Lichess blitz scale. Thus the table is correct against Stockfish, and the
  difference to humans is not known.

- The calibration changes one number for each level, the power. The power gives
  the temperature, the weight of Stockfish, and the blunder rate. Three free
  numbers need too many games.

## 2026-12-19: The think time

- The logarithm of the time is a linear function of nine facts, plus a random
  part with a normal distribution.
- The weights come from the Lichess games of April 2017, which are in the
  public domain (CC0).
- The program does not read a clock on the screen. It counts the time of its
  own players.

## 2026-12-19: The board on the screen

- The program finds the board from the 49 points where four squares meet. It
  needs no image of the site.
- The templates have colors, not gray values. A dark king on a red square has
  almost the same gray value as the square.
- The templates also have a transparent part. Thus one template operates on a
  light square, on a dark square, and on a highlight.
- `imageproc` is not necessary.
- The program does not read the labels of the board. It finds the orientation
  from the position, which must be the first position or the one from `--fen`.
- The program reads a position only when two pictures are equal and the button
  of the mouse is up. A piece that a player holds is not a move.
- The program can capture the screen and move the mouse on macOS and Windows
  only. On Linux, the libraries need system packages, and Wayland does not
  permit the mouse.

## 2026-12-19: The local board

- `tests/board` is a small board for two players with no network access. The
  tests do not use a chess site.
- The repository has 24 positions and one picture for each of 15 themes.
  `scripts/make_boards.py --count 200` makes more.
- The pieces come from Colin M. L. Burnett (GPL), from the font DejaVu Sans,
  and from simple shapes in `scripts/make_pieces.py`.
- The end-to-end test uses a browser without a window. It needs no permission
  of the system, so it does not test `xcap` and `enigo`.

## 2026-12-20: An fp32 model with the history

- `scripts/make_fp32.py` converts the 79M fp16 model with the history to fp32.
  The authors of the ONNX files do not publish this one.
- It agrees with the original model on the first move of 1,000 from 1,000
  positions. The fp16 model agrees on 998.
- The analysis of a game with 40 moves needs half of the time of the fp16
  model on an Apple M5.
- A CPU uses this file first, if it is in `models/`. The script is optional,
  because it needs the `onnx` package. A graphics card uses fp16.
- The stronger optimizations of ONNX Runtime do not make it faster.

## 2026-12-20: The window toolkit and the license

- The application uses Slint. Slint has the GPL-3.0-only as one of its
  licenses, and Imperator uses that one.
- The source code of Imperator stays under the GPL-3.0-or-later. The complete
  application is under the GPL version 3, because of Slint.
- The engine programs do not use Slint. Their license does not change.

## 2026-12-20: The parts on Windows

- ONNX Runtime for Windows has the code for DirectML. Imperator does not use
  it.
- The license of `DirectML.dll` does not permit a program with the GPL to
  carry it. Thus each program loads it only on request, and the packages do
  not have it.

## 2026-12-20: The video export

- The video export uses OpenH264. Its license is for the code only.
- In some countries a company needs a separate license for the patents of
  H.264. `assets/LICENSES.md` tells this.

## 2026-12-20: The memory

- The application keeps an fp16 model as fp32 numbers in memory that is not
  part of the heap. The system then gets the memory back.
- This halves the memory of the model and makes it two times faster on the
  CPU. The 79M fp16 model now gives the move of version 1 in 1,183 of 1,200
  positions. The fp32 file gives it in 1,200.
- Stockfish in the application has a hash table of 64 MB, and not 512 MB. A
  move has 50,000 nodes, so 64 MB is sufficient. With 512 MB, a game at 2800
  needs more than 1 GB.

## 2026-12-20: A file dragged onto the window

- Wayland does not tell the window about a dragged file. On Wayland, the
  import buttons do this work.

## 2026-12-20: The backup

- A backup has the library, the settings, the friend list, the own opponents,
  the own theme, and the boards that the screen player learned.
- It does not have the key of the friend identity or the Lichess token. These
  are in the key store of the system, and a file is not a safe place for them.
- It does not have the puzzle database, because a person can download it
  again.
- A restore closes a complete game on the board. A game that runs stays on
  the board, but it gets a new number in the restored library. A review that
  runs during a restore does not write its result.

## 2026-12-20: The questions of the specification

The author did not answer the questions of section 24 of
[SPEC.md](SPEC.md). The work follows each recommendation:

- Signing: no certificate. The packages have no signature.
- The relay: the public relays of `iroh`. The address of an own relay is a
  setting.
- The second language: none yet. All texts are in a translation file, so a
  person who speaks a language can add it.
- The screen player: it is in the application, and `imperator-otb` stays. The
  test on a real screen is not done.

## 2026-12-22: The position on the screen

- With no FEN, the screen player starts from the position on the board. Two
  equal pictures must show it, because a piece can move in one of them.
- A board that is one or two moves after the start gives the exact game.
- In a different position, the pawns tell which side is at the bottom. If they
  do not tell it, the side of the program is at the bottom.
- The next move belongs to the side that the person selects, then to the side
  of the program. A side in check always moves next.
- A king and a rook on their first squares can castle. The program cannot see
  that one of them moved before. It also cannot see that a pawn can take in
  passing. A FEN gives these exactly.
- `imperator-otb` does not change. It starts from the first position or from
  `--fen`.
- The author removed the small window above all other windows, because it could
  cover the board. The page and Escape do the same work.
- The rule for the boards does not change: local boards only, where each
  player knows about the program.

## 2026-12-27: Continue live

- The author asked for a player that continues by itself after a large change
  of the board. It then plays the pieces at the bottom. The choice is off at
  the start.
- A change is large if five squares or more are different. One move changes
  four squares or fewer. A piece in the hand changes one square. The first two
  moves of a game are exact, so they need no large change.
- Two equal pictures must show the new position, as at the start.
- If the board does not tell which side moves next, the side at the bottom
  moves. If the board does not take that move, the program waits for the other
  side and corrects the turn.
- The clock of the program starts again with each new position, because the
  program cannot read the clock of the board.
- A program that plays the two sides keeps them.
- The rule for the boards does not change. A later game can have different
  players, so the text that the person confirms also names the later games. A
  change of the choice removes the confirmation.

## 2026-12-28: The human model alone from 800 to 2400

- This replaces the calibration of 2026-12-19 for the levels below 2679.
- The levels of version 2.2.0 were compared with real blitz games on Lichess
  from April 2017. From 1700 to 2400, they made fewer errors than humans and
  found more of the best moves. At 800, they made more errors.
- The human model with the temperature 1 and with no Stockfish was nearer to
  the humans. The levels from 800 to 2400 use this now.
- The cost is strength against Stockfish. The table is in the
  [README](../README.md). The level is a Lichess blitz rating, and not the
  `UCI_Elo` of Stockfish.
- The levels from 500 to 700 go in equal steps from 400 to 800, and the levels
  2500 and 2600 close the step to 2679. No games with ratings below 800 were
  there to compare, so nobody measured the levels from 400 to 700.

## 2026-12-28: The personality

- The author asked for an Imperator that has its own way to play, and not the
  usual human move, because each person is different.
- A personality changes the chance of a move by the factor `exp(lean * habit)`,
  for 16 habits. Examples are trades, moves of a pawn, and early castling. The
  habits operate from half move 16.
- 102 real players with 20 games or more gave the spread of each habit. In 15
  of 16 habits, the two halves of the games of one player agree. The habit
  "risk" does not agree, so it is equal in each person.
- The leans of a player predict other games of this player better than the
  human model alone: +7.6 +-1.4 millinats for each move. The leans of a
  different player are worse: -4.0 +-0.8.
- In the opening, real players repeat their own move in 72% to 83% of the
  positions that they saw before. The human model does it in 35% to 43%. A
  person thus has a favorite move in each position, and plays it that often.
- The pace of a player is the same in the two halves of the games (agreement
  0.93), so each person has its own pace.
- The program has less personality from 2680, because Stockfish selects the
  moves there.

### The results

- 42 new persons played the positions of 42 real players, and 37 of them had
  20 games or more. From the habits only, the correct one of two is found in
  74% +-4 of the cases for the persons, and in 76% +-4 for the real players.
  Chance is 50%.
- With 20 persons, the rate of blunders is within 1.4 points of the real
  players at 1100, 1500, 1900, and 2300, in 400 positions for each level. No
  difference is larger than 1.3 times its error.
- Six persons played 30 games each against the same level with no
  personality. They got 52.5% at 1500 and 48.9% at 2200. Three persons
  with a large difference played 200 new games each and got 50.8%, 45.8%, and 46.5%.
  The error is 3.5 points or less, so no person is clearly stronger or weaker.

## 2026-12-28: The learning, the form, and the mood

- After each game, a habit becomes a little stronger if its moves went better
  than expected. The core of the birth pulls it back. A habit cannot go
  farther from the core than one spread of the real players.
- An opening move that lost 2.5 points more than the ratings predict goes
  away. The person then has a different favorite move there.
- The form changes the level by 33 Elo (one standard deviation). A longer swing
  was not in the data. The mean of the form is zero.
- With less than 40 seconds on the clock, real players are more random, so the
  temperature goes from 1.1 to 1.4.
- After a loss of points, real players are not much more random (1.05 to
  1.10), so the temperature does not change there. They take 1.2 times as
  long, and this is different for each person. The program does this.
- The personality learns from the screen player too. The author asked for this,
  and a setting stops it.

## 2026-12-28: The rating in brackets

- The author asked for the rating against Stockfish next to the level, as
  "2000 (1757)". The level stays the Lichess blitz rating.
- The numbers are from matches. A new calibration needs new matches.
- An opponent that a person made has no brackets, because nobody measured it.
