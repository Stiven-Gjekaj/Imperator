//! A file that a person drags onto the window. Wayland does not report this
//! to the window system that Slint uses, so there the buttons do the work.

use std::path::{Path, PathBuf};

use slint::ComponentHandle;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};

use crate::app::{App, with};
use crate::ui;
use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    Games,
    Opponent,
    Theme,
    Backup,
}

/// Looks at the end of the name, and at the text only if two sorts of files
/// have the same end.
fn sort(path: &Path) -> Option<Sort> {
    let end = path.extension()?.to_str()?.to_lowercase();
    match end.as_str() {
        "pgn" | "txt" => Some(Sort::Games),
        "imperator" => Some(Sort::Backup),
        "imperator-theme" => Some(Sort::Theme),
        "json" => {
            let file = std::fs::read(path).ok()?;
            let theme = imperator_export::Theme::from_file(&file).is_ok();
            Some(if theme { Sort::Theme } else { Sort::Opponent })
        }
        _ => None,
    }
}

impl App {
    pub fn connect_drop(&self) {
        let window = self.window.window();
        window.on_winit_window_event(|_, event| {
            match event {
                WindowEvent::HoveredFile(_) => with(|app| app.file_above(true)),
                WindowEvent::HoveredFileCancelled => with(|app| app.file_above(false)),
                WindowEvent::DroppedFile(path) => {
                    let path = path.clone();
                    with(|app| app.dropped(path));
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }

    fn file_above(&self, above: bool) {
        self.window.global::<ui::Shell>().set_file_above(above);
    }

    /// The system tells each file alone.
    fn dropped(&self, path: PathBuf) {
        self.file_above(false);
        // The first questions come before all other work.
        if !self.prefs.borrow().welcomed {
            return;
        }
        match sort(&path) {
            Some(Sort::Games) => {
                self.go(ui::Page::Library);
                self.import_file(path);
            }
            Some(Sort::Opponent) => self.open_opponent(&path),
            Some(Sort::Theme) => self.open_theme(&path),
            Some(Sort::Backup) => self.ask_to_restore(path),
            None => self.toast(t(
                "Imperator opens games as PGN, opponents, themes, and backups.",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_tells_the_sort_of_the_file() {
        assert_eq!(sort(Path::new("a/My games.PGN")), Some(Sort::Games));
        assert_eq!(sort(Path::new("a.imperator")), Some(Sort::Backup));
        assert_eq!(sort(Path::new("a.imperator-theme")), Some(Sort::Theme));
        assert_eq!(sort(Path::new("a.exe")), None);
        assert_eq!(sort(Path::new("pgn")), None);
    }

    #[test]
    fn the_text_tells_an_opponent_from_a_theme() {
        let name = format!("imperator-drop-{}.json", std::process::id());
        let path = std::env::temp_dir().join(name);
        let (_, opponent) = imperator_opponents::Opponent::all().remove(0);
        std::fs::write(&path, opponent.to_file().unwrap()).unwrap();
        assert_eq!(sort(&path), Some(Sort::Opponent));
        let board = imperator_export::Board::all().remove(0);
        let theme = imperator_export::Theme::from_board(&board);
        std::fs::write(&path, theme.to_file().unwrap()).unwrap();
        assert_eq!(sort(&path), Some(Sort::Theme));
        std::fs::remove_file(path).unwrap();
    }
}
