//! What many reviews say about one player.

use std::collections::BTreeMap;

use imperator_analysis::Quality;
use serde::{Deserialize, Serialize};

use crate::explain::Rule;
use crate::phase::Phase;
use crate::review::{MoveReview, Review, Side};

/// The type of an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The move permits a mate or misses one.
    Mate,
    /// A piece is lost because nothing defends it.
    Undefended,
    /// A fork or a pin of the opponent.
    Tactic,
    /// The move loses material in a different way.
    Material,
    /// The move misses a win of material.
    Missed,
    /// The material stays, but the position becomes worse.
    Position,
}

impl ErrorKind {
    fn of(m: &MoveReview) -> ErrorKind {
        let Some(explanation) = m.explanations.first() else {
            return ErrorKind::Position;
        };
        match explanation.rule {
            Rule::AllowsMate | Rule::MissesMate | Rule::Stalemate => ErrorKind::Mate,
            Rule::LeavesUndefended | Rule::RemovesDefender | Rule::MovesToUndefended => {
                ErrorKind::Undefended
            }
            Rule::AllowsFork | Rule::AllowsPin => ErrorKind::Tactic,
            Rule::CheaperAttacker | Rule::LosesExchange | Rule::LosesMaterial => {
                ErrorKind::Material
            }
            Rule::MissesFreePiece | Rule::MissesFork | Rule::MissesPin | Rule::MissesMaterial => {
                ErrorKind::Missed
            }
        }
    }
}

/// The results of one opening.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpeningTrend {
    /// The name without the variation.
    pub name: String,
    pub side: Side,
    pub games: usize,
    /// The mean accuracy in the opening phase, from 0 to 100.
    pub accuracy: Option<f32>,
    /// The mean points that the player expects after the opening, from 0 to
    /// 1.
    pub points: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhaseTrend {
    pub phase: Phase,
    pub moves: usize,
    /// The mistakes and blunders in 100 moves.
    pub errors: f32,
}

/// The trends of one player over many games.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trends {
    pub games: usize,
    /// The opening with the most games is first.
    pub openings: Vec<OpeningTrend>,
    pub phases: Vec<PhaseTrend>,
    /// The phase with the most errors. Absent if there are not enough games.
    pub weakest: Option<Phase>,
    /// The number of mistakes and blunders of each type. The most usual one
    /// is first.
    pub errors: Vec<(ErrorKind, usize)>,
    /// Absent if there are not enough games.
    pub usual_error: Option<ErrorKind>,
}

/// With fewer games, the weakest phase and the usual error are an accident.
pub const GAMES: usize = 5;
/// The same for the moves in a phase and for the errors.
const MOVES: usize = 30;
const ERRORS: usize = 5;

/// Looks at the reviews of one player. Each review has the side of the
/// player.
pub fn trends<'a>(reviews: impl IntoIterator<Item = (&'a Review, Side)>) -> Trends {
    let mut games = 0;
    let mut openings = Results::new();
    let mut phases = Phase::ALL.map(|phase| (phase, 0, 0));
    let mut errors: BTreeMap<ErrorKind, usize> = BTreeMap::new();
    for (review, side) in reviews {
        games += 1;
        if let Some(name) = &review.opening {
            let name = name.split(':').next().unwrap_or(name).trim().to_string();
            let result = (
                review.accuracy.get(side).opening,
                after_opening(review, side),
            );
            let key = (name, side == Side::Black);
            openings.entry(key).or_default().push(result);
        }
        for m in review.moves.iter().filter(|m| m.side == side) {
            let error = m.quality >= Quality::Mistake;
            for (phase, moves, count) in &mut phases {
                if *phase == m.phase {
                    *moves += 1;
                    *count += usize::from(error);
                }
            }
            if error {
                *errors.entry(ErrorKind::of(m)).or_default() += 1;
            }
        }
    }
    let phases: Vec<PhaseTrend> = phases
        .into_iter()
        .filter(|(_, moves, _)| *moves > 0)
        .map(|(phase, moves, count)| PhaseTrend {
            phase,
            moves,
            errors: 100.0 * count as f32 / moves as f32,
        })
        .collect();
    let mut errors: Vec<(ErrorKind, usize)> = errors.into_iter().collect();
    errors.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let total: usize = errors.iter().map(|(_, count)| count).sum();
    let enough = games >= GAMES;
    Trends {
        games,
        openings: sorted(openings),
        weakest: weakest(&phases).filter(|_| enough),
        phases,
        usual_error: errors
            .first()
            .filter(|_| enough && total >= ERRORS)
            .map(|(kind, _)| *kind),
        errors,
    }
}

