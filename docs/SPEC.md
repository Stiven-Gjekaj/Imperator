# Imperator 2: Specification

Status: built. [PROGRESS.md](../PROGRESS.md) tells which items are tested.

Imperator 1 is an engine for people who have a chess GUI and a terminal.
Imperator 2 is a chess game with its own opponent and its own coach.
A person downloads one file, opens it, and plays.

The promise is in one sentence: **play somebody at your level, then learn what
players at your level do wrong.**

This file tells what to build, in which order, and how we know that a part is
complete. [PROGRESS.md](../PROGRESS.md) keeps the evidence.
[decisions.md](decisions.md) keeps the choices.

## Contents

1. [Why this is version 2](#1-why-this-is-version-2)
2. [Rules that do not change](#2-rules-that-do-not-change)
3. [Structure](#3-structure)
4. [First start](#4-first-start)
5. [The board](#5-the-board)
6. [Play against Imperator](#6-play-against-imperator)
7. [Opponents](#7-opponents)
8. [The coach](#8-the-coach)
9. [Training](#9-training)
10. [The library](#10-the-library)
11. [Import and export](#11-import-and-export)
12. [Customization](#12-customization)
13. [Play a friend](#13-play-a-friend)
14. [Lichess](#14-lichess)
15. [The screen player](#15-the-screen-player)
16. [Comfort, access, and language](#16-comfort-access-and-language)
17. [Privacy and security](#17-privacy-and-security)
18. [Budgets](#18-budgets)
19. [Tests](#19-tests)
20. [Packages and updates](#20-packages-and-updates)
21. [Milestones](#21-milestones)
22. [What we do not build](#22-what-we-do-not-build)
23. [Risks](#23-risks)
24. [Questions for the author](#24-questions-for-the-author)

Each item has a number and a priority:

- **M**: version 2.0.0 does not ship without it.
- **S**: version 2.0.0 should have it. If it is late, it moves to 2.1.
- **C**: a good idea for later. Nobody starts it before each M is complete.

## 1. Why this is version 2

The product changes from an engine to an application, so the number changes.
Nothing that works in version 1 breaks:

- `imperator-uci` keeps its options and their names.
- `imperator-cli` keeps its commands and its JSON fields.
- `imperator-otb` keeps its commands.
- The format of `calibration.json` can get new fields. An old file still loads.

We publish alpha and beta versions before 2.0.0. Thus people use the board
long before the network play is complete.

## 2. Rules that do not change

1. **Local first.** Play, review, training, and the library operate with no
   network after the models are present.
2. **Fair play.** Imperator never plays for a person against another person
   who does not know. It never helps during a game against a person.
3. **The level must be true.** A feature that changes the strength needs a new
   measurement before we show an Elo for it.
4. **No account.** Imperator has no server with users and no telemetry.
5. **Honest numbers.** Each estimate shows its uncertainty. The application
   says that its levels come from matches against Stockfish.
6. **The scale.** Each Elo inside the program is a Lichess blitz rating. Only
   the user interface converts it.

## 3. Structure

| Part | Role |
|---|---|
| `crates/core`, `maia`, `stockfish`, `brain`, `timing`, `analysis` | They stay. They get new functions, not a new design. |
| `crates/match` (new) | One game: the rules, the clocks, the players, and the result. It has no window and no network. |
| `crates/library` (new) | The saved games, the reviews, the puzzles, and the settings. |
| `crates/models` (new) | Downloads the models and Stockfish, and checks the hashes. It replaces the Python script for users. |
| `crates/coach` (new) | Turns the analysis into lessons, statistics, and training positions. |
| `crates/export` (new) | Writes PGN, FEN, PNG, SVG, and GIF. |
| `crates/link` (new) | Play between two computers. |
| `crates/lichess` (new) | The Lichess Bot API. |
| `apps/imperator` (new) | The desktop application. |

The choices:

| Area | Choice | Reason |
|---|---|---|
| Window | Slint | The other desktop applications of the author use it. It is Rust only, with no browser and no JavaScript, and its GPL option agrees with our license. |
| Storage | SQLite with `rusqlite` | One file, safe after a crash, and fast to search. |
| Network between friends | `iroh` | It connects two computers directly, and uses a relay if it cannot. Its protocol is stable since 1.0. |
| Secrets | The key store of the system | A token is never in a file. |

Rules for the code:

- The window thread never waits for a model, a file, or the network.
- Maia-3 and Stockfish each have one owner thread. Work goes there through a
  bounded channel, and each request can be cancelled.
- A move of the bot has priority over a review in the background.
- `crates/match` does not know who a player is. A human, Imperator, a friend,
  and Lichess use the same interface.
- Each crate except the application operates and has tests without a window.

## 4. First start

| ID | P | What |
|---|---|---|
| F1 | M | The application downloads Maia-3 and Stockfish. It shows the size, the speed, and the license of each one before it starts. |
| F2 | M | A download continues after an interruption. Each file has a fixed SHA-256 hash. |
| F3 | M | The small 5M model arrives first, so a person plays quickly. The 79M model continues in the background. The application says that the levels are measured for the 79M model only. |
| F4 | M | If `models/` from version 1 is present, the application uses it. |
| F5 | S | A person can select a folder with the files, for a computer with no network. |
| F6 | S | Three questions find the first level: "I know my rating", "I play sometimes", or "I am new". The application then changes it with the results. |

**Done when:** a person on a clean computer goes from the download to the
first move with no terminal and no Python.

## 5. The board

| ID | P | What |
|---|---|---|
| B1 | M | Move with a drag, with two clicks, or with the keyboard. |
| B2 | M | Show the legal moves, the last move, a check, and the coordinates. Each one has a switch. |
| B3 | M | Select the piece of a promotion on the board. A setting always takes a queen. |
| B4 | M | Make a move before the opponent answers (premove), and cancel it. |
| B5 | M | Turn the board, and use each window size from 480 pixels. |
| B6 | M | Smooth animation, with a speed and an "off" setting. |
| B7 | M | Draw arrows and circles with the right button. |
| B8 | M | The list of moves, the captured pieces, and the difference of material. |
| B9 | S | Go through a game with the arrow keys, and try other moves as a variation. |
| B10 | S | Set up a position with an editor, or paste a FEN. |
| B11 | C | Play with no visible pieces (blindfold). |

## 6. Play against Imperator

| ID | P | What |
|---|---|---|
| P1 | M | A level from 400 to 3000 with a slider. |
| P2 | M | White, Black, or random. |
| P3 | M | No clock, or a clock with increment. Presets for bullet, blitz, rapid, and classical. |
| P4 | M | The bot thinks as long as a human, or answers immediately. |
| P5 | M | Resign, offer a draw, take back a move, and play again. |
| P6 | M | All results: checkmate, stalemate, time, repetition, fifty moves, and not sufficient material. |
| P7 | M | Each move goes to the disk immediately. After a crash, the game continues. |
| P8 | M | Start from a position, from an opening, or from a position of a saved game. |
| P9 | S | The bot resigns and accepts a draw as a human at its level does, not at a fixed evaluation. |
| P10 | S | Hints in three steps: the piece, the square, the move. The library marks a game with hints. |
| P11 | S | Adaptive level: after each game, the level moves toward an even result. |
| P12 | S | Two people at one computer. |
| P13 | S | Watch two levels play each other. |
| P14 | C | Odds: the bot starts with fewer pieces or less time. |
| P15 | C | A ladder: beat each level to open the next one. |
| P16 | C | Chess960. Maia-3 learned from standard chess, so its levels are not true there. |

## 7. Opponents

An opponent is a name, a picture, a level, and a style. A style changes which
human moves the bot prefers. It does not add a new engine.

| ID | P | What |
|---|---|---|
| O1 | M | Eight opponents from 500 to 2800, each with a name, a picture, and a short text. |
| O2 | S | An opening taste: the bot prefers selected openings for the first moves. The names come from the Lichess opening list (CC0). |
| O3 | S | Style controls: attack or defend, exchange or keep pieces, fast or slow. |
| O4 | S | A person makes an opponent and shares it as a small file. |
| O5 | C | An opponent from your own PGN file: it prefers the openings that you play. |

**The level rule:** we measure each built-in opponent as we measured the
levels, with 200 games. Its Elo must be within 75 of its label. For an
opponent that a person makes, the application shows "approximately", because
nobody measured it.

Do not use the name or the picture of a real person.

## 8. The coach

This is the part that other programs do not have. A usual review compares a
person with an engine. This review compares a person with other people at the
same level and at a higher level.

| ID | P | What |
|---|---|---|
| C1 | M | Review a game with one click. The result arrives move by move, and the person does not wait for the end. |
| C2 | M | A graph of the evaluation. A click on it opens the position. |
| C3 | M | For each move: the part of the players at your level who play it, the best move, and the cost. |
| C4 | M | The marks: good, inaccuracy, mistake, blunder, and the usual trap of a level. |
| C5 | M | The three moments that decided the game. The person sees these first, not a list of forty moves. |
| C6 | S | "The next level": which move do players 200 Elo above you find here, and you did not? |
| C7 | S | An explanation in words, from rules and not from a language model. Examples: "This leaves the knight on c6 with no defender", "This permits mate in two". It says nothing when no rule is certain. |
| C8 | S | Try it again: play a critical position again against the same level. |
| C9 | S | The rating of a game: "you played like 1450, between 1250 and 1650". It finds the level where Maia-3 gives the most probability to the moves. |
| C10 | S | Accuracy for each side and for the opening, the middle, and the end. |
| C11 | S | A review of the use of time: fast moves in difficult positions, and slow moves in easy ones. |
| C12 | S | Trends over many games: the openings, the phase with the most errors, and the usual type of error. |
| C13 | C | Voice output of the explanations. |

**Done when:** a review of a 40-move game needs less than 5 seconds on an
Apple M5, and the first result is there in less than 500 milliseconds.

**Done when, for C9:** we test it on Lichess games that nobody used for
Maia-3 or for our code. The range of 80 percent must contain the true rating
in 75 to 85 percent of the games. If one game does not give a useful range,
the application shows the number only for ten games or more.

## 9. Training

| ID | P | What |
|---|---|---|
| T1 | S | Your errors become puzzles. They return after one day, three days, one week, and one month. |
| T2 | S | Puzzles from the Lichess puzzle database (CC0). The download is optional and has filters for the theme and the rating. |
| T3 | S | Opening practice: the bot answers with the moves that players at your level really play, and not only with the best moves. |
| T4 | S | Endgame practice against the bot, from a set of basic positions. |
| T5 | C | "Guess the human move": find the move that most players at a level play. |
| T6 | C | A daily plan of ten minutes from T1 to T4. |

## 10. The library

| ID | P | What |
|---|---|---|
| L1 | M | Each game is in the library, with the opponent, the level, the result, the opening, and the date. |
| L2 | M | Search and filter. Delete with undo. |
| L3 | M | A backup of all data as one file, and a restore from it. |
| L4 | S | Tags, favorites, and notes for a move. |
| L5 | S | Statistics: the results for each level, the opening, and the color. |
| L6 | S | Search for a position in all games. |

The data has a version number. A new application converts old data and first
makes a copy of it. An old application refuses newer data and does not change
it.

## 11. Import and export

| ID | P | What |
|---|---|---|
| E1 | M | Import PGN from a file, from the clipboard, or with a drag onto the window. |
| E2 | M | Export one game or many games as PGN, with the clocks and the comments of the review. |
| E3 | M | Copy a FEN or a PGN with one key. |
| E4 | S | Export a position as PNG or SVG, with the theme and the arrows. |
| E5 | S | Export a game, or a part of it, as GIF. |
| E6 | S | Export a review as one HTML file that operates with no network. |
| E7 | S | Import the public games of a Lichess user name. |
| E8 | C | Export a video. |

## 12. Customization

| ID | P | What |
|---|---|---|
| U1 | M | A light and a dark theme, or the theme of the system. |
| U2 | M | Six board themes and four sets of pieces, each with a license that permits it. |
| U3 | M | Sounds for a move, a capture, a check, and low time, with a volume control. |
| U4 | S | Your own board colors, your own pieces as SVG files, and your own sounds. |
| U5 | S | Change each keyboard shortcut. |
| U6 | S | Move and hide the panels. A "focus" view shows only the board and the clocks. |
| U7 | S | Share a theme as one file. |

## 13. Play a friend

Two people connect with an invite. There is no account, no lobby, and no
search for strangers.

| ID | P | What |
|---|---|---|
| N1 | M | One person makes an invite and sends it as text. The other person pastes it. |
| N2 | M | The two programs check each move and the clocks. An illegal move stops the game with a clear message. |
| N3 | M | After a lost connection, the game continues. The clock of the missing person stops for 60 seconds, two times in one game. |
| N4 | M | Draw offer, resign, take back with permission, and a new game with the other color. |
| N5 | M | Hints, the evaluation, and the review are not available during the game. After it, each person can review it. |
| N6 | S | A friend list on this computer, with a name for each key. |
| N7 | S | Chat with short texts, with a switch that turns it off. |
| N8 | S | A friend watches the game, with a delay. |
| N9 | C | A match of several games with a score. |

How it operates:

- The two programs connect directly. If a network does not permit this, an
  encrypted relay sends the data. A relay cannot read it.
- A random choice of the color needs a secret from each person, so that one
  person cannot select it.
- Each message has a number and a version. Two programs with different versions
  say this, and do not guess.
- Each side measures its own time to think, and the other side permits a small
  difference for the network.
- Data from a friend is not trusted. Each message has a size limit, and the
  parser has a fuzz test.

The application tells two facts before the first game:

- With a direct connection, the friend can see your IP address. A setting
  uses the relay only.
- Nobody can prove that a friend does not use an engine. Thus there is no
  rating for these games.

## 14. Lichess

Imperator plays on Lichess only as a bot account that everybody can see.

| ID | P | What |
|---|---|---|
| I1 | S | Connect a bot account with a token. The token needs the permission to play as a bot only. |
| I2 | S | Accept challenges with filters: the level, the time control, casual or rated, and people or bots. The default is casual. |
| I3 | S | Select an opponent from [section 7](#7-opponents) for the account. |
| I4 | S | Watch the game in the application, and stop after this game. |
| I5 | S | Each game goes to the library, and the coach can review it. |
| I6 | C | Challenge other bots. |

Rules:

- The person makes the account. An account that played a game cannot become a
  bot, and a bot account cannot become a usual account again. The application
  tells this, and the person starts the change.
- The profile says that the account is Imperator, and which engines it uses.
- One game at a time. When Lichess says that there are too many requests, the
  application waits for one minute or more.
- Before we write code, we compare these rules with the
  [Lichess API documentation](https://lichess.org/api#tag/Bot).

This part has one more use. Many casual games against people tell us, for the
first time, how strong the levels are against humans.

## 15. The screen player

`imperator-otb` becomes a page of the application.

| ID | P | What |
|---|---|---|
| S1 | S | Start, pause, and stop it in the window. A clear sign shows when it controls the mouse. |
| S2 | S | Learn a new piece theme in four steps, with a picture of what the program sees. |
| S3 | S | A check of the macOS permissions, with a button that opens the correct page of the settings. |
| S4 | S | One full game on the real screen with the real mouse, on macOS and on Windows. Version 1 did not test this. |

**Which boards:** local boards where everybody at the board knows about the
bot. Imperator has no support for the live games of a chess site, gives no
theme for one, and does not hide from the detection of a site. Such use is
cheating, and it closes accounts. For a site, use [section 14](#14-lichess).

## 16. Comfort, access, and language

| ID | P | What |
|---|---|---|
| A1 | M | Each function operates with the keyboard. |
| A2 | M | Color is never the only sign. The marks of the review also have a symbol. |
| A3 | M | The text and the board get larger with the system setting. |
| A4 | M | "Reduce motion" stops the animations. |
| A5 | M | Undo for each action that deletes something. |
| A6 | S | A screen reader reads the moves, the position, and the clocks. |
| A7 | S | All texts are in translation files. English comes first. |
| A8 | S | A command list with a search, on one key. |
| A9 | S | A button that makes a report for a bug, with the log. The person reads it before it goes anywhere. |

## 17. Privacy and security

- No telemetry and no crash report without a click.
- The application uses the network only for: the models, a friend game,
  Lichess, an import, the puzzles, and the search for an update. A page lists
  these, and each one has a switch.
- The search for an update is off until the person says yes.
- Each downloaded file has a fixed hash or a signature.
- PGN files, themes, opponents, and messages of a friend are data. They never
  start a program, and they never select a file path.
- The Lichess token is in the key store of the system. The log never has it.

## 18. Budgets

Each number is a target. [PROGRESS.md](../PROGRESS.md) gets the measured one.

| What | Target |
|---|---|
| Start of the application until the board is there | below 1 second |
| A click until the piece moves | below 16 ms |
| Computation of a bot move, without the human delay | below 50 ms (37 ms in version 1) |
| Memory during a game with the 79M model | below 1 GB |
| Processor use when nobody plays | below 1 percent |
| The download of the application, without models | below 60 MB |
| A library with 10,000 games: search | below 100 ms |

## 19. Tests

- `crates/match`: each result, each clock rule, and a crash after each move.
- The same game through a human, the bot, a friend, and Lichess gives the same
  record.
- The models: an interrupted download, a wrong hash, and a full disk.
- The network: two programs on one computer with delay, loss, a wrong order,
  and an interruption. A fuzz test sends random data.
- Lichess: a local server that repeats recorded answers. CI never plays on
  Lichess.
- The library: a conversion from each earlier version.
- The window: pictures of the main pages in both themes, and a full game by
  keyboard.
- The levels: the matches of version 1 must give the same result. The
  application and `imperator-uci` must select the same move for one seed.
- Before a beta: five people who do not know the project play one game each
  and open one review with no help.

## 20. Packages and updates

| ID | P | What |
|---|---|---|
| K1 | M | A disk image for macOS, an installer for Windows, and an AppImage for Linux. |
| K2 | M | The archives of version 1 stay for people who only want the engine. |
| K3 | S | Signed packages for macOS and Windows. This costs money each year, see [section 24](#24-questions-for-the-author). |
| K4 | S | The application tells about a new version. The person downloads it. |
| K5 | C | Homebrew, winget, and Flathub. |

A list of all licenses is in the application: Maia-3 (AGPL-3.0), Stockfish
(GPL-3.0), ONNX Runtime, the pieces, the sounds, and each crate. Before the
first alpha, we check that the license of `DirectML.dll` permits the Windows
package with our GPL code. If it does not, the Windows build does not use it.

## 21. Milestones

One milestone at a time. Each one is a release that a person can use. The
author reviews it before the next one starts.

| Release | Name | Contents | Complete when |
|---|---|---|---|
| 2.0.0-alpha.1 | The game | Sections 4, 5, 6, and 16 (M), L1, K1, K2 | A person installs it and completes a game with no terminal. |
| 2.0.0-alpha.2 | The coach | Section 8 (M), C6, C8, sections 10 and 11 (M) | A person finishes a game, sees three moments, and plays one again. |
| 2.0.0-alpha.3 | The character | Sections 7 and 12 (M), O2, O3, E4, E5 | Each opponent is within 75 Elo of its label. |
| 2.0.0-alpha.4 | The friend | Section 13 (M) | Two people in two homes complete ten games, and one game survives a lost connection. |
| 2.0.0-beta.1 | The student | Section 9 (T1 to T4), C7, C9 to C12 | The rating of a game passes its test, or it is not there. |
| 2.0.0-beta.2 | The world | Sections 14, 15, and 16 (S) | The bot completes 50 casual games on Lichess with no error. |
| 2.0.0 | Imperator 2 | Only corrections | Each M is complete, and nobody knows a bug that loses a game or data. |

An item with the priority S that is not in the table belongs to the milestone
of its section. It can move to a later one, and it does not delay a release.

**If time is short,** 2.0.0 ships with each M, and the beta milestones become
2.1 and 2.2. The coach and the friend game do not move.

## 22. What we do not build

- Help or automatic play against people on chess sites.
- A public server with accounts, ratings, or a search for strangers.
- Training of a new model.
- A review from a language model. It can invent chess facts.
- An opening database with millions of games, and tournaments between engines.
  Other programs do this well.
- Versions for phones or for the browser. The structure permits them later.
- Payments and advertisements.

## 23. Risks

| Risk | Answer |
|---|---|
| The plan is too large | The priorities and the milestones. Each alpha is useful alone. |
| Slint has no chess board | We write one. This is the first work of alpha 1, with a test of B1, B4, and B7 before the rest. If it fails, we examine Tauri. |
| A style changes the strength | Measure each built-in opponent. |
| The levels are wrong against humans | Say so, then use the Lichess games to measure it. |
| The rating of one game is not exact | Show a range, or do not show it. |
| A network permits no direct connection | The relay. We can also operate our own relay. |
| The public relays of `iroh` change or stop | The address of the relay is a setting. |
| The download of the models is large | The 5M model first, then the 79M model. |
| Stockfish or a model stops | Start it again. The game is on the disk. |

## 24. Questions for the author

Each question has a recommendation. Work can start with it.

1. **Signing.** Does the project pay for an Apple developer account and a
   Windows certificate? Recommendation: not for the alphas. Decide before
   beta 1.
2. **The relay.** The public relays, or our own? Recommendation: the public
   ones for the alphas. Our own costs money and needs a person who looks after
   it.
3. **The second language.** Which one? Recommendation: a language that the
   author speaks, so that the author can examine the text.
4. **The screen player.** Does it stay a separate program? Recommendation: put
   it into the application only in beta 2, after the test on a real screen.
