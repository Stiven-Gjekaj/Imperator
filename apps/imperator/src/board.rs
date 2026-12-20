//! What a person does on a board, and what the board shows.
//!
//! This file has no window. It takes squares and gives moves, so that a test
//! plays with no screen.

use shakmaty::attacks;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{Bitboard, ByColor, Chess, Color, File, Move, Piece, Position, Rank, Role, Square};

use crate::words::{mark, t, tf};

/// One piece that the board shows. Its place in the list stays the same for
/// its whole life, so that the window can move it smoothly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Man {
    pub piece: Piece,
    pub square: Square,
    /// A captured piece stays in the list and does not show.
    pub alive: bool,
    /// The piece slides to its square. A piece that the hand put there does
    /// not.
    pub glide: bool,
}

/// What one square shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Signs {
    pub last: bool,
    pub check: bool,
    pub selected: bool,
    /// The selected piece can go to this square.
    pub target: bool,
    /// The square is a part of the move that waits for its turn.
    pub waits: bool,
    pub hint: bool,
    pub cursor: bool,
}

/// The color of a drawn arrow or circle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    Green,
    Red,
    Blue,
    Yellow,
}

/// An arrow, or a circle if the two squares are the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub from: Square,
    pub to: Square,
    pub tint: Tint,
}

/// The moves that a person selected but did not play yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wish {
    from: Square,
    to: Square,
    promotion: Option<Role>,
}

pub struct Board {
    position: Chess,
    last: Option<(Square, Square)>,
    /// The last move in words, for a screen reader.
    heard: String,
    men: Vec<Man>,
    pub flipped: bool,
    /// The sides that the person at this board moves.
    pub hands: ByColor<bool>,
    /// The person can select a move before the answer of the other side.
    pub premove: bool,
    /// A promotion always takes a queen.
    pub queen: bool,
    selected: Option<Square>,
    /// The person pressed on the piece that was already selected.
    again: bool,
    wish: Option<Wish>,
    promotion: Option<(Square, Square)>,
    marks: Vec<Mark>,
    drawing: Option<Square>,
    hint: Vec<Square>,
    cursor: Option<Square>,
    /// The last square of the cursor. It returns there with the keyboard.
    rest: Option<Square>,
    /// The hand of the person has the piece now.
    held: bool,
}

impl Default for Board {
    fn default() -> Board {
        let mut board = Board {
            position: Chess::default(),
            last: None,
            heard: String::new(),
            men: Vec::new(),
            flipped: false,
            hands: ByColor::new_with(|_| true),
            premove: true,
            queen: false,
            selected: None,
            again: false,
            wish: None,
            promotion: None,
            marks: Vec::new(),
            drawing: None,
            hint: Vec::new(),
            cursor: None,
            rest: None,
            held: false,
        };
        board.place(false);
        board
    }
}

impl Board {
    pub fn position(&self) -> &Chess {
        &self.position
    }

    pub fn men(&self) -> &[Man] {
        &self.men
    }

    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// The last move in words.
    pub fn heard(&self) -> &str {
        &self.heard
    }

    pub fn selected(&self) -> Option<Square> {
        self.selected
    }

    /// The pawn that waits for the choice of its new piece.
    pub fn promotion(&self) -> Option<(Square, Square)> {
        self.promotion
    }

    #[cfg(test)]
    fn waits(&self) -> bool {
        self.wish.is_some()
    }

    /// Shows a position. `last` is the move that led to it.
    pub fn show(&mut self, position: Chess, last: Option<Move>) {
        let new = position != self.position;
        self.position = position;
        self.last = last.map(ends);
        self.heard = last.map_or_else(String::new, |play| spoken(play, &self.position));
        if new {
            let held = std::mem::take(&mut self.held);
            self.place(!held);
            self.promotion = None;
            self.hint.clear();
            self.marks.clear();
            // A piece stays selected when the other side moves.
            if self.selected.is_some_and(|square| !self.can_select(square)) {
                self.selected = None;
            }
        }
    }

