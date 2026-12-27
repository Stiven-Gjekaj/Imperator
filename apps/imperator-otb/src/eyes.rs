//! The two threads that look at the board.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, bounded};
use image::RgbaImage;
use imperator_core::Game;
use imperator_vision::{
    Area, CaptureError, Grid, Hint, Screen, Seen, Templates, Tracker, jump, other_turn, read, scan,
};
use shakmaty::{Board, Color, Move, Position};

use crate::Flags;

/// The time between two pictures.
const PERIOD: Duration = Duration::from_millis(40);
/// The time between two pictures of the full screen.
const SEARCH: Duration = Duration::from_millis(250);
/// The program tells nobody about a board that is not clear for a shorter
/// time. A hand or a dialog causes this in each game.
const PATIENCE: Duration = Duration::from_millis(1500);

/// Where the board is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The part of the screen with the board.
    pub area: Area,
    /// The place of the board in a picture of the area.
    pub grid: Grid,
    /// The number of pixels in a row of the picture.
    pub pixels: u32,
    pub bottom: Color,
}

/// The position at the start.
#[derive(Clone, Debug)]
pub enum Start {
    /// The board must show the last position of this game, or the first
    /// position of a game.
    Game(Game),
    /// The program takes the position that the board shows.
    Scan(Hint),
}

impl From<Game> for Start {
    fn from(game: Game) -> Start {
        Start::Game(game)
    }
}

/// What changed on the board.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// The program found the board, or found it at a different place.
    Found,
    /// The position on the board is the start of the game. It can also replace
    /// a game before it, see [`Flags::live`].
    Scanned,
    Played(Vec<Move>),
    NewGame,
    /// The board does not show a position of the game.
    Unclear,
    /// The board shows the position of the game again.
    Clear,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub what: What,
    pub game: Game,
    pub place: Place,
}

/// The threads stop when this has no more users, or at [`Flags::quit`].
pub type Eyes = Receiver<Result<Event, CaptureError>>;

/// The area for the next picture. `None` is the full screen.
type Target = Arc<Mutex<Option<Area>>>;

/// Starts to look at a screen.
pub fn open(
    screen: impl Screen + Send + 'static,
    templates: Templates,
    start: impl Into<Start>,
    flags: Flags,
) -> Eyes {
    let target = Target::default();
    let (pictures, seen) = bounded(1);
    let (events, eyes) = bounded(16);
    let full = screen.area();
    let reader = Reader {
        templates,
        start: start.into(),
        scanned: None,
        full,
        target: target.clone(),
        flags: flags.clone(),
        tracker: None,
        unclear: None,
        told: false,
        events: events.clone(),
    };
    std::thread::spawn(move || capture(screen, &target, &flags, &pictures, &events));
    std::thread::spawn(move || reader.run(&seen));
    eyes
}

type Picture = (Option<Area>, RgbaImage);

fn capture(
    mut screen: impl Screen,
    target: &Target,
    flags: &Flags,
    pictures: &Sender<Picture>,
    events: &Sender<Result<Event, CaptureError>>,
) {
    // A piece that a player holds over a square is not a move.
    let held = || flags.button.load(Ordering::Relaxed);
    while !flags.stopped() {
        let start = Instant::now();
        let area = *target.lock().expect("no thread panics with the lock");
        if !held() {
            match screen.capture(area) {
                Ok(_) if held() => {}
                Ok(image) => {
                    if pictures.send((area, image)).is_err() {
                        return;
                    }
                }
                Err(error) => {
                    let _ = events.send(Err(error));
                    return;
                }
            }
        }
        let period = if area.is_some() { PERIOD } else { SEARCH };
        std::thread::sleep(period.saturating_sub(start.elapsed()));
    }
}

struct Reader {
    templates: Templates,
    start: Start,
    /// The result of the last scan. A piece that moves can give a wrong one,
    /// so the program waits for two equal results.
    scanned: Option<(Color, Game)>,
    full: Area,
    target: Target,
    flags: Flags,
    tracker: Option<(Tracker, Place)>,
    /// The time since the board is not clear.
    unclear: Option<Instant>,
    /// The main thread knows that the board is not clear.
    told: bool,
    events: Sender<Result<Event, CaptureError>>,
}

impl Reader {
    fn run(mut self, pictures: &Receiver<Picture>) {
        for (area, image) in pictures {
            // A picture can be older than the last change of the target.
            if area != *self.target.lock().expect("no thread panics with the lock") {
                continue;
            }
            let what = match area {
                None => self.search(&image).or_else(|| self.tell()),
                Some(_) => self.follow(image),
            };
            let sure = what.as_ref().is_some_and(|what| *what != What::Unclear);
            if let Some(what) = what
                && let Some((tracker, place)) = &self.tracker
            {
                let event = Event {
                    what,
                    game: tracker.game().clone(),
                    place: *place,
                };
                if self.events.send(Ok(event)).is_err() {
                    return;
                }
            }
            // The main thread must get the new position before this.
            if sure {
                self.flags.doubt.store(false, Ordering::Relaxed);
            }
        }
    }

