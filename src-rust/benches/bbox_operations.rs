use criterion::{Criterion, criterion_group, criterion_main};

fn bench_bbox_operations(_c: &mut Criterion) {
    // TODO: Add benchmarks once bbox operations are fully implemented
}

criterion_group!(benches, bench_bbox_operations);
criterion_main!(benches);
