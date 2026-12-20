//! Measures the time of an analysis with the true models.
//!
//! Run it alone and with `--release --ignored --nocapture`.

use std::path::Path;
use std::time::{Duration, Instant};

use imperator_analysis::{Cancel, Options, Request, stream};
use imperator_core::pgn::Records;
use imperator_core::{Game, files};
use imperator_maia::{Maia, Provider};
use imperator_stockfish::{Options as Engine, Stockfish};

/// The first 40 moves of Kasparov against Topalov, Wijk aan Zee 1999.
const GAME: &str = "1. e4 d6 2. d4 Nf6 3. Nc3 g6 4. Be3 Bg7 5. Qd2 c6 6. f3 b5 7. Nge2 Nbd7 \
    8. Bh6 Bxh6 9. Qxh6 Bb7 10. a3 e5 11. O-O-O Qe7 12. Kb1 a6 13. Nc1 O-O-O 14. Nb3 exd4 \
    15. Rxd4 c5 16. Rd1 Nb6 17. g3 Kb8 18. Na5 Ba8 19. Bh3 d5 20. Qf4+ Ka7 21. Rhe1 d4 \
    22. Nd5 Nbxd5 23. exd5 Qd6 24. Rxd4 cxd4 25. Re7+ Kb6 26. Qxd4+ Kxa5 27. b4+ Ka4 \
    28. Qc3 Qxd5 29. Ra7 Bb7 30. Rxb7 Qc4 31. Qxf6 Kxa3 32. Qxa6+ Kxb4 33. c3+ Kxc3 \
    34. Qa1+ Kd2 35. Qb2+ Kd1 36. Bf1 Rd2 37. Rd7 Rxd7 38. Bxc4 bxc4 39. Qxh8 Rd3 \
    40. Qa8 c3 *";

#[test]
#[ignore = "needs the models and a computer that does nothing else"]
fn a_game_of_40_moves_streams_in_the_budget() {
    let models = match std::env::var_os(files::VARIABLE) {
        Some(models) => models.into(),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models"),
    };
    let mut maia = Maia::from_folder(&models, Provider::Auto).unwrap();
    let program = models.join("stockfish/stockfish");
    let mut stockfish = Stockfish::start(&program, Engine::default()).unwrap();
    let game: Game = Records::new(GAME.as_bytes()).next().unwrap().unwrap().game;
    assert_eq!(game.moves().len(), 80);
    let request = Request {
        stronger: Some(200),
        alternatives: Some(200_000),
        ..Request::new(Options {
            white: 1500,
            black: 1500,
            nodes: 50_000,
        })
    };
    let start = Instant::now();
    let mut first = None;
    let mut count = 0;
    stream(
        &mut maia,
        &mut stockfish,
        &game,
        &request,
        &Cancel::default(),
        |_| {
            first.get_or_insert(start.elapsed());
            count += 1;
        },
    )
    .unwrap();
    let (first, all) = (first.unwrap(), start.elapsed());
    println!("{count} positions, the first after {first:?}, all after {all:?}");
    assert!(first < Duration::from_millis(500));
    assert!(all < Duration::from_secs(5));
}
