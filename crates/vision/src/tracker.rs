//! Follows the game on a board.

use image::RgbaImage;
use imperator_core::Game;
use shakmaty::{Board, Color, Move, Position, Square};

use crate::patch::{Patch, patches};
use crate::{Grid, Templates};

/// What the last picture shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    /// The position is the position of the game.
    Same,
    /// The picture is not equal to the picture before it. A piece moves.
    Moving,
    /// The players made these moves. The game has them now.
    Played(Vec<Move>),
    /// The board shows the first position again.
    NewGame,
    /// No legal move gives this position. A player can have a piece in the
    /// hand, or something covers the board.
    Unclear,
}

/// A board on the screen, and the game on it.
pub struct Tracker {
    templates: Templates,
    grid: Grid,
    bottom: Color,
    game: Game,
    last: Option<RgbaImage>,
    /// The answer for the last picture, if the program read it.
    answer: Option<Seen>,
    /// The patches of the last position that the program read.
    patches: Vec<Patch>,
    board: Board,
}

impl Tracker {
    /// Starts to follow a game. The grid is the place of the board in the
    /// pictures for [`Tracker::see`].
    pub fn new(templates: Templates, grid: Grid, bottom: Color, game: Game) -> Tracker {
        Tracker {
            templates,
            grid,
            bottom,
            game,
            last: None,
            answer: None,
            patches: Vec::new(),
            board: Board::empty(),
        }
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn bottom(&self) -> Color {
        self.bottom
    }

    /// Changes the place of the board, after the window moved.
    pub fn set_grid(&mut self, grid: Grid) {
        self.grid = grid;
        self.last = None;
        self.answer = None;
        self.patches.clear();
    }

    /// Reads the next picture.
    ///
    /// The function reads a position only when two pictures are equal,
    /// because a piece that slides passes over other legal squares.
    #[tracing::instrument(level = "debug", skip_all)]
    pub fn see(&mut self, image: RgbaImage) -> Seen {
        if self.last.as_ref() != Some(&image) {
            self.last = Some(image);
            self.answer = None;
            return Seen::Moving;
        }
        match &self.answer {
            // The game has the moves of the last answer now.
            Some(Seen::Unclear) => Seen::Unclear,
            Some(_) => Seen::Same,
            None => {
                let seen = self.read(&image);
                self.answer = Some(seen.clone());
                seen
            }
        }
    }

    fn read(&mut self, image: &RgbaImage) -> Seen {
        let patches = patches(image, &self.grid, self.bottom);
        let full = self.patches.len() != patches.len();
        let board = if full { None } else { self.changes(&patches) };
        let mut seen = board.and_then(|board| self.follow(board));
        // If the changes give no legal move, read all squares.
        if seen.is_none() {
            let board = self.templates.read(&patches).ok();
            seen = board.and_then(|board| self.follow(board));
        }
        match seen {
            Some(seen) => {
                self.patches = patches;
                seen
            }
            None => {
                self.patches.clear();
                Seen::Unclear
            }
        }
    }

    /// Reads only the squares that changed.
    fn changes(&self, patches: &[Patch]) -> Option<Board> {
        let mut board = self.board.clone();
        for (square, (old, new)) in Square::ALL
            .into_iter()
            .zip(self.patches.iter().zip(patches))
        {
            if old == new {
                continue;
            }
            match self.templates.piece(new)? {
                Some(piece) => board.set_piece_at(square, piece),
                None => board.discard_piece_at(square),
            }
        }
        Some(board)
    }

    /// Finds the moves that give a position.
    fn follow(&mut self, board: Board) -> Option<Seen> {
        self.board = board;
        if *self.game.position().board() == self.board {
            return Some(Seen::Same);
        }
        if let Some(moves) = moves_to(&self.game, &self.board) {
            for &m in &moves {
                self.game.play(m).ok()?;
            }
            return Some(Seen::Played(moves));
        }
        if self.board == Board::default() {
            self.game = Game::default();
            return Some(Seen::NewGame);
        }
        None
    }
}

/// The one or two moves from a game to a board. There is no result if two
/// different answers are possible.
pub(crate) fn moves_to(game: &Game, board: &Board) -> Option<Vec<Move>> {
    let start = game.position();
    let after = |m: Move| {
        let mut next = start.clone();
        next.play_unchecked(m);
        next
    };
    let first = start.legal_moves();
    if let Some(&m) = first.iter().find(|&&m| after(m).board() == board) {
        return Some(vec![m]);
    }
    let mut found = None;
    for &m in &first {
        let next = after(m);
        for reply in next.legal_moves() {
            let mut end = next.clone();
            end.play_unchecked(reply);
            if end.board() == board {
                if found.is_some() {
                    return None;
                }
                found = Some(vec![m, reply]);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(moves: &str) -> Game {
        let mut game = Game::default();
        for m in moves.split_whitespace() {
            game.play_uci(m).unwrap();
        }
        game
    }

    fn found(before: &str, moves: &str) -> Option<String> {
        let end = after(&format!("{before} {moves}"));
        let moves = moves_to(&after(before), end.position().board())?;
        let mut game = after(before);
        let names = moves.into_iter().map(|m| {
            game.play(m).unwrap();
            m.to_uci(shakmaty::CastlingMode::Standard).to_string()
        });
        Some(names.collect::<Vec<_>>().join(" "))
    }

    #[test]
    fn finds_one_move_or_two() {
        for (before, moves) in [
            ("", "e2e4"),
            ("", "e2e4 c7c5"),
            ("e2e4 a7a6 e4e5 d7d5", "e5d6"),
            ("e2e4 e7e5 g1f3 b8c6 f1c4 f8c5", "e1g1 g8f6"),
            ("a2a4 b7b5 a4b5 a7a6 b5a6 c8b7 a6b7 h7h6", "b7a8n"),
        ] {
            assert_eq!(found(before, moves).as_deref(), Some(moves), "{before}");
        }
    }

    #[test]
    fn three_moves_are_too_many() {
        assert_eq!(found("", "e2e4 e7e5 g1f3"), None);
    }
}
