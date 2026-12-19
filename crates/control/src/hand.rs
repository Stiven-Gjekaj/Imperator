//! Plays a move on the board with the mouse.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use imperator_vision::{Area, Grid};
use rand::RngExt;
use rand::rngs::StdRng;
use shakmaty::{CastlingMode, Color, Move, Role, Square};

use crate::path::{near, path, step};
use crate::{Mouse, MouseError, Point};

/// The squares that the mouse goes to for a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gesture {
    pub from: Square,
    pub to: Square,
    pub promotion: Option<Role>,
}

impl Gesture {
    /// For castling, the king goes two squares.
    pub fn of(m: Move) -> Option<Gesture> {
        match m.to_uci(CastlingMode::Standard) {
            shakmaty::uci::UciMove::Normal {
                from,
                to,
                promotion,
            } => Some(Gesture {
                from,
                to,
                promotion,
            }),
            _ => None,
        }
    }
}

/// How the mouse moves a piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Drag,
    /// A click on the piece, then a click on the square.
    Clicks,
}

/// 1 is the speed of a human. A larger number is faster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed(pub f32);

/// The pieces of the dialog, from the last rank to the middle.
const CHOICES: [Role; 4] = [Role::Queen, Role::Knight, Role::Rook, Role::Bishop];

/// A mouse that knows the place of the board.
pub struct Hand<M> {
    mouse: M,
    speed: Speed,
    random: StdRng,
    /// The user wants the mouse back.
    stop: Arc<AtomicBool>,
}

impl<M: Mouse> Hand<M> {
    pub fn new(mouse: M, speed: Speed, random: StdRng, stop: Arc<AtomicBool>) -> Hand<M> {
        Hand {
            mouse,
            speed,
            random,
            stop,
        }
    }

    /// Makes a move on the board. `grid` is the place of the board in a
    /// picture of `area` with `pixels` pixels in a row.
    pub fn play(
        &mut self,
        gesture: Gesture,
        method: Method,
        bottom: Color,
        (area, grid, pixels): (Area, Grid, u32),
    ) -> Result<(), MouseError> {
        let place = |square: Square| area.point(grid.center(square, bottom), pixels);
        let size = grid.width * area.width as f32 / pixels as f32;
        let from = near(place(gesture.from), size, &mut self.random);
        let to = near(place(gesture.to), size, &mut self.random);
        self.go(from, size)?;
        self.mouse.press()?;
        self.pause(0.05);
        match method {
            Method::Drag => {
                if let Err(error) = self.go(to, size) {
                    // A piece that goes back to its square makes no move.
                    let _ = self.mouse.move_to(from);
                    let _ = self.mouse.release();
                    return Err(error);
                }
            }
            Method::Clicks => {
                self.mouse.release()?;
                self.pause(0.08);
                self.go(to, size)?;
                self.mouse.press()?;
            }
        }
        self.pause(0.04);
        self.mouse.release()?;
        if let Some(role) = gesture.promotion {
            let index = CHOICES.iter().position(|r| *r == role).unwrap_or(0);
            let way = if u32::from(gesture.to.rank()) == 7 {
                -8
            } else {
                8
            };
            let square = gesture.to.offset(way * index as i32);
            let choice = place(square.unwrap_or(gesture.to));
            self.pause(0.25);
            let choice = near(choice, size, &mut self.random);
            self.go(choice, size)?;
            self.mouse.press()?;
            self.pause(0.04);
            self.mouse.release()?;
        }
        Ok(())
    }

    fn go(&mut self, to: Point, size: f32) -> Result<(), MouseError> {
        let from = self.mouse.place()?;
        for point in path(from, to, size, self.speed.0, &mut self.random) {
            if self.stop.load(Ordering::Relaxed) {
                return Err(MouseError::Stopped);
            }
            self.mouse.move_to(point)?;
            self.mouse.wait(step(self.speed.0));
        }
        Ok(())
    }

