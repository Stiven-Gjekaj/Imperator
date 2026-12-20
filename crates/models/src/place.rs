//! What is in a models folder.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::parts::{self, Kind, LARGE, Part, SMALL};
use crate::{ModelsError, disk};

/// The state of a part in a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Present,
    /// A download stopped after this number of bytes. It can continue.
    Partial(u64),
    Absent,
}

/// Looks quickly, with no hash. A file has its final name only after its hash
/// was correct, so the size is sufficient here. A [`crate::Transfer`] checks
/// the hash.
pub fn state(folder: &Path, part: &Part) -> State {
    let there = match &part.kind {
        Kind::Model => size(&target(folder, part)) == Some(part.size),
        Kind::Program { .. } => program_is_there(folder, part),
    };
    if there {
        return State::Present;
    }
    match size(&partial(folder, part)) {
        Some(bytes) if bytes > 0 => State::Partial(bytes),
        _ => State::Absent,
    }
}

/// True if a person can play with this folder now. It accepts each model that
/// Maia-3 can load, also one of version 1.
pub fn ready(folder: &Path) -> bool {
    let name = format!("stockfish{}", std::env::consts::EXE_SUFFIX);
    has_model(folder, "") && size(&folder.join("stockfish").join(name)).is_some()
}

/// The parts that a folder still needs, in the order of the download.
///
/// A folder with some model does not need the small one, and a folder with the
/// large fp32 model of `scripts/make_fp32.py` does not need the fp16 one.
pub fn missing(folder: &Path) -> Result<Vec<Part>, ModelsError> {
    let mut parts = parts::parts()?;
    parts.retain(|part| {
        let enough = if part.name.contains(SMALL) {
            has_model(folder, "")
        } else if part.name.contains(LARGE) {
            has_model(folder, "79m.fp32.history")
        } else {
            false
        };
        !enough && state(folder, part) != State::Present
    });
    Ok(parts)
}

/// True if the folder has a model that `imperator_maia::find` selects. `only`
/// limits the search to one name.
fn has_model(folder: &Path, only: &str) -> bool {
    ["79m", "23m", "5m"]
        .iter()
        .flat_map(|size| {
            ["fp32.history", "fp16.history", "fp32", "fp16"].map(|kind| format!("{size}.{kind}"))
        })
        .filter(|name| only.is_empty() || name == only)
        .any(|name| size(&folder.join(format!("maia3-{name}.onnx"))).is_some())
}

/// The size of a file that is not empty.
fn size(path: &Path) -> Option<u64> {
    let data = path.metadata().ok()?;
    (data.is_file() && data.len() > 0).then_some(data.len())
}

/// The file that a program reads.
pub(crate) fn target(folder: &Path, part: &Part) -> PathBuf {
    match &part.kind {
        Kind::Model => folder.join(&part.name),
        Kind::Program { name, .. } => folder
            .join(name)
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
    }
}

/// The file that a download writes. It is next to the final file.
pub(crate) fn partial(folder: &Path, part: &Part) -> PathBuf {
    let name = format!("{}.part", part.name);
    target(folder, part).with_file_name(name)
}

/// The hash is for the archive, so this file records which archive is here.
pub(crate) fn stamp(folder: &Path, part: &Part) -> PathBuf {
    target(folder, part).with_file_name("archive.sha256")
}

fn program_is_there(folder: &Path, part: &Part) -> bool {
    let stamp = std::fs::read_to_string(stamp(folder, part));
    size(&target(folder, part)).is_some() && stamp.is_ok_and(|text| text.trim() == part.sha256)
}

/// Looks with the hash. `None` means that `stop` said so.
pub(crate) fn correct(folder: &Path, part: &Part, stop: &dyn Fn() -> bool) -> Option<bool> {
    if state(folder, part) != State::Present {
        return Some(false);
    }
    if part.kind != Kind::Model {
        return Some(true);
    }
    let mut hasher = Sha256::new();
    let file = std::fs::File::open(target(folder, part));
    match file.and_then(|file| disk::hash(file, &mut hasher, stop)) {
        Ok(true) => Some(disk::text(hasher) == part.sha256),
        Ok(false) => None,
        Err(_) => Some(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    fn names(folder: &Folder) -> Vec<String> {
        let parts = missing(folder.path()).unwrap();
        parts.into_iter().map(|part| part.name).collect()
    }

    fn write_stockfish(folder: &Folder, hash: &str) {
        let name = format!("stockfish/stockfish{}", std::env::consts::EXE_SUFFIX);
        folder.write(&name, b"program");
        folder.write("stockfish/archive.sha256", hash.as_bytes());
    }

    #[test]
    fn an_empty_folder_needs_each_part() {
        let folder = Folder::new("empty");
        assert_eq!(names(&folder).len(), 3);
        assert!(!ready(folder.path()));
        assert_eq!(missing(&folder.path().join("absent")).unwrap().len(), 3);
    }

    #[test]
    fn a_folder_of_version_1_needs_nothing() {
        let folder = Folder::new("version-1");
        let parts = parts::parts().unwrap();
        write_stockfish(&folder, &parts[0].sha256);
        let large = folder.write(&parts[2].name, b"x");
        // A file with no contents is sufficient to have a size.
        let file = std::fs::File::options().write(true).open(large).unwrap();
        file.set_len(parts[2].size).unwrap();
        assert_eq!(names(&folder), Vec::<String>::new());
        assert!(ready(folder.path()));
    }

    #[test]
    fn a_folder_with_a_different_model_needs_only_the_large_one() {
        let folder = Folder::new("23m");
        write_stockfish(&folder, &parts::parts().unwrap()[0].sha256);
        folder.write("maia3-23m.fp32.onnx", b"model");
        assert!(ready(folder.path()));
        assert_eq!(names(&folder), ["maia3-79m.fp16.history.onnx"]);
        folder.write("maia3-79m.fp32.history.onnx", b"model");
        assert_eq!(names(&folder), Vec::<String>::new());
    }

    #[test]
    fn an_old_stockfish_is_usable_but_missing() {
        let folder = Folder::new("old");
        write_stockfish(&folder, "a different hash");
        folder.write("maia3-79m.fp32.history.onnx", b"model");
        assert!(ready(folder.path()));
        assert_eq!(names(&folder), [parts::parts().unwrap()[0].name.clone()]);
    }
}
