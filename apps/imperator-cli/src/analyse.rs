//! Prints the analysis of a game.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use anyhow::Context;
use imperator_analysis::{Options, Quality, Report};
use imperator_core::pgn::{Record, Records};
use imperator_core::{Elo, Game, files};
use imperator_maia::{Maia, Provider};
use imperator_stockfish::{Options as Engine, Stockfish};

#[derive(clap::Args)]
pub struct Arguments {
    /// A PGN file.
    #[arg(required_unless_present = "fen")]
    pgn: Option<PathBuf>,
    /// A position, in place of a file.
    #[arg(long, conflicts_with = "pgn")]
    fen: Option<String>,
    /// The number of the game in the file.
    #[arg(long, default_value_t = 1)]
    game: usize,
    /// The rating of the two players. The default is the rating in the file,
    /// or 1500.
    #[arg(long)]
    elo: Option<Elo>,
    /// Prints JSON and no table.
    #[arg(long)]
    json: bool,
    /// The nodes of Stockfish for each position.
    #[arg(long, default_value_t = 50_000)]
    nodes: u64,
}

const USUAL_ELO: u16 = 1500;

pub fn run(arguments: &Arguments) -> anyhow::Result<()> {
    let record = record(arguments)?;
    let rating = |tag: &str| match arguments.elo {
        Some(elo) => elo.get(),
        None => {
            let tag = record.tag(tag).and_then(|text| text.parse::<u16>().ok());
            tag.unwrap_or(USUAL_ELO)
        }
    };
    let options = Options {
        white: rating("WhiteElo"),
        black: rating("BlackElo"),
        nodes: arguments.nodes,
    };
    // The two programs need some time to load, so they load together.
    let (maia, stockfish) = std::thread::scope(|scope| {
        let stockfish = scope.spawn(|| Stockfish::start(&files::stockfish(), Engine::default()));
        let maia = Maia::from_folder(&files::models(), Provider::Auto);
        (maia, stockfish.join().expect("the thread does not panic"))
    });
    let reports = imperator_analysis::game(&mut maia?, &mut stockfish?, &record.game, options)?;
    if arguments.json {
        println!("{}", serde_json::to_string_pretty(&reports)?);
    } else {
        print(&reports);
    }
    Ok(())
}

fn record(arguments: &Arguments) -> anyhow::Result<Record> {
    if let Some(fen) = &arguments.fen {
        return Ok(Record {
            game: Game::from_fen(fen)?,
            ..Record::default()
        });
    }
    let path = arguments.pgn.as_ref().context("there is no PGN file")?;
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut records = Records::new(BufReader::new(file));
    let record = records.nth(arguments.game.saturating_sub(1));
    Ok(record.with_context(|| format!("the file has no game {}", arguments.game))??)
}

fn print(reports: &[Report]) {
    println!(
        "{:<6} {:<8} {:>6} {:>7}  {:<8} {:<16} notes",
        "move", "played", "human", "eval", "best", "humans play"
    );
    for report in reports {
        let dots = if report.side == "white" { "." } else { "..." };
        let number = format!("{}{dots}", report.number);
        let (san, chance) = match &report.played {
            Some(played) => (played.play.san.as_str(), percent(played.play.probability)),
            None => ("-", "-".into()),
        };
        let usual = &report.humans[0];
        println!(
            "{number:<6} {san:<8} {chance:>6} {:>7}  {:<8} {:<16} {}",
            report.evaluation,
            report.best[0],
            format!("{} {}", usual.san, percent(usual.probability)),
            notes(report).join("; ")
        );
    }
}

fn notes(report: &Report) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(played) = &report.played
        && played.quality != Quality::Good
    {
        let quality = format!("{:?}", played.quality).to_lowercase();
        notes.push(format!("{quality} (-{})", percent(played.loss)));
    }
    if let Some(trap) = &report.trap {
        notes.push(format!(
            "{} of {}s play {}, which {}",
            percent(trap.play.probability),
            report.elo,
            trap.play.san,
            trap.damage
        ));
    }
    notes
}

fn percent(share: f32) -> String {
    format!("{:.0}%", share * 100.0)
}
