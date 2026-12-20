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
use imperator_export::{Board, Film, Picture, PieceSet, ReviewPage, Theme, svg_to_png};
use shakmaty::Square;

/// The "Immortal Game", Anderssen against Kieseritzky, London 1851.
const GAME: &str = "[White \"Adolf Anderssen\"]\n[Black \"Lionel Kieseritzky\"]\n\n\
    1. e4 e5 2. f4 exf4 3. Bc4 Qh4+ 4. Kf1 b5 5. Bxb5 Nf6 6. Nf3 Qh6 7. d3 Nh5 \
    8. Nh4 Qg5 9. Nf5 c6 10. g4 Nf6 11. Rg1 cxb5 12. h4 Qg6 13. h5 Qg5 14. Qf3 Ng8 \
    15. Bxf4 Qf6 16. Nc3 Bc5 17. Nd5 Qxb2 18. Bd6 Bxg1 19. e5 Qxa1+ 20. Ke2 Na6 \
    21. Nxg7+ Kd8 22. Qf6+ Nxf6 23. Be7# 1-0\n";

const REVIEW: &str = "[Event \"London\"]\n[Date \"1851.06.21\"]\n[White \"Adolf Anderssen\"]\n\
    [Black \"Lionel Kieseritzky\"]\n[Opening \"King's Gambit Accepted\"]\n[ECO \"C33\"]\n\n\
    1. e4 { [%eval 0.3] } e5 { [%eval 0.3] } 2. f4 { [%eval -0.2] The King's Gambit. } exf4 \
    { [%eval -0.3] } 3. Bc4 { [%eval -0.6] } ( 3. Nf3 { is more usual. } g5 4. h4 ( 4. Bc4 Bg7 ) g4 ) \
    3... Qh4+ { [%eval -0.3] } 4. Kf1 { [%eval -0.4] } b5 $5 { [%eval 0.2] The gambit of Bryan. } \
    5. Bxb5 { [%eval 0.1] } Nf6 { [%eval 0.2] } 6. Nf3 { [%eval 0.1] } Qh6 { [%eval 0.4] } \
    7. d3 { [%eval 0.3] } Nh5 { [%eval 0.6] } 8. Nh4 $5 { [%eval 0.1] } Qg5 { [%eval 0.5] } \
    9. Nf5 { [%eval 0.4] } c6 { [%eval 0.5] } 10. g4 { [%eval 0.1] } Nf6 { [%eval 0.9] } \
    11. Rg1 $1 { [%eval 0.8] White gives the bishop. } cxb5 $2 { [%eval 2.4] } 12. h4 { [%eval 2.2] } \
    Qg6 { [%eval 2.3] } 13. h5 { [%eval 2.3] } Qg5 { [%eval 2.4] } 14. Qf3 { [%eval 2.2] } Ng8 \
    { [%eval 3.4] } 15. Bxf4 { [%eval 3.2] } Qf6 { [%eval 3.6] } 16. Nc3 { [%eval 2.6] } Bc5 $2 \
    { [%eval 5.2] } ( 16... Bb7 ) 17. Nd5 { [%eval 4.4] [%cal Gd5f6,Gd5c7][%csl Rf6] } Qxb2 { [%eval 5.6] } \
    18. Bd6 $3 { [%eval 3.9] White gives the two rooks. } Bxg1 $4 { [%eval 9.5] } 19. e5 { [%eval 9.1] \
    The pawn stops the queen on its way back to g7. [%cal Ra1g7] } Qxa1+ { [%eval #5] } 20. Ke2 { [%eval #4] } Na6 { [%eval #3] } \
    21. Nxg7+ { [%eval #2] } Kd8 { [%eval #2] } 22. Qf6+ $3 { [%eval #1] } Nxf6 { [%eval #1] } \
    23. Be7# 1-0\n";

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("give a folder")?);
    fs::create_dir_all(&folder)?;
    let record = Records::new(GAME.as_bytes()).next().ok_or("no game")??;
    boards(&folder, &record)?;
    let wood = Board::all().into_iter().find(|board| board.id == "wood");
    let wood = Theme::from_board(&wood.ok_or("no board")?);
    films(&folder, &record, &Theme::default(), "game")?;
    films(&folder, &record, &wood, "game-wood")?;
    review(&folder, &Theme::default(), "review")?;
    review(&folder, &wood, "review-wood")?;
    pieces(&folder)?;
    Ok(())
}

/// Each piece as a small PNG file.
fn pieces(folder: &std::path::Path) -> Result<(), Box<dyn Error>> {
    for set in PieceSet::all() {
        let folder = folder.join("pieces").join(set.id().unwrap_or_default());
        fs::create_dir_all(&folder)?;
        for piece in PieceSet::pieces() {
            let name = format!("{}.png", PieceSet::file_name(piece));
            fs::write(folder.join(name), svg_to_png(set.svg(piece), 52)?)?;
        }
    }
    Ok(())
}

/// The game with comments as a page.
fn review(folder: &std::path::Path, theme: &Theme, name: &str) -> Result<(), Box<dyn Error>> {
    let record = Records::new(REVIEW.as_bytes()).next().ok_or("no game")??;
    let mut page = ReviewPage::new(&record, theme);
    page.summary = "White gives the two rooks, the bishop, and the queen. \
        The numbers and the comments of this example are not from an engine."
        .to_string();
    for row in [["Accuracy", "88%", "71%"], ["Blunders", "0", "2"]] {
        page.rows.push(row.map(String::from));
    }
    let moments = [
        (
            22,
            "Black takes the bishop. The queen then has no good square.",
        ),
        (
            36,
            "Black takes the rook. White now has an attack that wins.",
        ),
        (43, "White gives the queen. The bishop then gives mate."),
    ];
    let moments = moments.map(|(moves, text)| (moves, text.to_string()));
    page.moments = moments.to_vec();
    fs::write(folder.join(format!("{name}.html")), page.to_html())?;
    Ok(())
}

/// The full game as a film.
fn films(
    folder: &std::path::Path,
    record: &Record,
    theme: &Theme,
    name: &str,
) -> Result<(), Box<dyn Error>> {
    let mut record = record.clone();
    record.set_tag("TimeControl", "300+0");
    for (index, clock) in record.clocks.iter_mut().enumerate() {
        *clock = Some(std::time::Duration::from_millis(
            300_000 - index as u64 * 6_510,
        ));
    }
    let film = Film::new(&record, theme);
    let start = std::time::Instant::now();
    film.write_gif(
        fs::File::create(folder.join(format!("{name}.gif")))?,
        |_, _| true,
    )?;
    println!("the GIF file needed {:?}", start.elapsed());
    let mut film = film;
    film.size = 720;
    let start = std::time::Instant::now();
    film.write_video(
        fs::File::create(folder.join(format!("{name}.mp4")))?,
        |_, _| true,
    )?;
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
