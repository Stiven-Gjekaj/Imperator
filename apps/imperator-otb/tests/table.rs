//! Plays on a board that the test draws. It needs no screen and no models.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use image::{Rgba, RgbaImage, imageops};
use imperator_control::{Hand, Method, Mouse, MouseError, Point, Speed};
use imperator_core::Game;
use imperator_otb::{Flags, Mind, Note, Start, Table, open};
use imperator_vision::{Area, CaptureError, Grid, Hint, Screen, Templates};
use rand::SeedableRng;
use rand::rngs::StdRng;
use shakmaty::{Board, ByColor, Color, Move, Piece, Position, Role, Square};

const SIZE: u32 = 48;
const FULL: Area = Area {
    x: 0,
    y: 0,
    width: 640,
    height: 560,
};

/// A board that takes drags and clicks, as the board of a website.
struct World {
    game: Game,
    bottom: Color,
    /// The place of the board on the screen.
    corner: (u32, u32),
    pointer: Point,
    chosen: Option<Square>,
    /// A pawn at its last square waits for the choice of a piece.
    dialog: Option<(Square, Square)>,
    /// The number of moves that the board does not take.
    refuse: usize,
    moves: Vec<String>,
    pieces: Arc<Vec<(Piece, RgbaImage)>>,
}

impl World {
    /// The square at the place of a square of White.
    fn turned(&self, square: Square) -> Square {
        self.bottom.fold_wb(square, square.rotate_180())
    }

    fn under(&self) -> Option<Square> {
        let cell = |v: f32, start: u32| ((v - start as f32) / SIZE as f32).floor() as i32;
        let file = cell(self.pointer.0, self.corner.0);
        let rank = 7 - cell(self.pointer.1, self.corner.1);
        let inside = (0..8).contains(&file) && (0..8).contains(&rank);
        inside.then(|| self.turned(Square::new((rank * 8 + file) as u32)))
    }

    fn play(&mut self, from: Square, to: Square, promotion: &str) {
        if self.refuse > 0 {
            self.refuse -= 1;
            return;
        }
        let text = format!("{from}{to}{promotion}");
        if self.game.play_uci(&text).is_ok() {
            self.moves.push(text);
        }
    }

    fn leave(&mut self, from: Square, to: Square) {
        let pawn = self.game.position().board().role_at(from) == Some(Role::Pawn);
        if pawn && matches!(u32::from(to.rank()), 0 | 7) {
            self.dialog = Some((from, to));
        } else {
            self.play(from, to, "");
        }
    }

    fn press(&mut self) {
        let at = self.under();
        if let Some((from, to)) = self.dialog.take() {
            let index = at.unwrap().rank().distance(to.rank()) as usize;
            return self.play(from, to, ["q", "n", "r", "b"][index]);
        }
        match (self.chosen.take(), at) {
            (Some(from), Some(to)) if from != to => self.leave(from, to),
            _ => self.chosen = at,
        }
    }

    fn release(&mut self) {
        if let (Some(from), Some(to)) = (self.chosen, self.under())
            && from != to
        {
            self.chosen = None;
            self.leave(from, to);
        }
    }

    fn draw(&self) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(FULL.width, FULL.height, Rgba([38, 36, 33, 255]));
        let (left, top) = self.corner;
        for y in 0..SIZE * 8 {
            for x in 0..SIZE * 8 {
                let light = (x / SIZE + y / SIZE).is_multiple_of(2);
                let color = if light {
                    [240, 217, 181, 255]
                } else {
                    [181, 136, 99, 255]
                };
                image.put_pixel(left + x, top + y, Rgba(color));
            }
        }
        let board = match self.dialog {
            // A dialog covers the board.
            Some(_) => Board::empty(),
            None => self.game.position().board().clone(),
        };
        for (square, piece) in board {
            let (_, picture) = self.pieces.iter().find(|(p, _)| *p == piece).unwrap();
            let square = self.turned(square);
            let x = left + u32::from(square.file()) * SIZE;
            let y = top + (7 - u32::from(square.rank())) * SIZE;
            imageops::overlay(&mut image, picture, x.into(), y.into());
        }
        image
    }
}

#[derive(Clone)]
struct Device(Arc<Mutex<World>>);

impl Screen for Device {
    fn capture(&mut self, area: Option<Area>) -> Result<RgbaImage, CaptureError> {
        let image = self.0.lock().unwrap().draw();
        let area = area.unwrap_or(FULL);
        let (x, y) = (area.x as u32, area.y as u32);
        Ok(imageops::crop_imm(&image, x, y, area.width, area.height).to_image())
    }

