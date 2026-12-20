//! How the players use their time.

use std::time::Duration;

use imperator_maia::Prediction;
use serde::{Deserialize, Serialize};

use crate::phase::Phase;
use crate::review::{MoveReview, Side, Sides};

/// How hard it is for people to select a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    /// Most players at this level play the same move.
    Easy,
    Usual,
    /// The players at this level play many different moves.
    Difficult,
}

impl Difficulty {
    fn of(humans: &Prediction) -> Difficulty {
        let entropy: f32 = humans
            .moves
            .iter()
            .filter(|(_, share)| *share > 0.0)
            .map(|(_, share)| -share * share.ln())
            .sum();
        match humans.moves.first() {
            Some((_, share)) if *share >= EASY => Difficulty::Easy,
            _ if entropy >= DIFFICULT => Difficulty::Difficult,
            _ => Difficulty::Usual,
        }
    }
}

/// The share of the most usual move in an easy position.
const EASY: f32 = 0.7;
/// The entropy of the human moves in a difficult position, in nats. Six moves
/// that are equally probable have 1.8.
const DIFFICULT: f32 = 1.8;
/// A move is fast or slow if it takes this part of the usual time.
const FAST: f64 = 0.5;
const SLOW: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    /// A fast move in a difficult position.
    TooFast,
    /// A slow move in an easy position.
    TooSlow,
}

/// The time of one move.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoveTime {
    pub seconds: f64,
    /// The clock after the move, in seconds.
    pub left: f64,
    pub difficulty: Difficulty,
    pub pace: Option<Pace>,
}

/// The time of one player.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TimeUse {
    /// The time of a usual move, in seconds. It is the median.
    pub usual: f64,
    /// The moves that were fast in a difficult position.
    pub too_fast: Vec<usize>,
    /// The moves that were slow in an easy position.
    pub too_slow: Vec<usize>,
}

/// The time between two clocks of one player.
pub(crate) fn spent(
    before: Option<Duration>,
    after: Option<Duration>,
    increment: Option<Duration>,
    humans: &Prediction,
) -> Option<MoveTime> {
    let left = after?;
    let start = before? + increment.unwrap_or_default();
    Some(MoveTime {
        // A site can give time back, so the clock can grow.
        seconds: start.saturating_sub(left).as_secs_f64(),
        left: left.as_secs_f64(),
        difficulty: Difficulty::of(humans),
        pace: None,
    })
}

/// Compares each move with the usual time of its player. A game with no
/// clocks gives `None`.
pub(crate) fn judge(moves: &mut [MoveReview]) -> Option<Sides<TimeUse>> {
    if moves.iter().all(|m| m.time.is_none()) {
        return None;
    }
    Some(Sides::new(|side| one(moves, side)))
}

