//! Compares the ONNX models with the original PyTorch model.
//!
//! `scripts/make_golden.py` writes the golden data. The tests need the models
//! of `scripts/fetch_models.py`, so run them with `--ignored`.

use std::path::Path;

use imperator_core::{Game, files};
use imperator_maia::{Maia, Provider};
use serde::Deserialize;
use shakmaty::CastlingMode;

#[derive(Deserialize)]
struct Case {
    fen: String,
    moves: String,
    elo: [u16; 2],
    plain: Expected,
    history: Expected,
}

#[derive(Deserialize)]
struct Expected {
    top: Vec<(String, f32)>,
    value: [f32; 3],
}

fn replay(case: &Case) -> Game {
    let mut game = Game::from_fen(&case.fen).unwrap();
    for m in case.moves.split_whitespace() {
        game.play_uci(m).unwrap();
    }
    game
}

fn compare(size: &str, kind: &str) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let golden = folder.join(format!("tests/golden/maia3-{size}.jsonl"));
    let model = match std::env::var_os(files::VARIABLE) {
        Some(models) => models.into(),
        None => folder.join("../../models"),
    }
    .join(format!("maia3-{size}.{kind}.onnx"));
    let mut maia = Maia::from_file(&model, Provider::Auto).unwrap();

    let text = std::fs::read_to_string(golden).unwrap();
    let (mut count, mut same, mut worst) = (0, 0, 0f32);
    let cases: Vec<Case> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let games: Vec<Game> = cases.iter().map(replay).collect();
    let requests: Vec<_> = cases
        .iter()
        .zip(&games)
        .map(|(case, game)| (game.positions(), case.elo[0], case.elo[1]))
        .collect();
    let predictions = maia.predict_all(&requests).unwrap();
    assert_eq!(predictions.len(), cases.len());
    for (case, actual) in cases.iter().zip(predictions) {
        let expected = if kind.ends_with("history") {
            &case.history
        } else {
            &case.plain
        };
        let probability = |text: &str| {
            let found = actual
                .moves
                .iter()
                .find(|(m, _)| m.to_uci(CastlingMode::Standard).to_string() == text);
            found.unwrap_or_else(|| panic!("{text} is not legal")).1
        };
        count += 1;
        let best = actual.moves[0].0.to_uci(CastlingMode::Standard).to_string();
        same += usize::from(best == expected.top[0].0);
        for (m, p) in &expected.top {
            worst = worst.max((probability(m) - p).abs());
        }
        let value = [actual.value.loss, actual.value.draw, actual.value.win];
        for (a, b) in value.iter().zip(expected.value) {
            worst = worst.max((a - b).abs());
        }
    }
    println!("{size} {kind}: {same} of {count} agree, the largest error is {worst}");
    assert!(count >= 1000);
    assert!(same * 100 >= count * 99, "{same} of {count} agree");
    assert!(worst < 0.01, "the largest error is {worst}");
}

#[test]
#[ignore = "needs the models"]
fn the_5m_fp32_model_agrees() {
    compare("5m", "fp32");
}

#[test]
#[ignore = "needs the models"]
fn the_5m_fp16_model_agrees() {
    compare("5m", "fp16");
}

#[test]
#[ignore = "needs the models"]
fn the_79m_fp32_model_agrees() {
    compare("79m", "fp32");
}

#[test]
#[ignore = "needs the models"]
fn the_79m_fp16_model_agrees() {
    compare("79m", "fp16");
}

#[test]
#[ignore = "needs the models"]
fn the_79m_model_with_history_agrees() {
    compare("79m", "fp16.history");
}

/// `scripts/make_fp32.py` makes this model.
#[test]
#[ignore = "needs the models"]
fn the_79m_fp32_model_with_history_agrees() {
    compare("79m", "fp32.history");
}
