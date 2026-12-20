//! Writes how probable the moves of humans are at each level, as CSV.
//!
//! `scripts/fit_rating.py` reads the file and tells how to use it. The file
//! has a number for each player and no name.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};

use imperator_analysis::Cancel;
use imperator_coach::rating::{LEVELS, moves};
use imperator_core::pgn::{Record, Records};
use imperator_maia::{Maia, Provider};
use shakmaty::Color;

/// The number of games of each player.
const GAMES: usize = 10;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let mut next = |name: &str| arguments.next().ok_or(format!("give the {name}"));
    let (pgn, model, output) = (next("PGN file")?, next("model")?, next("CSV file")?);
    let players: usize = next("number of players")?.parse()?;

    let mut seen: HashMap<String, Vec<(Record, Color, i32)>> = HashMap::new();
    let mut order = Vec::new();
    for record in Records::new(BufReader::new(File::open(pgn)?)) {
        let Ok(record) = record else { continue };
        let moves = record.game.moves().len();
        if !usable(&record) || moves < 30 {
            continue;
        }
        // One side of each game, so that no game counts two times.
        let side = if order.len() % 2 == 0 {
            Color::White
        } else {
            Color::Black
        };
        let name = side.fold_wb("White", "Black");
        let (Some(player), Some(elo)) = (
            record.tag(name).map(str::to_string),
            record
                .tag(&format!("{name}Elo"))
                .and_then(|elo| elo.parse().ok()),
        ) else {
            continue;
        };
        order.push(player.clone());
        seen.entry(player).or_default().push((record, side, elo));
    }
    let mut done = HashSet::new();
    order.retain(|player| seen[player].len() >= GAMES && done.insert(player.clone()));
    println!("{} players with {GAMES} games", order.len());
    // Most players have a rating near the middle. A level must also be true
    // for the others, so each band of 200 Elo gives one player in its turn.
    let mut bands: HashMap<i32, usize> = HashMap::new();
    let mut turns: Vec<(usize, i32, String)> = order
        .into_iter()
        .map(|player| {
            let band = seen[&player][0].2 / 200;
            let turn = bands.entry(band).or_default();
            *turn += 1;
            (*turn, band, player)
        })
        .collect();
    turns.sort();
    let mut order: Vec<String> = turns.into_iter().map(|(_, _, player)| player).collect();
    order.truncate(players);

    let mut maia = Maia::from_file(model.as_ref(), Provider::Auto)?;
    let mut output = BufWriter::new(File::create(output)?);
    write!(output, "player,game,elo,ply,left")?;
    for level in LEVELS {
        write!(output, ",l{level}")?;
    }
    writeln!(output)?;
    for (player, name) in order.iter().enumerate() {
        for (index, (record, side, elo)) in seen[name][..GAMES].iter().enumerate() {
            let cancel = Cancel::default();
            let found = moves(&mut maia, &record.game, *side, &cancel)?.unwrap_or_default();
            for (ply, levels) in found {
                // The clock before the move is the clock after the last one.
                let left = ply.checked_sub(2).and_then(|ply| record.clocks[ply]);
                let left = left.map_or(-1, |left| left.as_secs() as i64);
                write!(output, "{player},{index},{elo},{ply},{left}")?;
                for value in levels {
                    write!(output, ",{value:.4}")?;
                }
                writeln!(output)?;
            }
        }
        output.flush()?;
    }
    Ok(())
}

/// A rated blitz game between two people whose ratings are stable.
fn usable(record: &Record) -> bool {
    let number = |tag: &str| record.tag(tag).and_then(|text| text.parse::<i32>().ok());
    let stable = |color: &str| {
        // A new player gets or loses many points in one game.
        number(&format!("{color}RatingDiff")).is_some_and(|diff| diff.abs() <= 15)
            && record.tag(&format!("{color}Title")) != Some("BOT")
    };
    record
        .tag("Event")
        .is_some_and(|event| event.starts_with("Rated Blitz"))
        && stable("White")
        && stable("Black")
}
