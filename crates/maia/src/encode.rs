//! Converts positions to the input of Maia-3, and moves to its output.
//!
//! Maia-3 always sees the board from the side to move. If Black moves, the
//! board is turned and the colors change.

use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Role, Square};

pub const SQUARES: usize = 64;
/// The six roles of the side to move, then the six roles of the opponent.
pub const CHANNELS: usize = 12;
/// The number of positions that the network sees.
pub const HISTORY: usize = 8;
/// Each pair of squares, then the 4 promotions for each pair of files.
pub const MOVES: usize = 64 * 64 + 8 * 8 * 4;

/// The square as the side to move sees it.
fn relative(square: Square, turn: Color) -> usize {
    turn.fold_wb(square, square.flip_vertical()).to_usize()
}

/// Writes one position. The channels of a square start at `offset`, and the
/// next square starts after `stride` numbers.
fn write(position: &Chess, out: &mut [f32], offset: usize, stride: usize) {
    let turn = position.turn();
    for (square, piece) in position.board() {
        let role = u32::from(piece.role) as usize - 1;
        let side = if piece.color == turn { 0 } else { 6 };
        out[relative(square, turn) * stride + offset + side + role] = 1.0;
    }
}

/// The `tokens` input: 64 squares with 12 channels.
pub fn tokens(position: &Chess) -> Vec<f32> {
    let mut out = vec![0.0; SQUARES * CHANNELS];
    write(position, &mut out, 0, CHANNELS);
    out
}

/// The `history` input: 64 squares with 8 positions of 12 channels.
///
/// The oldest position is first. A short game repeats its first position.
pub fn history(positions: &[Chess]) -> Vec<f32> {
    let positions = recent(positions);
    let stride = HISTORY * CHANNELS;
    let mut out = vec![0.0; SQUARES * stride];
    for slot in 0..HISTORY {
        let index = (slot + positions.len()).saturating_sub(HISTORY);
        write(&positions[index], &mut out, slot * CHANNELS, stride);
    }
    out
}

/// The positions that the network can see.
pub fn recent(positions: &[Chess]) -> &[Chess] {
    &positions[positions.len().saturating_sub(HISTORY)..]
}

/// The index of a move in the output of the network.
pub fn move_index(m: Move, turn: Color) -> usize {
    let UciMove::Normal {
        from,
        to,
        promotion,
    } = UciMove::from_standard(m)
    else {
        unreachable!("standard chess has only normal moves")
    };
    match promotion {
        None => relative(from, turn) * 64 + relative(to, turn),
        Some(role) => {
            let piece = match role {
                Role::Queen => 0,
                Role::Rook => 1,
                Role::Bishop => 2,
                _ => 3,
            };
            64 * 64 + from.file().to_usize() * 32 + to.file().to_usize() * 4 + piece
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use imperator_core::Game;

    fn index(fen: &str, uci: &str) -> usize {
        let mut game = Game::from_fen(fen).unwrap();
        let turn = game.position().turn();
        move_index(game.play_uci(uci).unwrap(), turn)
    }

    #[test]
    fn each_piece_sets_one_channel() {
        let tokens = tokens(&Chess::default());
        assert_eq!(tokens.iter().sum::<f32>(), 32.0);
        // The white king on e1, and the black king on e8.
        assert_eq!(tokens[4 * CHANNELS + 5], 1.0);
        assert_eq!(tokens[60 * CHANNELS + 11], 1.0);
    }

    #[test]
    fn black_sees_the_board_from_its_side() {
        let white = Game::from_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1").unwrap();
        let black = Game::from_fen("4k3/4p3/8/8/8/8/8/4K3 b - - 0 1").unwrap();
        assert_eq!(tokens(white.position()), tokens(black.position()));
    }

    #[test]
    fn the_history_ends_with_the_position_now() {
        let mut game = Game::default();
        game.play_uci("e2e4").unwrap();
        let all = history(game.positions());
        let slot = |slot: usize| -> Vec<f32> {
            (0..SQUARES)
                .flat_map(|square| {
                    let start = square * HISTORY * CHANNELS + slot * CHANNELS;
                    all[start..start + CHANNELS].to_vec()
                })
                .collect()
        };
        assert_eq!(slot(7), tokens(&game.positions()[1]));
        for padded in 0..7 {
            assert_eq!(slot(padded), tokens(&game.positions()[0]));
        }
    }

    #[test]
    fn a_move_index_is_relative_to_the_side_to_move() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(index(start, "e2e4"), 12 * 64 + 28);
        let black = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq - 0 1";
        assert_eq!(index(black, "e7e5"), 12 * 64 + 28);
    }

    #[test]
    fn castling_is_a_move_of_the_king_by_two_squares() {
        let fen = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
        assert_eq!(index(fen, "e1g1"), 4 * 64 + 6);
        assert_eq!(index(fen, "e1c1"), 4 * 64 + 2);
    }

    #[test]
    fn a_promotion_has_its_own_index() {
        let fen = "1n5k/P7/8/8/8/8/8/K7 w - - 0 1";
        assert_eq!(index(fen, "a7a8q"), 4096);
        assert_eq!(index(fen, "a7b8n"), 4096 + 4 + 3);
        let black = "k7/8/8/8/8/8/7p/K7 b - - 0 1";
        assert_eq!(index(black, "h2h1r"), 4096 + 7 * 32 + 7 * 4 + 1);
        assert_eq!(index(black, "h2h1n"), MOVES - 1);
    }
}
