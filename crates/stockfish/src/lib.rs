//! Runs Stockfish as a UCI process that stays open.

mod score;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use imperator_core::Game;
use imperator_core::game::key;
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, EnPassantMode, Move, Position};
use shakmaty_uci::{UciInfo, UciMessage};

pub use score::Score;

/// The time that Stockfish has for an answer that needs no search.
const REPLY: Duration = Duration::from_secs(20);

#[derive(Debug, thiserror::Error)]
pub enum StockfishError {
    #[error("{0} does not start: {1}. Run scripts/fetch_models.py")]
    Start(PathBuf, std::io::Error),
    #[error("Stockfish stopped")]
    Stopped,
    #[error("Stockfish gave no answer in {0:?}")]
    Timeout(Duration),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub threads: usize,
    /// The size of the hash table in megabytes.
    pub hash: usize,
}

impl Default for Options {
    /// All physical cores but one, because the capture and the mouse also
    /// need a core.
    fn default() -> Options {
        Options {
            threads: num_cpus::get_physical().saturating_sub(1).max(1),
            hash: 512,
        }
    }
}

/// The end of a search. The first limit that Stockfish reaches stops it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    pub nodes: u64,
    pub time: Option<Duration>,
}

impl Limit {
    pub fn nodes(nodes: u64) -> Limit {
        Limit { nodes, time: None }
    }
}

/// One of the best moves, with the moves that Stockfish expects after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The score for the side to move.
    pub score: Score,
    pub depth: u8,
    /// The moves of the line. There is always one move or more.
    pub moves: Vec<Move>,
}

pub struct Stockfish {
    path: PathBuf,
    options: Options,
    process: Process,
}

struct Process {
    child: Child,
    input: ChildStdin,
    output: Receiver<String>,
    /// The last value of `MultiPV`, so that each search does not send it.
    lines: usize,
    /// The last value of `UCI_Chess960`.
    chess960: bool,
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Stockfish {
    pub fn start(path: &Path, options: Options) -> Result<Stockfish, StockfishError> {
        Ok(Stockfish {
            path: path.into(),
            options,
            process: Process::start(path, options)?,
        })
    }

    /// The line that starts with one move.
    pub fn analyse_move(
        &mut self,
        game: &Game,
        m: Move,
        limit: Limit,
    ) -> Result<Option<Line>, StockfishError> {
        Ok(self.search(game, 1, limit, Some(m))?.pop())
    }

    /// Tells Stockfish that the next position is from a different game.
    pub fn new_game(&mut self) -> Result<(), StockfishError> {
        self.process.send("ucinewgame")?;
        self.process.ready()
    }

    /// The best moves in the position now, with the best one first.
    ///
    /// A game that is at its end has no lines. If the process stops, this
    /// function starts it again one time.
    pub fn analyse(
        &mut self,
        game: &Game,
        lines: usize,
        limit: Limit,
    ) -> Result<Vec<Line>, StockfishError> {
        self.search(game, lines, limit, None)
    }

    #[tracing::instrument(level = "debug", skip_all)]
    fn search(
        &mut self,
        game: &Game,
        lines: usize,
        limit: Limit,
        only: Option<Move>,
    ) -> Result<Vec<Line>, StockfishError> {
        if game.position().is_game_over() {
            return Ok(Vec::new());
        }
        match self.process.analyse(game, lines, limit, only) {
            Err(error) => {
                tracing::warn!(%error, "start Stockfish again");
                self.process = Process::start(&self.path, self.options)?;
                self.process.analyse(game, lines, limit, only)
            }
            result => result,
        }
    }
}

impl Process {
    fn start(path: &Path, options: Options) -> Result<Process, StockfishError> {
        let failed = |error| StockfishError::Start(path.into(), error);
        let mut command = Command::new(path);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // A program with a window must not open a console for Stockfish.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(NO_WINDOW);
        }
        let mut child = command.spawn().map_err(failed)?;
        let input = child.stdin.take().expect("the input is a pipe");
        let reader = BufReader::new(child.stdout.take().expect("the output is a pipe"));
        let (sender, output) = channel();
        // This thread ends when the process ends.
        thread::spawn(move || {
            for line in reader.lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let mut process = Process {
            child,
            input,
            output,
            lines: 1,
            chess960: false,
        };
        process.send("uci")?;
        process.wait_for("uciok", REPLY)?;
        process.option("Threads", options.threads)?;
        process.option("Hash", options.hash)?;
        process.ready()?;
        Ok(process)
    }

    fn send(&mut self, line: &str) -> Result<(), StockfishError> {
        writeln!(self.input, "{line}")
            .and_then(|()| self.input.flush())
            .map_err(|_| StockfishError::Stopped)
    }

    fn option(&mut self, name: &str, value: usize) -> Result<(), StockfishError> {
        self.send(&format!("setoption name {name} value {value}"))
    }

    fn ready(&mut self) -> Result<(), StockfishError> {
        self.send("isready")?;
        self.wait_for("readyok", REPLY).map(|_| ())
    }

    /// Reads up to a line that starts with a word. Returns all the lines.
    fn wait_for(&mut self, word: &str, time: Duration) -> Result<Vec<String>, StockfishError> {
        let end = Instant::now() + time;
        let mut lines = Vec::new();
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let line = self
                .output
                .recv_timeout(left)
                .map_err(|error| match error {
                    RecvTimeoutError::Timeout => StockfishError::Timeout(time),
                    RecvTimeoutError::Disconnected => StockfishError::Stopped,
                })?;
            let last = line.split_whitespace().next() == Some(word);
            lines.push(line);
            if last {
                return Ok(lines);
            }
        }
    }

