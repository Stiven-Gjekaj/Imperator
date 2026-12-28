//! The rating of a bot on the scale of Stockfish, next to its level.
//!
//! A level is a Lichess blitz rating. `imperator-cli calibrate --verify`
//! measures it against Stockfish. Measure again after each change of
//! `calibration.json`.

use slint::ComponentHandle;

use crate::table::Bot;
use crate::ui;

/// The level, and the `UCI_Elo` that it has against Stockfish. Stockfish has
/// no rating for a bot below 1100. The matches have an error of 32 to 49. Where
/// a level measured less than the level below it, both have their mean here.
const LEVELS: [(u16, u16); 20] = [
    (1100, 1277),
    (1200, 1277),
    (1300, 1303),
    (1400, 1385),
    (1500, 1385),
    (1600, 1420),
    (1700, 1492),
    (1800, 1492),
    (1900, 1603),
    (2000, 1757),
    (2100, 1883),
    (2200, 1934),
    (2300, 1952),
    (2400, 2052),
    (2500, 2394),
    (2600, 2543),
    (2700, 2748),
    (2800, 2793),
    (2900, 2859),
    (3000, 2986),
];

/// The same for the opponents of the program, because a style changes the
/// strength.
const CHARACTERS: [(&str, u16); 6] = [
    ("bruno", 1254),
    ("vesna", 1379),
    ("marek", 1582),
    ("sabira", 1752),
    ("corvin", 2016),
    ("noctara", 2809),
];

/// The rating of a level. Between two measured levels, it is an estimate in
/// steps of 10.
fn of_level(level: u16) -> Option<u16> {
    let above = LEVELS.partition_point(|(known, _)| *known < level);
    let (high, top) = *LEVELS.get(above)?;
    if high == level {
        return Some(top);
    }
    let (low, bottom) = LEVELS[above.checked_sub(1)?];
    let part = f32::from(level - low) / f32::from(high - low);
    let rating = f32::from(bottom) + part * (f32::from(top) - f32::from(bottom));
    Some((rating / 10.0).round() as u16 * 10)
}

fn write(level: u16, rating: Option<u16>) -> String {
    rating.map_or_else(|| level.to_string(), |rating| format!("{level} ({rating})"))
}

/// A level with its rating in brackets, for example "2000 (1757)".
pub fn level_text(level: u16) -> String {
    write(level, of_level(level))
}

/// The same for an opponent of the list. Nobody measured an opponent that a
/// person made, so it has no brackets.
pub fn opponent_text(key: &str, level: u16) -> String {
    let found = CHARACTERS.iter().find(|(name, _)| *name == key);
    write(level, found.map(|(_, rating)| *rating))
}

pub fn bot_text(bot: &Bot) -> String {
    if bot.key.is_empty() {
        level_text(bot.elo)
    } else {
        opponent_text(&bot.key, bot.elo)
    }
}

pub fn connect(window: &ui::MainWindow) {
    window
        .global::<ui::Rating>()
        .on_text(|level| level_text(u16::try_from(level).unwrap_or_default()).into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measured_level_shows_its_rating() {
        for (level, rating) in LEVELS {
            assert_eq!(level_text(level), format!("{level} ({rating})"));
        }
    }

    #[test]
    fn a_level_between_two_others_shows_an_estimate() {
        for pair in LEVELS.windows(2) {
            let [(low, bottom), (high, top)] = pair else {
                unreachable!()
            };
            let rating = of_level(low.midpoint(*high)).unwrap();
            assert_eq!(rating % 10, 0);
            assert!(rating.abs_diff(bottom.midpoint(*top)) <= 5);
        }
    }

    #[test]
    fn a_bot_that_nobody_measured_has_no_brackets() {
        assert_eq!(level_text(LEVELS[0].0 - 50), (LEVELS[0].0 - 50).to_string());
        assert_eq!(opponent_text("made-by-a-person", 1500), "1500");
    }

    #[test]
    fn each_name_is_an_opponent_of_the_program() {
        let all = imperator_opponents::Opponent::all();
        for (name, _) in CHARACTERS {
            assert!(all.iter().any(|(key, _)| key == name), "{name}");
        }
    }
}
