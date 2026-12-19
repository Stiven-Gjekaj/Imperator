//! The time of one run for 1 position and for 16, with no cache. It needs the models.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use imperator_core::files;
use imperator_maia::{Network, Provider, Request};
use shakmaty::Chess;

fn predict(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("maia");
    group.sample_size(20);
    for name in [
        "maia3-79m.fp32.history",
        "maia3-79m.fp16.history",
        "maia3-79m.fp16",
        "maia3-79m.fp32",
        "maia3-5m.fp32",
    ] {
        let path = files::models().join(format!("{name}.onnx"));
        if !path.is_file() {
            continue;
        }
        let mut network = Network::load(&path, Provider::Auto).unwrap();
        let positions = [Chess::default()];
        for count in [1, 16] {
            let games: Vec<Request> = (0..count)
                .map(|_| Request {
                    positions: &positions,
                    elo_self: 1500.0,
                    elo_oppo: 1500.0,
                })
                .collect();
            group.bench_function(format!("{name}/{count}"), |bencher| {
                bencher.iter(|| network.run(black_box(&games)).unwrap().len())
            });
        }
    }
    group.finish();
}

criterion_group!(benches, predict);
criterion_main!(benches);