    fn area(&self) -> Area {
        FULL
    }
}

impl Mouse for Device {
    fn place(&mut self) -> Result<Point, MouseError> {
        Ok(self.0.lock().unwrap().pointer)
    }

    fn move_to(&mut self, to: Point) -> Result<(), MouseError> {
        self.0.lock().unwrap().pointer = to;
        Ok(())
    }

    fn press(&mut self) -> Result<(), MouseError> {
        self.0.lock().unwrap().press();
        Ok(())
    }

    fn release(&mut self) -> Result<(), MouseError> {
        self.0.lock().unwrap().release();
        Ok(())
    }

    fn wait(&mut self, _: Duration) {}
}

/// Plays the moves of a list.
struct Script(Vec<&'static str>);

impl Mind for Script {
    fn think(&mut self, game: &Game) -> anyhow::Result<(Move, Duration)> {
        let text = self.0[game.moves().len()];
        Ok((game.clone().play_uci(text)?, Duration::ZERO))
    }

    fn new_game(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Plays one move for each position that a test uses.
struct Turns;

impl Mind for Turns {
    fn think(&mut self, game: &Game) -> anyhow::Result<(Move, Duration)> {
        let mut game = game.clone();
        let found = ["e2e4", "d5d2", "d7d5"]
            .into_iter()
            .find_map(|text| game.play_uci(text).ok());
        Ok((found.unwrap(), Duration::ZERO))
    }

    fn new_game(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
}

fn pieces() -> (Templates, Vec<(Piece, RgbaImage)>) {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/boards/burnett-brown.png"
    );
    let image = image::open(file).unwrap().into_rgba8();
    let grid = Grid::find(&image).unwrap();
    let (templates, _) = Templates::cut(&image, &grid).unwrap();
    let name = std::thread::current().name().unwrap().replace("::", "-");
    let folder = std::env::temp_dir().join(format!("imperator-otb-{}-{name}", std::process::id()));
    templates.save(&folder).unwrap();
    let load = |square| {
        let piece = Board::new().piece_at(square)?;
        let color = piece.color.fold_wb("white", "black");
        let role = format!("{:?}", piece.role).to_lowercase();
        let image = image::open(folder.join(format!("{color}-{role}.png"))).unwrap();
        let filter = imageops::FilterType::Triangle;
        Some((
            piece,
            imageops::resize(&image.into_rgba8(), SIZE, SIZE, filter),
        ))
    };
    let pieces = Square::ALL.into_iter().filter_map(load).collect();
    std::fs::remove_dir_all(&folder).unwrap();
    (templates, pieces)
}

struct Scene {
    world: Arc<Mutex<World>>,
    templates: Templates,
    flags: Flags,
}

impl Scene {
    fn new(refuse: usize) -> Scene {
        let (templates, pieces) = pieces();
        let world = World {
            game: Game::default(),
            bottom: Color::White,
            corner: (90, 60),
            pointer: (5.0, 5.0),
            chosen: None,
            dialog: None,
            refuse,
            moves: Vec::new(),
            pieces: Arc::new(pieces),
        };
        Scene {
            world: Arc::new(Mutex::new(world)),
            templates,
            flags: Flags::default(),
        }
    }

    /// Plays until `end` returns true for a note. Returns all notes.
    fn run(
        &self,
        script: &'static str,
        sides: ByColor<bool>,
        end: impl Fn(&Note) -> bool,
    ) -> Vec<Note> {
        self.run_from(Game::default(), script, sides, end)
    }

    fn run_from(
        &self,
        start: impl Into<Start>,
        script: &'static str,
        sides: ByColor<bool>,
        end: impl Fn(&Note) -> bool,
    ) -> Vec<Note> {
        let script = Script(script.split_whitespace().collect());
        self.play(start.into(), script, sides, end)
    }

    /// Starts from the first position with a different player.
    fn run_with(
        &self,
        mind: impl Mind,
        sides: ByColor<bool>,
        end: impl Fn(&Note) -> bool,
    ) -> Vec<Note> {
        self.play(Game::default().into(), mind, sides, end)
    }

    fn play(
        &self,
        start: Start,
        mind: impl Mind,
        sides: ByColor<bool>,
        end: impl Fn(&Note) -> bool,
    ) -> Vec<Note> {
        let device = Device(self.world.clone());
        let flags = self.flags.clone();
        let hand = Hand::new(
            device.clone(),
            Speed(20.0),
            StdRng::seed_from_u64(1),
            flags.pause.clone(),
        );
        let eyes = open(device, self.templates.clone(), start, flags.clone());
        let mut notes = Vec::new();
        let quit = flags.quit.clone();
        // A test that fails must not run for all time.
        let stop = quit.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(60));
            stop.store(true, Ordering::Relaxed);
        });
        let table = Table::new(eyes, hand, mind, sides, Method::Drag, flags, |note| {
            if end(&note) {
                quit.store(true, Ordering::Relaxed);
            }
            notes.push(note);
        });
        table.run(None).unwrap();
        notes
    }

    fn moves(&self) -> String {
        self.world.lock().unwrap().moves.join(" ")
    }
}

