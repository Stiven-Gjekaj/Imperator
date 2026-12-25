# Imperator v2: export, themes and sounds

Imperator is a Rust chess bot (Maia-3 plus Stockfish). Version 2 turns it into a local-first desktop game with a Slint window. The user approved the full spec in `docs/SPEC.md` and asked for all of its items. A lead session owns the branch `v2`, the window (`apps/imperator`) and `crates/match`; three other sessions build `crates/library` with `crates/models`, `crates/coach`, and `crates/link` with `crates/lichess` at the same time, each in its own worktree. The lead merges the branches. Constraints: the user's commit identity is already configured; follow `AGENTS.md`. The computer has 10 cores and 16 GB of memory, shared by all sessions.

Build the new library crate `crates/export` (package `imperator-export`), extend `crates/core/src/pgn.rs`, and make the visual and sound assets of Imperator 2. Read `AGENTS.md`, `docs/SPEC.md` (sections 7, 11 and 12), and `docs/ARCHITECTURE.md` first, then `crates/core/src/pgn.rs`, `crates/match/src/lib.rs`, `assets/`, and `scripts/make_pieces.py`.

PGN in `crates/core` (E1, E2, E3): read and write tags, start position, clocks (`%clk`), comments, evaluation (`%eval`), arrows and circles (`%cal`, `%csl`), NAGs, and variations. Keep the present fields of `Record` and its readers working. Round trips must be exact. A damaged game gives an error and not a panic, and the next game is still read.

`crates/export`:
- A theme type: board colors, highlight colors, piece set, and sound set, stored as one shareable file (U7). Data from a file never selects a path outside its own content and has size limits. Support own colors, own SVG pieces and own sounds (U4).
- A position as SVG and PNG with theme, coordinates, last move, arrows and circles, in any size and orientation (E4).
- A game or a part of it as GIF, with speed, names and clocks (E5).
- A game as a video file (E8). Prefer a solution with no external program; a license that does not agree with GPL-3.0 is not acceptable. If only an external `ffmpeg` is practical, detect it and give a clear message.
- A review as one HTML file that works with no network, with a board, the moves, the graph, and comments (E6). Take a small input type of your own, because `crates/coach` is made at the same time. Escape all text.
- A shareable opponent file (O4): name, text, picture, level and style values, with validation.

Assets, with the source and license of each one in `assets/LICENSES.md`:
- Six board themes and four piece sets as SVG (U2). Use what the repository has, pieces that you draw yourself in code, or sets whose license is compatible with GPL-3.0 and that you verify at the source.
- Sounds for move, capture, check, end and low time (U3). Make them with a script in `scripts/`, so that they have no foreign license. Keep them short and quiet.
- Eight opponent portraits (O1), as original SVG drawings in one style, for invented characters from 500 to 2800 Elo, with a name and a short text in a data file. No real person.
- An application icon in the style of `assets/logo.svg`, with the formats that macOS, Windows and Linux need.
Look at each rendered picture yourself before you call it done, and save one overview picture outside the repository for your report.

Rules: own only `crates/export`, `crates/core/src/pgn.rs`, `assets/`, the scripts that you add, and the root `Cargo.toml`/`Cargo.lock` for dependencies. Do not change `assets/templates`, the banner or the logo. Build with `-j 3`.

Done when: each item has code and a test that you saw pass, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass, and all work is in small commits on your branch (one step for each commit, code with its tests, no version numbers, no agent text, no co-author line). Do not push, do not merge, do not open a pull request. End with a short report: the public interface that the window will use, the asset list, what is not done or not verified, and the branch name.

## The shared folder

This replaces each sentence above about a worktree, a branch of your own, or the root `Cargo.toml`.

All sessions work in the same folder `/Users/stiven/Documents/Works/Coding/Imperator`, on the branch `v2`. So:

- Change only the files that you own. Never change, format, stage, restore or stash a file of another session.
- Never use `git switch`, `git checkout`, `git stash`, `git reset`, `git rebase`, `git commit --amend`, `git add -A`, `git add .`, or `git commit -a`. Commit with the paths: `git add <your new files>` and then `git commit -m "..." -- <your files>`. If `.git/index.lock` exists, wait and try again.
- The empty crates are in the workspace. Do not edit the root `Cargo.toml`. Write the version of a new dependency in the `Cargo.toml` of your own crate. `Cargo.lock` is shared: put it in your commit when you add a dependency.
- Use your own build folder, so that the sessions do not wait for each other: `export CARGO_TARGET_DIR=/Users/stiven/Documents/Works/Coding/Imperator/target/sessions/v2-export`. Build with `-j 3`.
- Format only your packages: `cargo fmt -p <package>`. During the work, check and test only your packages with `-p`. Another crate can be broken for a short time. Do not repair it. At the end, try the checks of the full workspace one time, and report a failure that is not yours.
- Save your work in small commits often. Work in progress must compile before you commit it.
