//! Keeps the games, the reviews, the puzzles, and the settings.
//!
//! All data is in one SQLite file. A [`Library`] is the connection to it. It
//! can move to a different thread, and the window thread must not use it.
//!
//! The crate does not read a clock. Each time is in seconds after 1970 in UTC,
//! and the caller gives it.

mod cards;
mod date;
mod documents;
mod games;
mod import;
pub mod openings;
mod record;
mod schema;
mod search;
mod statistics;
#[cfg(test)]
mod testing;

pub use cards::{Card, NewCard, STEPS};
pub use date::write as moment;
pub use documents::Document;
pub use games::{NewGame, Points, Running, Source, Summary};
pub use import::Import;
pub use search::{Filter, Page, Query, Sort};
pub use statistics::{Score, Statistics};

use std::path::{Path, PathBuf};

use imperator_core::GameError;
use rusqlite::{Connection, Transaction};

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("The library has a fault: {0}.")]
    Database(#[from] rusqlite::Error),
    #[error(
        "A newer version of Imperator made {path}. It has the version {found}, and this program \
         knows the version {known}. The file did not change."
    )]
    Newer {
        path: PathBuf,
        found: i64,
        known: i64,
    },
    #[error("{0} is not a library of Imperator.")]
    NotALibrary(PathBuf),
    #[error("{0} is the library itself. Select a different file for the backup.")]
    SameFile(PathBuf),
    #[error("Cannot use {path}: {problem}.")]
    File {
        path: PathBuf,
        problem: std::io::Error,
    },
    #[error("The game {0} is not in the library.")]
    NoGame(i64),
    #[error("The training card {0} is not in the library.")]
    NoCard(i64),
    #[error("The game {id} is not correct: {problem}.")]
    BadGame { id: i64, problem: String },
    #[error("A game is not correct: {0}.")]
    Game(#[from] GameError),
    #[error("The data is not correct JSON: {0}.")]
    Json(#[from] serde_json::Error),
}

/// The connection to the file with all data.
pub struct Library {
    db: Connection,
    path: Option<PathBuf>,
}

impl Library {
    /// Opens the file, or makes a new one.
    ///
    /// An old file gets the form of now, and a copy of it stays next to it. A
    /// newer file gives [`LibraryError::Newer`] and does not change.
    pub fn open(path: &Path) -> Result<Library, LibraryError> {
        Ok(Library {
            db: schema::open(path, schema::MIGRATIONS)?,
            path: Some(path.into()),
        })
    }

    /// A library that goes away with the value, for a test or for a person who
    /// keeps nothing.
    pub fn in_memory() -> Result<Library, LibraryError> {
        Ok(Library {
            db: schema::open_in_memory(schema::MIGRATIONS)?,
            path: None,
        })
    }

    /// Writes all data to one file. It replaces an old backup only when the
    /// new one is complete.
    pub fn backup(&self, target: &Path) -> Result<(), LibraryError> {
        schema::backup(&self.db, self.path.as_deref(), target)
    }

    /// Replaces all data with the data of a backup. It accepts a backup of an
    /// older version.
    ///
    /// Before this, it makes a copy of the data of now, and gives the path of
    /// the copy. A restore of that copy is the undo.
    pub fn restore(&mut self, source: &Path) -> Result<Option<PathBuf>, LibraryError> {
        schema::restore(
            &mut self.db,
            self.path.as_deref(),
            source,
            schema::MIGRATIONS,
        )
    }

    /// All changes of a transaction come together, or none of them.
    fn begin(&mut self) -> Result<Transaction<'_>, LibraryError> {
        let behavior = rusqlite::TransactionBehavior::Immediate;
        Ok(self.db.transaction_with_behavior(behavior)?)
    }
}
