//! The choices of the person that stay after the program stops.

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
    /// The level of the ladder that the person must beat now.
    pub ladder_level: u16,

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
            ladder_level: 400,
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
                eprintln!("{} has a fault: {error}", path.display());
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
