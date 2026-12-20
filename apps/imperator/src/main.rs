//! Imperator: a chess game with its own opponent and its own coach.

mod board;
mod board_view;
mod mind;
mod table;
mod tree;

/// The code that Slint generates from the `.slint` files.
mod ui {
    #![allow(clippy::all)]
    slint::include_modules!();
}

use std::cell::OnceCell;
use std::rc::Rc;

use shakmaty::Position;
use slint::{ComponentHandle, ModelRc, VecModel};

use board_view::BoardView;

macro_rules! pieces {
    ($set:literal) => {
        [
            "wK", "wQ", "wR", "wB", "wN", "wP", "bK", "bQ", "bR", "bB", "bN", "bP",
        ]
        .map(|name| {
            let path = format!(
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/pieces/{}/{}.svg"),
                $set, name
            );
            slint::Image::load_from_path(path.as_ref()).expect("the picture of a piece")
        })
    };
}

fn main() -> anyhow::Result<()> {
    let window = ui::MainWindow::new()?;
    window
        .global::<ui::Look>()
        .set_pieces(ModelRc::new(VecModel::from(pieces!("marble").to_vec())));
    let place: Rc<OnceCell<BoardView>> = Rc::default();
    let view = BoardView::new(&window, {
        let place = place.clone();
        move |play| {
            let view = place.get().expect("the board is there");
            view.change(|board| {
                let position = board.position().clone().play(play).expect("a legal move");
                board.show(position, Some(play));
            });
        }
    });
    place.set(view).ok();
    window.run()?;
    Ok(())
}
