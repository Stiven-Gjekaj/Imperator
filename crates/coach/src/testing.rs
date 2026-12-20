//! Makes the lines and the steps of an analysis for the tests.

use imperator_analysis::{HumanMove, Played, Quality, Report, Step};
use imperator_core::Game;
use imperator_maia::{Prediction, Value};
use imperator_stockfish::{Line, Score};
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Move, Position};

pub fn game(moves: &str) -> Game {
    play(Game::default(), moves)
}

pub fn play(mut game: Game, moves: &str) -> Game {
    for m in moves.split_whitespace() {
        game.play_uci(m).unwrap();
    }
    game
}

/// A line from a position, with the moves in UCI notation.
pub fn line(fen: &str, moves: &str, score: Score) -> (Chess, Line) {
    let start = Game::from_fen(fen).unwrap();
    let position = start.position().clone();
    let moves = play(start, moves).moves().to_vec();
    let line = Line {
        score,
        depth: 10,
        moves,
    };
    (position, line)
}

/// Humans who play some moves with some probability, and each other move
/// with no probability.
pub fn people(position: &Chess, shares: &[(&str, f32)]) -> Prediction {
    let find = |text: &str| -> Move {
        let uci: UciMove = text.parse().unwrap();
        uci.to_move(position).unwrap()
    };
    let mut moves: Vec<(Move, f32)> = shares.iter().map(|(m, p)| (find(m), *p)).collect();
    for m in position.legal_moves() {
        if moves.iter().all(|(other, _)| *other != m) {
            moves.push((m, 0.0));
        }
    }
    moves.sort_by(|a, b| b.1.total_cmp(&a.1));
    Prediction {
        moves,
        value: Value {
            loss: 0.3,
            draw: 0.4,
            win: 0.3,
        },
    }
}

/// A step with a cost. The best line is one move, and so is the line of the
/// game.
pub fn step(game: &Game, ply: usize, best: &str, white: [i32; 2]) -> Step {
    let now = game.at(ply);
    let position = now.position();
    let turn = position.turn();
    let score = |white: i32| {
        let score = Score::Centipawns(white);
        turn.fold_wb(score, score.flip())
    };
    let found: UciMove = best.parse().unwrap();
    let best = Line {
        score: score(white[0]),
        depth: 10,
        moves: vec![found.to_move(position).unwrap()],
    };
    let played = game.moves().get(ply).map(|&m| Line {
        score: score(white[1]),
        depth: 10,
        moves: vec![m],
    });
    let name = |m: Move| m.to_uci(CastlingMode::Standard).to_string();
    let human = |m: Move| HumanMove {
        san: name(m),
        probability: 0.5,
    };
    let loss = (best.score.expectation() - score(white[1]).expectation()).max(0.0);
    let report = Report {
        number: position.fullmoves().get(),
        side: turn.fold_wb("white", "black"),
        elo: 1500,
        humans: vec![human(best.moves[0])],
        evaluation: Score::Centipawns(white[0]),
        best: vec![name(best.moves[0])],
        played: played.as_ref().map(|line| Played {
            play: human(line.moves[0]),
            loss,
            quality: Quality::of(loss),
        }),
        trap: None,
    };
    Step {
        ply,
        report,
        humans: people(position, &[(&name(best.moves[0]), 0.5)]),
        stronger: None,
        best,
        played,
        alternatives: Vec::new(),
    }
}
