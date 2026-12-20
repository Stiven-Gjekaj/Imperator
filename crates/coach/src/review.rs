//! The review of one game.

use std::time::Duration;

use imperator_analysis::{AnalysisError, Cancel, Damage, Options, Quality, Request, Step, stream};
use imperator_core::Game;
use imperator_core::pgn::Record;
use imperator_maia::{Maia, Prediction};
use imperator_stockfish::{Line, Score, Stockfish};
use serde::{Deserialize, Serialize};
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, Move, Position};

use crate::accuracy::{self, Accuracy};
use crate::explain::{Explanation, explain};
use crate::phase::{Phase, phase};
use crate::rating::{self, Evidence};
use crate::time::{self, MoveTime, TimeUse};

/// One of the two players.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    White,
    Black,
}

impl From<Color> for Side {
    fn from(color: Color) -> Side {
        color.fold_wb(Side::White, Side::Black)
    }
}

impl From<Side> for Color {
    fn from(side: Side) -> Color {
        Color::from_white(side == Side::White)
    }
}

/// A value for each player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sides<T> {
    pub white: T,
    pub black: T,
}

impl<T> Sides<T> {
    pub fn new(mut value: impl FnMut(Side) -> T) -> Sides<T> {
        Sides {
            white: value(Side::White),
            black: value(Side::Black),
        }
    }

    pub fn get(&self, side: Side) -> &T {
        match side {
            Side::White => &self.white,
            Side::Black => &self.black,
        }
    }

    fn get_mut(&mut self, side: Side) -> &mut T {
        match side {
            Side::White => &mut self.white,
            Side::Black => &mut self.black,
        }
    }
}

/// The evaluation of a position for White.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evaluation {
    Centipawns(i32),
    /// The moves to a checkmate. A negative number is a win for Black.
    Mate(i32),
}

impl Evaluation {
    fn of(score: Score, side: Color) -> Evaluation {
        match side.fold_wb(score, score.flip()) {
            Score::Centipawns(cp) => Evaluation::Centipawns(cp),
            Score::Mate(moves) => Evaluation::Mate(moves),
        }
    }
}

/// One point of the graph of the evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// The number of moves before this position.
    pub ply: usize,
    pub evaluation: Evaluation,
    /// The points that White gets from here, from 0 to 1. This is the height
    /// of the graph.
    pub white: f32,
}

/// A move and the part of the players who play it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub san: String,
    pub uci: String,
    /// From 0 to 1.
    pub share: f32,
}

/// An error that players at this level usually make in the position.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trap {
    #[serde(flatten)]
    pub play: Choice,
    pub cost: f32,
    pub damage: Damage,
}

/// The best move, if stronger players find it more often.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NextLevel {
    /// The level of the stronger players.
    pub elo: u16,
    /// The move, with its share at the higher level.
    #[serde(flatten)]
    pub play: Choice,
    /// The share at the level of the player.
    pub here: f32,
}

/// One move of the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoveReview {
    /// The number of moves before this one.
    pub ply: usize,
    /// The number of the move in the notation.
    pub number: u32,
    pub side: Side,
    pub phase: Phase,
    /// The position before the move.
    pub fen: String,
    /// The move of the game, with the part of the players at this level who
    /// play it.
    pub played: Choice,
    /// The best move. It can be the move of the game.
    pub best: Choice,
    /// The line that starts with the best move, in short notation.
    pub best_line: Vec<String>,
    /// The answer of Stockfish to the move of the game. The first move is
    /// the move of the game.
    pub played_line: Vec<String>,
    /// The moves that players at this level play most.
    pub humans: Vec<Choice>,
    /// The points that the move costs, from 0 to 1.
    pub cost: f32,
    pub quality: Quality,
    /// The evaluation after the move.
    pub after: Evaluation,
    /// From 0 to 100.
    pub accuracy: f32,
    pub trap: Option<Trap>,
    pub next_level: Option<NextLevel>,
    /// Empty if no rule is certain.
    pub explanations: Vec<Explanation>,
    /// Absent if the game has no clocks.
    pub time: Option<MoveTime>,
    /// True if one move is clearly better than each other one. The review
    /// looks at this only after a mistake or a blunder.
    pub only_move: bool,
}

