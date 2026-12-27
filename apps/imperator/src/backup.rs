//! One file with all data of the person: the library and the small files next
//! to it. The key of the person and the Lichess token stay out of it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use imperator_library::{Document, Library, LibraryError};

use crate::app::App;
use crate::prefs::{self, Prefs};
use crate::roster::Roster;
use crate::words::{self, t};

/// The kind of the documents that hold a file.
const KIND: &str = "file";
const SINGLE: [&str; 3] = ["settings.json", "friends.json", "look.imperator-theme"];

/// The files of a person. The key is the path below the data folder, with `/`
/// between its parts.
type Files = BTreeMap<String, Vec<u8>>;

/// A backup is data from a different place, so it never selects a path. It
/// can only have the names that the program itself gives.
fn permitted(name: &str) -> bool {
    let plain = |part: &str| {
        !part.trim().is_empty()
            && !part.starts_with('.')
            && !part.contains(['/', '\\', ':', '\0'])
            && !part.ends_with(['.', ' '])
    };
    let parts: Vec<&str> = name.split('/').collect();
    match parts[..] {
        [one] => SINGLE.contains(&one),
        ["opponents", file] => plain(file) && file.ends_with(".json"),
        ["boards", folder, file] => plain(folder) && plain(file) && file.ends_with(".png"),
        _ => false,
    }
}

/// Reads all files of the person.
fn collect(data: &Path) -> Files {
    fn walk(folder: &Path, before: &str, files: &mut Files) {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let name = format!("{before}{name}");
            let path = entry.path();
            if path.is_dir() {
                if name == "opponents" || name == "boards" || before == "boards/" {
                    walk(&path, &format!("{name}/"), files);
                }
            } else if permitted(&name)
                && let Ok(file) = fs::read(&path)
            {
                files.insert(name, file);
            }
        }
    }
    let mut files = Files::new();
    walk(data, "", &mut files);
    files
}

fn put(library: &mut Library, files: &Files) -> Result<(), LibraryError> {
    remove(library)?;
    for (name, file) in files {
        library.put_document(&Document {
            kind: KIND.to_string(),
            name: name.clone(),
            version: 1,
            game: None,
            json: serde_json::to_string(&BASE64_STANDARD.encode(file))?,
        })?;
    }
    Ok(())
}

fn remove(library: &mut Library) -> Result<(), LibraryError> {
    for document in library.documents(KIND)? {
        library.remove_document(KIND, &document.name)?;
    }
    Ok(())
}

/// Gives the files of a backup. A file with a fault or with a strange name
/// does not go to the disk.
fn take(library: &mut Library) -> Result<Files, LibraryError> {
    let files = library.documents(KIND)?.into_iter().filter_map(|document| {
        let text: String = serde_json::from_str(&document.json).ok()?;
        let file = BASE64_STANDARD.decode(text).ok()?;
        permitted(&document.name).then_some((document.name, file))
    });
    let files = files.collect();
    remove(library)?;
    Ok(files)
}

fn backup(library: &mut Library, files: &Files, path: &Path) -> Result<(), LibraryError> {
    put(library, files)?;
    let done = library.backup(path);
    remove(library)?;
    done
}

/// Replaces the library. The copy of the data of now has the files of now.
fn restore(
    library: &mut Library,
    files: &Files,
    path: &Path,
) -> Result<(Files, Option<PathBuf>), LibraryError> {
    put(library, files)?;
    match library.restore(path) {
        Ok(copy) => Ok((take(library)?, copy)),
        Err(error) => {
            remove(library)?;
            Err(error)
        }
    }
}

impl App {
    /// The files of now, with each change that still waits for the disk.
    fn own_files(&self) -> Files {
        self.disk.finish();
        collect(&self.file(""))
    }

    pub fn back_up(&self, path: PathBuf) {
        let files = self.own_files();
        self.store.ask(
            move |library| backup(library, &files, &path),
            |app, ()| app.toast(t("The backup is complete.")),
        );
    }

    pub fn restore(&self, path: PathBuf) {
        self.part_from_library();
        self.store.next_age();
        let files = self.own_files();
        self.store.ask(
            move |library| restore(library, &files, &path),
            |app, (files, copy)| {
                // A backup that the library alone wrote has no files. Then the
                // files of now stay.
                if !files.is_empty() {
                    app.replace_files(&files);
                }
                app.show_library();
                app.load_persona();
                let text = t("The data of the backup is here.");
                match copy {
                    Some(copy) => app.toast_undo(text, move |app| app.restore(copy)),
                    None => app.toast(text),
                }
            },
        );
    }