    /// Gives the pieces their squares. A piece that is on both boards keeps
    /// its place in the list.
    fn place(&mut self, glide: bool) {
        let mut open: Vec<(Square, Piece)> = self.position.board().iter().collect();
        for man in &mut self.men {
            man.glide = false;
        }
        let mut free: Vec<usize> = Vec::new();
        for (index, man) in self.men.iter().enumerate() {
            match open.iter().position(|(square, piece)| {
                man.alive && (*square, *piece) == (man.square, man.piece)
            }) {
                Some(found) => drop(open.swap_remove(found)),
                None => free.push(index),
            }
        }
        // First the same piece, then a pawn that changed into a new piece.
        for pass in 0..2 {
            open.retain(|(square, piece)| {
                let found = free
                    .iter()
                    .enumerate()
                    .filter(|(_, index)| {
                        let man = &self.men[**index];
                        let same = if pass == 0 {
                            man.piece == *piece
                        } else {
                            man.piece.color == piece.color
                                && (man.piece.role == Role::Pawn || piece.role == Role::Pawn)
                        };
                        man.alive && same
                    })
                    .min_by_key(|(_, index)| self.men[**index].square.distance(*square))
                    .map(|(place, _)| place);
                let Some(found) = found else { return true };
                self.men[free.swap_remove(found)] = Man {
                    piece: *piece,
                    square: *square,
                    alive: true,
                    glide,
                };
                false
            });
        }
        for index in &free {
            self.men[*index].alive = false;
        }
        for (square, piece) in open {
            let man = Man {
                piece,
                square,
                alive: true,
                glide: false,
            };
            match free.pop() {
                Some(index) => self.men[index] = man,
                None => self.men.push(man),
            }
        }
    }

    fn own(&self, square: Square) -> bool {
        self.position
            .board()
            .color_at(square)
            .is_some_and(|color| *self.hands.get(color))
    }

    fn can_select(&self, square: Square) -> bool {
        let turn = self.position.turn();
        self.own(square)
            && (self.position.board().color_at(square) == Some(turn)
                || (self.premove && !*self.hands.get(turn)))
    }

    /// The person can play now. If not, a move waits for its turn.
    fn now(&self) -> bool {
        *self.hands.get(self.position.turn())
    }

    fn moves(&self, from: Square, to: Square) -> Vec<Move> {
        let castle = self.position.castles().mode().is_chess960();
        self.position
            .legal_moves()
            .into_iter()
            .filter(|play| match *play {
                Move::Castle { king, rook } => {
                    king == from && (to == rook || (!castle && to == ends(*play).1))
                }
                play => play.from() == Some(from) && play.to() == to,
            })
            .collect()
    }

    /// The squares where a piece can go.
    pub fn targets(&self, from: Square) -> Bitboard {
        if self.now() {
            self.position
                .legal_moves()
                .iter()
                .filter(|play| ends(**play).0 == from)
                .map(|play| ends(*play).1)
                .collect()
        } else {
            self.reach(from)
        }
    }

    /// The squares where a piece can go in one move on some board. The other
    /// side did not answer yet, so nobody knows the correct board.
    fn reach(&self, from: Square) -> Bitboard {
        let Some(piece) = self.position.board().piece_at(from) else {
            return Bitboard::EMPTY;
        };
        let attacks = attacks::attacks(from, piece, Bitboard::EMPTY);
        match piece.role {
            Role::Pawn => {
                let up = piece.color.fold_wb(8, -8);
                let one = from.offset(up);
                let two = one
                    .filter(|_| from.rank() == piece.color.fold_wb(Rank::Second, Rank::Seventh))
                    .and_then(|square| square.offset(up));
                attacks | one.into_iter().chain(two).collect::<Bitboard>()
            }
            Role::King => {
                let castles = [File::G, File::C].into_iter().zip([true, false]);
                let home = piece.color.fold_wb(Square::E1, Square::E8);
                attacks
                    | castles
                        .filter(|(_, king)| {
                            from == home
                                && self
                                    .position
                                    .castles()
                                    .has(piece.color, shakmaty::CastlingSide::from_king_side(*king))
                        })
                        .map(|(file, _)| Square::from_coords(file, from.rank()))
                        .collect::<Bitboard>()
            }
            _ => attacks,
        }
    }