/// A position that decided the game.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    pub ply: usize,
    pub side: Side,
    pub cost: f32,
}

/// The review of a game. It can become JSON and come back from it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Review {
    /// The position at the start.
    pub start: String,
    /// The levels that the human shares are for.
    pub elo: Sides<u16>,
    pub opening: Option<String>,
    pub graph: Vec<Point>,
    pub moves: Vec<MoveReview>,
    /// Three positions at most. The most expensive one is first.
    pub moments: Vec<Moment>,
    pub accuracy: Sides<Accuracy>,
    /// Absent if the game has no clocks.
    pub time: Option<Sides<TimeUse>>,
    /// The data for [`crate::rating::rate`].
    pub evidence: Sides<Option<Evidence>>,
}

/// What the review needs to know about a game.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The level of each player on the scale of Lichess blitz.
    pub elo: Sides<u16>,
    pub opening: Option<String>,
    /// The clock of the player after each move. It can be empty.
    pub clocks: Vec<Option<Duration>>,
    /// The time at the start and the increment.
    pub control: Option<(Duration, Duration)>,
    /// The nodes of Stockfish for each position.
    pub nodes: u64,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            elo: Sides::new(|_| 1500),
            opening: None,
            clocks: Vec::new(),
            control: None,
            nodes: 50_000,
        }
    }
}

impl Setup {
    /// Reads the ratings, the opening, and the clocks of a PGN file.
    pub fn of(record: &Record) -> Setup {
        let usual = Setup::default();
        let elo = |side| {
            let tag = match side {
                Side::White => "WhiteElo",
                Side::Black => "BlackElo",
            };
            let elo = record.tag(tag).and_then(|text| text.parse().ok());
            elo.unwrap_or(*usual.elo.get(side))
        };
        Setup {
            elo: Sides::new(elo),
            opening: record
                .tag("Opening")
                .filter(|name| !name.is_empty() && *name != "?")
                .map(str::to_string),
            clocks: record.clocks.clone(),
            control: record.time_control(),
            ..usual
        }
    }
}

/// The distance to the stronger players, in Elo.
const STRONGER: u16 = 200;
/// Maia-3 knows nothing about players above this level.
const STRONGEST: u16 = 2600;
/// A second search looks if an error has one clear answer.
const SECOND: u64 = 200_000;
/// The best move is clear if the second one costs this part of a point.
const CLEAR: f32 = 0.15;
/// The number of human moves in a review.
const HUMANS: usize = 3;
/// The number of moves in a line.
const LINE: usize = 8;
const MOMENTS: usize = 3;

/// Makes a review move by move.
///
/// A cancelled reviewer keeps its work. Call [`Reviewer::run`] again, and it
/// continues with the next move. Thus a move of the bot can go first.
#[derive(Clone, Debug)]
pub struct Reviewer {
    game: Game,
    setup: Setup,
    /// The next position to analyse.
    next: usize,
    phase: Phase,
    graph: Vec<Point>,
    moves: Vec<MoveReview>,
    evidence: Sides<Option<Evidence>>,
}

impl Reviewer {
    pub fn new(game: Game, setup: Setup) -> Reviewer {
        Reviewer {
            game,
            setup,
            next: 0,
            phase: Phase::Opening,
            graph: Vec::new(),
            moves: Vec::new(),
            evidence: Sides::default(),
        }
    }

    /// The part of the game that the review has, from 0 to 1.
    pub fn progress(&self) -> f32 {
        let all = self.game.moves().len().max(1);
        (self.moves.len() as f32 / all as f32).min(1.0)
    }

    /// The moves that are ready.
    pub fn moves(&self) -> &[MoveReview] {
        &self.moves
    }

    /// The graph up to now.
    pub fn graph(&self) -> &[Point] {
        &self.graph
    }

    /// Analyses the rest of the game. `give` gets each move as soon as it is
    /// ready.
    ///
    /// Returns true if the review is complete, and false if it was cancelled.
    pub fn run(
        &mut self,
        maia: &mut Maia,
        stockfish: &mut Stockfish,
        cancel: &Cancel,
        mut give: impl FnMut(&MoveReview),
    ) -> Result<bool, AnalysisError> {
        let request = Request {
            from: self.next,
            stronger: Some(STRONGER),
            alternatives: Some(SECOND),
            ..Request::new(Options {
                white: self.setup.elo.white,
                black: self.setup.elo.black,
                nodes: self.setup.nodes,
            })
        };
        if self.next > self.game.moves().len() {
            return Ok(true);
        }
        let game = self.game.clone();
        stream(maia, stockfish, &game, &request, cancel, |step| {
            if let Some(review) = self.push(step) {
                give(review);
            }
        })
    }

