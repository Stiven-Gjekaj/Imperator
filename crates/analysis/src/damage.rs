//! Says in words what an error costs.

use std::fmt;

use imperator_stockfish::{Line, Score};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Move, Position, Role};

/// What a move costs, compared with the best move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Damage {
    AllowsMate,
    MissesMate,
    /// The move loses material.
    Loses(Material),
    /// The move loses nothing, but the best move wins material.
    Misses(Material),
    /// The material stays, but the position becomes worse.
    Position,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    Queen,
    Rook,
    Piece,
    Exchange,
    Pawn,
}

impl fmt::Display for Damage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Damage::AllowsMate => f.write_str("allows a checkmate"),
            Damage::MissesMate => f.write_str("misses a checkmate"),
            Damage::Loses(material) => write!(f, "loses {material}"),
            Damage::Misses(material) => write!(f, "misses the win of {material}"),
            Damage::Position => f.write_str("makes the position worse"),
        }
    }
}

impl fmt::Display for Material {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Material::Queen => "a queen",
            Material::Rook => "a rook",
            Material::Piece => "a piece",
            Material::Exchange => "a rook for a minor piece",
            Material::Pawn => "a pawn",
        })
    }
}

/// The number of moves of a line that count. After them, a line is often
/// only the first idea of the search.
const DEPTH: usize = 8;

impl Damage {
    pub fn of(position: &Chess, best: &Line, error: &Line) -> Damage {
        let mate = |score: Score, wins: bool| match score {
            Score::Mate(moves) => (moves > 0) == wins,
            Score::Centipawns(_) => false,
        };
        if mate(error.score, false) && !mate(best.score, false) {
            return Damage::AllowsMate;
        }
        if mate(best.score, true) && !mate(error.score, true) {
            return Damage::MissesMate;
        }
        let side = position.turn();
        let (best_gain, best_board) = gain(position, &best.moves);
        let (error_gain, error_board) = gain(position, &error.moves);
        let rooks = |board: &Chess| board.board().material_side(side).rook;
        let material = match best_gain - error_gain {
            8.. => Material::Queen,
            5..8 => Material::Rook,
            2 if rooks(&error_board) < rooks(&best_board) => Material::Exchange,
            2..5 => Material::Piece,
            1 => Material::Pawn,
            _ => return Damage::Position,
        };
        if error_gain < 0 {
            Damage::Loses(material)
        } else {
            Damage::Misses(material)
        }
    }
}

/// The usual value of a piece in pawns. A king has no value.
pub fn value(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 0,
    }
}

fn material(position: &Chess, side: Color) -> i32 {
    let count = |color| {
        let pieces = position.board().material_side(color);
        let values = Role::ALL.map(|role| i32::from(*pieces.get(role)) * value(role));
        values.iter().sum::<i32>()
    };
    count(side) - count(side.other())
}

/// The material that the side to move gets in a line, and the position there.
/// The line stops after a move with no capture after it, so it does not stop
/// in an exchange.
pub fn gain(position: &Chess, moves: &[Move]) -> (i32, Chess) {
    let side = position.turn();
    let mut board = position.clone();
    let mut end = position.clone();
    for (index, &m) in moves.iter().take(DEPTH).enumerate() {
        board.play_unchecked(m);
        if moves.get(index + 1).is_none_or(|next| !next.is_capture()) {
            end = board.clone();
        }
    }
    (material(&end, side) - material(position, side), end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use imperator_core::Game;

    /// A line from the moves in UCI notation.
    fn line(fen: &str, moves: &str, score: Score) -> (Chess, Line) {
        let mut game = Game::from_fen(fen).unwrap();
        let start = game.position().clone();
        for m in moves.split_whitespace() {
            game.play_uci(m).unwrap();
        }
        let moves = game.moves().to_vec();
        let line = Line {
            score,
            depth: 10,
            moves,
        };
        (start, line)
    }

    /// The white knight can take a pawn that the black pawn on d6 protects.
    const FEN: &str = "4k3/8/3p4/4p3/8/5N2/8/4K3 w - - 0 1";

    #[test]
    fn a_protected_pawn_costs_a_piece() {
        let (start, best) = line(FEN, "e1e2 e8e7", Score::Centipawns(100));
        let (_, error) = line(FEN, "f3e5 d6e5 e1e2", Score::Centipawns(-300));
        // The knight is worth 3, and the pawn gives 1 back.
        assert_eq!(gain(&start, &error.moves).0, -2);
        assert_eq!(
            Damage::of(&start, &best, &error),
            Damage::Loses(Material::Piece)
        );
    }

    #[test]
    fn a_rook_for_a_bishop_is_the_exchange() {
        let fen = "4k3/8/3p4/4b3/8/4R3/8/4K3 w - - 0 1";
        let (start, best) = line(fen, "e1e2 e8e7", Score::Centipawns(100));
        let (_, error) = line(fen, "e3e5 d6e5 e1e2", Score::Centipawns(-300));
        assert_eq!(
            Damage::of(&start, &best, &error),
            Damage::Loses(Material::Exchange)
        );
    }

    #[test]
    fn a_move_that_takes_nothing_misses_the_piece() {
        let fen = "4k3/8/8/4b3/8/5N2/8/4K3 w - - 0 1";
        let (start, best) = line(fen, "f3e5 e8e7", Score::Centipawns(300));
        let (_, error) = line(fen, "e1e2 e8e7", Score::Centipawns(0));
        let damage = Damage::of(&start, &best, &error);
        assert_eq!(damage, Damage::Misses(Material::Piece));
        assert_eq!(damage.to_string(), "misses the win of a piece");
    }

    #[test]
    fn a_mate_is_more_important_than_the_material() {
        let (start, best) = line(FEN, "e1e2", Score::Centipawns(0));
        let (_, error) = line(FEN, "f3e5 d6e5", Score::Mate(-3));
        assert_eq!(Damage::of(&start, &best, &error), Damage::AllowsMate);
        let (_, best) = line(FEN, "e1e2", Score::Mate(2));
        let (_, error) = line(FEN, "f3g1", Score::Centipawns(0));
        assert_eq!(Damage::of(&start, &best, &error), Damage::MissesMate);
    }
}
