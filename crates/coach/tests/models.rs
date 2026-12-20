//! Tests with Maia-3 and Stockfish.
//!
//! Run them one after the other, with
//! `--release --ignored --nocapture --test-threads 1`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use imperator_coach::endgame::{ENDGAMES, Goal};
use imperator_coach::opening::{Judgement, Opening, Practice};
use imperator_coach::{Cancel, Quality, Review, Reviewer, Setup, Side, guess, puzzle, speech};
use imperator_core::files;
use imperator_core::pgn::{Record, Records};
use imperator_maia::{Maia, Provider};
use imperator_stockfish::{Limit, Options, Stockfish};

/// The first 40 moves of Kasparov against Topalov, Wijk aan Zee 1999.
const LONG: &str = "1. e4 d6 2. d4 Nf6 3. Nc3 g6 4. Be3 Bg7 5. Qd2 c6 6. f3 b5 7. Nge2 Nbd7 \
    8. Bh6 Bxh6 9. Qxh6 Bb7 10. a3 e5 11. O-O-O Qe7 12. Kb1 a6 13. Nc1 O-O-O 14. Nb3 exd4 \
    15. Rxd4 c5 16. Rd1 Nb6 17. g3 Kb8 18. Na5 Ba8 19. Bh3 d5 20. Qf4+ Ka7 21. Rhe1 d4 \
    22. Nd5 Nbxd5 23. exd5 Qd6 24. Rxd4 cxd4 25. Re7+ Kb6 26. Qxd4+ Kxa5 27. b4+ Ka4 \
    28. Qc3 Qxd5 29. Ra7 Bb7 30. Rxb7 Qc4 31. Qxf6 Kxa3 32. Qxa6+ Kxb4 33. c3+ Kxc3 \
    34. Qa1+ Kd2 35. Qb2+ Kd1 36. Bf1 Rd2 37. Rd7 Rxd7 38. Bxc4 bxc4 39. Qxh8 Rd3 \
    40. Qa8 c3 *";

/// Black permits the mate of Légal.
const SHORT: &str = "1. e4 e5 2. Nf3 d6 3. Bc4 Bg4 4. Nc3 g6 5. Nxe5 Bxd1 6. Bxf7+ Ke7 7. Nd5# 1-0";

fn folder() -> PathBuf {
    match std::env::var_os(files::VARIABLE) {
        Some(models) => models.into(),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../models"),
    }
}

fn maia() -> Maia {
    Maia::from_folder(&folder(), Provider::Auto).unwrap()
}

fn stockfish() -> Stockfish {
    Stockfish::start(&folder().join("stockfish/stockfish"), Options::default()).unwrap()
}

fn record(pgn: &str) -> Record {
    Records::new(pgn.as_bytes()).next().unwrap().unwrap()
}

fn review(pgn: &str) -> Review {
    let record = record(pgn);
    let mut reviewer = Reviewer::new(record.game.clone(), Setup::of(&record));
    let cancel = Cancel::default();
    let done = reviewer.run(&mut maia(), &mut stockfish(), &cancel, |_| {});
    assert!(done.unwrap());
    reviewer.finish()
}

#[test]
#[ignore = "needs the models and a computer that does nothing else"]
fn a_review_of_40_moves_stays_in_the_budget() {
    let (mut maia, mut stockfish) = (maia(), stockfish());
    let record = record(LONG);
    let mut reviewer = Reviewer::new(record.game.clone(), Setup::of(&record));
    let cancel = Cancel::default();
    let start = Instant::now();
    let mut first = None;
    reviewer
        .run(&mut maia, &mut stockfish, &cancel, |_| {
            first.get_or_insert(start.elapsed());
        })
        .unwrap();
    let (first, moves) = (first.unwrap(), start.elapsed());
    reviewer.measure(&mut maia, Side::White, &cancel).unwrap();
    let all = start.elapsed();
    let review = reviewer.finish();
    println!("first {first:?}, all moves {moves:?}, with the rating of one side {all:?}");
    assert_eq!((review.moves.len(), review.graph.len()), (80, 81));
    assert!(review.evidence.white.is_some() && review.evidence.black.is_none());
    assert!(first < Duration::from_millis(500));
    assert!(moves < Duration::from_secs(5));
}

