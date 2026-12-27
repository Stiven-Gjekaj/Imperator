//! Analysis, calibration, and tools for Imperator.

mod analyse;
mod calibrate;
mod people;
mod realism;
mod timing;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Compares the moves of a game with the moves of humans and Stockfish.
    Analyse(analyse::Arguments),
    /// Finds the style of each level with matches against Stockfish.
    Calibrate(calibrate::Arguments),
    /// Measures the habits of single humans.
    People(people::Arguments),
    /// Compares the moves of the levels with the moves of humans.
    Realism(realism::Arguments),
    /// Compares the think times of the model with the times of humans.
    Timing(timing::Arguments),
}

fn main() -> ExitCode {
    imperator_core::telemetry::init();
    let result = match Arguments::parse().command {
        Command::Analyse(arguments) => analyse::run(&arguments),
        Command::Calibrate(arguments) => calibrate::run(&arguments),
        Command::People(arguments) => people::run(&arguments),
        Command::Realism(arguments) => realism::run(&arguments),
        Command::Timing(arguments) => timing::run(&arguments),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}
