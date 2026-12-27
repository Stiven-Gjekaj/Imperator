//! Compares the moves of the levels with the moves of humans.
//!
//! For each level, the program takes positions from the games of humans with
//! that rating. It writes one line of JSON for each position. The line has
//! each legal move with its cost, its chance in the human model, and its
//! chance in the level. `scripts/realism.py` makes the tables from the lines.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use anyhow::{Context, ensure};
use imperator_brain::{Calibration, Config, Persona, Tier, policy};
use imperator_core::pgn::{Record, Records};
use imperator_core::{Elo, Game, files};
use imperator_maia::{Maia, Prediction, Provider};
use imperator_stockfish::{Limit, Options, Stockfish};
use imperator_timing::{Model, Situation, entropy, recaptures};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde_json::{Value, json};
use shakmaty::{Move, Position};

/// The largest difference between a human and the level.
const NEAR: u16 = 50;
/// A larger change after one game shows a rating that is not yet correct.
const SETTLED: i32 = 20;

#[derive(clap::Args)]
pub struct Arguments {
    /// A PGN file with the clock after each move, for example from
    /// database.lichess.org.
    pgn: PathBuf,
    /// The file for the positions, with one line of JSON for each.
    #[arg(long)]
    out: PathBuf,
    /// The levels, for example `1000,1400`.
    #[arg(
        long,
        value_delimiter = ',',
        default_value = "800,1100,1400,1700,2000,2300"
    )]
    levels: Vec<u16>,
    /// The positions of each level. The program takes one from each game.
    #[arg(long, default_value_t = 500)]
    positions: usize,
    /// The number of games that the program does not use at the start.
    #[arg(long, default_value_t = 0)]
    skip: usize,
    /// The nodes of Stockfish for the cost of all the moves in a position.
    #[arg(long, default_value_t = 300_000)]
    nodes: u64,
    /// The Stockfish processes at the same time.
    #[arg(long, default_value_t = 4)]
    jobs: usize,
    /// The level has the mean of this number of personalities. 0 is a level
    /// with no personality.
    #[arg(long, default_value_t = 0)]
    persons: u64,
}

/// One move of a human.
struct Sample {
    level: u16,
    own: u16,
    other: u16,
    game: Game,
    /// The game before the last move of the same side.
    then: Game,
    played: Move,
    seconds: f32,
    situation: Situation,
}

pub fn run(arguments: &Arguments) -> anyhow::Result<()> {
    let file = File::open(&arguments.pgn)
        .with_context(|| format!("cannot open {}", arguments.pgn.display()))?;
    let records = Records::new(BufReader::new(file)).filter_map(Result::ok);
    let mut samples = collect(records.skip(arguments.skip), arguments);
    ensure!(!samples.is_empty(), "the file has no game for these levels");

    let mut maia = Maia::from_folder(&files::models(), Provider::Auto)?;
    let mut predictions = Vec::new();
    for part in samples.chunks_mut(16) {
        let asked: Vec<_> = part
            .iter()
            .flat_map(|s| {
                let ask = |game| (Game::positions(game), s.own, s.other);
                [ask(&s.game), ask(&s.then)]
            })
            .collect();
        let answers = maia.predict_all(&asked)?;
        for (sample, pair) in part.iter_mut().zip(answers.chunks(2)) {
            let [now, then] = pair else { continue };
            sample.situation.entropy = entropy(now.moves.iter().map(|(_, chance)| *chance));
            sample.situation.swing = now.value.expectation() - then.value.expectation();
            predictions.push(now.clone());
        }
    }
    drop(maia);

    let out = File::create(&arguments.out)
        .with_context(|| format!("cannot write {}", arguments.out.display()))?;
    let out = Mutex::new(BufWriter::new(out));
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        let work = || -> anyhow::Result<()> {
            let options = Options {
                threads: 1,
                hash: 64,
            };
            let mut stockfish = Stockfish::start(&files::stockfish(), options)?;
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(sample) = samples.get(index) else {
                    return Ok(());
                };
                let line = measure(sample, &predictions[index], &mut stockfish, arguments)?;
                writeln!(out.lock().expect("no thread stopped"), "{line}")?;
            }
        };
        let workers: Vec<_> = (0..arguments.jobs.max(1))
            .map(|_| scope.spawn(work))
            .collect();
        workers
            .into_iter()
            .try_for_each(|worker| worker.join().expect("the thread did not panic"))
    })?;
    out.into_inner().expect("no thread stopped").flush()?;
    println!("{} positions", samples.len());
    Ok(())
}

/// Takes one move from each game until each level has its positions.
fn collect(records: impl Iterator<Item = Record>, arguments: &Arguments) -> Vec<Sample> {
    let mut random = StdRng::seed_from_u64(1);
    let mut found: BTreeMap<u16, Vec<Sample>> = BTreeMap::new();
    for level in &arguments.levels {
        found.entry(*level).or_default();
    }
    for record in records {
        let blitz = record
            .time_control()
            .is_some_and(|(start, _)| (180..=600).contains(&start.as_secs()));
        if !blitz || !settled(&record) || record.game.moves().len() < 12 {
            continue;
        }
        let ply = random.random_range(4..record.game.moves().len());
        let Some(own) = rating(&record, ply) else {
            continue;
        };
        let wanted = found
            .iter_mut()
            .find(|(level, list)| level.abs_diff(own) <= NEAR && list.len() < arguments.positions);
        if let Some((level, list)) = wanted {
            list.extend(sample(&record, ply, *level));
        }
        if found.values().all(|list| list.len() >= arguments.positions) {
            break;
        }
    }
    found.into_values().flatten().collect()
}

