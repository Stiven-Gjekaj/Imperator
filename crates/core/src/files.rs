//! The location of the files that the programs read.

use std::path::{Path, PathBuf};

/// The environment variable that gives a different `models` folder.
pub const VARIABLE: &str = "IMPERATOR_MODELS";
/// The environment variable that gives a different folder for the pictures of
/// the pieces.
pub const TEMPLATES: &str = "IMPERATOR_TEMPLATES";

/// The folder that `scripts/fetch_models.py` writes.
pub fn models() -> PathBuf {
    find(VARIABLE, "models")
}

/// The folder with the pictures of the pieces. A theme has the folder
/// `<site>/<theme>` in it.
pub fn templates() -> PathBuf {
    find(TEMPLATES, "assets/templates")
}

/// Finds a folder.
///
/// The variable wins. Then the function looks next to the program and in each
/// folder above it, so that a program in `target/release` finds the folder of
/// the repository. The last choice is the current folder.
fn find(variable: &str, name: &str) -> PathBuf {
    if let Some(folder) = std::env::var_os(variable) {
        return folder.into();
    }
    let program = std::env::current_exe().unwrap_or_default();
    above(&program, name).unwrap_or_else(|| name.into())
}

fn above(program: &Path, name: &str) -> Option<PathBuf> {
    program
        .ancestors()
        .skip(1)
        .map(|folder| folder.join(name))
        .find(|folder| folder.is_dir())
}

/// The Stockfish program in the `models` folder.
pub fn stockfish() -> PathBuf {
    models()
        .join("stockfish")
        .join(format!("stockfish{}", std::env::consts::EXE_SUFFIX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_folder_above_the_program() {
        let root = std::env::temp_dir().join(format!("imperator-files-{}", std::process::id()));
        std::fs::create_dir_all(root.join("some/where")).unwrap();
        std::fs::create_dir_all(root.join("target/release")).unwrap();
        let program = root.join("target/release/program");
        assert_eq!(above(&program, "some/where"), Some(root.join("some/where")));
        assert_eq!(above(&program, "no-such-folder-here"), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
