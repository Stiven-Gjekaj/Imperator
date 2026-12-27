//! The choices of the person that stay after the program stops.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Each field has a value for a file that an older version wrote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The name of the person, for the games.
    pub name: String,
    /// The names of the person in PGN files, with commas between them.
    pub other_names: String,
    /// The rating of the person on the Lichess blitz scale. 0 is unknown.
    pub rating: u16,
    /// The questions of the first start are complete.
    pub welcomed: bool,

    // The page for a new game.
    /// The key of the opponent, or an empty text for a level only.
    pub opponent: String,
    pub mode: i32,
    pub level: u16,
    pub other_level: u16,
    pub side: i32,
    pub clock: i32,
    pub minutes: u32,
    pub increment: u32,
    pub human_time: bool,
    pub adaptive: bool,
    /// The games that moved the level that adapts.
    pub adaptive_games: u32,
    /// The level of the people in the training. 0 is the usual one.
    pub train_level: u16,
    pub puzzle_rating: u16,
    pub puzzle_themes: Vec<String>,
    /// The line of the puzzle file where the next lesson starts.
    pub puzzle_line: usize,
    /// The level of the ladder that the person must beat now.
    pub ladder_level: u16,

    // The bot account on Lichess.
    /// The name of the account. An empty text means that there is no token.
    pub li_account: String,
    pub li_opponent: String,
    pub li_level: u16,
    pub li_rated: bool,
    pub li_people: bool,
    pub li_bots: bool,
    pub li_960: bool,
    /// Accept only the ratings from `li_lowest` to `li_highest`.
    pub li_ratings: bool,
    pub li_lowest: u16,
    pub li_highest: u16,
    /// The limits for the time at the start, in minutes.
    pub li_fastest: u32,
    pub li_slowest: u32,

    // The player that uses the mouse on a different board.
    /// The name of the board that it knows.
    pub sc_board: String,
    /// 0 is White, 1 is Black, and 2 is the two sides.
    pub sc_side: i32,
    pub sc_white: u16,
    pub sc_black: u16,
    pub sc_clock: i32,
    pub sc_clicks: bool,
    pub sc_speed: f32,
    /// The player continues by itself when the board shows a different game.
    pub sc_live: bool,

    // The personality of Imperator.
    /// Imperator plays as one person, and not as a crowd.
    pub persona_on: bool,
    /// It has good days and bad days.
    pub persona_form: bool,
    /// It learns from its games.
    pub persona_learns: bool,
    /// It also learns from the games on the screen.
    pub persona_screen: bool,

    // The board.
    pub board: String,
    pub pieces: String,
    pub sounds: String,
    pub show_targets: bool,
    pub show_last: bool,
    pub show_check: bool,
    pub coordinates: bool,
    pub premove: bool,
    pub queen: bool,
    /// The time of an animation in milliseconds. 0 is off.
    pub slide: u32,

    // The window.
    /// 0: as the system, 1: light, 2: dark.
    pub scheme: i32,
    pub zoom: f32,
    pub reduce_motion: bool,
    pub volume: f32,
    /// The code of the language, or an empty text for the system language.
    pub language: String,
    /// The own keys of the commands, see `commands::COMMANDS`.
    pub keys: BTreeMap<String, String>,
    /// The place of the panel next to the board. 0: right, 1: left, 2: below.
    pub panel: i32,
    pub show_moves: bool,
    pub show_captured: bool,
    pub show_opening: bool,
    pub show_portraits: bool,

    // The use of the network. The person switches each one.
    pub net_models: bool,
    pub net_friend: bool,
    pub net_lichess: bool,
    pub net_import: bool,
    pub net_puzzles: bool,
    pub net_update: bool,
    /// A friend game goes through a relay, and the friend sees no address.
    pub relay_only: bool,
    /// The address of your own relay. Empty uses the public relays.
    pub relay: String,
    pub chat: bool,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            name: String::new(),
            other_names: String::new(),
            rating: 0,
            welcomed: false,
            opponent: String::new(),
            mode: 0,
            level: 1200,
            other_level: 1200,
            side: 2,
            clock: 0,
            minutes: 10,
            increment: 5,
            human_time: true,
            adaptive: false,
            adaptive_games: 0,
            train_level: 0,
            puzzle_rating: 0,
            puzzle_themes: Vec::new(),
            puzzle_line: 0,
            ladder_level: 400,
            li_account: String::new(),
            li_opponent: String::new(),
            li_level: 1500,
            li_rated: false,
            li_people: true,
            li_bots: true,
            li_960: false,
            li_ratings: false,
            li_lowest: 600,
            li_highest: 3000,
            li_fastest: 1,
            li_slowest: 30,
            sc_board: String::new(),
            sc_side: 0,
            sc_white: 1500,
            sc_black: 1500,
            sc_clock: 3,
            sc_clicks: false,
            sc_speed: 1.0,
            sc_live: false,
            persona_on: true,
            persona_form: true,
            persona_learns: true,
            persona_screen: true,
            board: "imperial".to_string(),
            pieces: String::new(),
            sounds: "wood".to_string(),
            show_targets: true,
            show_last: true,
            show_check: true,
            coordinates: true,
            premove: true,
            queen: false,
            slide: 180,
            scheme: 0,
            zoom: 1.0,
            reduce_motion: false,
            volume: 0.7,
            language: String::new(),
            keys: BTreeMap::new(),
            panel: 0,
            show_moves: true,
            show_captured: true,
            show_opening: true,
            show_portraits: true,
            net_models: true,
            net_friend: true,
            net_lichess: true,
            net_import: true,
            net_puzzles: true,
            net_update: false,
            relay_only: false,
            relay: String::new(),
            chat: true,
        }
    }
}

pub fn path(data: &Path) -> PathBuf {
    data.join("settings.json")
}

impl Prefs {
    /// Reads the file. A file with a fault moves to the side, and the person
    /// starts with the usual choices.
    pub fn read(path: &Path) -> Prefs {
        let Ok(text) = fs::read_to_string(path) else {
            return Prefs::default();
        };
        match serde_json::from_str(&text) {
            Ok(prefs) => prefs,
            Err(error) => {
                crate::log::say(format!("{} has a fault: {error}", path.display()));
                let _ = fs::rename(path, path.with_extension("fault"));
                Prefs::default()
            }
        }
    }

    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).expect("the choices are plain data")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_file_keeps_its_choices() {
        let prefs: Prefs = serde_json::from_str(r#"{"level": 1750, "gone": 3}"#).unwrap();
        assert_eq!(prefs.level, 1750);
        assert_eq!(prefs.slide, Prefs::default().slide);
    }

    #[test]
    fn a_file_with_a_fault_is_not_lost() {
        let path =
            std::env::temp_dir().join(format!("imperator-prefs-{}.json", std::process::id()));
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(Prefs::read(&path), Prefs::default());
        let kept = path.with_extension("fault");
        assert_eq!(fs::read_to_string(&kept).unwrap(), "{ not json");
        fs::remove_file(kept).unwrap();
    }
}