    /// Asks Maia-3 at which level the moves of one player are most probable.
    /// This takes approximately as long as the review, so it comes after it.
    ///
    /// Returns false if it was cancelled.
    pub fn measure(
        &mut self,
        maia: &mut Maia,
        side: Side,
        cancel: &Cancel,
    ) -> Result<bool, AnalysisError> {
        let evidence = rating::evidence(maia, &self.game, side, cancel)?;
        let done = evidence.is_some();
        if done {
            *self.evidence.get_mut(side) = evidence;
        }
        Ok(done)
    }

    /// Adds the analysis of the next position.
    pub(crate) fn push(&mut self, step: Step) -> Option<&MoveReview> {
        let ply = step.ply;
        self.next = ply + 1;
        let position = self.game.positions()[ply].clone();
        let side = position.turn();
        self.graph.push(point(ply, step.best.score, side));
        self.phase = self.phase.max(phase(&position));
        let played = step.played.as_ref()?;
        if self.game.at(ply + 1).position_is_final() {
            self.graph.push(point(ply + 1, played.score, side));
        }
        let report = step.report.played.as_ref()?;
        let cost = report.loss;
        let quality = report.quality;
        let error = quality != Quality::Good;
        let before = ply.checked_sub(2).and_then(|ply| self.clock(ply));
        let review = MoveReview {
            ply,
            number: step.report.number,
            side: side.into(),
            phase: self.phase,
            fen: self.game.at(ply).fen(),
            played: choice(&position, played.moves[0], &step.humans),
            best: choice(&position, step.best.moves[0], &step.humans),
            best_line: sans(&position, &step.best.moves),
            played_line: sans(&position, &played.moves),
            humans: step
                .humans
                .moves
                .iter()
                .take(HUMANS)
                .map(|(m, _)| choice(&position, *m, &step.humans))
                .collect(),
            cost,
            quality,
            after: Evaluation::of(played.score, side),
            accuracy: accuracy::of(cost),
            trap: trap(&position, &step),
            next_level: error.then(|| self.next_level(&position, &step)).flatten(),
            explanations: if error {
                explain(&position, played, &step.best)
            } else {
                Vec::new()
            },
            time: time::spent(
                before.or_else(|| (ply < 2).then(|| Some(self.setup.control?.0)).flatten()),
                self.clock(ply),
                self.setup.control.map(|(_, increment)| increment),
                &step.humans,
            ),
            only_move: only_move(&step.best, &step.alternatives),
        };
        self.moves.push(review);
        self.moves.last()
    }

    fn clock(&self, ply: usize) -> Option<Duration> {
        self.setup.clocks.get(ply).copied().flatten()
    }

    /// The best move, if clearly more of the stronger players find it.
    fn next_level(&self, position: &Chess, step: &Step) -> Option<NextLevel> {
        let own = *self.setup.elo.get(position.turn().into());
        let elo = (own.saturating_add(STRONGER)).min(STRONGEST);
        let best = step.best.moves[0];
        let play = choice(position, best, step.stronger.as_ref()?);
        let here = choice(position, best, &step.humans).share;
        let more = elo > own && play.share >= 0.2 && play.share >= here + 0.03;
        more.then_some(NextLevel { elo, play, here })
    }

    /// The review of the moves that are ready.
    pub fn finish(mut self) -> Review {
        let time = time::judge(&mut self.moves);
        let accuracy = Sides::new(|side| Accuracy::of(&self.moves, side));
        Review {
            start: self.game.at(0).fen(),
            elo: self.setup.elo,
            opening: self.setup.opening,
            graph: self.graph,
            moments: moments(&self.moves),
            accuracy,
            time,
            moves: self.moves,
            evidence: self.evidence,
        }
    }
}

fn point(ply: usize, score: Score, side: Color) -> Point {
    let own = score.expectation();
    Point {
        ply,
        evaluation: Evaluation::of(score, side),
        white: side.fold_wb(own, 1.0 - own),
    }
}