    fn analyse(
        &mut self,
        game: &Game,
        lines: usize,
        limit: Limit,
        only: Option<Move>,
    ) -> Result<Vec<Line>, StockfishError> {
        let lines = lines.max(1);
        if lines != self.lines {
            self.option("MultiPV", lines)?;
            self.lines = lines;
        }
        let chess960 = game.mode() == CastlingMode::Chess960;
        if chess960 != self.chess960 {
            self.send(&format!("setoption name UCI_Chess960 value {chess960}"))?;
            self.chess960 = chess960;
        }
        self.send(&position(game))?;
        let mut go = format!("go nodes {}", limit.nodes.max(1));
        if let Some(time) = limit.time {
            go += &format!(" movetime {}", time.as_millis().max(1));
        }
        // This is the last part, because UCI reads all words after it as moves.
        if let Some(m) = only {
            go += &format!(" searchmoves {}", m.to_uci(game.mode()));
        }
        self.send(&go)?;
        // One thread searches far more than 10,000 nodes in a second.
        let slow = REPLY + Duration::from_millis(limit.nodes / 10);
        let output = self.wait_for("bestmove", slow)?;
        Ok(best_lines(&output, game))
    }
}

/// The `position` command with the moves of the game, so that Stockfish sees
/// a draw by repetition.
fn position(game: &Game) -> String {
    let first = &game.positions()[0];
    let mut text = if key(first) == key(&shakmaty::Chess::default()) {
        "position startpos".to_string()
    } else {
        format!(
            "position fen {}",
            Fen::from_position(first, EnPassantMode::Legal)
        )
    };
    if !game.moves().is_empty() {
        text += " moves";
        for m in game.moves() {
            text += &format!(" {}", m.to_uci(game.mode()));
        }
    }
    text
}

/// The last complete line of each `multipv` number.
fn best_lines(output: &[String], game: &Game) -> Vec<Line> {
    let mut best: Vec<Option<Line>> = Vec::new();
    for text in output {
        let Ok(UciMessage::Info(info)) = text.parse() else {
            continue;
        };
        let index = usize::from(info.multi_pv.unwrap_or(1)).saturating_sub(1);
        let Some(line) = read_line(&info, game) else {
            continue;
        };
        if best.len() <= index {
            best.resize(index + 1, None);
        }
        best[index] = Some(line);
    }
    let mut lines: Vec<Line> = Vec::new();
    for line in best.into_iter().flatten() {
        if lines.iter().all(|other| other.moves[0] != line.moves[0]) {
            lines.push(line);
        }
    }
    lines.sort_by_key(|line| std::cmp::Reverse(line.score));
    lines
}

fn read_line(info: &UciInfo, game: &Game) -> Option<Line> {
    let score = info.score.as_ref()?;
    if score.lower_bound || score.upper_bound {
        return None;
    }
    let score = match (score.mate, score.cp) {
        (Some(moves), _) => Score::Mate(moves.into()),
        (None, Some(cp)) => Score::Centipawns(cp),
        (None, None) => return None,
    };
    let moves = legal_moves(&info.pv, game);
    (!moves.is_empty()).then(|| Line {
        score,
        depth: info.depth.unwrap_or(0),
        moves,
    })
}

fn legal_moves(line: &[UciMove], game: &Game) -> Vec<Move> {
    let mut position = game.position().clone();
    let mut moves = Vec::new();
    for uci in line {
        let Ok(m) = uci.to_move(&position) else { break };
        position.play_unchecked(m);
        moves.push(m);
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(|line| line.trim().to_string()).collect()
    }

    #[test]
    fn keeps_the_last_complete_line_of_each_number() {
        let output = lines(
            "info string NNUE evaluation using nn.nnue
             info depth 1 seldepth 2 multipv 1 score cp 10 nodes 20 nps 20000 time 1 pv d2d4
             info depth 2 seldepth 2 multipv 1 score cp 30 nodes 90 nps 20000 time 1 pv e2e4 e7e5
             info depth 2 seldepth 2 multipv 2 score cp 25 nodes 90 nps 20000 time 1 pv d2d4
             info depth 3 seldepth 4 multipv 1 score cp 60 lowerbound nodes 95 pv g1f3
             bestmove e2e4 ponder e7e5",
        );
        let best = best_lines(&output, &Game::default());
        let first: Vec<String> = best
            .iter()
            .map(|line| line.moves[0].to_uci(CastlingMode::Standard).to_string())
            .collect();
        assert_eq!(first, ["e2e4", "d2d4"]);
        assert_eq!(best[0].score, Score::Centipawns(30));
        assert_eq!(best[0].moves.len(), 2);
    }

    #[test]
    fn the_position_command_holds_the_game() {
        let mut game = Game::default();
        game.play_uci("e2e4").unwrap();
        assert_eq!(position(&game), "position startpos moves e2e4");
        let fen = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
        let mut game = Game::from_fen(fen).unwrap();
        game.play_uci("e1g1").unwrap();
        assert_eq!(position(&game), format!("position fen {fen} moves e1g1"));
    }
}
