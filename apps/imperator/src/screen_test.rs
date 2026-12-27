//! A board in the memory, for a test of the screen player. It needs no
//! permission, and it does not move the mouse of the person.

use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use image::{Rgba, RgbaImage, imageops};
use imperator_control::{Mouse, MouseError, Point, SystemMouse};
use imperator_core::Game;
use imperator_export::{Picture, Theme};
use imperator_otb::Flags;
use imperator_vision::{Area, CaptureError, Display, Screen};
use rand::RngExt;
use shakmaty::{Color, Position, Role, Square};

const FULL: Area = Area {
    x: 0,
    y: 0,
    width: 900,
    height: 760,
};
const PLACE: (u32, u32) = (60, 50);
const SIZE: u32 = 640;
const NEXT: &str = "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPP1PPP/R1BQ1RK1 b kq - 0 5";

/// A board that takes the mouse, and an opponent with random moves.
pub struct Board {
    game: Game,
    bottom: Color,
    /// The number of moves until the board shows a different game.
    change: Option<usize>,
    /// The side of the random opponent.
    rival: Option<Color>,
    place: Point,
    from: Option<Square>,
    /// A pawn that waits for its new piece.
    promotes: Option<(Square, Square)>,
    picture: Option<RgbaImage>,
}

static BOARD: OnceLock<Option<Arc<Mutex<Board>>>> = OnceLock::new();

/// `IMPERATOR_SCREEN` is `white` or `black` for the side of the opponent, or
/// a different text for no opponent. With `next`, the opponent is Black, and
/// after four moves the board shows a different game with Black at the bottom.
fn board() -> Option<Arc<Mutex<Board>>> {
    let make = || {
        let choice = std::env::var("IMPERATOR_SCREEN").ok()?;
        let rival = match choice.as_str() {
            "white" => Some(Color::White),
            "black" | "next" => Some(Color::Black),
            _ => None,
        };
        let board = Arc::new(Mutex::new(Board {
            game: Game::default(),
            bottom: Color::White,
            change: (choice == "next").then_some(4),
            rival,
            place: (5.0, 5.0),
            from: None,
            promotes: None,
            picture: None,
        }));
        let opponent = board.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_millis(700));
                opponent.lock().unwrap().answer();
            }
        });
        Some(board)
    };
    BOARD.get_or_init(make).clone()
}

impl Board {
    fn answer(&mut self) {
        if self.change == Some(self.game.moves().len()) {
            self.change = None;
            self.game = Game::from_fen(NEXT).unwrap();
            self.bottom = Color::Black;
            self.rival = Some(Color::White);
            self.picture = None;
            return;
        }
        let position = self.game.position();
        let moves = position.legal_moves();
        if Some(position.turn()) == self.rival && !moves.is_empty() {
            let index = rand::rng().random_range(0..moves.len());
            self.game.play(moves[index]).unwrap();
            self.picture = None;
        }
    }

    fn square(&self) -> Option<Square> {
        let size = SIZE as f32 / 8.0;
        let file = (self.place.0 - PLACE.0 as f32) / size;
        let row = (self.place.1 - PLACE.1 as f32) / size;
        let inside = |v: f32| (0.0..8.0).contains(&v).then_some(v as u32);
        let square = Square::from_coords(
            shakmaty::File::new(inside(file)?),
            shakmaty::Rank::new(7 - inside(row)?),
        );
        Some(self.bottom.fold_wb(square, square.rotate_180()))
    }

    fn press(&mut self) {
        let at = self.square();
        if let Some((from, to)) = self.promotes.take() {
            let row = |square: Square| u32::from(square.rank());
            let step = at.map_or(0, |at| row(at).abs_diff(row(to)) as usize);
            let role = [Role::Queen, Role::Knight, Role::Rook, Role::Bishop][step.min(3)];
            return self.play(from, to, Some(role));
        }
        match (self.from, at) {
            (Some(from), Some(to)) if from != to => self.drop_on(from, to),
            _ => self.from = at,
        }
    }

    fn release(&mut self) {
        if let (Some(from), Some(to)) = (self.from, self.square())
            && from != to
        {
            self.drop_on(from, to);
        }
    }

