//! The properties of a move that one person likes more than a different one.
//!
//! The program measures these properties in the games of humans, and a
//! personality leans on them. The two uses must have the same code.

use shakmaty::{Chess, Color, Move, Position, Role, Square};

use crate::taste::{attacks, trades};

/// The number of the habits.
pub const HABITS: usize = 16;

/// The names of the habits, in the order of [`habits`].
pub const NAMES: [&str; HABITS] = [
    "attack", "trade", "capture", "check", "pawn", "knight", "bishop", "rook", "queen", "king",
    "castle", "forward", "center", "kingside", "risk", "long",
];

/// How much a move has of each habit. The values are from -1 to 2.
pub fn habits(position: &Chess, play: Move) -> [f32; HABITS] {
    let side = position.turn();
    let yes = |fact: bool| f32::from(u8::from(fact));
    let role = |role: Role| yes(play.role() == role && !play.is_castle());
    let to = play.to();
    let from = play.from().unwrap_or(to);
    let check = position
        .clone()
        .play(play)
        .is_ok_and(|after| after.is_check());
    let ahead = (rank(side, to) - rank(side, from)).signum();
    [
        attacks(position, play),
        trades(position, play),
        yes(play.is_capture()),
        yes(check),
        role(Role::Pawn),
        role(Role::Knight),
        role(Role::Bishop),
        role(Role::Rook),
        role(Role::Queen),
        role(Role::King),
        yes(play.is_castle()),
        if play.role() == Role::Pawn || play.is_castle() {
            0.0
        } else {
            ahead
        },
        center(to) - center(from),
        if play.is_castle() {
            0.0
        } else {
            (f32::from(u8::from(to.file())) - 3.5) / 3.5
        },
        yes(risks(position, play)),
        yes(!play.is_castle() && from.distance(to) >= 4),
    ]
}

/// The rank from the view of one side, from 0 to 7.
fn rank(side: Color, square: Square) -> f32 {
    let rank = f32::from(u8::from(square.rank()));
    side.fold_wb(rank, 7.0 - rank)
}

/// 1 on the four squares in the center, and 0 on the edge of the board.
fn center(square: Square) -> f32 {
    let far = |value: u8| (f32::from(value) - 3.5).abs();
    let edge = far(square.file().into()).max(far(square.rank().into()));
    (3.5 - edge) / 3.0
}

/// True if a piece goes to a square where a pawn or a smaller piece can take
/// it, or where nothing protects it.
fn risks(position: &Chess, play: Move) -> bool {
    let value = |role: Role| match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 10,
    };
    if matches!(play.role(), Role::King | Role::Pawn) || play.is_castle() {
        return false;
    }
    let side = position.turn();
    let own = value(play.role());
    if play.capture().is_some_and(|taken| value(taken) >= own) {
        return false;
    }
    let Ok(after) = position.clone().play(play) else {
        return false;
    };
    let (board, to) = (after.board(), play.to());
    let takers = board.attacks_to(to, !side, board.occupied());
    if takers.is_empty() {
        return false;
    }
    let smaller = takers
        .into_iter()
        .filter_map(|square| board.role_at(square))
        .any(|role| value(role) < own);
    smaller || board.attacks_to(to, side, board.occupied()).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use imperator_core::Game;

    /// The value of one habit for one move.
    fn habit(name: &str, fen: &str, text: &str) -> f32 {
        let game = Game::from_fen(fen).unwrap();
        let play = game.clone().play_uci(text).unwrap();
        let index = NAMES.iter().position(|other| *other == name).unwrap();
        habits(game.position(), play)[index]
    }

    const QUIET: &str = "r1bq1rk1/pppp1ppp/2n2n2/4p3/4P3/3B1N2/PPPP1PPP/RNBQK2R w KQ - 0 1";
    const BLACK: &str = "r1bqkb1r/pppp1ppp/2n2n2/4p3/4P3/3B1N2/PPPP1PPP/RNBQ1RK1 b kq - 0 1";

    #[test]
    fn a_castle_is_not_a_move_of_the_king_or_the_rook() {
        assert_eq!(habit("castle", QUIET, "e1g1"), 1.0);
        assert_eq!(habit("king", QUIET, "e1g1"), 0.0);
        assert_eq!(habit("rook", QUIET, "e1g1"), 0.0);
        assert_eq!(habit("king", QUIET, "e1e2"), 1.0);
        assert_eq!(habit("rook", QUIET, "h1g1"), 1.0);
    }

    #[test]
    fn forward_is_from_the_view_of_the_side() {
        assert_eq!(habit("forward", QUIET, "f3g5"), 1.0);
        assert_eq!(habit("forward", QUIET, "f3g1"), -1.0);
        assert_eq!(habit("forward", BLACK, "f6g4"), 1.0);
        assert_eq!(habit("forward", BLACK, "f6g8"), -1.0);
    }

    #[test]
    fn a_piece_on_a_square_of_a_pawn_is_a_risk() {
        // The pawn on d4 can take a knight on c3, but not one on a3.
        let fen = "4k3/8/8/8/3p4/8/8/1N2K3 w - - 0 1";
        assert_eq!(habit("risk", fen, "b1c3"), 1.0);
        assert_eq!(habit("risk", fen, "b1a3"), 0.0);
        // Nothing protects the queen, but no piece attacks it.
        assert_eq!(habit("risk", QUIET, "d1e2"), 0.0);
        // The bishop takes a piece with the same value.
        let fen = "4k3/3p4/2n5/1B6/8/8/8/4K3 w - - 0 1";
        assert_eq!(habit("risk", fen, "b5c6"), 0.0);
    }

    #[test]
    fn the_center_and_the_two_wings_have_a_sign() {
        assert!(habit("center", QUIET, "b1c3") > 0.0);
        assert!(habit("center", QUIET, "b1a3") <= 0.0);
        assert!(habit("kingside", QUIET, "h2h3") > 0.9);
        assert!(habit("kingside", QUIET, "a2a3") < -0.9);
    }

    #[test]
    fn a_long_move_crosses_half_of_the_board() {
        let fen = "4k3/8/8/8/8/8/8/B3K3 w - - 0 1";
        assert_eq!(habit("long", fen, "a1e5"), 1.0);
        assert_eq!(habit("long", fen, "a1d4"), 0.0);
    }
}
