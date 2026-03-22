use criterion::{Criterion, criterion_group, criterion_main};

fn bench_grid_projection(_c: &mut Criterion) {
    // TODO: Add benchmarks once grid projection is implemented
}

criterion_group!(benches, bench_grid_projection);
criterion_main!(benches);