const BOTH: ByColor<bool> = ByColor {
    white: true,
    black: true,
};

/// The game has en passant, the two castles, and two promotions.
const GAME: &str = "e2e4 a7a6 e4e5 d7d5 e5d6 b8c6 d6c7 c8g4 f2f3 g4f5 g1h3 e7e6 \
    f1e2 f8b4 e1g1 g7g5 c7d8n a8d8 c2c3 b4a5 d2d4 g5g4 a2a4 g4h3 b2b3 h3g2 \
    b3b4 g2f1r e2f1 g8f6 b4a5 e8g8";

#[test]
fn plays_all_kinds_of_moves() {
    let scene = Scene::new(0);
    let last = |note: &Note| matches!(note, Note::Played(text) if text == "16... O-O");
    let notes = scene.run(GAME, BOTH, last);
    assert_eq!(
        scene.moves(),
        GAME.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    assert_eq!(notes[0], Note::Found(Color::White));
    assert_eq!(
        notes.len(),
        1 + GAME.split_whitespace().count(),
        "{notes:?}"
    );
}

#[test]
fn stops_at_a_checkmate() {
    let scene = Scene::new(0);
    let game = "f2f3 e7e5 g2g4 d8h4";
    let notes = scene.run(game, BOTH, |note| matches!(note, Note::Over(_)));
    assert_eq!(scene.moves(), game);
    assert_eq!(
        notes.last(),
        Some(&Note::Over(shakmaty::KnownOutcome::Decisive {
            winner: Color::Black,
        }))
    );
}

#[test]
fn tries_again_if_the_board_does_not_take_a_move() {
    let scene = Scene::new(1);
    let notes = scene.run("e2e4 e7e5", BOTH, |note| {
        *note == Note::Played("1... e5".into())
    });
    assert_eq!(scene.moves(), "e2e4 e7e5");
    assert!(!notes.contains(&Note::Paused), "{notes:?}");
}

#[test]
fn pauses_after_two_moves_that_the_board_does_not_take() {
    let scene = Scene::new(2);
    let notes = scene.run("e2e4", BOTH, |note| *note == Note::Paused);
    assert_eq!(scene.moves(), "");
    assert!(notes.contains(&Note::Refused("1. e4".into())), "{notes:?}");
}

#[test]
fn follows_a_human_and_a_window_that_moves() {
    let scene = Scene::new(0);
    let world = scene.world.clone();
    let human = std::thread::spawn(move || {
        let play = |count: usize, text: &str, corner: Option<(u32, u32)>| {
            while world.lock().unwrap().game.moves().len() < count {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(200));
            let mut world = world.lock().unwrap();
            world.corner = corner.unwrap_or(world.corner);
            world.game.play_uci(text).unwrap();
        };
        play(0, "e2e4", None);
        play(2, "g1f3", Some((151, 97)));
        play(4, "f1b5", None);
    });
    let sides = ByColor {
        white: false,
        black: true,
    };
    let game = "- e7e5 - b8c6 - a7a6";
    let notes = scene.run(game, sides, |note| *note == Note::Played("3... a6".into()));
    human.join().unwrap();
    assert_eq!(scene.moves(), "e7e5 b8c6 a7a6", "{notes:?}");
}

const BLACK: ByColor<bool> = ByColor {
    white: false,
    black: true,
};

fn scan_for_black() -> Start {
    Start::Scan(Hint {
        side: Some(Color::Black),
        turn: None,
    })
}

#[test]
fn black_continues_after_white_moved() {
    let scene = Scene::new(0);
    scene.world.lock().unwrap().game.play_uci("e2e4").unwrap();
    let played = |note: &Note| *note == Note::Played("1... e5".into());
    let notes = scene.run_from(scan_for_black(), "- e7e5", BLACK, played);
    assert_eq!(scene.moves(), "e7e5");
    let start = Note::Scanned {
        bottom: Color::White,
        turn: Color::Black,
    };
    assert_eq!(notes[0], start, "{notes:?}");
}

#[test]
fn continues_from_the_middle_of_a_game() {
    let scene = Scene::new(0);
    let before = "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 e1g1";
    for text in before.split_whitespace() {
        scene.world.lock().unwrap().game.play_uci(text).unwrap();
    }
    let played = |note: &Note| matches!(note, Note::Played(_));
    let notes = scene.run_from(scan_for_black(), "g8f6", BLACK, played);
    assert_eq!(scene.moves(), "g8f6", "{notes:?}");
}

/// Puts a different game on the board after some moves.
fn change_after(scene: &Scene, moves: usize, fen: &str, bottom: Color) {
    let world = scene.world.clone();
    let game = Game::from_fen(fen).unwrap();
    std::thread::spawn(move || {
        while world.lock().unwrap().moves.len() < moves {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(300));
        let mut world = world.lock().unwrap();
        world.game = game;
        world.bottom = bottom;
    });
}

const OTHER: &str = "4k3/ppp2ppp/8/3r4/8/2N5/PPP2PPP/4K3 b - - 0 1";
const WHITE: ByColor<bool> = ByColor {
    white: true,
    black: false,
};

#[test]
fn continues_live_with_the_pieces_at_the_bottom() {
    let scene = Scene::new(0);
    scene.flags.live.store(true, Ordering::Relaxed);
    change_after(&scene, 1, OTHER, Color::Black);
    let played = |note: &Note| matches!(note, Note::Played(text) if text.starts_with("1..."));
    let notes = scene.run_with(Turns, WHITE, played);
    assert_eq!(scene.moves(), "e2e4 d5d2", "{notes:?}");
    let start = Note::Scanned {
        bottom: Color::Black,
        turn: Color::Black,
    };
    assert!(notes.contains(&start), "{notes:?}");
}

#[test]
fn continues_live_in_a_new_game_with_the_other_color() {
    let scene = Scene::new(0);
    scene.flags.live.store(true, Ordering::Relaxed);
    let fen = "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1";
    change_after(&scene, 1, fen, Color::Black);
    let played = |note: &Note| matches!(note, Note::Played(text) if text.starts_with("1..."));
    let notes = scene.run_with(Turns, WHITE, played);
    assert_eq!(scene.moves(), "e2e4 d7d5", "{notes:?}");
}

#[test]
fn waits_at_a_different_position_without_the_live_choice() {
    let scene = Scene::new(0);
    change_after(&scene, 1, OTHER, Color::Black);
    let quit = scene.flags.quit.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        quit.store(true, Ordering::Relaxed);
    });
    let notes = scene.run_with(Turns, WHITE, |_| false);
    assert_eq!(scene.moves(), "e2e4", "{notes:?}");
    let scanned = |note: &Note| matches!(note, Note::Scanned { .. });
    assert!(!notes.iter().any(scanned), "{notes:?}");
}

