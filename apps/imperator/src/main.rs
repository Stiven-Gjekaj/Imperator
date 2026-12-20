//! Imperator: a chess game with its own opponent and its own coach.

mod app;
mod board;
mod board_view;
mod disk;
mod editor_view;
mod game_view;
mod library_view;
mod looks;
mod mind;
mod opponents_view;
mod pick;
mod prefs;
mod review_view;
mod roster;
mod setup;
mod setup_view;
mod store;
mod table;
mod tree;
mod voice;
mod words;

/// The code that Slint generates from the `.slint` files.
mod ui {
    #![allow(clippy::all)]
    slint::include_modules!();
}

use slint::ComponentHandle;

fn main() -> anyhow::Result<()> {
    let window = ui::MainWindow::new()?;
    let app = app::App::start(window);
    app.window.run()?;
    app.stop();
    Ok(())
}
