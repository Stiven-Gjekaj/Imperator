//! Reads the screenshots of `scripts/make_boards.py`.
//!
//! The variable `IMPERATOR_BOARDS` gives a different folder, for example one
//! with more pictures.

use std::collections::HashMap;
use std::path::PathBuf;

use image::RgbaImage;
use imperator_vision::{Grid, Templates, read};
use serde::Deserialize;
use shakmaty::{Board, Color};

#[derive(Deserialize)]
struct Answer {
    picture: String,
    theme: String,
    board: String,
    flip: bool,
}

fn folder() -> PathBuf {
    let usual = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/boards");
    std::env::var_os("IMPERATOR_BOARDS").map_or_else(|| usual.into(), PathBuf::from)
}

fn picture(name: &str) -> RgbaImage {
    let path = folder().join(name);
    let image = image::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    image.into_rgba8()
}

#[test]
fn reads_each_screenshot() {
    let text = std::fs::read_to_string(folder().join("boards.json")).unwrap();
    let answers: Vec<Answer> = serde_json::from_str(&text).unwrap();
    let mut themes: HashMap<String, Templates> = HashMap::new();
    let mut errors = Vec::new();
    for answer in &answers {
        let templates = themes.entry(answer.theme.clone()).or_insert_with(|| {
            let first = picture(&format!("{}.png", answer.theme));
            let grid = Grid::find(&first).expect("the first position has a board");
            let cut = Templates::cut(&first, &grid);
            let (templates, bottom) = cut.unwrap_or_else(|e| panic!("{}: {e}", answer.theme));
            assert_eq!(bottom, Color::White);
            templates
        });
        let image = picture(&answer.picture);
        let Some(grid) = Grid::find(&image) else {
            errors.push(format!("{}: no board", answer.picture));
            continue;
        };
        let expected = Board::from_ascii_board_fen(answer.board.as_bytes()).unwrap();
        let bottom = Color::from_black(answer.flip);
        match read(&image, &grid, bottom, templates) {
            Ok(board) if board == expected => {}
            Ok(board) => errors.push(format!(
                "{} ({}): {} is not {}",
                answer.picture,
                answer.theme,
                board.board_fen(),
                answer.board
            )),
            Err(square) => {
                errors.push(format!("{} ({}): {square}", answer.picture, answer.theme));
            }
        }
    }
    println!("{} pictures, {} errors", answers.len(), errors.len());
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn the_files_give_the_same_templates() {
    let first = picture("burnett-brown.png");
    let grid = Grid::find(&first).unwrap();
    let (templates, bottom) = Templates::cut(&first, &grid).unwrap();
    let target = std::env::temp_dir().join(format!("imperator-{}", std::process::id()));
    templates.save(&target).unwrap();
    let loaded = Templates::load(&target).unwrap();
    std::fs::remove_dir_all(&target).unwrap();
    assert_eq!(read(&first, &grid, bottom, &loaded).unwrap(), Board::new());
}

#[test]
fn only_the_first_position_gives_templates() {
    let image = picture("000.png");
    let grid = Grid::find(&image).unwrap();
    assert!(Templates::cut(&image, &grid).is_err());
}
