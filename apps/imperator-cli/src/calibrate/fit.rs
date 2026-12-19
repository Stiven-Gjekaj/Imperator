//! The numbers of a calibration.

use imperator_brain::Style;

/// The result of some games for one side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
}

impl Score {
    pub fn games(self) -> u32 {
        self.wins + self.draws + self.losses
    }

    /// The share of the points, from 0 to 1. Half a point more for each side
    /// keeps the Elo difference finite.
    fn share(self) -> f64 {
        let points = f64::from(self.wins) + f64::from(self.draws) / 2.0;
        (points + 0.5) / (f64::from(self.games()) + 1.0)
    }

    /// The Elo difference to the opponent.
    pub fn difference(self) -> f64 {
        let share = self.share();
        400.0 * (share / (1.0 - share)).log10()
    }

    /// The standard error of the Elo difference.
    pub fn error(self) -> f64 {
        let share = self.share();
        let games = f64::from(self.games()).max(1.0);
        let draws = f64::from(self.draws) / games;
        let variance = (share * (1.0 - share) - draws / 4.0).max(0.01);
        let slope = 400.0 / std::f64::consts::LN_10 / (share * (1.0 - share));
        slope * (variance / games).sqrt()
    }
}

/// The range of the power.
pub const POWERS: std::ops::RangeInclusive<f64> = -4.0..=8.0;

/// The style for one number, the power. A larger power plays better.
///
/// Below 0, the moves vary more than the moves of a human, and some are
/// careless. From 0 to 1, the probable moves become more probable. Above 1,
/// Stockfish refuses more and more of the bad moves.
pub fn style(power: f64) -> Style {
    let power = power.clamp(*POWERS.start(), *POWERS.end());
    let weak = (-power).max(0.0);
    let sure = power.clamp(0.0, 1.0);
    let engine = (power - 1.0).max(0.0);
    let round = |value: f64| ((value * 1000.0).round() / 1000.0) as f32;
    Style {
        temperature: round(1.0 + weak * 0.5 - sure * 0.6),
        sf_weight: round((engine.exp() - 1.0) * 3.0),
        blunder_rate: round(weak * 0.1),
    }
}

/// One measurement: the power, the Elo that it gave, and the standard error.
pub type Point = (f64, f64, f64);

/// The Elo that one unit of power gives, before there are measurements.
const SLOPE: f64 = 250.0;

/// Finds the power that gives an Elo, from a line through the points.
pub fn solve(points: &[Point], elo: f64) -> f64 {
    let weight = |error: f64| 1.0 / (error * error).max(1.0);
    let total: f64 = points.iter().map(|p| weight(p.2)).sum();
    let mean = |value: fn(&Point) -> f64| {
        let sum: f64 = points.iter().map(|p| weight(p.2) * value(p)).sum();
        sum / total
    };
    let (power, strength) = (mean(|p| p.0), mean(|p| p.1));
    // The usual slope counts as a measurement with an error of 80 Elo.
    let prior = weight(80.0);
    let (mut up, mut down) = (prior * SLOPE, prior);
    for p in points {
        up += weight(p.2) * (p.0 - power) * (p.1 - strength);
        down += weight(p.2) * (p.0 - power).powi(2);
    }
    let slope = (up / down).clamp(60.0, 900.0);
    (power + (elo - strength) / slope).clamp(*POWERS.start(), *POWERS.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(wins: u32, draws: u32, losses: u32) -> Score {
        Score {
            wins,
            draws,
            losses,
        }
    }

    #[test]
    fn half_of_the_points_is_the_same_elo() {
        assert!(score(40, 20, 40).difference().abs() < 1e-9);
        let better = score(75, 2, 23).difference();
        assert!((190.0..210.0).contains(&better), "{better}");
        assert!(score(10, 0, 0).difference().is_finite());
    }

    #[test]
    fn more_games_give_a_smaller_error() {
        assert!(score(400, 200, 400).error() < score(40, 20, 40).error() / 3.0);
        let error = score(100, 0, 100).error();
        assert!((23.0..26.0).contains(&error), "{error}");
    }

    #[test]
    fn a_larger_power_is_never_a_weaker_style() {
        let steps = (-40..=80).map(|step| style(f64::from(step) / 10.0));
        let steps: Vec<Style> = steps.collect();
        for pair in steps.windows(2) {
            assert!(pair[1].temperature <= pair[0].temperature);
            assert!(pair[1].sf_weight >= pair[0].sf_weight);
            assert!(pair[1].blunder_rate <= pair[0].blunder_rate);
        }
        assert_eq!(style(0.0).temperature, 1.0);
        assert_eq!(style(0.0).sf_weight, 0.0);
    }

    #[test]
    fn finds_the_power_on_a_line() {
        let points = [
            (0.0, 1000.0, 10.0),
            (1.0, 1400.0, 10.0),
            (2.0, 1800.0, 10.0),
        ];
        let power = solve(&points, 1600.0);
        assert!((power - 1.5).abs() < 0.05, "{power}");
        let one = solve(&[(0.0, 1500.0, 30.0)], 1750.0);
        assert!((one - 1.0).abs() < 1e-9);
    }
}