#[test]
#[ignore = "needs the models"]
fn the_review_finds_the_blunder_and_its_reason() {
    let review = review(SHORT);
    let blunder = &review.moves[9];
    assert_eq!(blunder.played.san, "Bxd1");
    assert_eq!(blunder.quality, Quality::Blunder);
    assert_eq!(blunder.explanations[0].text, "This permits mate in 2.");
    assert!(review.moments.iter().any(|moment| moment.ply == 9));
    assert_eq!(review.graph.last().unwrap().white, 1.0);
    let puzzles = puzzle::from_review(&review, Side::Black, "legal");
    for puzzle in &puzzles {
        assert!(puzzle::Attempt::new(puzzle).is_ok());
    }
    println!("{}", speech::of_review(&review, Some(Side::Black)));
}

#[test]
#[ignore = "needs the models"]
fn a_cancelled_review_continues() {
    let (mut maia, mut stockfish) = (maia(), stockfish());
    let record = record(SHORT);
    let mut reviewer = Reviewer::new(record.game.clone(), Setup::of(&record));
    let cancel = Cancel::default();
    let done = reviewer.run(&mut maia, &mut stockfish, &cancel, |m| {
        if m.ply == 5 {
            cancel.cancel();
        }
    });
    assert!(!done.unwrap());
    assert_eq!(reviewer.moves().len(), 6);
    let mut plies = Vec::new();
    let done = reviewer.run(&mut maia, &mut stockfish, &Cancel::default(), |m| {
        plies.push(m.ply);
    });
    assert!(done.unwrap());
    assert_eq!(plies, (6..13).collect::<Vec<_>>());
    assert_eq!(reviewer.finish().graph.len(), 14);
}

#[test]
#[ignore = "needs Stockfish"]
fn stockfish_agrees_with_the_goal_of_each_endgame() {
    let mut stockfish = stockfish();
    let mut wrong = Vec::new();
    for endgame in ENDGAMES {
        stockfish.new_game().unwrap();
        let limit = Limit::nodes(6_000_000);
        let line = stockfish
            .analyse(&endgame.game(), 1, limit)
            .unwrap()
            .remove(0);
        println!("{:<18} {:?} {}", endgame.id, endgame.goal, line.score);
        let points = line.score.expectation();
        let agrees = match endgame.goal {
            // This is a score of 5 pawns or more, or a mate.
            Goal::Win => points > 0.863,
            Goal::Draw => (points - 0.5).abs() < 0.05,
        };
        if !agrees {
            wrong.push(endgame.id);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "needs the models"]
fn people_answer_in_the_opening_practice() {
    let mut maia = maia();
    let opening = Opening {
        name: "Italian Game".into(),
        moves: ["e2e4", "e7e5", "g1f3", "b8c6", "f1c4"]
            .map(String::from)
            .to_vec(),
    };
    let mut practice = Practice::new(opening, Side::White, 1200).unwrap();
    for (index, own) in ["e2e4", "g1f3", "f1c4"].iter().enumerate() {
        let people = practice.people(&mut maia).unwrap();
        assert_eq!(practice.play(own, &people).unwrap(), Judgement::Book);
        let people = practice.people(&mut maia).unwrap();
        practice
            .answer(&people, 0.3 * index as f32)
            .unwrap()
            .unwrap();
    }
    assert_eq!(practice.game().moves().len(), 6);
    assert!(practice.is_turn() && practice.book().is_none());
    let questions = guess::questions(&mut maia, &record(LONG).game, 1500, 5, &Cancel::default())
        .unwrap()
        .unwrap();
    assert_eq!(questions.len(), 5);
    let best = questions[0].moves[0].uci.clone();
    assert_eq!(questions[0].answer(&best).unwrap().points, 100);
}
