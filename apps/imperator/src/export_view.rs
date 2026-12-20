//! Writes the game or the position that a person sees: as PGN, as a picture,
//! as a film, or as a page.

use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use imperator_core::pgn::{Arrow, Brush, Circle, Record};
use imperator_export::{ExportError, Film, Picture, Theme};
use shakmaty::Color;
use slint::ComponentHandle;

use crate::app::{App, later, with};
use crate::board::{Mark, Tint, ends};
use crate::words::{t, tf};
use crate::{pick, ui};

/// The film that a thread makes now.
#[derive(Default)]
pub struct ExportView {
    stop: std::cell::RefCell<Option<Arc<AtomicBool>>>,
}

/// The choices for a film.
#[derive(Clone)]
struct Shape {
    video: bool,
    side: Color,
    first: usize,
    last: usize,
    size: u32,
    speed: Duration,
    coordinates: bool,
    names: bool,
    clocks: bool,
    marks: bool,
}

/// The shapes that the person drew on the board.
fn shapes(marks: &[Mark]) -> (Vec<Arrow>, Vec<Circle>) {
    let mut arrows = Vec::new();
    let mut circles = Vec::new();
    for mark in marks {
        let brush = match mark.tint {
            Tint::Green => Brush::Green,
            Tint::Red => Brush::Red,
            Tint::Blue => Brush::Blue,
            Tint::Yellow => Brush::Yellow,
        };
        if mark.from == mark.to {
            circles.push(Circle {
                brush,
                square: mark.from,
            });
        } else {
            arrows.push(Arrow {
                brush,
                from: mark.from,
                to: mark.to,
            });
        }
    }
    (arrows, circles)
}

/// The name of a new file, without its ending.
pub fn file_name(record: &Record) -> String {
    let tag = |name| record.tag(name).filter(|value| *value != "?");
    let names = format!(
        "{} - {}",
        tag("White").unwrap_or("White"),
        tag("Black").unwrap_or("Black")
    );
    match tag("Date").or(tag("UTCDate")) {
        Some(date) if !date.contains('?') => format!("{names} {}", date.replace('.', "-")),
        _ => names,
    }
}

impl App {
    pub fn connect_export(&self) {
        let data = self.window.global::<ui::ExportData>();
        data.on_close(|| with(|app| app.close_export()));
        data.on_stop(|| {
            with(|app| {
                if let Some(stop) = app.film.stop.take() {
                    stop.store(true, Ordering::Relaxed);
                }
            });
        });
        data.on_move_name(|ply| {
            let mut name = slint::SharedString::new();
            with(|app| {
                let ply = usize::try_from(ply).unwrap_or_default();
                if let Some(table) = &*app.table.borrow() {
                    let moves = table.tree.main();
                    if let Some(node) = ply.checked_sub(1).and_then(|at| moves.get(at)) {
                        name = table.tree.name(*node).into();
                    }
                }
            });
            name
        });
        data.on_save(|| with(|app| app.save_export()));
    }

    pub fn open_export(&self) {
        let data = self.window.global::<ui::ExportData>();
        let table = self.table.borrow();
        let Some(table) = &*table else { return };
        let length = table.tree.main().len();
        data.set_length(length as i32);
        data.set_first(0.0);
        data.set_last(length as f32);
        let review = self.review.done.borrow().is_some();
        data.set_has_review(review);
        if !review && data.get_kind() == 5 {
            data.set_kind(0);
        }
        data.set_has_clocks(table.record().clocks.iter().any(Option::is_some));
        data.set_open(true);
    }

    fn close_export(&self) {
        self.window.global::<ui::ExportData>().set_open(false);
        self.window.invoke_focus_board();
    }

    /// The game, with the review if there is one and the person wants it.
    fn export_record(&self, review: bool) -> Option<Record> {
        let review = review && self.review.done.borrow().is_some();
        let reviewed = review.then(|| self.reviewed_record()).flatten();
        reviewed.or_else(|| Some(self.table.borrow().as_ref()?.record()))
    }

    fn picture(&self) -> Option<Picture> {
        let data = self.window.global::<ui::ExportData>();
        let table = self.table.borrow();
        let here = table.as_ref()?.tree.here();
        let mut picture = Picture::new(&here.position);
        picture.last_move = here.play.map(ends);
        picture.coordinates = data.get_coordinates();
        self.board.look(|board| {
            picture.side = if board.flipped {
                Color::Black
            } else {
                Color::White
            };
            if data.get_marks() {
                (picture.arrows, picture.circles) = shapes(board.marks());
            }
        });
        Some(picture)
    }

