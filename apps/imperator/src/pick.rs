//! The dialogs of the system that select a file.

use std::path::PathBuf;
use std::rc::Rc;

use rfd::AsyncFileDialog;

use crate::app::{App, with};
use crate::log;

/// The name of a kind of files, and the endings of their names.
pub type Kind<'a> = (&'a str, &'a [&'a str]);

/// In a build for tests, a variable gives the path and no dialog opens.
fn fixed() -> Option<PathBuf> {
    cfg!(debug_assertions)
        .then(|| std::env::var_os("IMPERATOR_PICK"))
        .flatten()
        .map(PathBuf::from)
}

fn dialog(kind: Kind) -> AsyncFileDialog {
    let dialog = AsyncFileDialog::new();
    if kind.1.is_empty() {
        dialog
    } else {
        dialog.add_filter(kind.0, kind.1)
    }
}

/// Runs the rest of the work after the dialog closes with a path.
fn then(
    path: impl Future<Output = Option<PathBuf>> + 'static,
    done: impl FnOnce(&Rc<App>, PathBuf) + 'static,
) {
    let wait = async move {
        if let Some(path) = path.await {
            with(|app| done(app, path));
        }
    };
    if let Err(error) = slint::spawn_local(wait) {
        log::say(format!("the dialog cannot open: {error}"));
    }
}

/// Asks for a file that exists.
pub fn open(kind: Kind, done: impl FnOnce(&Rc<App>, PathBuf) + 'static) {
    if let Some(path) = fixed() {
        then(async { Some(path) }, done);
        return;
    }
    let file = dialog(kind).pick_file();
    then(async { Some(file.await?.path().to_path_buf()) }, done);
}

/// Asks for a folder.
pub fn folder(done: impl FnOnce(&Rc<App>, PathBuf) + 'static) {
    if let Some(path) = fixed() {
        then(async { Some(path) }, done);
        return;
    }
    let folder = AsyncFileDialog::new().pick_folder();
    then(async { Some(folder.await?.path().to_path_buf()) }, done);
}

/// Asks for the place and the name of a new file.
pub fn save(name: &str, kind: Kind, done: impl FnOnce(&Rc<App>, PathBuf) + 'static) {
    if let Some(path) = fixed() {
        then(async { Some(path) }, done);
        return;
    }
    let file = dialog(kind).set_file_name(clean(name)).save_file();
    then(async { Some(file.await?.path().to_path_buf()) }, done);
}

/// A name that each system accepts for a file.
pub fn clean(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|letter| match letter {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            letter if letter.is_control() => '-',
            letter => letter,
        })
        .collect();
    name.trim().trim_start_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_no_path_in_it() {
        assert_eq!(clean("../a/b: c?.pgn"), "-a-b- c-.pgn");
        assert_eq!(clean(" Ana\n1 "), "Ana-1");
    }
}
