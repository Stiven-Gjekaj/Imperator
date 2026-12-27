//! The options that a chess GUI shows.

use imperator_core::Elo;

/// The values of the options.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// If this is false, the engine plays at its highest level.
    pub limit_strength: bool,
    pub elo: Elo,
    /// The rating of the opponent. `None` means the same as the engine.
    pub opponent: Option<Elo>,
    /// Multiplies the temperature of the level, in percent.
    pub temperature: u32,
    /// The engine waits as long as a human before it answers.
    pub human_timing: bool,
    pub threads: usize,
    pub hash: usize,
    /// The number of nodes for each search of Stockfish.
    pub nodes: u64,
    /// The file with a different calibration table.
    pub calibration: Option<String>,
    /// The key of an opponent, or the file of one.
    pub character: Option<String>,
    /// A seed makes the choices the same each time. Zero means no seed.
    pub seed: u64,
    /// The number of a personality. Zero means the mean of all humans.
    pub personality: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingError {
    Name(String),
    Value { name: String, value: String },
}

impl std::error::Error for SettingError {}

impl std::fmt::Display for SettingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingError::Name(name) => write!(f, "there is no option {name}"),
            SettingError::Value { name, value } => {
                write!(f, "the option {name} does not accept {value:?}")
            }
        }
    }
}

const MAX_THREADS: usize = 1024;
const MAX_HASH: usize = 1 << 20;

impl Settings {
    pub fn new(threads: usize, hash: usize, nodes: u64) -> Settings {
        Settings {
            limit_strength: true,
            elo: Elo::nearest(1500),
            opponent: None,
            temperature: 100,
            human_timing: false,
            threads,
            hash,
            nodes,
            calibration: None,
            character: None,
            seed: 0,
            personality: 0,
        }
    }

    /// The rating that the engine plays at.
    pub fn level(&self) -> Elo {
        if self.limit_strength {
            self.elo
        } else {
            Elo::MAX
        }
    }

    /// The lines that tell the GUI about the options and their defaults.
    pub fn options(&self) -> Vec<String> {
        let spin = |name: &str, value: u64, min: u64, max: u64| {
            format!("option name {name} type spin default {value} min {min} max {max}")
        };
        let (low, high) = (Elo::MIN.get().into(), Elo::MAX.get().into());
        vec![
            format!(
                "option name UCI_LimitStrength type check default {}",
                self.limit_strength
            ),
            spin("UCI_Elo", self.elo.get().into(), low, high),
            spin(
                "OpponentElo",
                self.opponent.map_or(0, |elo| elo.get().into()),
                0,
                high,
            ),
            spin("Temperature", self.temperature.into(), 0, 1000),
            format!(
                "option name HumanTiming type check default {}",
                self.human_timing
            ),
            spin("Threads", self.threads as u64, 1, MAX_THREADS as u64),
            spin("Hash", self.hash as u64, 1, MAX_HASH as u64),
            spin("Nodes", self.nodes, 1, 1_000_000_000),
            spin("Seed", self.seed, 0, i32::MAX as u64),
            spin("Personality", self.personality, 0, i32::MAX as u64),
            "option name Calibration type string default <empty>".to_string(),
            "option name Character type string default <empty>".to_string(),
        ]
    }

    /// Changes one option. The name can have small or large letters.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), SettingError> {
        let value = value.trim();
        let wrong = || SettingError::Value {
            name: name.into(),
            value: value.into(),
        };
        let number = |min: u64, max: u64| {
            let number: u64 = value.parse().map_err(|_| wrong())?;
            (min..=max)
                .contains(&number)
                .then_some(number)
                .ok_or_else(wrong)
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "uci_limitstrength" => self.limit_strength = check(value).ok_or_else(wrong)?,
            "uci_elo" => self.elo = value.parse().map_err(|_| wrong())?,
            "opponentelo" => {
                self.opponent = match number(0, Elo::MAX.get().into())? {
                    0 => None,
                    elo => Some(Elo::nearest(elo as i64)),
                }
            }
            "temperature" => self.temperature = number(0, 1000)? as u32,
            "humantiming" => self.human_timing = check(value).ok_or_else(wrong)?,
            "threads" => self.threads = number(1, MAX_THREADS as u64)? as usize,
            "hash" => self.hash = number(1, MAX_HASH as u64)? as usize,
            "nodes" => self.nodes = number(1, 1_000_000_000)?,
            "seed" => self.seed = number(0, i32::MAX as u64)?,
            "personality" => self.personality = number(0, i32::MAX as u64)?,
            "calibration" => self.calibration = text(value),
            "character" => self.character = text(value),
            _ => return Err(SettingError::Name(name.into())),
        }
        Ok(())
    }
}

/// GUIs write an empty text in two ways.
fn text(value: &str) -> Option<String> {
    (!value.is_empty() && value != "<empty>").then(|| value.to_string())
}

fn check(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings::new(1, 16, 1000)
    }

    #[test]
    fn each_option_that_the_gui_sees_accepts_its_default() {
        for line in settings().options() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let default = words.iter().position(|word| *word == "default").unwrap();
            let mut changed = settings();
            changed.set(words[2], words[default + 1]).unwrap();
            assert_eq!(changed, settings(), "{line}");
        }
    }

    #[test]
    fn refuses_a_value_that_is_not_in_the_range() {
        for (name, value) in [
            ("UCI_Elo", "399"),
            ("UCI_Elo", "3001"),
            ("Temperature", "-1"),
            ("Threads", "0"),
            ("UCI_LimitStrength", "yes"),
        ] {
            let mut changed = settings();
            assert!(changed.set(name, value).is_err(), "{name} {value}");
            assert_eq!(changed, settings());
        }
        assert!(settings().set("Ponder", "true").is_err());
    }

    #[test]
    fn with_no_limit_the_level_is_the_highest() {
        let mut changed = settings();
        changed.set("uci_elo", "800").unwrap();
        assert_eq!(changed.level().get(), 800);
        changed.set("UCI_LimitStrength", "false").unwrap();
        assert_eq!(changed.level(), Elo::MAX);
    }
}
