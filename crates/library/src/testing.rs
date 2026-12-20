//! What the tests of some modules share.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use imperator_core::Game;
use imperator_match::{Reason, Saved};
use shakmaty::Color;

use crate::{Library, NewGame, Source};

pub fn library() -> Library {
    Library::in_memory().unwrap()
}

/// A game with no clocks and no ending.
pub fn saved(moves: &str) -> Saved {
    let moves: Vec<String> = moves.split_whitespace().map(String::from).collect();
    Saved {
        fen: Game::default().fen(),
        controls: [None, None],
        clocks: vec![None; moves.len()],
        moves,
        left: [None, None],
        ending: None,
    }
}

pub fn new(side: Color, level: Option<u16>) -> NewGame {
    let (white, black) = match side {
        Color::White => ("Ana", "Imperator"),
        Color::Black => ("Imperator", "Ana"),
    };
    NewGame {
        source: Source::Imperator,
        white: white.into(),
        black: black.into(),
        side: Some(side),
        level,
        date: 1000,
        setup: None,
        site: None,
    }
}

pub fn running(library: &mut Library, moves: &str) -> i64 {
    let new = new(Color::White, Some(1500));
    library.start(&new, &saved(moves)).unwrap()
}

/// `winner` is as in [`Saved::ending`].
pub fn finished(
    library: &mut Library,
    side: Color,
    level: Option<u16>,
    winner: &str,
    moves: &str,
) -> i64 {
    let mut state = saved(moves);
    state.ending = Some((winner.into(), Reason::Resignation));
    library.start(&new(side, level), &state).unwrap()
}

/// A folder that removes itself.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Folder {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("imperator-{name}-{}-{count}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// The names of the files, in the order of the alphabet.
    pub fn names(&self) -> Vec<String> {
        let files = std::fs::read_dir(&self.0).unwrap();
        let mut names: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
