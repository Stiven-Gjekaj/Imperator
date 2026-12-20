//! Finds the style of each level with matches.
//!
//! From 1100 to 3000, the opponent is Stockfish with `UCI_Elo`. Stockfish has
//! no level below 1320, so a level below 1100 plays against a level of
//! Imperator that already has a style.

mod arena;
mod fit;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, ensure};
use imperator_brain::{Brain, Calibration, Config, Level, Player, Style};
use imperator_core::{Elo, Game, files};
use imperator_opponents::Opponent as Character;

use arena::{Arena, Opponent, STOCKFISH};
use fit::{Point, Score, solve, style};

#[derive(clap::Args)]
pub struct Arguments {
    /// The fastchess program.
    #[arg(long, default_value_os_t = files::models().join("fastchess").join(program("fastchess")))]
    fastchess: PathBuf,
    /// The UCI engine. The default is next to this program.
    #[arg(long)]
    engine: Option<PathBuf>,
    /// The folder for the games and the files of the matches.
    #[arg(long, default_value = "target/calibration")]
    folder: PathBuf,
    /// The table to write. With `--verify`, the table to read.
    #[arg(long, default_value = "crates/brain/calibration.json")]
    table: PathBuf,
    /// The levels, for example `1000,1100`. The default is each level.
    #[arg(long, value_delimiter = ',')]
    levels: Vec<u16>,
    /// The games of one measurement.
    #[arg(long, default_value_t = 100)]
    games: u32,
    /// The measurements of each level.
    #[arg(long, default_value_t = 4)]
    rounds: u32,
    /// The games at the same time. Each one needs 600 MB of memory or more.
    #[arg(long, default_value_t = 6)]
    concurrency: usize,
    /// The nodes of Stockfish for each move of Imperator.
    #[arg(long, default_value_t = Config::default().nodes)]
    nodes: u64,
    /// Measures the levels of the table and does not change it.
    #[arg(long)]
    verify: bool,
    /// Measures these opponents and not the levels, for example `pip,bruno`.
    #[arg(long, value_delimiter = ',', conflicts_with = "levels")]
    characters: Vec<String>,
}

