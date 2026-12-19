//! Measures the work on one picture of the board.

use std::hint::black_box;
use std::time::Duration;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use image::RgbaImage;
use imperator_core::Game;
use imperator_vision::{Grid, Templates, Tracker, read};
use shakmaty::Color;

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
        group.finish();
    }
}

criterion_group!(benches, boards);
criterion_main!(benches);