/// The board shows a different game before the first move arrives.
struct Late(Arc<Mutex<World>>);

impl Mind for Late {
    fn think(&mut self, game: &Game) -> anyhow::Result<(Move, Duration)> {
        let answer = Turns.think(game)?;
        if game.position().board() == &Board::new() {
            let mut world = self.0.lock().unwrap();
            world.game = Game::from_fen(OTHER).unwrap();
            world.bottom = Color::Black;
        }
        Ok(answer)
    }

    fn new_game(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
}

#[test]
fn continues_live_if_the_board_changes_before_a_move() {
    let scene = Scene::new(0);
    scene.flags.live.store(true, Ordering::Relaxed);
    let end = |note: &Note| matches!(note, Note::Played(_) | Note::Paused);
    let notes = scene.run_with(Late(scene.world.clone()), WHITE, end);
    assert_eq!(scene.moves(), "d5d2", "{notes:?}");
}

#[test]
fn waits_live_if_the_other_side_moves_first() {
    let scene = Scene::new(0);
    scene.flags.live.store(true, Ordering::Relaxed);
    // The scan gives the first move to Black at the bottom.
    change_after(&scene, 1, &OTHER.replace(" b ", " w "), Color::Black);
    let world = scene.world.clone();
    let end = move |note: &Note| {
        if *note == Note::Waits {
            world.lock().unwrap().game.play_uci("e1f1").unwrap();
        }
        matches!(note, Note::Played(text) if text.contains("...")) || *note == Note::Paused
    };
    let notes = scene.run_with(Turns, WHITE, end);
    assert_eq!(scene.moves(), "e2e4 d5d2", "{notes:?}");
}
