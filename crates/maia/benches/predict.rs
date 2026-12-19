//! The time of one prediction, with no cache. It needs the models.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use imperator_core::files;
use imperator_maia::{Network, Provider};
use shakmaty::Chess;

fn predict(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("maia");
    group.sample_size(50);
    for name in [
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
        group.bench_function(name, |bencher| {
            bencher.iter(|| {
                network
                    .run(black_box(&positions), 1500.0, 1500.0)
                    .unwrap()
                    .value
            })
        });
    }
    group.finish();
}

criterion_group!(benches, predict);
criterion_main!(benches);
