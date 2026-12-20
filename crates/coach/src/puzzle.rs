//! Puzzles from the errors of a person, and when they come back.

use imperator_analysis::Quality;
use imperator_core::Game;
use serde::{Deserialize, Serialize};
use shakmaty::Position;

use crate::CoachError;
use crate::explain::Explanation;
use crate::review::{MoveReview, Review, Side};

/// A position with one good move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Puzzle {
    /// The same puzzle always has the same name.
    pub id: String,
    /// The position that the person must solve. The side to move solves it.
    pub fen: String,
    /// The move that gave this position, in UCI notation.
    pub last: Option<String>,
    /// The moves in UCI notation. The first one is a move of the person, and
    /// the next one is the answer.
    pub solution: Vec<String>,
    /// A rating on the puzzle scale of Lichess.
    pub rating: Option<u16>,
    /// The themes of Lichess, for example `fork`.
    pub themes: Vec<String>,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// An error of the person.
    Own {
        ply: usize,
        /// The move that the person played, in UCI notation.
        played: String,
        explanations: Vec<Explanation>,
    },
    Lichess {
        url: String,
    },
}

/// The puzzles from the mistakes and the blunders of one player.
///
/// A position becomes a puzzle only if one move is clearly the best one.
/// `game` is a name for the game that stays the same.
pub fn from_review(review: &Review, side: Side, game: &str) -> Vec<Puzzle> {
    review
        .moves
        .iter()
        .filter(|m| m.side == side && m.quality >= Quality::Mistake && m.only_move)
        .map(|m| from_move(review, m, game))
        .collect()
}

fn from_move(review: &Review, m: &MoveReview, game: &str) -> Puzzle {
    let last = review.moves.iter().find(|last| last.ply + 1 == m.ply);
    Puzzle {
        id: format!("{game}-{}", m.ply),
        fen: m.fen.clone(),
        last: last.map(|last| last.played.uci.clone()),
        // Only the first move is certainly the one good move.
        solution: vec![m.best.uci.clone()],
        rating: None,
        themes: Vec::new(),
        source: Source::Own {
            ply: m.ply,
            played: m.played.uci.clone(),
            explanations: m.explanations.clone(),
        },
    }
}

/// The answer to a move of the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The puzzle stays at the same position.
    Wrong,
    /// The move is correct. This is the answer of the other side, in UCI
    /// notation, and the next move is for the person.
    Right {
        reply: String,
    },
    Solved,
}

/// A puzzle that a person solves now.
#[derive(Clone, Debug)]
pub struct Attempt {
    game: Game,
    solution: Vec<String>,
    /// The number of moves of the solution that are on the board.
    done: usize,
    errors: u32,
}

impl Attempt {
    /// Fails if a move of the solution is not legal.
    pub fn new(puzzle: &Puzzle) -> Result<Attempt, CoachError> {
        let game = Game::from_fen(&puzzle.fen)?;
        let mut check = game.clone();
        for m in &puzzle.solution {
            check.play_uci(m)?;
        }
        if puzzle.solution.is_empty() {
            return Err(CoachError::Puzzle("it has no solution".into()));
        }
        Ok(Attempt {
            game,
            solution: puzzle.solution.clone(),
            done: 0,
            errors: 0,
        })
    }

    /// The position on the board.
    pub fn game(&self) -> &Game {
        &self.game
    }

    /// The number of wrong moves.
    pub fn errors(&self) -> u32 {
        self.errors
    }

    /// The next correct move, in UCI notation, for a hint.
    pub fn hint(&self) -> Option<&str> {
        self.solution.get(self.done).map(String::as_str)
    }

    /// Plays a move of the person. A move that is not legal gives an error.
    ///
    /// Each checkmate solves the puzzle, also a different one.
    pub fn play(&mut self, uci: &str) -> Result<Answer, CoachError> {
        let Some(expected) = self.solution.get(self.done) else {
            return Ok(Answer::Solved);
        };
        let mut next = self.game.clone();
        let m = next.play_uci(uci)?;
        if next.position().is_checkmate() {
            self.game = next;
            self.done = self.solution.len();
            return Ok(Answer::Solved);
        }
        // Compare the moves and not the text, because a castling has two forms.
        if m != self.game.clone().play_uci(expected)? {
            self.errors += 1;
            return Ok(Answer::Wrong);
        }
        self.game = next;
        self.done += 1;
        let Some(reply) = self.solution.get(self.done).cloned() else {
            return Ok(Answer::Solved);
        };
        self.game.play_uci(&reply)?;
        self.done += 1;
        Ok(if self.done == self.solution.len() {
            Answer::Solved
        } else {
            Answer::Right { reply }
        })
    }
}

/// The days until a puzzle comes back.
const DAYS: [u32; 4] = [1, 3, 7, 30];

/// When a puzzle comes back. A day is a number of days from a start that the
/// caller selects, for example 1970-01-01.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    /// The number of correct answers without an error between them.
    stage: usize,
    /// The day of the next time. A puzzle that the person knows has none.
    pub due: Option<u32>,
}

impl Schedule {
    /// A new puzzle comes back after one day.
    pub fn new(today: u32) -> Schedule {
        Schedule::at(0, today)
    }

    fn at(stage: usize, today: u32) -> Schedule {
        Schedule {
            stage,
            due: DAYS.get(stage).map(|days| today.saturating_add(*days)),
        }
    }

