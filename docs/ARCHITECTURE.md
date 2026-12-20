# The architecture of Imperator 2

This file tells how the parts connect.
[SPEC.md](SPEC.md) tells what each part does.

## The direction of the dependencies

```text
                         apps/imperator
   +--------+--------+--------+--------+--------+--------+
   |        |        |        |        |        |        |
 models  library   coach    export    link   lichess   otb
            |        |        |        |        |
            |     analysis    |        +--------+
            |        |        |             |
            |   maia, stockfish, brain      |
            +--------+--------+-------------+
                     |
               match, then core
```

- A crate uses only the crates below it.
- `library`, `coach`, `export`, `link`, `lichess`, and `models` do not use each
  other. The application connects them.
- Only `apps/imperator` has a window.

## One game

`imperator-match` has the rules of a game. It is the only code that knows the
clocks, the offers, and the reason for a result.

- A side asks with an `Action`. `Match::act` answers with a list of `Event`.
- The caller gives the time as a `Duration` from a start that it selects. The
  crate does not read a clock.
- `Match::save` gives a `Saved`. Write it after each move. `Match::open` reads
  it.
- `link` and `lichess` use the same types. Thus the window does not know who
  the opponent is.

## Threads

- The window thread never waits.
- A part that waits has its own thread, with a `crossbeam-channel` for the
  requests and one for the events. The other end of a closed channel stops the
  thread.
- Only `link` and `lichess` can use an async runtime. It stays inside the crate.
- Each long request can be cancelled.

## Data between the parts

| Data | Type | Owner |
|---|---|---|
| A game that can continue | `imperator_match::Saved` | `match` |
| A game from or for a PGN file | `imperator_core::pgn::Record` | `core` |
| The analysis of a position | `imperator_analysis::Report` | `analysis` |
| A review | `imperator_coach::Review` | `coach` |
| A training position | `imperator_coach::Puzzle` | `coach` |

`library` keeps a review, a puzzle, an opponent, and the settings as JSON text
with a kind and a version. It does not know their fields.

## Errors

- A library crate has one error type from `thiserror`. Its text is a sentence
  for a person.
- Data from a file or the network never causes a panic. The release profile
  stops the program at a panic.

## Tests

- A normal test needs no model, no network, and no window.
- A test that needs the models has `#[ignore]`, and its name tells what it
  needs.
