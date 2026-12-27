//! The human players that the program plays.

use std::str::FromStr;
use std::time::Duration;

use imperator_brain::{Brain, Player};
use imperator_core::{Elo, Game};
use imperator_timing::{Model, Situation, entropy, recaptures};
use shakmaty::{ByColor, Move, Position};

use crate::Mind;

/// The longest search of Stockfish.
const SEARCH: Duration = Duration::from_secs(2);
/// The mouse needs about this time for a move.
const MOUSE: Duration = Duration::from_millis(700);

/// The time for one side, and the time that each move adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub start: Duration,
    pub increment: Duration,
}

impl FromStr for Clock {
    type Err = &'static str;

    /// Reads the form of a PGN file, for example `300+3`.
    fn from_str(text: &str) -> Result<Clock, &'static str> {
        let (start, increment) = text.split_once('+').unwrap_or((text, "0"));
        let seconds = |text: &str| text.trim().parse().map(Duration::from_secs);
        match (seconds(start), seconds(increment)) {
            (Ok(start), Ok(increment)) if !start.is_zero() => Ok(Clock { start, increment }),
            _ => Err("write the time as seconds + seconds, for example 300+3"),
        }
    }
}

/// One human or two, with one brain.
pub struct Players {
    brain: Brain,
    levels: ByColor<Elo>,
    /// `None` plays without a wait.
    clock: Option<Clock>,
    timing: Model,
    /// The program does not read a clock on the screen. It counts the time
    /// that its own players use.
    left: ByColor<Duration>,
    /// The expected points at the last move of each side.
    points: ByColor<Option<f32>>,
}

impl Players {
    pub fn new(brain: Brain, levels: ByColor<Elo>, clock: Option<Clock>) -> Players {
        let left = clock.map_or(Duration::ZERO, |clock| clock.start);
        Players {
            brain,
            levels,
            clock,
            timing: Model::default(),
            left: ByColor::new_with(|_| left),
            points: ByColor::new_with(|_| None),
        }
    }
}

impl Mind for Players {
    fn think(&mut self, game: &Game) -> anyhow::Result<(Move, Duration)> {
        let side = game.position().turn();
        let player = Player {
            elo: *self.levels.get(side),
            opponent: *self.levels.get(!side),
            temperature: 1.0,
            left: None,
        };
        let choice = self.brain.choose(game, player, Some(SEARCH))?;
        let points = choice.prediction.value.expectation();
        let last = self.points.get_mut(side).replace(points).unwrap_or(points);
        let Some(clock) = self.clock else {
            return Ok((choice.play, Duration::ZERO));
        };
        let moves = &choice.prediction.moves;
        let left = self.left.get_mut(side);
        let time = self.timing.sample(
            &Situation {
                elo: player.elo.get(),
                ply: game.moves().len(),
                legal_moves: moves.len(),
                entropy: entropy(moves.iter().map(|(_, chance)| *chance)),
                swing: points - last,
                recapture: recaptures(game, choice.play),
                start: clock.start,
                left: *left,
                increment: clock.increment,
            },
            &mut rand::rng(),
        );
        *left = left.saturating_sub(time.max(MOUSE)) + clock.increment;
        Ok((choice.play, time.saturating_sub(MOUSE)))
    }

    fn new_game(&mut self) -> anyhow::Result<()> {
        if let Some(clock) = self.clock {
            self.left = ByColor::new_with(|_| clock.start);
        }
        self.points = ByColor::new_with(|_| None);
        Ok(self.brain.new_game()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_clock() {
        let clock = |start, increment| Clock {
            start: Duration::from_secs(start),
            increment: Duration::from_secs(increment),
        };
        assert_eq!("300+3".parse(), Ok(clock(300, 3)));
        assert_eq!("60".parse(), Ok(clock(60, 0)));
        for text in ["", "0+1", "5:00", "300+"] {
            assert!(text.parse::<Clock>().is_err(), "{text}");
        }
    }
}
