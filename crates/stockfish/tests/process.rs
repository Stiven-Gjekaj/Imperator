//! Runs the real Stockfish. Get it with `scripts/fetch_models.py`.

use imperator_core::{Game, files};
use imperator_stockfish::{Limit, Options, Score, Stockfish};
use shakmaty::CastlingMode;

fn start() -> Stockfish {
    let options = Options {
        threads: 1,
        hash: 16,
    };
    Stockfish::start(&files::stockfish(), options).unwrap()
}

#[test]
#[ignore = "needs Stockfish"]
fn gives_the_number_of_lines_that_the_caller_asks_for() {
    let mut stockfish = start();
    for count in [4, 1, 3] {
        let lines = stockfish
            .analyse(&Game::default(), count, Limit::nodes(20_000))
            .unwrap();
        assert_eq!(lines.len(), count);
        assert!(lines.is_sorted_by(|a, b| a.score >= b.score));
    }
}

#[test]
#[ignore = "needs Stockfish"]
fn finds_a_mate_in_one() {
    let game = Game::from_fen("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1").unwrap();
    let lines = start().analyse(&game, 2, Limit::nodes(20_000)).unwrap();
    assert_eq!(lines[0].score, Score::Mate(1));
    let best = lines[0].moves[0].to_uci(CastlingMode::Standard);
    assert_eq!(best.to_string(), "d1d8");
}

#[test]
#[ignore = "needs Stockfish"]
fn a_finished_game_has_no_lines() {
    let game = Game::from_fen("3R2k1/5ppp/8/8/8/8/5PPP/6K1 b - - 0 1").unwrap();
    let lines = start().analyse(&game, 2, Limit::nodes(1000)).unwrap();
    assert!(lines.is_empty());
}