    fn save_export(&self) {
        let data = self.window.global::<ui::ExportData>();
        let Some(record) = self.export_record(data.get_comments()) else {
            return;
        };
        let name = file_name(&record);
        match data.get_kind() {
            0 => {
                let kind = ("PGN", ["pgn"].as_slice());
                pick::save(&format!("{name}.pgn"), kind, move |app, path| {
                    app.write_file(path, record.to_string().into_bytes());
                    app.close_export();
                });
            }
            1 | 2 => {
                let Some(picture) = self.picture() else {
                    return;
                };
                let theme = self.theme();
                let size = data.get_size() as u32;
                if data.get_kind() == 2 {
                    let kind = ("SVG", ["svg"].as_slice());
                    pick::save(&format!("{name}.svg"), kind, move |app, path| {
                        app.write_file(path, picture.to_svg(&theme).into_bytes());
                        app.close_export();
                    });
                } else {
                    let kind = ("PNG", ["png"].as_slice());
                    pick::save(&format!("{name}.png"), kind, move |app, path| {
                        match picture.to_png(&theme, size) {
                            Ok(file) => app.write_file(path, file),
                            Err(error) => app.toast(error.to_string()),
                        }
                        app.close_export();
                    });
                }
            }
            5 => {
                self.share_review();
                self.close_export();
            }
            film => {
                let shape = Shape {
                    video: film == 4,
                    side: self.side_at_bottom(),
                    first: data.get_first() as usize,
                    last: data.get_last() as usize,
                    size: data.get_size() as u32,
                    speed: Duration::from_millis(data.get_speed() as u64),
                    coordinates: data.get_coordinates(),
                    names: data.get_names(),
                    clocks: data.get_clocks() && data.get_has_clocks(),
                    marks: data.get_marks(),
                };
                let (end, kind) = if shape.video {
                    ("mp4", ("MP4", ["mp4"].as_slice()))
                } else {
                    ("gif", ("GIF", ["gif"].as_slice()))
                };
                pick::save(&format!("{name}.{end}"), kind, move |app, path| {
                    app.make_film(record, shape, path);
                });
            }
        }
    }

    /// Makes a film on a thread of its own, with a button that stops it.
    fn make_film(&self, record: Record, shape: Shape, path: PathBuf) {
        let data = self.window.global::<ui::ExportData>();
        data.set_runs(true);
        data.set_part(0.0);
        let stop = Arc::new(AtomicBool::new(false));
        self.film.stop.replace(Some(stop.clone()));
        let theme = self.theme();
        thread::spawn(move || {
            let done = write_film(&record, &theme, &shape, &path, |part| {
                later(move |app| app.window.global::<ui::ExportData>().set_part(part));
                !stop.load(Ordering::Relaxed)
            });
            let stopped = stop.load(Ordering::Relaxed);
            later(move |app| {
                app.film.stop.replace(None);
                app.window.global::<ui::ExportData>().set_runs(false);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                match done {
                    _ if stopped => app.toast(t("There is no film.")),
                    Ok(()) => {
                        app.close_export();
                        app.toast(tf("{} is on the disk.", &[&name]));
                    }
                    Err(error) => app.toast(error.to_string()),
                }
            });
        });
    }
}

/// Writes the film next to its place first, so that half of a film is never
/// there.
fn write_film(
    record: &Record,
    theme: &Theme,
    shape: &Shape,
    path: &Path,
    progress: impl Fn(f32) -> bool,
) -> Result<(), ExportError> {
    let mut film = Film::new(record, theme);
    film.side = shape.side;
    film.moves = shape.first..=shape.last.max(shape.first);
    film.size = shape.size;
    film.speed = shape.speed;
    film.coordinates = shape.coordinates;
    film.names = shape.names;
    film.clocks = shape.clocks;
    film.marks = shape.marks;
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let new = PathBuf::from(new);
    let write = || {
        let mut out = BufWriter::new(fs::File::create(&new)?);
        let progress = |done: usize, all: usize| progress(done as f32 / all.max(1) as f32);
        if shape.video {
            film.write_video(&mut out, progress)?;
        } else {
            film.write_gif(&mut out, progress)?;
        }
        out.into_inner()
            .map_err(|error| error.into_error())?
            .sync_all()?;
        Ok(())
    };
    let done = write();
    // A film that somebody stopped has an end too, and it goes away.
    if done.is_ok() && progress(1.0) {
        fs::rename(&new, path)?;
    } else {
        let _ = fs::remove_file(&new);
    }
    done
}

#[cfg(test)]
mod tests {
    use shakmaty::Square;

    use super::*;

    fn record() -> Record {
        let pgn = "[White \"Ana\"]\n[Black \"Bo/b\"]\n[Date \"2026.01.02\"]\n\n1. e4 e5 *\n";
        let mut records = imperator_core::pgn::Records::new(pgn.as_bytes());
        records.next().unwrap().unwrap()
    }

    fn shape() -> Shape {
        Shape {
            video: false,
            side: Color::White,
            first: 0,
            last: 2,
            size: 160,
            speed: Duration::from_millis(100),
            coordinates: false,
            names: false,
            clocks: false,
            marks: false,
        }
    }

    fn place(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("imperator-{}-{name}", std::process::id()))
    }

    #[test]
    fn the_name_of_the_file_has_the_players_and_the_date() {
        assert_eq!(file_name(&record()), "Ana - Bo/b 2026-01-02");
    }

    #[test]
    fn a_shape_with_one_square_is_a_circle() {
        let mark = |from, to| Mark {
            from,
            to,
            tint: Tint::Red,
        };
        let (arrows, circles) =
            shapes(&[mark(Square::E2, Square::E4), mark(Square::D5, Square::D5)]);
        assert_eq!((arrows.len(), circles.len()), (1, 1));
        assert_eq!(circles[0].square, Square::D5);
    }

    #[test]
    fn a_film_is_complete_or_absent() {
        let path = place("film.gif");
        write_film(&record(), &Theme::default(), &shape(), &path, |_| true).unwrap();
        assert!(fs::read(&path).unwrap().starts_with(b"GIF89a"));
        fs::remove_file(&path).unwrap();

        let _ = write_film(&record(), &Theme::default(), &shape(), &path, |_| false);
        assert!(!path.exists());
        assert!(!place("film.gif.new").exists());
    }
}
