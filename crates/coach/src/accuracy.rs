//! The accuracy of a player.

use serde::{Deserialize, Serialize};

use crate::phase::Phase;
use crate::review::{MoveReview, Side};

/// The accuracy of one move from the points that it costs, from 0 to 100.
///
/// Lichess published this curve.
pub fn of(cost: f32) -> f32 {
    (103.1668 * (-4.354_415 * cost).exp() - 3.1669).clamp(0.0, 100.0)
}

/// The mean accuracy of the moves. A phase with no move has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Accuracy {
    pub all: Option<f32>,
    pub opening: Option<f32>,
    pub middle: Option<f32>,
    pub end: Option<f32>,
}

impl Accuracy {
    pub(crate) fn of(moves: &[MoveReview], side: Side) -> Accuracy {
        let mean = |phase: Option<Phase>| {
            let chosen: Vec<f32> = moves
                .iter()
                .filter(|m| m.side == side && phase.is_none_or(|phase| m.phase == phase))
                .map(|m| m.accuracy)
                .collect();
            (!chosen.is_empty()).then(|| chosen.iter().sum::<f32>() / chosen.len() as f32)
        };
        Accuracy {
            all: mean(None),
            opening: mean(Some(Phase::Opening)),
            middle: mean(Some(Phase::Middle)),
            end: mean(Some(Phase::End)),
        }
    }

    pub fn phase(&self, phase: Phase) -> Option<f32> {
        match phase {
            Phase::Opening => self.opening,
            Phase::Middle => self.middle,
            Phase::End => self.end,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::Setup;
    use crate::review::tests::review;

    #[test]
    fn a_move_that_costs_nothing_is_perfect() {
        assert!(of(0.0) > 99.99);
        assert_eq!(of(1.0), 0.0);
        assert!((of(0.1) - 63.6).abs() < 0.1);
    }

    #[test]
    fn each_side_has_its_own_accuracy() {
        let steps = [("e2e4", [0, 0]), ("e7e5", [0, 500]), ("d2d4", [500, 500])];
        let found = review("e2e4 f7f6 d2d4", Setup::default(), &steps).accuracy;
        assert!(found.white.all.unwrap() > 99.0);
        assert!(found.black.all.unwrap() < 50.0);
        assert_eq!(found.black.opening, found.black.all);
        assert_eq!(found.black.middle, None);
    }
}
