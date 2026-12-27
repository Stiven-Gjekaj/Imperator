//! The loop that plays a game.

use std::fmt;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crossbeam_channel::RecvTimeoutError;
use imperator_control::{Gesture, Hand, Method, Mouse, MouseError};
use imperator_core::Game;
use shakmaty::{ByColor, Color, KnownOutcome, Move, Position, san::SanPlus};

use crate::{Eyes, Flags, Place, What};

/// Something that chooses moves.
pub trait Mind {
    /// Returns a move and the time that the player thinks about it.
    fn think(&mut self, game: &Game) -> anyhow::Result<(Move, Duration)>;
    fn new_game(&mut self) -> anyhow::Result<()>;
}

/// Something that the user wants to know.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// There is no board on the screen for some seconds.
    NoBoard,
    Found(Color),
    /// The program continues from the position on the board.
    Scanned {
        bottom: Color,
        turn: Color,
    },
    /// A move in standard notation, with its number.
    Played(String),
    NewGame,
    Over(KnownOutcome),
    Unclear,
    Clear,
    /// The board did not take a move of the program.
    Refused(String),
    /// The board does not take a move after a scan, so the other side moves.
    Waits,
    Paused,
    Resumed,
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Note::NoBoard => write!(
                f,
                "I do not see the board. Show the full board with the position of the \
                 game, and use the correct theme. On macOS, permit this program in System \
                 Settings, Privacy & Security, Screen Recording."
            ),
            Note::Found(bottom) => {
                let name = bottom.fold_wb("White", "Black");
                write!(f, "I see the board. {name} is at the bottom.")
            }
            Note::Scanned { bottom, turn } => {
                let bottom = bottom.fold_wb("White", "Black");
                let turn = turn.fold_wb("White", "Black");
                write!(
                    f,
                    "I continue from the position on the board. {bottom} is at the bottom, \
                     and {turn} moves next."
                )
            }
            Note::Played(text) => f.write_str(text),
            Note::NewGame => f.write_str("A new game starts."),
            Note::Over(outcome) => write!(f, "The game is over: {outcome}"),
            Note::Unclear => f.write_str(
                "The board does not show a position of this game. I wait until it does.",
            ),
            Note::Clear => f.write_str("I see the position again."),
            Note::Refused(m) => write!(
                f,
                "The board does not take the move {m}. Press Escape to try again, or make \
                 the move yourself."
            ),
            Note::Waits => f.write_str(
                "The board does not take my move. I wait for the move of the other side.",
            ),
            Note::Paused => f.write_str("Pause. Press Escape to continue."),
            Note::Resumed => f.write_str("I continue."),
        }
    }
}

/// The longest wait for an event.
const TICK: Duration = Duration::from_millis(30);
/// The board must show a move of the program after this time.
const ANSWER: Duration = Duration::from_millis(1500);
/// The time until the program tells that it sees no board.
const NO_BOARD: Duration = Duration::from_secs(5);

/// A move that waits for its time.
struct Plan {
    play: Move,
    due: Instant,
}

/// The game on the screen, and the players that the program controls.
pub struct Table<M, B, N> {
    eyes: Eyes,
    hand: Hand<M>,
    mind: B,
    /// The sides that the program plays.
    sides: ByColor<bool>,
    method: Method,
    flags: Flags,
    note: N,
    game: Game,
    place: Option<Place>,
    unclear: bool,
    over: bool,
    /// A picture gave the position, so the side that moves next is a guess.
    guess: bool,
    /// The guess was wrong. The other side moves.
    waits: bool,
    /// Counts the changes of the position.
    changes: usize,
    /// The time of the last change.
    since: Instant,
    plan: Option<Plan>,
    finished: usize,
}

impl<M: Mouse, B: Mind, N: FnMut(Note)> Table<M, B, N> {
    pub fn new(
        eyes: Eyes,
        hand: Hand<M>,
        mind: B,
        sides: ByColor<bool>,
        method: Method,
        flags: Flags,
        note: N,
    ) -> Table<M, B, N> {
        Table {
            eyes,
            hand,
            mind,
            sides,
            method,
            flags,
            note,
            game: Game::default(),
            place: None,
            unclear: false,
            over: false,
            guess: false,
            waits: false,
            changes: 0,
            since: Instant::now(),
            plan: None,
            finished: 0,
        }
    }

    /// Plays until the user stops the program, or until this number of games
    /// is over. Returns the last game.
    pub fn run(mut self, games: Option<usize>) -> anyhow::Result<Game> {
        let start = Instant::now();
        let (mut warned, mut paused) = (false, false);
        while !self.flags.stopped() && games.is_none_or(|games| self.finished < games) {
            let wait = self.plan.as_ref().map_or(TICK, |plan| {
                plan.due.saturating_duration_since(Instant::now()).min(TICK)
            });
            // An event that ends the doubt comes before the end of the doubt.
            let doubts = self.flags.doubts();
            self.look(wait)?;
            if !warned && self.place.is_none() && start.elapsed() > NO_BOARD {
                warned = true;
                (self.note)(Note::NoBoard);
            }
            if paused != self.flags.paused() {
                paused = !paused;
                // The person can ask for the same move again.
                self.waits = false;
                (self.note)(if paused { Note::Paused } else { Note::Resumed });
            }
            if !paused && !doubts {
                self.step()?;
            }
        }
        // The two threads stop too.
        self.flags.quit.store(true, Ordering::Relaxed);
        Ok(self.game)
    }

