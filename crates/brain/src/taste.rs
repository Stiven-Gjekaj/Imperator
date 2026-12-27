//! The character of an opponent: which of the human moves it likes more.
//!
//! A taste does not add an engine. It changes the weights of the moves that
//! the level already has, so the level changes only a little.

use std::collections::HashMap;

use crate::Persona;
use imperator_core::{Game, game::key};
use shakmaty::attacks::king_attacks;
use shakmaty::{Bitboard, Chess, Color, Move, Position, Role};

/// The largest effect of one value on a free choice.
const STRENGTH: f32 = 1.0;
/// How often the opponent plays its own opening.
pub(crate) const LOYALTY: f64 = 0.9;
/// Below this probability the opponent does not know the opening move.
const KNOWN: f32 = 0.002;

/// Each value is from -1 to 1, and 0 is neutral.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Manner {
    /// 1 goes for the king, and -1 stays near its own pieces.
    pub attack: f32,
    /// 1 exchanges pieces, and -1 keeps them.
    pub trade: f32,
}

/// The moves that the opponent prefers at the start of a game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book(HashMap<u64, Vec<(Move, f32)>>);

impl Book {
    /// Adds the moves of one side in a game. A larger weight makes them more
    /// probable.
    pub fn add(&mut self, game: &Game, side: Color, weight: f32) {
        for (position, play) in game.positions().iter().zip(game.moves()) {
            if position.turn() != side {
                continue;
            }
            let moves = self.0.entry(key(position)).or_default();
            match moves.iter_mut().find(|(other, _)| other == play) {
                Some((_, old)) => *old += weight,
                None => moves.push((*play, weight)),
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The moves for this position that a human at this level also knows.
    pub(crate) fn moves(&self, position: &Chess, human: &[(Move, f32)]) -> Vec<(Move, f32)> {
        let Some(book) = self.0.get(&key(position)) else {
            return Vec::new();
        };
        let known = human.iter().filter(|(_, chance)| *chance >= KNOWN);
        let moves = known.filter_map(|(play, chance)| {
            let (_, weight) = book.iter().find(|(other, _)| other == play)?;
            // The root keeps the rare openings of the opponent alive.
            Some((*play, weight * chance.sqrt()))
        });
        normal(moves.collect())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taste {
    pub manner: Manner,
    pub book: Book,
    /// The person that plays. The built-in opponents have none.
    pub person: Option<Persona>,
}

impl Taste {
    /// Changes the weights of the moves. A neutral manner changes nothing.
    pub(crate) fn bend(&self, game: &Game, moves: Vec<(Move, f32)>) -> Vec<(Move, f32)> {
        let moves = match &self.person {
            Some(person) => person.bend(game, moves),
            None => moves,
        };
        let position = game.position();
        let Manner { attack, trade } = self.manner;
        if attack == 0.0 && trade == 0.0 {
            return moves;
        }
        // A move that every human sees stays, for example a recapture.
        let free = 1.0 - moves.iter().map(|(_, weight)| *weight).fold(0.0, f32::max);
        let bent = moves.into_iter().map(|(play, weight)| {
            let like = attack * attacks(position, play) + trade * trades(position, play);
            (play, weight * (STRENGTH * free * like).exp())
        });
        normal(bent.collect())
    }
}

fn normal(mut moves: Vec<(Move, f32)>) -> Vec<(Move, f32)> {
    let sum: f32 = moves.iter().map(|(_, weight)| weight).sum();
    for (_, weight) in &mut moves {
        *weight /= sum;
    }
    moves
}

/// How much a move goes for the king of the other side, from -1 to 2.
pub(crate) fn attacks(position: &Chess, play: Move) -> f32 {
    let side = position.turn();
    let Ok(after) = position.clone().play(play) else {
        return 0.0;
    };
    let Some(king) = after.board().king_of(!side) else {
        return 0.0;
    };
    let to = play.to();
    let zone = king_attacks(king) | Bitboard::from_square(king);
    let reach = (after.board().attacks_from(to) & zone).count() as f32;
    let mut points = (reach * 0.35).min(1.0);
    if after.is_check() {
        points += 0.6;
    }
    let Some(from) = play.from() else {
        return points;
    };
    let ahead = |square: shakmaty::Square| {
        let rank = u32::from(square.rank()) as f32;
        side.fold_wb(rank, 7.0 - rank)
    };
    match play.role() {
        // A pawn that runs to the king opens the way for the pieces.
        Role::Pawn if king.file().distance(to.file()) <= 1 && ahead(to) >= 3.0 => points += 0.5,
        Role::Pawn | Role::King => {}
        _ if ahead(to) < ahead(from) => points -= 0.6,
        _ if ahead(to) > ahead(from) => points += 0.2,
        _ => {}
    }
    points.clamp(-1.0, 2.0)
}

/// 1 for an exchange of two pieces with the same value.
pub(crate) fn trades(position: &Chess, play: Move) -> f32 {
    let value = |role: Role| match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 0,
    };
    let Some(captured) = play.capture() else {
        return 0.0;
    };
    let defended = !position
        .board()
        .attacks_to(play.to(), !position.turn(), position.board().occupied())
        .is_empty();
    if value(captured) == value(play.role()) && defended {
        if captured == Role::Pawn { 0.4 } else { 1.0 }
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The weights of two moves after the taste, from equal ones.
    fn bent(fen: &str, manner: Manner, moves: [&str; 2]) -> [f32; 2] {
        let game = Game::from_fen(fen).unwrap();
        let equal = moves.map(|text| {
            let play = game.clone().play_uci(text).unwrap();
            (play, 0.5)
        });
        let taste = Taste {
            manner,
            ..Taste::default()
        };
        let out = taste.bend(&game, equal.to_vec());
        assert!((out.iter().map(|(_, weight)| weight).sum::<f32>() - 1.0).abs() < 1e-5);
        [out[0].1, out[1].1]
    }

    const QUIET: &str = "r1bq1rk1/pppp1ppp/2n2n2/4p3/4P3/3B1N2/PPPP1PPP/RNBQ1RK1 w - - 0 1";

    #[test]
    fn an_attacker_goes_forward_and_a_defender_goes_back() {
        let manner = |attack| Manner { attack, trade: 0.0 };
        let [forward, back] = bent(QUIET, manner(0.8), ["f3g5", "f3e1"]);
        assert!(forward > 0.6, "{forward} {back}");
        let [forward, back] = bent(QUIET, manner(-0.8), ["f3g5", "f3e1"]);
        assert!(back > 0.6, "{forward} {back}");
    }

    #[test]
    fn a_trader_takes_a_defended_piece() {
        let fen = "r2q1rk1/ppp2ppp/2np1n2/4p1B1/2B1P1b1/2NP1N2/PPP2PPP/R2Q1RK1 w - - 0 1";
        let manner = |trade| Manner { attack: 0.0, trade };
        assert!(bent(fen, manner(0.8), ["g5f6", "a2a3"])[0] > 0.55);
        assert!(bent(fen, manner(-0.8), ["g5f6", "a2a3"])[0] < 0.45);
        assert_eq!(bent(fen, manner(0.0), ["g5f6", "a2a3"]), [0.5, 0.5]);
    }

    #[test]
    fn a_move_that_everybody_sees_stays() {
        let game = Game::from_fen(QUIET).unwrap();
        let play = |text: &str| game.clone().play_uci(text).unwrap();
        let taste = Taste {
            manner: Manner {
                attack: 1.0,
                trade: 0.0,
            },
            ..Taste::default()
        };
        let moves = vec![(play("f3e1"), 0.97), (play("f3g5"), 0.03)];
        let out = taste.bend(&game, moves);
        assert!(out[0].1 > 0.95, "{}", out[0].1);
    }

    #[test]
    fn a_book_has_only_the_moves_of_its_side() {
        let mut game = Game::default();
        for text in ["e2e4", "c7c5", "g1f3"] {
            game.play_uci(text).unwrap();
        }
        let mut book = Book::default();
        book.add(&game, Color::Black, 1.0);
        let human = |position: &Chess| -> Vec<(Move, f32)> {
            let legal = position.legal_moves();
            let chance = 1.0 / legal.len() as f32;
            legal.iter().map(|play| (*play, chance)).collect()
        };
        let at = |moves: usize| &game.positions()[moves];
        assert!(book.moves(at(0), &human(at(0))).is_empty());
        let moves = book.moves(at(1), &human(at(1)));
        assert_eq!(moves, vec![(game.moves()[1], 1.0)]);
        // A person at this level does not know the move.
        let rare: Vec<_> = human(at(1)).iter().map(|(m, _)| (*m, 0.0001)).collect();
        assert!(book.moves(at(1), &rare).is_empty());
    }
}
