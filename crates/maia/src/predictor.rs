//! The moves that a human of some rating plays.

use std::num::NonZeroUsize;
use std::path::Path;

use imperator_core::game::key;
use lru::LruCache;
use shakmaty::{Chess, Move, Position};

use crate::MaiaError;
use crate::encode::{move_index, recent};
use crate::network::{self, Network, Provider};

/// The chances of the side to move in a game between humans.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub loss: f32,
    pub draw: f32,
    pub win: f32,
}

#[derive(Clone, Debug)]
pub struct Prediction {
    /// Each legal move with its probability. The most probable move is first.
    pub moves: Vec<(Move, f32)>,
    pub value: Value,
}

/// The network can read each rating, but it learned from this range.
const RATINGS: std::ops::RangeInclusive<u16> = 600..=2600;
const CACHE: NonZeroUsize = NonZeroUsize::new(4096).unwrap();

/// Maia-3 with a cache.
pub struct Maia {
    network: Network,
    cache: LruCache<(Vec<u64>, u16, u16), Prediction>,
}

impl Maia {
    /// Loads the best model in a folder.
    pub fn from_folder(folder: &Path, provider: Provider) -> Result<Maia, MaiaError> {
        Maia::from_file(&network::find(folder)?, provider)
    }

    pub fn from_file(path: &Path, provider: Provider) -> Result<Maia, MaiaError> {
        Ok(Maia {
            network: Network::load(path, provider)?,
            cache: LruCache::new(CACHE),
        })
    }

    /// The moves of a human with the rating `elo_self` against a human with
    /// the rating `elo_oppo`. The last position is the position now.
    ///
    /// A rating outside of the training range becomes the nearest one in it.
    #[tracing::instrument(level = "debug", skip_all)]
    pub fn predict(
        &mut self,
        positions: &[Chess],
        elo_self: u16,
        elo_oppo: u16,
    ) -> Result<Prediction, MaiaError> {
        let clamp = |elo: u16| elo.clamp(*RATINGS.start(), *RATINGS.end());
        let (elo_self, elo_oppo) = (clamp(elo_self), clamp(elo_oppo));
        let seen = if self.network.sees_history() {
            recent(positions)
        } else {
            &positions[positions.len().saturating_sub(1)..]
        };
        let keys = (seen.iter().map(key).collect(), elo_self, elo_oppo);
        if let Some(prediction) = self.cache.get(&keys) {
            return Ok(prediction.clone());
        }
        let output = self.network.run(seen, elo_self.into(), elo_oppo.into())?;
        let position = seen.last().ok_or(MaiaError::Shape)?;
        let legal = position.legal_moves();
        let logits: Vec<f32> = legal
            .iter()
            .map(|&m| output.moves[move_index(m, position.turn())])
            .collect();
        let mut moves: Vec<_> = legal.into_iter().zip(softmax(&logits)).collect();
        moves.sort_by(|a, b| b.1.total_cmp(&a.1));
        let [loss, draw, win] = softmax(&output.value)[..] else {
            return Err(MaiaError::Shape);
        };
        let prediction = Prediction {
            moves,
            value: Value { loss, draw, win },
        };
        self.cache.put(keys, prediction.clone());
        Ok(prediction)
    }
}

fn softmax(logits: &[f32]) -> Vec<f32> {
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let powers: Vec<f32> = logits.iter().map(|logit| (logit - max).exp()).collect();
    let sum: f32 = powers.iter().sum();
    powers.iter().map(|power| power / sum).collect()
}

/// Changes how much a player varies. A temperature below 1 makes probable
/// moves more probable. At 0, only the most probable move stays.
pub fn with_temperature(moves: &[(Move, f32)], temperature: f32) -> Vec<(Move, f32)> {
    let logits: Vec<f32> = moves
        .iter()
        .map(|(_, p)| p.max(f32::MIN_POSITIVE).ln() / temperature.max(1e-3))
        .collect();
    moves
        .iter()
        .map(|(m, _)| *m)
        .zip(softmax(&logits))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moves(probabilities: &[f32]) -> Vec<(Move, f32)> {
        let legal = Chess::default().legal_moves();
        legal
            .into_iter()
            .zip(probabilities.iter().copied())
            .collect()
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn softmax_accepts_large_logits() {
        let out = softmax(&[1000.0, 1000.0]);
        assert!(close(out[0], 0.5) && close(out[1], 0.5));
    }

    #[test]
    fn temperature_1_changes_nothing() {
        let out = with_temperature(&moves(&[0.7, 0.3]), 1.0);
        assert!(close(out[0].1, 0.7) && close(out[1].1, 0.3));
    }

    #[test]
    fn a_low_temperature_prefers_the_probable_move() {
        let out = with_temperature(&moves(&[0.7, 0.3]), 0.5);
        assert!(close(out[0].1, 0.49 / 0.58));
        let zero = with_temperature(&moves(&[0.6, 0.4]), 0.0);
        assert!(close(zero[0].1, 1.0));
    }

    #[test]
    fn a_high_temperature_makes_the_moves_more_equal() {
        let out = with_temperature(&moves(&[0.8, 0.2]), 2.0);
        assert!(close(out[0].1, 2.0 / 3.0));
    }
}
