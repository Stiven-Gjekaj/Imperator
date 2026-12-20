//! The page that sets up a position.

use imperator_core::Game;
use shakmaty::fen::Fen;
use shakmaty::{Board, CastlingMode, Chess, Color, EnPassantMode, Piece, Position, Role, Setup};
use shakmaty::{FromSetup, Square};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::app::{App, with};
use crate::board::role_name;
use crate::board_view::{kind, update};
use crate::table::Table;
use crate::ui;
use crate::words::{t, tf};

const ROLES: [Role; 6] = [
    Role::King,
    Role::Queen,
    Role::Rook,
    Role::Bishop,
    Role::Knight,
    Role::Pawn,
];

fn piece(tool: i32) -> Option<Piece> {
    let tool = usize::try_from(tool).ok()?;
    let role = *ROLES.get(tool % 6)?;
    let color = *[Color::White, Color::Black].get(tool / 6)?;
    Some(role.of(color))
}

/// The rights that the pieces permit, from the four switches.
fn rights(board: &Board, wish: [bool; 4]) -> shakmaty::Bitboard {
    let pairs = [
        (wish[0], Color::White, Square::E1, Square::H1),
        (wish[1], Color::White, Square::E1, Square::A1),
        (wish[2], Color::Black, Square::E8, Square::H8),
        (wish[3], Color::Black, Square::E8, Square::A8),
    ];
    pairs
        .into_iter()
        .filter(|(wanted, color, king, rook)| {
            *wanted
                && board.piece_at(*king) == Some(Role::King.of(*color))
                && board.piece_at(*rook) == Some(Role::Rook.of(*color))
        })
        .map(|(_, _, _, rook)| rook)
        .collect()
}

impl App {
    pub fn connect_editor(&self) {
        let data = self.window.global::<ui::EditorData>();
        data.set_men(ModelRc::from(self.lists.editor.clone()));
        let mut names: Vec<SharedString> = Vec::new();
        for color in [t("White {}"), t("Black {}")] {
            names.extend(ROLES.map(|role| SharedString::from(tf(&color, &[&t(role_name(role))]))));
        }
        names.push(t("Empty").into());
        data.set_names(ModelRc::new(VecModel::from(names)));
        data.on_put(|square| {
            with(|app| {
                let Ok(square) = Square::try_from(square) else {
                    return;
                };
                let tool = app.window.global::<ui::EditorData>().get_tool();
                let new = piece(tool);
                app.change_setup(|setup| {
                    if new.is_none() || setup.board.piece_at(square) == new {
                        setup.board.discard_piece_at(square);
                    } else if let Some(new) = new {
                        setup.board.set_piece_at(square, new);
                    }
                });
            });
        });
        data.on_changed_by_person(|| with(|app| app.change_setup(|_| {})));
        data.on_usual(|| {
            with(|app| {
                let data = app.window.global::<ui::EditorData>();
                data.set_white_short(true);
                data.set_white_long(true);
                data.set_black_short(true);
                data.set_black_long(true);
                data.set_turn(0);
                app.change_setup(|setup| *setup = Chess::default().to_setup(EnPassantMode::Legal));
            });
        });
        data.on_empty(|| with(|app| app.change_setup(|setup| setup.board = Board::empty())));
        data.on_read_fen(|text| with(|app| app.read_setup(&text)));
        data.on_close(|| {
            with(|app| app.window.global::<ui::EditorData>().set_open(false));
        });
        data.on_play(|| {
            with(|app| {
                let data = app.window.global::<ui::EditorData>();
                let setup = app.window.global::<ui::SetupData>();
                setup.set_fen(data.get_fen());
                setup.set_fen_error("".into());
                setup.set_start(1);
                setup.set_more(true);
                data.set_open(false);
            });
        });
        data.on_study(|| {
            with(|app| {
                let data = app.window.global::<ui::EditorData>();
                if let Ok(game) = Game::from_fen(&data.get_fen()) {
                    data.set_open(false);
                    let mut record = imperator_core::pgn::Record {
                        game,
                        ..Default::default()
                    };
                    record.set_tag("White", t("White"));
                    record.set_tag("Black", t("Black"));
                    app.sit(Table::study(record, None, None));
                }
            });
        });
    }

    pub fn edit_position(&self, fen: &str) {
        let fen = if fen.trim().is_empty() {
            Game::default().fen()
        } else {
            fen.trim().to_string()
        };
        let data = self.window.global::<ui::EditorData>();
        self.read_setup(&fen);
        data.set_fen(fen.into());
        data.set_open(true);
    }

    fn read_setup(&self, text: &str) {
        let data = self.window.global::<ui::EditorData>();
        match text.trim().parse::<Fen>() {
            Ok(fen) => {
                let setup = fen.into_setup();
                let has = |square| setup.castling_rights.contains(square);
                data.set_white_short(has(Square::H1));
                data.set_white_long(has(Square::A1));
                data.set_black_short(has(Square::H8));
                data.set_black_long(has(Square::A8));
                data.set_turn(setup.turn.fold_wb(0, 1));
                self.editor.replace(setup);
                self.show_setup();
            }
            Err(error) => data.set_error(error.to_string().into()),
        }
    }

    /// Changes the position. The switches of the page then go into it.
    fn change_setup(&self, change: impl FnOnce(&mut Setup)) {
        let data = self.window.global::<ui::EditorData>();
        {
            let mut setup = self.editor.borrow_mut();
            change(&mut setup);
            setup.turn = Color::from_white(data.get_turn() == 0);
            setup.castling_rights = rights(
                &setup.board,
                [
                    data.get_white_short(),
                    data.get_white_long(),
                    data.get_black_short(),
                    data.get_black_long(),
                ],
            );
            setup.ep_square = None;
            let fen = Fen::try_from_setup(setup.clone());
            if let Ok(fen) = fen {
                data.set_fen(fen.to_string().into());
            }
        }
        self.show_setup();
    }

    fn show_setup(&self) {
        let setup = self.editor.borrow().clone();
        let men = Square::ALL.map(|square| setup.board.piece_at(square).map_or(-1, kind));
        update(&self.lists.editor, men.into());
        let mode = CastlingMode::detect(&setup);
        let error = match Chess::from_setup(setup, mode) {
            Ok(position) if position.legal_moves().is_empty() => {
                t("The game is already over in this position.")
            }
            Ok(_) => String::new(),
            Err(error) => {
                let error: shakmaty::PositionError<Chess> = error;
                error.to_string()
            }
        };
        self.window
            .global::<ui::EditorData>()
            .set_error(error.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_is_the_picture_of_its_piece() {
        for tool in 0..12 {
            assert_eq!(kind(piece(tool).unwrap()), tool);
        }
        assert_eq!(piece(-1), None);
        assert_eq!(piece(12), None);
    }

    #[test]
    fn a_right_needs_the_king_and_the_rook() {
        let mut board = Board::default();
        assert_eq!(rights(&board, [true; 4]).count(), 4);
        board.discard_piece_at(Square::H1);
        assert!(!rights(&board, [true; 4]).contains(Square::H1));
        board.discard_piece_at(Square::E8);
        assert_eq!(rights(&board, [true; 4]).count(), 1);
        assert_eq!(rights(&board, [false; 4]).count(), 0);
    }
}
