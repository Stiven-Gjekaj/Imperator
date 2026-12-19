//! Compares the moves of a game with the moves of humans and of Stockfish.

mod damage;

use imperator_core::Game;
use imperator_maia::{Maia, MaiaError, Prediction};
use imperator_stockfish::{Limit, Line, Score, Stockfish, StockfishError};
use serde::{Serialize, Serializer};
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, Move, Position};

pub use damage::{Damage, Material};

#[derive(Debug, thiserror::Error)]
pub enum AnalysisError {
    #[error(transparent)]
    Maia(#[from] MaiaError),
    #[error(transparent)]
    Stockfish(#[from] StockfishError),
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The ratings of White and Black.
    pub white: u16,
    pub black: u16,
    /// The nodes of Stockfish for each position.
    pub nodes: u64,
}

impl Options {
    fn ratings(&self, side: Color) -> (u16, u16) {
        side.fold_wb((self.white, self.black), (self.black, self.white))
    }
}

/// How bad a move is, from the points that it costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
}

impl Quality {
    /// The limits are the limits of Lichess: 5, 10, and 15 percent of the
    /// points.
    pub fn of(loss: f32) -> Quality {
        match loss {
            _ if loss >= 0.15 => Quality::Blunder,
            _ if loss >= 0.10 => Quality::Mistake,
            _ if loss >= 0.05 => Quality::Inaccuracy,
            _ => Quality::Good,
        }
    }
}

/// A move that a human at some level can play here.
#[derive(Clone, Debug, Serialize)]
pub struct HumanMove {
    pub san: String,
    /// The share of the humans at this level that play it, from 0 to 1.
    pub probability: f32,
}

/// An error that humans at this level usually make here.
#[derive(Clone, Debug, Serialize)]
pub struct Trap {
    #[serde(flatten)]
    pub play: HumanMove,
    /// The points that the move costs, from 0 to 1.
    pub loss: f32,
    pub damage: Damage,
}

/// One position of a game.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub number: u32,
    pub side: &'static str,
    /// The rating that the human probabilities are for.
    pub elo: u16,
    /// The moves that humans at this level play most.
    pub humans: Vec<HumanMove>,
    /// The evaluation for White.
    #[serde(serialize_with = "score")]
    pub evaluation: Score,
    /// The best moves of Stockfish.
    pub best: Vec<String>,
    /// The move of the game. The last position of a live game has none.
    pub played: Option<Played>,
    /// The error that humans at this level usually make here.
    pub trap: Option<Trap>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Played {
    #[serde(flatten)]
    pub play: HumanMove,
    pub loss: f32,
    pub quality: Quality,
}

fn score<S: Serializer>(score: &Score, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&score.to_string())
}

/// A trap is a move that at least this share of the humans plays.
const USUAL: f32 = 0.25;
/// The number of human moves and best moves in a report.
const MOVES: usize = 3;
const LINE: usize = 6;

