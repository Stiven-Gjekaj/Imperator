//! Changes the character of an opponent into a way to play.

use imperator_brain::{Book, Manner, Taste};
use imperator_core::Elo;
use imperator_library::openings;
use shakmaty::Color;

pub use imperator_export::{Opponent, Portrait, Style};

/// The taste of an opponent: the manner and the openings.
///
/// The name of an opening also selects each longer name that starts with it.
/// The opponent goes for its openings with the two colors.
pub fn taste(opponent: &Opponent) -> Taste {
    let mut book = Book::default();
    for wanted in &opponent.openings {
        for one in openings::all() {
            let rest = one.name.strip_prefix(wanted.as_str());
            if rest.is_some_and(|rest| rest.is_empty() || rest.starts_with([':', ','])) {
                let game = one.game();
                for side in Color::ALL {
                    book.add(&game, side, 1.0);
                }
            }
        }
    }
    let part = |value: i32| value.clamp(-100, 100) as f32 / 100.0;
    Taste {
        manner: Manner {
            attack: part(opponent.style.attack),
            trade: part(opponent.style.exchange),
        },
        book,
    }
}

/// Multiplies the time of a human: from 0.5 for a fast opponent to 2 for a
/// slow one.
pub fn slowness(opponent: &Opponent) -> f32 {
    2f32.powf(-opponent.style.speed.clamp(-100, 100) as f32 / 100.0)
}

pub fn elo(opponent: &Opponent) -> Elo {
    Elo::nearest(opponent.level.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opponent(openings: &[&str], speed: i32) -> Opponent {
        let (_, mut opponent) = Opponent::all().swap_remove(0);
        opponent.openings = openings.iter().map(|name| name.to_string()).collect();
        opponent.style.speed = speed;
        opponent
    }

    #[test]
    fn each_opening_of_the_built_in_opponents_is_in_the_list() {
        for (id, all) in Opponent::all() {
            for name in &all.openings {
                let mut one = all.clone();
                one.openings = vec![name.clone()];
                assert!(!taste(&one).book.is_empty(), "{id}: {name}");
            }
        }
    }

    #[test]
    fn a_name_selects_its_variations_and_no_other_opening() {
        let all = taste(&opponent(&["Sicilian Defense"], 0)).book;
        let one = taste(&opponent(&["Sicilian Defense: Dragon Variation"], 0)).book;
        assert_ne!(all, one);
        assert!(taste(&opponent(&["Sicilian Def"], 0)).book.is_empty());
    }

    #[test]
    fn the_speed_is_symmetrical() {
        let slow = |speed| slowness(&opponent(&[], speed));
        assert_eq!([slow(-100), slow(0), slow(100)], [2.0, 1.0, 0.5]);
    }
}