    fn look_at(&self, area: Option<Area>) {
        *self.target.lock().expect("no thread panics with the lock") = area;
    }

    /// Tells the main thread one time that the board is not clear.
    fn tell(&mut self) -> Option<What> {
        (!std::mem::replace(&mut self.told, true)).then_some(What::Unclear)
    }

    /// Looks for the board on the full screen.
    fn search(&mut self, image: &RgbaImage) -> Option<What> {
        let last = self.scanned.take();
        let grid = Grid::find(image)?;
        let game = match (&self.tracker, &self.start) {
            (Some((tracker, _)), _) => tracker.game().clone(),
            (None, Start::Game(game)) => game.clone(),
            (None, Start::Scan(hint)) => {
                let now = scan(image, &grid, &self.templates, *hint)?;
                return self.take(image, grid, last, now);
            }
        };
        let shows = |board: &Board| {
            [Color::White, Color::Black]
                .into_iter()
                .find(|bottom| read(image, &grid, *bottom, &self.templates).as_ref() == Ok(board))
        };
        let (bottom, game, what) = if let Some(bottom) = shows(game.position().board()) {
            (bottom, game, Some(What::Found))
        } else if let Some(bottom) = shows(&Board::new()) {
            (bottom, Game::default(), Some(What::NewGame))
        } else if let Some(now) = self.different(image, &grid) {
            return self.take(image, grid, last, now);
        } else {
            // The players can make a move while the program looks for the
            // board. A tracker finds it.
            let bottom = self.tracker.as_ref()?.1.bottom;
            read(image, &grid, bottom, &self.templates).ok()?;
            (bottom, game, None)
        };
        self.watch(image, grid, bottom, game);
        self.told &= what.is_none();
        what
    }

    /// Finds a position that is not from the game, if the program can continue
    /// from it.
    fn different(&self, image: &RgbaImage, grid: &Grid) -> Option<(Color, Game)> {
        let (tracker, place) = self.tracker.as_ref()?;
        if !self.flags.live() {
            return None;
        }
        let corrected = read(image, grid, place.bottom, &self.templates)
            .ok()
            .and_then(|board| other_turn(tracker.game(), &board))
            .map(|game| (place.bottom, game));
        let before = (place.bottom, tracker.game());
        corrected.or_else(|| jump(image, grid, &self.templates, before))
    }

    /// Starts from a position if the picture before this one shows it too.
    fn take(
        &mut self,
        image: &RgbaImage,
        grid: Grid,
        last: Option<(Color, Game)>,
        (bottom, game): (Color, Game),
    ) -> Option<What> {
        let same =
            last.is_some_and(|(side, old)| side == bottom && old.positions() == game.positions());
        if !same {
            self.scanned = Some((bottom, game));
            return None;
        }
        self.watch(image, grid, bottom, game);
        self.told = false;
        Some(What::Scanned)
    }

    /// Follows the game on the part of the screen with the board.
    fn watch(&mut self, image: &RgbaImage, grid: Grid, bottom: Color, game: Game) {
        let (area, grid) = self.full.around(&grid, image.width());
        let scale = image.width() as f32 / self.full.width as f32;
        let place = Place {
            area,
            grid,
            pixels: (area.width as f32 * scale).round() as u32,
            bottom,
        };
        let tracker = Tracker::new(self.templates.clone(), grid, bottom, game);
        self.tracker = Some((tracker, place));
        self.look_at(Some(area));
    }

    fn follow(&mut self, image: RgbaImage) -> Option<What> {
        let (tracker, _) = self.tracker.as_mut()?;
        match tracker.see(image) {
            Seen::Moving => None,
            Seen::Same => {
                self.unclear = None;
                self.flags.doubt.store(false, Ordering::Relaxed);
                std::mem::take(&mut self.told).then_some(What::Clear)
            }
            Seen::Played(moves) => {
                self.unclear = None;
                self.told = false;
                Some(What::Played(moves))
            }
            Seen::NewGame => {
                self.unclear = None;
                self.told = false;
                Some(What::NewGame)
            }
            Seen::Unclear => {
                self.flags.doubt.store(true, Ordering::Relaxed);
                let since = *self.unclear.get_or_insert_with(Instant::now);
                if since.elapsed() < PATIENCE {
                    return None;
                }
                // The window can be at a different place now.
                self.unclear = None;
                self.look_at(None);
                None
            }
        }
    }
}
