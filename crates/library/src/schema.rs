//! The form of the file, its versions, its copies, and its restore.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags, TransactionBehavior, backup};

use crate::LibraryError;

/// The mark of a library of Imperator in the header of a SQLite file. The
/// bytes are `ImpL`.
const APPLICATION: i32 = 0x496d_704c;

/// The SQL that makes each version from the version before it. The first one
/// starts from an empty file.
///
/// Never change an entry after a release. Add a new one.
pub const MIGRATIONS: &[&str] = &[include_str!("schema/1.sql")];

pub fn open(path: &Path, migrations: &[&str]) -> Result<Connection, LibraryError> {
    let there = path.metadata().is_ok_and(|data| data.len() > 0);
    if there {
        // This connection cannot write, so a newer file stays as it is.
        examine(path, migrations)?;
    } else if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|problem| LibraryError::File {
            path: folder.into(),
            problem,
        })?;
    }
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(5))?;
    migrate(&mut db, Some(path), migrations)?;
    // A reader does not stop a writer, and one move is one small write. `FULL`
    // keeps the last move also when the computer loses its power.
    db.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
    db.pragma_update(None, "synchronous", "FULL")?;
    prepare(&db)?;
    Ok(db)
}

pub fn open_in_memory(migrations: &[&str]) -> Result<Connection, LibraryError> {
    let mut db = Connection::open_in_memory()?;
    migrate(&mut db, None, migrations)?;
    prepare(&db)?;
    Ok(db)
}

fn prepare(db: &Connection) -> Result<(), LibraryError> {
    db.pragma_update(None, "foreign_keys", true)?;
    // In KiB. An import of many games needs the pages of the positions.
    db.pragma_update(None, "cache_size", -64_000)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    Ok(())
}

/// Reads the version of a file, and writes nothing.
fn examine(path: &Path, migrations: &[&str]) -> Result<i64, LibraryError> {
    let wrong = |_| LibraryError::NotALibrary(path.into());
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = Connection::open_with_flags(path, flags).map_err(wrong)?;
    db.busy_timeout(Duration::from_secs(5))?;
    let application: i32 = match db.pragma_query_value(None, "application_id", |row| row.get(0)) {
        Err(error) if error.sqlite_error_code() == Some(rusqlite::ErrorCode::NotADatabase) => {
            return Err(wrong(error));
        }
        other => other?,
    };
    if application != APPLICATION {
        return Err(LibraryError::NotALibrary(path.into()));
    }
    let found = version(&db)?;
    let known = migrations.len() as i64;
    if found > known {
        return Err(LibraryError::Newer {
            path: path.into(),
            found,
            known,
        });
    }
    Ok(found)
}

fn version(db: &Connection) -> Result<i64, LibraryError> {
    Ok(db.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

/// Brings a file to the last version. Each step is one transaction, and a copy
/// of the file comes before each step.
fn migrate(
    db: &mut Connection,
    path: Option<&Path>,
    migrations: &[&str],
) -> Result<(), LibraryError> {
    loop {
        let before = version(db)?;
        if before as usize >= migrations.len() {
            return Ok(());
        }
        if before > 0
            && let Some(path) = path
        {
            let copy = free_name(path, &format!("version-{before}"));
            write_copy(db, &copy)?;
            tracing::info!(copy = %copy.display(), "made a copy before the conversion");
        }
        let step = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // A second program can be faster.
        if version(&step)? != before {
            continue;
        }
        step.execute_batch(migrations[before as usize])?;
        step.pragma_update(None, "application_id", APPLICATION)?;
        step.pragma_update(None, "user_version", before + 1)?;
        step.commit()?;
    }
}

/// A name next to the library that no file has, such as
/// `library-version-1.db`.
fn free_name(path: &Path, mark: &str) -> PathBuf {
    let base = path.file_stem().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|number| match number {
            1 => format!("{base}-{mark}.db"),
            _ => format!("{base}-{mark}-{number}.db"),
        })
        .map(|name| path.with_file_name(name))
        .find(|path| !path.exists())
        .expect("the numbers do not end")
}

/// Writes the data to one new file that needs no other file.
fn write_copy(db: &Connection, target: &Path) -> Result<(), LibraryError> {
    // SQLite takes the name as text.
    let name = target.to_str().ok_or_else(|| LibraryError::File {
        path: target.into(),
        problem: std::io::Error::other("the name is not Unicode"),
    })?;
    let result = db.execute("VACUUM INTO ?1", [name]);
    if result.is_err() {
        let _ = std::fs::remove_file(target);
    }
    result?;
    let sync = std::fs::File::options()
        .write(true)
        .open(target)
        .and_then(|file| file.sync_all());
    sync.map_err(|problem| LibraryError::File {
        path: target.into(),
        problem,
    })
}

pub fn backup(db: &Connection, own: Option<&Path>, target: &Path) -> Result<(), LibraryError> {
    let same = |own: &Path| match (own.canonicalize(), target.canonicalize()) {
        (Ok(own), Ok(target)) => own == target,
        _ => false,
    };
    if own.is_some_and(same) {
        return Err(LibraryError::SameFile(target.into()));
    }
    let new = free_name(target, "new");
    write_copy(db, &new)?;
    std::fs::rename(&new, target).map_err(|problem| {
        let _ = std::fs::remove_file(&new);
        LibraryError::File {
            path: target.into(),
            problem,
        }
    })
}

pub fn restore(
    db: &mut Connection,
    own: Option<&Path>,
    source: &Path,
    migrations: &[&str],
) -> Result<Option<PathBuf>, LibraryError> {
    if !source.is_file() {
        return Err(LibraryError::File {
            path: source.into(),
            problem: std::io::ErrorKind::NotFound.into(),
        });
    }
    examine(source, migrations)?;
    let wrong = || LibraryError::NotALibrary(source.into());
    // The conversion of an old backup occurs in memory. Thus the backup and
    // the library do not change if it has a fault.
    let mut new = Connection::open_in_memory()?;
    {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let file = Connection::open_with_flags(source, flags)?;
        copy_all(&file, &mut new)?;
    }
    let check: String = new
        .pragma_query_value(None, "integrity_check", |row| row.get(0))
        .map_err(|_| wrong())?;
    if check != "ok" {
        return Err(wrong());
    }
    migrate(&mut new, None, migrations)?;
    // A file from a stranger can have other tables or triggers.
    if tables(&new)? != tables(&open_in_memory(migrations)?)? {
        return Err(wrong());
    }
    let copy = match own {
        Some(path) => {
            let copy = free_name(path, "before-restore");
            write_copy(db, &copy)?;
            Some(copy)
        }
        None => None,
    };
    copy_all(&new, db)?;
    Ok(copy)
}

/// Replaces all data of a connection in one transaction.
fn copy_all(from: &Connection, to: &mut Connection) -> Result<(), LibraryError> {
    let backup = backup::Backup::new(from, to)?;
    // A negative number copies all pages in one step.
    match backup.step(-1)? {
        backup::StepResult::Done => Ok(()),
        _ => Err(LibraryError::Database(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("a different program uses the library".into()),
        ))),
    }
}

fn tables(db: &Connection) -> Result<Vec<(String, Option<String>)>, LibraryError> {
    let mut query = db.prepare("SELECT name, sql FROM sqlite_schema ORDER BY name")?;
    // Git can change the line ends of the SQL files on Windows. A backup from
    // a Mac must also be correct there.
    let rows = query.query_map([], |row| {
        let sql: Option<String> = row.get(1)?;
        Ok((row.get(0)?, sql.map(|sql| sql.replace('\r', ""))))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests;