    fn drop_on(&mut self, from: Square, to: Square) {
        self.from = None;
        let promotes = self
            .game
            .position()
            .legal_moves()
            .iter()
            .any(|one| one.from() == Some(from) && one.to() == to && one.promotion().is_some());
        if promotes {
            self.promotes = Some((from, to));
        } else {
            self.play(from, to, None);
        }
    }

    fn play(&mut self, from: Square, to: Square, role: Option<Role>) {
        let role = role.map_or(String::new(), |role| role.char().to_string());
        if self.game.play_uci(&format!("{from}{to}{role}")).is_ok() {
            self.picture = None;
        }
    }
}

pub enum AnyScreen {
    Real(Display),
    Test(Arc<Mutex<Board>>),
}

impl Screen for AnyScreen {
    fn capture(&mut self, area: Option<Area>) -> Result<RgbaImage, CaptureError> {
        let board = match self {
            AnyScreen::Real(display) => return display.capture(area),
            AnyScreen::Test(board) => board,
        };
        let mut board = board.lock().unwrap();
        let (game, bottom) = (board.game.clone(), board.bottom);
        let image = board.picture.get_or_insert_with(|| {
            let mut picture = Picture::new(game.position());
            picture.side = bottom;
            let file = picture.to_png(&Theme::default(), SIZE).unwrap();
            let picture = image::load_from_memory(&file).unwrap().into_rgba8();
            let mut full = RgbaImage::from_pixel(FULL.width, FULL.height, Rgba([80, 84, 90, 255]));
            imageops::overlay(&mut full, &picture, PLACE.0.into(), PLACE.1.into());
            full
        });
        let area = area.unwrap_or(FULL);
        let (x, y) = (area.x as u32, area.y as u32);
        Ok(imageops::crop_imm(image, x, y, area.width, area.height).to_image())
    }

    fn area(&self) -> Area {
        match self {
            AnyScreen::Real(display) => display.area(),
            AnyScreen::Test(_) => FULL,
        }
    }
}

pub enum AnyMouse {
    Real(Box<SystemMouse>),
    Test(Arc<Mutex<Board>>),
}

impl Mouse for AnyMouse {
    fn place(&mut self) -> Result<Point, MouseError> {
        match self {
            AnyMouse::Real(mouse) => mouse.place(),
            AnyMouse::Test(board) => Ok(board.lock().unwrap().place),
        }
    }

    fn move_to(&mut self, to: Point) -> Result<(), MouseError> {
        match self {
            AnyMouse::Real(mouse) => mouse.move_to(to),
            AnyMouse::Test(board) => {
                board.lock().unwrap().place = to;
                Ok(())
            }
        }
    }

    fn press(&mut self) -> Result<(), MouseError> {
        match self {
            AnyMouse::Real(mouse) => mouse.press(),
            AnyMouse::Test(board) => {
                board.lock().unwrap().press();
                Ok(())
            }
        }
    }

    fn release(&mut self) -> Result<(), MouseError> {
        match self {
            AnyMouse::Real(mouse) => mouse.release(),
            AnyMouse::Test(board) => {
                board.lock().unwrap().release();
                Ok(())
            }
        }
    }
}

pub fn permitted_to_see() -> bool {
    board().is_some() || imperator_vision::permission::permitted()
}

pub fn permitted_to_move() -> bool {
    board().is_some() || imperator_control::permission::permitted()
}

pub fn screens() -> usize {
    board().map_or_else(Display::count, |_| 1)
}

pub fn listen(flags: &Flags) -> bool {
    board().is_some() || flags.listen()
}

pub fn screen(number: usize) -> Result<AnyScreen, CaptureError> {
    match board() {
        Some(board) => Ok(AnyScreen::Test(board)),
        None => Display::open(number).map(AnyScreen::Real),
    }
}

pub fn mouse() -> Result<AnyMouse, MouseError> {
    match board() {
        Some(board) => Ok(AnyMouse::Test(board)),
        None => SystemMouse::open().map(|mouse| AnyMouse::Real(Box::new(mouse))),
    }
}
