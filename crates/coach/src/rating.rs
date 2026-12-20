//! Finds the level of a player from the moves of some games.
//!
//! For each level, Maia-3 gives the probability of each move. The level that
//! makes the moves most probable is the best guess.

use std::sync::LazyLock;

use imperator_analysis::Cancel;
use imperator_core::Game;
use imperator_maia::{Maia, MaiaError};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Position};

use crate::review::Side;

/// The levels that the code asks Maia-3 about. They cover its training range.
pub const LEVELS: [u16; 6] = [600, 1000, 1400, 1800, 2200, 2600];

/// One careless move must not decide the result.
const FLOOR: f32 = 1e-3;
/// A cancel waits for one run of the network.
const PART: usize = 16;

/// The number of moves before a move, and the logarithm of its probability for
/// each of [`LEVELS`].
pub type MoveEvidence = (usize, [f32; LEVELS.len()]);

/// How probable the moves of one player in one game are at each level.
///
/// It is small, so each review keeps it. Thus a rating of many games needs no
/// new analysis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    /// The moves with a choice. A forced move tells nothing.
    pub moves: u32,
    /// The logarithm of the probability of all moves, for each of [`LEVELS`].
    pub levels: [f32; LEVELS.len()],
}

impl Evidence {
    fn of(moves: &[MoveEvidence]) -> Evidence {
        let mut levels = [0.0; LEVELS.len()];
        for (_, chances) in moves {
            for (sum, chance) in levels.iter_mut().zip(chances) {
                *sum += chance;
            }
        }
        Evidence {
            moves: moves.len() as u32,
            levels,
        }
    }
}

/// How probable each move of one side is.
///
/// Returns `None` if it was cancelled. The rating of the opponent is the same
/// level, because a known rating of the opponent tells too much.
pub fn moves(
    maia: &mut Maia,
    game: &Game,
    side: Color,
    cancel: &Cancel,
) -> Result<Option<Vec<MoveEvidence>>, MaiaError> {
    let plies: Vec<usize> = (0..game.moves().len())
        .filter(|&ply| {
            let position = &game.positions()[ply];
            position.turn() == side && position.legal_moves().len() > 1
        })
        .collect();
    let mut found: Vec<_> = plies
        .iter()
        .map(|&ply| (ply, [0.0; LEVELS.len()]))
        .collect();
    let requests: Vec<(usize, usize)> = (0..plies.len())
        .flat_map(|index| (0..LEVELS.len()).map(move |level| (index, level)))
        .collect();
    for part in requests.chunks(PART) {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let games: Vec<(&[Chess], u16, u16)> = part
            .iter()
            .map(|&(index, level)| {
                let positions = &game.positions()[..=plies[index]];
                (positions, LEVELS[level], LEVELS[level])
            })
            .collect();
        for (&(index, level), prediction) in part.iter().zip(maia.predict_all(&games)?) {
            let played = game.moves()[plies[index]];
            let chance = prediction.moves.iter().find(|(m, _)| *m == played);
            found[index].1[level] = chance.map_or(0.0, |(_, chance)| *chance).max(FLOOR).ln();
        }
    }
    Ok(Some(found))
}

/// The evidence of one game for [`rate`]. Returns `None` if it was cancelled.
pub fn evidence(
    maia: &mut Maia,
    game: &Game,
    side: Side,
    cancel: &Cancel,
) -> Result<Option<Evidence>, MaiaError> {
    let found = moves(maia, game, side.into(), cancel)?;
    Ok(found.map(|moves| Evidence::of(&moves)))
}

/// What the games of a player tell about the level.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Rating {
    /// The range is too wide to be useful.
    NotEnough {
        games: usize,
        /// Absent if no number of games gives a useful range.
        needed: Option<usize>,
    },
    /// The rating is in the range for about 80 percent of the players.
    Found {
        games: usize,
        elo: u16,
        low: u16,
        high: u16,
    },
}

/// Finds the rating from the games of one player, with the oldest game first.
///
/// It uses the last [`MOST`] games. The scale is the blitz rating of Lichess,
/// and the evidence can come from the 5M or the 79M model of Maia-3.
///
/// For a player below 1200, the rating is often too high. In the test, the
/// range contained the true rating of fewer than 60 percent of them.
pub fn rate(games: &[Evidence]) -> Rating {
    static MODEL: LazyLock<Model> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../rating.json")).expect("a test reads this file")
    });
    MODEL.rate(games)
}

/// The test of the parameters has no result for more games.
pub const MOST: usize = 10;

/// A normal distribution has 80 percent of its values in this number of
/// deviations.
const RANGE: f64 = 1.281_551_6;

/// The parameters from `scripts/fit_rating.py`.
#[derive(Deserialize)]
struct Model {
    center: f64,
    deviation: f64,
    power: f64,
    shift: f64,
    slope: f64,
    floor: f64,
    scale: f64,
    /// The smallest number of games with a useful range.
    games: Option<usize>,
}

