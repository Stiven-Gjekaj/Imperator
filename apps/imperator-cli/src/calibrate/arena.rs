//! Matches with fastchess.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, bail, ensure};
use imperator_brain::{Calibration, Level, Style};

use super::fit::Score;

/// The range of `UCI_Elo` in Stockfish 19.
pub const STOCKFISH: std::ops::RangeInclusive<u16> = 1320..=3190;

pub struct Arena {
    pub fastchess: PathBuf,
    pub engine: PathBuf,
    pub stockfish: PathBuf,
    pub openings: PathBuf,
    /// The folder for the files of the matches.
    pub folder: PathBuf,
    pub concurrency: usize,
    pub nodes: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum Opponent {
    Stockfish(u16),
    Imperator(Level),
}

impl Opponent {
    pub fn elo(self) -> u16 {
        match self {
            Opponent::Stockfish(elo) => elo,
            Opponent::Imperator(level) => level.elo,
        }
    }
}

impl std::fmt::Display for Opponent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Opponent::Stockfish(elo) => write!(f, "Stockfish {elo}"),
            Opponent::Imperator(level) => write!(f, "Imperator {}", level.elo),
        }
    }
}

/// The depth where Stockfish chooses its move at a `UCI_Elo`.
///
/// Stockfish converts the Elo to a level, and chooses the move at the depth
/// 1 + level. Then it searches to the end of its time and does not use the
/// result. So a limit at this depth gives the same moves in less time. See
/// `struct Skill` in `search.h` of Stockfish 19.
pub fn depth(elo: u16) -> u32 {
    let range = f64::from(STOCKFISH.end() - STOCKFISH.start());
    let e = f64::from(elo.clamp(*STOCKFISH.start(), *STOCKFISH.end()) - STOCKFISH.start()) / range;
    let level = ((37.2473 * e - 40.8525) * e + 22.2943) * e - 0.311438;
    1 + level.clamp(0.0, 19.0) as u32
}

impl Arena {
    /// Plays a style against an opponent. Each opening has two games.
    pub fn play(
        &self,
        elo: u16,
        style: Style,
        character: Option<&str>,
        opponent: Opponent,
        games: u32,
        seed: u64,
    ) -> anyhow::Result<Score> {
        let mut command = Command::new(&self.fastchess);
        command.current_dir(&self.folder);
        self.imperator(&mut command, "Player", Level { elo, style })?;
        if let Some(key) = character {
            // The options before this one can come later, and the level of the
            // character is the same.
            command.arg(format!("option.Character={key}"));
        }
        match opponent {
            Opponent::Stockfish(elo) => {
                command.arg("-engine").args([
                    format!("cmd={}", self.stockfish.display()),
                    "name=Opponent".into(),
                    format!("plies={}", depth(elo)),
                    "option.UCI_LimitStrength=true".into(),
                    format!("option.UCI_Elo={elo}"),
                ]);
            }
            Opponent::Imperator(level) => self.imperator(&mut command, "Opponent", level)?,
        }
        command.args(["-each", "option.Threads=1", "option.Hash=16"]);
        command.arg("-openings");
        command.arg(format!("file={}", self.openings.display()));
        command.args(["format=epd", "order=random", "-srand", &seed.to_string()]);
        command.args(["-rounds", &games.div_ceil(2).to_string()]);
        command.args(["-games", "2", "-repeat", "-maxmoves", "200"]);
        command.args(["-concurrency", &self.concurrency.to_string()]);
        let name = character.map_or_else(|| elo.to_string(), str::to_string);
        command.args(["-pgnout", &format!("file=calibration-{name}.pgn")]);
        let output = command
            .output()
            .with_context(|| format!("cannot start {}", self.fastchess.display()))?;
        let text = String::from_utf8_lossy(&output.stdout);
        ensure!(
            output.status.success(),
            "fastchess failed: {text}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        for fault in ["illegal move", "disconnects", "stalls", "loses on time"] {
            if text.contains(fault) {
                bail!("a game ended because an engine {fault}: {text}");
            }
        }
        read(&text).with_context(|| format!("cannot read the result of fastchess: {text}"))
    }

    /// Adds Imperator with a table that has one style only.
    fn imperator(&self, command: &mut Command, name: &str, level: Level) -> anyhow::Result<()> {
        let file = self.folder.join(format!("{name}.json"));
        write(&file, &Calibration::new(vec![level])?)?;
        command.arg("-engine").args([
            format!("cmd={}", self.engine.display()),
            format!("name={name}"),
            // Imperator does not use the depth, but fastchess needs a limit.
            "plies=1".into(),
            format!("option.UCI_Elo={}", level.elo),
            format!("option.Nodes={}", self.nodes),
            format!("option.Calibration={}", file.display()),
        ]);
        Ok(())
    }
}

/// Writes a table with one level on each line.
pub fn write(path: &Path, table: &Calibration) -> anyhow::Result<()> {
    std::fs::write(path, table.to_json())
        .with_context(|| format!("cannot write {}", path.display()))
}

/// Reads the last line such as `Games: 10, Wins: 4, Losses: 3, Draws: 3`.
fn read(text: &str) -> Option<Score> {
    let line = text.lines().rfind(|line| line.contains("Wins:"))?;
    let number = |name: &str| {
        let (_, rest) = line.split_once(name)?;
        let digits: String = rest
            .trim()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    };
    Some(Score {
        wins: number("Wins:")?,
        draws: number("Draws:")?,
        losses: number("Losses:")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_last_result() {
        let text = "Games: 2, Wins: 0, Losses: 2, Draws: 0, Points: 0.0 (0.00 %)\n\
                    Games: 10, Wins: 4, Losses: 3, Draws: 3, Points: 5.5 (55.00 %)\n";
        let score = Score {
            wins: 4,
            draws: 3,
            losses: 3,
        };
        assert_eq!(read(text), Some(score));
        assert_eq!(read("no games"), None);
    }

    #[test]
    fn the_depth_grows_with_the_elo() {
        assert_eq!(depth(1320), 1);
        assert_eq!(depth(3190), 19);
        assert!((1320..3190).all(|elo| depth(elo) <= depth(elo + 1)));
    }
}
