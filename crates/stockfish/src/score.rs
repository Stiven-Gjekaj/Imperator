//! The evaluation of a position.

use std::cmp::Ordering;
use std::fmt;

/// A score for the side to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    Centipawns(i32),
    /// The number of moves to a checkmate. A negative number means that the
    /// side to move loses. Zero means that it has lost.
    Mate(i32),
}

impl Score {
    /// The share of the points that a human gets from here, from 0 to 1.
    ///
    /// Lichess measured this curve on its games.
    pub fn expectation(self) -> f32 {
        match self {
            Score::Centipawns(cp) => 1.0 / (1.0 + (-0.003_682_08 * cp as f32).exp()),
            Score::Mate(moves) if moves > 0 => 1.0,
            Score::Mate(_) => 0.0,
        }
    }

    /// The same score for the other side.
    pub fn flip(self) -> Score {
        match self {
            Score::Centipawns(cp) => Score::Centipawns(-cp),
            Score::Mate(moves) => Score::Mate(-moves),
        }
    }

    /// A number that grows when the score is better. A short mate is better
    /// than a long one, and a long defeat is better than a short one.
    fn rank(self) -> i64 {
        const MATE: i64 = 1 << 40;
        match self {
            Score::Centipawns(cp) => cp.into(),
            Score::Mate(moves) if moves > 0 => MATE - i64::from(moves),
            Score::Mate(moves) => -MATE - i64::from(moves),
        }
    }
}

impl Ord for Score {
    fn cmp(&self, other: &Score) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl PartialOrd for Score {
    fn partial_cmp(&self, other: &Score) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Score {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Score::Centipawns(cp) => format!("{:+.2}", f64::from(*cp) / 100.0),
            Score::Mate(moves) => format!("#{moves}"),
        };
        f.pad(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_the_scores_from_bad_to_good() {
        let scores = [
            Score::Mate(-1),
            Score::Mate(-9),
            Score::Centipawns(-900),
            Score::Centipawns(0),
            Score::Centipawns(900),
            Score::Mate(9),
            Score::Mate(1),
        ];
        assert!(scores.is_sorted());
    }

    #[test]
    fn an_equal_position_gives_half_of_the_points() {
        assert_eq!(Score::Centipawns(0).expectation(), 0.5);
        assert_eq!(Score::Mate(3).expectation(), 1.0);
        assert_eq!(Score::Mate(-3).expectation(), 0.0);
        let score = Score::Centipawns(150);
        let sum = score.expectation() + score.flip().expectation();
        assert!((sum - 1.0).abs() < 1e-6);
    }
}
