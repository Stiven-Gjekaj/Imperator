//! Measures how one human differs from the other humans at the same rating.
//!
//! The program finds the humans with the most games. It writes one line of
//! JSON for each of their moves: the chance and the habits of each move that
//! a human can think of. `scripts/people.py` finds the habits that stay.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, ensure};
use imperator_brain::habit::habits;
use imperator_brain::{Brain, Config, Persona, Player, Taste};
use imperator_core::pgn::{Record, Records};
use imperator_core::{Elo, Game, files, game::key};
use imperator_maia::{Maia, Provider};
use imperator_timing::{Model, Situation, entropy, recaptures};
use serde_json::json;
use shakmaty::Move;

/// A move below this chance is not in the file, if no human played it.
const SEEN: f32 = 0.002;

#[derive(clap::Args)]
pub struct Arguments {
    /// A PGN file with the clock after each move. The program reads it two
    /// times.
    pgn: PathBuf,
    /// The file for the moves, with one line of JSON for each.
    #[arg(long)]
    out: PathBuf,
    /// The humans in each group of ratings.
    #[arg(long, default_value_t = 30)]
    people: usize,
    /// The games that a human must have. The program uses this number.
    #[arg(long, default_value_t = 40)]
    games: usize,
    /// The limits between the groups of ratings.
    #[arg(long, value_delimiter = ',', default_value = "800,1300,1800,2500")]
    ratings: Vec<u16>,
    /// Puts a new personality of Imperator in the place of each human. It
    /// chooses its moves in the positions of that human.
    #[arg(long)]
    born: bool,
}

/// A personality in the place of a human.
struct Double {
    brain: Brain,
    people: HashMap<String, Persona>,
}

impl Double {
    fn choose(&mut self, seat: &Seat, game: &Game) -> anyhow::Result<Move> {
        let number = self.people.len() as u64 + 1;
        let person = self.people.entry(seat.name.clone());
        let taste = Taste {
            person: Some(person.or_insert_with(|| Persona::born(number)).clone()),
            ..Taste::default()
        };
        let player = Player {
            opponent: Elo::nearest(seat.other.into()),
            ..Player::new(Elo::nearest(seat.own.into()))
        };
        Ok(self.brain.choose_as(game, player, &taste, None)?.play)
    }
}

/// One human in one game.
struct Seat {
    name: String,
    own: u16,
    other: u16,
    side: usize,
}

fn records(path: &Path) -> anyhow::Result<impl Iterator<Item = Record>> {
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let blitz = |record: &Record| {
        record
            .time_control()
            .is_some_and(|(start, _)| (180..=600).contains(&start.as_secs()))
    };
    let records = Records::new(BufReader::new(file)).filter_map(Result::ok);
    Ok(records.filter(move |record| blitz(record) && record.game.moves().len() >= 20))
}

fn seats(record: &Record) -> Vec<Seat> {
    let read = |name: &str, elo: &str| {
        Some((
            record.tag(name)?.to_string(),
            record.tag(elo)?.parse::<u16>().ok()?,
        ))
    };
    let (Some(white), Some(black)) = (read("White", "WhiteElo"), read("Black", "BlackElo")) else {
        return Vec::new();
    };
    let seat = |own: &(String, u16), other: &(String, u16), side| Seat {
        name: own.0.clone(),
        own: own.1,
        other: other.1,
        side,
    };
    vec![seat(&white, &black, 0), seat(&black, &white, 1)]
}

/// Selects the humans with the most games in each group.
fn select(arguments: &Arguments) -> anyhow::Result<HashSet<String>> {
    let mut count: HashMap<String, (usize, usize)> = HashMap::new();
    for record in records(&arguments.pgn)? {
        for seat in seats(&record) {
            let entry = count.entry(seat.name).or_default();
            entry.0 += 1;
            entry.1 += usize::from(seat.own);
        }
    }
    let mut chosen = HashSet::new();
    for limits in arguments.ratings.windows(2) {
        let group = usize::from(limits[0])..usize::from(limits[1]);
        let mut names: Vec<_> = count
            .iter()
            .filter(|(_, (games, sum))| *games >= arguments.games && group.contains(&(sum / games)))
            .map(|(name, (games, _))| (std::cmp::Reverse(*games), name.clone()))
            .collect();
        names.sort();
        println!("{group:?}: {} humans have enough games", names.len());
        chosen.extend(names.into_iter().take(arguments.people).map(|(_, n)| n));
    }
    Ok(chosen)
}

