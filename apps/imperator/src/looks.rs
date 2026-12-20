//! Gives the window the colors, the pieces, and the sizes that the person
//! selected.

use imperator_export::{Board, Color, PieceSet, Theme};
use slint::{ComponentHandle, Image, ModelRc, VecModel};

use crate::app::App;
use crate::ui;

fn color(color: Color) -> slint::Color {
    slint::Color::from_argb_u8(color.alpha, color.red, color.green, color.blue)
}

/// The pictures in the order that the window uses, see `board_view::kind`.
pub fn pictures(set: &PieceSet) -> Vec<Image> {
    use shakmaty::{Color, Role};
    let roles = [
        Role::King,
        Role::Queen,
        Role::Rook,
        Role::Bishop,
        Role::Knight,
        Role::Pawn,
    ];
    let pieces = Color::ALL
        .into_iter()
        .flat_map(|side| roles.map(|role| role.of(side)));
    pieces
        .map(|piece| Image::load_from_svg_data(set.svg(piece).as_bytes()).unwrap_or_default())
        .collect()
}

impl App {
    /// The theme of now, for a picture or a page.
    pub fn theme(&self) -> Theme {
        let prefs = self.prefs.borrow();
        let boards = Board::all();
        let board = boards.iter().find(|board| board.id == prefs.board);
        let mut theme = Theme::from_board(board.unwrap_or(&boards[0]));
        if let Some(set) = PieceSet::find(&prefs.pieces) {
            theme.pieces = set;
        }
        theme
    }

    /// Applies all choices about the look of the window.
    pub fn show_looks(&self) {
        let prefs = self.prefs.borrow().clone();
        let theme = self.window.global::<ui::Theme>();
        theme.set_scheme(match prefs.scheme {
            1 => ui::Scheme::Light,
            2 => ui::Scheme::Dark,
            _ => ui::Scheme::System,
        });
        theme.set_zoom(prefs.zoom.clamp(0.8, 2.0));
        theme.set_motion(!prefs.reduce_motion);

        let look = self.window.global::<ui::Look>();
        let boards = Board::all();
        let board = boards
            .iter()
            .find(|board| board.id == prefs.board)
            .unwrap_or(&boards[0]);
        let set = Some(prefs.pieces.as_str())
            .filter(|id| !id.is_empty())
            .and_then(PieceSet::find)
            .or_else(|| PieceSet::find(&board.pieces));
        if let Some(set) = set {
            look.set_pieces(ModelRc::new(VecModel::from(pictures(&set))));
        }
        let colors = &board.colors;
        look.set_light(color(colors.light));
        look.set_dark(color(colors.dark));
        look.set_last(color(colors.last_move));
        look.set_select(color(colors.selected));
        look.set_wait(color(colors.premove));
        look.set_check(color(colors.check));
        look.set_target(color(colors.legal));
        look.set_coordinates(prefs.coordinates);
        look.set_show_targets(prefs.show_targets);
        look.set_show_last(prefs.show_last);
        look.set_show_check(prefs.show_check);
        let slide = if prefs.reduce_motion { 0 } else { prefs.slide };
        look.set_slide(i64::from(slide));
        self.board.change(|view| {
            view.premove = prefs.premove;
            view.queen = prefs.queen;
        });
    }
}