    /// The person presses on a square. The first value is the place of the
    /// piece that the hand now has. The second value is a move to play.
    pub fn press(&mut self, square: Square) -> (Option<usize>, Option<Move>) {
        self.marks.clear();
        self.drawing = None;
        self.promotion = None;
        if let Some(from) = self.selected
            && from != square
            && self.targets(from).contains(square)
        {
            return (None, self.go(from, square));
        }
        if self.wish.take().is_some() {
            self.selected = None;
            return (None, None);
        }
        if !self.can_select(square) {
            self.selected = None;
            return (None, None);
        }
        self.again = self.selected == Some(square);
        self.selected = Some(square);
        let held = self
            .men
            .iter()
            .position(|man| man.alive && man.square == square);
        (held, None)
    }

    /// The person lets go of a piece. `None` is a place that is not on the
    /// board.
    pub fn release(&mut self, square: Option<Square>) -> Option<Move> {
        let from = self.selected?;
        let Some(to) = square else {
            self.selected = None;
            return None;
        };
        if to == from {
            if std::mem::take(&mut self.again) {
                self.selected = None;
            }
            return None;
        }
        if !self.targets(from).contains(to) {
            self.selected = None;
            return None;
        }
        self.held = true;
        let play = self.go(from, to);
        self.held = play.is_some();
        play
    }

    fn go(&mut self, from: Square, to: Square) -> Option<Move> {
        self.selected = None;
        let board = self.position.board();
        let last = to.rank() == Rank::First || to.rank() == Rank::Eighth;
        let promotes = board.role_at(from) == Some(Role::Pawn) && last;
        if !self.now() {
            self.wish = Some(Wish {
                from,
                to,
                promotion: promotes.then_some(Role::Queen),
            });
            return None;
        }
        if promotes && !self.queen {
            self.promotion = Some((from, to));
            return None;
        }
        self.find(Wish {
            from,
            to,
            promotion: promotes.then_some(Role::Queen),
        })
    }

    fn find(&self, wish: Wish) -> Option<Move> {
        self.moves(wish.from, wish.to)
            .into_iter()
            .find(|play| play.promotion() == wish.promotion)
    }

    /// Selects the new piece of a pawn. `None` stops the move.
    pub fn promote(&mut self, role: Option<Role>) -> Option<Move> {
        let (from, to) = self.promotion.take()?;
        self.find(Wish {
            from,
            to,
            promotion: Some(role?),
        })
    }

    /// The move that waited, if it is legal now. Call it after the answer of
    /// the other side.
    pub fn take_wish(&mut self) -> Option<Move> {
        if !self.now() {
            return None;
        }
        self.wish.take().and_then(|wish| self.find(wish))
    }

    /// Stops all that the person started.
    pub fn cancel(&mut self) {
        self.selected = None;
        self.wish = None;
        self.promotion = None;
        self.drawing = None;
        self.held = false;
        self.marks.clear();
    }

    /// The right button goes down: an arrow starts, or the hand drops all.
    pub fn draw_from(&mut self, square: Square) {
        if self.selected.is_some() || self.wish.is_some() || self.promotion.is_some() {
            self.cancel();
        } else {
            self.drawing = Some(square);
        }
    }

    /// The right button goes up. The same arrow a second time removes it.
    pub fn draw_to(&mut self, square: Option<Square>, tint: Tint) {
        let (Some(from), Some(to)) = (self.drawing.take(), square) else {
            return;
        };
        let before = self.marks.len();
        let mut same = false;
        self.marks.retain(|mark| {
            let here = (mark.from, mark.to) == (from, to);
            same |= here && mark.tint == tint;
            !here
        });
        if !same || before == self.marks.len() {
            self.marks.push(Mark { from, to, tint });
        }
    }

    /// Draws with the keyboard. The first call starts the shape at the square
    /// of the cursor, and the second call ends it there. The same shape again
    /// gets the next color, and then it disappears. `None` is a board with no
    /// cursor, and `true` is a shape that waits for its end.
    pub fn draw_here(&mut self) -> Option<bool> {
        let here = self.cursor?;
        let Some(from) = self.drawing else {
            self.drawing = Some(here);
            return Some(true);
        };
        let tints = [Tint::Green, Tint::Red, Tint::Blue, Tint::Yellow];
        let old = self
            .marks
            .iter()
            .find(|mark| (mark.from, mark.to) == (from, here));
        let place = old.and_then(|old| tints.iter().position(|tint| *tint == old.tint));
        let next = place.map_or(0, |place| place + 1);
        self.draw_to(Some(here), *tints.get(next).unwrap_or(&Tint::Yellow));
        Some(false)
    }