    /// Waits for about this number of seconds.
    fn pause(&mut self, seconds: f32) {
        let seconds = seconds * self.random.random_range(0.7..1.5) / self.speed.0;
        self.mouse.wait(Duration::from_secs_f32(seconds));
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use shakmaty::{Chess, Position};

    use super::*;

    /// Writes down the place of each press and release.
    #[derive(Default)]
    struct Recorder {
        place: Point,
        events: Vec<(bool, Point)>,
        held: usize,
        stop: Option<(usize, Arc<AtomicBool>)>,
    }

    impl Mouse for &mut Recorder {
        fn place(&mut self) -> Result<Point, MouseError> {
            Ok(self.place)
        }

        fn move_to(&mut self, to: Point) -> Result<(), MouseError> {
            self.place = to;
            if let Some((count, stop)) = &self.stop
                && !self.events.is_empty()
            {
                // The hand has the piece.
                self.held += 1;
                stop.store(self.held == *count, Ordering::Relaxed);
            }
            Ok(())
        }

        fn press(&mut self) -> Result<(), MouseError> {
            self.events.push((true, self.place));
            Ok(())
        }

        fn release(&mut self) -> Result<(), MouseError> {
            self.events.push((false, self.place));
            Ok(())
        }

        fn wait(&mut self, _: Duration) {}
    }

    const AREA: Area = Area {
        x: 100,
        y: 200,
        width: 400,
        height: 400,
    };

    /// The board has two pixels for each unit, so a square has 50 units.
    const GRID: Grid = Grid {
        left: 0.0,
        top: 0.0,
        width: 100.0,
        height: 100.0,
    };

    fn play(
        recorder: &mut Recorder,
        gesture: Gesture,
        method: Method,
        bottom: Color,
    ) -> Result<(), MouseError> {
        let stop = recorder
            .stop
            .as_ref()
            .map(|s| s.1.clone())
            .unwrap_or_default();
        let random = StdRng::seed_from_u64(5);
        Hand::new(recorder, Speed(1.0), random, stop).play(
            gesture,
            method,
            bottom,
            (AREA, GRID, 800),
        )
    }

    /// The column and the row of a place, from the top left of the board.
    fn cell((x, y): Point) -> (i32, i32) {
        (((x - 100.0) / 50.0) as i32, ((y - 200.0) / 50.0) as i32)
    }

    const PAWN: Gesture = Gesture {
        from: Square::E2,
        to: Square::E4,
        promotion: None,
    };

    #[test]
    fn a_drag_presses_on_the_piece_and_releases_on_the_target() {
        for (bottom, from, to) in [
            (Color::White, (4, 6), (4, 4)),
            (Color::Black, (3, 1), (3, 3)),
        ] {
            let mut recorder = Recorder::default();
            play(&mut recorder, PAWN, Method::Drag, bottom).unwrap();
            let cells: Vec<_> = recorder
                .events
                .iter()
                .map(|(p, at)| (*p, cell(*at)))
                .collect();
            assert_eq!(cells, [(true, from), (false, to)]);
        }
    }

    #[test]
    fn the_clicks_do_not_hold_the_piece() {
        let mut recorder = Recorder::default();
        play(&mut recorder, PAWN, Method::Clicks, Color::White).unwrap();
        let cells: Vec<_> = recorder
            .events
            .iter()
            .map(|(p, at)| (*p, cell(*at)))
            .collect();
        assert_eq!(
            cells,
            [
                (true, (4, 6)),
                (false, (4, 6)),
                (true, (4, 4)),
                (false, (4, 4))
            ]
        );
    }

    #[test]
    fn a_promotion_chooses_the_piece() {
        let mut recorder = Recorder::default();
        let gesture = Gesture {
            from: Square::B7,
            to: Square::A8,
            promotion: Some(Role::Rook),
        };
        play(&mut recorder, gesture, Method::Drag, Color::White).unwrap();
        assert_eq!(cell(recorder.events[1].1), (0, 0));
        assert_eq!(cell(recorder.events[3].1), (0, 2));
    }

    #[test]
    fn a_stop_puts_the_piece_back() {
        let mut recorder = Recorder {
            stop: Some((5, Arc::default())),
            ..Recorder::default()
        };
        let result = play(&mut recorder, PAWN, Method::Drag, Color::White);
        assert!(matches!(result, Err(MouseError::Stopped)), "{result:?}");
        let [(true, from), (false, to)] = recorder.events[..] else {
            panic!("{:?}", recorder.events);
        };
        assert_eq!(from, to);
    }

    #[test]
    fn the_king_goes_two_squares_to_castle() {
        let fen = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
        let game = imperator_core::Game::from_fen(fen).unwrap();
        let position: &Chess = game.position();
        let castles = position.legal_moves().into_iter().filter(|m| m.is_castle());
        let targets: Vec<Square> = castles.filter_map(Gesture::of).map(|g| g.to).collect();
        assert!(targets.contains(&Square::G1) && targets.contains(&Square::C1));
    }
}
