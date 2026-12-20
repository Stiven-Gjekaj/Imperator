//! The commands that are not a part of one page.

use std::rc::Rc;

use slint::ComponentHandle;

use crate::app::{App, paste};
use crate::table::clock_words;
use crate::ui;
use crate::words::{t, tf};

impl App {
    pub fn new_game(&self) {
        self.go(ui::Page::Play);
        if self.table.borrow().is_some() {
            self.ask_to_leave();
        }
    }

    /// Asks for a move as text, for example "Nf3" or "e2e4".
    pub fn ask_move(&self) {
        self.ask_text(
            &t("Type a move"),
            &t("For example Nf3, exd5, or e2e4."),
            "",
            |app, text| {
                if !app.type_move(text.trim()) {
                    app.toast(tf("\"{}\" is not a move in this position.", &[&text]));
                }
            },
        );
    }

    pub fn ask_to_resign(&self) {
        if self.speaker().is_some() {
            self.ask(&t("Resign this game?"), "", &t("Resign"), |app| {
                app.resign()
            });
        }
    }

    pub fn focus_view(&self) {
        let data = self.window.global::<ui::GameData>();
        data.set_focus_view(!data.get_focus_view());
    }

    pub fn open_review(&self) {
        let data = self.window.global::<ui::GameData>();
        if data.get_can_review() {
            let side = self.window.global::<ui::SideData>();
            side.set_tab(1);
            side.invoke_review();
        }
    }

    /// Shows the two clocks as a message, and a screen reader then reads it.
    pub fn say_clocks(&self) {
        let text = {
            let table = self.table.borrow();
            let Some(table) = &*table else { return };
            clock_words(table, self.now())
        };
        self.toast(text.unwrap_or_else(|| t("This game has no clock.")));
    }

    /// Searches the library for the position on the board.
    pub fn find_here(&self) {
        let position = match &*self.table.borrow() {
            Some(table) => table.tree.here().position.clone(),
            None => return,
        };
        self.window
            .global::<ui::Shell>()
            .set_page(ui::Page::Library);
        self.find_position(Some(position));
    }

    /// Asks for the note of the move on the board.
    pub fn ask_note(&self) {
        let node = match &*self.table.borrow() {
            Some(table) => table.tree.at(),
            None => return,
        };
        self.edit_note(node);
    }

    pub fn edit_note(&self, node: usize) {
        let before = match &*self.table.borrow() {
            Some(table) => table.tree.node(node).note.comment.clone(),
            None => return,
        };
        self.ask_text(&t("Note"), "", &before, move |app, text| {
            if let Some(table) = &mut *app.table.borrow_mut() {
                table.tree.node_mut(node).note.comment = text.trim().to_string();
            }
            app.show();
            app.store_table();
        });
    }

    /// Takes a FEN, a PGN, or an invite from the clipboard.
    pub fn paste(self: &Rc<App>) {
        if self.paste_invite() {
            return;
        }
        let Some(text) = paste() else {
            return self.toast(t("The clipboard has no text."));
        };
        let fen = text.trim().parse::<shakmaty::fen::Fen>();
        if let Ok(fen) = fen {
            let setup = self.window.global::<ui::SetupData>();
            setup.set_fen(fen.to_string().into());
            setup.set_start(1);
            setup.set_more(true);
            self.new_game();
        } else {
            self.window
                .global::<ui::Shell>()
                .set_page(ui::Page::Library);
            self.page_changed();
            self.import_clipboard();
        }
    }
}
