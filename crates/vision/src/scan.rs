//! Finds the game that a board shows, when nobody tells the position.

use image::RgbaImage;
use imperator_core::Game;
use shakmaty::{
    Board, CastlingMode, Chess, Color, Piece, Position, PositionError, Role, Setup, Square,
};

use crate::tracker::moves_to;
use crate::{Grid, Templates, read};

/// What a picture of a board does not show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hint {
    /// The side of the program, if it plays one side only.
    pub side: Option<Color>,
    /// The side that moves next, if the person knows it.
    pub turn: Option<Color>,
}

/// Reads a board one time. Returns the color at the bottom and a game with
/// the position. There is no result if the board is not clear or not legal.
pub fn scan(
    image: &RgbaImage,
    grid: &Grid,
    templates: &Templates,
    hint: Hint,
) -> Option<(Color, Game)> {
    let board = read(image, grid, Color::White, templates).ok()?;
    understand(board, hint)
}

/// Finds a position that does not belong to the game before it. The side at
/// the bottom moves next, if the board does not tell it. There is no result
/// if the change is small, because a player can hold a piece.
pub fn jump(
    image: &RgbaImage,
    grid: &Grid,
    templates: &Templates,
    before: (Color, &Game),
) -> Option<(Color, Game)> {
    let board = read(image, grid, Color::White, templates).ok()?;
    leap(board, before)
}

/// One move changes four squares or fewer.
const LARGE: usize = 5;

fn leap(board: Board, (old, before): (Color, &Game)) -> Option<(Color, Game)> {
    let with = |side| {
        let hint = Hint {
            side: Some(side),
            turn: None,
        };
        understand(board.clone(), hint)
    };
    let (bottom, _) = with(old)?;
    let (bottom, game) = with(bottom)?;
    let now = game.position().board();
    let last = before.position().board();
    let changes = Square::ALL
        .into_iter()
        .filter(|&square| now.piece_at(square) != last.piece_at(square))
        .count();
    (changes >= LARGE || opening(now).is_some()).then_some((bottom, game))
}

/// The game, if the board shows that the other side moved first. A scan can
/// give the first move to the wrong side.
pub fn other_turn(game: &Game, board: &Board) -> Option<Game> {
    if !game.moves().is_empty() {
        return None;
    }
    let mut game = Game::from_position(game.position().clone().swap_turn().ok()?);
    for m in moves_to(&game, board)? {
        game.play(m).ok()?;
    }
    Some(game)
}

/// The board has White at the bottom. A turn of the board gives the other
/// possible position.
fn understand(board: Board, hint: Hint) -> Option<(Color, Game)> {
    let mut turned = board.clone();
    turned.rotate_180();
    // The first moves of a game give an exact answer.
    for (bottom, board) in [(Color::White, &board), (Color::Black, &turned)] {
        if let Some(game) = opening(board)
            && hint.turn.is_none_or(|turn| game.position().turn() == turn)
        {
            return Some((bottom, game));
        }
    }
    let bottom = bottom(&board, &turned, hint.side);
    let board = bottom.fold_wb(board, turned);
    let turn = hint.turn.or(hint.side).unwrap_or(Color::White);
    // A side that gives check cannot move next, so the other side moves.
    let game = position(&board, turn).or_else(|| position(&board, !turn))?;
    Some((bottom, game))
}

/// The game, if the board is zero, one, or two moves after the start.
fn opening(board: &Board) -> Option<Game> {
    let mut game = Game::default();
    if *board != Board::new() {
        for m in moves_to(&game, board)? {
            game.play(m).ok()?;
        }
    }
    Some(game)
}

/// The pawns of the two sides start far from each other. If the pawns do not
/// give a clear answer, the program sits at the bottom.
fn bottom(board: &Board, turned: &Board, side: Option<Color>) -> Color {
    let (white, black) = (steps(board), steps(turned));
    if white * 2 + 6 < black {
        Color::White
    } else if black * 2 + 6 < white {
        Color::Black
    } else {
        side.unwrap_or(Color::White)
    }
}

/// The number of steps that all pawns made.
fn steps(board: &Board) -> u32 {
    let pawns = board.clone().into_iter();
    pawns
        .filter(|(_, piece)| piece.role == Role::Pawn)
        .map(|(square, piece)| {
            let rank = u32::from(square.rank());
            piece.color.fold_wb(rank, 7 - rank).saturating_sub(1)
        })
        .sum()
}

