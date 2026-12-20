use super::*;
use crate::Library;
use crate::testing::Folder;

/// Two versions of a small file, so that the test does not need a real second
/// version.
const OLD: &[&str] = &["CREATE TABLE a (x INTEGER); INSERT INTO a VALUES (7);"];
const NEW: &[&str] = &[
    OLD[0],
    "ALTER TABLE a ADD COLUMN y INTEGER; UPDATE a SET y = x + 1;",
    "ALTER TABLE a RENAME COLUMN y TO z;",
];
const BAD: &[&str] = &[OLD[0], "UPDATE a SET x = 0; SELECT * FROM nothing;"];

fn number(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn add(library: &Library, name: &str) {
    let sql = "INSERT INTO documents (kind, name, version, json) VALUES ('a', ?1, 1, '{}')";
    library.db.execute(sql, [name]).unwrap();
}

fn total(library: &Library) -> i64 {
    number(&library.db, "SELECT count(*) FROM documents")
}

#[test]
fn a_conversion_makes_a_copy_before_each_step() {
    let folder = Folder::new("convert");
    let path = folder.path().join("library.db");
    drop(open(&path, OLD).unwrap());
    let db = open(&path, NEW).unwrap();
    assert_eq!(version(&db).unwrap(), 3);
    assert_eq!(number(&db, "SELECT z FROM a"), 8);
    drop(db);
    assert_eq!(
        folder.names(),
        ["library-version-1.db", "library-version-2.db", "library.db"]
    );
    let copy = folder.path().join("library-version-1.db");
    assert_eq!(examine(&copy, OLD).unwrap(), 1);
    let db = open(&copy, OLD).unwrap();
    assert_eq!(number(&db, "SELECT x FROM a"), 7);
    drop(db);
    // Nothing happens the second time.
    drop(open(&path, NEW).unwrap());
    assert_eq!(folder.names().len(), 3);
}

#[test]
fn a_conversion_with_a_fault_changes_nothing() {
    let folder = Folder::new("bad");
    let path = folder.path().join("library.db");
    drop(open(&path, OLD).unwrap());
    assert!(open(&path, BAD).is_err());
    let db = open(&path, OLD).unwrap();
    assert_eq!(version(&db).unwrap(), 1);
    assert_eq!(number(&db, "SELECT x FROM a"), 7);
}

#[test]
fn refuses_newer_data_and_does_not_change_it() {
    let folder = Folder::new("newer");
    let path = folder.path().join("library.db");
    drop(open(&path, NEW).unwrap());
    let before = std::fs::read(&path).unwrap();
    let error = open(&path, OLD).unwrap_err();
    assert!(
        matches!(
            error,
            LibraryError::Newer {
                found: 3,
                known: 1,
                ..
            }
        ),
        "{error}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(version(&open(&path, NEW).unwrap()).unwrap(), 3);
}

#[test]
fn refuses_a_file_that_is_not_a_library() {
    let folder = Folder::new("other");
    let text = folder.path().join("text.db");
    std::fs::write(&text, "This is a text and not a library. ".repeat(99)).unwrap();
    let other = folder.path().join("other.db");
    let db = Connection::open(&other).unwrap();
    db.execute_batch("CREATE TABLE a (x)").unwrap();
    drop(db);
    for path in [text, other] {
        let before = std::fs::read(&path).unwrap();
        let error = Library::open(&path).err().unwrap();
        assert!(matches!(error, LibraryError::NotALibrary(_)), "{error}");
        let mut library = Library::in_memory().unwrap();
        let error = library.restore(&path).unwrap_err();
        assert!(matches!(error, LibraryError::NotALibrary(_)), "{error}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[test]
fn a_backup_is_one_file_and_a_restore_has_an_undo() {
    let folder = Folder::new("backup");
    let path = folder.path().join("data/library.db");
    let target = folder.path().join("my backup.db");
    std::fs::write(&target, "an old backup").unwrap();
    let mut library = Library::open(&path).unwrap();
    add(&library, "e2e4");
    library.backup(&target).unwrap();
    assert_eq!(folder.names(), ["data", "my backup.db"]);

    add(&library, "d2d4");
    add(&library, "c2c4");
    let copy = library.restore(&target).unwrap().unwrap();
    assert_eq!(total(&library), 1);
    // The restore stays after the next start, and the library still writes.
    drop(library);
    let mut library = Library::open(&path).unwrap();
    assert_eq!(total(&library), 1);
    add(&library, "g1f3");
    assert_eq!(total(&library), 2);
    library.restore(&copy).unwrap();
    assert_eq!(total(&library), 3);
}

#[test]
fn a_backup_does_not_replace_the_library_itself() {
    let folder = Folder::new("self");
    let path = folder.path().join("library.db");
    let mut library = Library::open(&path).unwrap();
    add(&library, "e2e4");
    let error = library.backup(&path).unwrap_err();
    assert!(matches!(error, LibraryError::SameFile(_)), "{error}");
    assert_eq!(total(&library), 1);
    let absent = folder.path().join("no such folder/backup.db");
    assert!(library.backup(&absent).is_err());
    assert!(library.restore(&absent).is_err());
    assert_eq!(total(&library), 1);
}

#[test]
fn a_restore_converts_an_old_backup_and_does_not_change_it() {
    let folder = Folder::new("old-backup");
    let backup = folder.path().join("backup.db");
    write_copy(&open_in_memory(OLD).unwrap(), &backup).unwrap();
    let before = std::fs::read(&backup).unwrap();
    let path = folder.path().join("library.db");
    let mut db = open(&path, NEW).unwrap();
    db.execute_batch("UPDATE a SET z = 99").unwrap();
    restore(&mut db, Some(&path), &backup, NEW).unwrap();
    assert_eq!(version(&db).unwrap(), 3);
    assert_eq!(number(&db, "SELECT z FROM a"), 8);
    assert_eq!(std::fs::read(&backup).unwrap(), before);
}

#[test]
fn a_backup_from_a_build_with_other_line_ends_is_correct() {
    let folder = Folder::new("line-ends");
    let backup = folder.path().join("backup.db");
    let windows = MIGRATIONS[0].replace('\n', "\r\n");
    write_copy(&open_in_memory(&[&windows]).unwrap(), &backup).unwrap();
    let mut library = Library::in_memory().unwrap();
    assert_eq!(library.restore(&backup).unwrap(), None);
}

#[test]
fn a_restore_with_a_fault_keeps_the_data() {
    let folder = Folder::new("bad-backup");
    let mut db = open_in_memory(OLD).unwrap();
    db.execute_batch("UPDATE a SET x = 5").unwrap();

    let newer = folder.path().join("newer.db");
    write_copy(&open_in_memory(NEW).unwrap(), &newer).unwrap();
    let error = restore(&mut db, None, &newer, OLD).unwrap_err();
    assert!(matches!(error, LibraryError::Newer { .. }), "{error}");

    let strange = folder.path().join("strange.db");
    let other = open_in_memory(OLD).unwrap();
    other
        .execute_batch("CREATE TRIGGER t AFTER INSERT ON a BEGIN DELETE FROM a; END")
        .unwrap();
    write_copy(&other, &strange).unwrap();
    let error = restore(&mut db, None, &strange, OLD).unwrap_err();
    assert!(matches!(error, LibraryError::NotALibrary(_)), "{error}");

    // The file lost its end.
    let half = folder.path().join("half.db");
    let bytes = std::fs::read(&strange).unwrap();
    std::fs::write(&half, &bytes[..bytes.len() - 4096]).unwrap();
    assert!(restore(&mut db, None, &half, OLD).is_err());
    assert_eq!(number(&db, "SELECT x FROM a"), 5);
}

#[test]
fn the_name_of_a_copy_is_always_free() {
    let folder = Folder::new("names");
    let path = folder.path().join("library.db");
    for name in ["library-a.db", "library-a-2.db"] {
        assert_eq!(free_name(&path, "a"), folder.path().join(name));
        std::fs::write(folder.path().join(name), "x").unwrap();
    }
}
