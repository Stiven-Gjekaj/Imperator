# Changelog

Each section lists the changes of one release, newest first.

## 2.3.0 - 2026-12-28

Each Imperator is now one person, with its own way to play.

**Not tested before this release:** a personality after 50 or more real games,
the levels from 400 to 700 against real players, and the screen player on a
real screen with the real mouse. The packages do not have a signature from
Apple or Microsoft, so the system can show a warning at the first start.

### The personality

- The Imperator on a computer is born one time. It gets its own habits, its own
  openings, and its own pace, from the spread of 102 real players. It keeps
  them in each game and at each level. The level tells how well it plays, and
  the personality tells how.
- It learns. Each game changes its habits a little, and it leaves an opening
  that loses many games. It stays near the person that it was at its birth.
- It learns from the games at the table and from the games of the screen
  player. A game that starts in the middle teaches only the moves that the
  program saw. If the program plays the two sides, it learns nothing.
- It has good days and bad days. The mean stays at the level.
- It plays with less care when its clock is short. It can take more time after
  a loss of points.
- The settings have a new page, "Imperator". The page shows the person, and it
  can stop each part. "Forget its games" and "Make a new person" have an undo.
- The personality is in the library and in each backup.
- The eight built-in opponents keep their own fixed styles.
- The UCI engine has the option `Personality`. A number gives a person, and 0
  gives none. The engine does not learn.

### The levels

- The levels from 800 to 2400 now play only from the human model. Before,
  Stockfish removed too many of their errors. Their moves and their errors are
  now nearer to those of humans with the same rating.
- **These levels are weaker against Stockfish than before.** For example, the
  level 2000 now has 1757 on the scale of Stockfish. The level is a Lichess
  blitz rating, and the two scales are different. The [README](README.md) has
  the table.
- The application shows the rating against Stockfish in brackets next to the
  level, for example "2000 (1757)".
- At the levels from 500 to 2600, the same seed does not give the same moves
  as before.

## 2.2.0 - 2026-12-27

The screen player can continue by itself when the board shows a different game.

**Not tested before this release:** the screen player on a real screen with the
real mouse. The tests use a board in the memory. The packages do not have a
signature from Apple or Microsoft, so the system can show a warning at the
first start.

### The screen player

- The page has the choice "Continue live". It is off at the start. When the
  board shows a different game or position, the program continues from it and
  plays the pieces at the bottom. If the program plays the two sides, it keeps
  the two sides.
- With this choice, the person confirms that each player at the board, also in
  each later game, knows that a program plays.
- The program does not move a piece while the board shows a different position.
  Before, it could try a move two times on that board and then make a pause.

## 2.1.0 - 2026-12-22

The screen player continues a game from the position on the board.

**Not tested before this release:** the screen player on a real screen with the
real mouse. The tests use a board in the memory. The packages do not have a
signature from Apple or Microsoft, so the system can show a warning at the
first start.

### The screen player

- The player starts from the position on the board. A person makes the first
  moves, and the program continues for Black or for White. It finds the
  position, the side at the bottom, and the side that moves next. The page has
  a choice for the next move, because a board does not always show it.
- The small window with Pause and Stop is not there now, because it could cover
  the board. The page has the two buttons. Escape makes a pause in each
  window, and Shift and Escape stop the player.

## 2.0.0 - 2026-12-20

Imperator is now a chess game with a window. It has its own opponents and its
own coach. A person downloads one file, opens it, and plays. All play, the
reviews, the training, and the library operate with no network after the
models are on the computer.

The engine archives of version 1 stay. The same seed gives the same moves as
in version 1.

**Not tested before this release:** a game in two homes over the internet, a
bot account on Lichess, the screen player on a real screen with the real
mouse, the Windows installer, and the AppImage. [PROGRESS.md](PROGRESS.md)
has the evidence for each item.

The packages do not have a signature from Apple or Microsoft, so the system
can show a warning at the first start. The application has the GPL-3.0 license
only, because Slint permits no other GPL version.

### The application

- A disk image for macOS, an installer for Windows, and an AppImage for Linux.
- The first start downloads Maia-3 and Stockfish. A download continues after
  an interruption, and each file has a fixed hash. The small model comes
  first. The application uses the `models/` folder of version 1 if it is
  there.
- Three questions find the first level.

### The board and the game

- Move with a drag, with two clicks, or with the keyboard. Premoves, arrows,
  circles, animation, and each window size from 480 pixels.
- A level from 400 to 3000, a clock with presets, and a bot that thinks as
  long as a human.
- Resign, draw offers, takebacks, and "play again". Each move goes to the disk,
  so a game continues after a crash.
- Hints in three steps, an adaptive level, two people at one computer, two
  bots against each other, odds, a ladder, Chess960, and blindfold.
- A position editor, and a start from an opening or a saved game.

### The opponents

- Eight characters from 500 to 2800. Each one is within 75 Elo of its label in
  200 games.
- An opening taste and style controls. A person can make an opponent, also
  from own PGN games, and share it as a file.

### The coach and the training

- A review with one click. The results arrive move by move.
- A graph of the evaluation, the marks of each move, and the three moments that
  decided the game.
- The move that players 200 Elo higher find, an explanation in words from
  rules, the rating of a game with its range, the accuracy, the use of time,
  and trends over many games. The system voice can read the explanations.
- Own errors return as puzzles. Puzzles from Lichess, opening practice,
  endgame practice, "guess the human move", and a daily plan.

### The library

- Each game is in the library. Search, filters, tags, favorites, notes,
  statistics, and a search for a position.
- A backup of all data as one file, and a restore.
- Import PGN from a file, the clipboard, a drag, or the public games of a
  Lichess user.
- Export PGN, FEN, PNG, SVG, GIF, a video, and a review as one HTML file.

### Customization and access

- Light and dark themes, the board themes and the pieces of Lichess, sounds,
  own colors, own pieces, own sounds, and a theme as one file.
- Each key can change. A command list, a focus view, panels that move, and
  undo for each delete.
- A screen reader reads the moves and the clocks. The text gets larger with
  the system setting, and "reduce motion" stops the animations.
- All texts are in a translation file.
- A report of a problem, with the log. The person reads it first.

### Play a friend

- An invite as text. The two programs connect directly or through a relay.
- They check each move and the clocks. After a lost connection, the game
  continues.
- A friend list, chat, people who watch with a delay, and matches of several
  games.
- No hints and no evaluation during the game.

### Lichess

- Connect a bot account with a token that can only play as a bot.
- Accept challenges with filters, play as one of the opponents, and challenge
  other bots. Each game goes to the library.

### The screen player

- Start, pause, and stop it in the window. A sign shows when it controls the
  mouse.
- Learn a new piece theme in four steps, and check the permissions of macOS.

### Updates

- The application tells when a new version is there. The person downloads it.
- Files for Homebrew, winget, and Flathub.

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
