//! Analysis, calibration, and tools for Imperator.

mod calibrate;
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
    /// Finds the style of each level with matches against Stockfish.
    Calibrate(calibrate::Arguments),
    /// Compares the think times of the model with the times of humans.
    Timing(timing::Arguments),
}

fn main() -> ExitCode {
    imperator_core::telemetry::init();
    let result = match Arguments::parse().command {
        Command::Calibrate(arguments) => calibrate::run(&arguments),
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