fn program(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

pub fn run(arguments: &Arguments) -> anyhow::Result<()> {
    std::fs::create_dir_all(&arguments.folder)
        .with_context(|| format!("cannot make {}", arguments.folder.display()))?;
    let folder = arguments.folder.canonicalize()?;
    let engine = match &arguments.engine {
        Some(path) => path.clone(),
        None => std::env::current_exe()?.with_file_name(program("imperator-uci")),
    };
    let find = |path: &Path| {
        path.canonicalize()
            .with_context(|| format!("cannot find {}", path.display()))
    };
    let arena = Arena {
        fastchess: find(&arguments.fastchess)?,
        engine: find(&engine)?,
        stockfish: find(&files::stockfish())?,
        openings: folder.join("openings.epd"),
        folder,
        concurrency: arguments.concurrency,
        nodes: arguments.nodes,
    };
    if !arena.openings.is_file() {
        openings(&arena.openings, 500)?;
    }
    let mut levels = arguments.levels.clone();
    if levels.is_empty() {
        levels = (Elo::MIN.get()..=Elo::MAX.get()).step_by(100).collect();
    }
    // A low level needs the levels above it.
    levels.sort_by_key(|elo| std::cmp::Reverse(*elo));
    ensure!(
        levels
            .iter()
            .all(|elo| Elo::nearest((*elo).into()).get() == *elo),
        "a level is from {} to {}",
        Elo::MIN,
        Elo::MAX
    );
    let text = std::fs::read_to_string(&arguments.table)
        .with_context(|| format!("cannot read {}", arguments.table.display()))?;
    let table = Calibration::from_json(&text)?;
    if !arguments.characters.is_empty() {
        return verify_characters(&arena, &table, &arguments.characters, arguments.games);
    }
    if arguments.verify {
        return verify(&arena, &table, &levels, arguments.games);
    }
    let mut table: BTreeMap<u16, Style> = table.levels().iter().map(|l| (l.elo, l.style)).collect();
    let mut power = None;
    for elo in levels {
        let first = power.unwrap_or_else(|| guess(elo));
        let found = calibrate(&arena, &table, elo, first, arguments)?;
        power = Some(found);
        table.insert(elo, style(found));
        // Each level goes into the file immediately, because this takes hours.
        arena::write(&arguments.table, &to_calibration(&table)?)?;
    }
    Ok(())
}

fn to_calibration(table: &BTreeMap<u16, Style>) -> anyhow::Result<Calibration> {
    let levels = table.iter().map(|(&elo, &style)| Level { elo, style });
    Ok(Calibration::new(levels.collect())?)
}

/// The power for the first measurement.
fn guess(elo: u16) -> f64 {
    match elo {
        ..=2000 => 0.0,
        _ => 1.0 + f64::from(elo - 2000) / 300.0,
    }
}

/// A level that is strong enough to measure `elo`.
fn opponent(table: &Calibration, elo: u16) -> Opponent {
    if elo >= 1100 {
        return Opponent::Stockfish(elo.clamp(*STOCKFISH.start(), *STOCKFISH.end()));
    }
    let elo = elo + 200;
    let style = table.style(Elo::nearest(elo.into()));
    Opponent::Imperator(Level { elo, style })
}

fn calibrate(
    arena: &Arena,
    table: &BTreeMap<u16, Style>,
    elo: u16,
    first: f64,
    arguments: &Arguments,
) -> anyhow::Result<f64> {
    let opponent = opponent(&to_calibration(table)?, elo);
    let mut points: Vec<Point> = Vec::new();
    let mut power = first;
    for round in 0..arguments.rounds {
        let start = Instant::now();
        let seed = u64::from(elo) * 100 + u64::from(round);
        let score = arena.play(elo, style(power), None, opponent, arguments.games, seed)?;
        let strength = f64::from(opponent.elo()) + score.difference();
        println!(
            "{elo}: power {power:+.2}, {}, measured {strength:.0}, {:.0?}",
            describe(score, opponent),
            start.elapsed()
        );
        points.push((power, strength, score.error()));
        power = solve(&points, elo.into());
    }
    println!("{elo}: power {power:+.2} is the result");
    Ok(power)
}

fn verify(arena: &Arena, table: &Calibration, levels: &[u16], games: u32) -> anyhow::Result<()> {
    title("Level");
    for &elo in levels {
        measure(arena, table, elo, None, games)?;
    }
    Ok(())
}

/// Measures if the style of an opponent changes its level.
fn verify_characters(
    arena: &Arena,
    table: &Calibration,
    keys: &[String],
    games: u32,
) -> anyhow::Result<()> {
    let all = Character::all();
    title("Character");
    for key in keys {
        let (_, one) = all
            .iter()
            .find(|(name, _)| name == key)
            .with_context(|| format!("there is no opponent {key}"))?;
        let elo = imperator_opponents::elo(one).get();
        measure(arena, table, elo, Some(key), games)?;
    }
    Ok(())
}

fn title(first: &str) {
    println!("| {first} | Opponent | Games | Measured | Error | Standard error |");
    println!("|---|---|---|---|---|---|");
}

fn measure(
    arena: &Arena,
    table: &Calibration,
    elo: u16,
    character: Option<&str>,
    games: u32,
) -> anyhow::Result<()> {
    let opponent = opponent(table, elo);
    let style = table.style(Elo::nearest(elo.into()));
    let seed = u64::from(elo) + 7;
    let score = arena.play(elo, style, character, opponent, games, seed)?;
    let strength = f64::from(opponent.elo()) + score.difference();
    let name = character.map_or_else(|| elo.to_string(), |key| format!("{key} ({elo})"));
    println!(
        "| {name} | {opponent} | {} | {strength:.0} | {:+.0} | {:.0} |",
        score.games(),
        strength - f64::from(elo),
        score.error()
    );
    Ok(())
}

fn describe(score: Score, opponent: Opponent) -> String {
    format!(
        "{} wins, {} draws, {} losses against {opponent}",
        score.wins, score.draws, score.losses
    )
}

/// Writes positions from the first moves of Maia-3, where the two sides have
/// almost equal chances.
fn openings(path: &Path, count: usize) -> anyhow::Result<()> {
    let style = style(0.0);
    let calibration = Calibration::new(vec![Level { elo: 1800, style }])?;
    let config = Config {
        calibration,
        ..Config::default()
    };
    let mut brain = Brain::load(&files::models(), config)?;
    brain.set_seed(1);
    let player = Player::new(Elo::nearest(1800));
    let mut positions = std::collections::BTreeSet::new();
    while positions.len() < count {
        let mut game = Game::default();
        for _ in 0..8 {
            // A checkmate is possible after four moves.
            if game.position_is_final() {
                break;
            }
            let choice = brain.choose(&game, player, None)?;
            game.play(choice.play)?;
        }
        if game.position_is_final() {
            continue;
        }
        let points = brain.predict(&game, player)?.value.expectation();
        if (0.4..=0.6).contains(&points) {
            positions.insert(game.fen());
        }
    }
    let lines: Vec<String> = positions.into_iter().collect();
    std::fs::write(path, lines.join("\n") + "\n")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_level_plays_against_the_table() {
        let table = Calibration::new(vec![Level {
            elo: 1000,
            style: style(-1.0),
        }])
        .unwrap();
        assert!(matches!(opponent(&table, 1100), Opponent::Stockfish(1320)));
        assert!(matches!(opponent(&table, 2000), Opponent::Stockfish(2000)));
        let Opponent::Imperator(level) = opponent(&table, 800) else {
            panic!("Stockfish has no level there");
        };
        assert_eq!((level.elo, level.style), (1000, style(-1.0)));
    }
}