/// A king and a rook on their first squares can castle. The program cannot
/// see that one of them moved before.
fn position(board: &Board, turn: Color) -> Option<Game> {
    let mut setup = Setup::empty();
    setup.board = board.clone();
    setup.turn = turn;
    for (color, king, rooks) in [
        (Color::White, Square::E1, [Square::A1, Square::H1]),
        (Color::Black, Square::E8, [Square::A8, Square::H8]),
    ] {
        let there = |square, role| board.piece_at(square) == Some(Piece { color, role });
        for rook in rooks {
            if there(king, Role::King) && there(rook, Role::Rook) {
                setup.castling_rights.add(rook);
            }
        }
    }
    let position: Chess = setup
        .position(CastlingMode::Standard)
        .or_else(PositionError::ignore_too_much_material)
        .ok()?;
    Some(Game::from_position(position))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The FEN that the program finds in the board of a FEN.
    fn found(fen: &str, bottom: Color, hint: Hint) -> Option<(Color, String)> {
        let mut board: Board = Board::from_ascii_board_fen(fen.as_bytes()).unwrap();
        if bottom == Color::Black {
            board.rotate_180();
        }
        understand(board, hint).map(|(bottom, game)| (bottom, game.fen()))
    }

    const BLACK: Hint = Hint {
        side: Some(Color::Black),
        turn: None,
    };
    const NOBODY: Hint = Hint {
        side: None,
        turn: None,
    };

    #[test]
    fn black_continues_after_the_first_move_of_white() {
        for bottom in [Color::White, Color::Black] {
            for hint in [BLACK, NOBODY] {
                let fen = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR";
                let (seen, fen) = found(fen, bottom, hint).unwrap();
                assert_eq!(seen, bottom);
                assert!(fen.contains(" b KQkq "), "{fen}");
            }
        }
    }

    #[test]
    fn two_first_moves_give_the_turn_to_white() {
        let fen = "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR";
        let (_, fen) = found(fen, Color::White, BLACK).unwrap();
        assert!(fen.contains(" w KQkq "), "{fen}");
    }

    #[test]
    fn a_later_position_gives_the_turn_to_the_program_or_to_the_hint() {
        let fen = "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPP1PPP/R1BQ1RK1";
        for bottom in [Color::White, Color::Black] {
            let (seen, text) = found(fen, bottom, BLACK).unwrap();
            assert_eq!(seen, bottom);
            assert!(text.contains(" b kq "), "{text}");
        }
        let hint = Hint {
            turn: Some(Color::White),
            ..BLACK
        };
        let (_, text) = found(fen, Color::White, hint).unwrap();
        assert!(text.contains(" w kq "), "{text}");
    }

    #[test]
    fn a_side_in_check_moves_next() {
        let fen = "4k3/8/8/8/8/8/4r3/4K3";
        let (_, text) = found(fen, Color::White, BLACK).unwrap();
        assert!(text.contains(" w - "), "{text}");
    }

    #[test]
    fn the_program_sits_at_the_bottom_if_the_pawns_do_not_tell() {
        let fen = "8/4P3/8/2k5/8/8/8/4K3";
        for (side, bottom) in [(Color::White, Color::White), (Color::Black, Color::Black)] {
            let hint = Hint {
                side: Some(side),
                turn: None,
            };
            assert_eq!(found(fen, bottom, hint).unwrap().0, bottom);
        }
    }

    /// The answer for a new board after a game with White at the bottom.
    fn after(old: &str, new: &str, bottom: Color) -> Option<(Color, String)> {
        let mut board = Board::from_ascii_board_fen(new.as_bytes()).unwrap();
        if bottom == Color::Black {
            board.rotate_180();
        }
        let old = Game::from_fen(old).unwrap();
        leap(board, (Color::White, &old)).map(|(bottom, game)| (bottom, game.fen()))
    }

    const MIDDLE: &str = "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPP1PPP/R1BQ1RK1 b kq - 0 5";

    #[test]
    fn a_different_position_gives_the_turn_to_the_bottom() {
        let new = "4k3/ppp2ppp/8/3r4/8/2N5/PPP2PPP/4K3";
        for (bottom, turn) in [(Color::White, " w "), (Color::Black, " b ")] {
            let (seen, fen) = after(MIDDLE, new, bottom).unwrap();
            assert_eq!(seen, bottom);
            assert!(fen.contains(turn), "{fen}");
        }
    }

    #[test]
    fn a_new_game_can_have_its_first_move() {
        let old = "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1";
        let new = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR";
        let (seen, fen) = after(old, new, Color::Black).unwrap();
        assert_eq!(seen, Color::Black);
        assert!(fen.contains(" b KQkq "), "{fen}");
    }

    #[test]
    fn a_piece_in_the_hand_is_not_a_new_position() {
        let new = "r1bqk2r/pppp1ppp/2n2n2/2b1p3/4P3/2N2N2/PPPP1PPP/R1BQ1RK1";
        assert_eq!(after(MIDDLE, new, Color::White), None);
    }

    #[test]
    fn a_move_of_the_other_side_corrects_the_turn() {
        let game = Game::from_fen("4k3/ppp5/8/8/8/8/PPP5/4K3 w - - 0 1").unwrap();
        let board = Board::from_ascii_board_fen(b"3k4/ppp5/8/8/8/8/PPP5/4K3").unwrap();
        let game = other_turn(&game, &board).unwrap();
        assert_eq!(game.moves().len(), 1);
        assert_eq!(game.position().turn(), Color::White);
        assert!(other_turn(&game, &Board::new()).is_none());
    }

    #[test]
    fn a_board_that_is_not_legal_gives_no_game() {
        assert_eq!(found("8/8/8/8/8/8/8/8", Color::White, BLACK), None);
        assert_eq!(found("8/8/8/8/8/8/8/4K3", Color::White, BLACK), None);
    }
}
