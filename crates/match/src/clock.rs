//! The clocks of the two sides.

use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use shakmaty::{ByColor, Color};

/// The time at the start, and the time that each move adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TimeControl {
    pub start: Duration,
    pub increment: Duration,
}

impl std::fmt::Display for TimeControl {
    /// Writes the form of a PGN file, for example `300+3`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}+{}", self.start.as_secs(), self.increment.as_secs())
    }
}

impl FromStr for TimeControl {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<TimeControl, &'static str> {
        let (start, increment) = text.split_once('+').unwrap_or((text, "0"));
        let seconds = |text: &str| text.trim().parse().map(Duration::from_secs);
        match (seconds(start), seconds(increment)) {
            (Ok(start), Ok(increment)) if !start.is_zero() => Ok(TimeControl { start, increment }),
            _ => Err("write the time as seconds + seconds, for example 300+3"),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Clocks {
    controls: ByColor<Option<TimeControl>>,
    left: ByColor<Option<Duration>>,
    /// The side whose clock runs, and the time when it started.
    runs: Option<(Color, Duration)>,
    /// The clocks of the two sides before each move and now.
    history: Vec<ByColor<Option<Duration>>>,
    movers: Vec<Color>,
}

impl Clocks {
    pub fn new(controls: ByColor<Option<TimeControl>>) -> Clocks {
        let left = controls.map(|control| control.map(|control| control.start));
        Clocks {
            controls,
            left,
            runs: None,
            history: vec![left],
            movers: Vec::new(),
        }
    }

    pub fn controls(&self) -> ByColor<Option<TimeControl>> {
        self.controls
    }

    pub fn left(&self, side: Color, now: Duration) -> Option<Duration> {
        let left = (*self.left.get(side))?;
        Some(match self.runs {
            Some((runs, since)) if runs == side => left.saturating_sub(now.saturating_sub(since)),
            _ => left,
        })
    }

    pub fn start(&mut self, side: Color, now: Duration) {
        self.stop(now);
        self.runs = Some((side, now));
    }

    pub fn stop(&mut self, now: Duration) {
        if let Some((side, _)) = self.runs {
            *self.left.get_mut(side) = self.left(side, now);
            self.runs = None;
        }
    }

    /// The side whose time is at its end.
    pub fn empty(&self, now: Duration) -> Option<Color> {
        let (side, _) = self.runs?;
        (self.left(side, now)? == Duration::ZERO).then_some(side)
    }

    pub fn moved(&mut self, side: Color, now: Duration) {
        let ran = self.runs.is_some();
        self.stop(now);
        if let (true, Some(left), Some(control)) = (
            ran,
            self.left.get_mut(side).as_mut(),
            self.controls.get(side),
        ) {
            *left += control.increment;
        }
        self.history.push(self.left);
        self.movers.push(side);
    }

    pub fn back_to(&mut self, moves: usize) {
        self.history.truncate(moves + 1);
        self.movers.truncate(moves);
        self.left = self.history[moves];
        self.runs = None;
    }

    pub fn after_moves(&self) -> Vec<Option<Duration>> {
        let after = self.history.iter().skip(1);
        after
            .zip(&self.movers)
            .map(|(left, side)| *left.get(*side))
            .collect()
    }

    /// Puts back the clocks of a saved game.
    pub fn restore(
        &mut self,
        first: Color,
        after: &[Option<Duration>],
        now: ByColor<Option<Duration>>,
    ) {
        let mut side = first;
        for time in after {
            let mut left = *self.history.last().expect("the first clocks are there");
            *left.get_mut(side) = *time;
            self.history.push(left);
            self.movers.push(side);
            side = !side;
        }
        self.left = now;
    }
}
