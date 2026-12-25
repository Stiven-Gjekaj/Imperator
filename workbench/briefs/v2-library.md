# Imperator v2: models and game library

Imperator is a Rust chess bot (Maia-3 plus Stockfish). Version 2 turns it into a local-first desktop game with a Slint window. The user approved the full spec in `docs/SPEC.md` and asked for all of its items. A lead session owns the branch `v2`, the window (`apps/imperator`) and `crates/match`; three other sessions build `crates/coach`, `crates/export`, and `crates/link` with `crates/lichess` at the same time, each in its own worktree. The lead merges the branches. Constraints: the user's commit identity is already configured; follow `AGENTS.md`. The computer has 10 cores and 16 GB of memory, shared by all sessions.

Build two new library crates of Imperator 2: `crates/models` (package `imperator-models`) and `crates/library` (package `imperator-library`). Read `AGENTS.md`, `docs/SPEC.md`, and `docs/ARCHITECTURE.md` first, then `crates/match/src/saved.rs`, `crates/core/src/files.rs`, `crates/core/src/pgn.rs`, and `scripts/fetch_models.py`.

`crates/models` covers F1, F2, F4, F5 and the model half of F3 in section 4:
- Download the Maia-3 ONNX files and Stockfish with the same URLs, revisions and SHA-256 hashes as `scripts/fetch_models.py`. Do not add other sources.
- Report size, progress, speed and the license of each part; continue an interrupted download with an HTTP range; check the hash before the final rename; handle a full disk and a wrong hash; allow cancel.
- Order: Stockfish and the 5M model first, then the 79M model that sees the history. Say which files are necessary to play now.
- Extract the Stockfish archives safely (no path outside the folder). Import from a folder with no network, with the same hash check. Find an existing `models/` folder of version 1.
- A standard per-user data folder for each system. You may extend `crates/core/src/files.rs` so that the variable `IMPERATOR_MODELS` still wins and version 1 locations still work.
- No async runtime in the public interface: a worker thread and channels or a callback.

`crates/library` covers section 10 (L1 to L6), the storage of T1, the settings, and P7:
- SQLite through `rusqlite` with the bundled feature. Save the running game after each move; find it after a crash.
- Games with opponent, level, result, opening, color, date, tags, favorite, notes for a move, and a `hints used` mark. Search, filter, sort and paging. Delete with undo. Search for a position in all games (use the Zobrist key of `imperator_core::game::key`, and confirm the real position so that a key collision gives no wrong result).
- Statistics by level, opening and color.
- Names of openings from the Lichess chess-openings list (CC0), kept in the repository with its license note.
- Reviews, puzzles, opponents and settings as JSON text with a kind and a version; the crate does not know their fields.
- Training cards with a due date and the steps 1 day, 3 days, 1 week, 1 month; an error starts again.
- Import of `imperator_core::pgn::Record` in large numbers in one transaction, and reading games back as a `Record`.
- Backup to one file and restore. A schema version with migrations, a copy before each migration, and a refusal of newer data that leaves the file unchanged.
- A benchmark or an ignored test that proves a search in 10,000 games takes less than 100 ms.

Rules: own only these two crates, plus `crates/core/src/files.rs` and the root `Cargo.toml`/`Cargo.lock` for dependencies. Another session changes `crates/core/src/pgn.rs`, so do not edit it. If you need a change in `crates/match`, say it in your report. Use few dependencies. Tests build their own state, use local servers for HTTP, and need no real network. For a check with real files you may read `/Users/stiven/Documents/Works/Coding/Imperator/models`, never write to it. Build with `-j 3`.

Done when: each item above has code and a test that you saw pass, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass, and all work is in small commits on your branch (one step for each commit, code with its tests, no version numbers, no agent text, no co-author line). Do not push, do not merge, do not open a pull request. End with a short report: the public interface that the window will use, what is not done or not verified, and the branch name.

## The shared folder

This replaces each sentence above about a worktree, a branch of your own, or the root `Cargo.toml`.

All sessions work in the same folder `/Users/stiven/Documents/Works/Coding/Imperator`, on the branch `v2`. So:

- Change only the files that you own. Never change, format, stage, restore or stash a file of another session.
- Never use `git switch`, `git checkout`, `git stash`, `git reset`, `git rebase`, `git commit --amend`, `git add -A`, `git add .`, or `git commit -a`. Commit with the paths: `git add <your new files>` and then `git commit -m "..." -- <your files>`. If `.git/index.lock` exists, wait and try again.
- The empty crates are in the workspace. Do not edit the root `Cargo.toml`. Write the version of a new dependency in the `Cargo.toml` of your own crate. `Cargo.lock` is shared: put it in your commit when you add a dependency.
- Use your own build folder, so that the sessions do not wait for each other: `export CARGO_TARGET_DIR=/Users/stiven/Documents/Works/Coding/Imperator/target/sessions/v2-library`. Build with `-j 3`.
- Format only your packages: `cargo fmt -p <package>`. During the work, check and test only your packages with `-p`. Another crate can be broken for a short time. Do not repair it. At the end, try the checks of the full workspace one time, and report a failure that is not yours.
- Save your work in small commits often. Work in progress must compile before you commit it.