/// A move in UCI notation. The position is from the same game, because
/// Chess960 writes a castling in a different form.
pub(crate) fn uci(position: &Chess, m: Move) -> String {
    m.to_uci(position.castles().mode()).to_string()
}

pub(crate) fn choice(position: &Chess, m: Move, humans: &Prediction) -> Choice {
    let found = humans.moves.iter().find(|(other, _)| *other == m);
    Choice {
        san: SanPlus::from_move(position.clone(), m).to_string(),
        uci: uci(position, m),
        share: found.map_or(0.0, |(_, share)| *share),
    }
}

fn sans(position: &Chess, moves: &[Move]) -> Vec<String> {
    let mut board = position.clone();
    moves
        .iter()
        .take(LINE)
        .map(|&m| SanPlus::from_move_and_play_unchecked(&mut board, m).to_string())
        .collect()
}

fn trap(position: &Chess, step: &Step) -> Option<Trap> {
    let trap = step.report.trap.as_ref()?;
    // A trap is always the most usual move.
    let (usual, _) = step.humans.moves.first()?;
    Some(Trap {
        play: choice(position, *usual, &step.humans),
        cost: trap.loss,
        damage: trap.damage,
    })
}

/// True if the second search agrees on the best move, and if each other move
/// is clearly worse.
fn only_move(best: &Line, alternatives: &[Line]) -> bool {
    match alternatives {
        [first, second, ..] => {
            let gap = first.score.expectation() - second.score.expectation();
            first.moves[0] == best.moves[0] && gap >= CLEAR
        }
        _ => false,
    }
}