impl Model {
    fn rate(&self, games: &[Evidence]) -> Rating {
        let known: Vec<&Evidence> = games.iter().filter(|game| game.moves > 0).collect();
        let known = &known[known.len().saturating_sub(MOST)..];
        let games = known.len();
        if self.games.is_none_or(|needed| games < needed) {
            let needed = self.games;
            return Rating::NotEnough { games, needed };
        }
        let sums: [f64; LEVELS.len()] =
            std::array::from_fn(|i| known.iter().map(|game| f64::from(game.levels[i])).sum());
        let (mean, variance) = self.guess(&sums);
        let elo = self.center + self.shift + self.slope * (mean - self.center);
        let part = RANGE * (self.floor.powi(2) + self.scale * variance).sqrt();
        let round = |value: f64| value.round() as u16;
        Rating::Found {
            games,
            elo: round(elo),
            low: round(elo - part),
            high: round(elo + part),
        }
    }

    /// The mean and the variance of the level after the games.
    fn guess(&self, sums: &[f64; LEVELS.len()]) -> (f64, f64) {
        let logs: Vec<(f64, f64)> = (400..=2800)
            .step_by(20)
            .map(|level| {
                let level = f64::from(level);
                let prior = (level - self.center) / self.deviation;
                (
                    level,
                    self.power * between(sums, level) - 0.5 * prior * prior,
                )
            })
            .collect();
        let most = logs.iter().fold(f64::MIN, |most, (_, log)| most.max(*log));
        let chances = || logs.iter().map(|(level, log)| (level, (log - most).exp()));
        let all: f64 = chances().map(|(_, chance)| chance).sum();
        let mean = chances().map(|(level, chance)| level * chance).sum::<f64>() / all;
        let variance = chances()
            .map(|(level, chance)| (level - mean).powi(2) * chance)
            .sum::<f64>();
        (mean, variance / all)
    }
}

/// The polynomial through the values at [`LEVELS`].
fn between(values: &[f64; LEVELS.len()], level: f64) -> f64 {
    let levels = LEVELS.map(f64::from);
    (0..levels.len())
        .map(|i| {
            let others = levels.iter().filter(|&&other| other != levels[i]);
            let weight: f64 = others
                .map(|other| (level - other) / (levels[i] - other))
                .product();
            weight * values[i]
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: Model = Model {
        center: 1500.0,
        deviation: 400.0,
        power: 0.8,
        shift: 20.0,
        slope: 0.9,
        floor: 100.0,
        scale: 1.5,
        games: Some(2),
    };

    fn game(levels: [f32; 6]) -> Evidence {
        Evidence { moves: 30, levels }
    }

    fn two() -> [Evidence; 2] {
        [
            game([-62.0, -57.0, -55.0, -54.5, -55.5, -58.0]),
            game([-40.0, -38.5, -38.0, -38.2, -39.0, -41.0]),
        ]
    }

    /// The expected values are from `predict` in `scripts/fit_rating.py`.
    #[test]
    fn the_rating_is_the_same_as_in_the_script() {
        let games = two();
        // 1609.9 and 314.97 * 1.28155.
        let expected = Rating::Found {
            games: 2,
            elo: 1610,
            low: 1206,
            high: 2014,
        };
        assert_eq!(MODEL.rate(&games), expected);
        let one = Model {
            games: Some(1),
            ..MODEL
        };
        // 1634.7 and 345.21 * 1.28155.
        let expected = Rating::Found {
            games: 1,
            elo: 1635,
            low: 1192,
            high: 2077,
        };
        assert_eq!(one.rate(&games[..1]), expected);
    }

    #[test]
    fn a_few_games_give_no_rating() {
        let expected = Rating::NotEnough {
            games: 1,
            needed: Some(2),
        };
        assert_eq!(MODEL.rate(&two()[..1]), expected);
        let never = Model {
            games: None,
            ..MODEL
        };
        let expected = Rating::NotEnough {
            games: 2,
            needed: None,
        };
        assert_eq!(never.rate(&two()), expected);
    }

    #[test]
    fn a_game_with_no_choice_does_not_count() {
        let games = [two()[0], Evidence::default()];
        let expected = Rating::NotEnough {
            games: 1,
            needed: Some(2),
        };
        assert_eq!(MODEL.rate(&games), expected);
    }

    #[test]
    fn only_the_last_games_count() {
        let [old, new] = two();
        let recent = vec![new; MOST];
        let all: Vec<Evidence> = [vec![old; 5], recent.clone()].concat();
        assert_eq!(MODEL.rate(&all), MODEL.rate(&recent));
    }

    #[test]
    fn the_levels_give_the_direction() {
        let weak = game([-30.0, -32.0, -35.0, -39.0, -44.0, -50.0]);
        let strong = game([-50.0, -44.0, -39.0, -35.0, -32.0, -30.0]);
        let elo = |game| match MODEL.rate(&[game; 3]) {
            Rating::Found { elo, low, high, .. } => {
                assert!(low < elo && elo < high);
                elo
            }
            other => panic!("{other:?}"),
        };
        assert!(elo(weak) < 1100 && elo(strong) > 1900);
    }

    #[test]
    fn the_file_with_the_parameters_is_valid() {
        rate(&[]);
    }
}
