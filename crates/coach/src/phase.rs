//! The opening, the middle, and the end of a game.

use serde::{Deserialize, Serialize};
use shakmaty::{Bitboard, Chess, Color, Position};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Opening,
    Middle,
    End,
}

impl Phase {
    pub const ALL: [Phase; 3] = [Phase::Opening, Phase::Middle, Phase::End];
}

/// The phase of one position. A game never goes back to an earlier phase, so
/// a caller keeps the latest one.
///
/// The limits are the limits of Lichess. Pawns and kings do not count. The
/// opening ends with 10 pieces, or when the pieces left the first rank of one
/// side. The end starts with 6 pieces.
pub fn phase(position: &Chess) -> Phase {
    let board = position.board();
    let pieces = board.occupied() & !board.pawns() & !board.kings();
    let left = |side: Color| {
        let rank = Bitboard::from_rank(side.backrank());
        (board.by_color(side) & rank).count() < 4
    };
    match pieces.count() {
        ..=6 => Phase::End,
        7..=10 => Phase::Middle,
        _ if left(Color::White) || left(Color::Black) => Phase::Middle,
        _ => Phase::Opening,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use imperator_core::Game;

    fn of(fen: &str) -> Phase {
        phase(Game::from_fen(fen).unwrap().position())
    }

    #[test]
    fn the_number_of_pieces_gives_the_phase() {
        assert_eq!(phase(&Chess::default()), Phase::Opening);
        // All pieces are there, and White has three of them on the first rank.
        let developed = "r1bqkbnr/pppppppp/2n5/8/2B1P3/2NQBN2/PPPP1PPP/R3K2R w KQkq - 0 1";
        assert_eq!(of(developed), Phase::Middle);
        assert_eq!(
            of("r2qk2r/pppppppp/8/8/8/8/PPPPPPPP/R2QK2R w - - 0 1"),
            Phase::End
        );
        assert_eq!(
            of("r1bqk2r/pppppppp/8/8/8/8/PPPPPPPP/R1BQK2R w - - 0 1"),
            Phase::Middle
        );
    }
}
