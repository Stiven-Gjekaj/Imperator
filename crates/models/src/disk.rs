//! Writes files, and tells the difference between a full disk and a fault.

use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::ModelsError;

pub const BLOCK: usize = 1 << 17;

/// Makes an error for a path.
pub fn fault(path: &Path) -> impl Fn(io::Error) -> ModelsError + '_ {
    move |problem| ModelsError::File {
        path: path.into(),
        problem,
    }
}

/// Makes an error for a write. `needed` is the rest of the file.
pub fn write_fault(path: &Path, name: &str, needed: u64, problem: io::Error) -> ModelsError {
    match problem.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ModelsError::DiskFull {
            name: name.into(),
            needed,
        },
        _ => fault(path)(problem),
    }
}

/// The path with more text at its end.
pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Reads all bytes into the hash. It returns false if `stop` says so.
pub fn hash(
    mut input: impl Read,
    hasher: &mut Sha256,
    stop: &dyn Fn() -> bool,
) -> io::Result<bool> {
    let mut block = vec![0; BLOCK];
    loop {
        if stop() {
            return Ok(false);
        }
        match input.read(&mut block) {
            Ok(0) => return Ok(true),
            Ok(count) => hasher.update(&block[..count]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

pub fn text(hasher: Sha256) -> String {
    let digits = hasher.finalize();
    digits.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Writes a file through a temporary name, so that a half file never has the
/// final name.
pub fn replace(
    path: &Path,
    write: impl FnOnce(&mut File) -> Result<(), ModelsError>,
) -> Result<(), ModelsError> {
    let new = with_suffix(path, ".new");
    let result = File::create(&new)
        .map_err(fault(&new))
        .and_then(|mut file| {
            write(&mut file)?;
            file.flush()
                .and_then(|()| file.sync_all())
                .map_err(fault(&new))
        });
    let result = result.and_then(|()| std::fs::rename(&new, path).map_err(fault(path)));
    if result.is_err() {
        // The first error is the important one.
        let _ = std::fs::remove_file(&new);
    }
    result
}
