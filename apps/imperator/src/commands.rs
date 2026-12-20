//! Each action of the application with its name and its key. The list of
//! commands and the page of the keys read it.

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc};

use crate::app::{App, with};
use crate::board_view::update;
use crate::tree::Tree;
use crate::ui;
use crate::words::{mark, t};

/// When a command operates.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Everywhere,
    /// There is a board with a game or a study.
    Board,
}

pub struct Command {
    /// The settings file has this name.
    pub id: &'static str,
    pub name: &'static str,
    /// The usual keys, with a space between them.
    keys: &'static str,
    place: Place,
    run: fn(&Rc<App>),
}

macro_rules! commands {
    ($($id:literal, $name:literal, $keys:literal, $place:ident, $run:expr;)*) => {
        &[$(Command {
            id: $id,
            name: mark($name),
            keys: $keys,
            place: Place::$place,
            run: $run,
        }),*]
    };
}

pub static COMMANDS: &[Command] = commands![
    "commands", "Show all commands", "ctrl+k ?", Everywhere, |app| app.open_commands();
    "new", "Start a new game", "ctrl+n", Everywhere, |app| app.new_game();
    "type", "Type a move", "m /", Board, |app| app.ask_move();
    "hint", "Show a hint", "h", Board, |app| app.hint();
    "takeback", "Take back a move", "ctrl+z", Board, |app| app.take_back();
    "draw", "Offer a draw", "", Board, |app| app.offer_draw();
    "resign", "Resign the game", "", Board, |app| app.ask_to_resign();
    "flip", "Turn the board", "f", Board, |app| app.flip();
    "focus", "Show only the board and the clocks", "shift+f ctrl+shift+f", Board, |app| app.focus_view();
    "review", "Review the game with the coach", "r", Board, |app| app.open_review();
    "clocks", "Say the clocks", "t", Board, |app| app.say_clocks();
    "back", "Go back one move", "left", Board, |app| app.walk(Tree::back);
    "forward", "Go forward one move", "right", Board, |app| app.walk(Tree::forward);
    "sibling_up", "Go to the variation before", "up", Board, |app| app.walk(|tree| tree.sibling(-1));
    "sibling_down", "Go to the next variation", "down", Board, |app| app.walk(|tree| tree.sibling(1));
    "first", "Go to the first position", "home", Board, |app| app.walk(Tree::start);
    "last", "Go to the last position", "end", Board, |app| app.walk(Tree::end);
    "copy_pgn", "Copy the game as PGN", "ctrl+c", Board, |app| app.copy_pgn();
    "copy_fen", "Copy the position as FEN", "ctrl+shift+c", Board, |app| app.copy_fen();
    "export", "Export the game or the position", "ctrl+e", Board, |app| app.open_export();
    "find_position", "Find this position in the library", "ctrl+f", Board, |app| app.find_here();
    "arrow", "Draw an arrow or a circle from the square", "a", Board, |app| app.draw_here();
    "main_line", "Make this variation the main line", "shift+up", Board, |app| app.menu_here("promote");
    "delete_line", "Delete the moves from here", "delete", Board, |app| app.menu_here("delete");
    "play_here", "Play from this position", "p", Board, |app| app.menu_here("play");
    "note", "Add a note to the move", "n", Board, |app| app.ask_note();
    "close", "Close the game", "ctrl+w", Board, |app| app.ask_to_leave();
    "open_pgn", "Open a PGN file", "ctrl+o", Everywhere, |app| app.pick_pgn();
    "paste", "Add the PGN, the FEN, or the invite of the clipboard", "ctrl+v", Everywhere, |app| app.paste();
    "play_page", "Go to the board", "ctrl+1", Everywhere, |app| app.go(ui::Page::Play);
    "library_page", "Go to the library", "ctrl+2", Everywhere, |app| app.go(ui::Page::Library);
    "train_page", "Go to the training", "ctrl+3", Everywhere, |app| app.go(ui::Page::Train);
    "friend_page", "Go to the games with a friend", "ctrl+4", Everywhere, |app| app.go(ui::Page::Friend);
    "lichess_page", "Go to the Lichess bot", "ctrl+5", Everywhere, |app| app.go(ui::Page::Lichess);
    "screen_page", "Go to the screen player", "ctrl+6", Everywhere, |app| app.go(ui::Page::Screen);
    "settings_page", "Go to the settings", "ctrl+7 ctrl+,", Everywhere, |app| app.go(ui::Page::Settings);
    "larger", "Make all texts larger", "ctrl++ ctrl+=", Everywhere, |app| app.zoom(0.1);
    "smaller", "Make all texts smaller", "ctrl+-", Everywhere, |app| app.zoom(-0.1);
    "report", "Write a report about a problem", "", Everywhere, |app| app.open_report();
];

/// One name for each key. The window gives a large letter together with the
/// Shift key, and the Shift key is already in a sign such as "?".
pub fn plain(key: &str) -> String {
    let (before, last) = match key.rfind('+') {
        // The key itself can be the plus sign.
        Some(place) if place + 1 == key.len() && place > 0 => key.split_at(place),
        Some(place) if place > 0 => key.split_at(place + 1),
        _ => ("", key),
    };
    let mut letters = last.chars();
    let sign = match (letters.next(), letters.next()) {
        (Some(one), None) => !one.is_alphanumeric(),
        _ => false,
    };
    let before = if sign {
        before.replace("shift+", "")
    } else {
        before.to_string()
    };
    before + &last.to_lowercase()
}

