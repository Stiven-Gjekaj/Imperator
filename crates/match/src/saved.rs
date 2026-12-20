//! The form of a game on the disk.

use std::time::Duration;

use imperator_core::Game;
use serde::{Deserialize, Serialize};
use shakmaty::{ByColor, CastlingMode, Color};

use crate::{Ending, Match, MatchError, Reason, TimeControl};

/// All that is necessary to continue a game after a crash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    /// The first position.
    pub fen: String,
    /// The moves in UCI notation.
    pub moves: Vec<String>,
    /// The time controls of White and Black.
    pub controls: [Option<TimeControl>; 2],
    /// The time of the side after each move.
    pub clocks: Vec<Option<Duration>>,
    /// The time of White and Black when the program saved the game.
    pub left: [Option<Duration>; 2],
    /// `white`, `black`, or `draw`, with the reason. `None` is a game that
    /// is not complete.
    pub ending: Option<(String, Reason)>,
}

impl Match {
    pub fn save(&self, now: Duration) -> Saved {
        let controls = self.controls();
        Saved {
            fen: self.game().at(0).fen(),
            moves: self
                .game()
                .moves()
                .iter()
                .map(|m| m.to_uci(CastlingMode::Standard).to_string())
                .collect(),
            controls: [controls.white, controls.black],
            clocks: self.clocks(),
            left: [self.left(Color::White, now), self.left(Color::Black, now)],
            ending: self.ending().map(|ending| {
                let winner = match ending.winner {
                    Some(Color::White) => "white",
                    Some(Color::Black) => "black",
                    None => "draw",
                };
                (winner.to_string(), ending.reason)
            }),
        }
    }

    /// Opens a saved game. The clocks do not run before [`Match::resume`].
    pub fn open(saved: &Saved) -> Result<Match, MatchError> {
        if saved.clocks.len() != saved.moves.len() {
            return Err(MatchError::Clocks);
        }
        let start = Game::from_fen(&saved.fen)?;
        let first = shakmaty::Position::turn(start.position());
        let [white, black] = saved.controls;
        let mut new = Match::new(start, ByColor { white, black });
        for m in &saved.moves {
            new.game.play_uci(m)?;
        }
        let [white, black] = saved.left;
        new.clocks
            .restore(first, &saved.clocks, ByColor { white, black });
        new.ending = match &saved.ending {
            Some((winner, reason)) => Some(Ending {
                winner: match winner.as_str() {
                    "white" => Some(Color::White),
                    "black" => Some(Color::Black),
                    _ => None,
                },
                reason: *reason,
            }),
            None => new.final_position(),
        };
        Ok(new)
    }
}
