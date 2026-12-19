//! Follows a game on pictures that the test draws.

use image::{Rgba, RgbaImage, imageops};
use imperator_core::Game;
use imperator_vision::{Grid, Seen, Templates, Tracker};
use shakmaty::{Board, Color, Piece, Position, Square};

const SIZE: u32 = 48;

struct Scene {
    templates: Templates,
    pieces: Vec<(Piece, RgbaImage)>,
}

impl Scene {
    /// Cuts the pieces out of a screenshot, so that the test can draw them.
    fn new() -> Scene {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/boards/");
        let image = image::open(format!("{folder}burnett-brown.png")).unwrap();
        let image = image.into_rgba8();
        let grid = Grid::find(&image).unwrap();
        let (templates, _) = Templates::cut(&image, &grid).unwrap();
        let name = std::thread::current().name().unwrap().replace("::", "-");
        let target = std::env::temp_dir().join(format!("imperator-{}-{name}", std::process::id()));
        templates.save(&target).unwrap();
        let load = |square| {
            let piece = Board::new().piece_at(square)?;
            let color = piece.color.fold_wb("white", "black");
            let role = format!("{:?}", piece.role).to_lowercase();
            let image = image::open(target.join(format!("{color}-{role}.png"))).unwrap();
            let filter = imageops::FilterType::Triangle;
            let image = imageops::resize(&image.into_rgba8(), SIZE, SIZE, filter);
            Some((piece, image))
        };
        let pieces = Square::ALL.into_iter().filter_map(load).collect();
        std::fs::remove_dir_all(&target).unwrap();
        Scene { templates, pieces }
    }

    fn draw(&self, board: &Board, bottom: Color) -> RgbaImage {
        let mut image = RgbaImage::from_fn(SIZE * 8, SIZE * 8, |x, y| {
            let light = (x / SIZE + y / SIZE).is_multiple_of(2);
            Rgba(if light {
                [240, 217, 181, 255]
            } else {
                [181, 136, 99, 255]
            })
        });
        for (square, piece) in board.clone() {
            let (_, picture) = self.pieces.iter().find(|(p, _)| *p == piece).unwrap();
            let (x, y) = grid().center(square, bottom);
            let corner = |v: f32| (v as u32 - SIZE / 2).into();
            imageops::overlay(&mut image, picture, corner(x), corner(y));
        }
        image
    }

    fn tracker(&self, bottom: Color) -> Tracker {
        Tracker::new(self.templates.clone(), grid(), bottom, Game::default())
    }
}

fn grid() -> Grid {
    Grid {
        left: 0.0,
        top: 0.0,
        width: SIZE as f32,
        height: SIZE as f32,
    }
}

/// Shows a picture two times, because the program waits for an equal one.
fn show(tracker: &mut Tracker, image: &RgbaImage) -> Seen {
    assert_eq!(tracker.see(image.clone()), Seen::Moving);
    let seen = tracker.see(image.clone());
    if !matches!(seen, Seen::Unclear) {
        assert_eq!(tracker.see(image.clone()), Seen::Same);
    }
    seen
}

#[test]
fn follows_a_game_from_the_two_sides() {
    let scene = Scene::new();
    // The game has the two castlings, an en passant capture, and a promotion.
    let moves = "e2e4 c7c5 g1f3 d7d5 e4e5 f7f5 e5f6 c8g4 f1e2 b8c6 e1g1 d8d6 \
                 f6g7 e8c8 g7h8q c8b8";
    for bottom in Color::ALL {
        let mut tracker = scene.tracker(bottom);
        let mut game = Game::default();
        assert_eq!(
            show(&mut tracker, &scene.draw(&Board::new(), bottom)),
            Seen::Same
        );
        for text in moves.split_whitespace() {
            let m = game.play_uci(text).unwrap();
            let image = scene.draw(game.position().board(), bottom);
            assert_eq!(show(&mut tracker, &image), Seen::Played(vec![m]), "{text}");
        }
        assert_eq!(tracker.game().fen(), game.fen());
    }
}

#[test]
fn a_piece_in_the_hand_is_unclear_until_it_lands() {
    let scene = Scene::new();
    let mut tracker = scene.tracker(Color::White);
    show(&mut tracker, &scene.draw(&Board::new(), Color::White));
    let mut board = Board::new();
    let pawn = board.remove_piece_at(Square::E2).unwrap();
    let image = scene.draw(&board, Color::White);
    assert_eq!(show(&mut tracker, &image), Seen::Unclear);
    board.set_piece_at(Square::E4, pawn);
    let seen = show(&mut tracker, &scene.draw(&board, Color::White));
    assert!(matches!(seen, Seen::Played(moves) if moves.len() == 1));
    assert_eq!(tracker.game().position().turn(), Color::Black);
}

#[test]
fn sees_that_a_new_game_starts() {
    let scene = Scene::new();
    let mut tracker = scene.tracker(Color::White);
    let mut game = Game::default();
    for text in ["e2e4", "e7e5", "g1f3"] {
        game.play_uci(text).unwrap();
        show(
            &mut tracker,
            &scene.draw(game.position().board(), Color::White),
        );
    }
    assert_eq!(tracker.game().moves().len(), 3);
    let seen = show(&mut tracker, &scene.draw(&Board::new(), Color::White));
    assert_eq!(seen, Seen::NewGame);
    assert!(tracker.game().moves().is_empty());
}

#[test]
fn a_covered_board_is_unclear() {
    let scene = Scene::new();
    let mut tracker = scene.tracker(Color::White);
    let image = scene.draw(&Board::new(), Color::White);
    show(&mut tracker, &image);
    let covered = RgbaImage::from_pixel(image.width(), image.height(), Rgba([250; 4]));
    assert_eq!(show(&mut tracker, &covered), Seen::Unclear);
    assert_eq!(show(&mut tracker, &image), Seen::Same);
}
