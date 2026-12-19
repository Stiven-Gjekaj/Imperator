//! The UCI engine. A chess GUI starts it and talks to it on the standard
//! input and the standard output.

mod engine;

use std::io::{BufRead, stdin};
use std::process::ExitCode;
use std::sync::mpsc::channel;
use std::thread;

use imperator_protocol::Command;

fn main() -> ExitCode {
    imperator_core::telemetry::init();
    tracing::debug!("the engine starts");
    let (sender, commands) = channel();
    thread::spawn(move || {
        for line in stdin().lock().lines().map_while(Result::ok) {
            tracing::trace!(line, "from the GUI");
            let command = Command::read(&line);
            if command.is_some_and(|command| sender.send(command).is_err()) {
                return;
            }
        }
        // The end of the input is the same as `quit`, because the GUI is
        // gone. The channel closes here.
    });
    match engine::Engine::new(commands).run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            println!("info string error: {error:#}");
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}
