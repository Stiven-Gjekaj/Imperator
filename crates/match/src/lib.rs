//! One game of chess between two players.
//!
//! This crate has no window, no network, and no clock of the system. The
//! caller gives the time with each call. A human, Imperator, a friend, and
//! Lichess all use the same [`Action`] and [`Event`].

mod clock;
mod saved;

pub use clock::TimeControl;
pub use saved::Saved;

use std::time::Duration;

use imperator_core::{Game, GameError};
use serde::{Deserialize, Serialize};
use shakmaty::{ByColor, Color, KnownOutcome, Move, Position};

use clock::Clocks;

/// What a player can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Play(Move),
    Resign,
    OfferDraw,
    AnswerDraw(bool),
    /// Asks to take back the last own move.
    AskTakeback,
    AnswerTakeback(bool),
}

/// What changed. The window and the network read these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Played {
        side: Color,
        play: Move,
        /// The time that the side has after the move.
        left: Option<Duration>,
    },
    DrawOffered(Color),
    DrawDeclined(Color),
    TakebackAsked(Color),
    TakebackDeclined(Color),
    /// The game has this number of moves again.
    TakenBack(usize),
    Ended(Ending),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Checkmate,
    Stalemate,
    /// No side can win with its pieces.
    Material,
    Repetition,
    FiftyMoves,
    Time,
    Resignation,
    Agreement,
    /// A player left and did not come back.
    Abandoned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ending {
    /// `None` is a draw.
    pub winner: Option<Color>,
    pub reason: Reason,
}