    /// The numbers of the games are different in a different library. A game
    /// that runs stays on the board, and the new library gets it as a new
    /// game. All other games leave the board.
    fn part_from_library(&self) {
        let over = match &*self.table.borrow() {
            Some(table) => table.over(),
            None => return,
        };
        if over {
            return self.leave_game();
        }
        self.store_table();
        if let Some(table) = &mut *self.table.borrow_mut() {
            table.id = Default::default();
        }
    }

    fn replace_files(self: &Rc<Self>, files: &Files) {
        for name in self.own_files().keys() {
            if !files.contains_key(name) {
                self.disk.remove(self.file(name));
            }
        }
        for (name, file) in files {
            self.disk.write(self.file(name), file.clone());
        }
        self.disk.finish();
        // The token is in the key store of this computer, so the name of its
        // account stays.
        let account = self.prefs.borrow().li_account.clone();
        let prefs = Prefs::read(&prefs::path(&self.file("")));
        self.prefs.replace(prefs);
        self.choose(|prefs| {
            prefs.li_account = account;
            prefs.welcomed = true;
        });
        words::select(&self.prefs.borrow().language);
        self.roster.replace(Roster::read(self.file("opponents")));
        self.forget_look();
        self.load_look();
        self.show_looks();
        self.read_comfort();
        self.connect_setup();
        self.connect_opponents();
        self.connect_settings();
        self.connect_friend();
        self.connect_train();
        self.connect_lichess();
        self.connect_screen();
        self.show_keys();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let name = format!("imperator-backup-{name}-{}", std::process::id());
            let folder = Folder(std::env::temp_dir().join(name));
            fs::create_dir_all(&folder.0).unwrap();
            folder
        }

        fn write(&self, name: &str, text: &str) {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_backup_has_the_files_and_not_the_secrets() {
        let data = Folder::new("files");
        data.write("settings.json", "{}");
        data.write("friends.json", "[]");
        data.write("opponents/ana.json", "ana");
        data.write("boards/wood/white-king.png", "\u{1}png");
        data.write("identity.test", "secret");
        data.write("puzzles.csv", "many");
        let files = collect(&data.0);
        let names: Vec<&str> = files.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "boards/wood/white-king.png",
                "friends.json",
                "opponents/ana.json",
                "settings.json"
            ]
        );

        let file = data.0.join("all.imperator");
        let mut library = Library::in_memory().unwrap();
        backup(&mut library, &files, &file).unwrap();
        assert_eq!(library.documents(KIND).unwrap(), []);

        let mut other = Library::in_memory().unwrap();
        let (found, _) = restore(&mut other, &Files::new(), &file).unwrap();
        assert_eq!(found, files);
        assert_eq!(other.documents(KIND).unwrap(), []);
    }

    #[test]
    fn a_backup_never_selects_a_path() {
        let bad = [
            "../settings.json",
            "/etc/passwd",
            "opponents/../../a.json",
            "opponents/..\\a.json",
            "opponents/.json",
            "boards/../a.png",
            "boards/C:/a.png",
            "library.db",
            "identity.test",
        ];
        for name in bad {
            assert!(!permitted(name), "{name}");
        }
        let mut library = Library::in_memory().unwrap();
        let files = bad.map(|name| (name.to_string(), vec![1])).into();
        put(&mut library, &files).unwrap();
        assert_eq!(take(&mut library).unwrap(), Files::new());
    }

    #[test]
    fn the_undo_of_a_restore_brings_the_files_back() {
        let data = Folder::new("undo");
        let mut library = Library::open(&data.0.join("library.db")).unwrap();
        let now: Files = [("settings.json".to_string(), b"now".to_vec())].into();
        let old: Files = [("settings.json".to_string(), b"old".to_vec())].into();
        let file = data.0.join("old.imperator");
        backup(&mut library, &old, &file).unwrap();
        let (files, copy) = restore(&mut library, &now, &file).unwrap();
        assert_eq!(files, old);
        let (files, _) = restore(&mut library, &old, &copy.unwrap()).unwrap();
        assert_eq!(files, now);
    }
}