/// The moves that cost most. A cheap move decides nothing.
fn moments(moves: &[MoveReview]) -> Vec<Moment> {
    let mut moments: Vec<Moment> = moves
        .iter()
        .filter(|review| review.quality != Quality::Good)
        .map(|review| Moment {
            ply: review.ply,
            side: review.side,
            cost: review.cost,
        })
        .collect();
    moments.sort_by(|a, b| b.cost.total_cmp(&a.cost));
    moments.truncate(MOMENTS);
    moments
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::testing::{game, people, step};

    /// A review from steps that a test makes. Each step has the best move and
    /// the evaluation for White before and after the move.
    pub fn review(moves: &str, setup: Setup, steps: &[(&str, [i32; 2])]) -> Review {
        let game = game(moves);
        let mut reviewer = Reviewer::new(game.clone(), setup);
        for (ply, (best, white)) in steps.iter().enumerate() {
            reviewer.push(step(&game, ply, best, *white));
        }
        reviewer.finish()
    }

    #[test]
    fn the_graph_has_one_point_for_each_position() {
        let steps = [("e2e4", [30, 30]), ("e7e5", [30, 30]), ("g1f3", [30, 30])];
        // The game has no end, so the last step has no move.
        let review = review("e2e4 e7e5", Setup::default(), &steps);
        assert_eq!(review.moves.len(), 2);
        let plies: Vec<usize> = review.graph.iter().map(|point| point.ply).collect();
        assert_eq!(plies, [0, 1, 2]);
        assert_eq!(review.graph[1].evaluation, Evaluation::Centipawns(30));
        assert!((review.graph[0].white - review.graph[1].white).abs() < 1e-6);
        assert!(review.graph[1].white > 0.5);
    }

    #[test]
    fn a_checkmate_is_the_last_point() {
        let game = game("f2f3 e7e5 g2g4 d8h4");
        let mut reviewer = Reviewer::new(game.clone(), Setup::default());
        let mut last = step(&game, 3, "d8h4", [-900, -900]);
        last.played.as_mut().unwrap().score = Score::Mate(1);
        reviewer.push(last);
        let review = reviewer.finish();
        let point = review.graph.last().unwrap();
        assert_eq!((point.ply, point.white), (4, 0.0));
        assert_eq!(point.evaluation, Evaluation::Mate(-1));
    }

    #[test]
    fn each_move_has_its_cost_and_its_place() {
        let steps = [("e2e4", [0, 0]), ("e7e5", [0, 500])];
        let review = review("e2e4 f7f6", Setup::default(), &steps);
        let error = &review.moves[1];
        assert_eq!((error.number, error.side), (1, Side::Black));
        assert_eq!(
            (error.played.san.as_str(), error.best.san.as_str()),
            ("f6", "e5")
        );
        assert_eq!(error.best.share, 0.5);
        assert_eq!(error.quality, Quality::Blunder);
        assert_eq!(error.after, Evaluation::Centipawns(500));
        assert!(error.fen.starts_with("rnbqkbnr/pppppppp/8/8/4P3/"));
        assert!(error.accuracy < 50.0 && review.moves[0].accuracy > 99.0);
    }

    #[test]
    fn the_three_most_expensive_moves_decide_the_game() {
        let steps = [
            ("e2e4", [0, -100]),
            ("e7e5", [0, 900]),
            ("g1f3", [0, -200]),
            ("b8c6", [0, 10]),
            ("e2e4", [0, -400]),
        ];
        let review = review("g2g4 f7f5 h2h3 a7a6 f2f3", Setup::default(), &steps);
        let plies: Vec<usize> = review.moments.iter().map(|moment| moment.ply).collect();
        assert_eq!(plies, [1, 4, 2]);
        assert_eq!(review.moments[0].side, Side::Black);
    }

    #[test]
    fn a_game_with_no_error_has_no_moment() {
        let steps = [("e2e4", [10, 10]), ("e7e5", [10, 20])];
        assert!(
            review("e2e4 c7c5", Setup::default(), &steps)
                .moments
                .is_empty()
        );
    }

    fn with_stronger(elo: u16, share: f32) -> Option<NextLevel> {
        let game = game("f2f3");
        let setup = Setup {
            elo: Sides::new(|_| elo),
            ..Setup::default()
        };
        let mut step = step(&game, 0, "e2e4", [50, -200]);
        step.stronger = Some(people(&game.positions()[0], &[("e2e4", share)]));
        let mut reviewer = Reviewer::new(game, setup);
        reviewer.push(step).unwrap().next_level.clone()
    }

    #[test]
    fn the_next_level_finds_the_best_move_more_often() {
        let found = with_stronger(1500, 0.7).unwrap();
        assert_eq!((found.elo, found.play.san.as_str()), (1700, "e4"));
        assert_eq!((found.play.share, found.here), (0.7, 0.5));
        assert!(with_stronger(1500, 0.51).is_none());
        assert_eq!(with_stronger(2500, 0.7).unwrap().elo, 2600);
        assert!(with_stronger(2600, 0.7).is_none());
    }

    #[test]
    fn one_move_must_be_clearly_better() {
        let game = game("f2f3");
        let line = |uci: &str, cp| step(&game, 0, uci, [cp, 0]).best;
        let best = line("e2e4", 100);
        let far = [line("e2e4", 100), line("d2d4", -200)];
        let near = [line("e2e4", 100), line("d2d4", 90)];
        let other = [line("d2d4", 100), line("e2e4", -200)];
        assert!(only_move(&best, &far));
        assert!(!only_move(&best, &near));
        assert!(!only_move(&best, &other));
        assert!(!only_move(&best, &[]));
    }

    #[test]
    fn a_review_survives_json() {
        let steps = [("e2e4", [0, 0]), ("e7e5", [0, 500])];
        let mut review = review("e2e4 f7f6", Setup::default(), &steps);
        review.evidence.white = Some(Evidence::default());
        let json = serde_json::to_string(&review).unwrap();
        assert_eq!(serde_json::from_str::<Review>(&json).unwrap(), review);
    }

    #[test]
    fn the_setup_comes_from_a_pgn_file() {
        let text = "[WhiteElo \"1820\"]\n[BlackElo \"?\"]\n[Opening \"Italian Game\"]\n\
                    [TimeControl \"180+2\"]\n\n1. e4 { [%clk 0:03:00] } *\n";
        let record = imperator_core::pgn::Records::new(text.as_bytes())
            .next()
            .unwrap()
            .unwrap();
        let setup = Setup::of(&record);
        assert_eq!((setup.elo.white, setup.elo.black), (1820, 1500));
        assert_eq!(setup.opening.as_deref(), Some("Italian Game"));
        assert_eq!(setup.control.unwrap().1, Duration::from_secs(2));
        assert_eq!(setup.clocks.len(), 1);
    }
}