    /// Waits for an event, and then takes all events that are there.
    fn look(&mut self, wait: Duration) -> anyhow::Result<()> {
        let mut event = match self.eyes.recv_timeout(wait) {
            Ok(event) => Some(event?),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) if self.flags.stopped() => None,
            Err(error) => anyhow::bail!("the program cannot see the screen: {error}"),
        };
        while let Some(now) = event {
            let first = self.place.replace(now.place).is_none();
            if first {
                // The first move of the program starts its time now.
                self.since = Instant::now();
            }
            let new = matches!(now.what, What::NewGame | What::Scanned);
            // A program with the two sides keeps them.
            if new && !first && self.flags.live() && self.sides.white != self.sides.black {
                let bottom = now.place.bottom;
                self.sides = ByColor::new_with(|side| side == bottom);
            }
            self.unclear = now.what == What::Unclear;
            let scanned = now.what == What::Scanned;
            match now.what {
                What::Found => (self.note)(Note::Found(now.place.bottom)),
                What::Scanned => {
                    if !first {
                        self.mind.new_game()?;
                    }
                    (self.note)(Note::Scanned {
                        bottom: now.place.bottom,
                        turn: now.game.position().turn(),
                    });
                }
                What::Clear => (self.note)(Note::Clear),
                What::Unclear => (self.note)(Note::Unclear),
                What::NewGame => {
                    self.mind.new_game()?;
                    (self.note)(Note::NewGame);
                }
                What::Played(moves) => {
                    let first = now.game.moves().len() - moves.len();
                    for (index, &m) in moves.iter().enumerate() {
                        let text = describe(&now.game, first + index, m);
                        (self.note)(Note::Played(text));
                    }
                }
            }
            if now.game.positions() != self.game.positions() {
                self.plan = None;
                self.changes += 1;
                self.waits = false;
                self.guess = self.flags.live() && scanned;
                self.since = Instant::now();
            }
            self.game = now.game;
            let over = self.game.outcome();
            if let Some(outcome) = over
                && !self.over
            {
                self.finished += 1;
                (self.note)(Note::Over(outcome));
            }
            self.over = over.is_some();
            event = self.eyes.try_recv().ok().transpose()?;
        }
        Ok(())
    }

    /// Thinks, or plays if it is time.
    fn step(&mut self) -> anyhow::Result<()> {
        let side = self.game.position().turn();
        let Some(place) = self.place else {
            return Ok(());
        };
        if self.unclear || self.over || self.waits || !*self.sides.get(side) {
            return Ok(());
        }
        let Some(plan) = &self.plan else {
            let (play, time) = self.mind.think(&self.game)?;
            let due = self.since + time;
            self.plan = Some(Plan { play, due });
            return Ok(());
        };
        if Instant::now() < plan.due {
            return Ok(());
        }
        let play = plan.play;
        self.act(play, place)
    }

    /// Makes a move, and looks at the board to be sure.
    fn act(&mut self, play: Move, place: Place) -> anyhow::Result<()> {
        let Some(gesture) = Gesture::of(play) else {
            anyhow::bail!("the mouse cannot make the move {play}");
        };
        let before = self.changes;
        for method in [self.method, Method::Clicks] {
            let place = (place.area, place.grid, place.pixels, place.bottom);
            match self
                .hand
                .play(gesture, method, place.3, (place.0, place.1, place.2))
            {
                Err(MouseError::Stopped) => return Ok(()),
                result => result?,
            }
            let end = Instant::now() + ANSWER;
            let mut doubts = false;
            while Instant::now() < end && !self.flags.stopped() {
                doubts = self.flags.doubts();
                self.look(TICK)?;
                if self.changes != before {
                    return Ok(());
                }
            }
            // It is not safe to click on a board that is not clear.
            if self.unclear || doubts || self.flags.paused() {
                return Ok(());
            }
            tracing::warn!(%play, ?method, "the board did not take the move");
        }
        if self.guess {
            self.waits = true;
            (self.note)(Note::Waits);
            return Ok(());
        }
        self.flags.pause.store(true, Ordering::Relaxed);
        let text = describe(&self.game, self.game.moves().len(), play);
        (self.note)(Note::Refused(text));
        Ok(())
    }
}

/// Writes the move with an index in a game, for example `12... Nf6`.
fn describe(game: &Game, index: usize, m: Move) -> String {
    let position = game.positions()[index].clone();
    let number = position.fullmoves();
    let dots = position.turn().fold_wb(".", "...");
    format!("{number}{dots} {}", SanPlus::from_move(position, m))
}
