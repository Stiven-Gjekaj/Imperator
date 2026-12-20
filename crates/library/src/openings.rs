//! The names of the openings, from the Lichess list (CC0).
//!
//! `data/openings/README.md` tells the source and the license.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::OnceLock;

use imperator_core::Game;
use shakmaty::san::San;
use shakmaty::{Chess, EnPassantMode, Position, Setup};

const FILES: [&str; 5] = [
    include_str!("../data/openings/a.tsv"),
    include_str!("../data/openings/b.tsv"),
    include_str!("../data/openings/c.tsv"),
    include_str!("../data/openings/d.tsv"),
    include_str!("../data/openings/e.tsv"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Opening {
    /// The code, for example `B90`.
    pub eco: &'static str,
    /// The name in English, such as `Sicilian Defense: Najdorf Variation`.
    pub name: &'static str,
    /// The moves as in a PGN file, for example `1. e4 c5`.
    pub moves: &'static str,
}

impl Opening {
    /// The name without the variation.
    pub fn family(&self) -> &'static str {
        family(self.name)
    }

    /// The game with the moves of the opening.
    pub fn game(&self) -> Game {
        let mut game = Game::default();
        for word in self.moves.split_whitespace() {
            if word.ends_with('.') {
                continue;
            }
            let m = word.parse::<San>().ok();
            let m = m.and_then(|san| san.to_move(game.position()).ok());
            // A test plays each line of the list, so there is no fault here.
            if m.is_none_or(|m| game.play(m).is_err()) {
                break;
            }
        }
        game
    }
}

/// The name of an opening without its variation.
pub fn family(name: &str) -> &str {
    name.split(':').next().unwrap_or(name)
}

/// Each opening of the list, in the order of the codes.
pub fn all() -> &'static [Opening] {
    static ALL: OnceLock<Vec<Opening>> = OnceLock::new();
    ALL.get_or_init(|| {
        let lines = FILES.iter().flat_map(|file| file.lines().skip(1));
        lines
            .filter_map(|line| {
                let mut parts = line.split('\t');
                Some(Opening {
                    eco: parts.next()?,
                    name: parts.next()?,
                    moves: parts.next()?.trim(),
                })
            })
            .collect()
    })
}

/// The name of the last position of the game that has one. Thus a different
/// order of the moves gives the same name.
pub fn of(game: &Game) -> Option<&'static Opening> {
    static POSITIONS: OnceLock<HashMap<Setup, &'static Opening>> = OnceLock::new();
    let names = POSITIONS.get_or_init(|| {
        let positions = all().iter().map(|one| (place(one.game().position()), one));
        positions.collect()
    });
    let mut positions = game.positions().iter().rev();
    positions.find_map(|position| names.get(&place(position)).copied())
}

/// A position without the counters of the moves. Two positions are equal here
/// if they count as a repetition.
pub(crate) fn place(position: &Chess) -> Setup {
    let mut setup = position.to_setup(EnPassantMode::Legal);
    setup.halfmoves = 0;
    setup.fullmoves = NonZeroU32::MIN;
    setup
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(moves: &str) -> Option<(&'static str, &'static str)> {
        let mut game = Game::default();
        for m in moves.split_whitespace() {
            game.play_uci(m).unwrap();
        }
        of(&game).map(|opening| (opening.eco, opening.name))
    }

    #[test]
    fn each_line_of_the_list_is_a_legal_game() {
        assert!(all().len() > 3000);
        for opening in all() {
            let words = opening.moves.split_whitespace();
            let moves = words.filter(|word| !word.ends_with('.')).count();
            assert_eq!(opening.game().moves().len(), moves, "{opening:?}");
            assert!(moves > 0 && opening.eco.len() == 3, "{opening:?}");
        }
    }

    #[test]
    fn finds_the_last_position_with_a_name() {
        assert_eq!(name(""), None);
        assert_eq!(name("e2e4 c7c5"), Some(("B20", "Sicilian Defense")));
        // The moves after the opening do not change the name.
        assert_eq!(
            name("e2e4 c7c5 a2a4 a7a5 a1a3 a8a6 a3a1 a6a8"),
            name("e2e4 c7c5 a2a4")
        );
    }

    #[test]
    fn a_different_order_of_the_moves_has_the_same_name() {
        let queens_gambit = name("d2d4 d7d5 c2c4 e7e6").unwrap();
        assert_eq!(queens_gambit.1, "Queen's Gambit Declined");
        assert_eq!(name("c2c4 e7e6 d2d4 d7d5"), Some(queens_gambit));
    }

    #[test]
    fn the_family_has_no_variation() {
        assert_eq!(
            family("Sicilian Defense: Najdorf Variation"),
            "Sicilian Defense"
        );
        assert_eq!(family("Sicilian Defense"), "Sicilian Defense");
    }
}
