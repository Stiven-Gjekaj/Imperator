use std::process::ExitCode;

fn main() -> ExitCode {
    imperator_core::telemetry::init();
    tracing::error!(
        "this program does nothing yet: phase 7 adds the play on a board on the screen"
    );
    ExitCode::FAILURE
}
