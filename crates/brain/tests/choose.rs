//! Plays with the real models. Get them with `scripts/fetch_models.py`.

use imperator_brain::{Brain, Calibration, Config, Level, Player, Style};
use imperator_core::{Elo, Game, files};
use imperator_stockfish::Options;
use shakmaty::{CastlingMode, Move};

/// A brain where each rating has the same style.
fn brain(sf_weight: f32, blunder_rate: f32) -> Brain {
    let style = Style {
        temperature: 1.0,
        sf_weight,
        blunder_rate,
    };
    let config = Config {
        options: Options {
            threads: 1,
            hash: 16,
        },
        nodes: 20_000,
        calibration: Calibration::new(vec![Level { elo: 1000, style }]).unwrap(),
        ..Config::default()
    };
    Brain::load(&files::models(), config).unwrap()
}

fn uci(m: Move) -> String {
    m.to_uci(CastlingMode::Standard).to_string()
}

#[test]
#[ignore = "needs the models"]
fn a_game_at_each_tier_has_only_legal_moves() {
    for (elo, weight, blunders) in [(400, 0.0, 0.2), (2300, 5.0, 0.0), (2900, 50.0, 0.0)] {
        let mut brain = brain(weight, blunders);
        brain.set_seed(elo as u64);
        let mut game = Game::default();
        while game.outcome().is_none() && game.moves().len() < 60 {
            let choice = brain
                .choose(&game, Player::new(Elo::nearest(elo)), None)
                .unwrap();
            assert_eq!(
                choice.lines.is_empty(),
                weight == 0.0 || choice.prediction.moves.len() == 1
            );
            game.play(choice.play).unwrap();
        }
    }
}

#[test]
#[ignore = "needs the models"]
fn a_strong_level_finds_the_mate() {
    let game = Game::from_fen("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1").unwrap();
    let player = Player::new(Elo::MAX);
    let choice = brain(500.0, 0.0).choose(&game, player, None).unwrap();
    assert_eq!(uci(choice.play), "d1d8");
}

#[test]
#[ignore = "needs the models"]
fn the_same_seed_gives_the_same_game() {
    let play = |seed| {
        let mut brain = brain(0.0, 0.0);
        brain.set_seed(seed);
        let mut game = Game::default();
        for _ in 0..12 {
            let player = Player::new(Elo::nearest(1200));
            let choice = brain.choose(&game, player, None).unwrap();
            game.play(choice.play).unwrap();
        }
        game.moves().to_vec()
    };
    assert_eq!(play(1), play(1));
    assert_ne!(play(1), play(2));
}