fn one(moves: &mut [MoveReview], side: Side) -> TimeUse {
    // People know the opening, so its moves tell nothing about the rest.
    let counts = |m: &MoveReview| m.side == side && m.phase != Phase::Opening;
    let mut times: Vec<f64> = moves
        .iter()
        .filter(|m| counts(m))
        .filter_map(|m| Some(m.time?.seconds))
        .collect();
    times.sort_by(f64::total_cmp);
    let mut result = TimeUse {
        usual: times.get(times.len() / 2).copied().unwrap_or_default(),
        ..TimeUse::default()
    };
    for m in moves.iter_mut().filter(|m| counts(m)) {
        let Some(time) = &mut m.time else { continue };
        time.pace = match time.difficulty {
            Difficulty::Difficult if time.seconds <= result.usual * FAST => Some(Pace::TooFast),
            Difficulty::Easy if time.seconds >= (result.usual * SLOW).max(1.0) => {
                Some(Pace::TooSlow)
            }
            _ => None,
        };
        match time.pace {
            Some(Pace::TooFast) => result.too_fast.push(m.ply),
            Some(Pace::TooSlow) => result.too_slow.push(m.ply),
            None => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::{Reviewer, Setup};
    use crate::testing::{people, play, step};
    use imperator_core::Game;

    fn seconds(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    #[test]
    fn the_increment_is_not_part_of_the_time() {
        let humans = people(Game::default().position(), &[("e2e4", 0.9)]);
        let time = |before, after| spent(before, after, Some(seconds(3)), &humans);
        let found = time(Some(seconds(100)), Some(seconds(98))).unwrap();
        assert_eq!((found.seconds, found.left), (5.0, 98.0));
        assert_eq!(found.difficulty, Difficulty::Easy);
        assert_eq!(
            time(Some(seconds(10)), Some(seconds(60))).unwrap().seconds,
            0.0
        );
        assert!(time(None, Some(seconds(60))).is_none());
    }

    #[test]
    fn many_usual_moves_make_a_position_difficult() {
        let game = Game::default();
        let same = ["e2e4", "d2d4", "c2c4", "g1f3", "b1c3", "g2g3", "b2b3"];
        let shares: Vec<_> = same.iter().map(|m| (*m, 1.0 / 7.0)).collect();
        let humans = people(game.position(), &shares);
        assert_eq!(Difficulty::of(&humans), Difficulty::Difficult);
        let humans = people(game.position(), &[("e2e4", 0.5), ("d2d4", 0.5)]);
        assert_eq!(Difficulty::of(&humans), Difficulty::Usual);
    }

    /// White moves the king in an endgame and uses some seconds for each
    /// move. The shares of the moves make each position easy or difficult.
    fn white(times: &[u64], difficult: &[usize]) -> crate::review::Review {
        let start = Game::from_fen("4k3/8/8/8/8/8/8/R3K3 w - - 0 1").unwrap();
        let moves = "e1d1 e8d8 d1e1 d8e8 ".repeat(times.len() / 2 + 1);
        let game = play(start, &moves);
        let mut left = 600;
        let mut clocks = Vec::new();
        for time in times {
            left -= time;
            clocks.extend([Some(seconds(left)), None]);
        }
        let setup = Setup {
            clocks,
            control: Some((seconds(600), seconds(0))),
            ..Setup::default()
        };
        let mut reviewer = Reviewer::new(game.clone(), setup);
        for ply in 0..times.len() * 2 {
            let position = &game.positions()[ply];
            let best = crate::review::uci(position, game.moves()[ply]);
            let mut step = step(&game, ply, &best, [500, 500]);
            let legal = shakmaty::Position::legal_moves(position);
            let names: Vec<String> = legal
                .iter()
                .map(|m| crate::review::uci(position, *m))
                .collect();
            let share = if difficult.contains(&ply) {
                1.0 / names.len() as f32
            } else {
                0.0
            };
            let mut shares: Vec<(&str, f32)> =
                names.iter().map(|name| (name.as_str(), share)).collect();
            if share == 0.0 {
                shares = vec![(&best, 0.95)];
            }
            step.humans = people(position, &shares);
            reviewer.push(step);
        }
        reviewer.finish()
    }

    #[test]
    fn finds_the_moves_with_the_wrong_pace() {
        // The usual time is 10 seconds.
        let review = white(&[10, 2, 10, 2, 40, 10, 10], &[2, 8]);
        let time = review.time.unwrap();
        assert_eq!(time.white.usual, 10.0);
        // The move after 3 other ones was also fast, but it was easy. The one
        // with 40 seconds was slow, but it was difficult.
        assert_eq!(time.white.too_fast, [2]);
        assert!(time.white.too_slow.is_empty());
        assert_eq!(review.moves[2].time.unwrap().pace, Some(Pace::TooFast));
        assert!(time.black.too_fast.is_empty());
        let review = white(&[10, 2, 10, 2, 40, 10, 10], &[]);
        assert_eq!(review.time.unwrap().white.too_slow, [8]);
    }

    #[test]
    fn a_game_with_no_clock_has_no_use_of_time() {
        let steps = [("e2e4", [0, 0])];
        let review = crate::review::tests::review("e2e4", Setup::default(), &steps);
        assert!(review.time.is_none() && review.moves[0].time.is_none());
    }
}