/// Analyses each move of a game.
pub fn game(
    maia: &mut Maia,
    stockfish: &mut Stockfish,
    game: &Game,
    options: Options,
) -> Result<Vec<Report>, AnalysisError> {
    let positions: Vec<Game> = (0..=game.moves().len())
        .map(|ply| game.at(ply))
        .filter(|game| !game.position_is_final())
        .collect();
    let requests: Vec<(&[Chess], u16, u16)> = positions
        .iter()
        .map(|game| {
            let (own, other) = options.ratings(game.position().turn());
            (game.positions(), own, other)
        })
        .collect();
    let limit = Limit::nodes(options.nodes);
    // Maia-3 and Stockfish do not need each other for these two steps.
    let (predictions, lines) = std::thread::scope(|scope| {
        let lines = scope.spawn(|| {
            let first = |position| Ok(stockfish.analyse(position, 1, limit)?.into_iter().next());
            positions
                .iter()
                .map(first)
                .collect::<Result<Vec<_>, StockfishError>>()
        });
        let predictions = maia.predict_all(&requests);
        (
            predictions,
            lines.join().expect("the thread does not panic"),
        )
    });
    let (predictions, lines) = (predictions?, lines?);
    let mut reports = Vec::new();
    for (index, position) in positions.iter().enumerate() {
        let Some(best) = &lines[index] else { continue };
        let played = game.moves().get(index).copied();
        // The evaluation after the move is the evaluation of the next
        // position, so it needs no search.
        let after = match lines.get(index + 1) {
            Some(Some(next)) => Some(next.score.flip()),
            _ => played.map(|_| end(game)),
        };
        let mut report = report(position, &predictions[index], best, options);
        report.played = played.zip(after).map(|(m, after)| {
            let loss = if m == best.moves[0] {
                0.0
            } else {
                loss(best, after)
            };
            Played {
                play: human(position, &predictions[index], m),
                loss,
                quality: Quality::of(loss),
            }
        });
        let (usual, chance) = predictions[index].moves[0];
        if chance >= USUAL && usual != best.moves[0] {
            let line = match (played, lines.get(index + 1)) {
                (Some(m), Some(Some(next))) if m == usual => {
                    let mut moves = vec![m];
                    moves.extend(&next.moves);
                    Some(Line {
                        score: next.score.flip(),
                        depth: next.depth,
                        moves,
                    })
                }
                _ => stockfish.analyse_move(position, usual, limit)?,
            };
            report.trap = line.and_then(|line| trap(position, &predictions[index], best, &line));
        }
        reports.push(report);
    }
    Ok(reports)
}

/// The score of the last position of a game that is at its end, for the side
/// that made the last move.
fn end(game: &Game) -> Score {
    if game.position().is_checkmate() {
        Score::Mate(1)
    } else {
        Score::Centipawns(0)
    }
}

fn loss(best: &Line, after: Score) -> f32 {
    (best.score.expectation() - after.expectation()).max(0.0)
}

fn human(game: &Game, prediction: &Prediction, m: Move) -> HumanMove {
    let found = prediction.moves.iter().find(|(other, _)| *other == m);
    HumanMove {
        san: SanPlus::from_move(game.position().clone(), m).to_string(),
        probability: found.map_or(0.0, |(_, chance)| *chance),
    }
}

fn report(game: &Game, prediction: &Prediction, best: &Line, options: Options) -> Report {
    let position = game.position();
    let side = position.turn();
    let mut board = position.clone();
    let line = best.moves.iter().take(LINE).map(|m| {
        let text = SanPlus::from_move(board.clone(), *m).to_string();
        board.play_unchecked(*m);
        text
    });
    Report {
        number: position.fullmoves().get(),
        side: side.fold_wb("white", "black"),
        elo: options.ratings(side).0,
        best: line.collect(),
        humans: prediction
            .moves
            .iter()
            .take(MOVES)
            .map(|(m, _)| human(game, prediction, *m))
            .collect(),
        evaluation: side.fold_wb(best.score, best.score.flip()),
        played: None,
        trap: None,
    }
}

/// The usual human move, if it is an error.
fn trap(game: &Game, prediction: &Prediction, best: &Line, usual: &Line) -> Option<Trap> {
    let loss = loss(best, usual.score);
    (Quality::of(loss) >= Quality::Mistake).then(|| Trap {
        play: human(game, prediction, usual.moves[0]),
        loss,
        damage: Damage::of(game.position(), best, usual),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quality_follows_the_loss() {
        assert_eq!(Quality::of(0.0), Quality::Good);
        assert_eq!(Quality::of(0.07), Quality::Inaccuracy);
        assert_eq!(Quality::of(0.12), Quality::Mistake);
        assert_eq!(Quality::of(0.9), Quality::Blunder);
    }

    #[test]
    fn a_move_that_is_better_than_the_search_costs_nothing() {
        let best = Line {
            score: Score::Centipawns(20),
            depth: 10,
            moves: vec![Chess::default().legal_moves()[0]],
        };
        assert_eq!(loss(&best, Score::Centipawns(50)), 0.0);
        assert!(loss(&best, Score::Centipawns(-300)) > 0.2);
    }
}