/// The rating of the side that plays the move with this number.
fn rating(record: &Record, ply: usize) -> Option<u16> {
    let tag = ["WhiteElo", "BlackElo"][ply % 2];
    record.tag(tag)?.parse().ok()
}

/// True if the ratings of the two sides do not change much after the game.
fn settled(record: &Record) -> bool {
    ["WhiteRatingDiff", "BlackRatingDiff"].iter().all(|tag| {
        let change = record.tag(tag).and_then(|text| text.parse::<i32>().ok());
        change.is_some_and(|change| change.abs() <= SETTLED)
    })
}

fn sample(record: &Record, ply: usize, level: u16) -> Option<Sample> {
    let (start, increment) = record.time_control()?;
    let left = (*record.clocks.get(ply - 2)?)?;
    let time = (left + increment).checked_sub((*record.clocks.get(ply)?)?)?;
    let (own, other) = (rating(record, ply)?, rating(record, ply + 1)?);
    let game = record.game.at(ply);
    let played = record.game.moves()[ply];
    let legal_moves = game.position().legal_moves().len();
    if legal_moves == 1 {
        return None;
    }
    Some(Sample {
        level,
        own,
        other,
        situation: Situation {
            elo: own,
            ply,
            legal_moves,
            entropy: 0.0,
            swing: 0.0,
            recapture: recaptures(&game, played),
            start,
            left,
            increment,
        },
        then: record.game.at(ply - 2),
        game,
        played,
        seconds: time.as_secs_f32(),
    })
}

/// The cost of each move, and its chance for a human and for the level.
fn measure(
    sample: &Sample,
    prediction: &Prediction,
    stockfish: &mut Stockfish,
    arguments: &Arguments,
) -> anyhow::Result<Value> {
    let game = &sample.game;
    let mut style = Calibration::default().style(Elo::nearest(sample.level.into()));
    let persons: Vec<Persona> = (1..=arguments.persons).map(Persona::born).collect();
    if let Some(person) = persons.first() {
        // A short clock has the same effect on all of them.
        style.temperature *= person.temperature(sample.situation.left);
    }
    let tier = Tier::of(sample.level, style);
    let config = Config::default();
    stockfish.new_game()?;
    let lines = if tier == Tier::Human {
        Vec::new()
    } else {
        stockfish.analyse(game, config.lines, Limit::nodes(config.nodes))?
    };
    let mut usual = policy::weights(&prediction.moves, &lines, tier, style);
    if !persons.is_empty() {
        let part = 1.0 / persons.len() as f32;
        let bent = persons.iter().flat_map(|one| one.bend(game, usual.clone()));
        let mut sum: Vec<(Move, f32)> = usual.iter().map(|(m, _)| (*m, 0.0)).collect();
        let places = usual.len();
        for (index, (_, weight)) in bent.enumerate() {
            sum[index % places].1 += part * weight;
        }
        usual = sum;
    }
    let careless = policy::careless(&prediction.moves);
    let chance = |list: &[(Move, f32)], m: Move| {
        let found = list.iter().find(|(other, _)| *other == m);
        found.map_or(0.0, |(_, chance)| *chance)
    };
    stockfish.new_game()?;
    let costs = stockfish.analyse(game, prediction.moves.len(), Limit::nodes(arguments.nodes))?;
    let best = costs.first().context("Stockfish gave no line")?.score;
    let board = game.position().board();
    let moves: Vec<Value> = costs
        .iter()
        .map(|line| {
            let m = line.moves[0];
            let level = (1.0 - style.blunder_rate) * chance(&usual, m)
                + style.blunder_rate * chance(&careless, m);
            json!({
                "move": m.to_uci(game.mode()).to_string(),
                "loss": best.expectation() - line.score.expectation(),
                "human": chance(&prediction.moves, m),
                "level": level,
                "capture": m.is_capture(),
            })
        })
        .collect();
    let mut random = StdRng::seed_from_u64(sample.situation.ply as u64 ^ sample.seconds as u64);
    let think = Model::default().sample(&sample.situation, &mut random);
    let place = costs.iter().position(|line| line.moves[0] == sample.played);
    let situation = &sample.situation;
    Ok(json!({
        "level": sample.level,
        "own": sample.own,
        "other": sample.other,
        "fen": game.fen(),
        "ply": situation.ply,
        "pieces": (board.occupied() & !board.pawns() & !board.kings()).count(),
        "best": best.expectation(),
        "mate": matches!(best, imperator_stockfish::Score::Mate(1)),
        "played": place,
        "moves": moves,
        "start": situation.start.as_secs(),
        "left": situation.left.as_secs(),
        "increment": situation.increment.as_secs(),
        "entropy": situation.entropy,
        "swing": situation.swing,
        "seconds": sample.seconds,
        "think": think.as_secs_f32(),
    }))
}