    /// After a correct answer, the puzzle waits longer. After an error, it
    /// starts again.
    pub fn answered(self, correct: bool, today: u32) -> Schedule {
        let stage = if correct {
            self.stage.saturating_add(1)
        } else {
            0
        };
        Schedule::at(stage, today)
    }

    pub fn is_due(&self, today: u32) -> bool {
        self.due.is_some_and(|due| due <= today)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::{Reviewer, Setup};
    use crate::testing::{game, step};

    /// Black makes two blunders. The first one had one good move, and the
    /// second one had two.
    fn errors() -> Review {
        let game = game("e2e4 f7f6 d2d4 g7g5");
        let mut reviewer = Reviewer::new(game.clone(), Setup::default());
        let steps = [
            ("e2e4", [0, 0], 0),
            ("e7e5", [0, 500], 500),
            ("d2d4", [500, 500], 0),
            ("e7e5", [0, 500], 10),
        ];
        for (ply, (best, white, gap)) in steps.into_iter().enumerate() {
            let mut now = step(&game, ply, best, white);
            let other = step(
                &game,
                ply,
                if ply % 2 == 0 { "a2a3" } else { "a7a6" },
                [gap, 0],
            );
            now.alternatives = vec![now.best.clone(), other.best];
            reviewer.push(now);
        }
        reviewer.finish()
    }

    #[test]
    fn an_error_with_one_good_move_becomes_a_puzzle() {
        let review = errors();
        let puzzles = from_review(&review, Side::Black, "g1");
        assert_eq!(puzzles.len(), 1);
        let puzzle = &puzzles[0];
        assert_eq!(
            (puzzle.id.as_str(), puzzle.last.as_deref()),
            ("g1-1", Some("e2e4"))
        );
        assert_eq!(puzzle.solution, ["e7e5"]);
        assert!(matches!(&puzzle.source, Source::Own { played, .. } if played == "f7f6"));
        assert!(from_review(&review, Side::White, "g1").is_empty());
        let json = serde_json::to_string(puzzle).unwrap();
        assert_eq!(serde_json::from_str::<Puzzle>(&json).unwrap(), *puzzle);
    }

    fn puzzle(fen: &str, solution: &str) -> Puzzle {
        Puzzle {
            id: "1".into(),
            fen: fen.into(),
            last: None,
            solution: solution.split_whitespace().map(Into::into).collect(),
            rating: None,
            themes: Vec::new(),
            source: Source::Lichess { url: String::new() },
        }
    }

    #[test]
    fn a_person_solves_a_puzzle_with_two_moves() {
        let fen = "4k3/8/8/8/3n4/8/6PP/R3K3 b - - 0 1";
        let mut attempt = Attempt::new(&puzzle(fen, "d4c2 e1d2 c2a1")).unwrap();
        assert_eq!(attempt.hint(), Some("d4c2"));
        assert_eq!(attempt.play("d4b3").unwrap(), Answer::Wrong);
        assert!(attempt.play("d4d5").is_err());
        assert_eq!((attempt.errors(), attempt.game().moves().len()), (1, 0));
        let reply = "e1d2".to_string();
        assert_eq!(attempt.play("d4c2").unwrap(), Answer::Right { reply });
        assert_eq!(attempt.play("c2a1").unwrap(), Answer::Solved);
    }

    #[test]
    fn a_different_checkmate_is_also_correct() {
        // The two rooks can both give mate.
        let fen = "6k1/5ppp/8/8/8/8/5PPP/RR4K1 w - - 0 1";
        let mut attempt = Attempt::new(&puzzle(fen, "a1a8")).unwrap();
        assert_eq!(attempt.play("b1b8").unwrap(), Answer::Solved);
    }

    #[test]
    fn each_form_of_castling_is_correct() {
        // The king is on b1 in Chess960.
        let chess960 = puzzle("4k3/8/8/8/8/8/8/1K5R w H - 0 1", "b1h1");
        let mut attempt = Attempt::new(&chess960).unwrap();
        assert_eq!(attempt.play("b1h1").unwrap(), Answer::Solved);
        // A game of Chess960 can write a usual castling in this form.
        let usual = puzzle("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1h1");
        let mut attempt = Attempt::new(&usual).unwrap();
        assert_eq!(attempt.play("e1g1").unwrap(), Answer::Solved);
    }

    #[test]
    fn refuses_a_solution_that_is_not_legal() {
        let start = "4k3/8/8/8/8/8/8/R3K3 w - - 0 1";
        assert!(Attempt::new(&puzzle(start, "a1b2")).is_err());
        assert!(Attempt::new(&puzzle(start, "")).is_err());
        assert!(Attempt::new(&puzzle("nonsense", "a1a2")).is_err());
    }

    #[test]
    fn a_puzzle_comes_back_after_a_day_a_week_and_a_month() {
        let mut schedule = Schedule::new(100);
        let mut today = 100;
        let mut waits = Vec::new();
        while let Some(due) = schedule.due {
            assert!(!schedule.is_due(due - 1) && schedule.is_due(due));
            waits.push(due - today);
            today = due;
            schedule = schedule.answered(true, today);
        }
        assert_eq!(waits, [1, 3, 7, 30]);
        assert!(!schedule.is_due(u32::MAX));
    }

    #[test]
    fn an_error_starts_the_schedule_again() {
        let schedule = Schedule::new(0).answered(true, 1).answered(false, 4);
        assert_eq!(schedule, Schedule::new(4));
    }
}
