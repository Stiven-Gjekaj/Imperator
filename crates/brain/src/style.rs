//! How a level plays.

use imperator_core::Elo;
use serde::{Deserialize, Serialize};

use crate::policy::ENGINE;

/// The numbers that set the strength of a level.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    /// Above 1, the moves vary more than the moves of a human at this level.
    pub temperature: f32,
    /// The cost of a bad move. At 0, the level does not use Stockfish.
    pub sf_weight: f32,
    /// The chance that a move is careless, from 0 to 1.
    pub blunder_rate: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub elo: u16,
    #[serde(flatten)]
    pub style: Style,
}

#[derive(Debug, thiserror::Error)]
pub enum CalibrationError {
    #[error("the calibration table is not correct: {0}")]
    Read(#[from] serde_json::Error),
    #[error("the calibration table must have one level or more, in order of the Elo")]
    Order,
    #[error("the numbers of the level {0} are not in the permitted range")]
    Range(u16),
}

/// The style of each level. `imperator-cli calibrate` writes this table.
#[derive(Clone, Debug, PartialEq)]
pub struct Calibration(Vec<Level>);

impl Default for Calibration {
    /// The table in the repository.
    fn default() -> Calibration {
        Calibration::from_json(include_str!("../calibration.json"))
            .expect("a test reads this table")
    }
}

impl Calibration {
    pub fn new(levels: Vec<Level>) -> Result<Calibration, CalibrationError> {
        if levels.is_empty() || !levels.is_sorted_by(|a, b| a.elo < b.elo) {
            return Err(CalibrationError::Order);
        }
        for Level { elo, style } in &levels {
            let correct = style.temperature > 0.0
                && style.temperature.is_finite()
                && style.sf_weight >= 0.0
                && style.sf_weight.is_finite()
                && (0.0..=1.0).contains(&style.blunder_rate);
            if !correct {
                return Err(CalibrationError::Range(*elo));
            }
        }
        Ok(Calibration(levels))
    }

    pub fn from_json(text: &str) -> Result<Calibration, CalibrationError> {
        Calibration::new(serde_json::from_str(text)?)
    }

    /// The table as JSON with one level on each line.
    pub fn to_json(&self) -> String {
        let line = |level| serde_json::to_string(level).expect("a level has only numbers");
        let lines: Vec<String> = self.0.iter().map(line).collect();
        format!("[\n  {}\n]\n", lines.join(",\n  "))
    }

    pub fn levels(&self) -> &[Level] {
        &self.0
    }

    /// The style of a rating. Between two levels, each number is in
    /// proportion to the distance. If the two levels have different tiers,
    /// the rating gets the style of the level with its tier.
    pub fn style(&self, elo: Elo) -> Style {
        let elo = elo.get();
        let above = self.0.partition_point(|level| level.elo < elo);
        let high = self.0[above.min(self.0.len() - 1)];
        let low = self.0[above.saturating_sub(1)];
        if high.elo <= low.elo || elo >= high.elo {
            return high.style;
        }
        // The same weight has a different strength in each tier.
        if low.elo < ENGINE && ENGINE <= high.elo {
            return if elo < ENGINE { low.style } else { high.style };
        }
        let share = f32::from(elo - low.elo) / f32::from(high.elo - low.elo);
        let mix = |a: f32, b: f32| a + (b - a) * share;
        Style {
            temperature: mix(low.style.temperature, high.style.temperature),
            sf_weight: mix(low.style.sf_weight, high.style.sf_weight),
            blunder_rate: mix(low.style.blunder_rate, high.style.blunder_rate),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(elo: u16, temperature: f32) -> Level {
        let style = Style {
            temperature,
            sf_weight: 0.0,
            blunder_rate: 0.0,
        };
        Level { elo, style }
    }

    #[test]
    fn the_table_in_the_repository_is_correct() {
        assert!(!Calibration::default().levels().is_empty());
    }

    #[test]
    fn a_rating_between_two_levels_gets_a_mix() {
        let table = Calibration::new(vec![level(1000, 1.0), level(1100, 2.0)]).unwrap();
        let temperature = |elo| table.style(Elo::nearest(elo)).temperature;
        assert_eq!(temperature(1000), 1.0);
        assert_eq!(temperature(1025), 1.25);
        assert_eq!(temperature(1100), 2.0);
        assert_eq!(temperature(400), 1.0);
        assert_eq!(temperature(3000), 2.0);
    }

    #[test]
    fn two_levels_with_different_tiers_do_not_mix() {
        let levels = vec![level(2600, 1.0), level(2700, 2.0)];
        let table = Calibration::new(levels).unwrap();
        let temperature = |elo| table.style(Elo::nearest(elo)).temperature;
        assert_eq!(temperature(i64::from(ENGINE) - 1), 1.0);
        assert_eq!(temperature(ENGINE.into()), 2.0);
    }

    #[test]
    fn json_keeps_the_table() {
        let table = Calibration::new(vec![level(1000, 1.0), level(1100, 0.3)]).unwrap();
        assert_eq!(Calibration::from_json(&table.to_json()).unwrap(), table);
    }

    #[test]
    fn refuses_a_table_with_a_fault() {
        assert!(Calibration::new(Vec::new()).is_err());
        assert!(Calibration::new(vec![level(1100, 1.0), level(1000, 1.0)]).is_err());
        assert!(Calibration::new(vec![level(1000, 0.0)]).is_err());
    }
}
