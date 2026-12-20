//! Downloads the models and Stockfish, and checks them.
//!
//! [`missing`] tells what a folder needs. A [`Transfer`] gets it from the
//! network or from a different folder, on its own thread. [`ready`] tells if a
//! person can play now.
//!
//! Each file has a fixed SHA-256 hash. A file gets its final name only after
//! its hash is correct.

mod archive;
mod disk;
mod fetch;
mod parts;
mod place;
#[cfg(test)]
mod testing;
mod transfer;
mod worker;

pub use fetch::fetch;
pub use parts::{Kind, License, Part, all, parts};
pub use place::{State, missing, ready, state};
pub use worker::{Event, Source, Transfer};

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum ModelsError {
    #[error("There is no Stockfish for {system} on {machine}.")]
    NoBuild { system: String, machine: String },
    #[error("The connection to {host} failed: {problem}.")]
    Network { host: String, problem: String },
    #[error("{host} refused the download of {name} with the status {status}.")]
    Status {
        host: String,
        name: String,
        status: u16,
    },
    #[error("{name} is not the expected file. Its SHA-256 hash is different.")]
    Hash { name: String },
    #[error("The disk is full. {name} needs {needed} more bytes.")]
    DiskFull { name: String, needed: u64 },
    #[error("The folder {folder} does not contain {name}.")]
    NotInFolder { folder: PathBuf, name: String },
    #[error("The archive {name} is not correct: {problem}.")]
    Archive { name: String, problem: String },
    #[error("Cannot use {path}: {problem}.")]
    File {
        path: PathBuf,
        problem: std::io::Error,
    },
}
