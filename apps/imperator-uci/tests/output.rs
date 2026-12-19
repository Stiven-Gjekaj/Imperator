use std::process::Command;

/// A chess GUI reads the standard output, so a log line there is a fault.
#[test]
fn the_log_goes_only_to_the_standard_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_imperator-uci"))
        .env("IMPERATOR_LOG", "trace")
        .output()
        .unwrap();
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}
