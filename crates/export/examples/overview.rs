//! Writes examples of each export into a folder, for a person who wants to
//! look at them.
//!
//! ```text
//! cargo run --release -p imperator-export --example overview -- <folder>
//! ```

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use imperator_core::pgn::{Arrow, Brush, Circle, Note, Record, Records};
use imperator_export::{Board, Film, Picture, Theme};
use shakmaty::Square;

/// The "Immortal Game", Anderssen against Kieseritzky, London 1851.
const GAME: &str = "[White \"Adolf Anderssen\"]\n[Black \"Lionel Kieseritzky\"]\n\n\
    1. e4 e5 2. f4 exf4 3. Bc4 Qh4+ 4. Kf1 b5 5. Bxb5 Nf6 6. Nf3 Qh6 7. d3 Nh5 \
    8. Nh4 Qg5 9. Nf5 c6 10. g4 Nf6 11. Rg1 cxb5 12. h4 Qg6 13. h5 Qg5 14. Qf3 Ng8 \
    15. Bxf4 Qf6 16. Nc3 Bc5 17. Nd5 Qxb2 18. Bd6 Bxg1 19. e5 Qxa1+ 20. Ke2 Na6 \
    21. Nxg7+ Kd8 22. Qf6+ Nxf6 23. Be7# 1-0\n";

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("give a folder")?);
    fs::create_dir_all(&folder)?;
    let record = Records::new(GAME.as_bytes()).next().ok_or("no game")??;
    boards(&folder, &record)?;
    films(&folder, &record)?;
    Ok(())
}

/// The full game as a film.
fn films(folder: &std::path::Path, record: &Record) -> Result<(), Box<dyn Error>> {
    let theme = Theme::default();
    let mut record = record.clone();
    record.set_tag("TimeControl", "300+0");
    for (index, clock) in record.clocks.iter_mut().enumerate() {
        *clock = Some(std::time::Duration::from_millis(
            300_000 - index as u64 * 6_510,
        ));
    }
    let film = Film::new(&record, &theme);
    let start = std::time::Instant::now();
    film.write_gif(fs::File::create(folder.join("game.gif"))?, |_, _| true)?;
    println!("the GIF file needed {:?}", start.elapsed());
    let mut film = film;
    film.size = 720;
    let start = std::time::Instant::now();
    film.write_video(fs::File::create(folder.join("game.mp4"))?, |_, _| true)?;
    println!("the video needed {:?}", start.elapsed());
    Ok(())
}

/// One picture for each board of the application.
fn boards(folder: &std::path::Path, record: &Record) -> Result<(), Box<dyn Error>> {
    let mut note = Note::default();
    let brushes = [Brush::Green, Brush::Red, Brush::Yellow, Brush::Blue];
    let squares = [Square::C3, Square::D5, Square::F5, Square::G7];
    for (brush, pair) in brushes.into_iter().zip(squares.windows(2)) {
        note.arrows.push(Arrow {
            brush,
            from: pair[0],
            to: pair[1],
        });
        note.circles.push(Circle {
            brush,
            square: pair[0],
        });
    }
    for (index, board) in Board::all().iter().enumerate() {
        let theme = Theme::from_board(board);
        let mut picture = Picture::of_game(&record.game, 37 + index);
        if index % 2 == 1 {
            picture.side = shakmaty::Color::Black;
        }
        if index % 3 == 0 {
            picture = picture.with_note(&note);
        }
        fs::write(
            folder.join(format!("{}.svg", board.id)),
            picture.to_svg(&theme),
        )?;
        fs::write(
            folder.join(format!("{}.png", board.id)),
            picture.to_png(&theme, 480)?,
        )?;
    }
    Ok(())
}