    /// Shows the move before the first position, which has no game.
    pub fn set_last(&mut self, last: Option<(Square, Square)>) {
        self.last = last;
    }

    pub fn set_hint(&mut self, squares: Vec<Square>) {
        self.hint = squares;
    }

    pub fn cursor(&self) -> Option<Square> {
        self.cursor
    }

    /// Moves the cursor of the keyboard, as the person sees the board.
    pub fn step(&mut self, right: i32, up: i32) {
        let Some(square) = self.cursor else {
            let first = if self.flipped { Square::E7 } else { Square::E2 };
            self.cursor = Some(self.rest.unwrap_or(first));
            return;
        };
        let way = if self.flipped { -1 } else { 1 };
        let go = |at: u32, by: i32| (at as i32 + by * way).clamp(0, 7) as u32;
        self.cursor = Some(Square::from_coords(
            File::new(go(square.file().into(), right)),
            Rank::new(go(square.rank().into(), up)),
        ));
    }

    pub fn hide_cursor(&mut self) {
        self.rest = self.cursor.take().or(self.rest);
    }

    /// The Enter key on the cursor. It does the same as a click.
    pub fn enter(&mut self) -> Option<Move> {
        let square = self.cursor?;
        let (_, play) = self.press(square);
        play.or_else(|| {
            (self.selected == Some(square))
                .then(|| self.release(Some(square)))
                .flatten()
        })
    }

    /// Reads a move that the person typed, for example `Nf3` or `g1f3`.
    pub fn read(&self, text: &str) -> Option<Move> {
        if !self.now() {
            return None;
        }
        let text = text.trim();
        let uci = text.to_ascii_lowercase().parse::<UciMove>().ok();
        uci.and_then(|play| play.to_move(&self.position).ok())
            .or_else(|| {
                let san: SanPlus = text.replace('0', "O").parse().ok()?;
                san.san.to_move(&self.position).ok()
            })
    }

    /// What each square shows, from a1 to h8.
    pub fn signs(&self) -> [Signs; 64] {
        let mut signs = [Signs::default(); 64];
        let mut set =
            |square: Square, change: fn(&mut Signs)| change(&mut signs[usize::from(square)]);
        if let Some((from, to)) = self.last {
            set(from, |sign| sign.last = true);
            set(to, |sign| sign.last = true);
        }
        if self.position.is_check()
            && let Some(king) = self.position.board().king_of(self.position.turn())
        {
            set(king, |sign| sign.check = true);
        }
        if let Some(square) = self.selected {
            set(square, |sign| sign.selected = true);
            for target in self.targets(square) {
                set(target, |sign| sign.target = true);
            }
        }
        if let Some(wish) = self.wish {
            set(wish.from, |sign| sign.waits = true);
            set(wish.to, |sign| sign.waits = true);
        }
        for square in &self.hint {
            set(*square, |sign| sign.hint = true);
        }
        if let Some(square) = self.cursor {
            set(square, |sign| sign.cursor = true);
        }
        signs
    }

    /// The text of a square for a screen reader.
    pub fn name(&self, square: Square) -> String {
        match self.position.board().piece_at(square) {
            Some(piece) => {
                let text = piece
                    .color
                    .fold_wb(mark("{} white {}"), mark("{} black {}"));
                tf(text, &[&square, &t(role_name(piece.role))])
            }
            None => square.to_string(),
        }
    }
}

/// A move in words. `after` is the position after it.
fn spoken(play: Move, after: &Chess) -> String {
    let side = t(match after.turn() {
        Color::Black => "White",
        Color::White => "Black",
    });
    let (from, to) = ends(play);
    let mut text = match play {
        Move::Castle { king, rook } if rook > king => tf("{} castles short", &[&side]),
        Move::Castle { .. } => tf("{} castles long", &[&side]),
        _ => {
            let role = t(role_name(play.role()));
            match play.capture() {
                Some(taken) => tf(
                    "{}: {} {} takes the {} on {}",
                    &[&side, &role, &from, &t(role_name(taken)), &to],
                ),
                None => tf("{}: {} {} to {}", &[&side, &role, &from, &to]),
            }
        }
    };
    if let Some(role) = play.promotion() {
        text += &tf(", and becomes a {}", &[&t(role_name(role))]);
    }
    if after.is_checkmate() {
        text += &t(", checkmate");
    } else if after.is_check() {
        text += &t(", check");
    }
    text
}

pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Pawn => mark("pawn"),
        Role::Knight => mark("knight"),
        Role::Bishop => mark("bishop"),
        Role::Rook => mark("rook"),
        Role::Queen => mark("queen"),
        Role::King => mark("king"),
    }
}

/// The two squares of a move, as a person plays it. The king goes two
/// squares when it castles.
pub fn ends(play: Move) -> (Square, Square) {
    match play {
        Move::Castle { king, rook } => {
            let file = if rook > king { File::G } else { File::C };
            (king, Square::from_coords(file, king.rank()))
        }
        play => (play.from().unwrap_or(play.to()), play.to()),
    }
}

/// The outline of an arrow or a circle, on a board of 8 by 8 units with the
/// corner at the top left.
pub fn outline(mark: Mark, flipped: bool) -> String {
    let center = |square: Square| {
        let (file, rank) = (
            u32::from(square.file()) as f32,
            u32::from(square.rank()) as f32,
        );
        if flipped {
            (7.5 - file, rank + 0.5)
        } else {
            (file + 0.5, 7.5 - rank)
        }
    };
    let (x, y) = center(mark.from);
    if mark.from == mark.to {
        let ring = |r: f32, sweep: u8| {
            format!(
                "M {:.2} {y} A {r} {r} 0 1 {sweep} {:.2} {y} A {r} {r} 0 1 {sweep} {:.2} {y} Z",
                x - r,
                x + r,
                x - r
            )
        };
        return format!("{} {}", ring(0.48, 1), ring(0.41, 0));
    }
    let (to_x, to_y) = center(mark.to);
    let length = (to_x - x).hypot(to_y - y);
    let (along_x, along_y) = ((to_x - x) / length, (to_y - y) / length);
    // A point that is `far` along the arrow and `side` next to it.
    let point = |far: f32, side: f32| {
        format!(
            "{:.3} {:.3}",
            x + along_x * far - along_y * side,
            y + along_y * far + along_x * side
        )
    };
    let (tail, neck, tip) = (0.30, length - 0.42, length - 0.06);
    let points = [
        point(tail, 0.09),
        point(neck, 0.09),
        point(neck, 0.24),
        point(tip, 0.0),
        point(neck, -0.24),
        point(neck, -0.09),
        point(tail, -0.09),
    ];
    format!("M {} Z", points.join(" L "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use imperator_core::Game;

    fn board(fen: &str) -> Board {
        let mut board = Board::default();
        board.show(Game::from_fen(fen).unwrap().position().clone(), None);
        board
    }

    fn after(board: &mut Board, play: Move) {
        let position = board.position().clone().play(play).unwrap();
        board.show(position, Some(play));
    }

    fn drag(board: &mut Board, from: Square, to: Square) -> Option<Move> {
        let (held, play) = board.press(from);
        assert!(held.is_some() && play.is_none());
        board.release(Some(to))
    }

    fn click(board: &mut Board, square: Square) -> Option<Move> {
        let (_, play) = board.press(square);
        play.or_else(|| board.release(Some(square)))
    }

    #[test]
    fn a_drag_and_two_clicks_give_the_same_move() {
        let mut one = Board::default();
        let drag = drag(&mut one, Square::G1, Square::F3).unwrap();
        let mut two = Board::default();
        assert_eq!(click(&mut two, Square::G1), None);
        assert_eq!(click(&mut two, Square::F3), Some(drag));
    }

    #[test]
    fn the_keyboard_plays_a_move() {
        let mut board = Board::default();
        board.step(0, 0);
        assert_eq!(board.enter(), None);
        board.step(0, 1);
        board.step(0, 1);
        let play = board.enter().unwrap();
        assert_eq!(ends(play), (Square::E2, Square::E4));
    }

    #[test]
    fn the_keyboard_follows_a_turned_board() {
        let mut board = Board {
            flipped: true,
            ..Board::default()
        };
        board.step(0, 0);
        assert_eq!(board.cursor(), Some(Square::E7));
        board.step(1, 1);
        assert_eq!(board.cursor(), Some(Square::D6));
        board.hide_cursor();
        board.hide_cursor();
        assert_eq!(board.cursor(), None);
        board.step(0, 0);
        assert_eq!(board.cursor(), Some(Square::D6));
    }

    #[test]
    fn a_typed_move_is_san_or_squares() {
        let board = Board::default();
        assert_eq!(board.read("Nf3"), board.read("g1f3"));
        assert!(board.read("Nf3").is_some());
        assert_eq!(board.read("Nf6"), None);
        assert_eq!(board.read("hello"), None);
    }

    #[test]
    fn a_second_click_drops_the_piece() {
        let mut board = Board::default();
        click(&mut board, Square::E2);
        assert_eq!(board.selected(), Some(Square::E2));
        click(&mut board, Square::E2);
        assert_eq!(board.selected(), None);
    }

    #[test]
    fn a_drop_outside_the_board_or_on_a_wrong_square_plays_nothing() {
        let mut board = Board::default();
        board.press(Square::E2);
        assert_eq!(board.release(None), None);
        assert_eq!(board.selected(), None);
        assert_eq!(drag(&mut board, Square::E2, Square::E5), None);
    }

    #[test]
    fn the_other_side_stays_on_its_squares() {
        let mut board = Board::default();
        assert_eq!(board.press(Square::E7), (None, None));
        assert_eq!(board.selected(), None);
    }

    #[test]
    fn a_king_castles_to_its_square_or_to_the_rook() {
        for to in [Square::G1, Square::H1] {
            let mut board = board("4k3/8/8/8/8/8/8/4K2R w K - 0 1");
            board.press(Square::E1);
            let play = board.moves(Square::E1, to);
            assert!(play[0].is_castle(), "{to}");
        }
    }

    #[test]
    fn a_promotion_asks_for_the_piece() {
        let mut board = board("8/P6k/8/8/8/8/8/K7 w - - 0 1");
        assert_eq!(drag(&mut board, Square::A7, Square::A8), None);
        assert_eq!(board.promotion(), Some((Square::A7, Square::A8)));
        let play = board.promote(Some(Role::Knight)).unwrap();
        assert_eq!(play.promotion(), Some(Role::Knight));
        assert_eq!(board.promotion(), None);
    }

    #[test]
    fn a_promotion_can_always_take_a_queen() {
        let mut board = board("8/P6k/8/8/8/8/8/K7 w - - 0 1");
        board.queen = true;
        let play = drag(&mut board, Square::A7, Square::A8).unwrap();
        assert_eq!(play.promotion(), Some(Role::Queen));
    }

    #[test]
    fn a_premove_waits_for_the_answer() {
        let mut board = Board {
            hands: ByColor {
                white: true,
                black: false,
            },
            ..Board::default()
        };
        let first = drag(&mut board, Square::E2, Square::E4).unwrap();
        after(&mut board, first);
        assert_eq!(drag(&mut board, Square::G1, Square::F3), None);
        assert!(board.waits());
        assert_eq!(board.take_wish(), None);
        let answer = UciMove::from_ascii(b"e7e5")
            .unwrap()
            .to_move(board.position())
            .unwrap();
        after(&mut board, answer);
        let play = board.take_wish().unwrap();
        assert_eq!(ends(play), (Square::G1, Square::F3));
        assert!(!board.waits());
    }

    #[test]
    fn a_premove_that_is_not_legal_goes_away() {
        let mut board = board("4k3/8/8/8/8/7r/8/R3K3 b Q - 0 1");
        board.hands.black = false;
        drag(&mut board, Square::E1, Square::C1);
        assert!(board.waits());
        let answer = board.moves(Square::H3, Square::D3)[0];
        after(&mut board, answer);
        assert_eq!(board.take_wish(), None);
        assert!(!board.waits());
    }

    #[test]
    fn a_click_cancels_a_premove() {
        let mut board = board("4k3/8/8/8/8/8/8/R3K3 b Q - 0 1");
        board.hands.black = false;
        drag(&mut board, Square::A1, Square::A8);
        assert!(board.waits());
        board.press(Square::H4);
        assert!(!board.waits());
        drag(&mut board, Square::A1, Square::A8);
        board.draw_from(Square::H4);
        assert!(!board.waits());
    }

    #[test]
    fn a_moved_piece_keeps_its_place() {
        let mut board = board("4k3/3p4/8/4P3/8/8/8/4K3 b - - 0 1");
        let pawn = board.men().iter().position(|man| man.square == Square::E5);
        let play = board.moves(Square::D7, Square::D5)[0];
        after(&mut board, play);
        // The pawn takes "en passant", so the captured pawn is on another
        // square.
        let play = board.moves(Square::E5, Square::D6)[0];
        after(&mut board, play);
        let man = board.men()[pawn.unwrap()];
        assert_eq!((man.square, man.alive), (Square::D6, true));
        assert_eq!(board.men().iter().filter(|man| man.alive).count(), 3);
    }

    #[test]
    fn a_dropped_piece_does_not_slide() {
        let mut board = Board::default();
        let play = drag(&mut board, Square::E2, Square::E4).unwrap();
        after(&mut board, play);
        assert!(board.men().iter().all(|man| !man.glide));
        let play = board.moves(Square::E7, Square::E5)[0];
        after(&mut board, play);
        assert_eq!(board.men().iter().filter(|man| man.glide).count(), 1);
    }

    #[test]
    fn the_same_arrow_again_removes_it() {
        let mut board = Board::default();
        let mut draw = |tint| {
            board.draw_from(Square::E2);
            board.draw_to(Some(Square::E4), tint);
            board.marks().to_vec()
        };
        assert_eq!(draw(Tint::Green).len(), 1);
        assert_eq!(draw(Tint::Red)[0].tint, Tint::Red);
        assert!(draw(Tint::Red).is_empty());
    }

    #[test]
    fn the_keyboard_draws_a_shape_with_each_color() {
        let mut board = Board::default();
        assert_eq!(board.draw_here(), None);
        let mut draw = || {
            board.cursor = Some(Square::E2);
            assert_eq!(board.draw_here(), Some(true));
            board.cursor = Some(Square::E4);
            assert_eq!(board.draw_here(), Some(false));
            let marks = board.marks();
            marks.first().map(|mark| (mark.from, mark.to, mark.tint))
        };
        for tint in [Tint::Green, Tint::Red, Tint::Blue, Tint::Yellow] {
            assert_eq!(draw(), Some((Square::E2, Square::E4, tint)));
        }
        assert_eq!(draw(), None);
    }

    #[test]
    fn a_move_has_words() {
        let words = |fen: &str, from, to| {
            let mut board = board(fen);
            let play = board.moves(from, to)[0];
            after(&mut board, play);
            board.heard().to_string()
        };
        assert_eq!(
            words("4k3/8/8/8/8/5b2/8/4K1N1 w - - 0 1", Square::G1, Square::F3),
            "White: knight g1 takes the bishop on f3"
        );
        assert_eq!(
            words("r3k3/8/8/8/8/8/8/4K3 b q - 0 1", Square::E8, Square::C8),
            "Black castles long"
        );
        let mate = words("k7/4P3/1K6/8/8/8/8/8 w - - 0 1", Square::E7, Square::E8);
        assert!(
            mate.starts_with("White: pawn e7 to e8, and becomes a "),
            "{mate}"
        );
        assert_eq!(
            words("k7/8/1K6/8/8/8/8/7R w - - 0 1", Square::H1, Square::H8),
            "White: rook h1 to h8, checkmate"
        );
    }

    #[test]
    fn a_turned_board_turns_the_arrow() {
        let mark = Mark {
            from: Square::A1,
            to: Square::A1,
            tint: Tint::Green,
        };
        assert!(outline(mark, false).starts_with("M 0.02 7.5"));
        assert!(outline(mark, true).starts_with("M 7.02 0.5"));
    }

    #[test]
    fn the_signs_tell_the_state() {
        let mut board = board("4k3/8/8/8/8/8/4r3/4K3 w - - 0 1");
        board.press(Square::E1);
        let signs = board.signs();
        assert!(signs[usize::from(Square::E1)].check);
        assert!(signs[usize::from(Square::E1)].selected);
        assert!(signs[usize::from(Square::E2)].target);
        assert!(!signs[usize::from(Square::D2)].target);
    }
}