#[derive(Clone, Debug, thiserror::Error)]
pub enum MatchError {
    #[error(transparent)]
    Game(#[from] GameError),
    #[error("the game is at its end")]
    Over,
    #[error("the other side must move")]
    Turn,
    #[error("there is no offer to answer")]
    NoOffer,
    #[error("there is no move to take back")]
    NoMove,
    #[error("the clocks of the saved game do not agree with its moves")]
    Clocks,
}

/// A game with its clocks, its offers, and its result.
#[derive(Clone, Debug)]
pub struct Match {
    game: Game,
    clocks: Clocks,
    draw: Option<Color>,
    takeback: Option<Color>,
    ending: Option<Ending>,
}

impl Match {
    /// Starts a game. The two sides can have different clocks, for odds.
    /// `None` is a side with no clock.
    pub fn new(start: Game, controls: ByColor<Option<TimeControl>>) -> Match {
        let mut clocks = Clocks::new(controls);
        // The moves before the game, for example of an opening, use no time.
        let full = ByColor::new_with(|side| clocks.left(side, Duration::ZERO));
        let sides = start.positions()[..start.moves().len()].iter();
        let after: Vec<_> = sides.map(|position| *full.get(position.turn())).collect();
        clocks.restore(start.positions()[0].turn(), &after, full);
        let mut new = Match {
            clocks,
            game: start,
            draw: None,
            takeback: None,
            ending: None,
        };
        new.ending = new.final_position();
        new
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn turn(&self) -> Color {
        self.game.position().turn()
    }

    pub fn ending(&self) -> Option<Ending> {
        self.ending
    }

    pub fn controls(&self) -> ByColor<Option<TimeControl>> {
        self.clocks.controls()
    }

    /// The side that waits for an answer to its draw offer.
    pub fn draw_offer(&self) -> Option<Color> {
        self.draw
    }

    /// The side that waits for an answer to its takeback.
    pub fn takeback_offer(&self) -> Option<Color> {
        self.takeback
    }

    /// The time that a side has at `now`.
    pub fn left(&self, side: Color, now: Duration) -> Option<Duration> {
        self.clocks.left(side, now)
    }

    /// The time of the side after each move, for a PGN file.
    pub fn clocks(&self) -> Vec<Option<Duration>> {
        self.clocks.after_moves()
    }

    /// Stops the clocks, for example when a connection is lost.
    pub fn pause(&mut self, now: Duration) {
        self.clocks.stop(now);
    }

    /// Starts the clocks again.
    pub fn resume(&mut self, now: Duration) {
        if self.ending.is_none() && self.clock_runs() {
            self.clocks.start(self.turn(), now);
        }
    }

    /// Looks if a side has no more time. Call it often.
    pub fn tick(&mut self, now: Duration) -> Option<Event> {
        if self.ending.is_some() {
            return None;
        }
        let side = self.clocks.empty(now)?;
        // A side that cannot win does not win on time.
        let winner = !side;
        let can_win = !self.game.position().has_insufficient_material(winner);
        Some(self.end(
            Ending {
                winner: can_win.then_some(winner),
                reason: Reason::Time,
            },
            now,
        ))
    }

    /// Does what a side asks. The events are in the order in which they
    /// occur.
    pub fn act(
        &mut self,
        side: Color,
        action: Action,
        now: Duration,
    ) -> Result<Vec<Event>, MatchError> {
        if let Some(event) = self.tick(now) {
            return Ok(vec![event]);
        }
        if self.ending.is_some() {
            return Err(MatchError::Over);
        }
        match action {
            Action::Play(play) => self.play(side, play, now),
            Action::Resign => Ok(vec![self.end(
                Ending {
                    winner: Some(!side),
                    reason: Reason::Resignation,
                },
                now,
            )]),
            Action::OfferDraw if self.draw == Some(!side) => {
                self.act(side, Action::AnswerDraw(true), now)
            }
            Action::OfferDraw if self.draw == Some(side) => Ok(Vec::new()),
            Action::OfferDraw => {
                self.draw = Some(side);
                Ok(vec![Event::DrawOffered(side)])
            }
            Action::AnswerDraw(yes) => {
                self.draw
                    .take_if(|from| *from != side)
                    .ok_or(MatchError::NoOffer)?;
                Ok(vec![if yes {
                    self.end(
                        Ending {
                            winner: None,
                            reason: Reason::Agreement,
                        },
                        now,
                    )
                } else {
                    Event::DrawDeclined(side)
                }])
            }
            Action::AskTakeback => {
                self.before_last_move_of(side).ok_or(MatchError::NoMove)?;
                if self.takeback == Some(side) {
                    return Ok(Vec::new());
                }
                self.takeback = Some(side);
                Ok(vec![Event::TakebackAsked(side)])
            }
            Action::AnswerTakeback(yes) => {
                let from = self
                    .takeback
                    .take_if(|from| *from != side)
                    .ok_or(MatchError::NoOffer)?;
                if !yes {
                    return Ok(vec![Event::TakebackDeclined(side)]);
                }
                let moves = self.before_last_move_of(from).ok_or(MatchError::NoMove)?;
                Ok(vec![self.take_back_to(moves, now)])
            }
        }
    }

    /// Goes back to a number of moves with no question. This is for a game
    /// against Imperator. It also opens a finished game again.
    pub fn take_back_to(&mut self, moves: usize, now: Duration) -> Event {
        let moves = moves.min(self.game.moves().len());
        self.game = self.game.at(moves);
        self.clocks.back_to(moves);
        self.draw = None;
        self.takeback = None;
        self.ending = self.final_position();
        self.resume(now);
        Event::TakenBack(moves)
    }

    /// Ends the game because a player left.
    pub fn abandon(&mut self, side: Color, now: Duration) -> Result<Event, MatchError> {
        if self.ending.is_some() {
            return Err(MatchError::Over);
        }
        Ok(self.end(
            Ending {
                winner: Some(!side),
                reason: Reason::Abandoned,
            },
            now,
        ))
    }

    /// Takes a result from a server that has the last word, such as Lichess.
    pub fn conclude(&mut self, ending: Ending, now: Duration) -> Event {
        self.end(ending, now)
    }

    /// The number of moves before the last move of a side.
    pub fn before_last_move_of(&self, side: Color) -> Option<usize> {
        let back = if self.turn() == side { 2 } else { 1 };
        self.game.moves().len().checked_sub(back)
    }

    fn play(&mut self, side: Color, play: Move, now: Duration) -> Result<Vec<Event>, MatchError> {
        if side != self.turn() {
            return Err(MatchError::Turn);
        }
        self.game.play(play)?;
        self.clocks.moved(side, now);
        // A move is also the answer "no" to an offer of the other side.
        self.draw.take_if(|from| *from != side);
        self.takeback = None;
        let mut events = vec![Event::Played {
            side,
            play,
            left: self.left(side, now),
        }];
        if let Some(ending) = self.final_position() {
            events.push(self.end(ending, now));
        } else if self.clock_runs() {
            self.clocks.start(!side, now);
        }
        Ok(events)
    }

    /// The clocks start after the first move of each side.
    fn clock_runs(&self) -> bool {
        self.game.moves().len() >= 2
    }

    fn end(&mut self, ending: Ending, now: Duration) -> Event {
        self.clocks.stop(now);
        self.draw = None;
        self.takeback = None;
        self.ending = Some(ending);
        Event::Ended(ending)
    }

    fn final_position(&self) -> Option<Ending> {
        let outcome = self.game.outcome()?;
        let position = self.game.position();
        let reason = if position.is_checkmate() {
            Reason::Checkmate
        } else if position.is_stalemate() {
            Reason::Stalemate
        } else if position.is_insufficient_material() {
            Reason::Material
        } else if self.game.repetitions() >= 3 {
            Reason::Repetition
        } else {
            Reason::FiftyMoves
        };
        let winner = match outcome {
            KnownOutcome::Decisive { winner } => Some(winner),
            KnownOutcome::Draw => None,
        };
        Some(Ending { winner, reason })
    }
}

#[cfg(test)]
mod tests;
