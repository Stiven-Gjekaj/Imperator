//! Gives the time that a human takes for a move.
//!
//! The logarithm of the time is a weighted sum of some facts about the
//! position and the clock, plus a random part. The weights come from human
//! games. `scripts/fit_timing.py` calculates them.

use std::time::Duration;

use imperator_core::Game;
use rand::Rng;
use rand_distr::{Distribution, Normal};
use serde::Deserialize;
use shakmaty::{Move, Role};

/// The facts that change the time of a human.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Situation {
    pub elo: u16,
    /// The number of moves of the two sides before this one.
    pub ply: usize,
    pub legal_moves: usize,
    /// How much the probable human moves vary. At 0, all humans play the same
    /// move.
    pub entropy: f32,
    /// The change of the expected points since the last move of this side.
    pub swing: f32,
    pub recapture: bool,
    /// The clock at the start of the game, the clock now, and the increment.
    pub start: Duration,
    pub left: Duration,
    pub increment: Duration,
}

/// The number of facts that the model uses.
pub const FACTS: usize = 9;
/// The names of the facts, in the order of [`Situation::facts`].
pub const NAMES: [&str; FACTS] = [
    "one",
    "entropy",
    "legal_moves",
    "swing",
    "recapture",
    "opening",
    "clock_used",
    "budget",
    "elo",
];

impl Situation {
    /// The numbers that the model multiplies with its weights.
    pub fn facts(&self) -> [f32; FACTS] {
        let left = self.left.as_secs_f32().max(0.1);
        let start = self.start.as_secs_f32().max(left);
        let budget = left / 40.0 + self.increment.as_secs_f32();
        [
            1.0,
            self.entropy,
            (self.legal_moves.max(1) as f32).ln(),
            self.swing.abs(),
            f32::from(u8::from(self.recapture)),
            (1.0 - self.ply as f32 / 20.0).max(0.0),
            (left / start).ln(),
            budget.ln(),
            f32::from(self.elo) / 1000.0 - 1.5,
        ]
    }
}

/// The entropy of some probabilities, in nats.
pub fn entropy(chances: impl IntoIterator<Item = f32>) -> f32 {
    let parts = chances.into_iter().filter(|p| *p > 0.0);
    parts.map(|p| -p * p.ln()).sum()
}

/// True if a move takes back on the square of the last capture.
pub fn recaptures(game: &Game, m: Move) -> bool {
    let takes = |m: Move| m.is_capture().then(|| m.to());
    game.moves().last().is_some_and(|last| {
        takes(*last).is_some() && takes(*last) == takes(m) && m.role() != Role::King
    })
}

#[derive(Clone, Debug, Deserialize)]
pub struct Model {
    weights: [f32; FACTS],
    /// The standard deviation of the random part.
    deviation: f32,
}

impl Default for Model {
    fn default() -> Model {
        serde_json::from_str(include_str!("../model.json")).expect("a test reads this file")
    }
}

impl Model {
    /// The time that half of the humans need.
    pub fn median(&self, situation: &Situation) -> Duration {
        self.time(situation, 0.0)
    }

    /// The time for one move.
    pub fn sample(&self, situation: &Situation, random: &mut impl Rng) -> Duration {
        let normal = Normal::new(0.0, self.deviation).expect("the deviation is a number");
        self.time(situation, normal.sample(random))
    }

    fn time(&self, situation: &Situation, random: f32) -> Duration {
        // A human sees a forced move immediately.
        if situation.legal_moves <= 1 {
            return Duration::from_secs_f32(0.4 * (random * 0.5).exp()).min(situation.left / 8);
        }
        let facts = situation.facts();
        let sum: f32 = facts
            .iter()
            .zip(self.weights)
            .map(|(fact, w)| fact * w)
            .sum();
        let seconds = (sum + random).exp().min(86_400.0);
        // One move never takes a large part of the clock.
        Duration::from_secs_f32(seconds).min(situation.left / 8 + situation.increment / 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;
    use shakmaty::Position;

    fn situation() -> Situation {
        Situation {
            elo: 1500,
            ply: 30,
            legal_moves: 30,
            entropy: 1.5,
            swing: 0.0,
            recapture: false,
            start: Duration::from_secs(300),
            left: Duration::from_secs(200),
            increment: Duration::ZERO,
        }
    }

    #[test]
    fn a_difficult_position_takes_more_time() {
        let model = Model::default();
        let difficult = Situation {
            entropy: 2.5,
            ..situation()
        };
        assert!(model.median(&difficult) > model.median(&situation()));
    }

    #[test]
    fn a_recapture_and_a_forced_move_are_fast() {
        let model = Model::default();
        let recapture = Situation {
            recapture: true,
            entropy: 0.2,
            ..situation()
        };
        let forced = Situation {
            legal_moves: 1,
            ..situation()
        };
        assert!(model.median(&recapture) < model.median(&situation()) / 2);
        assert!(model.median(&forced) < Duration::from_millis(500));
    }

    #[test]
    fn the_clock_never_runs_out() {
        let model = Model::default();
        let mut random = StdRng::seed_from_u64(1);
        for start in [1, 60, 300, 5400] {
            let mut left = Duration::from_secs(start);
            for ply in 0..300 {
                let now = Situation {
                    start: Duration::from_secs(start),
                    left,
                    ply,
                    ..situation()
                };
                let time = model.sample(&now, &mut random);
                assert!(time < left, "{start} {ply}");
                left -= time;
            }
        }
    }

    #[test]
    fn finds_a_recapture() {
        let mut game = Game::default();
        for m in ["e2e4", "d7d5", "e4d5"] {
            game.play_uci(m).unwrap();
        }
        let find = |text: &str| {
            let legal = game.position().legal_moves();
            let found = legal.iter().find(|m| {
                let uci = m.to_uci(shakmaty::CastlingMode::Standard);
                uci.to_string() == text
            });
            *found.unwrap()
        };
        assert!(recaptures(&game, find("d8d5")));
        assert!(!recaptures(&game, find("g8f6")));
    }

    #[test]
    fn one_sure_move_has_no_entropy() {
        assert_eq!(entropy([1.0, 0.0]), 0.0);
        assert!((entropy([0.5, 0.5]) - 2f32.ln()).abs() < 1e-6);
    }
}
