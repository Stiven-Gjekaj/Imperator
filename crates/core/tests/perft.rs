//! Counts the moves from standard positions. The numbers come from
//! https://www.chessprogramming.org/Perft_Results.

use imperator_core::Game;
use shakmaty::perft;

#[test]
fn the_number_of_moves_is_correct() {
    let cases = [
        (
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            4,
            197_281,
        ),
        (
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            3,
            97_862,
        ),
        ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 4, 43_238),
        (
            "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
            3,
            9_467,
        ),
    ];
    for (fen, depth, count) in cases {
        let game = Game::from_fen(fen).unwrap();
        assert_eq!(perft(game.position(), depth), count, "{fen}");
    }
}
