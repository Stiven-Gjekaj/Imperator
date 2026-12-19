//! The time that a GUI gives for a move.

use std::time::Duration;

use shakmaty::Color;

/// The part of the clock that the engine never uses, because the GUI also
/// needs time to read the answer.
const MARGIN: Duration = Duration::from_millis(50);

/// When the engine must answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wait {
    /// The GUI gave no limit.
    #[default]
    None,
    /// The engine must answer only after `stop`.
    Stop,
    /// The time for this move.
    Exactly(Duration),
    Clock(Clock),
}

/// The clocks of the two sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    pub white: Option<Duration>,
    pub black: Option<Duration>,
    pub white_increment: Duration,
    pub black_increment: Duration,
    pub moves_to_go: Option<u32>,
}

impl Clock {
    pub fn left(&self, side: Color) -> Option<Duration> {
        side.fold_wb(self.white, self.black)
    }

    pub fn increment(&self, side: Color) -> Duration {
        side.fold_wb(self.white_increment, self.black_increment)
    }
}

impl Wait {
    /// The longest time that a search can take.
    pub fn limit(&self, side: Color) -> Option<Duration> {
        let shortest = Duration::from_millis(5);
        match self {
            Wait::None | Wait::Stop => None,
            Wait::Exactly(time) => Some(time.saturating_sub(MARGIN).max(shortest)),
            Wait::Clock(clock) => {
                let left = clock.left(side)?.saturating_sub(MARGIN);
                let moves = clock.moves_to_go.unwrap_or(25).clamp(1, 25);
                let share = left / moves + clock.increment(side) / 2;
                Some(share.min(left / 2).max(shortest))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(left: u64, increment: u64, moves_to_go: Option<u32>) -> Wait {
        Wait::Clock(Clock {
            white: Some(Duration::from_millis(left)),
            white_increment: Duration::from_millis(increment),
            moves_to_go,
            ..Clock::default()
        })
    }

    #[test]
    fn a_search_never_uses_all_of_the_clock() {
        for left in [10, 100, 1000, 60_000] {
            for moves in [None, Some(0), Some(1), Some(40)] {
                let limit = clock(left, 5000, moves).limit(Color::White).unwrap();
                assert!(limit <= Duration::from_millis((left / 2).max(5)));
            }
        }
    }

    #[test]
    fn a_clock_that_is_not_there_gives_no_limit() {
        assert_eq!(clock(1000, 0, None).limit(Color::Black), None);
        assert_eq!(Wait::Stop.limit(Color::White), None);
    }
}
