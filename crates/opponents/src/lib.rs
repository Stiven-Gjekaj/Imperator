//! Changes the character of an opponent into a way to play.

use imperator_brain::{Book, Manner, Taste};
use imperator_core::Elo;
use imperator_core::pgn::Record;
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
        person: None,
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

/// Finds the player who is in the most games, and the openings of that player.
/// The opening with the most games is first. `None` is a file with no game.
pub fn learn(records: &[Record], most: usize) -> Option<(String, Vec<String>)> {
    let mut players: Vec<(&str, usize)> = Vec::new();
    for name in records.iter().flat_map(names) {
        add(&mut players, name);
    }
    let name = first(players).next()?;
    let mut found = Vec::new();
    for record in records
        .iter()
        .filter(|record| names(record).any(|one| one == name))
    {
        if let Some(opening) = openings::of(&record.game) {
            add(&mut found, opening.name);
        }
    }
    let found = first(found).take(most).map(str::to_string).collect();
    Some((name.to_string(), found))
}

fn names(record: &Record) -> impl Iterator<Item = &str> {
    ["White", "Black"]
        .into_iter()
        .filter_map(|tag| record.tag(tag))
        .filter(|name| !name.is_empty() && *name != "?")
}

fn add<'a>(list: &mut Vec<(&'a str, usize)>, name: &'a str) {
    match list.iter_mut().find(|(one, _)| *one == name) {
        Some((_, count)) => *count += 1,
        None => list.push((name, 1)),
    }
}

fn first(mut list: Vec<(&str, usize)>) -> impl Iterator<Item = &str> {
    list.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    list.into_iter().map(|(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_the_openings_of_the_usual_player() {
        let pgn = "[White \"Ana\"]\n[Black \"Bo\"]\n\n1. d4 d5 2. c4 *\n\n\
             [White \"Cy\"]\n[Black \"Ana\"]\n\n1. e4 c5 *\n\n\
             [White \"Di\"]\n[Black \"Ana\"]\n\n1. e4 c5 *\n\n\
             [White \"Bo\"]\n[Black \"Cy\"]\n\n1. e4 e5 *\n";
        let records: Vec<Record> = imperator_core::pgn::Records::new(pgn.as_bytes())
            .map(Result::unwrap)
            .collect();
        let (name, openings) = learn(&records, 8).unwrap();
        assert_eq!(name, "Ana");
        assert_eq!(openings, ["Sicilian Defense", "Queen's Gambit"]);
        assert_eq!(learn(&records, 1).unwrap().1.len(), 1);
        assert!(learn(&[], 8).is_none());
    }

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
