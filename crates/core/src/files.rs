//! The location of the files that the programs read.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The environment variable that gives a different `models` folder.
pub const VARIABLE: &str = "IMPERATOR_MODELS";
/// The environment variable that gives a different folder for the pictures of
/// the pieces.
pub const TEMPLATES: &str = "IMPERATOR_TEMPLATES";
/// The environment variable that gives a different folder for the data of the
/// user.
pub const DATA: &str = "IMPERATOR_DATA";

/// The folder with the models and Stockfish.
///
/// The variable wins. Then a folder of version 1 wins, which
/// `scripts/fetch_models.py` writes. The last choice is in the data folder of
/// the user, where the application puts the files.
pub fn models() -> PathBuf {
    if let Some(folder) = variable(VARIABLE) {
        return folder;
    }
    let program = std::env::current_exe().unwrap_or_default();
    first_models(&program, Path::new(""), &data())
}

fn first_models(program: &Path, current: &Path, data: &Path) -> PathBuf {
    above(program, "models")
        .or_else(|| Some(current.join("models")).filter(|folder| folder.is_dir()))
        .unwrap_or_else(|| data.join("models"))
}

/// The folder for the data of this user. It can be absent.
pub fn data() -> PathBuf {
    data_folder(std::env::consts::OS, |name| std::env::var_os(name))
}

/// The file with the games, the reviews, and the settings.
pub fn library() -> PathBuf {
    data().join("library.db")
}

/// Selects the data folder by the rules of each system. An empty variable
/// counts as absent.
fn data_folder(system: &str, get: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let get = |name: &str| get(name).filter(|value| !value.is_empty());
    if let Some(folder) = get(DATA) {
        return folder.into();
    }
    let home = |rest: &str| get("HOME").map(|home| Path::new(&home).join(rest));
    let found = match system {
        "macos" => home("Library/Application Support").map(|base| base.join("Imperator")),
        "windows" => get("LOCALAPPDATA").map(|base| Path::new(&base).join("Imperator")),
        // The rules of the XDG permit only an absolute path.
        _ => get("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|base| base.has_root())
            .or_else(|| home(".local/share"))
            .map(|base| base.join("imperator")),
    };
    found.unwrap_or_else(|| "imperator-data".into())
}

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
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
    if let Some(folder) = self::variable(variable) {
        return folder;
    }
    let program = std::env::current_exe().unwrap_or_default();
    above(&program, name)
        // An application of macOS keeps its files in this folder.
        .or_else(|| above(&program, &format!("Resources/{name}")))
        .unwrap_or_else(|| name.into())
}

/// The root of a disk does not count. On Windows, each user of the computer can
/// write there, and the folder of the models has a program in it.
fn above(program: &Path, name: &str) -> Option<PathBuf> {
    program
        .ancestors()
        .skip(1)
        .filter(|folder| folder.parent().is_some())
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
        let root_folder = root.ancestors().last().unwrap();
        let first = root
            .strip_prefix(root_folder)
            .unwrap()
            .iter()
            .next()
            .unwrap();
        assert_eq!(above(&program, first.to_str().unwrap()), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_models_folder_of_version_1_wins_over_the_data_folder() {
        let root = std::env::temp_dir().join(format!("imperator-v1-{}", std::process::id()));
        let (data, current) = (root.join("data"), root.join("current"));
        let program = root.join("target/release/program");
        assert_eq!(
            first_models(&program, &current, &data),
            data.join("models"),
            "no folder is there"
        );
        std::fs::create_dir_all(current.join("models")).unwrap();
        assert_eq!(
            first_models(&program, &current, &data),
            current.join("models")
        );
        std::fs::create_dir_all(root.join("models")).unwrap();
        assert_eq!(first_models(&program, &current, &data), root.join("models"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn each_system_has_its_data_folder() {
        let folder = |system: &str, variables: &[(&str, &str)]| {
            data_folder(system, |name| {
                let found = variables.iter().find(|(other, _)| *other == name);
                found.map(|(_, value)| value.into())
            })
        };
        let home = ("HOME", "/home/a");
        assert_eq!(
            folder("macos", &[home]),
            Path::new("/home/a/Library/Application Support/Imperator")
        );
        assert_eq!(
            folder("linux", &[home, ("XDG_DATA_HOME", "")]),
            Path::new("/home/a/.local/share/imperator")
        );
        assert_eq!(
            folder("linux", &[home, ("XDG_DATA_HOME", "/data")]),
            Path::new("/data/imperator")
        );
        assert_eq!(
            folder("linux", &[home, ("XDG_DATA_HOME", "not/absolute")]),
            Path::new("/home/a/.local/share/imperator")
        );
        assert_eq!(
            folder("windows", &[("LOCALAPPDATA", "base")]),
            Path::new("base").join("Imperator")
        );
        assert_eq!(folder("windows", &[(DATA, "x")]), Path::new("x"));
        assert_eq!(folder("linux", &[]), Path::new("imperator-data"));
    }
}
