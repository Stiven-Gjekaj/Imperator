use std::process::ExitCode;

fn main() -> ExitCode {
    imperator_core::telemetry::init();
    tracing::error!("this program does nothing yet: phase 3 adds the calibration");
    ExitCode::FAILURE
}
