# Imperator v2: friend play and Lichess bot

Imperator is a Rust chess bot (Maia-3 plus Stockfish). Version 2 turns it into a local-first desktop game with a Slint window. The user approved the full spec in `docs/SPEC.md` and asked for all of its items. A lead session owns the branch `v2`, the window (`apps/imperator`) and `crates/match`; three other sessions build `crates/library` with `crates/models`, `crates/coach`, and `crates/export` at the same time, each in its own worktree. The lead merges the branches. Constraints: the user's commit identity is already configured; follow `AGENTS.md`. Fair play is a fixed rule: on Lichess, Imperator plays only as a registered bot account through the Bot API, never through a normal player account. The computer has 10 cores and 16 GB of memory, shared by all sessions.

Build two new library crates of Imperator 2: `crates/link` (package `imperator-link`, play between two computers) and `crates/lichess` (package `imperator-lichess`, the Lichess Bot API). Read `AGENTS.md`, `docs/SPEC.md` (sections 13, 14, 17 and 19), and `docs/ARCHITECTURE.md` first, then `crates/match/src`.

`crates/link` covers N1 to N9 with `iroh` 1.x (read its current documentation):
- An invite as short text to copy; hello with a protocol version; the settings of the game; a color from commit and reveal, so that nobody selects it.
- Both programs keep a `Match` and check each move, offer and clock. Messages have a number, a size limit and a strict parser. An illegal message ends the link with a clear reason.
- Each side measures its own thinking time; the other side permits a small limited difference.
- A lost connection: the clocks stop for 60 seconds, two times in one game for each person; connect again and continue from the same record; then the game ends as abandoned. A restart of a program can also continue the game.
- Draw, resign, takeback with permission, new game with the other color, a match of several games with a score, short chat with a switch, friends by key with a local name, and a viewer with a delay.
- A setting for relay only (hides the IP address), and an own relay address.
- A synchronous interface with `crossbeam-channel`: commands in, events out, closed channel stops the thread. The async runtime stays inside.
- Tests: two endpoints on one computer with no public relay; delay, loss, wrong order, duplicates, interruption; `proptest` or a fuzz target with random bytes for the parser.

`crates/lichess` covers I1 to I6:
- First read the official documentation at `https://lichess.org/api` (Bot, Challenges, Account) and the bot rules, and write the facts with the source in `docs/lichess.md`. If the spec is wrong, say it in your report.
- Check a token and its scope, read the account, upgrade to a bot only after an explicit confirmation value from the caller, accept challenges with filters (casual by default), one game at a time, stream a game into `Action`/`Event`, send moves, abort, resign, draw, claim, stop after this game, challenge other bots, and write that the account uses Imperator with Maia-3 and Stockfish. Wait for a minute or more after HTTP 429, and connect streams again with a growing delay.
- The public games of a user name as PGN text (E7), as a stream with a limit.
- Keep the token in the key store of the system through one small trait, with a memory version for tests. The token never goes to a log, an error text or `Debug`.
- Tests use a local server with recorded or hand-written answers. NEVER contact a real game or account on Lichess, never create an account, never ask for a token. Reading the public documentation is fine.

Rules: own only these two crates, `docs/lichess.md`, and the root `Cargo.toml`/`Cargo.lock` for dependencies. If you need a change in `crates/match`, make it small, in its own commit with a test, and name it in your report. Build with `-j 3`.

Done when: each item has code and a test that you saw pass, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass, and all work is in small commits on your branch (one step for each commit, code with its tests, no version numbers, no agent text, no co-author line). Do not push, do not merge, do not open a pull request. End with a short report: the public interface that the window will use, what is not done or not verified (for example a game through a real relay between two networks), and the branch name.

## The shared folder

This replaces each sentence above about a worktree, a branch of your own, or the root `Cargo.toml`.

All sessions work in the same folder `/Users/stiven/Documents/Works/Coding/Imperator`, on the branch `v2`. So:

- Change only the files that you own. Never change, format, stage, restore or stash a file of another session.
- Never use `git switch`, `git checkout`, `git stash`, `git reset`, `git rebase`, `git commit --amend`, `git add -A`, `git add .`, or `git commit -a`. Commit with the paths: `git add <your new files>` and then `git commit -m "..." -- <your files>`. If `.git/index.lock` exists, wait and try again.
- The empty crates are in the workspace. Do not edit the root `Cargo.toml`. Write the version of a new dependency in the `Cargo.toml` of your own crate. `Cargo.lock` is shared: put it in your commit when you add a dependency.
- Use your own build folder, so that the sessions do not wait for each other: `export CARGO_TARGET_DIR=/Users/stiven/Documents/Works/Coding/Imperator/target/sessions/v2-network`. Build with `-j 3`.
- Format only your packages: `cargo fmt -p <package>`. During the work, check and test only your packages with `-p`. Another crate can be broken for a short time. Do not repair it. At the end, try the checks of the full workspace one time, and report a failure that is not yours.
- Save your work in small commits often. Work in progress must compile before you commit it.
