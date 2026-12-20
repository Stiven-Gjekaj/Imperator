//! "Guess the human move": find the move that most players at a level play.

use imperator_analysis::Cancel;
use imperator_core::Game;
use imperator_maia::{Maia, MaiaError, Prediction};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Position};

use crate::CoachError;
use crate::review::{Choice, choice};

/// A position with the moves of the people at a level. Do not show the moves
/// before the person answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub fen: String,
    /// The number of moves before the position.
    pub ply: usize,
    pub elo: u16,
    /// Each legal move. The most usual one is first.
    pub moves: Vec<Choice>,
}

/// The result of an answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guess {
    /// The move of the person.
    pub played: Choice,
    /// The move that most people play.
    pub usual: Choice,
    /// From 0 to 100. The most usual move has 100 points. A move that half as
    /// many people play has 50 points.
    pub points: u32,
}

/// In a good question, the usual move has a share in this range. With a
/// larger one, the answer is clear. With a smaller one, it is an accident.
const CLEAR: std::ops::RangeInclusive<f32> = 0.35..=0.85;
/// The first moves are not interesting.
const START: usize = 8;

/// Selects questions from a game, with the positions over the full game.
///
/// Returns `None` if it was cancelled.
pub fn questions(
    maia: &mut Maia,
    game: &Game,
    elo: u16,
    count: usize,
    cancel: &Cancel,
) -> Result<Option<Vec<Question>>, MaiaError> {
    let plies: Vec<usize> = (START..game.moves().len()).collect();
    let mut good = Vec::new();
    for part in plies.chunks(16) {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let requests: Vec<(&[Chess], u16, u16)> = part
            .iter()
            .map(|&ply| (&game.positions()[..=ply], elo, elo))
            .collect();
        for (&ply, people) in part.iter().zip(maia.predict_all(&requests)?) {
            good.extend(question(game, ply, elo, &people));
        }
    }
    Ok(Some(spread(good, count)))
}

fn question(game: &Game, ply: usize, elo: u16, people: &Prediction) -> Option<Question> {
    let position = &game.positions()[ply];
    let (_, share) = people.moves.first()?;
    (CLEAR.contains(share) && position.legal_moves().len() >= 3).then(|| Question {
        fen: game.at(ply).fen(),
        ply,
        elo,
        moves: people
            .moves
            .iter()
            .map(|(m, _)| choice(position, *m, people))
            .collect(),
    })
}

/// Some values with an equal distance between them.
fn spread<T>(all: Vec<T>, count: usize) -> Vec<T> {
    let total = all.len();
    let wanted: Vec<usize> = (0..count.min(total))
        .map(|index| index * total / count.min(total))
        .collect();
    all.into_iter()
        .enumerate()
        .filter(|(index, _)| wanted.contains(index))
        .map(|(_, value)| value)
        .collect()
}

impl Question {
    /// Gives the points for a move in UCI notation.
    pub fn answer(&self, text: &str) -> Result<Guess, CoachError> {
        // Compare the moves and not the text, because a castling has two forms.
        let game = Game::from_fen(&self.fen)?;
        let played = game.clone().play_uci(text)?;
        let find = |m: &&Choice| game.clone().play_uci(&m.uci).is_ok_and(|m| m == played);
        let (Some(usual), Some(played)) = (self.moves.first(), self.moves.iter().find(find)) else {
            return Err(CoachError::Puzzle("the question has no such move".into()));
        };
        let points = 100.0 * played.share / usual.share.max(f32::MIN_POSITIVE);
        Ok(Guess {
            played: played.clone(),
            usual: usual.clone(),
            points: points.round().clamp(0.0, 100.0) as u32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::people;

    fn ask(shares: &[(&str, f32)]) -> Option<Question> {
        let game = Game::default();
        question(&game, 0, 1500, &people(game.position(), shares))
    }

    #[test]
    fn the_points_follow_the_share() {
        let question = ask(&[("e2e4", 0.6), ("d2d4", 0.3), ("a2a3", 0.001)]).unwrap();
        let points = |text: &str| question.answer(text).unwrap().points;
        assert_eq!(
            (points("e2e4"), points("d2d4"), points("a2a3")),
            (100, 50, 0)
        );
        assert_eq!(question.answer("d2d4").unwrap().usual.san, "e4");
        assert!(question.answer("e2e5").is_err());
        assert_eq!(question.moves.len(), 20);
    }

    #[test]
    fn a_clear_answer_makes_no_question() {
        assert!(ask(&[("e2e4", 0.95)]).is_none());
        assert!(ask(&[("e2e4", 0.2), ("d2d4", 0.2)]).is_none());
    }

    #[test]
    fn a_question_can_have_the_castling_of_chess960() {
        let game = Game::from_fen("4k3/8/8/8/8/8/8/1K5R w H - 0 1").unwrap();
        let people = people(game.position(), &[("b1h1", 0.5), ("b1b2", 0.3)]);
        let question = question(&game, 0, 1500, &people).unwrap();
        let guess = question.answer("b1h1").unwrap();
        assert_eq!((guess.points, guess.played.san.as_str()), (100, "O-O"));
        assert_eq!(guess.played.uci, "b1h1");
    }

    #[test]
    fn the_questions_come_from_the_full_game() {
        assert_eq!(spread((0..10).collect(), 3), [0, 3, 6]);
        assert_eq!(spread(vec![1, 2], 5), [1, 2]);
        assert!(spread(vec![1, 2], 0).is_empty());
    }
}