pub fn run(arguments: &Arguments) -> anyhow::Result<()> {
    let chosen = select(arguments)?;
    ensure!(!chosen.is_empty(), "no human has enough games");
    let mut maia = Maia::from_folder(&files::models(), Provider::Auto)?;
    let mut double = None;
    if arguments.born {
        double = Some(Double {
            brain: Brain::load(&files::models(), Config::default())?,
            people: HashMap::new(),
        });
    }
    let out = File::create(&arguments.out)
        .with_context(|| format!("cannot write {}", arguments.out.display()))?;
    let mut out = BufWriter::new(out);
    let mut used: HashMap<String, usize> = HashMap::new();
    for record in records(&arguments.pgn)? {
        for seat in seats(&record) {
            if !chosen.contains(&seat.name) {
                continue;
            }
            let number = used.entry(seat.name.clone()).or_default();
            if *number < arguments.games {
                write(
                    &record,
                    &seat,
                    *number,
                    &mut maia,
                    double.as_mut(),
                    &mut out,
                )?;
                *number += 1;
            }
        }
    }
    out.flush()?;
    println!("{} humans", used.len());
    Ok(())
}

fn write(
    record: &Record,
    seat: &Seat,
    number: usize,
    maia: &mut Maia,
    mut double: Option<&mut Double>,
    out: &mut impl Write,
) -> anyhow::Result<()> {
    let plays = record.game.moves();
    let games: Vec<(usize, Game)> = (seat.side..plays.len())
        .step_by(2)
        .map(|ply| (ply, record.game.at(ply)))
        .collect();
    let asked: Vec<_> = games
        .iter()
        .map(|(_, game)| (game.positions(), seat.own, seat.other))
        .collect();
    let predictions = maia.predict_all(&asked)?;
    let mut before = None;
    for ((ply, game), prediction) in games.iter().zip(&predictions) {
        let points = prediction.value.expectation();
        let swing = points - before.unwrap_or(points);
        before = Some(points);
        let position = game.position();
        let play = match &mut double {
            Some(double) => double.choose(seat, game)?,
            None => plays[*ply],
        };
        let moves: Vec<(Move, f32)> = prediction
            .moves
            .iter()
            .copied()
            .filter(|(m, chance)| *chance >= SEEN || *m == play)
            .collect();
        let played = moves.iter().position(|(m, _)| *m == play);
        let think = think(record, seat, *ply, game, &prediction.moves, swing);
        let list: Vec<_> = moves
            .iter()
            .map(|(m, chance)| {
                let round = |value: f32| (f64::from(value) * 1000.0).round() / 1000.0;
                let facts: Vec<f64> = habits(position, *m).map(round).to_vec();
                json!([m.to_uci(game.mode()).to_string(), chance, facts])
            })
            .collect();
        let line = json!({
            "who": seat.name,
            "game": number,
            "own": seat.own,
            "ply": ply,
            "key": key(position).to_string(),
            "points": points,
            "swing": swing,
            "played": played,
            "moves": list,
            "left": think.map(|t| t.0),
            "start": record.time_control().map(|(start, _)| start.as_secs()),
            "seconds": think.map(|t| t.1),
            "median": think.map(|t| t.2),
        });
        writeln!(out, "{line}")?;
    }
    Ok(())
}

/// The clock, the time of the human, and the median of the model, in seconds.
fn think(
    record: &Record,
    seat: &Seat,
    ply: usize,
    game: &Game,
    moves: &[(Move, f32)],
    swing: f32,
) -> Option<(f32, f32, f32)> {
    let (start, increment) = record.time_control()?;
    let left = (*record.clocks.get(ply.checked_sub(2)?)?)?;
    let time = (left + increment).checked_sub((*record.clocks.get(ply)?)?)?;
    let situation = Situation {
        elo: seat.own,
        ply,
        legal_moves: moves.len(),
        entropy: entropy(moves.iter().map(|(_, chance)| *chance)),
        swing,
        recapture: recaptures(game, record.game.moves()[ply]),
        start,
        left,
        increment,
    };
    let median = Model::default().median(&situation);
    Some((left.as_secs_f32(), time.as_secs_f32(), median.as_secs_f32()))
}