/// The key as a person reads it.
pub fn shown(keys: &str) -> String {
    let one = |key: &str| {
        let key = plain(key);
        let mac = cfg!(target_os = "macos");
        let mut rest = key.as_str();
        let mut text = String::new();
        let signs = [
            ("ctrl+", if mac { "\u{2318}" } else { "Ctrl " }),
            ("meta+", if mac { "\u{2303}" } else { "Meta " }),
            ("alt+", if mac { "\u{2325}" } else { "Alt " }),
            ("shift+", if mac { "\u{21e7}" } else { "Shift " }),
        ];
        for (name, sign) in signs {
            if let Some(after) = rest.strip_prefix(name) {
                text += sign;
                rest = after;
            }
        }
        text + &match rest {
            "left" => "\u{2190}".to_string(),
            "right" => "\u{2192}".to_string(),
            "up" => "\u{2191}".to_string(),
            "down" => "\u{2193}".to_string(),
            one => one.to_uppercase(),
        }
    };
    let keys: Vec<String> = keys.split_whitespace().map(one).collect();
    keys.join(", ")
}

/// True if each word of the search is in the name.
fn fits(name: &str, search: &str) -> bool {
    let name = name.to_lowercase();
    let search = search.to_lowercase();
    search.split_whitespace().all(|word| name.contains(word))
}

impl App {
    /// The keys of a command: the choice of the person or the usual ones.
    pub fn keys_of(&self, command: &Command) -> String {
        let prefs = self.prefs.borrow();
        let own = prefs.keys.get(command.id);
        own.map_or(command.keys, String::as_str).to_string()
    }

    /// The command that a key starts.
    pub fn command_of(&self, key: &str) -> Option<&'static Command> {
        let key = plain(key);
        COMMANDS
            .iter()
            .find(|one| self.keys_of(one).split_whitespace().any(|own| own == key))
    }

    fn operates(&self, command: &Command) -> bool {
        match command.place {
            Place::Everywhere => true,
            Place::Board => {
                let shell = self.window.global::<ui::Shell>();
                self.table.borrow().is_some() && shell.get_page() == ui::Page::Play
            }
        }
    }

    /// A key that no control used.
    pub fn key(self: &Rc<App>, name: &str) -> bool {
        if self.take_key(name) {
            return true;
        }
        if self.lesson_key(name) {
            return true;
        }
        let data = self.window.global::<ui::GameData>();
        if name == "escape" && data.get_focus_view() {
            data.set_focus_view(false);
            return true;
        }
        match self.command_of(name) {
            Some(command) if self.operates(command) => {
                (command.run)(self);
                true
            }
            _ => false,
        }
    }

    pub fn connect_commands(&self) {
        let data = self.window.global::<ui::CommandData>();
        data.set_rows(ModelRc::from(self.lists.commands.clone()));
        data.on_search(|text| with(|app| app.find_commands(&text)));
        data.on_run(|id| {
            with(|app| {
                app.window.global::<ui::CommandData>().set_open(false);
                app.window.invoke_focus_board();
                let command = COMMANDS.iter().find(|command| command.id == id.as_str());
                if let Some(command) = command {
                    (command.run)(app);
                }
            });
        });
        data.on_close(|| {
            with(|app| {
                app.window.global::<ui::CommandData>().set_open(false);
                app.window.invoke_focus_board();
            });
        });
    }

    fn open_commands(&self) {
        self.find_commands("");
        self.window.global::<ui::CommandData>().set_open(true);
    }

    fn find_commands(&self, search: &str) {
        let rows = COMMANDS.iter().filter(|command| command.id != "commands");
        let rows = rows.filter(|command| self.operates(command));
        let rows = rows.filter(|command| fits(&t(command.name), search));
        let rows = rows.map(|command| ui::CommandRow {
            id: command.id.into(),
            name: t(command.name).into(),
            keys: shown(&self.keys_of(command)).into(),
        });
        update(&self.lists.commands, rows.collect());
        self.window.global::<ui::CommandData>().set_current(0);
    }

    /// The list for the page of the settings.
    pub fn show_keys(&self) {
        let rows = COMMANDS.iter().map(|command| ui::CommandRow {
            id: command.id.into(),
            name: t(command.name).into(),
            keys: shown(&self.keys_of(command)).into(),
        });
        update(&self.lists.keys, rows.collect());
    }

    pub fn go(&self, page: ui::Page) {
        self.window.global::<ui::Shell>().set_page(page);
        self.page_changed();
        self.window.invoke_focus_board();
    }

    fn zoom(&self, step: f32) {
        self.choose(|prefs| prefs.zoom = ((prefs.zoom + step) * 10.0).round() / 10.0);
        self.choose(|prefs| prefs.zoom = prefs.zoom.clamp(0.8, 2.0));
        self.show_looks();
        self.show_settings();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn a_key_has_one_name() {
        assert_eq!(plain("shift+F"), "shift+f");
        assert_eq!(plain("shift+?"), "?");
        assert_eq!(plain("ctrl+shift+C"), "ctrl+shift+c");
        assert_eq!(plain("ctrl+shift++"), "ctrl++");
        assert_eq!(plain("ctrl++"), "ctrl++");
        assert_eq!(plain("+"), "+");
        assert_eq!(plain("left"), "left");
        assert_eq!(plain("shift+left"), "shift+left");
    }

    #[test]
    fn two_commands_never_have_the_same_usual_key() {
        let mut seen = HashSet::new();
        let mut ids = HashSet::new();
        for command in COMMANDS {
            assert!(ids.insert(command.id), "{} is there two times", command.id);
            for key in command.keys.split_whitespace() {
                assert_eq!(plain(key), key, "the window never gives this name");
                assert!(seen.insert(key), "{key} has two commands");
            }
        }
    }

    #[test]
    fn a_search_finds_words_in_each_order() {
        assert!(fits("Copy the game as PGN", "pgn copy"));
        assert!(!fits("Copy the game as PGN", "fen"));
        assert!(fits("Copy the game as PGN", ""));
    }
}