/// The phase with the most errors, compared with a different phase.
fn weakest(phases: &[PhaseTrend]) -> Option<Phase> {
    let known: Vec<&PhaseTrend> = phases.iter().filter(|p| p.moves >= MOVES).collect();
    let most = known.iter().max_by(|a, b| a.errors.total_cmp(&b.errors))?;
    let least = known.iter().map(|p| p.errors).fold(f32::MAX, f32::min);
    (most.errors > least).then_some(most.phase)
}

/// The points that the player expects at the end of the opening.
fn after_opening(review: &Review, side: Side) -> f32 {
    let first = review.moves.iter().find(|m| m.phase != Phase::Opening);
    let point = match first {
        Some(m) => review.graph.iter().find(|point| point.ply == m.ply),
        None => review.graph.last(),
    };
    let white = point.map_or(0.5, |point| point.white);
    match side {
        Side::White => white,
        Side::Black => 1.0 - white,
    }
}

/// The accuracy in the opening and the points of each game, for each opening
/// and side. The side is true for Black.
type Results = BTreeMap<(String, bool), Vec<(Option<f32>, f32)>>;

fn sorted(openings: Results) -> Vec<OpeningTrend> {
    let mut found: Vec<OpeningTrend> = openings
        .into_iter()
        .map(|((name, black), results)| {
            let known: Vec<f32> = results
                .iter()
                .filter_map(|(accuracy, _)| *accuracy)
                .collect();
            let points: f32 = results.iter().map(|(_, points)| points).sum();
            OpeningTrend {
                name,
                side: if black { Side::Black } else { Side::White },
                games: results.len(),
                accuracy: (!known.is_empty())
                    .then(|| known.iter().sum::<f32>() / known.len() as f32),
                points: points / results.len() as f32,
            }
        })
        .collect();
    found.sort_by_key(|opening| std::cmp::Reverse(opening.games));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explain::Explanation;
    use crate::review::Setup;
    use crate::review::tests::review;

    /// White has 8 moves, and makes one blunder with a known reason.
    fn one(opening: &str, rule: Option<Rule>) -> Review {
        let setup = Setup {
            opening: Some(opening.into()),
            ..Setup::default()
        };
        let moves = "g1f3 g8f6 f3g1 f6g8 ".repeat(4);
        let mut steps = Vec::new();
        for m in moves.split_whitespace() {
            steps.push((m, [0, 0]));
        }
        steps[4] = ("e2e4", [0, -500]);
        let mut found = review(&moves, setup, &steps);
        found.moves[4].explanations = rule
            .map(|rule| Explanation {
                rule,
                parameters: Default::default(),
                text: String::new(),
            })
            .into_iter()
            .collect();
        found
    }

    #[test]
    fn one_game_is_not_a_trend() {
        let game = one("Italian Game", None);
        let found = trends([(&game, Side::White)]);
        assert_eq!(found.games, 1);
        assert_eq!((found.weakest, found.usual_error), (None, None));
        assert_eq!(found.errors, [(ErrorKind::Position, 1)]);
        assert_eq!(trends([]).games, 0);
    }

    #[test]
    fn counts_the_errors_of_one_side() {
        let games: Vec<Review> = (0..6)
            .map(|index| {
                one(
                    "X",
                    Some([Rule::AllowsFork, Rule::AllowsMate][usize::from(index > 3)]),
                )
            })
            .collect();
        let found = trends(games.iter().map(|game| (game, Side::White)));
        assert_eq!(found.errors, [(ErrorKind::Tactic, 4), (ErrorKind::Mate, 2)]);
        assert_eq!(found.usual_error, Some(ErrorKind::Tactic));
        assert_eq!(found.phases.len(), 1);
        assert_eq!((found.phases[0].moves, found.phases[0].errors), (48, 12.5));
        let black = trends(games.iter().map(|game| (game, Side::Black)));
        assert!(black.errors.is_empty() && black.weakest.is_none());
    }

    #[test]
    fn the_phase_with_the_most_errors_is_the_weakest() {
        let mut games: Vec<Review> = (0..10).map(|_| one("X", None)).collect();
        for game in &mut games {
            for m in &mut game.moves[6..] {
                m.phase = Phase::Middle;
            }
        }
        let found = trends(games.iter().map(|game| (game, Side::White)));
        assert_eq!(found.weakest, Some(Phase::Opening));
    }

    #[test]
    fn the_variations_of_an_opening_count_together() {
        let games = [
            one("Italian Game: Two Knights", None),
            one("French Defense", None),
            one("Italian Game", None),
        ];
        let found = trends(games.iter().map(|game| (game, Side::White)));
        let first = &found.openings[0];
        assert_eq!((first.name.as_str(), first.games), ("Italian Game", 2));
        assert_eq!(first.points, 0.5);
        assert!(first.accuracy.unwrap() < 95.0);
        // The same opening with the other color is a different one.
        let mixed = trends([(&games[0], Side::White), (&games[2], Side::Black)]);
        assert_eq!(mixed.openings.len(), 2);
    }
}
