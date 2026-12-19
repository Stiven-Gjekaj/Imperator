//! Compares the think times with the times of humans.

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, ensure};
use imperator_core::files;
use imperator_core::pgn::{Record, Records};
use imperator_maia::{Maia, Provider};
use imperator_timing::{Model, NAMES, Situation, entropy, recaptures};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use shakmaty::Position;

#[derive(clap::Args)]
pub struct Arguments {
    /// A PGN file with the clock after each move, for example from
    /// database.lichess.org.
    pgn: PathBuf,
    /// The number of games. The program takes one move of each game.
    #[arg(long, default_value_t = 2000)]
    games: usize,
    /// The number of games that the program does not use at the start.
    #[arg(long, default_value_t = 0)]
    skip: usize,
    /// Writes the facts and the time of each move to this file.
    #[arg(long)]
    csv: Option<PathBuf>,
}

/// One move of a human.
struct Sample {
    situation: Situation,
    seconds: f32,
}

pub fn run(arguments: &Arguments) -> anyhow::Result<()> {
    let file = File::open(&arguments.pgn)
        .with_context(|| format!("cannot open {}", arguments.pgn.display()))?;
    let mut maia = Maia::from_folder(&files::models(), Provider::Auto)?;
    let mut random = StdRng::seed_from_u64(1);
    let records = Records::new(BufReader::new(file)).filter_map(Result::ok);
    let blitz = records.filter(|record| {
        let control = record.time_control();
        control.is_some_and(|(start, _)| (180..=600).contains(&start.as_secs()))
    });
    let mut samples = Vec::new();
    for record in blitz.skip(arguments.skip) {
        if let Some(sample) = sample(&record, &mut maia, &mut random)? {
            samples.push(sample);
        }
        if samples.len() == arguments.games {
            break;
        }
    }
    ensure!(
        !samples.is_empty(),
        "the file has no blitz game with clocks"
    );
    if let Some(path) = &arguments.csv {
        write(path, &samples).with_context(|| format!("cannot write {}", path.display()))?;
    }
    let model = Model::default();
    let times: Vec<f32> = samples
        .iter()
        .map(|sample| model.sample(&sample.situation, &mut random).as_secs_f32())
        .collect();
    let human: Vec<f32> = samples.iter().map(|sample| sample.seconds).collect();
    print(&human, &times);
    Ok(())
}

/// Takes one move of a game, but not the first moves, because the clock does
/// not run there.
fn sample(record: &Record, maia: &mut Maia, random: &mut StdRng) -> anyhow::Result<Option<Sample>> {
    let moves = record.game.moves();
    if moves.len() < 12 {
        return Ok(None);
    }
    let ply = random.random_range(4..moves.len());
    let rating = |ply: usize| {
        let tag = if ply.is_multiple_of(2) {
            "WhiteElo"
        } else {
            "BlackElo"
        };
        record.tag(tag)?.parse::<u16>().ok()
    };
    let facts = || {
        let (start, increment) = record.time_control()?;
        let before = record.clocks[ply - 2]?;
        let time = (before + increment).checked_sub(record.clocks[ply]?)?;
        Some((
            start,
            increment,
            before,
            time,
            rating(ply)?,
            rating(ply + 1)?,
        ))
    };
    let Some((start, increment, left, time, own, other)) = facts() else {
        return Ok(None);
    };
    let game = record.game.at(ply);
    let legal_moves = game.position().legal_moves().len();
    if legal_moves == 1 {
        return Ok(None);
    }
    let now = maia.predict(game.positions(), own, other)?;
    let then = maia.predict(record.game.at(ply - 2).positions(), own, other)?;
    Ok(Some(Sample {
        situation: Situation {
            elo: own,
            ply,
            legal_moves,
            entropy: entropy(now.moves.iter().map(|(_, chance)| *chance)),
            swing: now.value.expectation() - then.value.expectation(),
            recapture: recaptures(&game, moves[ply]),
            start,
            left,
            increment,
        },
        seconds: time.as_secs_f32(),
    }))
}

fn write(path: &PathBuf, samples: &[Sample]) -> std::io::Result<()> {
    let mut file = BufWriter::new(File::create(path)?);
    writeln!(file, "seconds,{}", NAMES.join(","))?;
    for sample in samples {
        let facts = sample.situation.facts().map(|fact| fact.to_string());
        writeln!(file, "{},{}", sample.seconds, facts.join(","))?;
    }
    file.flush()
}

/// Prints the two histograms. The clocks of Lichess have whole seconds, so
/// the limits are between two of them.
fn print(human: &[f32], model: &[f32]) {
    const LIMITS: [f32; 9] = [0.5, 1.5, 2.5, 4.5, 7.5, 12.5, 20.5, 40.5, f32::INFINITY];
    let share = |times: &[f32], low: f32, high: f32| {
        let count = times.iter().filter(|t| (low..high).contains(*t)).count();
        count as f32 / times.len() as f32
    };
    println!("{:>15}  {:>7}  {:>7}", "seconds", "humans", "model");
    let mut low = 0.0;
    let mut difference = 0.0;
    for high in LIMITS {
        let (a, b) = (share(human, low, high), share(model, low, high));
        difference += (a - b).abs() / 2.0;
        let bar = "#".repeat((b * 50.0).round() as usize);
        println!(
            "{:>15}  {:>6.1}%  {:>6.1}%  {bar}",
            format!("{low} to {high}"),
            a * 100.0,
            b * 100.0
        );
        low = high;
    }
    let mean =
        |times: &[f32]| Duration::from_secs_f32(times.iter().sum::<f32>() / times.len() as f32);
    println!("{} moves", human.len());
    println!(
        "mean: humans {:.1?}, model {:.1?}",
        mean(human),
        mean(model)
    );
    println!(
        "part of the moves in a different row: {:.1}%",
        difference * 100.0
    );
}
