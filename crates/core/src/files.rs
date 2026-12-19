//! The location of the files that `scripts/fetch_models.py` writes.

use std::path::PathBuf;

/// The environment variable that gives a different `models` folder.
pub const VARIABLE: &str = "IMPERATOR_MODELS";

/// The `models` folder.
///
/// The variable wins. Then the function looks next to the program and in each
/// folder above it, so that a program in `target/release` finds the folder of
/// the repository. The last choice is the current folder.
pub fn models() -> PathBuf {
    if let Some(folder) = std::env::var_os(VARIABLE) {
        return folder.into();
    }
    let program = std::env::current_exe().unwrap_or_default();
    program
        .ancestors()
        .skip(1)
        .map(|folder| folder.join("models"))
        .find(|folder| folder.is_dir())
        .unwrap_or_else(|| "models".into())
}

/// The Stockfish program in the `models` folder.
pub fn stockfish() -> PathBuf {
    models()
        .join("stockfish")
        .join(format!("stockfish{}", std::env::consts::EXE_SUFFIX))
}
