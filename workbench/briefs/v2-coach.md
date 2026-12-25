# Imperator v2: coach and training logic

Imperator is a Rust chess bot (Maia-3 plus Stockfish). Version 2 turns it into a local-first desktop game with a Slint window. The user approved the full spec in `docs/SPEC.md` and asked for all of its items. A lead session owns the branch `v2`, the window (`apps/imperator`) and `crates/match`; three other sessions build `crates/library` with `crates/models`, `crates/export`, and `crates/link` with `crates/lichess` at the same time, each in its own worktree. The lead merges the branches. Constraints: the user's commit identity is already configured; follow `AGENTS.md`. The computer has 10 cores and 16 GB of memory, shared by all sessions.

Build the new library crate `crates/coach` (package `imperator-coach`) and extend `crates/analysis` for it. Read `AGENTS.md`, `docs/SPEC.md` (sections 8 and 9), and `docs/ARCHITECTURE.md` first, then `crates/analysis`, `crates/maia/src/predictor.rs`, `crates/stockfish/src/lib.rs`, and `apps/imperator-cli/src/analyse.rs`.

Build:
- C1: a review that streams. The analysis gives each position as soon as it is ready, through a callback or a channel, and it can be cancelled. Keep the function `imperator_analysis::game` and the JSON of `imperator-cli analyse` compatible.
- `Review`, `serde` in both directions, with: the evaluation graph data, the human share, best move and cost for each move (C2 to C4), the three moments that decided the game (C5), the move that players 200 Elo higher find (C6), accuracy for each side and phase (C10), and the use of time when clocks are there (C11).
- C7: explanations in words from rules only. Each rule must be certain from the position and the line, for example a piece with no defender, a fork, a pin, a missed mate, a lost exchange. Say nothing when no rule is certain. Give a key with parameters and an English text, so that the window can translate it. Test each rule with positive and negative positions.
- C9: the rating of a game. Find the level where Maia-3 gives the most probability to the moves, with a range of 80 percent. Validate it on human Lichess games that were not used for a fit in this repository: split by game, measure how often the range contains the true rating (target 75 to 85 percent), and give the result for 1 game and for 10 games. Write the numbers honestly. If one game is not useful, the interface must say "not enough games". Commit the script and the parameters, not the games. The script `scripts/fit_timing.py` shows where the public Lichess games come from.
- C12: trends over many reviews: openings, weakest phase, and usual type of error.
- C13: the text to read aloud for a review and for a move. The window does the voice.
- T1: puzzles from the errors of a review, only when one move is clearly best. T2: a reader for the Lichess puzzle database in CSV, with filters for theme and rating, that does not load the full file into memory. T3: opening practice, where the answer comes from the moves that humans at a level play, with a chosen opening. T4: a set of basic endgame positions with the goal (win or draw), each one verified with Stockfish. T5: "guess the human move" with points. T6: a daily plan of ten minutes from T1 to T4.

Budget: the review of a 40-move game takes less than 5 seconds on this Apple M5, and the first result arrives in less than 500 ms after the models are loaded. Measure it.

Rules: own only `crates/coach`, `crates/analysis`, `scripts/` files that you add, and the root `Cargo.toml`/`Cargo.lock` for dependencies. `apps/imperator-cli` only if compatibility needs it. Set `IMPERATOR_MODELS=/Users/stiven/Documents/Works/Coding/Imperator/models` for tests with models; only read that folder. Normal tests need no models; tests with models have `#[ignore]`. Build with `-j 3`, and do not run more than one heavy measurement at a time.

Done when: each item has code and a test that you saw pass, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass, and all work is in small commits on your branch (one step for each commit, code with its tests, no version numbers, no agent text, no co-author line). Do not push, do not merge, do not open a pull request. End with a short report: the public interface that the window will use, the measured numbers, what is not done or not verified, and the branch name.

## The shared folder

This replaces each sentence above about a worktree, a branch of your own, or the root `Cargo.toml`.

All sessions work in the same folder `/Users/stiven/Documents/Works/Coding/Imperator`, on the branch `v2`. So:

- Change only the files that you own. Never change, format, stage, restore or stash a file of another session.
- Never use `git switch`, `git checkout`, `git stash`, `git reset`, `git rebase`, `git commit --amend`, `git add -A`, `git add .`, or `git commit -a`. Commit with the paths: `git add <your new files>` and then `git commit -m "..." -- <your files>`. If `.git/index.lock` exists, wait and try again.
- The empty crates are in the workspace. Do not edit the root `Cargo.toml`. Write the version of a new dependency in the `Cargo.toml` of your own crate. `Cargo.lock` is shared: put it in your commit when you add a dependency.
- Use your own build folder, so that the sessions do not wait for each other: `export CARGO_TARGET_DIR=/Users/stiven/Documents/Works/Coding/Imperator/target/sessions/v2-coach`. Build with `-j 3`.
- Format only your packages: `cargo fmt -p <package>`. During the work, check and test only your packages with `-p`. Another crate can be broken for a short time. Do not repair it. At the end, try the checks of the full workspace one time, and report a failure that is not yours.
- Save your work in small commits often. Work in progress must compile before you commit it.
