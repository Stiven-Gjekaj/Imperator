//! The chance of each move, from the two models.

use imperator_maia::with_temperature;
use imperator_stockfish::Line;
use shakmaty::Move;

use crate::Style;

/// The temperature of a careless move. The move is still one that a human
/// can think of, but the choice between the moves is almost free.
const CARELESS: f32 = 4.0;
/// Below this probability, a human does not think of the move.
const PLAUSIBLE: f32 = 0.01;
/// Stockfish gives no score to a move outside its lines. The move is worse
/// than the last line, and this is the assumed difference.
const OUTSIDE: f32 = 0.2;

/// The first level of [`Tier::Engine`].
pub(crate) const ENGINE: u16 = 2650;

/// How a level uses Stockfish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Only the human moves.
    Human,
    /// The moves that a human thinks of and that Stockfish accepts.
    Shared,
    /// The best moves of Stockfish. The human model gives only a preference.
    Engine,
}

impl Tier {
    pub fn of(elo: u16, style: Style) -> Tier {
        match elo {
            _ if style.sf_weight <= 0.0 => Tier::Human,
            ENGINE.. => Tier::Engine,
            _ => Tier::Shared,
        }
    }
}

/// The moves that a level can play, with their weights. The sum of the
/// weights is 1.
pub fn weights(
    human: &[(Move, f32)],
    lines: &[Line],
    tier: Tier,
    style: Style,
) -> Vec<(Move, f32)> {
    let Some(best) = lines
        .iter()
        .map(|line| line.score.expectation())
        .reduce(f32::max)
    else {
        return with_temperature(human, style.temperature);
    };
    let scored = lines.iter().filter_map(|line| {
        let m = line.moves[0];
        let (_, chance) = human.iter().find(|(other, _)| *other == m)?;
        Some((m, *chance, best - line.score.expectation()))
    });
    let mut moves: Vec<(Move, f32, f32)> = scored.collect();
    if tier == Tier::Shared {
        // Without these moves, the smallest weight adds some hundreds of Elo.
        let worst = moves.iter().map(|(_, _, loss)| *loss).fold(0.0, f32::max);
        let outside = human
            .iter()
            .filter(|(m, _)| lines.iter().all(|line| line.moves[0] != *m))
            .map(|(m, chance)| (*m, *chance, worst + OUTSIDE));
        moves.extend(outside.collect::<Vec<_>>());
    }
    if tier == Tier::Shared && moves.iter().any(|(_, chance, _)| *chance >= PLAUSIBLE) {
        moves.retain(|(_, chance, _)| *chance >= PLAUSIBLE);
    }
    let logits: Vec<(Move, f32)> = moves
        .iter()
        .map(|(m, chance, loss)| {
            let human = chance.max(f32::MIN_POSITIVE).ln() / style.temperature;
            (*m, human - style.sf_weight * loss)
        })
        .collect();
    let max = logits
        .iter()
        .map(|(_, l)| *l)
        .fold(f32::NEG_INFINITY, f32::max);
    let powers: Vec<(Move, f32)> = logits.iter().map(|(m, l)| (*m, (l - max).exp())).collect();
    let sum: f32 = powers.iter().map(|(_, p)| p).sum();
    powers.into_iter().map(|(m, p)| (m, p / sum)).collect()
}

/// The weights of a careless move.
pub fn careless(human: &[(Move, f32)]) -> Vec<(Move, f32)> {
    with_temperature(human, CARELESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use imperator_stockfish::Score;
    use shakmaty::{Chess, Position};

    fn style(sf_weight: f32) -> Style {
        Style {
            temperature: 1.0,
            sf_weight,
            blunder_rate: 0.0,
        }
    }

    /// Some moves with a human probability and a score in centipawns.
    fn position(values: &[(f32, i32)]) -> (Vec<(Move, f32)>, Vec<Line>) {
        let legal = Chess::default().legal_moves();
        let human = legal
            .iter()
            .copied()
            .zip(values.iter().map(|v| v.0))
            .collect();
        let lines = legal.iter().zip(values).map(|(m, v)| Line {
            score: Score::Centipawns(v.1),
            depth: 10,
            moves: vec![*m],
        });
        (human, lines.collect())
    }

    #[test]
    fn a_level_with_no_weight_does_not_need_stockfish() {
        assert_eq!(Tier::of(1500, style(0.0)), Tier::Human);
        assert_eq!(Tier::of(2300, style(5.0)), Tier::Shared);
        assert_eq!(Tier::of(2800, style(5.0)), Tier::Engine);
    }

    #[test]
    fn with_no_lines_the_human_chances_stay() {
        let (human, _) = position(&[(0.75, 0), (0.25, 0)]);
        let out = weights(&human, &[], Tier::Human, style(0.0));
        assert!((out[0].1 - 0.75).abs() < 1e-5);
    }

    #[test]
    fn a_larger_weight_makes_a_bad_move_less_probable() {
        let (human, lines) = position(&[(0.8, -300), (0.2, 50)]);
        let chance = |weight| weights(&human, &lines, Tier::Engine, style(weight))[0].1;
        assert!((chance(0.0) - 0.8).abs() < 1e-5);
        assert!(chance(5.0) < chance(1.0));
        assert!(chance(500.0) < 1e-6);
    }

    #[test]
    fn the_shared_tier_removes_a_move_that_no_human_sees() {
        let (human, lines) = position(&[(0.9, 0), (0.001, 200)]);
        assert_eq!(weights(&human, &lines, Tier::Shared, style(9.0)).len(), 1);
        assert_eq!(weights(&human, &lines, Tier::Engine, style(9.0)).len(), 2);
    }

    #[test]
    fn the_shared_tier_keeps_the_lines_if_no_human_sees_one() {
        let (human, lines) = position(&[(0.001, 0), (0.002, 200)]);
        assert_eq!(weights(&human, &lines, Tier::Shared, style(9.0)).len(), 2);
    }

    #[test]
    fn a_small_weight_is_almost_the_human_tier() {
        let (human, lines) = position(&[(0.5, 100), (0.2, 0), (0.3, -400)]);
        // Stockfish gives no line for the last move.
        let out = weights(&human, &lines[..2], Tier::Shared, style(0.001));
        for ((m, chance), (other, expected)) in out.iter().zip(&human) {
            assert_eq!(m, other);
            assert!((chance - expected).abs() < 0.001, "{chance} {expected}");
        }
        assert_eq!(out.len(), 3);
    }

    #[test]
    fn a_large_weight_refuses_a_move_with_no_line() {
        let (human, lines) = position(&[(0.1, 0), (0.1, 0), (0.8, -400)]);
        let out = weights(&human, &lines[..2], Tier::Shared, style(60.0));
        assert!(out[2].1 < 0.001, "{}", out[2].1);
    }
}
