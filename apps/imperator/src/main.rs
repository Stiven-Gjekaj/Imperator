//! Imperator: a chess game with its own opponent and its own coach.

// Windows opens no console for the program of a release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod backup;
mod board;
mod board_view;
mod comfort;
mod commands;
mod disk;
mod drop_view;
mod editor_view;
mod export_view;
mod friend_view;
mod game_view;
mod library_view;
mod licenses;
mod lichess_view;
mod log;
mod looks;
mod mind;
mod opponents_view;
mod parts_view;
mod persona_view;
mod pick;
mod prefs;
mod rating;
mod review_view;
mod roster;
mod screen_view;
mod secrets;
mod settings_view;
mod setup;
mod setup_view;
mod sound;
mod store;
mod system;
mod table;
mod train_view;
mod tree;
mod update;
mod voice;
mod welcome;
mod words;

/// The code that Slint generates from the `.slint` files.
mod ui {
    #![allow(clippy::all)]
    slint::include_modules!();
}

use slint::ComponentHandle;

fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("imperator {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    log::start(&imperator_core::files::data().join("imperator.log"));
    let window = ui::MainWindow::new()?;
    // Linux finds the icon and the name of the window with this text.
    slint::set_xdg_app_id("io.github.stiven_gjekaj.Imperator")?;
    let app = app::App::start(window);
    app.window.run()?;
    app.stop();
    Ok(())
}
