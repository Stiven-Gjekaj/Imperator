//! Opening practice against the moves that people really play.

use imperator_core::Game;
use imperator_maia::{Maia, MaiaError, Prediction};
use serde::{Deserialize, Serialize};
use shakmaty::{Move, Position};

use crate::CoachError;
use crate::review::{Choice, Side, choice, uci};

/// A line that a person wants to learn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opening {
    pub name: String,
    /// The moves from the first position, in UCI notation.
    pub moves: Vec<String>,
}

/// A practice game of one opening.
///
/// The bot plays the moves of the opening while the person does. After that,
/// it plays as people at the level do.
#[derive(Clone, Debug)]
pub struct Practice {
    opening: Opening,
    /// The side of the person.
    side: Side,
    /// The level of the people, in Elo.
    elo: u16,
    game: Game,
}

/// What a move of the person means.
#[derive(Clone, Debug, PartialEq)]
pub enum Judgement {
    /// The move is in the opening.
    Book,
    /// The person left the opening. The opening has a different move.
    Left { expected: Choice, played: Choice },
    /// The opening is at its end, or the person left it before.
    After { played: Choice },
}

/// People play a move with a smaller share by accident.
const RARE: f32 = 0.03;

impl Practice {
    /// Fails if a move of the opening is not legal.
    pub fn new(opening: Opening, side: Side, elo: u16) -> Result<Practice, CoachError> {
        let mut check = Game::default();
        for m in &opening.moves {
            check.play_uci(m)?;
        }
        Ok(Practice {
            opening,
            side,
            elo,
            game: Game::default(),
        })
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    /// True if the person has the next move.
    pub fn is_turn(&self) -> bool {
        Side::from(self.game.position().turn()) == self.side
    }

    /// The next move of the opening, if the game is still in it.
    pub fn book(&self) -> Option<&str> {
        let played = self.game.moves();
        let same = played
            .iter()
            .zip(&self.opening.moves)
            .all(|(m, book)| uci(self.game.position(), *m) == *book);
        let next = self.opening.moves.get(played.len())?;
        same.then_some(next.as_str())
    }

    /// The moves that people at the level play now.
    pub fn people(&self, maia: &mut Maia) -> Result<Prediction, MaiaError> {
        maia.predict(self.game.positions(), self.elo, self.elo)
    }

    /// Plays a move of the person. `people` comes from [`Practice::people`]
    /// before the move.
    pub fn play(&mut self, text: &str, people: &Prediction) -> Result<Judgement, CoachError> {
        let before = self.game.position().clone();
        let book = self.book().map(str::to_string);
        let m = self.game.play_uci(text)?;
        let played = choice(&before, m, people);
        Ok(match book {
            Some(book) if book == played.uci => Judgement::Book,
            Some(book) => {
                let expected = people
                    .moves
                    .iter()
                    .find(|(other, _)| uci(&before, *other) == book);
                match expected {
                    Some((other, _)) => Judgement::Left {
                        expected: choice(&before, *other, people),
                        played,
                    },
                    None => Judgement::After { played },
                }
            }
            None => Judgement::After { played },
        })
    }

    /// Plays the answer of the bot. `random` is a number from 0 to 1 that
    /// selects one of the human moves.
    ///
    /// Returns `None` if the game is at its end.
    pub fn answer(&mut self, people: &Prediction, random: f32) -> Result<Option<Move>, CoachError> {
        if let Some(book) = self.book().map(str::to_string) {
            return Ok(Some(self.game.play_uci(&book)?));
        }
        let Some(m) = select(people, random) else {
            return Ok(None);
        };
        self.game.play(m)?;
        Ok(Some(m))
    }
}

/// Selects a move with its human probability, but no rare move.
fn select(people: &Prediction, random: f32) -> Option<Move> {
    let (first, _) = *people.moves.first()?;
    let usual: Vec<(Move, f32)> = people
        .moves
        .iter()
        .copied()
        .filter(|(_, share)| *share >= RARE)
        .collect();
    let mut rest = random.clamp(0.0, 1.0) * usual.iter().map(|(_, share)| share).sum::<f32>();
    for &(m, share) in &usual {
        if rest < share {
            return Some(m);
        }
        rest -= share;
    }
    Some(usual.last().map_or(first, |(m, _)| *m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::people;
    use shakmaty::Chess;

    fn italian(side: Side) -> Practice {
        let opening = Opening {
            name: "Italian Game".into(),
            moves: ["e2e4", "e7e5", "g1f3", "b8c6", "f1c4"]
                .map(String::from)
                .to_vec(),
        };
        Practice::new(opening, side, 1500).unwrap()
    }

    fn now(practice: &Practice, shares: &[(&str, f32)]) -> Prediction {
        people(practice.game().position(), shares)
    }

    #[test]
    fn the_bot_follows_the_opening() {
        let mut practice = italian(Side::White);
        assert!(practice.is_turn());
        let shares = now(&practice, &[("e2e4", 0.6)]);
        assert_eq!(practice.play("e2e4", &shares).unwrap(), Judgement::Book);
        // People play c5 more often here, but the opening has e5.
        let shares = now(&practice, &[("c7c5", 0.9)]);
        let m = practice.answer(&shares, 0.0).unwrap().unwrap();
        assert_eq!(uci(&Chess::default(), m), "e7e5");
        assert_eq!(practice.book(), Some("g1f3"));
    }

    #[test]
    fn tells_the_move_of_the_opening_after_an_error() {
        let mut practice = italian(Side::White);
        let shares = now(&practice, &[("e2e4", 0.6), ("d2d4", 0.3)]);
        let Judgement::Left { expected, played } = practice.play("d2d4", &shares).unwrap() else {
            panic!("d4 is not in the opening");
        };
        assert_eq!((expected.san.as_str(), expected.share), ("e4", 0.6));
        assert_eq!((played.san.as_str(), played.share), ("d4", 0.3));
        // After that, the bot plays as people do.
        let shares = now(&practice, &[("g8f6", 0.7), ("d7d5", 0.3)]);
        let m = practice.answer(&shares, 0.9).unwrap().unwrap();
        assert_eq!(uci(&Chess::default(), m), "d7d5");
        let shares = now(&practice, &[("c2c4", 1.0)]);
        let judged = practice.play("c2c4", &shares).unwrap();
        assert!(matches!(judged, Judgement::After { .. }));
    }

    #[test]
    fn the_random_number_selects_by_the_share() {
        let practice = italian(Side::Black);
        let shares = now(
            &practice,
            &[("e2e4", 0.5), ("d2d4", 0.3), ("c2c4", 0.18), ("h2h4", 0.02)],
        );
        let mut counts = [0; 4];
        for index in 0..1000 {
            let m = select(&shares, index as f32 / 1000.0).unwrap();
            let names = ["e2e4", "d2d4", "c2c4", "h2h4"];
            counts[names
                .iter()
                .position(|name| *name == uci(&Chess::default(), m))
                .unwrap()] += 1;
        }
        assert!((counts[0] - 510i32).abs() <= 2, "{counts:?}");
        assert!((counts[2] - 184i32).abs() <= 2, "{counts:?}");
        assert_eq!(counts[3], 0);
        assert_eq!(select(&shares, 1.0), select(&shares, 0.99));
    }

    #[test]
    fn refuses_an_opening_that_is_not_legal() {
        let opening = Opening {
            name: "No".into(),
            moves: vec!["e2e5".into()],
        };
        assert!(Practice::new(opening, Side::White, 1500).is_err());
    }
}
