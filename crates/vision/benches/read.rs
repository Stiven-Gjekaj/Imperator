//! Measures the work on one picture of the board.

use std::hint::black_box;
use std::time::Duration;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use image::{GenericImageView, RgbaImage, imageops};
use imperator_core::Game;
use imperator_vision::{Area, Display, Grid, Screen, Templates, Tracker, read};
use shakmaty::{Color, Square};

fn picture(name: &str, side: u32) -> RgbaImage {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/boards/");
    let image = image::open(format!("{folder}{name}")).expect("the picture exists");
    let filter = image::imageops::FilterType::Triangle;
    image.resize(side, side, filter).into_rgba8()
}

fn boards(c: &mut Criterion) {
    // The board has 480 pixels on a usual screen and 960 on a dense one.
    for side in [528, 1056] {
        let image = picture("burnett-brown.png", side);
        let grid = Grid::find(&image).expect("there is a board");
        let (templates, bottom) = Templates::cut(&image, &grid).expect("there are pieces");
        let mut group = c.benchmark_group(format!("{side}"));
        group.measurement_time(Duration::from_secs(5));
        group.bench_function("full board", |b| {
            b.iter(|| read(black_box(&image), &grid, bottom, &templates));
        });
        group.bench_function("find the board", |b| {
            b.iter(|| Grid::find(black_box(&image)))
        });
        let start = || {
            let game = Game::default();
            let mut tracker = Tracker::new(templates.clone(), grid, Color::White, game);
            tracker.see(image.clone());
            tracker.see(image.clone());
            (tracker, image.clone())
        };
        group.bench_function("equal picture", |b| {
            b.iter_batched_ref(
                start,
                |(tracker, image)| tracker.see(std::mem::take(image)),
                BatchSize::LargeInput,
            );
        });
        // The picture shows the board after the move e2e4.
        let moved = {
            let mut moved = image.clone();
            let corner = |square| {
                let (x, y) = grid.center(square, bottom);
                let side = grid.width.round();
                let start = |v: f32| (v - side / 2.0).round() as u32;
                (start(x), start(y), side as u32)
            };
            for (from, to) in [(Square::E2, Square::E4), (Square::E4, Square::E2)] {
                let (x, y, side) = corner(from);
                let part = image.view(x, y, side, side).to_image();
                let (x, y, _) = corner(to);
                imageops::replace(&mut moved, &part, x.into(), y.into());
            }
            moved
        };
        let after_move = || {
            let (mut tracker, _) = start();
            tracker.see(moved.clone());
            (tracker, moved.clone())
        };
        let (mut tracker, last) = after_move();
        assert!(matches!(
            tracker.see(last),
            imperator_vision::Seen::Played(_)
        ));
        group.bench_function("one move", |b| {
            b.iter_batched_ref(
                after_move,
                |(tracker, image)| tracker.see(std::mem::take(image)),
                BatchSize::LargeInput,
            );
        });
        group.finish();
    }
}

/// This needs a screen, and on macOS the permission to record it.
fn capture(c: &mut Criterion) {
    let Ok(mut screen) = Display::open(0) else {
        return;
    };
    let full = screen.area();
    let board = Area {
        width: 576,
        height: 576,
        ..full
    };
    if screen.capture(Some(board)).is_err() {
        return;
    }
    let mut group = c.benchmark_group("capture");
    group.sample_size(50);
    group.bench_function("the board", |b| b.iter(|| screen.capture(Some(board))));
    group.bench_function("the full screen", |b| b.iter(|| screen.capture(None)));
    group.finish();
}

criterion_group!(benches, boards, capture);
criterion_main!(benches);
